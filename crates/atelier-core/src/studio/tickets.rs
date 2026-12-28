use std::collections::BTreeSet;
use std::path::PathBuf;

use jiff::Timestamp;

use crate::domain::history::{Event, Kind};
use crate::domain::ticket::{self, Ticket};
use crate::domain::workstream;
use crate::storage;
use crate::storage::error::Unreadable;
use crate::storage::place::{Home, Scope};
use crate::studio::Studio;
use crate::studio::error::StudioError;

#[derive(Debug)]
pub struct StoredTicket {
    pub ticket: Ticket,
    pub path: PathBuf,
    pub workstream: Option<workstream::Id>,
    pub open_blockers: BTreeSet<ticket::Id>,
}

#[derive(Debug, Default)]
pub struct TicketListing {
    pub tickets: Vec<StoredTicket>,
    pub unreadable: Vec<Unreadable>,
}

#[derive(Debug, Clone, Default)]
pub struct TicketFilter {
    pub include_archived: bool,
    pub workstream: Option<workstream::Id>,
    pub text: Option<String>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edited {
    Changed,
    Unchanged,
}

impl Studio {
    pub fn add_ticket(&self, args: ticket::CreateArgs) -> Result<StoredTicket, StudioError> {
        let mut change = self.storage.begin()?;
        let id = change.unused_ticket_id()?;
        let created_at = now()?;
        let message = format!("ticket: add {id} {}", args.title);
        let created = Event {
            time: created_at,
            kind: Kind::Created,
        };
        change.record(id.clone(), created);
        change.save_ticket(Ticket::draft(id.clone(), created_at, args), Home::Inbox);
        change.commit(&message)?;
        self.ticket(&id)
    }

    pub fn edit_ticket(
        &self,
        id: &ticket::Id,
        args: ticket::EditArgs,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        self.change_ticket(id, &format!("ticket: edit {id}"), |ticket| {
            ticket.edit(args);
            Ok(())
        })
    }

    pub(crate) fn change_ticket(
        &self,
        id: &ticket::Id,
        message: &str,
        edit: impl FnOnce(&mut Ticket) -> Result<(), StudioError>,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let mut change = self.storage.begin()?;
        let storage::ticket::Stored {
            mut ticket, home, ..
        } = change.ticket(id)?;
        let before = ticket.fields.clone();
        edit(&mut ticket)?;
        if ticket.fields == before {
            return Ok((self.ticket(id)?, Edited::Unchanged));
        }
        let status = ticket.fields.status;
        if status != before.status {
            let event = Event::status_changed(now()?, before.status, status);
            change.record(id.clone(), event);
        }
        change.save_ticket(ticket, home);
        change.commit(message)?;
        Ok((self.ticket(id)?, Edited::Changed))
    }

    pub fn history(&self, id: &ticket::Id) -> Result<storage::history::Stored, StudioError> {
        Ok(self.storage.history(id)?)
    }

    pub fn ticket(&self, id: &ticket::Id) -> Result<StoredTicket, StudioError> {
        let stored = self.storage.ticket(id)?;
        let mut open_blockers = BTreeSet::new();
        for blocker in relevant_blockers(&stored.ticket) {
            if self.storage.may_be_open(blocker)? {
                open_blockers.insert(blocker.clone());
            }
        }
        Ok(StoredTicket {
            workstream: stored.home.workstream().cloned(),
            ticket: stored.ticket,
            path: stored.path,
            open_blockers,
        })
    }

    pub fn tickets(&self, filter: &TicketFilter) -> Result<TicketListing, StudioError> {
        let scope = match filter.include_archived {
            true => Scope::Everywhere,
            false => Scope::Open,
        };
        let listing = self.storage.tickets(scope)?;
        let open = listing.open();
        let blockers: Vec<BTreeSet<_>> = listing
            .tickets
            .iter()
            .map(|stored| {
                relevant_blockers(&stored.ticket)
                    .filter(|blocker| open.may_contain(blocker))
                    .cloned()
                    .collect()
            })
            .collect();
        let mut tickets: Vec<_> = listing
            .tickets
            .into_iter()
            .zip(blockers)
            .map(|(stored, open_blockers)| StoredTicket {
                workstream: stored.home.workstream().cloned(),
                ticket: stored.ticket,
                path: stored.path,
                open_blockers,
            })
            .filter(|stored| filter.matches(stored))
            .collect();
        tickets.sort_by(|a, b| {
            let (a, b) = (&a.ticket.fields, &b.ticket.fields);
            (a.priority, a.created_at, &a.id).cmp(&(b.priority, b.created_at, &b.id))
        });
        Ok(TicketListing {
            tickets,
            unreadable: listing.unreadable,
        })
    }
}

fn relevant_blockers(ticket: &Ticket) -> impl Iterator<Item = &ticket::Id> {
    let is_open = !ticket.fields.status.is_closed();
    ticket.fields.blockers.iter().filter(move |_| is_open)
}

pub(crate) fn now() -> Result<Timestamp, jiff::Error> {
    Timestamp::from_second(Timestamp::now().as_second())
}
