use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::domain::agent;
use crate::domain::history::Event;
use crate::domain::passage::Passage;
use crate::domain::report::Report;
use crate::domain::repository::Repository;
use crate::domain::run::{self, Run};
use crate::domain::ticket::{self, Ticket};
use crate::domain::workstream::{self, Workstream};
use crate::storage::error::Error;
use crate::storage::files::FileChange;
use crate::storage::lock::Lock;
use crate::storage::place::{Shelf, TICKETS};
use crate::storage::{self, Storage, document, history};

const LOCK: &str = "atelier.lock";

#[derive(Debug)]
pub struct Change<'a> {
    storage: &'a Storage,
    tickets: Vec<Ticket>,
    workstreams: Vec<Workstream>,
    repositories: Vec<Repository>,
    runs: Vec<SavedRun>,
    reports: Vec<(run::Id, Report)>,
    outcomes: BTreeMap<ticket::Id, Passage>,
    events: BTreeMap<ticket::Id, Vec<Event>>,
    replaced: Vec<PathBuf>,
    _lock: Lock,
}

#[derive(Debug)]
struct SavedRun {
    id: run::Id,
    run: Run,
    new_brief: Option<String>,
}

#[derive(Debug)]
struct RunPlace {
    current: PathBuf,
    target: PathBuf,
}

impl Storage {
    pub fn begin(&self) -> Result<Change<'_>, Error> {
        let lock = Lock::wait_for(&self.git.common_directory()?.join(LOCK))?;
        Ok(Change {
            storage: self,
            tickets: Vec::new(),
            workstreams: Vec::new(),
            repositories: Vec::new(),
            runs: Vec::new(),
            reports: Vec::new(),
            outcomes: BTreeMap::new(),
            events: BTreeMap::new(),
            replaced: Vec::new(),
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

    pub(crate) fn is_thread_locked(&self, thread: &agent::Id) -> Result<bool, Error> {
        self.storage.is_thread_locked(thread)
    }

    pub(crate) fn histories(&self) -> Result<history::Listing, Error> {
        self.storage.histories()
    }

    pub fn unused_ticket_id(&self) -> Result<ticket::Id, Error> {
        self.storage.unused_ticket_id()
    }

    pub fn unused_workstream_id(&self) -> Result<workstream::Id, Error> {
        self.storage.unused_workstream_id()
    }

    pub fn save_ticket(&mut self, ticket: Ticket) {
        self.tickets.retain(|saved| saved.id != ticket.id);
        self.tickets.push(ticket);
    }

    pub fn save_workstream(&mut self, workstream: Workstream) {
        self.workstreams.push(workstream);
    }

    pub fn add_repository(&mut self, repository: Repository) {
        self.repositories.push(repository);
    }

    pub(crate) fn unused_run_id(&self, ticket: &ticket::Id) -> Result<run::Id, Error> {
        Ok(run::Id {
            ticket: ticket.clone(),
            number: self.storage.unused_run_number(ticket)?,
        })
    }

    pub(crate) fn run(&self, id: &run::Id) -> Result<Run, Error> {
        Ok(self.storage.run(id)?.run)
    }

    pub(crate) fn add_run(&mut self, id: run::Id, run: Run, brief: String) {
        self.runs.push(SavedRun {
            id,
            run,
            new_brief: Some(brief),
        });
    }

    pub(crate) fn save_run(&mut self, id: run::Id, run: Run) {
        self.runs.push(SavedRun {
            id,
            run,
            new_brief: None,
        });
    }

    pub(crate) fn save_report(&mut self, id: run::Id, report: Report) {
        self.reports.push((id, report));
    }

    pub(crate) fn save_outcome(&mut self, id: ticket::Id, outcome: Passage) -> Result<(), Error> {
        let path = self
            .storage
            .ticket(&id)?
            .folder()
            .join(storage::outcome::FILE);
        if let Some(path) = self.storage.git.first_uncommitted_of(&[&path])? {
            return Err(Error::UncommittedOutcome(path));
        }
        self.outcomes.insert(id, outcome);
        Ok(())
    }

    pub fn record(&mut self, id: ticket::Id, event: Event) {
        self.events.entry(id).or_default().push(event);
    }

    pub(crate) fn check_editable(&self, id: &ticket::Id) -> Result<(), Error> {
        let path = self.storage.ticket(id)?.path;
        match self.storage.git.first_uncommitted_of(&[&path])? {
            Some(path) => Err(Error::UncommittedChanges(path)),
            None => self.check_recordable(id),
        }
    }

    pub(crate) fn check_recordable(&self, id: &ticket::Id) -> Result<(), Error> {
        let path = self.storage.ticket(id)?.folder().join(history::FILE);
        self.appendable_history(&path)?;
        match self.storage.git.first_uncommitted_of(&[&path])? {
            Some(path) => Err(Error::UncommittedChanges(path)),
            None => Ok(()),
        }
    }

    pub fn commit(&mut self, message: &str) -> Result<(), Error> {
        let mut files = Vec::new();
        let mut moved = BTreeMap::new();
        for ticket in std::mem::take(&mut self.tickets) {
            let target = Shelf::of(&ticket).ticket(&ticket.home, &ticket.id);
            files.extend(self.ticket_files(&ticket, &target)?);
            moved.insert(ticket.id, target);
        }
        for workstream in std::mem::take(&mut self.workstreams) {
            files.extend(self.workstream_files(&workstream)?);
        }
        for repository in std::mem::take(&mut self.repositories) {
            files.extend(self.storage.new_repository_files(&repository)?);
        }
        for saved in std::mem::take(&mut self.runs) {
            let place = self.run_place(&saved.id, &moved)?;
            files.extend(self.run_files(saved, &place)?);
        }
        for (id, report) in std::mem::take(&mut self.reports) {
            let place = self.run_place(&id, &moved)?;
            self.replaced
                .push(place.current.join(storage::run::REPORT_FILE));
            files.push(FileChange::Write {
                path: place.target.join(storage::run::REPORT_FILE),
                content: storage::run::render(&report)?,
            });
        }
        for (id, outcome) in std::mem::take(&mut self.outcomes) {
            let current = self.storage.ticket(&id)?.folder().to_path_buf();
            let target = moved.get(&id).unwrap_or(&current);
            files.push(FileChange::Write {
                path: target.join(storage::outcome::FILE),
                content: storage::outcome::render(&outcome),
            });
            self.replaced.push(current.join(storage::outcome::FILE));
        }
        for (id, events) in std::mem::take(&mut self.events) {
            let folder = self.storage.ticket(&id)?.folder().to_path_buf();
            files.push(self.appended_history(&folder, &folder, &events)?);
        }
        let replaced = std::mem::take(&mut self.replaced);
        let replaced: Vec<&Path> = replaced.iter().map(PathBuf::as_path).collect();
        if let Some(path) = self.storage.git.first_uncommitted_of(&replaced)? {
            return Err(Error::UncommittedChanges(path));
        }
        self.storage.commit_files(&files, message)
    }

    fn ticket_files(&mut self, ticket: &Ticket, target: &Path) -> Result<Vec<FileChange>, Error> {
        let Ticket {
            id, fields, body, ..
        } = ticket;
        let current = match self.storage.ticket(id) {
            Ok(stored) => stored.folder().to_path_buf(),
            Err(Error::UnknownTicket(_)) => target.to_path_buf(),
            Err(error) => return Err(error),
        };
        let mut files = self.moves(&current, target, |_| true)?;
        files.push(self.written(&current, target, storage::ticket::FILE, fields, body)?);
        if let Some(events) = self.events.remove(id) {
            files.push(self.appended_history(&current, target, &events)?);
        }
        Ok(files)
    }

    fn workstream_files(&mut self, workstream: &Workstream) -> Result<Vec<FileChange>, Error> {
        let Workstream { id, fields, body } = workstream;
        let target = Shelf::for_closed(fields.status.is_closed()).workstream(id);
        let current = match self.storage.workstream(id) {
            Ok(stored) => stored.folder().to_path_buf(),
            Err(Error::UnknownWorkstream(_)) => target.clone(),
            Err(error) => return Err(error),
        };
        let closed_tickets = Shelf::Archive.workstream(id).join(TICKETS);
        let mut files = self.moves(&current, &target, |file| !file.starts_with(&closed_tickets))?;
        let file = storage::workstream::FILE;
        files.push(self.written(&current, &target, file, fields, body)?);
        Ok(files)
    }

    fn run_place(
        &self,
        id: &run::Id,
        moved: &BTreeMap<ticket::Id, PathBuf>,
    ) -> Result<RunPlace, Error> {
        let current = self.storage.run_folder(id)?;
        let target = match moved.get(&id.ticket) {
            Some(ticket) => storage::run::folder_in(ticket, id.number),
            None => current.clone(),
        };
        Ok(RunPlace { current, target })
    }

    fn run_files(&mut self, saved: SavedRun, place: &RunPlace) -> Result<Vec<FileChange>, Error> {
        let RunPlace { current, target } = place;
        let mut files = Vec::new();
        match saved.new_brief {
            Some(_) if self.storage.root().join(current).exists() => {
                return Err(Error::AlreadyExists(current.clone()));
            }
            Some(brief) => files.push(FileChange::Write {
                path: target.join(storage::run::BRIEF_FILE),
                content: brief.into_bytes(),
            }),
            None => self.replaced.push(current.join(storage::run::FILE)),
        }
        files.push(FileChange::Write {
            path: target.join(storage::run::FILE),
            content: storage::run::render(&saved.run)?,
        });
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
        &mut self,
        from: &Path,
        to: &Path,
        file: &str,
        fields: &impl Serialize,
        body: &str,
    ) -> Result<FileChange, Error> {
        self.replaced.push(from.join(file));
        Ok(FileChange::Write {
            path: to.join(file),
            content: document::render(fields, body)?.into_bytes(),
        })
    }

    fn appendable_history(&self, path: &Path) -> Result<Vec<u8>, Error> {
        let content = self.storage.history_content(path)?;
        history::Lines::parse(&content).complete(path)?;
        Ok(content)
    }

    fn appended_history(
        &mut self,
        from: &Path,
        to: &Path,
        events: &[Event],
    ) -> Result<FileChange, Error> {
        let current = from.join(history::FILE);
        self.replaced.push(current.clone());
        let mut content = self.appendable_history(&current)?;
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
