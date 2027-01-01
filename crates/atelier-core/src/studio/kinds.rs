use crate::domain::kind::definition::Part;
use crate::domain::kind::{self, BuiltIn, Deliverable};
use crate::domain::ticket::{ReviewLevel, Status, Ticket};
use crate::storage::kind::{Kinds, Stored};
use crate::storage::run;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::triage::refuse_closed;

impl Studio {
    pub fn kinds(&self) -> Result<Kinds, StudioError> {
        Ok(self.storage.kinds()?)
    }

    pub fn kind(&self, name: &kind::Name) -> Result<Stored, StudioError> {
        Ok(self.kinds()?.take(name)?)
    }

    pub(crate) fn work_of(&self, ticket: &Ticket) -> Result<(Stored, Deliverable), StudioError> {
        let id = ticket.id.clone();
        let Some(name) = &ticket.fields.kind else {
            return Err(StudioError::NoKind(id));
        };
        let stored = match self.kinds()?.take(name) {
            Ok(stored) => stored,
            Err(reason) => return Err(StudioError::TicketOfUnusableKind { id, reason }),
        };
        let Some(deliverable) = stored.kind.delivers() else {
            return Err(StudioError::NothingToDeliver {
                id,
                kind: name.clone(),
            });
        };
        match self.deliverable_of(ticket)? {
            Some(before) if before != deliverable => Err(StudioError::DeliverableChanged {
                id,
                kind: name.clone(),
                file: stored.place_of(Part::Config),
                before,
                now: deliverable,
            }),
            _ => Ok((stored, deliverable)),
        }
    }

    pub(crate) fn kind_to_continue(
        &self,
        ticket: &Ticket,
        earlier: &run::Stored,
    ) -> Result<Option<Stored>, StudioError> {
        let Some(name) = &ticket.fields.kind else {
            return Ok(None);
        };
        let stored = self.kinds()?.take(name).map_err(|reason| {
            let run = earlier.id.clone();
            StudioError::ContinuesUnusableKind { run, reason }
        })?;
        let still_delivers_the_same =
            stored.kind.delivers() == Some(Deliverable::from(earlier.run.kind));
        Ok(still_delivers_the_same.then_some(stored))
    }

    pub(crate) fn deliverable_of(
        &self,
        ticket: &Ticket,
    ) -> Result<Option<Deliverable>, StudioError> {
        let Some(name) = &ticket.fields.kind else {
            return Ok(Some(Deliverable::PullRequest));
        };
        if let Some(built_in) = BuiltIn::named(name) {
            return Ok(built_in.delivers());
        }
        if let Some(newest) = self.storage.runs_of(&ticket.id)?.last() {
            return Ok(Some(newest.run.kind.into()));
        }
        Ok(match (self.kinds()?.take(name), ticket.fields.review) {
            (Ok(stored), _) => stored.kind.delivers(),
            (Err(_), Some(ReviewLevel::Full | ReviewLevel::Light)) => {
                Some(Deliverable::PullRequest)
            }
            (Err(_), None) => Some(Deliverable::Answer),
        })
    }

    pub(crate) fn check_kind_change(
        &self,
        ticket: &Ticket,
        to: &kind::Name,
    ) -> Result<(), StudioError> {
        let to = self.kind(to)?.kind;
        if ticket.fields.kind.as_ref() == Some(&to.name) {
            return Ok(());
        }
        refuse_closed(ticket)?;
        let id = &ticket.id;
        let runs = self.storage.runs_of(id)?;
        if let Some(open) = runs.iter().find(|stored| stored.run.end.is_none()) {
            return Err(StudioError::KindInUse {
                id: id.clone(),
                run: open.id.clone(),
            });
        }
        let is_untouched = ticket.fields.status == Status::Draft && runs.is_empty();
        let delivers_the_same =
            to.delivers().is_some() && to.delivers() == self.deliverable_of(ticket)?;
        match is_untouched || delivers_the_same {
            true => Ok(()),
            false => Err(StudioError::DeliverySettled {
                id: id.clone(),
                kind: to.name.clone(),
            }),
        }
    }
}
