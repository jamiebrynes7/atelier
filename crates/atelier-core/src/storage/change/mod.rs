use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::domain::history::Event;
use crate::domain::ticket::{self, Ticket};
use crate::domain::workstream::{self, Workstream};
use crate::storage::error::{AtPath, Error};
use crate::storage::files::FileChange;
use crate::storage::place::{Home, INBOX, TICKETS, WORKSTREAMS, filed, folder_name, is_archived};
use crate::storage::{self, Storage, document, history};

const LOCK: &str = "atelier.lock";

#[derive(Debug)]
pub struct Change<'a> {
    storage: &'a Storage,
    tickets: Vec<(Ticket, Home)>,
    workstreams: Vec<Workstream>,
    events: BTreeMap<ticket::Id, Vec<Event>>,
    _lock: File,
}

impl Storage {
    pub fn begin(&self) -> Result<Change<'_>, Error> {
        let path = self.git.common_directory()?.join(LOCK);
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .at_path(&path)?;
        lock.lock().at_path(&path)?;
        Ok(Change {
            storage: self,
            tickets: Vec::new(),
            workstreams: Vec::new(),
            events: BTreeMap::new(),
            _lock: lock,
        })
    }
}

impl Change<'_> {
    pub fn ticket(&self, id: &ticket::Id) -> Result<storage::ticket::Stored, Error> {
        self.storage.ticket(id)
    }

    pub fn workstream(&self, id: &workstream::Id) -> Result<storage::workstream::Stored, Error> {
        self.storage.workstream(id)
    }

    pub fn unused_ticket_id(&self) -> Result<ticket::Id, Error> {
        self.storage.unused_ticket_id()
    }

    pub fn unused_workstream_id(&self) -> Result<workstream::Id, Error> {
        self.storage.unused_workstream_id()
    }

    pub fn save_ticket(&mut self, ticket: Ticket, home: Home) {
        self.tickets.push((ticket, home));
    }

    pub fn save_workstream(&mut self, workstream: Workstream) {
        self.workstreams.push(workstream);
    }

    pub fn record(&mut self, id: ticket::Id, event: Event) {
        self.events.entry(id).or_default().push(event);
    }

    pub fn commit(&mut self, message: &str) -> Result<(), Error> {
        let mut files = Vec::new();
        for (ticket, home) in std::mem::take(&mut self.tickets) {
            files.extend(self.ticket_files(&ticket, &home)?);
        }
        for workstream in std::mem::take(&mut self.workstreams) {
            files.extend(self.workstream_files(&workstream)?);
        }
        for (id, events) in std::mem::take(&mut self.events) {
            let folder = self.storage.ticket(&id)?.folder().to_path_buf();
            files.push(self.appended_history(&folder, &folder, &events)?);
        }
        self.storage.commit_files(&files, message)
    }

    fn ticket_files(&mut self, ticket: &Ticket, home: &Home) -> Result<Vec<FileChange>, Error> {
        let fields = &ticket.fields;
        let current = match self.storage.ticket(&fields.id) {
            Ok(stored) => Some(stored.folder().to_path_buf()),
            Err(Error::UnknownTicket(_)) => None,
            Err(error) => return Err(error),
        };
        let name = match current.as_deref().and_then(Path::file_name) {
            Some(name) => name.to_owned(),
            None => folder_name(fields.id.as_str(), &fields.title).into(),
        };
        let parent = match home {
            Home::Inbox => PathBuf::from(INBOX),
            Home::Workstream(id) => self.storage.workstream(id)?.folder().join(TICKETS),
            Home::UnreadableWorkstream => return Err(Error::UnreadableHome(fields.id.clone())),
        };
        let target = filed(&parent.join(name), fields.status.is_closed());
        let from = current.as_deref().unwrap_or(&target);
        let mut files = self.moves(from, &target, |_| true)?;
        files.push(self.written(from, &target, storage::ticket::FILE, fields, &ticket.body)?);
        if let Some(events) = self.events.remove(&fields.id) {
            files.push(self.appended_history(from, &target, &events)?);
        }
        Ok(files)
    }

    fn workstream_files(&self, workstream: &Workstream) -> Result<Vec<FileChange>, Error> {
        let fields = &workstream.fields;
        let current = match self.storage.workstream(&fields.id) {
            Ok(stored) => stored.folder().to_path_buf(),
            Err(Error::UnknownWorkstream(_)) => {
                Path::new(WORKSTREAMS).join(folder_name(fields.id.as_str(), &fields.title))
            }
            Err(error) => return Err(error),
        };
        let target = filed(&current, fields.status.is_closed());
        let archived_tickets = current.join(TICKETS);
        let mut files = self.moves(&current, &target, |file| {
            !(is_archived(file) && file.starts_with(&archived_tickets))
        })?;
        let file = storage::workstream::FILE;
        files.push(self.written(&current, &target, file, fields, &workstream.body)?);
        Ok(files)
    }

    fn moves(
        &self,
        from: &Path,
        to: &Path,
        includes: impl Fn(&Path) -> bool,
    ) -> Result<Vec<FileChange>, Error> {
        if from == to {
            return Ok(Vec::new());
        }
        if self.storage.git.has_unfinished_work_in(from)? {
            return Err(Error::UncommittedChanges(from.to_path_buf()));
        }
        let files = self.storage.git.tracked_files(from)?;
        Ok(files
            .into_iter()
            .filter(|file| includes(file))
            .filter_map(|file| {
                let to = to.join(file.strip_prefix(from).ok()?);
                Some(FileChange::Move { from: file, to })
            })
            .collect())
    }

    fn written(
        &self,
        from: &Path,
        to: &Path,
        file: &str,
        fields: &impl Serialize,
        body: &str,
    ) -> Result<FileChange, Error> {
        let current = from.join(file);
        if self.storage.git.has_uncommitted_changes(&current)? {
            return Err(Error::UncommittedChanges(current));
        }
        Ok(FileChange::Write {
            path: to.join(file),
            content: document::render(fields, body)?.into_bytes(),
        })
    }

    fn appended_history(
        &self,
        from: &Path,
        to: &Path,
        events: &[Event],
    ) -> Result<FileChange, Error> {
        let current = from.join(history::FILE);
        if self.storage.git.has_uncommitted_changes(&current)? {
            return Err(Error::UncommittedChanges(current));
        }
        let mut content = self.storage.history_content(&current)?;
        if let Some(&line) = history::Lines::parse(&content).unreadable.first() {
            return Err(Error::UnreadableHistory {
                path: current,
                line,
            });
        }
        if content.last().is_some_and(|&byte| byte != b'\n') {
            content.push(b'\n');
        }
        for event in events {
            content.extend(history::line(event)?);
        }
        Ok(FileChange::Write {
            path: to.join(history::FILE),
            content,
        })
    }
}

#[cfg(test)]
mod tests;
