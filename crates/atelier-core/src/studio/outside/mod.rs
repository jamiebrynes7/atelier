pub(crate) mod pull_request;
mod recording;
pub(crate) mod worker;

use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;

use crate::domain::history::{Event, Key, Kind};
use crate::domain::report::Report;
use crate::domain::run::{self, Run};
use crate::domain::{agent, repository, ticket};
use crate::storage;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::outside::pull_request::PullRequestSeen;
use crate::studio::outside::worker::{Idleness, WorkerSeen, see_workers};
use crate::studio::runs::succession::{ancestry, last_in_line, replaced_by};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Studio,
    Ticket(ticket::Id),
    Paseo,
    Thread(agent::Id),
    Worker(run::Id),
    PullRequest(repository::PullRequest),
}

impl Display for Source {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Studio => write!(f, "the studio"),
            Self::Ticket(id) => write!(f, "the studio, for the records of {id}"),
            Self::Paseo => write!(f, "Paseo"),
            Self::Thread(thread) => write!(f, "Paseo, for the thread {thread}"),
            Self::Worker(run) => write!(f, "Paseo, for the worker of {run}"),
            Self::PullRequest(address) => write!(f, "GitHub, for {address}"),
        }
    }
}

#[derive(Debug)]
pub struct Failure {
    pub source: Source,
    pub reason: StudioError,
}

impl Failure {
    pub(crate) fn new(source: Source, reason: impl Into<StudioError>) -> Self {
        Self {
            source,
            reason: reason.into(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Dossier {
    pub(crate) ticket: ticket::Id,
    pub(crate) runs: Vec<KnownRun>,
    pub(crate) recorded: Vec<Event>,
}

impl Dossier {
    pub(crate) fn active(&self) -> impl Iterator<Item = &KnownRun> {
        self.runs.iter().filter(|known| known.run.end.is_none())
    }

    pub(crate) fn with_worker(&self) -> impl Iterator<Item = &KnownRun> {
        self.active()
            .filter(|known| replaced_by(&known.id, self.runs()).is_none())
    }

    pub(crate) fn unfinished(&self) -> impl Iterator<Item = &KnownRun> {
        let last = last_in_line(self.runs());
        last.filter_map(|(id, _)| self.run(id))
    }

    pub(crate) fn delivery_of<'a>(
        &'a self,
        last: &'a KnownRun,
    ) -> Option<(&'a KnownRun, &'a repository::PullRequest)> {
        let mut line = ancestry(&last.id, &last.run, self.runs());
        line.find_map(|(id, run)| {
            let known = self.run(id).filter(|_| run.end.is_none())?;
            let address = known.report.as_ref().and_then(Report::pull_request)?;
            Some((known, address))
        })
    }

    pub(crate) fn run(&self, id: &run::Id) -> Option<&KnownRun> {
        self.runs.iter().find(|known| known.id == *id)
    }

    pub(crate) fn has_recorded(&self, event: &Event) -> bool {
        event.is_in(&self.recorded)
    }

    pub(crate) fn runs(&self) -> impl Iterator<Item = (&run::Id, &Run)> + Clone {
        self.runs.iter().map(|known| (&known.id, &known.run))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct KnownRun {
    pub(crate) id: run::Id,
    pub(crate) run: Run,
    pub(crate) report: Option<Report>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) run: run::Id,
    pub(crate) event: Event,
    pub(crate) standing: Standing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Standing {
    Current,
    Closes(Vec<Key>),
    Past,
}

impl Found {
    fn new(run: &run::Id, time: Timestamp, kind: Kind, standing: Standing) -> Self {
        Self {
            run: run.clone(),
            event: Event { time, kind },
            standing,
        }
    }

    fn still_counts<'a>(
        &self,
        mut runs: impl Iterator<Item = (&'a run::Id, &'a Run)> + Clone,
    ) -> bool {
        let is_replaced = replaced_by(&self.run, runs.clone()).is_some();
        let Some((_, run)) = runs.find(|(id, _)| **id == self.run) else {
            return false;
        };
        match (&self.event.kind, &run.end) {
            (
                Kind::WorkerStopped(_)
                | Kind::WorkerFailed(_)
                | Kind::RequestOpened(_)
                | Kind::RequestClosed(_),
                _,
            ) if is_replaced => false,
            (_, None) => true,
            (Kind::RequestOpened(_) | Kind::RequestClosed(_), Some(end)) => {
                self.event.time <= end.at
            }
            (_, Some(_)) => false,
        }
    }

    pub(crate) fn current(run: &run::Id, time: Timestamp, kind: Kind) -> Self {
        Self::new(run, time, kind, Standing::Current)
    }
}

#[derive(Debug)]
pub(crate) struct Outside {
    pub(crate) workers: Vec<(run::Id, WorkerSeen)>,
    pub(crate) pull_requests: Vec<PullRequestSeen>,
    pub(crate) found: Vec<Found>,
    pub(crate) failures: Vec<Failure>,
}

#[derive(Debug)]
pub struct LiveHistory {
    pub stored: storage::history::Stored,
    pub unrecorded: Vec<Event>,
    pub unreachable: Vec<Failure>,
}

impl Studio {
    pub fn live_history(&self, id: &ticket::Id) -> Result<LiveHistory, StudioError> {
        let stored = self.storage.history(id)?;
        let dossier = match self.dossier(id) {
            Ok(dossier) => dossier,
            Err(reason) => {
                return Ok(LiveHistory {
                    stored,
                    unrecorded: Vec::new(),
                    unreachable: vec![Failure::new(Source::Ticket(id.clone()), reason)],
                });
            }
        };
        let Outside {
            found, failures, ..
        } = self.look_outside(&dossier, Timestamp::now());
        let events = found.into_iter().map(|found| found.event);
        Ok(LiveHistory {
            unrecorded: events
                .filter(|event| !dossier.has_recorded(event))
                .collect(),
            stored,
            unreachable: failures,
        })
    }

    pub(crate) fn look_outside(&self, dossier: &Dossier, now: Timestamp) -> Outside {
        let active: Vec<_> = dossier.active().collect();
        let with_worker: Vec<_> = dossier.with_worker().collect();
        let mut failures = Vec::new();
        let mut found = Vec::new();
        let mut workers = Vec::new();
        for (run, seen) in see_workers(&with_worker, &mut failures) {
            let idleness = Idleness::without_observations(now);
            found.extend(seen.trouble(run, &dossier.recorded, idleness));
            match seen.requests(run) {
                Ok(requests) => found.extend(requests),
                Err(reason) => failures.push(Failure::new(Source::Worker(run.clone()), reason)),
            }
            workers.push((run.clone(), seen));
        }
        let pull_requests = self.see_pull_requests(&active, &mut failures);
        for seen in &pull_requests {
            found.extend(seen.changes());
            found.extend(seen.finished_ci().and_then(|ci| ci.settled_at(now)));
        }
        Outside {
            workers,
            pull_requests,
            found,
            failures,
        }
    }

    pub(crate) fn dossier(&self, id: &ticket::Id) -> Result<Dossier, StudioError> {
        let mut runs = Vec::new();
        for stored in self.storage.runs_of(id)? {
            let report = self.storage.report(&stored)?;
            runs.push(KnownRun {
                id: stored.id,
                run: stored.run,
                report,
            });
        }
        Ok(Dossier {
            ticket: id.clone(),
            runs,
            recorded: self.storage.history(id)?.events,
        })
    }
}
