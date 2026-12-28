use std::collections::{BTreeSet, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::domain::ticket::{Fields, Home, Id, Ticket};
use crate::domain::workstream;
use crate::storage::document::{Document, Malformed};
use crate::storage::error::{Error, Unreadable};
use crate::storage::place::{Scope, WORKSTREAMS, is_archived, may_name, workstream_folder_name};
use crate::storage::{Storage, workstream as workstream_files};

pub(crate) const FILE: &str = "ticket.md";

#[derive(Debug)]
pub struct Stored {
    pub ticket: Ticket,
    pub path: PathBuf,
}

impl Stored {
    pub(crate) fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(&self.path)
    }
}

#[derive(Debug, Default)]
pub struct Listing {
    pub tickets: Vec<Stored>,
    pub unreadable: Vec<Unreadable>,
}

impl Listing {
    pub fn open(&self) -> Open<'_> {
        let is_open = |path: &Path| !is_archived(path);
        Open {
            ids: self
                .tickets
                .iter()
                .filter(|stored| is_open(&stored.path))
                .map(|stored| &stored.ticket.fields.id)
                .collect(),
            unreadable_folders: self
                .unreadable
                .iter()
                .map(|unreadable| unreadable.path.as_path())
                .filter(|path| is_open(path) && path.ends_with(FILE))
                .filter_map(Path::parent)
                .collect(),
        }
    }
}

#[derive(Debug)]
pub struct Open<'a> {
    ids: BTreeSet<&'a Id>,
    unreadable_folders: Vec<&'a Path>,
}

impl Open<'_> {
    pub fn may_contain(&self, id: &Id) -> bool {
        self.ids.contains(id)
            || self
                .unreadable_folders
                .iter()
                .any(|folder| may_name(id.as_str(), folder))
    }
}

impl Storage {
    pub fn ticket(&self, id: &Id) -> Result<Stored, Error> {
        let mut matching = Vec::new();
        let mut unreadable = None;
        for folder in self.ticket_folders(Scope::Everywhere)? {
            if !may_name(id.as_str(), &folder) {
                continue;
            }
            match self.read_ticket(&folder)? {
                Some(Ok(document)) if document.fields.id == *id => {
                    matching.push((folder, document))
                }
                Some(Err(error)) => unreadable = Some(error),
                Some(Ok(_)) | None => {}
            }
        }
        if matching.len() > 1 {
            return Err(Error::DuplicateTicket {
                id: id.clone(),
                paths: matching
                    .into_iter()
                    .map(|(folder, _)| folder.join(FILE))
                    .collect(),
            });
        }
        let Some((folder, Document { fields, body })) = matching.pop() else {
            return Err(match unreadable {
                Some(error) => error.into(),
                None => Error::UnknownTicket(id.clone()),
            });
        };
        let home = match workstream_folder_name(&folder) {
            Some(name) => Home::Workstream(self.workstream_in(name)?.fields.id),
            None => Home::Inbox,
        };
        Ok(Stored {
            path: folder.join(FILE),
            ticket: Ticket { fields, home, body },
        })
    }

    pub fn tickets(&self, scope: Scope) -> Result<Listing, Error> {
        let mut listing = Listing::default();
        let mut workstreams = HashMap::<OsString, workstream::Id>::new();
        for folder in self.workstream_folders(scope)? {
            let Some(name) = folder.file_name() else {
                continue;
            };
            match self.read_workstream(&folder)? {
                Some(Ok(workstream)) => {
                    workstreams.insert(name.to_owned(), workstream.fields.id);
                }
                Some(Err(error)) => listing.unreadable.push(error),
                None => {}
            }
        }
        for folder in self.ticket_folders(scope)? {
            let path = folder.join(FILE);
            let Document { fields, body } = match self.read_ticket(&folder)? {
                Some(Ok(document)) => document,
                Some(Err(error)) => {
                    listing.unreadable.push(error);
                    continue;
                }
                None => continue,
            };
            let home = match workstream_folder_name(&folder) {
                None => Home::Inbox,
                Some(name) => match workstreams.get(name) {
                    Some(id) => Home::Workstream(id.clone()),
                    None => {
                        let file = Path::new(WORKSTREAMS)
                            .join(name)
                            .join(workstream_files::FILE);
                        listing.unreadable.push(Unreadable {
                            path,
                            reason: Malformed::UnknownWorkstream(file),
                        });
                        continue;
                    }
                },
            };
            let ticket = Ticket { fields, home, body };
            listing.tickets.push(Stored { ticket, path });
        }
        Ok(listing)
    }

    pub fn may_be_open(&self, id: &Id) -> Result<bool, Error> {
        for folder in self.ticket_folders(Scope::Open)? {
            if !may_name(id.as_str(), &folder) {
                continue;
            }
            match self.read_ticket(&folder)? {
                Some(Ok(ticket)) if ticket.fields.id != *id => {}
                Some(_) => return Ok(true),
                None => {}
            }
        }
        Ok(false)
    }

    pub(crate) fn unused_ticket_id(&self) -> Result<Id, Error> {
        let folders = self.ticket_folders(Scope::Everywhere)?;
        loop {
            let id = Id::random()?;
            if !folders.iter().any(|folder| may_name(id.as_str(), folder)) {
                return Ok(id);
            }
        }
    }

    pub(crate) fn read_ticket(
        &self,
        folder: &Path,
    ) -> Result<Option<Result<Document<Fields>, Unreadable>>, Error> {
        let matches = |fields: &Fields| may_name(fields.id.as_str(), folder);
        self.read_document(&folder.join(FILE), matches)
    }
}
