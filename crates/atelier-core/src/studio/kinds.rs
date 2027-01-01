use crate::domain::kind::{self, Deliverable, Kind, Kinds};
use crate::domain::ticket::{ReviewLevel, Status, Ticket};
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::triage::refuse_closed;

impl Studio {
    pub fn kinds(&self) -> Kinds {
        Kinds::built_in()
    }

    pub(crate) fn kind_of(&self, ticket: &Ticket) -> Result<Option<Kind>, kind::Unknown> {
        let name = ticket.fields.kind.as_ref();
        let kinds = self.kinds();
        Ok(name.map(|name| kinds.get(name)).transpose()?.cloned())
    }

    pub(crate) fn work_of(&self, ticket: &Ticket) -> Result<(Kind, Deliverable), StudioError> {
        let id = ticket.id.clone();
        let kind = match self.kind_of(ticket) {
            Ok(Some(kind)) => kind,
            Ok(None) => return Err(StudioError::NoKind(id)),
            Err(unknown) => return Err(StudioError::TicketOfUnknownKind { id, unknown }),
        };
        match kind.delivers() {
            Some(deliverable) => Ok((kind, deliverable)),
            None => Err(StudioError::NothingToDeliver {
                id,
                kind: kind.name,
            }),
        }
    }

    pub(crate) fn deliverable_of(
        &self,
        ticket: &Ticket,
    ) -> Result<Option<Deliverable>, StudioError> {
        let Some(name) = &ticket.fields.kind else {
            return Ok(Some(Deliverable::PullRequest));
        };
        if let Ok(kind) = self.kinds().get(name) {
            return Ok(kind.delivers());
        }
        let runs = self.storage.runs_of(&ticket.id)?;
        Ok(Some(match (runs.last(), ticket.fields.review) {
            (Some(newest), _) => newest.run.kind.into(),
            (None, Some(ReviewLevel::Full | ReviewLevel::Light)) => Deliverable::PullRequest,
            (None, None) => Deliverable::Answer,
        }))
    }

    pub(crate) fn check_kind_change(
        &self,
        ticket: &Ticket,
        to: &kind::Name,
    ) -> Result<(), StudioError> {
        let kinds = self.kinds();
        let to = kinds.get(to)?;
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
