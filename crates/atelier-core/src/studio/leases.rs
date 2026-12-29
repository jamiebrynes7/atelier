use std::collections::{BTreeMap, BTreeSet};

use crate::domain::agent;
use crate::domain::ticket::{self, Home, Ticket};
use crate::paseo;
use crate::paseo::presence::Presence;
use crate::storage::change::Change;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::tickets::{Edited, StoredTicket};
use crate::studio::triage::refuse_closed;

static NOT_ASKED: State = State::Unknown(paseo::Error::NotAsked);

#[derive(Debug, Default)]
pub struct Leases {
    states: BTreeMap<agent::Id, State>,
}

impl Leases {
    pub fn of<'a>(tickets: impl IntoIterator<Item = &'a StoredTicket>) -> Self {
        let holders: BTreeSet<_> = tickets
            .into_iter()
            .filter_map(|stored| stored.ticket.fields.lease.as_ref())
            .collect();
        let states = Presence::of_each(holders)
            .into_iter()
            .map(|(holder, presence)| (holder, presence.into()))
            .collect();
        Self { states }
    }

    pub fn held_by(thread: agent::Id) -> Self {
        Self {
            states: BTreeMap::from([(thread, State::Held)]),
        }
    }

    pub fn on<'a>(&'a self, ticket: &'a Ticket) -> Option<Lease<'a>> {
        let thread = ticket.fields.lease.as_ref()?;
        let state = self.states.get(thread).unwrap_or(&NOT_ASKED);
        Some(Lease { thread, state })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Lease<'a> {
    pub thread: &'a agent::Id,
    pub state: &'a State,
}

#[derive(Debug)]
pub enum State {
    Held,
    Dropped,
    Unknown(paseo::Error),
}

impl From<Result<Presence, paseo::Error>> for State {
    fn from(presence: Result<Presence, paseo::Error>) -> Self {
        match presence {
            Ok(Presence::Live) => Self::Held,
            Ok(Presence::Gone) => Self::Dropped,
            Err(reason) => Self::Unknown(reason),
        }
    }
}

impl Studio {
    pub fn claim_ticket(
        &self,
        id: &ticket::Id,
        thread: &agent::Id,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let message = format!("ticket: lease {id} to {thread}");
        self.change_unless_held(id, Some(thread), &message, |ticket| {
            refuse_closed(ticket)?;
            if ticket.fields.status == ticket::Status::Draft && ticket.home == Home::Inbox {
                return Err(StudioError::DraftInInbox { id: id.clone() });
            }
            ticket.fields.lease = Some(thread.clone());
            Ok(())
        })
    }

    pub fn release_ticket(
        &self,
        id: &ticket::Id,
        thread: &agent::Id,
    ) -> Result<StoredTicket, StudioError> {
        let (stored, _) =
            self.change_ticket(id, &format!("ticket: release {id}"), |ticket| match ticket
                .fields
                .lease
                .take()
            {
                Some(holder) if holder == *thread => Ok(()),
                Some(holder) => Err(StudioError::Leased {
                    id: id.clone(),
                    holder,
                }),
                None => Err(StudioError::NotLeased { id: id.clone() }),
            })?;
        Ok(stored)
    }

    pub(crate) fn change_unless_held(
        &self,
        id: &ticket::Id,
        thread: Option<&agent::Id>,
        message: &str,
        edit: impl Fn(&mut Ticket) -> Result<(), StudioError>,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let mut gone = None;
        loop {
            let changed = self.change_ticket(id, message, |ticket| {
                let holder = ticket.fields.lease.clone();
                edit(ticket)?;
                match holder {
                    Some(holder) if thread != Some(&holder) && gone.as_ref() != Some(&holder) => {
                        Err(StudioError::Leased {
                            id: id.clone(),
                            holder,
                        })
                    }
                    Some(_) | None => Ok(()),
                }
            });
            let (id, holder) = match changed {
                Err(StudioError::Leased { id, holder }) => (id, holder),
                changed => return changed,
            };
            check_gone(&id, &holder)?;
            gone = Some(holder);
        }
    }

    pub(crate) fn begin_unless_held(
        &self,
        id: &ticket::Id,
    ) -> Result<(Change<'_>, Ticket), StudioError> {
        let mut gone = None;
        loop {
            let change = self.storage.begin()?;
            let ticket = change.ticket(id)?.ticket;
            let holder = match &ticket.fields.lease {
                Some(holder) if gone.as_ref() != Some(holder) => holder.clone(),
                Some(_) | None => return Ok((change, ticket)),
            };
            drop(change);
            check_gone(id, &holder)?;
            gone = Some(holder);
        }
    }
}

fn check_gone(id: &ticket::Id, holder: &agent::Id) -> Result<(), StudioError> {
    let (id, holder) = (id.clone(), holder.clone());
    match State::from(Presence::of(&holder)) {
        State::Held => Err(StudioError::Leased { id, holder }),
        State::Unknown(reason) => Err(StudioError::LeaseUnclear { id, holder, reason }),
        State::Dropped => Ok(()),
    }
}

pub(crate) fn check_holder(ticket: &Ticket, thread: &agent::Id) -> Result<(), StudioError> {
    match &ticket.fields.lease {
        Some(holder) if holder == thread => Ok(()),
        Some(holder) => Err(StudioError::Leased {
            id: ticket.id.clone(),
            holder: holder.clone(),
        }),
        None => Err(StudioError::LeaseNeeded(ticket.id.clone())),
    }
}
