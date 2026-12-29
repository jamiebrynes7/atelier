use crate::domain::agent;
use crate::domain::run::{FailedDispatch, Leftover, Step, Worker};
use crate::paseo;
use crate::paseo::archiving::stop_and_archive;
use crate::paseo::workspace::{NewAgent, Workspace};
use crate::studio::runs::new_worktree::NewWorktree;
use crate::studio::runs::shared::{Shared, SwitchedWorktree};

#[derive(Debug)]
pub(crate) enum Site<'a> {
    New(NewWorktree<'a>),
    Switched(SwitchedWorktree<'a>),
    AsItIs(&'a Shared),
}

impl Site<'_> {
    pub(crate) fn launch(&self, agent: &NewAgent<'_>) -> Result<Launched<'_>, FailedDispatch> {
        let workspace = match self {
            Self::New(worktree) => worktree.create()?,
            Self::Switched(worktree) => worktree.switch()?,
            Self::AsItIs(shared) => shared.workspace.clone(),
        };
        match workspace.start(agent) {
            Ok(agent) => Ok(Launched {
                site: self,
                worker: Worker::new(agent, workspace.id.clone()),
                workspace,
            }),
            Err(error) => Err(FailedDispatch {
                step: Step::StartWorker,
                reason: error.to_string(),
                left_behind: self.undo_unstarted(&workspace, &error),
            }),
        }
    }

    fn undo_unstarted(&self, workspace: &Workspace, error: &paseo::Error) -> Vec<Leftover> {
        let mut left_behind = match self {
            Self::New(worktree) => return worktree.undo(workspace, None),
            Self::Switched(worktree) => worktree.switch_back(),
            Self::AsItIs(_) => Vec::new(),
        };
        if error.may_have_been_carried_out() {
            left_behind.push(Leftover::Worker {
                workspace: workspace.id.clone(),
                agent: None,
                reason: error.to_string(),
            });
        }
        left_behind
    }

    fn undo_started(&self, workspace: &Workspace, agent: &agent::Id) -> Vec<Leftover> {
        if let Self::New(worktree) = self {
            return worktree.undo(workspace, Some(agent));
        }
        if let Err(error) = stop_and_archive(agent) {
            return vec![Leftover::Worker {
                workspace: workspace.id.clone(),
                agent: Some(agent.clone()),
                reason: error.to_string(),
            }];
        }
        match self {
            Self::Switched(worktree) => worktree.switch_back(),
            Self::New(_) | Self::AsItIs(_) => Vec::new(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Launched<'a> {
    site: &'a Site<'a>,
    workspace: Workspace,
    pub(crate) worker: Worker,
}

impl Launched<'_> {
    pub(crate) fn undo(&self) -> Vec<Leftover> {
        self.site.undo_started(&self.workspace, &self.worker.agent)
    }
}
