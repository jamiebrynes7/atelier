use std::time::Duration;

use crate::checkout::Origin;
use crate::domain::brief::Brief;
use crate::domain::history::{Event, Kind, RunStart};
use crate::domain::instructions::Values;
use crate::domain::passage::Passage;
use crate::domain::repository::{self, Branch, Commit, Repository};
use crate::domain::run::{self, End, FailedDispatch, Outcome, Run, Step, Worker};
use crate::domain::ticket::{self, Home, Status, Ticket};
use crate::domain::worker::{self, Model, PermissionMode, Provider};
use crate::domain::{agent, host};
use crate::paseo::inspect::Inspected;
use crate::paseo::plugin::{Plugin, Unavailable, WorkerLabel};
use crate::paseo::provider;
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::instructions::Templates;
use crate::studio::launch::Launch;
use crate::studio::slots::{Room, Slots};
use crate::studio::tickets::now;
use crate::studio::triage::refuse_closed;

const A_MOMENT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct StartArgs {
    pub ticket: ticket::Id,
    pub kind: run::Kind,
    pub repository: repository::Name,
    pub context: Passage,
    pub model: Option<Model>,
    pub permission_mode: Option<PermissionMode>,
    pub previous: Option<Passage>,
}

#[derive(Debug)]
struct Reserved {
    id: run::Id,
    run: Run,
    ticket: Ticket,
    brief: String,
}

#[derive(Debug)]
struct Assignment {
    provider: Provider,
    model: Option<Model>,
    permission_mode: Option<PermissionMode>,
}

impl Studio {
    pub fn start_run(&self, args: &StartArgs, thread: &agent::Id) -> Result<Stored, StudioError> {
        check_dispatch(
            &self.storage.ticket(&args.ticket)?.ticket,
            args.kind,
            thread,
        )?;
        let repository = self.storage.repository(&args.repository)?.repository;
        let templates = self.templates(args.kind)?;
        let assignment = Assignment::of(args, self.worker_settings(&repository)?)?;
        Plugin::find()?
            .ok_or(Unavailable::NotInstalled)?
            .availability()?;
        let project = self.checkout_of(&repository)?;
        let refused = |source| StudioError::Checkout {
            directory: project.path().to_path_buf(),
            source,
        };
        let prefix = run::Id::branch_prefix(&args.ticket);
        let Origin {
            base_commit,
            branches,
        } = project
            .origin(&repository.settings.base_branch, &prefix)
            .map_err(refused)?;
        let is_taken = |branch: &Branch| {
            let is_local = project.has_branch(branch).map_err(refused)?;
            Ok(is_local || branches.contains(branch))
        };

        let reserved =
            self.reserve(args, thread, &repository, &templates, base_commit, is_taken)?;
        let Reserved {
            id,
            run,
            ticket,
            brief,
        } = &reserved;
        let launch = Launch {
            project: &project,
            branch: &run.branch,
            base: &run.base_commit,
            title: format!("{}: {}", ticket.id, ticket.fields.title),
            label: WorkerLabel::of(run),
            brief,
            provider: &assignment.provider,
            model: assignment.model.as_ref(),
            permission_mode: assignment.permission_mode.as_ref(),
        };
        let launched = match launch.run() {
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

    fn reserve(
        &self,
        args: &StartArgs,
        thread: &agent::Id,
        repository: &Repository,
        templates: &Templates,
        base_commit: Commit,
        is_taken: impl Fn(&Branch) -> Result<bool, StudioError>,
    ) -> Result<Reserved, StudioError> {
        let host = host::Name::Local;
        let mut slots = Slots::default();
        loop {
            let mut change = self.storage.begin()?;
            let ticket = change.ticket(&args.ticket)?.ticket;
            check_dispatch(&ticket, args.kind, thread)?;
            let cap = self.storage.host(host)?.worker_cap;
            match slots.room(&self.storage, host, cap)? {
                Room::Free => {}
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
                    continue;
                }
            }
            let id = change.unused_run_id(&args.ticket)?;
            let branch = id.branch(&ticket.fields.title);
            if is_taken(&branch)? {
                return Err(StudioError::BranchTaken {
                    repository: repository.name.clone(),
                    branch,
                });
            }
            let run = Run {
                kind: args.kind,
                repository: repository.name.clone(),
                host,
                branch,
                base_commit,
                criteria: ticket.fields.criteria.items().to_vec(),
                dispatched_at: now()?,
                worker: None,
                end: None,
            };
            let values = Values {
                id: &id,
                run: &run,
                title: &ticket.fields.title,
                base_branch: &repository.settings.base_branch,
                review_level: ticket.fields.review.unwrap_or_default(),
            };
            let brief = Brief {
                values: &values,
                context: &args.context,
                previous: args.previous.as_ref(),
                about_repository: self
                    .storage
                    .repository_brief(&repository.name)?
                    .parse()
                    .ok()
                    .as_ref(),
                instructions: &templates.fill(&values)?,
            }
            .to_string();
            let started = Event {
                time: run.dispatched_at,
                kind: Kind::RunStarted(RunStart {
                    run: id.clone(),
                    run_kind: run.kind,
                    repository: run.repository.clone(),
                    host,
                }),
            };
            change.record(args.ticket.clone(), started);
            change.add_run(id.clone(), run.clone(), brief.clone());
            change.commit(&format!("run: dispatch {id}"))?;
            return Ok(Reserved {
                id,
                run,
                ticket,
                brief,
            });
        }
    }

    fn record_worker(&self, id: &run::Id, worker: Worker) -> Result<(), StudioError> {
        let mut change = self.storage.begin()?;
        let mut run = change.run(id)?;
        run.worker = Some(worker);
        change.save_run(id.clone(), run);
        Ok(change.commit(&format!("run: record the worker of {id}"))?)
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
        let mut change = self.storage.begin()?;
        let mut run = change.run(id)?;
        let (at, outcome) = (now()?, Outcome::Failed);
        let ended = run.finish(
            id,
            End {
                at,
                outcome,
                failed_dispatch: Some(failure),
            },
        );
        change.record(id.ticket.clone(), ended);
        change.save_run(id.clone(), run);
        Ok(change.commit(&format!("run: {id} failed to start"))?)
    }
}

fn check_dispatch(ticket: &Ticket, kind: run::Kind, thread: &agent::Id) -> Result<(), StudioError> {
    refuse_closed(ticket)?;
    let id = ticket.id.clone();
    match &ticket.fields.lease {
        Some(holder) if holder == thread => {}
        Some(holder) => {
            return Err(StudioError::Leased {
                id,
                holder: holder.clone(),
            });
        }
        None => return Err(StudioError::LeaseNeeded(id)),
    }
    let status = ticket.fields.status;
    if !kind.accepts().contains(&status) {
        return Err(StudioError::NotDispatchable { id, status, kind });
    }
    match (status, &ticket.home) {
        (Status::Draft, Home::Inbox) => Err(StudioError::DraftInInbox { id }),
        _ => Ok(()),
    }
}

impl Assignment {
    fn of(args: &StartArgs, configured: worker::Settings) -> Result<Self, StudioError> {
        let provider = configured
            .provider
            .ok_or_else(|| StudioError::NoProvider(args.repository.clone()))?;
        let offered = provider::models(&provider)?;
        let model = args.model.clone().or(configured.model);
        if let Some(model) = &model
            && !offered.contains(model)
        {
            return Err(StudioError::UnknownModel {
                provider,
                model: model.clone(),
                offered,
            });
        }
        let permission_mode = match (&args.permission_mode, configured.permission_mode) {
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
