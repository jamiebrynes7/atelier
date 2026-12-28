use std::path::PathBuf;
use std::sync::Arc;

use thiserror::Error;

use crate::checkout::{self, Checkout};
use crate::domain::repository::Commit;
use crate::domain::run::{self, Outcome, Run, Worker, WorkspaceId};
use crate::domain::ticket;
use crate::paseo::inspect::Inspected;
use crate::paseo::workspace::{KeptDirectory, Workspace};
use crate::paseo::{self, PATIENCE};
use crate::storage::error::Unreadable;
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;

#[derive(Debug, Default)]
pub struct Cleaning {
    pub archived: Vec<Archived>,
    pub kept: Vec<Kept>,
    pub unreadable: Vec<UnreadableRecord>,
}

impl Cleaning {
    pub fn is_complete(&self) -> bool {
        self.kept.is_empty() && self.unreadable.is_empty()
    }
}

#[derive(Debug)]
pub struct Archived {
    pub run: run::Id,
    pub workspace: WorkspaceId,
}

#[derive(Debug)]
pub struct Kept {
    pub run: run::Id,
    pub workspace: WorkspaceId,
    pub reason: Reason,
}

#[derive(Debug)]
pub struct UnreadableRecord {
    pub run: run::Id,
    pub reason: Unreadable,
}

#[derive(Debug, Error)]
pub enum Reason {
    #[error("could not find out whether it is still there: {0}")]
    NotListed(Arc<paseo::Error>),
    #[error("could not find out whether its worker is done: {0}")]
    NotInspected(paseo::Error),
    #[error("its worker's turn has not ended")]
    TurnNotEnded,
    #[error("could not check its worktree: {0}")]
    NotChecked(#[from] checkout::Error),
    #[error("its worktree has uncommitted changes")]
    Uncommitted,
    #[error("its commit {0} is not on GitHub")]
    NotOnGitHub(Commit),
    #[error("could not archive it: {0}")]
    NotArchived(paseo::Error),
    #[error("it is archived, but its directory {} is still there and has to be removed by hand: {reason}", path.display())]
    DirectoryLeft { path: PathBuf, reason: String },
}

#[derive(Debug)]
struct Ended {
    run: run::Id,
    worker: Worker,
    merged: Option<Commit>,
}

impl Ended {
    fn of(id: run::Id, run: Run) -> Option<Self> {
        let merged = match run.outcome()? {
            Outcome::Landed => run.accepted_commit().cloned(),
            Outcome::Answered | Outcome::Rejected | Outcome::Failed | Outcome::Abandoned => None,
        };
        Some(Self {
            run: id,
            worker: run.worker?,
            merged,
        })
    }

    fn kept(self, reason: Reason) -> Kept {
        Kept {
            run: self.run,
            workspace: self.worker.workspace,
            reason,
        }
    }

    fn archive(&self, workspace: &Workspace) -> Result<(), Reason> {
        match Inspected::of(&self.worker.agent, PATIENCE) {
            Ok(inspected) if inspected.is_between_turns() => {}
            Ok(_) => return Err(Reason::TurnNotEnded),
            Err(error) if error.is_agent_not_found() => {}
            Err(error) => return Err(Reason::NotInspected(error)),
        }
        self.check_nothing_is_lost(&Checkout::containing(&workspace.directory)?)?;
        match workspace.archive_unless_paseo_objects() {
            Ok(None) => Ok(()),
            Ok(Some(KeptDirectory { path, reason })) => Err(Reason::DirectoryLeft { path, reason }),
            Err(error) => Err(Reason::NotArchived(error)),
        }
    }

    fn check_nothing_is_lost(&self, worktree: &Checkout) -> Result<(), Reason> {
        if worktree.is_dirty()? {
            return Err(Reason::Uncommitted);
        }
        let head = worktree.head()?;
        let is_merged = match &self.merged {
            Some(merged) => worktree.is_part_of(&head, merged)?,
            None => false,
        };
        if !is_merged && !worktree.origin_has(&head)? {
            return Err(Reason::NotOnGitHub(head));
        }
        Ok(())
    }
}

impl Studio {
    pub fn clean_runs(&self) -> Result<Cleaning, StudioError> {
        let mut unreadable = Vec::new();
        let mut ended = Vec::new();
        for entry in self.storage.runs()? {
            match entry.run {
                Ok(run) => ended.extend(Ended::of(entry.id, run)),
                Err(reason) => unreadable.push(UnreadableRecord {
                    run: entry.id,
                    reason,
                }),
            }
        }
        if ended.is_empty() {
            return Ok(Cleaning {
                unreadable,
                ..Cleaning::default()
            });
        }
        Ok(Cleaning {
            unreadable,
            ..clean(ended, &Workspace::all()?)
        })
    }

    pub(crate) fn clean_runs_of(&self, ticket: &ticket::Id) -> Result<Vec<Kept>, StudioError> {
        let runs = self.storage.runs_of(ticket)?.into_iter();
        let ended = runs.filter_map(|stored| Ended::of(stored.id, stored.run));
        Ok(clean_or_keep(ended.collect()))
    }
}

pub(crate) fn clean_run(stored: &Stored) -> Option<Kept> {
    let ended = Ended::of(stored.id.clone(), stored.run.clone())?;
    clean_or_keep(vec![ended]).pop()
}

fn clean_or_keep(ended: Vec<Ended>) -> Vec<Kept> {
    if ended.is_empty() {
        return Vec::new();
    }
    match Workspace::all() {
        Ok(active) => clean(ended, &active).kept,
        Err(error) => {
            let error = Arc::new(error);
            let kept = |ended: Ended| ended.kept(Reason::NotListed(Arc::clone(&error)));
            ended.into_iter().map(kept).collect()
        }
    }
}

fn clean(ended: Vec<Ended>, active: &[Workspace]) -> Cleaning {
    let mut cleaning = Cleaning::default();
    for ended in ended {
        let mut active = active.iter();
        let Some(workspace) = active.find(|active| active.id == ended.worker.workspace) else {
            continue;
        };
        match ended.archive(workspace) {
            Ok(()) => cleaning.archived.push(Archived {
                run: ended.run,
                workspace: ended.worker.workspace,
            }),
            Err(reason) => cleaning.kept.push(ended.kept(reason)),
        }
    }
    cleaning
}
