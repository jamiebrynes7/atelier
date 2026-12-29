use crate::domain::report::Report;
use crate::domain::repository::{Commit, PullRequest};
use crate::domain::run;
use crate::domain::ticket::{self, Status};
use crate::domain::title::Title;
use crate::github::pull_request::State;
use crate::studio::outside::pull_request::PullRequestSeen;
use crate::studio::outside::worker::WorkerSeen;
use crate::studio::outside::{KnownRun, Outside};
use crate::studio::reconciling::Record;
use crate::studio::runs::succession::{ancestry, open_successor};

#[derive(Debug)]
pub struct Finding {
    pub ticket: ticket::Id,
    pub title: Title,
    pub run: run::Id,
    run_kind: run::Kind,
    pub pull_request: Option<PullRequest>,
    pub situation: Situation,
    pub has_unsaved_report: bool,
}

impl Finding {
    pub fn remedies(&self) -> &'static [Remedy] {
        match (&self.situation, self.run_kind) {
            (Situation::ThreadGone, _) => &[Remedy::Claim],
            (Situation::NotMerged, _) => &[Remedy::Merge],
            (Situation::MergedUnaccepted { .. }, _) => &[Remedy::CheckWhatWasMerged],
            (Situation::ClosedUnmerged, _) => &[Remedy::AbandonRun, Remedy::ReopenPullRequest],
            (Situation::WorkerGone, run::Kind::Probe) => &[Remedy::AbandonRun],
            (Situation::WorkerGone, run::Kind::Change) => {
                &[Remedy::ReplaceWorker, Remedy::AbandonRun]
            }
        }
    }

    pub(super) fn all_in(
        record: &Record,
        outside: &Outside,
        left_open: &[PullRequestSeen],
    ) -> Vec<Self> {
        let runs = record.dossier.runs();
        let last_in_line = record
            .dossier
            .active()
            .filter(|known| open_successor(&known.id, runs.clone()).is_none());
        let started = last_in_line.filter(|known| known.run.worker.is_some());
        let open = started.filter_map(|known| Self::about(record, known, outside));
        let ended = left_open.iter().filter_map(|seen| {
            let known = record.dossier.run(&seen.run)?;
            let address = seen.pull_request.address.clone();
            Some(Self::new(
                record,
                known,
                Some(address),
                Situation::ThreadGone,
            ))
        });
        open.chain(ended).collect()
    }

    fn new(
        record: &Record,
        known: &KnownRun,
        pull_request: Option<PullRequest>,
        situation: Situation,
    ) -> Self {
        Self {
            ticket: record.ticket.id.clone(),
            title: record.ticket.fields.title.clone(),
            run: known.id.clone(),
            run_kind: known.run.kind,
            pull_request,
            situation,
            has_unsaved_report: false,
        }
    }

    fn about(record: &Record, known: &KnownRun, outside: &Outside) -> Option<Self> {
        let mut workers = outside.workers.iter();
        let worker = workers.find(|(run, _)| *run == known.id);
        let worker = worker.map(|(_, worker)| worker);
        let delivery = delivery_of(record, known);
        let of_pull_request = match &delivery {
            Some((deliverer, address)) => {
                let mut seen = outside.pull_requests.iter().map(|seen| &seen.pull_request);
                let seen = seen.find(|seen| seen.address == **address)?;
                match seen.state() {
                    State::Open => None,
                    State::Closed => Some(Situation::ClosedUnmerged),
                    State::Merged => {
                        let accepted = match record.ticket.fields.status {
                            Status::Accepted => deliverer.run.accepted_commit().cloned(),
                            _ => None,
                        };
                        if accepted.as_ref() == Some(&seen.head) {
                            return None;
                        }
                        Some(Situation::MergedUnaccepted {
                            merged: seen.head.clone(),
                            accepted,
                        })
                    }
                }
            }
            None => None,
        };
        let situation = match of_pull_request {
            Some(situation) => situation,
            None if known.report.is_none() && is_lost(worker?) => Situation::WorkerGone,
            None if delivery.is_some() && record.ticket.fields.status == Status::Accepted => {
                Situation::NotMerged
            }
            None => Situation::ThreadGone,
        };
        let saved_at = known.report.as_ref().map(|report| report.reported_at);
        let reported_at = worker.and_then(WorkerSeen::reported_at);
        let address = delivery.map(|(_, address)| address.clone());
        Some(Self {
            has_unsaved_report: reported_at > saved_at,
            ..Self::new(record, known, address, situation)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Situation {
    ThreadGone,
    NotMerged,
    MergedUnaccepted {
        merged: Commit,
        accepted: Option<Commit>,
    },
    ClosedUnmerged,
    WorkerGone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remedy {
    Claim,
    Merge,
    CheckWhatWasMerged,
    ReplaceWorker,
    AbandonRun,
    ReopenPullRequest,
}

fn delivery_of<'a>(
    record: &'a Record,
    last: &'a KnownRun,
) -> Option<(&'a KnownRun, &'a PullRequest)> {
    let mut line = ancestry(&last.id, &last.run, record.dossier.runs());
    line.find_map(|(id, run)| {
        let known = record.dossier.run(id).filter(|_| run.end.is_none())?;
        let address = known.report.as_ref().and_then(Report::pull_request)?;
        Some((known, address))
    })
}

fn is_lost(worker: &WorkerSeen) -> bool {
    worker.is_gone() && worker.reported_at().is_none()
}
