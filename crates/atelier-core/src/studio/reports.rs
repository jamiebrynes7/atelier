use std::ops::ControlFlow;
use std::panic::resume_unwind;
use std::thread;

use jiff::Timestamp;

use crate::domain::history::{Event, Kind};
use crate::domain::report::{Findings, Report};
use crate::domain::request::Request;
use crate::domain::run::{self, End, Outcome};
use crate::domain::{agent, worker};
use crate::github::pull_request::PullRequest;
use crate::paseo::chat::Chat;
use crate::paseo::inspect::{Inspected, Turn};
use crate::paseo::{PATIENCE, chat};
use crate::program;
use crate::storage::error::Unreadable;
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::runs::succession::replaced_by;
use crate::studio::tickets::Edited;

#[derive(Debug)]
pub struct Collected {
    pub stored: Stored,
    pub report: Report,
    pub ignored: Vec<String>,
    pub edited: Edited,
}

impl Collected {
    fn already(stored: Stored, report: Report) -> Self {
        Self {
            stored,
            report,
            ignored: Vec::new(),
            edited: Edited::Unchanged,
        }
    }
}

enum SoFar {
    Open {
        stored: Stored,
        saved: Option<Report>,
    },
    Final(Collected),
}

impl SoFar {
    fn before(self, reported_at: Timestamp) -> ControlFlow<Collected, Stored> {
        match self {
            Self::Final(collected) => ControlFlow::Break(collected),
            Self::Open {
                stored,
                saved: Some(saved),
            } if saved.reported_at >= reported_at => {
                ControlFlow::Break(Collected::already(stored, saved))
            }
            Self::Open { stored, .. } => ControlFlow::Continue(stored),
        }
    }
}

#[derive(Debug)]
pub struct Shown {
    pub stored: Stored,
    pub continued_by: Option<run::Id>,
    pub report: Option<Report>,
    pub request: Result<Option<Request>, chat::Error>,
    pub pull_request: Result<Option<PullRequest>, StudioError>,
}

#[derive(Debug, Default)]
pub struct Requests {
    pub open: Vec<OpenRequest>,
    pub unreadable: Vec<UnreadableRun>,
}

#[derive(Debug)]
pub struct OpenRequest {
    pub run: run::Id,
    pub agent: agent::Id,
    pub request: Request,
}

#[derive(Debug)]
pub struct UnreadableRun {
    pub run: run::Id,
    pub reason: Reason,
}

#[derive(Debug, thiserror::Error)]
pub enum Reason {
    #[error(transparent)]
    Record(Unreadable),
    #[error(transparent)]
    Chat(chat::Error),
}

impl Studio {
    pub fn collect_report(&self, id: &run::Id) -> Result<Collected, StudioError> {
        self.save_latest_report(id, None)
    }

    pub(crate) fn collect_report_made_at(
        &self,
        id: &run::Id,
        time: Timestamp,
    ) -> Result<Collected, StudioError> {
        self.save_latest_report(id, Some(time))
    }

    fn save_latest_report(
        &self,
        id: &run::Id,
        made_at: Option<Timestamp>,
    ) -> Result<Collected, StudioError> {
        let stored = match self.report_so_far(id)? {
            SoFar::Final(collected) => return Ok(collected),
            SoFar::Open { stored, .. } => stored,
        };
        let Some(worker) = &stored.run.worker else {
            return Err(StudioError::NoWorker(id.clone()));
        };
        let chat = Chat::of(&worker.agent).map_err(|reason| StudioError::Chat {
            run: id.clone(),
            reason,
        })?;
        let call = chat
            .latest_report()
            .ok_or_else(|| StudioError::NotReported(id.clone()))?;
        if made_at.is_some_and(|time| time != call.at) {
            return Err(StudioError::ReportedAgain(id.clone()));
        }
        if let ControlFlow::Break(collected) = self.report_so_far(id)?.before(call.at) {
            return Ok(collected);
        }
        let repository = self.storage.repository(&stored.run.repository)?.repository;
        let checked = Findings::check(&call.input, &stored.run, &repository.settings.remote)
            .map_err(|problems| StudioError::InvalidReport {
                run: id.clone(),
                problems,
            })?;
        let report = Report {
            reported_at: call.at,
            findings: checked.findings,
        };
        let observed = match worker.is_fully_known() {
            true => worker::Settings::default(),
            false => Inspected::of(&worker.agent, PATIENCE)
                .map(Inspected::settings)
                .unwrap_or_default(),
        };
        self.save_report(id, report, checked.ignored, observed)
    }

    pub(crate) fn check_collected(&self, stored: &Stored) -> Result<(), StudioError> {
        let Some(worker) = &stored.run.worker else {
            return Ok(());
        };
        let chat = match Chat::of(&worker.agent) {
            Err(chat::Error::AgentDeleted) => return Ok(()),
            chat => chat.map_err(|reason| StudioError::Chat {
                run: stored.id.clone(),
                reason,
            })?,
        };
        let saved = self.storage.report(stored)?;
        let saved_at = saved.map(|Report { reported_at, .. }| reported_at);
        let repository = self.storage.repository(&stored.run.repository)?.repository;
        let remote = &repository.settings.remote;
        let is_uncollected = chat.latest_report().is_some_and(|call| {
            Some(call.at) > saved_at && Findings::check(&call.input, &stored.run, remote).is_ok()
        });
        match is_uncollected {
            true => Err(StudioError::NotCollected(stored.id.clone())),
            false => Ok(()),
        }
    }

    fn report_so_far(&self, id: &run::Id) -> Result<SoFar, StudioError> {
        let stored = self.storage.run(id)?;
        let saved = self.storage.report(&stored)?;
        match (&stored.run.end, saved) {
            (None, saved) => Ok(SoFar::Open { stored, saved }),
            (Some(_), Some(saved)) => Ok(SoFar::Final(Collected::already(stored, saved))),
            (Some(end), None) => Err(StudioError::EndedWithoutReport {
                run: id.clone(),
                outcome: end.outcome,
            }),
        }
    }

    fn save_report(
        &self,
        id: &run::Id,
        report: Report,
        ignored: Vec<String>,
        observed: worker::Settings,
    ) -> Result<Collected, StudioError> {
        let mut change = self.storage.begin()?;
        let stored = match self.report_so_far(id)?.before(report.reported_at) {
            ControlFlow::Break(collected) => return Ok(collected),
            ControlFlow::Continue(stored) => stored,
        };
        let mut run = stored.run.clone();
        if let Some(worker) = &mut run.worker {
            worker.fill_in(observed);
        }
        let time = report.reported_at;
        let reported = Event {
            time,
            kind: Kind::of_report(id, &report.findings),
        };
        change.record(id.ticket.clone(), reported);
        if let Some(outcome) = report.findings.end_of_run() {
            let end = End::new(time, outcome);
            if outcome == Outcome::Rejected {
                self.reject_earlier(&mut change, &stored, &end)?;
            }
            let ended = run.finish(id, end);
            change.record(id.ticket.clone(), ended);
        }
        change.save_run(id.clone(), run);
        change.save_report(id.clone(), report.clone());
        change.commit(&format!("run: collect the report of {id}"))?;
        Ok(Collected {
            stored: self.storage.run(id)?,
            report,
            ignored,
            edited: Edited::Changed,
        })
    }

    pub fn show_run(&self, id: &run::Id) -> Result<Shown, StudioError> {
        let stored = self.storage.run(id)?;
        let report = self.storage.report(&stored)?;
        let runs = self.storage.entries_of(&id.ticket)?;
        let runs = runs
            .iter()
            .filter_map(|entry| Some((&entry.id, entry.run.as_ref().ok()?)));
        let continued_by = replaced_by(id, runs).cloned();
        let ask_worker = || match &stored.run.worker {
            Some(worker) => Chat::of(&worker.agent).and_then(|chat| chat.open_request()),
            None => Ok(None),
        };
        let ask_github = || match report.as_ref().and_then(Report::pull_request) {
            Some(address) => {
                let target = self.target(&stored.run.repository, address)?;
                Ok(Some(PullRequest::look_up(&target)?))
            }
            None => Ok(None),
        };
        let (request, pull_request) = thread::scope(|scope| {
            let asked = scope.spawn(ask_worker);
            let pull_request = ask_github();
            let request = asked.join().unwrap_or_else(|panic| resume_unwind(panic));
            (request, pull_request)
        });
        Ok(Shown {
            stored,
            continued_by,
            report,
            request,
            pull_request,
        })
    }

    pub fn open_requests(&self) -> Result<Requests, StudioError> {
        let mut requests = Requests::default();
        let mut active = Vec::new();
        for entry in self.storage.runs()? {
            if !entry.may_be_active() {
                continue;
            }
            match entry.run {
                Ok(run) => active.extend(run.worker.map(|worker| (entry.id, worker.agent))),
                Err(unreadable) => requests.unreadable.push(UnreadableRun {
                    run: entry.id,
                    reason: Reason::Record(unreadable),
                }),
            }
        }
        let asked = program::ask_each(active, |(run, agent)| {
            let request = Chat::of(&agent).and_then(|chat| chat.open_request());
            (run, agent, request)
        });
        for (run, agent, request) in asked {
            match request {
                Ok(Some(request)) => requests.open.push(OpenRequest {
                    run,
                    agent,
                    request,
                }),
                Ok(None) => {}
                Err(reason) => requests.unreadable.push(UnreadableRun {
                    run,
                    reason: Reason::Chat(reason),
                }),
            }
        }
        requests
            .open
            .sort_by_key(|open| (open.request.requested_at, open.run.clone()));
        Ok(requests)
    }
}

pub(crate) fn check_turn_ended(run: &run::Id, agent: &agent::Id) -> Result<(), StudioError> {
    match Turn::of(agent)? {
        Turn::Ended => Ok(()),
        Turn::Going => Err(StudioError::TurnNotEnded {
            run: run.clone(),
            agent: agent.clone(),
        }),
    }
}
