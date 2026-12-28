use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::studio::error::{AtPath, StudioError, UnreadableTicket};
use crate::studio::{ARCHIVED_INBOX, INBOX, Studio};
use crate::ticket::file::MalformedTicket;
use crate::ticket::history::{Event, EventKind};
use crate::ticket::id::TicketId;
use crate::ticket::{self, Ticket};

const TICKET_FILE: &str = "ticket.md";
const OPEN: &[&str] = &[INBOX];
const EVERYWHERE: &[&str] = &[INBOX, ARCHIVED_INBOX];

#[derive(Debug)]
pub struct StoredTicket {
    pub ticket: Ticket,
    pub path: PathBuf,
}

#[derive(Debug, Default)]
pub struct TicketListing {
    pub tickets: Vec<StoredTicket>,
    pub unreadable: Vec<UnreadableTicket>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edited {
    Changed,
    Unchanged,
}

impl Studio {
    pub fn add_ticket(&self, args: ticket::CreateArgs) -> Result<StoredTicket, StudioError> {
        let lock = self.lock()?;
        let folders = self.ticket_folders(EVERYWHERE)?;
        let id = loop {
            let id = TicketId::random()?;
            if !folders.iter().any(|folder| id.may_name(folder)) {
                break id;
            }
        };
        let path = Path::new(INBOX)
            .join(id.folder_name(&args.title))
            .join(TICKET_FILE);
        let created_at = Timestamp::from_second(Timestamp::now().as_second())?;
        let ticket = Ticket::draft(id, created_at, args);
        let message = format!("ticket: add {} {}", ticket.fields.id, ticket.fields.title);
        let stored = StoredTicket { ticket, path };
        let created = Event {
            time: created_at,
            kind: EventKind::Created,
        };
        self.commit_ticket(&lock, &stored, Some(created), &message)?;
        Ok(stored)
    }

    pub fn edit_ticket(
        &self,
        id: &TicketId,
        args: ticket::EditArgs,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let lock = self.lock()?;
        let mut stored = self.ticket(id)?;
        let before = stored.ticket.fields.clone();
        stored.ticket.edit(args);
        if stored.ticket.fields == before {
            return Ok((stored, Edited::Unchanged));
        }
        self.commit_ticket(&lock, &stored, None, &format!("ticket: edit {id}"))?;
        Ok((stored, Edited::Changed))
    }

    pub fn ticket(&self, id: &TicketId) -> Result<StoredTicket, StudioError> {
        let mut matching = Vec::new();
        let mut unreadable = None;
        for folder in self.ticket_folders(EVERYWHERE)? {
            if !id.may_name(&folder) {
                continue;
            }
            match self.read_ticket(&folder)? {
                Some(Ok(stored)) if stored.ticket.fields.id == *id => matching.push(stored),
                Some(Err(error)) => unreadable = Some(error),
                Some(Ok(_)) | None => {}
            }
        }
        match (matching.pop(), unreadable) {
            (Some(stored), _) if matching.is_empty() => Ok(stored),
            (Some(stored), _) => Err(StudioError::DuplicateTicket {
                id: id.clone(),
                paths: matching
                    .into_iter()
                    .chain([stored])
                    .map(|stored| stored.path)
                    .collect(),
            }),
            (None, Some(error)) => Err(error.into()),
            (None, None) => Err(StudioError::UnknownTicket(id.clone())),
        }
    }

    pub fn tickets(&self) -> Result<TicketListing, StudioError> {
        let mut listing = TicketListing::default();
        for folder in self.ticket_folders(OPEN)? {
            match self.read_ticket(&folder)? {
                Some(Ok(stored)) => listing.tickets.push(stored),
                Some(Err(error)) => listing.unreadable.push(error),
                None => {}
            }
        }
        listing.tickets.sort_by(|a, b| {
            let (a, b) = (&a.ticket.fields, &b.ticket.fields);
            (a.priority, a.created_at, &a.id).cmp(&(b.priority, b.created_at, &b.id))
        });
        Ok(listing)
    }

    fn ticket_folders(&self, places: &[&str]) -> Result<Vec<PathBuf>, StudioError> {
        let mut folders = Vec::new();
        for place in places.iter().map(Path::new) {
            let entries = match fs::read_dir(self.root.join(place)) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                entries => entries.at_path(place)?,
            };
            for entry in entries {
                let entry = entry.at_path(place)?;
                let name = entry.file_name();
                if entry.path().is_dir() && !name.to_string_lossy().starts_with('.') {
                    folders.push(place.join(name));
                }
            }
        }
        folders.sort();
        Ok(folders)
    }

    fn read_ticket(
        &self,
        folder: &Path,
    ) -> Result<Option<Result<StoredTicket, UnreadableTicket>>, StudioError> {
        let path = folder.join(TICKET_FILE);
        let bytes = match fs::read(self.root.join(&path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            bytes => bytes.at_path(&path)?,
        };
        let parsed = String::from_utf8(bytes)
            .map_err(|_| MalformedTicket::NotUtf8)
            .and_then(|content| Ticket::parse(&content))
            .and_then(|ticket| match ticket.fields.id.may_name(folder) {
                true => Ok(ticket),
                false => Err(MalformedTicket::IdDoesNotMatchFolder(ticket.fields.id)),
            });
        Ok(Some(match parsed {
            Ok(ticket) => Ok(StoredTicket { ticket, path }),
            Err(reason) => Err(UnreadableTicket { path, reason }),
        }))
    }
}
