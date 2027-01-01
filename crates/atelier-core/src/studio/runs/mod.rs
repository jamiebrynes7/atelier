pub mod continuing;
pub mod ending;
pub(crate) mod interrupted;
pub(crate) mod launch;
mod new_worktree;
pub mod shared;
pub mod starting;
pub(crate) mod succession;

use std::time::Duration;

use crate::checkout::Checkout;
use crate::domain::agent;
use crate::domain::brief::{self, Brief};
use crate::domain::continuation::Continuation;
use crate::domain::criteria::Selection;
use crate::domain::history::{Continued, Event, Kind, RunStart};
use crate::domain::host;
use crate::domain::instructions::{self, Values};
use crate::domain::passage::Passage;
use crate::domain::repository::{self, Branch, Commit, Repository};
use crate::domain::run::{self, End, FailedDispatch, Outcome, Run, Step, Worker};
use crate::domain::ticket::{self, Status, Ticket};
use crate::domain::worker::{self, Model, PermissionMode, Provider};
use crate::paseo::inspect::Inspected;
use crate::paseo::labels::{Labels, StudioDirectory};
use crate::paseo::plugin::{Plugin, Unavailable, WorkerLabel};
use crate::paseo::provider;
use crate::paseo::workspace::NewAgent;
use crate::storage;
use crate::storage::change::Change;
use crate::storage::lock::Lock;
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::instructions::Templates;
use crate::studio::runs::launch::Site;
use crate::studio::runs::shared::KeptAgent;
use crate::studio::slots::{Room, Slots};
use crate::studio::tickets::{now, save_edited};

const A_MOMENT: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub struct Dispatched {
    pub stored: Stored,
    pub kept: Vec<KeptAgent>,
}

#[derive(Debug)]
struct Prepared {
    studio: StudioDirectory,
    repository: Repository,
    templates: Templates,
    assignment: Assignment,
    project: Checkout,
}

#[derive(Debug)]
struct Reserved {
    id: run::Id,
    run: Run,
    ticket: Ticket,
    brief: String,
    labels: Labels,
    _lock: Lock,
}

impl Reserved {
    fn title(&self) -> String {
        title_of(&self.ticket)
    }
}

fn title_of(ticket: &Ticket) -> String {
    format!("{}{}", title_prefix(&ticket.id), ticket.fields.title)
}

fn title_prefix(ticket: &ticket::Id) -> String {
    format!("{ticket}: ")
}

#[derive(Debug, Clone, Default)]
pub struct WorkerChoice {
    pub model: Option<Model>,
    pub permission_mode: Option<PermissionMode>,
}

#[derive(Debug)]
struct Assignment {
    provider: Provider,
    model: Option<Model>,
    permission_mode: Option<PermissionMode>,
}

impl Assignment {
    fn of(
        repository: &Repository,
        choice: &WorkerChoice,
        configured: worker::Settings,
    ) -> Result<Self, StudioError> {
        let provider = configured
            .provider
            .ok_or_else(|| StudioError::NoProvider(repository.name.clone()))?;
        let offered = provider::models(&provider)?;
        let model = choice.model.clone().or(configured.model);
        if let Some(model) = &model
            && !offered.contains(model)
        {
            return Err(StudioError::UnknownModel {
                provider,
                model: model.clone(),
                offered,
            });
        }
        let permission_mode = match (&choice.permission_mode, configured.permission_mode) {
            (None, configured) => configured,
            (Some(requested), configured) => {
                let configured = match configured {
                    Some(configured) => configured,
                    None => provider::default_mode(&provider)?
                        .ok_or_else(|| StudioError::NoDefaultMode(provider.clone()))?,
                };
                if !requested.is_at_least_as_strict_as(&configured, &provider) {
                    return Err(StudioError::LooserMode {
                        requested: requested.clone(),
                        configured,
                    });
                }
                Some(requested.clone())
            }
        };
        Ok(Self {
            provider,
            model,
            permission_mode,
        })
    }
}

#[derive(Debug)]
struct Reservation<'a> {
    id: run::Id,
    run: Run,
    ticket: Ticket,
    thread: &'a agent::Id,
    context: &'a Passage,
    start: brief::Start<'a>,
}

impl Studio {
    fn prepare(
        &self,
        name: &repository::Name,
        kind: Option<&storage::kind::Stored>,
        work: instructions::Name,
        choice: &WorkerChoice,
    ) -> Result<Prepared, StudioError> {
        let repository = self.storage.repository(name)?.repository;
        let templates = self.templates(kind, work)?;
        let configured = self.worker_settings(&repository)?;
        let assignment = Assignment::of(&repository, choice, configured)?;
        Plugin::find()?
            .ok_or(Unavailable::NotInstalled)?
            .availability()?;
        let project = self.checkout_of(&repository)?;
        Ok(Prepared {
            studio: self.studio_directory()?,
            repository,
            templates,
            assignment,
            project,
        })
    }

    fn once_there_is_room<T>(
        &self,
        successor_of: Option<&run::Id>,
        reserve: impl Fn(&mut Change<'_>) -> Result<T, StudioError>,
    ) -> Result<T, StudioError> {
        let host = host::Name::Local;
        let mut slots = Slots::default();
        loop {
            let mut change = self.storage.begin()?;
            let cap = self.storage.host(host)?.worker_cap;
            match slots.room(&self.storage, host, cap, successor_of)? {
                Room::Free => return reserve(&mut change),
                Room::Full(occupants) => {
                    return Err(StudioError::HostFull {
                        host,
                        cap,
                        occupants,
                    });
                }
                Room::Unknown(agents) => {
                    drop(change);
                    slots.ask_about(&agents);
                }
            }
        }
    }

    fn reserve(
        &self,
        change: &mut Change<'_>,
        prepared: &Prepared,
        reservation: Reservation<'_>,
    ) -> Result<Reserved, StudioError> {
        let Reservation {
            id,
            mut run,
            ticket,
            thread,
            context,
            start,
        } = reservation;
        if change.is_thread_locked(thread)? {
            return Err(StudioError::ThreadBusy(thread.clone()));
        }
        if let brief::Start::Continuing(handover) = &start {
            run.continues = Some(handover.continuation.clone());
        }
        let probes = self.answered_blockers(&ticket)?;
        let repository = &prepared.repository;
        let values = Values {
            id: &id,
            run: &run,
            title: &ticket.fields.title,
            base_branch: &repository.settings.base_branch,
            review_level: ticket.fields.review.unwrap_or_default(),
        };
        let about = self.storage.repository_brief(&repository.name)?;
        let brief = Brief {
            values: &values,
            context,
            start,
            probes: &probes,
            about_repository: about.parse().ok().as_ref(),
            instructions: &prepared.templates.fill(&values)?,
        }
        .to_string();
        let continued = run.continues.as_ref().map(|continues| Continued {
            continues: continues.run.clone(),
            because: continues.because,
        });
        let started = Event {
            time: run.dispatched_at,
            kind: Kind::RunStarted(RunStart {
                run: id.clone(),
                run_kind: run.kind,
                repository: run.repository.clone(),
                host: run.host,
                continued,
            }),
        };
        let lock = self.storage.try_to_lock_start(&id)?;
        let lock = lock.ok_or_else(|| StudioError::StartGoing(id.clone()))?;
        change.record(id.ticket.clone(), started);
        change.add_run(id.clone(), run.clone(), brief.clone());
        change.commit(&format!("run: dispatch {id}"))?;
        let labels = Labels::of_worker(
            WorkerLabel::of(&run).into(),
            &prepared.studio,
            ticket.home.workstream(),
            thread,
            &id,
            &repository.name,
        );
        Ok(Reserved {
            labels,
            id,
            run,
            ticket,
            brief,
            _lock: lock,
        })
    }

    fn launch(
        &self,
        reserved: &Reserved,
        assignment: &Assignment,
        site: &Site<'_>,
    ) -> Result<Stored, StudioError> {
        let id = &reserved.id;
        let launched = site.launch(&NewAgent {
            provider: &assignment.provider,
            model: assignment.model.as_ref(),
            thinking: None,
            permission_mode: assignment.permission_mode.as_ref(),
            title: &reserved.title(),
            labels: &reserved.labels,
            prompt: &reserved.brief,
        });
        let launched = match launched {
            Ok(launched) => launched,
            Err(failure) => return Err(self.fail_dispatch(id, failure)),
        };
        let mut worker = launched.worker.clone();
        if let Ok(inspected) = Inspected::of(&worker.agent, A_MOMENT) {
            worker.fill_in(inspected.settings());
        }
        if let Err(error) = self.record_worker(id, worker) {
            let failure = FailedDispatch {
                step: Step::RecordWorker,
                reason: error.to_string(),
                left_behind: launched.undo(),
            };
            return Err(self.fail_dispatch(id, failure));
        }
        Ok(self.storage.run(id)?)
    }

    fn record_worker(&self, id: &run::Id, worker: Worker) -> Result<(), StudioError> {
        let mut change = self.storage.begin()?;
        let mut run = change.run(id)?;
        if let Some(outcome) = run.outcome() {
            return Err(StudioError::AlreadyEnded {
                run: id.clone(),
                outcome,
            });
        }
        run.worker = Some(worker);
        if let Some(continues) = &run.continues {
            self.take_over(&mut change, continues)?;
        }
        change.save_run(id.clone(), run);
        Ok(change.commit(&format!("run: record the worker of {id}"))?)
    }

    fn take_over(
        &self,
        change: &mut Change<'_>,
        continues: &Continuation,
    ) -> Result<(), StudioError> {
        let earlier = self.storage.run(&continues.run)?;
        if earlier.run.end.is_none() && self.storage.report(&earlier)?.is_none() {
            let mut run = earlier.run;
            let ended = run.finish(&earlier.id, End::new(now()?, Outcome::Abandoned));
            change.record(earlier.id.ticket.clone(), ended);
            change.save_run(earlier.id, run);
        }
        let before = change.ticket(&continues.run.ticket)?.ticket;
        if before.fields.status == Status::Accepted {
            let mut ticket = before.clone();
            ticket.fields.status = Status::Ready;
            save_edited(change, &before, ticket)?;
        }
        Ok(())
    }

    fn fail_dispatch(&self, id: &run::Id, failure: FailedDispatch) -> StudioError {
        let run = id.clone();
        match self.record_failed_dispatch(id, failure.clone()) {
            Ok(()) => StudioError::DispatchFailed { run, failure },
            Err(unrecorded) => StudioError::DispatchFailedUnrecorded {
                run,
                failure,
                unrecorded: Box::new(unrecorded),
            },
        }
    }

    fn record_failed_dispatch(
        &self,
        id: &run::Id,
        failure: FailedDispatch,
    ) -> Result<(), StudioError> {
        self.record_failed_dispatch_in(self.storage.begin()?, id, failure)
    }

    fn record_failed_dispatch_in(
        &self,
        mut change: Change<'_>,
        id: &run::Id,
        failure: FailedDispatch,
    ) -> Result<(), StudioError> {
        let mut run = change.run(id)?;
        if run.end.is_none() {
            let ended = run.finish(id, End::new(now()?, Outcome::Failed));
            change.record(id.ticket.clone(), ended);
        }
        if let Some(end) = &mut run.end {
            end.failed_dispatch = Some(failure);
        }
        change.save_run(id.clone(), run);
        Ok(change.commit(&format!("run: {id} failed to start"))?)
    }
}

fn new_run(
    repository: &Repository,
    ticket: &Ticket,
    kind: run::Kind,
    selection: Selection,
    branch: Branch,
    base_commit: Commit,
) -> Result<Run, StudioError> {
    Ok(Run {
        kind,
        ticket_kind: ticket.fields.kind.clone(),
        repository: repository.name.clone(),
        host: host::Name::Local,
        branch,
        base_commit,
        criteria: selection.criteria,
        criteria_chosen: selection.is_chosen,
        dispatched_at: now()?,
        continues: None,
        worker: None,
        accepted: None,
        end: None,
    })
}
