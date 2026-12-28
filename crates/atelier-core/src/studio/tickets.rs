use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::studio::error::{AtPath, StudioError, UnreadableTicket};
use crate::studio::write::FileChange;
use crate::studio::{INBOX, Studio};
use crate::ticket::file::MalformedTicket;
use crate::ticket::id::TicketId;
use crate::ticket::{self, Ticket};

const TICKET_FILE: &str = "ticket.md";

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
        let folders = self.ticket_folders()?;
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
        let change = FileChange {
            path: path.clone(),
            content: ticket.render()?,
        };
        self.commit(&lock, &[change], &message)?;
        Ok(StoredTicket { ticket, path })
    }

    pub fn edit_ticket(
        &self,
        id: &TicketId,
        args: ticket::EditArgs,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let lock = self.lock()?;
        let StoredTicket { mut ticket, path } = self.ticket(id)?;
        let before = ticket.fields.clone();
        ticket.edit(args);
        if ticket.fields == before {
            return Ok((StoredTicket { ticket, path }, Edited::Unchanged));
        }
        if self.git.has_uncommitted_changes(&path)? {
            return Err(StudioError::UncommittedChanges(path));
        }
        let change = FileChange {
            path: path.clone(),
            content: ticket.render()?,
        };
        self.commit(&lock, &[change], &format!("ticket: edit {id}"))?;
        Ok((StoredTicket { ticket, path }, Edited::Changed))
    }

    pub fn ticket(&self, id: &TicketId) -> Result<StoredTicket, StudioError> {
        let mut matching = Vec::new();
        let mut unreadable = None;
        for folder in self.ticket_folders()? {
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
        for folder in self.ticket_folders()? {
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

    fn ticket_folders(&self) -> Result<Vec<String>, StudioError> {
        let inbox = Path::new(INBOX);
        let entries = match fs::read_dir(self.root.join(inbox)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.at_path(inbox)?,
        };
        let mut folders = Vec::new();
        for entry in entries {
            let entry = entry.at_path(inbox)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() && !name.starts_with('.') {
                folders.push(name);
            }
        }
        folders.sort();
        Ok(folders)
    }

    fn read_ticket(
        &self,
        folder: &str,
    ) -> Result<Option<Result<StoredTicket, UnreadableTicket>>, StudioError> {
        let path = Path::new(INBOX).join(folder).join(TICKET_FILE);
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
