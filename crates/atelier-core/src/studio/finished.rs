use std::cmp::Reverse;
use std::path::Path;

use jiff::Timestamp;

use crate::domain::agent;
use crate::domain::history::Closing;
use crate::domain::ticket::{self, Status};
use crate::domain::title::Title;
use crate::storage::error::{Error, Readable, Unreadable};
use crate::storage::place::Scope;
use crate::storage::ticket::{Damaged, Stored};
use crate::studio::Studio;
use crate::studio::error::StudioError;

#[derive(Debug)]
pub struct Finished {
    pub tickets: Vec<FinishedTicket>,
    pub unreadable: Vec<Unreadable>,
}

impl Finished {
    fn sort(&mut self) {
        self.tickets
            .sort_by(|a, b| (Reverse(a.closed_at), &a.id).cmp(&(Reverse(b.closed_at), &b.id)));
        self.unreadable.sort_by(|a, b| a.path.cmp(&b.path));
    }
}

#[derive(Debug)]
pub struct FinishedTicket {
    pub id: ticket::Id,
    pub title: Title,
    pub status: Status,
    pub closed_at: Timestamp,
}

impl Studio {
    pub fn finished_by(&self, thread: &agent::Id) -> Result<Finished, StudioError> {
        let Readable { listing, hidden } = self.storage.readable_tickets(Scope::Archived)?;
        let mut finished = Finished {
            tickets: Vec::new(),
            unreadable: hidden,
        };
        for Stored { ticket, path } in listing.tickets {
            match self.holding_by(thread, &path) {
                Ok(Holding::UntilClosed(closing)) => finished.tickets.push(FinishedTicket {
                    id: ticket.id,
                    title: ticket.fields.title,
                    status: closing.status,
                    closed_at: closing.at,
                }),
                Ok(Holding::Not | Holding::Unrecorded) => {}
                Err(error) => finished.unreadable.push(error.into_unreadable()?),
            }
        }
        for Damaged { id, reason } in listing.damaged {
            let is_anothers =
                id.is_some() && matches!(self.holding_by(thread, &reason.path), Ok(Holding::Not));
            if !is_anothers {
                finished.unreadable.push(reason);
            }
        }
        finished.sort();
        Ok(finished)
    }

    fn holding_by(&self, thread: &agent::Id, ticket: &Path) -> Result<Holding, Error> {
        let history = self.storage.history_beside(ticket)?;
        if history.events.is_empty() {
            return history.complete().map(|_| Holding::Unrecorded);
        }
        let mut kinds = history.events.iter().map(|event| &event.kind);
        if !kinds.any(|kind| kind.names_holder(thread)) {
            return Ok(Holding::Not);
        }
        let events = history.complete()?;
        let closing = Closing::last_in(&events);
        let closing = closing.filter(|closing| closing.holder.as_ref() == Some(thread));
        Ok(closing.map_or(Holding::Not, Holding::UntilClosed))
    }
}

enum Holding {
    UntilClosed(Closing),
    Not,
    Unrecorded,
}
