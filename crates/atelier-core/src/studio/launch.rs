use thiserror::Error;

use crate::checkout::{self, Checkout};
use crate::domain::repository::{Branch, Commit};
use crate::domain::run::{FailedDispatch, Leftover, Step, Worker};
use crate::domain::{agent, worker};
use crate::paseo;
use crate::paseo::plugin::WorkerLabel;
use crate::paseo::workspace::{KeptDirectory, NewAgent, Workspace};

#[derive(Debug)]
pub(crate) struct Launch<'a> {
    pub(crate) project: &'a Checkout,
    pub(crate) branch: &'a Branch,
    pub(crate) base: &'a Commit,
    pub(crate) title: String,
    pub(crate) label: WorkerLabel,
    pub(crate) brief: &'a str,
    pub(crate) provider: &'a worker::Provider,
    pub(crate) model: Option<&'a worker::Model>,
    pub(crate) permission_mode: Option<&'a worker::PermissionMode>,
}

impl Launch<'_> {
    pub(crate) fn run(&self) -> Result<Launched<'_>, FailedDispatch> {
        let created = Workspace::create(self.project.path(), self.branch, self.base, &self.title);
        let workspace = match created {
            Ok(workspace) => workspace,
            Err(error) => {
                return Err(FailedDispatch {
                    step: Step::CreateWorktree,
                    reason: error.to_string(),
                    left_behind: self.undo_unanswered(&error),
                });
            }
        };
        let failed = |step, reason: String| FailedDispatch {
            step,
            reason,
            left_behind: self.undo(&workspace, None),
        };
        if let Err(error) = self.check(&workspace) {
            return Err(failed(Step::CreateWorktree, error.to_string()));
        }
        let agent = workspace.start(&NewAgent {
            provider: self.provider,
            model: self.model,
            permission_mode: self.permission_mode,
            title: &self.title,
            label: &self.label,
            prompt: self.brief,
        });
        match agent {
            Ok(agent) => Ok(Launched {
                launch: self,
                worker: Worker::new(agent, workspace.id.clone()),
                workspace,
            }),
            Err(error) => Err(failed(Step::StartWorker, error.to_string())),
        }
    }

    fn check(&self, workspace: &Workspace) -> Result<(), WrongWorktree> {
        let worktree = Checkout::containing(&workspace.directory)?;
        let branch = worktree.current_branch()?;
        if branch.as_ref() != Some(self.branch) {
            return Err(WrongWorktree::Branch(branch));
        }
        let head = worktree.head()?;
        match head == *self.base {
            true => Ok(()),
            false => Err(WrongWorktree::Commit(head)),
        }
    }

    fn undo(&self, workspace: &Workspace, agent: Option<&agent::Id>) -> Vec<Leftover> {
        let branch = branch_in(workspace).unwrap_or_else(|| self.branch.clone());
        let kept = match workspace.archive_with_its_agents() {
            Ok(kept) => kept,
            Err(error) => {
                return vec![Leftover::Workspace {
                    id: workspace.id.clone(),
                    directory: workspace.directory.clone(),
                    branch,
                    agent: agent.cloned(),
                    reason: error.to_string(),
                }];
            }
        };
        let directory =
            kept.map(|KeptDirectory { path, reason }| Leftover::Directory { path, reason });
        directory
            .into_iter()
            .chain(self.undo_branch(&branch))
            .collect()
    }

    fn undo_unanswered(&self, error: &paseo::Error) -> Vec<Leftover> {
        let unknown = |reason: &paseo::Error| Leftover::Unknown {
            branch: self.branch.clone(),
            reason: reason.to_string(),
        };
        let titled = match Workspace::all_titled(&self.title) {
            Ok(titled) => titled,
            Err(error) => return vec![unknown(&error)],
        };
        let ours = titled
            .iter()
            .find(|workspace| branch_in(workspace).as_ref() == Some(self.branch));
        if let Some(workspace) = ours {
            return self.undo(workspace, None);
        }
        let may_exist = match error {
            paseo::Error::Refused { .. } | paseo::Error::Run(_) | paseo::Error::NotAsked => None,
            paseo::Error::TimedOut(_)
            | paseo::Error::Unexpected(_)
            | paseo::Error::Failed(_)
            | paseo::Error::NotListed
            | paseo::Error::OtherAgent(_) => Some(unknown(error)),
        };
        self.undo_branch(self.branch)
            .into_iter()
            .chain(may_exist)
            .collect()
    }

    fn undo_branch(&self, branch: &Branch) -> Option<Leftover> {
        let is_for_this_run = branch.as_str().starts_with(self.branch.as_str());
        let undone = match self.project.has_branch(branch) {
            Ok(true) if is_for_this_run => self.delete_unless_changed(branch),
            Ok(_) => Ok(()),
            Err(error) => Err(error.into()),
        };
        undone.err().map(|error| Leftover::Branch {
            name: branch.clone(),
            reason: error.to_string(),
        })
    }

    fn delete_unless_changed(&self, branch: &Branch) -> Result<(), KeptBranch> {
        match self.project.tip_of(branch)? == *self.base {
            true => Ok(self.project.delete_branch(branch)?),
            false => Err(KeptBranch::HasCommits),
        }
    }
}

#[derive(Debug, Error)]
enum KeptBranch {
    #[error("it has new commits")]
    HasCommits,
    #[error(transparent)]
    Checkout(#[from] checkout::Error),
}

fn branch_in(workspace: &Workspace) -> Option<Branch> {
    let worktree = Checkout::containing(&workspace.directory).ok()?;
    worktree.current_branch().ok()?
}

#[derive(Debug)]
pub(crate) struct Launched<'a> {
    launch: &'a Launch<'a>,
    workspace: Workspace,
    pub(crate) worker: Worker,
}

impl Launched<'_> {
    pub(crate) fn undo(&self) -> Vec<Leftover> {
        self.launch.undo(&self.workspace, Some(&self.worker.agent))
    }
}

#[derive(Debug, Error)]
enum WrongWorktree {
    #[error(transparent)]
    Checkout(#[from] checkout::Error),
    #[error("paseo put the worktree on {}", name(.0))]
    Branch(Option<Branch>),
    #[error("the worktree starts from {0}, not from the base commit")]
    Commit(Commit),
}

fn name(branch: &Option<Branch>) -> String {
    match branch {
        Some(branch) => format!("the branch {branch}, not the run's own"),
        None => "no branch".to_owned(),
    }
}
