use std::collections::BTreeSet;
use std::path::PathBuf;

use jiff::Timestamp;

use crate::domain::agent;
use crate::domain::history::{Event, Holder, Kind};
use crate::domain::run;
use crate::domain::ticket::{self, Ticket};
use crate::domain::workstream;
use crate::storage::change::Change;
use crate::storage::error::Unreadable;
use crate::storage::place::Scope;
use crate::studio::Studio;
use crate::studio::error::StudioError;

#[derive(Debug)]
pub struct StoredTicket {
    pub ticket: Ticket,
    pub path: PathBuf,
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
        let in_workstream = self.workstream.is_none()
            || self.workstream.as_ref() == stored.ticket.home.workstream();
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
        self.check_registered(&args.repositories)?;
        let id = change.unused_ticket_id()?;
        let created_at = now()?;
        let message = format!("ticket: add {id} {}", args.title);
        let created = Event {
            time: created_at,
            kind: Kind::Created,
        };
        change.record(id.clone(), created);
        change.save_ticket(Ticket::draft(id.clone(), created_at, args));
        change.commit(&message)?;
        self.ticket(&id)
    }

    pub fn edit_ticket(
        &self,
        id: &ticket::Id,
        args: ticket::EditArgs,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        self.change_ticket(id, &format!("ticket: edit {id}"), |ticket| {
            self.check_registered(&args.repositories.add)?;
            if let Some(kind) = args.kind {
                self.check_kind(ticket, kind)?;
            }
            ticket.edit(args);
            Ok(())
        })
    }

    fn check_kind(&self, ticket: &Ticket, kind: run::Kind) -> Result<(), StudioError> {
        let Ticket { id, fields, .. } = ticket;
        let is_settled =
            fields.status != ticket::Status::Draft || !self.storage.entries_of(id)?.is_empty();
        match kind != fields.kind && is_settled {
            true => Err(StudioError::KindSettled {
                id: id.clone(),
                kind: fields.kind,
            }),
            false => Ok(()),
        }
    }

    pub(crate) fn change_ticket(
        &self,
        id: &ticket::Id,
        message: &str,
        edit: impl FnOnce(&mut Ticket) -> Result<(), StudioError>,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let change = self.storage.begin()?;
        let before = change.ticket(id)?.ticket;
        let mut ticket = before.clone();
        edit(&mut ticket)?;
        self.save_if_changed(change, &before, ticket, message)
    }

    pub(crate) fn save_if_changed(
        &self,
        mut change: Change<'_>,
        before: &Ticket,
        ticket: Ticket,
        message: &str,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        if ticket == *before {
            return Ok((self.ticket(&before.id)?, Edited::Unchanged));
        }
        save_edited(&mut change, before, ticket)?;
        change.commit(message)?;
        Ok((self.ticket(&before.id)?, Edited::Changed))
    }

    pub fn ticket(&self, id: &ticket::Id) -> Result<StoredTicket, StudioError> {
        let stored = self.storage.ticket(id)?;
        let mut open_blockers = BTreeSet::new();
        for blocker in relevant_blockers(&stored.ticket) {
            if self.storage.is_open(blocker)? {
                open_blockers.insert(blocker.clone());
            }
        }
        Ok(StoredTicket {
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
        let blockers: Vec<BTreeSet<_>> = listing
            .tickets
            .iter()
            .map(|stored| {
                relevant_blockers(&stored.ticket)
                    .filter(|blocker| listing.open.contains(*blocker))
                    .cloned()
                    .collect()
            })
            .collect();
        let mut tickets: Vec<_> = listing
            .tickets
            .into_iter()
            .zip(blockers)
            .map(|(stored, open_blockers)| StoredTicket {
                ticket: stored.ticket,
                path: stored.path,
                open_blockers,
            })
            .filter(|stored| filter.matches(stored))
            .collect();
        tickets.sort_by(|a, b| {
            let order = |stored: &StoredTicket| {
                let fields = &stored.ticket.fields;
                (fields.priority, fields.created_at)
            };
            (order(a), &a.ticket.id).cmp(&(order(b), &b.ticket.id))
        });
        Ok(TicketListing {
            tickets,
            unreadable: listing
                .damaged
                .into_iter()
                .map(|damaged| damaged.reason)
                .collect(),
        })
    }
}

pub(crate) fn save_edited(
    change: &mut Change<'_>,
    before: &Ticket,
    mut ticket: Ticket,
) -> Result<(), StudioError> {
    let id = ticket.id.clone();
    let status = ticket.fields.status;
    if status.is_closed() {
        ticket.fields.lease = None;
    }
    if status != before.fields.status {
        let event = Event::status_changed(now()?, before.fields.status, status);
        change.record(id.clone(), event);
    }
    let lease = &ticket.fields.lease;
    if *lease != before.fields.lease {
        let time = now()?;
        let holder = |thread: &agent::Id| Holder {
            thread: thread.clone(),
        };
        let released = before.fields.lease.as_ref().map(holder).map(Kind::Released);
        let leased = lease.as_ref().map(holder).map(Kind::Leased);
        for kind in released.into_iter().chain(leased) {
            change.record(id.clone(), Event { time, kind });
        }
    }
    change.save_ticket(ticket);
    Ok(())
}

fn relevant_blockers(ticket: &Ticket) -> impl Iterator<Item = &ticket::Id> {
    let is_open = !ticket.fields.status.is_closed();
    ticket.fields.blockers.iter().filter(move |_| is_open)
}

pub(crate) fn now() -> Result<Timestamp, jiff::Error> {
    Timestamp::from_second(Timestamp::now().as_second())
}
