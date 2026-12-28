use std::collections::{BTreeMap, BTreeSet};
use std::panic;

use crate::domain::thread;
use crate::domain::ticket::{self, Home, Ticket};
use crate::paseo::{self, Presence};
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::tickets::{Edited, StoredTicket};
use crate::studio::triage::refuse_closed;

static NOT_ASKED: State = State::Unknown(paseo::Error::NotAsked);

#[derive(Debug, Default)]
pub struct Leases {
    states: BTreeMap<thread::Id, State>,
}

impl Leases {
    pub fn of<'a>(tickets: impl IntoIterator<Item = &'a StoredTicket>) -> Self {
        let holders: BTreeSet<_> = tickets
            .into_iter()
            .filter_map(|stored| stored.ticket.fields.lease.as_ref())
            .collect();
        let states = std::thread::scope(|scope| {
            let asking: Vec<_> = holders
                .into_iter()
                .map(|holder| (holder, scope.spawn(|| State::of(holder))))
                .collect();
            asking
                .into_iter()
                .map(|(holder, state)| {
                    let state = state
                        .join()
                        .unwrap_or_else(|panic| panic::resume_unwind(panic));
                    (holder.clone(), state)
                })
                .collect()
        });
        Self { states }
    }

    pub fn held_by(thread: thread::Id) -> Self {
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
    pub thread: &'a thread::Id,
    pub state: &'a State,
}

#[derive(Debug)]
pub enum State {
    Held,
    Dropped,
    Unknown(paseo::Error),
}

impl State {
    fn of(holder: &thread::Id) -> Self {
        match Presence::of(holder) {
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
        thread: &thread::Id,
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
        thread: &thread::Id,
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
        thread: Option<&thread::Id>,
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
            match State::of(&holder) {
                State::Held => return Err(StudioError::Leased { id, holder }),
                State::Unknown(reason) => {
                    return Err(StudioError::LeaseUnclear { id, holder, reason });
                }
                State::Dropped => gone = Some(holder),
            }
        }
    }
}
