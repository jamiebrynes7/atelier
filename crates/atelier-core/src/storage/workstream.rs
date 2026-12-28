use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::domain::ticket;
use crate::domain::workstream::{Fields, Id, Workstream};
use crate::storage::Storage;
use crate::storage::document::Document;
use crate::storage::error::{Error, Unreadable};
use crate::storage::place::{Scope, TICKETS, WORKSTREAMS, filed, may_name};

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
        let mut matching = Vec::new();
        let mut unreadable = None;
        for folder in self.workstream_folders(Scope::Everywhere)? {
            if !may_name(id.as_str(), &folder) {
                continue;
            }
            match self.read_workstream(&folder)? {
                Some(Ok(workstream)) if workstream.fields.id == *id => matching.push(Stored {
                    workstream,
                    path: folder.join(FILE),
                }),
                Some(Err(error)) => unreadable = Some(error),
                Some(Ok(_)) | None => {}
            }
        }
        if matching.len() > 1 {
            return Err(Error::DuplicateWorkstream {
                id: id.clone(),
                paths: matching.into_iter().map(|stored| stored.path).collect(),
            });
        }
        matching.pop().ok_or_else(|| match unreadable {
            Some(error) => error.into(),
            None => Error::UnknownWorkstream(id.clone()),
        })
    }

    pub fn workstreams(&self, scope: Scope) -> Result<Listing, Error> {
        let mut listing = Listing::default();
        for folder in self.workstream_folders(scope)? {
            match self.read_workstream(&folder)? {
                Some(Ok(workstream)) => listing.workstreams.push(Stored {
                    workstream,
                    path: folder.join(FILE),
                }),
                Some(Err(error)) => listing.unreadable.push(error),
                None => {}
            }
        }
        Ok(listing)
    }

    pub fn open_tickets_in(&self, id: &Id) -> Result<Vec<ticket::Id>, Error> {
        let tickets = filed(self.workstream(id)?.folder(), false).join(TICKETS);
        let mut open = Vec::new();
        for folder in self.ticket_folders(Scope::Open)? {
            if !folder.starts_with(&tickets) {
                continue;
            }
            if let Some(ticket) = self.read_ticket(&folder)? {
                open.push(ticket?.fields.id);
            }
        }
        Ok(open)
    }

    pub(crate) fn unused_workstream_id(&self) -> Result<Id, Error> {
        let folders = self.workstream_folders(Scope::Everywhere)?;
        loop {
            let id = Id::random()?;
            if !folders.iter().any(|folder| may_name(id.as_str(), folder)) {
                return Ok(id);
            }
        }
    }

    pub(crate) fn workstream_in(&self, name: &OsStr) -> Result<Workstream, Error> {
        let open = Path::new(WORKSTREAMS).join(name);
        for closed in [false, true] {
            if let Some(workstream) = self.read_workstream(&filed(&open, closed))? {
                return Ok(workstream?);
            }
        }
        Err(Error::NoWorkstreamFile(open.join(FILE)))
    }

    pub(crate) fn read_workstream(
        &self,
        folder: &Path,
    ) -> Result<Option<Result<Workstream, Unreadable>>, Error> {
        let matches = |fields: &Fields| may_name(fields.id.as_str(), folder);
        let document = self.read_document(&folder.join(FILE), matches)?;
        Ok(document.map(|read| read.map(|Document { fields, body }| Workstream { fields, body })))
    }
}
