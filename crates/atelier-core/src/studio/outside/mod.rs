pub(crate) mod pull_request;
mod recording;
pub(crate) mod worker;

use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;

use crate::domain::history::{Event, Kind};
use crate::domain::report::Report;
use crate::domain::run::{self, Run};
use crate::domain::{repository, ticket};
use crate::storage;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::outside::worker::{Idleness, see_workers};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Studio,
    Ticket(ticket::Id),
    Paseo,
    Worker(run::Id),
    PullRequest(repository::PullRequest),
}

impl Display for Source {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Studio => write!(f, "the studio"),
            Self::Ticket(id) => write!(f, "the studio, for the records of {id}"),
            Self::Paseo => write!(f, "Paseo"),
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

    pub(crate) fn has_recorded(&self, event: &Event) -> bool {
        event.is_in(&self.recorded)
    }

    fn run(&self, id: &run::Id) -> Option<&Run> {
        let known = self.runs.iter().find(|known| known.id == *id)?;
        Some(&known.run)
    }
}

#[derive(Debug)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    Current,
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

    fn belongs_to(&self, run: &Run) -> bool {
        let is_request = matches!(
            self.event.kind,
            Kind::RequestOpened(_) | Kind::RequestClosed(_)
        );
        match &run.end {
            None => true,
            Some(end) => is_request && self.event.time <= end.at,
        }
    }

    pub(crate) fn current(run: &run::Id, time: Timestamp, kind: Kind) -> Self {
        Self::new(run, time, kind, Standing::Current)
    }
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
        let now = Timestamp::now();
        let active: Vec<_> = dossier.active().collect();
        let mut unreachable = Vec::new();
        let mut found = Vec::new();
        for (run, seen) in see_workers(&active, &mut unreachable) {
            let idleness = Idleness::without_observations(now);
            found.extend(seen.trouble(run, &dossier.recorded, idleness));
            match seen.requests(run) {
                Ok(requests) => found.extend(requests),
                Err(reason) => {
                    unreachable.push(Failure::new(Source::Worker(run.clone()), reason));
                }
            }
        }
        for seen in self.see_pull_requests(&active, &mut unreachable) {
            found.extend(seen.changes());
            found.extend(seen.finished_ci().and_then(|ci| ci.settled_at(now)));
        }
        let events = found.into_iter().map(|found| found.event);
        Ok(LiveHistory {
            unrecorded: events
                .filter(|event| !dossier.has_recorded(event))
                .collect(),
            stored,
            unreachable,
        })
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
