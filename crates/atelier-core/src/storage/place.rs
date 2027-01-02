use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use crate::domain::id;
use crate::domain::ticket::{self, Home, Ticket};
use crate::domain::workstream;
use crate::storage::Storage;
use crate::storage::error::{AtPath, Error, Unreadable};

pub(crate) const INBOX: &str = "inbox";
pub(crate) const WORKSTREAMS: &str = "workstreams";
pub(crate) const TICKETS: &str = "tickets";
const ARCHIVE: &str = "archive";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    Open,
    Archive,
}

impl Shelf {
    pub(crate) const ALL: [Self; 2] = [Self::Open, Self::Archive];

    pub(crate) fn for_closed(closed: bool) -> Self {
        match closed {
            true => Self::Archive,
            false => Self::Open,
        }
    }

    pub(crate) fn of(ticket: &Ticket) -> Self {
        Self::for_closed(ticket.fields.status.is_closed())
    }

    pub(crate) fn inbox(self) -> PathBuf {
        self.root().join(INBOX)
    }

    pub(crate) fn workstreams(self) -> PathBuf {
        self.root().join(WORKSTREAMS)
    }

    pub(crate) fn workstream(self, id: &workstream::Id) -> PathBuf {
        self.workstreams().join(id.as_str())
    }

    pub(crate) fn tickets(self, home: &Home) -> PathBuf {
        match home {
            Home::Inbox => self.inbox(),
            Home::Workstream(id) => self.workstream(id).join(TICKETS),
        }
    }

    pub(crate) fn ticket(self, home: &Home, id: &ticket::Id) -> PathBuf {
        self.tickets(home).join(id.as_str())
    }

    fn root(self) -> &'static Path {
        Path::new(match self {
            Self::Open => "",
            Self::Archive => ARCHIVE,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Open,
    Archived,
    Everywhere,
}

impl Scope {
    pub(crate) fn shelves(self) -> &'static [Shelf] {
        match self {
            Self::Open => &[Shelf::Open],
            Self::Archived => &[Shelf::Archive],
            Self::Everywhere => &Shelf::ALL,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Folder<I, E = id::Invalid> {
    pub(crate) path: PathBuf,
    pub(crate) id: Result<I, E>,
}

#[derive(Debug)]
pub(crate) struct TicketFolder {
    pub(crate) id: ticket::Id,
    pub(crate) home: Home,
    pub(crate) path: PathBuf,
}

impl Storage {
    pub(crate) fn folders_in<I: FromStr<Err = E>, E>(
        &self,
        parent: &Path,
    ) -> Result<Vec<Folder<I, E>>, Error> {
        let entries = match fs::read_dir(self.root.join(parent)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.at_path(parent)?,
        };
        let mut folders = Vec::new();
        for entry in entries {
            let entry = entry.at_path(parent)?;
            if !entry.file_type().at_path(parent)?.is_dir() {
                continue;
            }
            let name = entry.file_name();
            folders.push(Folder {
                id: name.to_string_lossy().parse(),
                path: parent.join(name),
            });
        }
        folders.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(folders)
    }

    pub(crate) fn readable_folders_in<I: FromStr<Err = E>, E>(
        &self,
        parent: &Path,
        hidden: &mut Vec<Unreadable>,
    ) -> Result<Vec<Folder<I, E>>, Error> {
        self.folders_in(parent).or_else(|error| {
            hidden.push(error.into_unreadable()?);
            Ok(Vec::new())
        })
    }

    pub(crate) fn ticket_folders(&self) -> Result<Vec<TicketFolder>, Error> {
        let mut found = Vec::new();
        for shelf in Shelf::ALL {
            let workstreams = self.folders_in::<workstream::Id, _>(&shelf.workstreams())?;
            let workstreams = workstreams.into_iter().filter_map(|folder| folder.id.ok());
            for home in [Home::Inbox]
                .into_iter()
                .chain(workstreams.map(Home::Workstream))
            {
                for Folder { path, id } in
                    self.folders_in::<ticket::Id, _>(&shelf.tickets(&home))?
                {
                    if let Ok(id) = id {
                        let home = home.clone();
                        found.push(TicketFolder { id, home, path });
                    }
                }
            }
        }
        Ok(found)
    }
}

pub(crate) fn unarchived(path: &Path) -> &Path {
    path.strip_prefix(ARCHIVE).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_named_by_exactly_the_id() {
        let ticket = "t-7k2m".parse().unwrap();
        let home = Home::Workstream("w-3hq8".parse().unwrap());
        for (shelf, home, path) in [
            (Shelf::Open, &Home::Inbox, "inbox/t-7k2m"),
            (Shelf::Archive, &Home::Inbox, "archive/inbox/t-7k2m"),
            (Shelf::Open, &home, "workstreams/w-3hq8/tickets/t-7k2m"),
            (
                Shelf::Archive,
                &home,
                "archive/workstreams/w-3hq8/tickets/t-7k2m",
            ),
        ] {
            let folder = shelf.ticket(home, &ticket);
            assert_eq!(folder, Path::new(path));
            assert!(unarchived(&folder).starts_with(unarchived(&shelf.tickets(home))));
        }
    }
}
