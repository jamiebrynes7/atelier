use crate::domain::brief::AnsweredProbe;
use crate::domain::kind::Deliverable;
use crate::domain::passage::Passage;
use crate::domain::run::Outcome;
use crate::domain::ticket::{self, Status, Ticket};
use crate::storage::change::Change;
use crate::storage::outcome;
use crate::studio::Studio;
use crate::studio::acceptance::{AcceptArgs, Accepted};
use crate::studio::coverage::Coverage;
use crate::studio::error::StudioError;
use crate::studio::runs::succession::refuse_open;
use crate::studio::tickets::{Edited, StoredTicket, save_edited};

#[derive(Debug)]
pub struct ShownTicket {
    pub stored: StoredTicket,
    pub outcome: Option<Passage>,
    pub coverage: Result<Option<Coverage>, StudioError>,
}

impl Studio {
    pub fn show_ticket(&self, id: &ticket::Id) -> Result<ShownTicket, StudioError> {
        let stored = self.ticket(id)?;
        let outcome = self.storage.outcome_beside(&stored.path)?.outcome;
        Ok(ShownTicket {
            coverage: self.coverage_of(&stored.ticket),
            stored,
            outcome,
        })
    }

    pub(crate) fn accept_answer(
        &self,
        mut change: Change<'_>,
        before: Ticket,
        args: AcceptArgs,
    ) -> Result<Accepted, StudioError> {
        let id = before.id.clone();
        if !args.checked.is_empty() {
            return Err(StudioError::CheckedAnswer(id));
        }
        let Some(outcome) = args.outcome else {
            return Err(StudioError::OutcomeNeeded(id));
        };
        let runs = self.storage.runs_of(&id)?;
        refuse_open(&runs)?;
        let mut outcomes = runs.iter().map(|stored| stored.run.outcome());
        if !outcomes.any(|outcome| outcome == Some(Outcome::Answered)) {
            return Err(StudioError::NotAnswered(id));
        }

        let mut ticket = before.clone();
        ticket.fields.status = Status::Done;
        save_edited(&mut change, &before, ticket)?;
        change.save_outcome(id.clone(), outcome)?;
        change.commit(&format!("ticket: accept {id}"))?;
        drop(change);
        let stored = self.ticket(&id)?;
        Ok(Accepted {
            cleaning: self.clean_if_closed(&stored),
            stored,
            unmet: Vec::new(),
            edited: Edited::Changed,
        })
    }

    pub(crate) fn answered_blockers(
        &self,
        ticket: &Ticket,
    ) -> Result<Vec<AnsweredProbe>, StudioError> {
        let mut answered = Vec::new();
        for id in &ticket.fields.blockers {
            if self.storage.is_open(id)? {
                continue;
            }
            let stored = self.storage.ticket(id);
            let stored = stored.map_err(|reason| StudioError::UnreadableBlocker {
                ticket: ticket.id.clone(),
                blocker: id.clone(),
                reason: Box::new(reason),
            })?;
            if stored.ticket.fields.status != Status::Done
                || self.deliverable_of(&stored.ticket)? != Some(Deliverable::Answer)
            {
                continue;
            }
            let outcome::Stored { outcome, path } = self.storage.outcome_beside(&stored.path)?;
            let outcome = outcome.ok_or_else(|| StudioError::NoOutcome {
                probe: id.clone(),
                path,
            })?;
            answered.push(AnsweredProbe {
                id: id.clone(),
                title: stored.ticket.fields.title,
                outcome,
            });
        }
        Ok(answered)
    }
}
