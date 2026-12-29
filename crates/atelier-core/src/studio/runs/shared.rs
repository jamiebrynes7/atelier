use crate::checkout::{self, Checkout};
use crate::domain::repository::{self, Branch, Commit};
use crate::domain::run::{self, FailedDispatch, Leftover, Run, Step, WorkspaceId};
use crate::domain::{agent, brief};
use crate::paseo;
use crate::paseo::archiving::archive;
use crate::paseo::workspace::Workspace;
use crate::program::ask_each;
use crate::storage::run::Stored;
use crate::studio::error::StudioError;
use crate::studio::reports::check_turn_ended;

#[derive(Debug)]
pub(crate) struct Shared {
    pub(crate) workspace: Workspace,
    pub(crate) worktree: Checkout,
    pub(crate) branch: Branch,
    workers: Vec<PastWorker>,
}

#[derive(Debug)]
struct PastWorker {
    run: run::Id,
    agent: agent::Id,
}

#[derive(Debug)]
pub struct KeptAgent {
    pub run: run::Id,
    pub agent: agent::Id,
    pub reason: paseo::Error,
}

impl Shared {
    pub(crate) fn newest_in(
        repository: &repository::Name,
        runs: &[Stored],
    ) -> Result<Option<Self>, StudioError> {
        let runs_here = runs.iter().rev().filter(|stored| {
            let run = &stored.run;
            run.repository == *repository
        });
        let mut used = runs_here
            .filter_map(|stored| workspace_of(&stored.run))
            .peekable();
        if used.peek().is_none() {
            return Ok(None);
        }
        let active = Workspace::all()?;
        for id in used {
            if let Some(shared) = Self::find(id, &active, runs)? {
                return Ok(Some(shared));
            }
        }
        Ok(None)
    }

    pub(crate) fn of(id: &WorkspaceId, runs: &[Stored]) -> Result<Option<Self>, StudioError> {
        Self::find(id, &Workspace::all()?, runs)
    }

    fn find(
        id: &WorkspaceId,
        active: &[Workspace],
        runs: &[Stored],
    ) -> Result<Option<Self>, StudioError> {
        let Some(workspace) = active.iter().find(|workspace| workspace.id == *id) else {
            return Ok(None);
        };
        let refused = |source| StudioError::Checkout {
            directory: workspace.directory.clone(),
            source,
        };
        let worktree = match Checkout::containing(&workspace.directory) {
            Err(checkout::Error::Missing) => return Ok(None),
            worktree => worktree.map_err(refused)?,
        };
        let branch = worktree.current_branch().map_err(refused)?;
        let workers = runs
            .iter()
            .filter(|stored| workspace_of(&stored.run) == Some(id))
            .filter_map(|stored| {
                Some(PastWorker {
                    run: stored.id.clone(),
                    agent: stored.run.worker.as_ref()?.agent.clone(),
                })
            });
        Ok(Some(Self {
            workers: workers.collect(),
            branch: branch.ok_or_else(|| StudioError::OnNoBranch(workspace.directory.clone()))?,
            workspace: workspace.clone(),
            worktree,
        }))
    }

    pub(crate) fn check_idle(&self) -> Result<(), StudioError> {
        let answers = ask_each(
            self.workers.iter().collect(),
            |PastWorker { run, agent }| check_turn_ended(run, agent),
        );
        answers.into_iter().collect()
    }

    pub(crate) fn uncommitted(&self) -> Result<brief::Uncommitted, StudioError> {
        match self.worktree.is_dirty() {
            Ok(true) => Ok(brief::Uncommitted::Something),
            Ok(false) => Ok(brief::Uncommitted::Nothing),
            Err(source) => Err(self.refused(source)),
        }
    }

    pub(crate) fn refused(&self, source: checkout::Error) -> StudioError {
        StudioError::Checkout {
            directory: self.workspace.directory.clone(),
            source,
        }
    }

    pub(crate) fn archive_workers(self) -> Vec<KeptAgent> {
        let archived = ask_each(self.workers, |PastWorker { run, agent }| {
            let reason = archive(&agent).err()?;
            Some(KeptAgent { run, agent, reason })
        });
        archived.into_iter().flatten().collect()
    }

    pub(crate) fn left_with(&self, reason: String) -> Leftover {
        Leftover::Workspace {
            id: self.workspace.id.clone(),
            directory: self.workspace.directory.clone(),
            branch: self
                .workspace
                .branch()
                .unwrap_or_else(|| self.branch.clone()),
            agent: None,
            reason,
        }
    }
}

pub(crate) fn workspace_of(run: &Run) -> Option<&WorkspaceId> {
    run.worker.as_ref().map(|worker| &worker.workspace)
}

#[derive(Debug)]
pub(crate) struct SwitchedWorktree<'a> {
    pub(crate) shared: &'a Shared,
    pub(crate) branch: &'a Branch,
    pub(crate) base: &'a Commit,
}

impl SwitchedWorktree<'_> {
    pub(crate) fn switch(&self) -> Result<Workspace, FailedDispatch> {
        let worktree = &self.shared.worktree;
        let switched = match worktree.is_dirty() {
            Ok(true) => Err(checkout::Error::Dirty),
            Ok(false) => worktree.switch_to_new(self.branch, self.base),
            Err(error) => Err(error),
        };
        match switched {
            Ok(()) => Ok(self.shared.workspace.clone()),
            Err(error) => Err(FailedDispatch {
                step: Step::SwitchBranch,
                reason: error.to_string(),
                left_behind: self.switch_back(),
            }),
        }
    }

    pub(crate) fn switch_back(&self) -> Vec<Leftover> {
        let Shared {
            worktree, branch, ..
        } = self.shared;
        let returned = match worktree.current_branch() {
            Ok(Some(current)) if current == *self.branch => worktree.switch_to(branch),
            Ok(Some(_)) => Ok(()),
            Ok(None) => {
                return vec![self.shared.left_with("it is on no branch".to_owned())];
            }
            Err(error) => Err(error),
        };
        if let Err(error) = returned {
            return vec![self.shared.left_with(error.to_string())];
        }
        let deleted = match worktree.has_branch(self.branch) {
            Ok(true) => worktree.delete_unless_changed(self.branch, self.base),
            Ok(false) => Ok(()),
            Err(error) => Err(error.into()),
        };
        let kept = deleted.err().map(|error| Leftover::Branch {
            name: self.branch.clone(),
            reason: error.to_string(),
        });
        kept.into_iter().collect()
    }
}
