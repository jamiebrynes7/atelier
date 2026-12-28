use std::collections::{BTreeSet, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::studio::error::{StudioError, UnreadableDocument};
use crate::studio::history::HISTORY_FILE;
use crate::studio::places::{Scope, is_archived, workstream_folder_name};
use crate::studio::write::{FileChange, WriteLock};
use crate::studio::{INBOX, Studio};
use crate::ticket::fields::TicketFields;
use crate::ticket::history::{Event, EventKind};
use crate::ticket::id::TicketId;
use crate::ticket::{self, Ticket};
use crate::workstream::id::WorkstreamId;

pub(crate) const TICKET_FILE: &str = "ticket.md";

#[derive(Debug)]
pub struct StoredTicket {
    pub ticket: Ticket,
    pub path: PathBuf,
    pub workstream: Option<WorkstreamId>,
    pub open_blockers: BTreeSet<TicketId>,
}

#[derive(Debug, Default)]
pub struct TicketListing {
    pub tickets: Vec<StoredTicket>,
    pub unreadable: Vec<UnreadableDocument>,
}

#[derive(Debug, Clone, Default)]
pub struct TicketFilter {
    pub include_archived: bool,
    pub workstream: Option<WorkstreamId>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edited {
    Changed,
    Unchanged,
}

#[derive(Debug, Default)]
struct OpenTickets {
    ids: BTreeSet<TicketId>,
    unreadable: Vec<PathBuf>,
}

impl OpenTickets {
    fn blocking(&self, fields: &TicketFields) -> BTreeSet<TicketId> {
        if fields.status.is_closed() {
            return BTreeSet::new();
        }
        fields
            .blockers
            .iter()
            .filter(|&id| self.contains(id))
            .cloned()
            .collect()
    }

    fn contains(&self, id: &TicketId) -> bool {
        self.ids.contains(id) || self.unreadable.iter().any(|folder| id.may_name(folder))
    }
}

impl TicketFilter {
    fn matches(&self, stored: &StoredTicket) -> bool {
        let in_workstream = self.workstream.is_none() || self.workstream == stored.workstream;
        in_workstream
            && self
                .text
                .as_ref()
                .is_none_or(|text| stored.ticket.mentions(text))
    }
}

impl StoredTicket {
    pub(crate) fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(&self.path)
    }
}

impl Studio {
    pub fn add_ticket(&self, args: ticket::CreateArgs) -> Result<StoredTicket, StudioError> {
        let lock = self.lock()?;
        let folders = self.ticket_folders(Scope::Everywhere)?;
        let id = loop {
            let id = TicketId::random()?;
            if !folders.iter().any(|folder| id.may_name(folder)) {
                break id;
            }
        };
        let folder = Path::new(INBOX).join(id.folder_name(&args.title));
        let created_at = now()?;
        let stored = StoredTicket {
            ticket: Ticket::draft(id, created_at, args),
            path: folder.join(TICKET_FILE),
            workstream: None,
            open_blockers: BTreeSet::new(),
        };
        let created = Event {
            time: created_at,
            kind: EventKind::Created,
        };
        let fields = &stored.ticket.fields;
        let message = format!("ticket: add {} {}", fields.id, fields.title);
        self.commit_ticket(&lock, &stored, Some(created), &message)?;
        Ok(stored)
    }

    pub fn edit_ticket(
        &self,
        id: &TicketId,
        args: ticket::EditArgs,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        self.change_ticket(id, &format!("ticket: edit {id}"), |stored| {
            stored.ticket.edit(args);
            Ok(())
        })
    }

    pub(crate) fn change_ticket(
        &self,
        id: &TicketId,
        message: &str,
        change: impl FnOnce(&mut StoredTicket) -> Result<(), StudioError>,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let lock = self.lock()?;
        let mut stored = self.ticket(id)?;
        let before = stored.ticket.fields.clone();
        change(&mut stored)?;
        if stored.ticket.fields == before {
            return Ok((stored, Edited::Unchanged));
        }
        let event = match before.status == stored.ticket.fields.status {
            true => None,
            false => Some(Event::status_changed(
                now()?,
                before.status,
                stored.ticket.fields.status,
            )),
        };
        self.commit_ticket(&lock, &stored, event, message)?;
        Ok((self.ticket(id)?, Edited::Changed))
    }

    pub(crate) fn commit_ticket(
        &self,
        lock: &WriteLock,
        stored: &StoredTicket,
        event: Option<Event>,
        message: &str,
    ) -> Result<(), StudioError> {
        let changes = self.ticket_changes(stored, stored.folder(), event)?;
        self.commit(lock, &changes, message)
    }

    pub(crate) fn ticket_changes(
        &self,
        stored: &StoredTicket,
        folder: &Path,
        event: Option<Event>,
    ) -> Result<Vec<FileChange>, StudioError> {
        if self.git.has_uncommitted_changes(&stored.path)? {
            return Err(StudioError::UncommittedChanges(stored.path.clone()));
        }
        let history = event
            .map(|event| self.appended_history(&event, stored.folder()))
            .transpose()?;
        let mut changes = match folder == stored.folder() {
            true => Vec::new(),
            false => self.moves(stored.folder(), folder)?,
        };
        changes.push(FileChange::Write {
            path: folder.join(TICKET_FILE),
            content: stored.ticket.render()?.into_bytes(),
        });
        if let Some(content) = history {
            changes.push(FileChange::Write {
                path: folder.join(HISTORY_FILE),
                content,
            });
        }
        Ok(changes)
    }

    pub(crate) fn moves(&self, from: &Path, to: &Path) -> Result<Vec<FileChange>, StudioError> {
        if self.git.has_unfinished_work_in(from)? {
            return Err(StudioError::UncommittedChanges(from.to_path_buf()));
        }
        let files = self.git.tracked_files(from)?;
        Ok(files
            .into_iter()
            .filter_map(|file| {
                let to = to.join(file.strip_prefix(from).ok()?);
                Some(FileChange::Move { from: file, to })
            })
            .collect())
    }

    pub fn ticket(&self, id: &TicketId) -> Result<StoredTicket, StudioError> {
        let folders = self.ticket_folders(Scope::Everywhere)?;
        let mut matching = Vec::new();
        let mut unreadable = None;
        for folder in folders.iter().filter(|folder| id.may_name(folder)) {
            match self.read_document::<TicketFields>(folder, TICKET_FILE)? {
                Some(Ok(ticket)) if ticket.fields.id == *id => matching.push((folder, ticket)),
                Some(Err(error)) => unreadable = Some(error),
                Some(Ok(_)) | None => {}
            }
        }
        if matching.len() > 1 {
            return Err(StudioError::DuplicateTicket {
                id: id.clone(),
                paths: matching
                    .into_iter()
                    .map(|(folder, _)| folder.join(TICKET_FILE))
                    .collect(),
            });
        }
        let Some((folder, ticket)) = matching.pop() else {
            return Err(match unreadable {
                Some(error) => error.into(),
                None => StudioError::UnknownTicket(id.clone()),
            });
        };
        let workstream = match workstream_folder_name(folder) {
            Some(name) => Some(self.workstream_in(name)?.fields.id),
            None => None,
        };
        let blockers = &ticket.fields.blockers;
        let candidates = folders.iter().filter(|folder| {
            !is_archived(folder) && blockers.iter().any(|blocker| blocker.may_name(folder))
        });
        let open_blockers = self.open_tickets(candidates)?.blocking(&ticket.fields);
        Ok(StoredTicket {
            path: folder.join(TICKET_FILE),
            ticket,
            workstream,
            open_blockers,
        })
    }

    fn open_tickets<'a>(
        &self,
        folders: impl Iterator<Item = &'a PathBuf>,
    ) -> Result<OpenTickets, StudioError> {
        let mut open = OpenTickets::default();
        for folder in folders {
            match self.read_document::<TicketFields>(folder, TICKET_FILE)? {
                Some(Ok(ticket)) => {
                    open.ids.insert(ticket.fields.id);
                }
                Some(Err(_)) => open.unreadable.push(folder.clone()),
                None => {}
            }
        }
        Ok(open)
    }

    pub fn tickets(&self, filter: &TicketFilter) -> Result<TicketListing, StudioError> {
        let scope = match filter.include_archived {
            true => Scope::Everywhere,
            false => Scope::Open,
        };
        let mut listing = TicketListing::default();
        let mut open = OpenTickets::default();
        let mut workstreams = HashMap::<OsString, WorkstreamId>::new();
        for folder in self.workstream_folders(scope)? {
            match self.read_workstream(&folder)? {
                Some(Ok(workstream)) => {
                    if let Some(name) = folder.file_name() {
                        workstreams.insert(name.to_owned(), workstream.fields.id);
                    }
                }
                Some(Err(error)) => listing.unreadable.push(error),
                None => {}
            }
        }
        for folder in self.ticket_folders(scope)? {
            match self.read_document::<TicketFields>(&folder, TICKET_FILE)? {
                Some(Ok(ticket)) => {
                    if !is_archived(&folder) {
                        open.ids.insert(ticket.fields.id.clone());
                    }
                    listing.tickets.push(StoredTicket {
                        ticket,
                        path: folder.join(TICKET_FILE),
                        workstream: workstream_folder_name(&folder)
                            .and_then(|name| workstreams.get(name).cloned()),
                        open_blockers: BTreeSet::new(),
                    });
                }
                Some(Err(error)) => {
                    if !is_archived(&folder) {
                        open.unreadable.push(folder);
                    }
                    listing.unreadable.push(error);
                }
                None => {}
            }
        }
        listing.tickets.retain(|stored| filter.matches(stored));
        for stored in &mut listing.tickets {
            stored.open_blockers = open.blocking(&stored.ticket.fields);
        }
        listing.tickets.sort_by(|a, b| {
            let (a, b) = (&a.ticket.fields, &b.ticket.fields);
            (a.priority, a.created_at, &a.id).cmp(&(b.priority, b.created_at, &b.id))
        });
        Ok(listing)
    }
}

pub(crate) fn now() -> Result<Timestamp, jiff::Error> {
    Timestamp::from_second(Timestamp::now().as_second())
}
