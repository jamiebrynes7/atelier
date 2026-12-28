use std::collections::BTreeSet;

use crate::domain::history::Event;
use crate::domain::ticket::{self, Ticket};
use crate::domain::{criteria, workstream};
use crate::storage;
use crate::storage::place::Home;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::tickets::{Edited, StoredTicket, now};

impl Studio {
    pub fn mark_ready(
        &self,
        id: &ticket::Id,
        review: ticket::ReviewLevel,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        self.change_ticket(id, &format!("ticket: mark {id} ready"), |ticket| {
            let fields = &mut ticket.fields;
            match fields.status {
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
            fields.status = ticket::Status::Ready;
            fields.review = Some(review);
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

    pub fn move_ticket(
        &self,
        id: &ticket::Id,
        to: &workstream::Id,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let mut change = self.storage.begin()?;
        let stored = change.ticket(id)?;
        refuse_closed(&stored.ticket)?;
        let status = change.workstream(to)?.workstream.fields.status;
        if status.is_closed() {
            return Err(StudioError::WorkstreamClosed {
                id: to.clone(),
                status,
            });
        }
        let home = Home::Workstream(to.clone());
        if stored.home == home {
            return Ok((self.ticket(id)?, Edited::Unchanged));
        }
        change.save_ticket(stored.ticket, home);
        change.commit(&format!("ticket: move {id} to {to}"))?;
        Ok((self.ticket(id)?, Edited::Changed))
    }

    pub fn scrap_ticket(&self, id: &ticket::Id) -> Result<StoredTicket, StudioError> {
        let (stored, _) = self.change_ticket(id, &format!("ticket: scrap {id}"), |ticket| {
            refuse_closed(ticket)?;
            ticket.fields.status = ticket::Status::Scrapped;
            Ok(())
        })?;
        Ok(stored)
    }

    pub fn reopen_ticket(&self, id: &ticket::Id) -> Result<StoredTicket, StudioError> {
        let mut change = self.storage.begin()?;
        let storage::ticket::Stored {
            mut ticket, home, ..
        } = change.ticket(id)?;
        let status = ticket.fields.status;
        if !status.is_closed() {
            return Err(StudioError::TicketNotClosed {
                id: id.clone(),
                status,
            });
        }
        if let Some(workstream) = home.workstream() {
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
        change.save_ticket(ticket, home);
        change.commit(&format!("ticket: reopen {id}"))?;
        self.ticket(id)
    }
}

fn refuse_closed(ticket: &Ticket) -> Result<(), StudioError> {
    let fields = &ticket.fields;
    match fields.status.is_closed() {
        true => Err(StudioError::TicketClosed {
            id: fields.id.clone(),
            status: fields.status,
        }),
        false => Ok(()),
    }
}
