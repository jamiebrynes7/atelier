use std::collections::BTreeSet;

use crate::domain::agent;
use crate::domain::brief::{Handover, Start};
use crate::domain::continuation::{Cause, Continuation};
use crate::domain::criteria::{self, Selection};
use crate::domain::instructions::Name;
use crate::domain::passage::Passage;
use crate::domain::repository::PullRequest;
use crate::domain::run::{self, Kind, Run};
use crate::domain::ticket::{Status, Ticket};
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::leases::check_holder;
use crate::studio::merging::Approval;
use crate::studio::runs::launch::Site;
use crate::studio::runs::shared::Shared;
use crate::studio::runs::succession::{Line, Reported, refuse_settled};
use crate::studio::runs::{Dispatched, Reservation, WorkerChoice, new_run};
use crate::studio::triage::refuse_closed;

const CI_RUNS_WITHOUT_APPROVAL: usize = 3;

#[derive(Debug, Clone)]
pub struct ContinueArgs {
    pub run: run::Id,
    pub because: Cause,
    pub criteria: Option<BTreeSet<criteria::Id>>,
    pub context: Passage,
    pub worker: WorkerChoice,
    pub approval: Approval,
}

impl ContinueArgs {
    fn selection(&self, ticket: &Ticket, earlier: &Run) -> Result<Selection, StudioError> {
        let criteria = &ticket.fields.criteria;
        Ok(match (&self.criteria, earlier.criteria_chosen) {
            (Some(named), _) => criteria.choose(named)?,
            (None, true) => criteria.still_among(&earlier.criteria),
            (None, false) => criteria.all(),
        })
    }
}

impl Studio {
    pub fn continue_run(
        &self,
        args: &ContinueArgs,
        thread: &agent::Id,
    ) -> Result<Dispatched, StudioError> {
        let ticket = &args.run.ticket;
        let earlier = self.storage.run(&args.run)?;
        let runs = self.storage.runs_of(ticket)?;
        let stored = self.storage.ticket(ticket)?.ticket;
        check_continuable(&stored, &earlier, &runs, thread)?;
        args.selection(&stored, &earlier.run)?;
        let kind = self.kind_to_continue(&stored, &earlier)?;
        self.answered_blockers(&stored)?;
        self.check_ci_runs(args, &earlier, &runs)?;
        let worker = match &earlier.run.worker {
            Some(worker) => worker,
            None => return Err(StudioError::NoWorker(args.run.clone())),
        };
        let shared = Shared::of(&worker.workspace, &runs)?
            .ok_or_else(|| StudioError::WorkspaceGone(args.run.clone()))?;
        shared.check_idle()?;
        if shared.branch != earlier.run.branch {
            return Err(StudioError::OnOtherBranch {
                directory: shared.workspace.directory.clone(),
                current: shared.branch.clone(),
                expected: earlier.run.branch.clone(),
            });
        }
        let prepared = self.prepare(
            &earlier.run.repository,
            kind.as_ref(),
            Name::Continue,
            &args.worker,
        )?;
        let repository = &prepared.repository;
        self.check_collected(&earlier)?;
        let uncommitted = shared.uncommitted()?;
        let origin = shared
            .worktree
            .origin(
                &repository.settings.base_branch,
                &run::Id::branch_prefix(ticket),
            )
            .map_err(|source| shared.refused(source))?;
        let left_at = shared.worktree.left_at(&origin.base_commit);
        let base_commit = left_at.map_err(|source| shared.refused(source))?;
        let head = shared.worktree.head();
        let continuation = Continuation {
            run: args.run.clone(),
            because: args.because,
            from: head.map_err(|source| shared.refused(source))?,
        };

        let reserved = self.once_there_is_room(Some(&args.run), |change| {
            let ticket = change.ticket(ticket)?.ticket;
            let earlier = self.storage.run(&args.run)?;
            let runs = self.storage.runs_of(&ticket.id)?;
            check_continuable(&ticket, &earlier, &runs, thread)?;
            self.check_ci_runs(args, &earlier, &runs)?;
            let line = Line::up_to(&earlier, &runs);
            let reports = line.reports(self)?;
            let pull_request = line.pull_request(self)?;
            let branch = earlier.run.branch.clone();
            let reservation = Reservation {
                id: change.unused_run_id(&ticket.id)?,
                run: new_run(
                    repository,
                    &ticket,
                    Kind::Change,
                    args.selection(&ticket, &earlier.run)?,
                    branch,
                    base_commit.clone(),
                )?,
                ticket,
                thread,
                context: &args.context,
                start: Start::Continuing(Handover {
                    continuation: &continuation,
                    pull_request: pull_request.as_ref(),
                    report: reports
                        .first()
                        .map(|newest| (&newest.stored.id, &newest.change)),
                    statements: reports.iter().flat_map(Reported::statements).collect(),
                    uncommitted,
                }),
            };
            self.reserve(change, &prepared, reservation)
        })?;
        let site = Site::AsItIs(&shared);
        let stored = self.launch(&reserved, &prepared.assignment, &site)?;
        Ok(Dispatched {
            stored,
            kept: shared.archive_workers(),
        })
    }

    fn check_ci_runs(
        &self,
        args: &ContinueArgs,
        earlier: &Stored,
        runs: &[Stored],
    ) -> Result<(), StudioError> {
        if args.because != Cause::Ci || args.approval == Approval::Given {
            return Ok(());
        }
        let Some(pull_request) = Line::up_to(earlier, runs).pull_request(self)? else {
            return Ok(());
        };
        let count = self.ci_runs_for(&pull_request, runs)?;
        match count < CI_RUNS_WITHOUT_APPROVAL {
            true => Ok(()),
            false => Err(StudioError::CiKeepsFailing {
                pull_request,
                count,
            }),
        }
    }

    fn ci_runs_for(
        &self,
        pull_request: &PullRequest,
        runs: &[Stored],
    ) -> Result<usize, StudioError> {
        let mut count = 0;
        for stored in runs {
            let continues = stored.run.continues.as_ref();
            if stored.run.worker.is_some()
                && continues.is_some_and(|continues| continues.because == Cause::Ci)
                && Line::up_to(stored, runs).pull_request(self)?.as_ref() == Some(pull_request)
            {
                count += 1;
            }
        }
        Ok(count)
    }
}

fn check_continuable(
    ticket: &Ticket,
    earlier: &Stored,
    runs: &[Stored],
    thread: &agent::Id,
) -> Result<(), StudioError> {
    refuse_closed(ticket)?;
    check_holder(ticket, thread)?;
    let run = &earlier.id;
    if earlier.run.kind != Kind::Change {
        return Err(StudioError::NotAChange(run.clone()));
    }
    refuse_settled(earlier, runs)?;
    match ticket.fields.status {
        Status::Ready | Status::Accepted => Ok(()),
        status @ (Status::Draft | Status::Done | Status::Scrapped) => {
            Err(StudioError::NotContinuable {
                run: run.clone(),
                status,
            })
        }
    }
}
