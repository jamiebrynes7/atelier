use jiff::{SignedDuration, Timestamp};

use crate::domain::history::{CiResult, Kind, Proposal};
use crate::domain::{repository, run};
use crate::github::pull_request::{CiOutcome, PullRequest, State};
use crate::program::ask_each;
use crate::studio::Studio;
use crate::studio::outside::{Dossier, Failure, Found, KnownRun, Source, Standing};

pub(crate) const CI_SETTLED: SignedDuration = SignedDuration::from_secs(30);

#[derive(Debug)]
pub(crate) struct PullRequestSeen {
    pub(crate) run: run::Id,
    opened_by: Option<run::Id>,
    pub(crate) pull_request: PullRequest,
}

impl PullRequestSeen {
    pub(crate) fn changes(&self) -> Vec<Found> {
        let proposal = |run: &run::Id| Proposal {
            run: run.clone(),
            pr: self.pull_request.address.clone(),
        };
        let mut found = Vec::new();
        if let Some(run) = &self.opened_by {
            let opened = Kind::PrOpened(proposal(run));
            let opened_at = self.pull_request.opened_at;
            found.push(Found::new(run, opened_at, opened, Standing::Past));
        }
        let run = &self.run;
        if let Some(at) = self.pull_request.merged_at() {
            let merged = Kind::PrMerged(proposal(run));
            found.push(Found::new(run, at, merged, Standing::Current));
        }
        if let Some(at) = self.pull_request.closed_at() {
            let closed = Kind::PrClosed(proposal(run));
            found.push(Found::new(run, at, closed, Standing::Current));
        }
        found
    }

    pub(crate) fn finished_ci(&self) -> Option<UnsettledCi> {
        let ci = self.pull_request.finished_ci()?;
        let result = CiResult {
            run: self.run.clone(),
            pr: self.pull_request.address.clone(),
            commit: self.pull_request.head.clone(),
            link: ci.link,
        };
        let kind = match ci.outcome {
            CiOutcome::Passed => Kind::CiPassed(result),
            CiOutcome::Failed => Kind::CiFailed(result),
        };
        let standing = match self.pull_request.state() {
            State::Open => Standing::Current,
            State::Merged | State::Closed => Standing::Past,
        };
        let found = Found::new(&self.run, ci.finished_at, kind, standing);
        Some(UnsettledCi(found))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnsettledCi(Found);

impl UnsettledCi {
    pub(crate) fn settled_at(self, now: Timestamp) -> Option<Found> {
        (now.duration_since(self.0.event.time) >= CI_SETTLED).then_some(self.0)
    }

    pub(crate) fn confirmed_by(self, last_look: &[Self], dossiers: &[Dossier]) -> Option<Found> {
        let Self(found) = self;
        let mut dossiers = dossiers.iter();
        let was_seen = last_look.iter().any(|Self(last)| last.event == found.event);
        (was_seen || dossiers.any(|dossier| dossier.has_recorded(&found.event))).then_some(found)
    }
}

impl Studio {
    pub(crate) fn see_pull_requests(
        &self,
        active: &[&KnownRun],
        failures: &mut Vec<Failure>,
    ) -> Vec<PullRequestSeen> {
        let address = |known: &KnownRun| known.report.as_ref()?.pull_request().cloned();
        let mut latest: Vec<(repository::PullRequest, &KnownRun)> = Vec::new();
        for known in active {
            let Some(address) = address(known) else {
                continue;
            };
            match latest.iter_mut().find(|(seen, _)| *seen == address) {
                Some((_, run)) => *run = known,
                None => latest.push((address, known)),
            }
        }
        let mut targets = Vec::new();
        for (pull_request, known) in latest {
            match self.target(&known.run.repository, &pull_request) {
                Ok(target) => targets.push((known.id.clone(), target)),
                Err(reason) => {
                    let source = Source::Ticket(known.id.ticket.clone());
                    failures.push(Failure::new(source, reason));
                }
            }
        }
        let answers = ask_each(targets, |(run, target)| {
            (
                run,
                target.address.clone(),
                PullRequest::look_up_when_decided(&target),
            )
        });
        let mut seen = Vec::new();
        for (run, pull_request, answer) in answers {
            match answer {
                Ok(found) => {
                    let delivers = |known: &&&KnownRun| {
                        address(known).as_ref() == Some(&pull_request)
                            && known.run.dispatched_at <= found.opened_at
                    };
                    let delivering = active.iter().filter(delivers);
                    seen.push(PullRequestSeen {
                        run,
                        opened_by: delivering
                            .max_by_key(|known| known.run.dispatched_at)
                            .map(|known| known.id.clone()),
                        pull_request: found,
                    });
                }
                Err(reason) => {
                    failures.push(Failure::new(Source::PullRequest(pull_request), reason));
                }
            }
        }
        seen
    }
}
