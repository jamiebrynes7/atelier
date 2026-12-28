use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::document::Document;
use crate::studio::error::{StudioError, UnreadableDocument};
use crate::studio::places::{Scope, TICKETS, archived, restored};
use crate::studio::tickets::{Edited, TICKET_FILE, TicketFilter, now};
use crate::studio::write::FileChange;
use crate::studio::{ARCHIVE, Studio, WORKSTREAMS};
use crate::ticket::fields::{TicketFields, Title};
use crate::ticket::id::TicketId;
use crate::workstream::id::WorkstreamId;
use crate::workstream::{Closing, Workstream, WorkstreamFields, WorkstreamStatus};

pub(crate) const WORKSTREAM_FILE: &str = "workstream.md";

#[derive(Debug)]
pub struct StoredWorkstream {
    pub workstream: Workstream,
    pub path: PathBuf,
}

#[derive(Debug, Default)]
pub struct WorkstreamListing {
    pub workstreams: Vec<ListedWorkstream>,
    pub unreadable: Vec<UnreadableDocument>,
}

#[derive(Debug)]
pub struct ListedWorkstream {
    pub stored: StoredWorkstream,
    pub open_tickets: Vec<TicketId>,
}

impl StoredWorkstream {
    pub(crate) fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(&self.path)
    }
}

impl Studio {
    pub fn add_workstream(
        &self,
        title: Title,
        body: String,
    ) -> Result<StoredWorkstream, StudioError> {
        let lock = self.lock()?;
        let folders = self.workstream_folders(Scope::Everywhere)?;
        let id = loop {
            let id = WorkstreamId::random()?;
            if !folders.iter().any(|folder| id.may_name(folder)) {
                break id;
            }
        };
        let path = Path::new(WORKSTREAMS)
            .join(id.folder_name(&title))
            .join(WORKSTREAM_FILE);
        let message = format!("workstream: add {id} {title}");
        let workstream = Document {
            fields: WorkstreamFields {
                id,
                title,
                status: WorkstreamStatus::Open,
                created_at: now()?,
            },
            body,
        };
        let stored = StoredWorkstream { workstream, path };
        let change = self.workstream_write(&stored, stored.folder())?;
        self.commit(&lock, &[change], &message)?;
        Ok(stored)
    }

    pub fn rename_workstream(
        &self,
        id: &WorkstreamId,
        title: Title,
    ) -> Result<(StoredWorkstream, Edited), StudioError> {
        let lock = self.lock()?;
        let mut stored = self.workstream(id)?;
        if stored.workstream.fields.title == title {
            return Ok((stored, Edited::Unchanged));
        }
        stored.workstream.fields.title = title;
        let change = self.workstream_write(&stored, stored.folder())?;
        self.commit(&lock, &[change], &format!("workstream: rename {id}"))?;
        Ok((stored, Edited::Changed))
    }

    pub fn close_workstream(
        &self,
        id: &WorkstreamId,
        closing: Closing,
    ) -> Result<StoredWorkstream, StudioError> {
        let lock = self.lock()?;
        let mut stored = self.workstream(id)?;
        let status = stored.workstream.fields.status;
        if status != WorkstreamStatus::Open {
            return Err(StudioError::WorkstreamClosed {
                id: id.clone(),
                status,
            });
        }
        let tickets = self.open_tickets_in(stored.folder())?;
        if !tickets.is_empty() {
            return Err(StudioError::OpenTickets {
                id: id.clone(),
                tickets,
            });
        }
        stored.workstream.fields.status = closing.into();
        let folder = archived(stored.folder());
        let mut changes = self.moves(stored.folder(), &folder)?;
        changes.push(self.workstream_write(&stored, &folder)?);
        let status = stored.workstream.fields.status;
        self.commit(&lock, &changes, &format!("workstream: mark {id} {status}"))?;
        self.workstream(id)
    }

    pub fn reopen_workstream(&self, id: &WorkstreamId) -> Result<StoredWorkstream, StudioError> {
        let lock = self.lock()?;
        let stored = self.workstream(id)?;
        let changes = match stored.folder().file_name() {
            Some(name) if stored.workstream.fields.status != WorkstreamStatus::Open => {
                self.reopening(name)?
            }
            _ => return Err(StudioError::WorkstreamNotClosed(id.clone())),
        };
        self.commit(&lock, &changes, &format!("workstream: reopen {id}"))?;
        self.workstream(id)
    }

    pub(crate) fn reopening(&self, name: &OsStr) -> Result<Vec<FileChange>, StudioError> {
        let folder = Path::new(ARCHIVE).join(WORKSTREAMS).join(name);
        let Some(workstream) = self.read_workstream(&folder)?.transpose()? else {
            return Ok(Vec::new());
        };
        let mut stored = StoredWorkstream {
            workstream,
            path: folder.join(WORKSTREAM_FILE),
        };
        stored.workstream.fields.status = WorkstreamStatus::Open;
        let open = restored(&folder);
        let tickets = folder.join(TICKETS);
        let mut changes = self.moves(&folder, open)?;
        changes.retain(
            |change| !matches!(change, FileChange::Move { from, .. } if from.starts_with(&tickets)),
        );
        changes.push(self.workstream_write(&stored, open)?);
        Ok(changes)
    }

    pub fn workstream(&self, id: &WorkstreamId) -> Result<StoredWorkstream, StudioError> {
        let mut matching = Vec::new();
        let mut unreadable = None;
        for folder in self.workstream_folders(Scope::Everywhere)? {
            if !id.may_name(&folder) {
                continue;
            }
            match self.read_workstream(&folder)? {
                Some(Ok(workstream)) if workstream.fields.id == *id => {
                    matching.push(StoredWorkstream {
                        workstream,
                        path: folder.join(WORKSTREAM_FILE),
                    });
                }
                Some(Err(error)) => unreadable = Some(error),
                Some(Ok(_)) | None => {}
            }
        }
        if matching.len() > 1 {
            return Err(StudioError::DuplicateWorkstream {
                id: id.clone(),
                paths: matching.into_iter().map(|stored| stored.path).collect(),
            });
        }
        matching.pop().ok_or_else(|| match unreadable {
            Some(error) => error.into(),
            None => StudioError::UnknownWorkstream(id.clone()),
        })
    }

    pub fn workstreams(&self, include_archived: bool) -> Result<WorkstreamListing, StudioError> {
        let scope = match include_archived {
            true => Scope::Everywhere,
            false => Scope::Open,
        };
        let mut listing = WorkstreamListing::default();
        let tickets = self.tickets(&TicketFilter::default())?.tickets;
        for folder in self.workstream_folders(scope)? {
            match self.read_workstream(&folder)? {
                Some(Ok(workstream)) => listing.workstreams.push(ListedWorkstream {
                    open_tickets: tickets
                        .iter()
                        .filter(|ticket| ticket.workstream.as_ref() == Some(&workstream.fields.id))
                        .map(|ticket| ticket.ticket.fields.id.clone())
                        .collect(),
                    stored: StoredWorkstream {
                        workstream,
                        path: folder.join(WORKSTREAM_FILE),
                    },
                }),
                Some(Err(error)) => listing.unreadable.push(error),
                None => {}
            }
        }
        listing.workstreams.sort_by(|a, b| {
            let (a, b) = (&a.stored.workstream.fields, &b.stored.workstream.fields);
            (a.created_at, &a.id).cmp(&(b.created_at, &b.id))
        });
        Ok(listing)
    }

    pub(crate) fn workstream_in(&self, name: &OsStr) -> Result<Workstream, StudioError> {
        let open = Path::new(WORKSTREAMS).join(name);
        for folder in [open.clone(), archived(&open)] {
            if let Some(workstream) = self.read_workstream(&folder)? {
                return Ok(workstream?);
            }
        }
        Err(StudioError::NoWorkstreamFile(open.join(WORKSTREAM_FILE)))
    }

    pub(crate) fn read_workstream(
        &self,
        folder: &Path,
    ) -> Result<Option<Result<Workstream, UnreadableDocument>>, StudioError> {
        self.read_document::<WorkstreamFields>(folder, WORKSTREAM_FILE)
    }

    fn workstream_write(
        &self,
        stored: &StoredWorkstream,
        folder: &Path,
    ) -> Result<FileChange, StudioError> {
        if self.git.has_uncommitted_changes(&stored.path)? {
            return Err(StudioError::UncommittedChanges(stored.path.clone()));
        }
        Ok(FileChange::Write {
            path: folder.join(WORKSTREAM_FILE),
            content: stored.workstream.render()?.into_bytes(),
        })
    }

    fn open_tickets_in(&self, workstream: &Path) -> Result<Vec<TicketId>, StudioError> {
        let tickets = workstream.join(TICKETS);
        let mut open = Vec::new();
        for folder in self.ticket_folders(Scope::Open)? {
            if !folder.starts_with(&tickets) {
                continue;
            }
            if let Some(ticket) = self.read_document::<TicketFields>(&folder, TICKET_FILE)? {
                open.push(ticket?.fields.id);
            }
        }
        Ok(open)
    }
}
