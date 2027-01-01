use std::collections::BTreeSet;

use crate::domain::history::Event;
use crate::domain::kind::Deliverable;
use crate::domain::ticket::{self, Home, Ticket};
use crate::domain::{agent, criteria, workstream};
use crate::studio::Studio;
use crate::studio::cleanup::Cleaning;
use crate::studio::error::StudioError;
use crate::studio::leases::Objection;
use crate::studio::threads::{Caveats, Past};
use crate::studio::tickets::{Edited, StoredTicket, now};

#[derive(Debug)]
pub struct Scrapped {
    pub stored: StoredTicket,
    pub cleaning: Cleaning,
}

#[derive(Debug)]
pub struct Moved {
    pub stored: StoredTicket,
    pub edited: Edited,
    pub caveats: Caveats,
}

impl Studio {
    pub fn mark_ready(
        &self,
        id: &ticket::Id,
        review: Option<ticket::ReviewLevel>,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        self.change_ticket(id, &format!("ticket: mark {id} ready"), |ticket| {
            match ticket.fields.status {
                ticket::Status::Draft | ticket::Status::Ready => {}
                status @ (ticket::Status::Done | ticket::Status::Scrapped) => {
                    return Err(StudioError::TicketClosed {
                        id: id.clone(),
                        status,
                    });
                }
                status @ ticket::Status::Accepted => {
                    return Err(StudioError::NotADraft {
                        id: id.clone(),
                        status,
                    });
                }
            }
            let (_, deliverable) = self.work_of(ticket)?;
            let fields = &mut ticket.fields;
            fields.status = ticket::Status::Ready;
            fields.review = match (deliverable, review) {
                (Deliverable::PullRequest, review) => Some(review.unwrap_or_default()),
                (Deliverable::Answer, None) => None,
                (Deliverable::Answer, Some(_)) => {
                    return Err(StudioError::NoReviewOfAnswer(id.clone()));
                }
            };
            Ok(())
        })
    }

    pub fn add_blockers(
        &self,
        id: &ticket::Id,
        blockers: &BTreeSet<ticket::Id>,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        self.change_ticket(id, &format!("ticket: block {id}"), |ticket| {
            for blocker in blockers {
                self.check_blocker(id, blocker)?;
            }
            ticket.fields.blockers.extend(blockers.iter().cloned());
            Ok(())
        })
    }

    pub fn remove_blockers(
        &self,
        id: &ticket::Id,
        blockers: &BTreeSet<ticket::Id>,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        self.change_ticket(id, &format!("ticket: unblock {id}"), |ticket| {
            ticket
                .fields
                .blockers
                .retain(|blocker| !blockers.contains(blocker));
            Ok(())
        })
    }

    fn check_blocker(&self, id: &ticket::Id, blocker: &ticket::Id) -> Result<(), StudioError> {
        if blocker == id {
            return Err(StudioError::OwnBlocker { ticket: id.clone() });
        }
        let mut seen = BTreeSet::new();
        let mut waiting = vec![blocker.clone()];
        while let Some(next) = waiting.pop() {
            if next == *id {
                return Err(StudioError::CircularBlocker {
                    ticket: id.clone(),
                    blocker: blocker.clone(),
                });
            }
            if seen.insert(next.clone()) {
                waiting.extend(self.ticket(&next)?.ticket.fields.blockers);
            }
        }
        Ok(())
    }

    pub fn add_criterion(
        &self,
        id: &ticket::Id,
        text: criteria::Text,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let message = format!("ticket: add a criterion to {id}");
        self.change_ticket(id, &message, |ticket| {
            ticket.fields.criteria.add(text);
            Ok(())
        })
    }

    pub fn reword_criterion(
        &self,
        id: &ticket::Id,
        criterion: criteria::Id,
        text: criteria::Text,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let message = format!("ticket: reword {criterion} of {id}");
        self.change_ticket(id, &message, |ticket| {
            Ok(ticket.fields.criteria.reword(criterion, text)?)
        })
    }

    pub fn remove_criterion(
        &self,
        id: &ticket::Id,
        criterion: criteria::Id,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let message = format!("ticket: remove {criterion} from {id}");
        self.change_ticket(id, &message, |ticket| {
            Ok(ticket.fields.criteria.remove(criterion)?)
        })
    }

    pub fn move_ticket(&self, id: &ticket::Id, to: &workstream::Id) -> Result<Moved, StudioError> {
        let target = Home::Workstream(to.clone());
        let (change, before, membership) = self.begin_unless_objected(id, |change, ticket| {
            refuse_closed(ticket)?;
            let status = change.workstream(to)?.workstream.fields.status;
            if status.is_closed() {
                return Err(StudioError::WorkstreamClosed {
                    id: to.clone(),
                    status,
                });
            }
            let holder = match &ticket.fields.lease {
                Some(holder) if ticket.home != target => holder,
                Some(_) | None => return Ok((None, None)),
            };
            Ok(match Past::of(holder, change)?.joining(&target, change) {
                Ok(membership) => (Some(membership), None),
                Err(conflict) => (None, Some(Objection::for_serving_another(holder, conflict))),
            })
        })?;
        let mut ticket = before.clone();
        ticket.home = target;
        let message = format!("ticket: move {id} to {to}");
        let (stored, edited) = self.save_if_changed(change, &before, ticket, &message)?;
        let caveats = match (&before.fields.lease, membership) {
            (Some(holder), Some(membership)) => self.label_member(holder, membership),
            _ => Caveats::default(),
        };
        Ok(Moved {
            stored,
            edited,
            caveats,
        })
    }

    pub fn scrap_ticket(
        &self,
        id: &ticket::Id,
        thread: Option<&agent::Id>,
    ) -> Result<Scrapped, StudioError> {
        let message = format!("ticket: scrap {id}");
        let (change, before) = self.begin_unless_held(id, thread)?;
        refuse_closed(&before)?;
        let mut ticket = before.clone();
        ticket.fields.status = ticket::Status::Scrapped;
        let (stored, _) = self.save_if_changed(change, &before, ticket, &message)?;
        Ok(Scrapped {
            cleaning: self.clean_if_closed(&stored),
            stored,
        })
    }

    pub fn reopen_ticket(&self, id: &ticket::Id) -> Result<StoredTicket, StudioError> {
        let mut change = self.storage.begin()?;
        let mut ticket = change.ticket(id)?.ticket;
        let status = ticket.fields.status;
        if !status.is_closed() {
            return Err(StudioError::TicketNotClosed {
                id: id.clone(),
                status,
            });
        }
        if let Some(workstream) = ticket.home.workstream() {
            let mut workstream = change.workstream(workstream)?.workstream;
            if workstream.fields.status.is_closed() {
                workstream.fields.status = workstream::Status::Open;
                change.save_workstream(workstream);
            }
        }
        ticket.fields.status = ticket::Status::Draft;
        ticket.fields.review = None;
        let event = Event::status_changed(now()?, status, ticket.fields.status);
        change.record(id.clone(), event);
        change.save_ticket(ticket);
        change.commit(&format!("ticket: reopen {id}"))?;
        self.ticket(id)
    }
}

pub(crate) fn refuse_closed(ticket: &Ticket) -> Result<(), StudioError> {
    let fields = &ticket.fields;
    match fields.status.is_closed() {
        true => Err(StudioError::TicketClosed {
            id: ticket.id.clone(),
            status: fields.status,
        }),
        false => Ok(()),
    }
}
