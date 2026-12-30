use std::path::{Path, PathBuf};

use crate::domain::ticket::{self, Home};
use crate::domain::workstream::{Fields, Id, Workstream};
use crate::storage::document::{Document, Malformed};
use crate::storage::error::{Error, Readable, Unreadable};
use crate::storage::place::{Scope, Shelf};
use crate::storage::{self, Storage};

pub(crate) const FILE: &str = "workstream.md";

#[derive(Debug)]
pub struct Stored {
    pub workstream: Workstream,
    pub path: PathBuf,
}

impl Stored {
    pub(crate) fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(&self.path)
    }
}

#[derive(Debug, Default)]
pub struct Listing {
    pub workstreams: Vec<Stored>,
    pub unreadable: Vec<Unreadable>,
}

impl Storage {
    pub fn workstream(&self, id: &Id) -> Result<Stored, Error> {
        let mut found = Vec::new();
        for shelf in Shelf::ALL {
            let path = shelf.workstream(id).join(FILE);
            if let Some(document) = self.read_document::<Fields>(&path)? {
                found.push((path, document));
            }
        }
        if found.len() > 1 {
            return Err(Error::DuplicateWorkstream {
                id: id.clone(),
                paths: found.into_iter().map(|(path, _)| path).collect(),
            });
        }
        let Some((path, document)) = found.pop() else {
            return Err(Error::UnknownWorkstream(id.clone()));
        };
        let Document { fields, body } = document?;
        Ok(Stored {
            workstream: Workstream {
                id: id.clone(),
                fields,
                body,
            },
            path,
        })
    }

    pub fn workstreams(&self, scope: Scope) -> Result<Listing, Error> {
        self.readable_workstreams(scope)?.complete()
    }

    pub(crate) fn readable_workstreams(&self, scope: Scope) -> Result<Readable<Listing>, Error> {
        let mut listing = Listing::default();
        let mut hidden = Vec::new();
        for shelf in scope.shelves() {
            for folder in self.readable_folders_in(&shelf.workstreams(), &mut hidden)? {
                let path = folder.path.join(FILE);
                let Some(document) = self.read_document(&path)? else {
                    continue;
                };
                match (folder.id, document) {
                    (Ok(id), Ok(Document { fields, body })) => listing.workstreams.push(Stored {
                        workstream: Workstream { id, fields, body },
                        path,
                    }),
                    (Err(invalid), _) => listing.unreadable.push(Unreadable {
                        path,
                        reason: Malformed::NotNamedById(invalid),
                    }),
                    (Ok(_), Err(error)) => listing.unreadable.push(error),
                }
            }
        }
        Ok(Readable { listing, hidden })
    }

    pub fn open_tickets_in(&self, id: &Id) -> Result<Vec<ticket::Id>, Error> {
        let mut open = Vec::new();
        let tickets = Shelf::Open.tickets(&Home::Workstream(id.clone()));
        for folder in self.folders_in(&tickets)? {
            let path = folder.path.join(storage::ticket::FILE);
            if !self.root.join(&path).is_file() {
                continue;
            }
            open.push(folder.id.map_err(|invalid| Unreadable {
                path,
                reason: Malformed::NotNamedById(invalid),
            })?);
        }
        Ok(open)
    }

    pub(crate) fn has_tickets(&self, shelf: Shelf, id: &Id) -> Result<bool, Error> {
        let tickets = shelf.tickets(&Home::Workstream(id.clone()));
        let folders = self.folders_in::<ticket::Id, _>(&tickets)?;
        Ok(folders.iter().any(|folder| {
            let path = folder.path.join(storage::ticket::FILE);
            self.root.join(path).is_file()
        }))
    }

    pub(crate) fn unused_workstream_id(&self) -> Result<Id, Error> {
        loop {
            let id = Id::random()?;
            let is_used = |shelf: Shelf| self.root.join(shelf.workstream(&id)).exists();
            if !Shelf::ALL.into_iter().any(is_used) {
                return Ok(id);
            }
        }
    }
}
