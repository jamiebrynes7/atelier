use thiserror::Error;

use crate::checkout::{self, Checkout};
use crate::domain::agent;
use crate::domain::repository::{Branch, Commit};
use crate::domain::run::{FailedDispatch, Leftover, Step};
use crate::paseo;
use crate::paseo::workspace::{KeptDirectory, Workspace};

#[derive(Debug)]
pub(crate) struct NewWorktree<'a> {
    pub(crate) project: &'a Checkout,
    pub(crate) branch: &'a Branch,
    pub(crate) base: &'a Commit,
    pub(crate) title: &'a str,
}

impl NewWorktree<'_> {
    pub(crate) fn create(&self) -> Result<Workspace, FailedDispatch> {
        let created = Workspace::create(self.project.path(), self.branch, self.base, self.title);
        let failed = |reason, left_behind| FailedDispatch {
            step: Step::CreateWorktree,
            reason,
            left_behind,
        };
        let workspace =
            created.map_err(|error| failed(error.to_string(), self.undo_unanswered(&error)))?;
        match self.check(&workspace) {
            Ok(()) => Ok(workspace),
            Err(error) => Err(failed(error.to_string(), self.undo(&workspace, None))),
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

    pub(crate) fn undo(&self, workspace: &Workspace, agent: Option<&agent::Id>) -> Vec<Leftover> {
        self.undo_by(workspace, agent, Workspace::archive_with_its_agents)
    }

    pub(crate) fn undo_unless_paseo_objects(&self, workspace: &Workspace) -> Vec<Leftover> {
        self.undo_by(workspace, None, Workspace::archive_unless_paseo_objects)
    }

    fn undo_by(
        &self,
        workspace: &Workspace,
        agent: Option<&agent::Id>,
        archive: impl Fn(&Workspace) -> Result<Option<KeptDirectory>, paseo::Error>,
    ) -> Vec<Leftover> {
        let branch = workspace.branch().unwrap_or_else(|| self.branch.clone());
        let kept = match archive(workspace) {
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
        let titled = match Workspace::all_titled(self.title) {
            Ok(titled) => titled,
            Err(error) => return vec![unknown(&error)],
        };
        let ours = titled
            .iter()
            .find(|workspace| workspace.branch().as_ref() == Some(self.branch));
        if let Some(workspace) = ours {
            return self.undo(workspace, None);
        }
        let may_exist = error.may_have_been_carried_out().then(|| unknown(error));
        self.undo_branch(self.branch)
            .into_iter()
            .chain(may_exist)
            .collect()
    }

    pub(crate) fn is_own_branch(&self, branch: &Branch) -> bool {
        let rest = branch.as_str().strip_prefix(self.branch.as_str());
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
    }

    pub(crate) fn undo_branch(&self, branch: &Branch) -> Option<Leftover> {
        let undone = match self.project.has_branch(branch) {
            Ok(true) if self.is_own_branch(branch) => {
                self.project.delete_unless_changed(branch, self.base)
            }
            Ok(_) => Ok(()),
            Err(error) => Err(error.into()),
        };
        undone.err().map(|error| Leftover::Branch {
            name: branch.clone(),
            reason: error.to_string(),
        })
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
