use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::domain::ticket::{Fields, Home, Id, Ticket};
use crate::domain::workstream;
use crate::storage::document::{Document, Malformed};
use crate::storage::error::{Error, Readable, Unreadable};
use crate::storage::place::{Folder, Scope, Shelf};
use crate::storage::{self, Storage};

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

#[derive(Debug)]
pub struct Damaged {
    pub id: Option<Id>,
    pub reason: Unreadable,
}

impl Damaged {
    fn unnamed(path: PathBuf, reason: Malformed) -> Self {
        Self {
            id: None,
            reason: Unreadable { path, reason },
        }
    }
}

#[derive(Debug, Default)]
pub struct Listing {
    pub tickets: Vec<Stored>,
    pub open: BTreeSet<Id>,
    pub damaged: Vec<Damaged>,
}

impl Storage {
    pub fn ticket(&self, id: &Id) -> Result<Stored, Error> {
        let mut found = Vec::new();
        for (folder, home) in self.possible_folders(id, Scope::Everywhere)? {
            let path = folder.join(FILE);
            if let Some(document) = self.read_document::<Fields>(&path)? {
                found.push((path, home, document));
            }
        }
        if found.len() > 1 {
            return Err(Error::DuplicateTicket {
                id: id.clone(),
                paths: found.into_iter().map(|(path, _, _)| path).collect(),
            });
        }
        let Some((path, home, document)) = found.pop() else {
            return Err(Error::UnknownTicket(id.clone()));
        };
        let Document { fields, body } = document?;
        Ok(Stored {
            ticket: Ticket {
                id: id.clone(),
                home,
                fields,
                body,
            },
            path,
        })
    }

    pub fn tickets(&self, scope: Scope) -> Result<Listing, Error> {
        self.readable_tickets(scope)?.complete()
    }

    pub(crate) fn readable_tickets(&self, scope: Scope) -> Result<Readable<Listing>, Error> {
        let mut listing = Listing::default();
        let mut hidden = Vec::new();
        for &shelf in scope.shelves() {
            let mut homes = vec![Home::Inbox];
            let workstreams = shelf.workstreams();
            for workstream in
                self.readable_folders_in::<workstream::Id, _>(&workstreams, &mut hidden)?
            {
                let path = workstream.path.join(storage::workstream::FILE);
                match workstream.id {
                    Ok(id) => homes.push(Home::Workstream(id)),
                    Err(invalid) if self.root.join(&path).is_file() => {
                        let reason = Malformed::NotNamedById(invalid);
                        listing.damaged.push(Damaged::unnamed(path, reason));
                    }
                    Err(_) => {}
                }
            }
            for home in homes {
                for folder in self.readable_folders_in(&shelf.tickets(&home), &mut hidden)? {
                    self.list_ticket(&mut listing, shelf, &home, folder)?;
                }
            }
        }
        Ok(Readable { listing, hidden })
    }

    fn list_ticket(
        &self,
        listing: &mut Listing,
        shelf: Shelf,
        home: &Home,
        folder: Folder<Id>,
    ) -> Result<(), Error> {
        let path = folder.path.join(FILE);
        let Some(document) = self.read_document(&path)? else {
            return Ok(());
        };
        let id = match folder.id {
            Ok(id) => id,
            Err(invalid) => {
                let reason = Malformed::NotNamedById(invalid);
                listing.damaged.push(Damaged::unnamed(path, reason));
                return Ok(());
            }
        };
        if shelf == Shelf::Open {
            listing.open.insert(id.clone());
        }
        match document {
            Ok(Document { fields, body }) => listing.tickets.push(Stored {
                ticket: Ticket {
                    id,
                    home: home.clone(),
                    fields,
                    body,
                },
                path,
            }),
            Err(reason) => listing.damaged.push(Damaged {
                id: Some(id),
                reason,
            }),
        }
        Ok(())
    }

    pub fn is_open(&self, id: &Id) -> Result<bool, Error> {
        let folders = self.possible_folders(id, Scope::Open)?;
        Ok(folders
            .iter()
            .any(|(folder, _)| self.root.join(folder).join(FILE).is_file()))
    }

    pub(crate) fn unused_ticket_id(&self) -> Result<Id, Error> {
        loop {
            let id = Id::random()?;
            let folders = self.possible_folders(&id, Scope::Everywhere)?;
            if !folders
                .iter()
                .any(|(folder, _)| self.root.join(folder).exists())
            {
                return Ok(id);
            }
        }
    }

    fn possible_folders(&self, id: &Id, scope: Scope) -> Result<Vec<(PathBuf, Home)>, Error> {
        let mut folders = Vec::new();
        for &shelf in scope.shelves() {
            folders.push((shelf.ticket(&Home::Inbox, id), Home::Inbox));
            for workstream in self.folders_in(&shelf.workstreams())? {
                if let Ok(workstream) = workstream.id {
                    let home = Home::Workstream(workstream);
                    folders.push((shelf.ticket(&home, id), home));
                }
            }
        }
        Ok(folders)
    }
}
