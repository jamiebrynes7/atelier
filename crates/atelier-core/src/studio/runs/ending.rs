use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use thiserror::Error;

use crate::domain::agent;
use crate::domain::passage::Passage;
use crate::domain::repository::{self, PullRequest as Address};
use crate::domain::run::{self, End, Outcome};
use crate::domain::ticket::{self, Status};
use crate::github::pull_request::{PullRequest, State};
use crate::storage::change::Change;
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::leases::check_holder;
use crate::studio::reports::check_turn_ended;
use crate::studio::runs::succession::{Line, refuse_settled};
use crate::studio::tickets::{StoredTicket, now, save_edited};
use crate::studio::triage::refuse_closed;

#[derive(Debug, Clone)]
pub struct EndArgs {
    pub run: run::Id,
    pub verdict: Verdict,
    pub reason: Passage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Abandoned,
    Rejected,
}

impl FromStr for Verdict {
    type Err = InvalidVerdict;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "abandoned" => Ok(Self::Abandoned),
            "rejected" => Ok(Self::Rejected),
            _ => Err(InvalidVerdict),
        }
    }
}

impl Display for Verdict {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Outcome::from(*self).fmt(f)
    }
}

impl From<Verdict> for Outcome {
    fn from(verdict: Verdict) -> Self {
        match verdict {
            Verdict::Abandoned => Self::Abandoned,
            Verdict::Rejected => Self::Rejected,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a run is ended by hand as `abandoned` or `rejected`")]
pub struct InvalidVerdict;

#[derive(Debug)]
pub struct Ended {
    pub stored: Stored,
    pub earlier: Vec<run::Id>,
    pub ticket: StoredTicket,
    pub pull_request: Option<LeftOpen>,
}

#[derive(Debug)]
pub(crate) struct GivenUp {
    pub(crate) outcome: Outcome,
    pub(crate) earlier: Vec<run::Id>,
    pub(crate) pull_request: Option<LeftOpen>,
}

#[derive(Debug)]
pub struct LeftOpen {
    pub address: Address,
    pub unsure: Option<StudioError>,
}

impl Studio {
    pub fn end_run(&self, args: &EndArgs, thread: &agent::Id) -> Result<Ended, StudioError> {
        let id = &args.run;
        let (stored, _) = self.endable(id, thread)?;
        if let Some(worker) = &stored.run.worker {
            check_turn_ended(id, &worker.agent)?;
            self.check_collected(&stored)?;
        }

        let mut change = self.storage.begin()?;
        let (stored, runs) = self.endable(id, thread)?;
        let line = Line::up_to(&stored, &runs);
        let pull_request = line.pull_request(self)?;
        let end = End {
            reason: Some(args.reason.clone()),
            ..End::new(now()?, args.verdict.into())
        };
        let earlier = end_line(&mut change, &line, &stored, end);
        if args.verdict == Verdict::Rejected {
            return_to_draft(&mut change, &id.ticket)?;
        }
        change.commit(&format!("run: end {id} as {}", args.verdict))?;
        drop(change);
        let repository = &stored.run.repository;
        Ok(Ended {
            earlier,
            ticket: self.ticket(&id.ticket)?,
            pull_request: pull_request.and_then(|address| self.left_open(repository, address)),
            stored: self.storage.run(id)?,
        })
    }

    pub(crate) fn give_up(
        &self,
        id: &run::Id,
        thread: &agent::Id,
        end: End,
    ) -> Result<GivenUp, StudioError> {
        let mut change = self.storage.begin()?;
        check_holder(&change.ticket(&id.ticket)?.ticket, thread)?;
        let stored = self.storage.run(id)?;
        let runs = self.storage.runs_of(&id.ticket)?;
        let line = Line::up_to(&stored, &runs);
        let pull_request = line.pull_request(self)?;
        let (outcome, earlier) = match &stored.run.end {
            Some(end) => {
                let ended_with_it = |earlier: &&Stored| earlier.run.end.as_ref() == Some(end);
                let earlier = line.earlier().filter(ended_with_it);
                (end.outcome, earlier.map(|run| run.id.clone()).collect())
            }
            None => {
                let outcome = end.outcome;
                let earlier = end_line(&mut change, &line, &stored, end);
                change.commit(&format!("run: end {id} as {outcome}"))?;
                (outcome, earlier)
            }
        };
        drop(change);
        let repository = &stored.run.repository;
        Ok(GivenUp {
            outcome,
            earlier,
            pull_request: pull_request.and_then(|address| self.left_open(repository, address)),
        })
    }

    fn endable(
        &self,
        id: &run::Id,
        thread: &agent::Id,
    ) -> Result<(Stored, Vec<Stored>), StudioError> {
        let stored = self.storage.run(id)?;
        let ticket = self.storage.ticket(&id.ticket)?.ticket;
        refuse_closed(&ticket)?;
        check_holder(&ticket, thread)?;
        let runs = self.storage.runs_of(&id.ticket)?;
        refuse_settled(&stored, &runs)?;
        Ok((stored, runs))
    }

    fn left_open(&self, repository: &repository::Name, address: Address) -> Option<LeftOpen> {
        let seen = self
            .target(repository, &address)
            .and_then(|target| Ok(PullRequest::look_up(&target)?));
        match seen {
            Ok(seen) if seen.state() != State::Open => None,
            seen => Some(LeftOpen {
                address,
                unsure: seen.err(),
            }),
        }
    }

    pub(crate) fn reject_earlier(
        &self,
        change: &mut Change<'_>,
        rejected: &Stored,
        end: &End,
    ) -> Result<(), StudioError> {
        let runs = self.storage.runs_of(&rejected.id.ticket)?;
        end_earlier(change, &Line::up_to(rejected, &runs), end);
        return_to_draft(change, &rejected.id.ticket)
    }
}

fn end_line(change: &mut Change<'_>, line: &Line<'_>, last: &Stored, end: End) -> Vec<run::Id> {
    let took_over = last.run.worker.is_some();
    let earlier = match end.outcome {
        Outcome::Abandoned if !took_over => Vec::new(),
        _ => end_earlier(change, line, &end),
    };
    let id = &last.id;
    let mut run = last.run.clone();
    let ended = run.finish(id, end);
    change.record(id.ticket.clone(), ended);
    change.save_run(id.clone(), run);
    earlier
}

fn end_earlier(change: &mut Change<'_>, line: &Line<'_>, end: &End) -> Vec<run::Id> {
    let mut ended = Vec::new();
    for Stored { id, run, .. } in line.earlier() {
        if run.end.is_some() {
            continue;
        }
        let mut run = run.clone();
        let event = run.finish(id, end.clone());
        change.record(id.ticket.clone(), event);
        change.save_run(id.clone(), run);
        ended.push(id.clone());
    }
    ended
}

fn return_to_draft(change: &mut Change<'_>, id: &ticket::Id) -> Result<(), StudioError> {
    let before = change.ticket(id)?.ticket;
    match before.fields.status {
        Status::Ready | Status::Accepted => {
            let mut ticket = before.clone();
            ticket.fields.status = Status::Draft;
            ticket.fields.review = None;
            save_edited(change, &before, ticket)
        }
        Status::Draft | Status::Done | Status::Scrapped => Ok(()),
    }
}
