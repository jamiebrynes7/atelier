use std::collections::{BTreeMap, BTreeSet};

use crate::domain::agent;
use crate::domain::ticket::{self, Home, Ticket};
use crate::paseo;
use crate::paseo::presence::Presence;
use crate::storage::change::Change;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::threads::{Caveats, Conflict, Past};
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

#[derive(Debug)]
pub struct Claimed {
    pub stored: StoredTicket,
    pub edited: Edited,
    pub is_first_lease: bool,
    pub caveats: Caveats,
}

impl Studio {
    pub fn claim_ticket(
        &self,
        id: &ticket::Id,
        thread: &agent::Id,
    ) -> Result<Claimed, StudioError> {
        let (change, before, (membership, is_first_lease)) =
            self.begin_unless_objected(id, |change, ticket| {
                refuse_closed(ticket)?;
                if ticket.fields.status == ticket::Status::Draft && ticket.home == Home::Inbox {
                    return Err(StudioError::DraftInInbox { id: id.clone() });
                }
                let past = Past::of(thread, change)?;
                let is_first_lease = past.is_empty();
                let holder = ticket.fields.lease.as_ref();
                if holder == Some(thread) {
                    return Ok(((past.staying(&ticket.home), false), None));
                }
                let membership = past.joining(&ticket.home, change).map_err(|conflict| {
                    StudioError::ServesAnother {
                        id: id.clone(),
                        conflict,
                    }
                })?;
                Ok((
                    (membership, is_first_lease),
                    holder.map(Objection::for_holding),
                ))
            })?;
        let mut ticket = before.clone();
        ticket.fields.lease = Some(thread.clone());
        let message = format!("ticket: lease {id} to {thread}");
        let (stored, edited) = self.save_if_changed(change, &before, ticket, &message)?;
        Ok(Claimed {
            stored,
            edited,
            is_first_lease,
            caveats: self.label_member(thread, membership),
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

    pub(crate) fn begin_unless_held(
        &self,
        id: &ticket::Id,
        thread: Option<&agent::Id>,
    ) -> Result<(Change<'_>, Ticket), StudioError> {
        let (change, ticket, ()) = self.begin_unless_objected(id, |_, ticket| {
            let holder = ticket.fields.lease.as_ref();
            let other = holder.filter(|&holder| Some(holder) != thread);
            Ok(((), other.map(Objection::for_holding)))
        })?;
        Ok((change, ticket))
    }

    pub(crate) fn begin_unless_objected<T>(
        &self,
        id: &ticket::Id,
        check: impl Fn(&Change<'_>, &Ticket) -> Result<(T, Option<Objection>), StudioError>,
    ) -> Result<(Change<'_>, Ticket, T), StudioError> {
        let mut gone = None;
        loop {
            let change = self.storage.begin()?;
            let ticket = change.ticket(id)?.ticket;
            let (found, objection) = check(&change, &ticket)?;
            let objection = match objection {
                Some(objection) if gone.as_ref() != Some(&objection.holder) => objection,
                Some(_) | None => return Ok((change, ticket, found)),
            };
            drop(change);
            gone = Some(objection.unless_gone(id)?);
        }
    }
}

#[derive(Debug)]
pub(crate) struct Objection {
    holder: agent::Id,
    conflict: Option<Box<Conflict>>,
}

impl Objection {
    fn for_holding(holder: &agent::Id) -> Self {
        Self {
            holder: holder.clone(),
            conflict: None,
        }
    }

    pub(crate) fn for_serving_another(holder: &agent::Id, conflict: Box<Conflict>) -> Self {
        Self {
            holder: holder.clone(),
            conflict: Some(conflict),
        }
    }

    fn unless_gone(self, id: &ticket::Id) -> Result<agent::Id, StudioError> {
        let Self { holder, conflict } = self;
        let unsure = match Presence::of(&holder) {
            Ok(Presence::Gone) => return Ok(holder),
            Ok(Presence::Live) => None,
            Err(reason) => Some(reason),
        };
        let id = id.clone();
        Err(match (conflict, unsure) {
            (None, None) => StudioError::Leased { id, holder },
            (None, Some(reason)) => StudioError::LeaseUnclear { id, holder, reason },
            (Some(conflict), None) => StudioError::HolderServesAnother {
                id,
                holder,
                conflict,
            },
            (Some(conflict), Some(reason)) => StudioError::HolderUnclear {
                id,
                holder,
                conflict,
                reason,
            },
        })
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
