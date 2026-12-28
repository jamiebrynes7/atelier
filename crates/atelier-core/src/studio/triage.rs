use std::collections::BTreeSet;

use crate::domain::criteria;
use crate::domain::history;
use crate::domain::ticket;
use crate::domain::workstream;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::places::{TICKETS, archived, restored, workstream_folder_name};
use crate::studio::tickets::{Edited, StoredTicket, now};

impl Studio {
    pub fn mark_ready(
        &self,
        id: &ticket::Id,
        review: ticket::ReviewLevel,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        self.change_ticket(id, &format!("ticket: mark {id} ready"), |stored| {
            let fields = &mut stored.ticket.fields;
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
        self.change_ticket(id, &format!("ticket: block {id}"), |stored| {
            for blocker in blockers {
                self.check_blocker(id, blocker)?;
            }
            stored
                .ticket
                .fields
                .blockers
                .extend(blockers.iter().cloned());
            Ok(())
        })
    }

    pub fn remove_blockers(
        &self,
        id: &ticket::Id,
        blockers: &BTreeSet<ticket::Id>,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        self.change_ticket(id, &format!("ticket: unblock {id}"), |stored| {
            stored
                .ticket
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
        self.change_ticket(id, &message, |stored| {
            stored.ticket.fields.criteria.add(text);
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
        self.change_ticket(id, &message, |stored| {
            Ok(stored.ticket.fields.criteria.reword(criterion, text)?)
        })
    }

    pub fn remove_criterion(
        &self,
        id: &ticket::Id,
        criterion: criteria::Id,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let message = format!("ticket: remove {criterion} from {id}");
        self.change_ticket(id, &message, |stored| {
            Ok(stored.ticket.fields.criteria.remove(criterion)?)
        })
    }

    pub fn move_ticket(
        &self,
        id: &ticket::Id,
        to: &workstream::Id,
    ) -> Result<(StoredTicket, Edited), StudioError> {
        let lock = self.lock()?;
        let stored = self.ticket(id)?;
        self.refuse_closed(&stored)?;
        let workstream = self.workstream(to)?;
        if workstream.workstream.fields.status != workstream::Status::Open {
            return Err(StudioError::WorkstreamClosed {
                id: to.clone(),
                status: workstream.workstream.fields.status,
            });
        }
        if stored.workstream.as_ref() == Some(to) {
            return Ok((stored, Edited::Unchanged));
        }
        let Some(name) = stored.folder().file_name() else {
            return Err(StudioError::UnknownTicket(id.clone()));
        };
        let folder = workstream.folder().join(TICKETS).join(name);
        let changes = self.ticket_changes(&stored, &folder, None)?;
        self.commit(&lock, &changes, &format!("ticket: move {id} to {to}"))?;
        Ok((self.ticket(id)?, Edited::Changed))
    }

    pub fn scrap_ticket(&self, id: &ticket::Id) -> Result<StoredTicket, StudioError> {
        let lock = self.lock()?;
        let mut stored = self.ticket(id)?;
        self.refuse_closed(&stored)?;
        let event = stored.change_status(ticket::Status::Scrapped)?;
        let folder = archived(stored.folder());
        let changes = self.ticket_changes(&stored, &folder, Some(event))?;
        self.commit(&lock, &changes, &format!("ticket: scrap {id}"))?;
        self.ticket(id)
    }

    pub fn reopen_ticket(&self, id: &ticket::Id) -> Result<StoredTicket, StudioError> {
        let lock = self.lock()?;
        let mut stored = self.ticket(id)?;
        let status = stored.ticket.fields.status;
        if !status.is_closed() {
            return Err(StudioError::TicketNotClosed {
                id: id.clone(),
                status,
            });
        }
        let event = stored.change_status(ticket::Status::Draft)?;
        stored.ticket.fields.review = None;
        let folder = restored(stored.folder()).to_path_buf();
        let mut changes = self.ticket_changes(&stored, &folder, Some(event))?;
        if let Some(name) = workstream_folder_name(&folder) {
            changes.extend(self.reopening(name)?);
        }
        self.commit(&lock, &changes, &format!("ticket: reopen {id}"))?;
        self.ticket(id)
    }

    fn refuse_closed(&self, stored: &StoredTicket) -> Result<(), StudioError> {
        let fields = &stored.ticket.fields;
        match fields.status.is_closed() {
            true => Err(StudioError::TicketClosed {
                id: fields.id.clone(),
                status: fields.status,
            }),
            false => Ok(()),
        }
    }
}

impl StoredTicket {
    fn change_status(&mut self, to: ticket::Status) -> Result<history::Event, StudioError> {
        let fields = &mut self.ticket.fields;
        let event = history::Event::status_changed(now()?, fields.status, to);
        fields.status = to;
        Ok(event)
    }
}
