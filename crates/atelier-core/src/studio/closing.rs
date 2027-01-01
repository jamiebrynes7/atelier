use std::collections::BTreeSet;

use crate::domain::agent;
use crate::domain::history::landed_since_approval;
use crate::domain::kind::Deliverable;
use crate::domain::run::Outcome;
use crate::domain::ticket::{self, Status, Ticket};
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::cleanup::Cleaning;
use crate::studio::coverage::Coverage;
use crate::studio::error::StudioError;
use crate::studio::leases::{Leases, State};
use crate::studio::outside::{Failure, Source};
use crate::studio::runs::succession::refuse_open;
use crate::studio::tickets::{StoredTicket, TicketListing};
use crate::studio::triage::refuse_closed;

#[derive(Debug)]
pub struct Closed {
    pub stored: StoredTicket,
    pub coverage: Result<Option<Coverage>, StudioError>,
    pub cleaning: Cleaning,
}

#[derive(Debug, Default)]
pub struct MergedNotClosed {
    pub tickets: BTreeSet<ticket::Id>,
    pub unchecked: Vec<Failure>,
}

impl Studio {
    pub fn close_ticket(
        &self,
        id: &ticket::Id,
        thread: Option<&agent::Id>,
    ) -> Result<Closed, StudioError> {
        let (change, before) = self.begin_unless_held(id, thread)?;
        self.check_closable(&before)?;
        let mut ticket = before.clone();
        ticket.fields.status = Status::Done;
        let message = format!("ticket: close {id}");
        let (stored, _) = self.save_if_changed(change, &before, ticket, &message)?;
        Ok(Closed {
            coverage: self.coverage_of(&stored.ticket),
            cleaning: self.clean_if_closed(&stored),
            stored,
        })
    }

    fn check_closable(&self, ticket: &Ticket) -> Result<(), StudioError> {
        refuse_closed(ticket)?;
        let id = &ticket.id;
        if ticket.fields.status != Status::Ready {
            return Err(StudioError::NotClosable {
                id: id.clone(),
                status: ticket.fields.status,
            });
        }
        if self.deliverable_of(ticket)? == Some(Deliverable::Answer) {
            return Err(StudioError::ClosedByOutcome(id.clone()));
        }
        refuse_open(&self.storage.runs_of(id)?)
    }

    pub fn merged_not_closed(&self, listing: &TicketListing, leases: &Leases) -> MergedNotClosed {
        let mut found = MergedNotClosed::default();
        for StoredTicket { ticket, .. } in &listing.tickets {
            match leases.on(ticket).map(|lease| lease.state) {
                None | Some(State::Dropped) => {}
                Some(State::Held | State::Unknown(_)) => continue,
            }
            let id = ticket.id.clone();
            match self.landed_and_idle(ticket) {
                Ok(Some(_)) => {
                    found.tickets.insert(id);
                }
                Ok(None) => {}
                Err(reason) => {
                    let failure = Failure::new(Source::Ticket(id), reason);
                    found.unchecked.push(failure);
                }
            }
        }
        found
    }

    pub(crate) fn landed_and_idle(&self, ticket: &Ticket) -> Result<Option<Stored>, StudioError> {
        if ticket.fields.status != Status::Ready {
            return Ok(None);
        }
        let mut runs = self.storage.runs_of(&ticket.id)?;
        let is_open = runs.iter().any(|stored| stored.run.end.is_none());
        runs.retain(|stored| stored.run.outcome() == Some(Outcome::Landed));
        if is_open || runs.is_empty() {
            return Ok(None);
        }
        let events = self.storage.history(&ticket.id)?.complete()?;
        let landed = landed_since_approval(&events);
        Ok(runs.into_iter().rfind(|stored| landed.contains(&stored.id)))
    }
}
