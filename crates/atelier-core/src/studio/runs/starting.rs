use std::collections::BTreeSet;

use crate::checkout::Origin;
use crate::domain::agent;
use crate::domain::brief::{Start, Uncommitted, Worktree};
use crate::domain::criteria::{self, Selection};
use crate::domain::instructions::Name;
use crate::domain::passage::Passage;
use crate::domain::repository;
use crate::domain::run;
use crate::domain::ticket::{self, Status, Ticket};
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::leases::check_holder;
use crate::studio::runs::launch::Site;
use crate::studio::runs::new_worktree::NewWorktree;
use crate::studio::runs::shared::{Shared, SwitchedWorktree};
use crate::studio::runs::succession::refuse_open_in;
use crate::studio::runs::{Dispatched, Reservation, WorkerChoice, new_run};
use crate::studio::triage::refuse_closed;

#[derive(Debug, Clone)]
pub struct StartArgs {
    pub ticket: ticket::Id,
    pub repository: repository::Name,
    pub criteria: Option<BTreeSet<criteria::Id>>,
    pub context: Passage,
    pub worker: WorkerChoice,
    pub previous: Option<Passage>,
}

impl StartArgs {
    fn selection(&self, ticket: &Ticket) -> Result<Selection, StudioError> {
        let criteria = &ticket.fields.criteria;
        Ok(match &self.criteria {
            Some(named) => criteria.choose(named)?,
            None => criteria.all(),
        })
    }
}

impl Studio {
    pub fn start_run(
        &self,
        args: &StartArgs,
        thread: &agent::Id,
    ) -> Result<Dispatched, StudioError> {
        let id = &args.ticket;
        let ticket = self.storage.ticket(id)?.ticket;
        check_dispatch(&ticket, thread)?;
        args.selection(&ticket)?;
        self.answered_blockers(&ticket)?;
        let (kind, deliverable) = self.work_of(&ticket)?;
        let run_kind = run::Kind::from(deliverable);
        let earlier = self.storage.runs_of(id)?;
        refuse_open_in(&args.repository, &earlier)?;
        let prepared = self.prepare(
            &args.repository,
            Some(&kind),
            Name::of_work(run_kind),
            &args.worker,
        )?;
        let shared = Shared::newest_in(&args.repository, &earlier)?;
        if let Some(shared) = &shared {
            shared.check_idle()?;
            if shared.uncommitted()? == Uncommitted::Something {
                let directory = shared.workspace.directory.clone();
                return Err(StudioError::UncommittedWork(directory));
            }
        }
        let project = &prepared.project;
        let refused = |source| StudioError::Checkout {
            directory: project.path().to_path_buf(),
            source,
        };
        let repository = &prepared.repository;
        let Origin {
            base_commit,
            branches,
        } = project
            .origin(
                &repository.settings.base_branch,
                &run::Id::branch_prefix(id),
            )
            .map_err(refused)?;

        let reserved = self.once_there_is_room(None, |change| {
            let ticket = change.ticket(id)?.ticket;
            check_dispatch(&ticket, thread)?;
            if ticket.fields.kind.as_ref() != Some(&kind.kind.name) {
                return Err(StudioError::KindChanged(ticket.id));
            }
            refuse_open_in(&args.repository, &self.storage.runs_of(id)?)?;
            let run = change.unused_run_id(id)?;
            let branch = run.branch(&ticket.fields.title);
            if project.has_branch(&branch).map_err(refused)? || branches.contains(&branch) {
                return Err(StudioError::BranchTaken {
                    repository: repository.name.clone(),
                    branch,
                });
            }
            let reservation = Reservation {
                id: run,
                run: new_run(
                    repository,
                    &ticket,
                    run_kind,
                    args.selection(&ticket)?,
                    branch,
                    base_commit.clone(),
                )?,
                ticket,
                thread,
                context: &args.context,
                start: Start::Afresh {
                    worktree: match shared {
                        Some(_) => Worktree::Shared,
                        None => Worktree::New,
                    },
                    previous: args.previous.as_ref(),
                },
            };
            self.reserve(change, &prepared, reservation)
        })?;
        let (branch, base) = (&reserved.run.branch, &reserved.run.base_commit);
        let title = reserved.title();
        let site = match &shared {
            Some(shared) => Site::Switched(SwitchedWorktree {
                shared,
                branch,
                base,
            }),
            None => Site::New(NewWorktree {
                project,
                branch,
                base,
                title: &title,
            }),
        };
        let stored = self.launch(&reserved, &prepared.assignment, &site)?;
        Ok(Dispatched {
            stored,
            kept: shared.map(Shared::archive_workers).unwrap_or_default(),
        })
    }
}

fn check_dispatch(ticket: &Ticket, thread: &agent::Id) -> Result<(), StudioError> {
    refuse_closed(ticket)?;
    check_holder(ticket, thread)?;
    match ticket.fields.status {
        Status::Ready => Ok(()),
        status => Err(StudioError::NotDispatchable {
            id: ticket.id.clone(),
            status,
        }),
    }
}
