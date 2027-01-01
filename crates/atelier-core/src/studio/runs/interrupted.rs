use std::collections::BTreeSet;

use crate::checkout::{self, Checkout, KeptBranch};
use crate::domain::agent;
use crate::domain::repository::{Branch, Commit};
use crate::domain::run::{self, FailedDispatch, Leftover, Step, WorkspaceId};
use crate::domain::ticket::Ticket;
use crate::paseo::listing::{Listing, Resident};
use crate::paseo::workspace::{Listed, Workspace};
use crate::storage::change::Change;
use crate::storage::lock::Lock;
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::runs::new_worktree::NewWorktree;
use crate::studio::runs::shared::workspace_of;
use crate::studio::runs::{title_of, title_prefix};

const INTERRUPTED: &str = "the start was interrupted";
const MAY_BE_WORKING: &str = "it may be working";
const ONLY_SWITCHED: &str = "an earlier run used it, so it was only switched to this branch";
const ON_NO_BRANCH: &str = "it is on no branch";

#[derive(Debug)]
struct InterruptedStart {
    ticket: Ticket,
    stored: Stored,
    others: Vec<Stored>,
    workspaces: Vec<Listed>,
    agents: Listing,
}

impl InterruptedStart {
    fn undo(&self, studio: &Studio) -> Result<Vec<Leftover>, StudioError> {
        let Self {
            workspaces, agents, ..
        } = self;
        let run = &self.stored.run;
        let others = self.others.iter().map(|stored| &stored.run);
        let shareable = others
            .clone()
            .filter(|other| other.repository == run.repository);
        let shared: BTreeSet<_> = shareable.filter_map(workspace_of).collect();
        let used: BTreeSet<_> = others.filter_map(workspace_of).collect();
        let mut left_behind = Vec::new();
        for Listed { workspace, .. } in workspaces {
            if shared.contains(&workspace.id) {
                left_behind
                    .extend(self.left_in_shared(workspace, agents.residents_of(&workspace.id)?));
            }
        }
        if run.continues.is_some() {
            return Ok(left_behind);
        }
        let repository = studio.storage.repository(&run.repository)?.repository;
        let project = studio.checkout_of(&repository)?;
        let created = NewWorktree {
            project: &project,
            branch: &run.branch,
            base: &run.base_commit,
            title: &title_of(&self.ticket),
        };
        let known = self.known_leftovers();
        for Listed { name, workspace } in workspaces {
            let is_known = used.contains(&workspace.id) || known.contains(&workspace.id);
            let may_be_ours = match workspace.branch() {
                Some(branch) => created.is_own_branch(&branch),
                None => name.starts_with(&title_prefix(&self.ticket.id)),
            };
            if is_known || !may_be_ours {
                continue;
            }
            let residents = agents.residents_of(&workspace.id)?;
            if residents.is_empty() {
                left_behind.extend(match check_untouched(workspace, &run.base_commit) {
                    Ok(()) => created.undo_unless_paseo_objects(workspace),
                    Err(reason) => vec![self.kept(workspace, None, &reason)],
                });
            }
            left_behind.extend(
                residents.into_iter().map(|Resident { agent, .. }| {
                    self.kept(workspace, Some(agent), MAY_BE_WORKING)
                }),
            );
        }
        if left_behind.is_empty() {
            left_behind.extend(created.undo_branch(&run.branch));
        }
        Ok(left_behind)
    }

    fn leftovers_of_others(&self) -> impl Iterator<Item = &Leftover> {
        let ends = self
            .others
            .iter()
            .filter_map(|stored| stored.run.end.as_ref());
        let failures = ends.filter_map(|end| end.failed_dispatch.as_ref());
        failures.flat_map(|failure| &failure.left_behind)
    }

    fn known_leftovers(&self) -> BTreeSet<&WorkspaceId> {
        self.leftovers_of_others()
            .filter_map(|leftover| match leftover {
                Leftover::Workspace { id, .. } => Some(id),
                _ => None,
            })
            .collect()
    }

    fn is_agent_of_others(&self, agent: &agent::Id) -> bool {
        let workers = self
            .others
            .iter()
            .filter_map(|stored| stored.run.worker.as_ref());
        let left = self
            .leftovers_of_others()
            .filter_map(|leftover| match leftover {
                Leftover::Workspace { agent, .. } | Leftover::Worker { agent, .. } => {
                    agent.as_ref()
                }
                _ => None,
            });
        let mut agents = workers.map(|worker| &worker.agent).chain(left);
        agents.any(|known| known == agent)
    }

    fn left_in_shared(&self, workspace: &Workspace, residents: Vec<Resident>) -> Vec<Leftover> {
        let run = &self.stored.run;
        let new: Vec<_> = residents
            .into_iter()
            .filter(|resident| resident.is_worker && !self.is_agent_of_others(&resident.agent))
            .map(|resident| resident.agent)
            .collect();
        let is_switched =
            run.continues.is_none() && workspace.branch().as_ref() == Some(&run.branch);
        if is_switched && new.is_empty() {
            return vec![self.kept(workspace, None, ONLY_SWITCHED)];
        }
        new.into_iter()
            .map(|agent| match is_switched {
                true => self.kept(workspace, Some(agent), MAY_BE_WORKING),
                false => Leftover::Worker {
                    workspace: workspace.id.clone(),
                    agent: Some(agent),
                    reason: MAY_BE_WORKING.to_owned(),
                },
            })
            .collect()
    }

    fn kept(&self, workspace: &Workspace, agent: Option<agent::Id>, reason: &str) -> Leftover {
        Leftover::Workspace {
            id: workspace.id.clone(),
            directory: workspace.directory.clone(),
            branch: workspace
                .branch()
                .unwrap_or_else(|| self.stored.run.branch.clone()),
            agent,
            reason: reason.to_owned(),
        }
    }
}

fn check_untouched(workspace: &Workspace, base: &Commit) -> Result<(), String> {
    let check = || {
        let worktree = Checkout::containing(&workspace.directory)?;
        let branch: Option<Branch> = worktree.current_branch()?;
        if worktree.is_dirty()? {
            return Err(checkout::Error::Dirty.into());
        }
        match worktree.head()? == *base {
            true => Ok(branch),
            false => Err(KeptBranch::HasCommits),
        }
    };
    match check() {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(ON_NO_BRANCH.to_owned()),
        Err(reason) => Err(reason.to_string()),
    }
}

#[derive(Debug)]
pub(crate) struct Undone<'a> {
    run: run::Id,
    change: Change<'a>,
    failure: FailedDispatch,
    _lock: Lock,
}

impl Undone<'_> {
    pub(crate) fn record(self, studio: &Studio) -> Result<Vec<Leftover>, StudioError> {
        let Self {
            run,
            change,
            failure,
            _lock,
        } = self;
        let left_behind = failure.left_behind.clone();
        studio.record_failed_dispatch_in(change, &run, failure)?;
        Ok(left_behind)
    }
}

impl Studio {
    pub(crate) fn undo_if_interrupted(
        &self,
        id: &run::Id,
        thread: Option<&agent::Id>,
    ) -> Result<Option<Undone<'_>>, StudioError> {
        let Some(lock) = self.storage.try_to_lock_start(id)? else {
            return Ok(None);
        };
        let (change, ticket) = self.begin_unless_held(&id.ticket, thread)?;
        let mut others = self.storage.runs_of(&id.ticket)?;
        let Some(position) = others.iter().position(|stored| stored.id == *id) else {
            return Ok(None);
        };
        let stored = others.remove(position);
        if stored.run.worker.is_some() || stored.run.end.is_some() {
            return Ok(None);
        }
        let start = InterruptedStart {
            ticket,
            stored,
            others,
            workspaces: Listed::all()?,
            agents: Listing::of_all_agents()?,
        };
        let left_behind = start.undo(self)?;
        let has_agent = left_behind.iter().any(|leftover| {
            matches!(
                leftover,
                Leftover::Workspace { agent: Some(_), .. } | Leftover::Worker { .. }
            )
        });
        let failure = FailedDispatch {
            step: match has_agent {
                true => Step::RecordWorker,
                false => Step::StartWorker,
            },
            reason: INTERRUPTED.to_owned(),
            left_behind,
        };
        Ok(Some(Undone {
            run: id.clone(),
            change,
            failure,
            _lock: lock,
        }))
    }
}
