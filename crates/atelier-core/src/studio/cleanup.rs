use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use thiserror::Error;

use crate::checkout::{self, Checkout};
use crate::domain::repository::Commit;
use crate::domain::run::{self, Kind, Outcome, Run, Worker, WorkspaceId};
use crate::domain::ticket;
use crate::paseo;
use crate::paseo::inspect::Turn;
use crate::paseo::workspace::{KeptDirectory, Workspace};
use crate::storage::error::Unreadable;
use crate::storage::place::Scope;
use crate::storage::run::Entry;
use crate::storage::ticket::Damaged;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::tickets::StoredTicket;

#[derive(Debug, Default)]
pub struct Cleaning {
    pub archived: Vec<Archived>,
    pub kept: Vec<Kept>,
    pub unreadable: Vec<Unreadable>,
    pub failure: Option<StudioError>,
}

impl Cleaning {
    pub fn is_complete(&self) -> bool {
        self.kept.is_empty() && !self.has_trouble()
    }

    pub fn has_trouble(&self) -> bool {
        self.failure.is_some() || !self.unreadable.is_empty()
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

#[derive(Debug, Error)]
pub enum Reason {
    #[error("could not find out whether it is still there: {0}")]
    NotListed(Arc<paseo::Error>),
    #[error("could not find out whether its workers are done: {0}")]
    NotInspected(paseo::Error),
    #[error("the turn of the worker of {0} has not ended")]
    TurnNotEnded(run::Id),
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
struct Used {
    workspace: WorkspaceId,
    runs: Vec<(run::Id, Run)>,
}

impl Used {
    fn by(runs: impl IntoIterator<Item = (run::Id, Run)>) -> Vec<Self> {
        let mut used: Vec<Self> = Vec::new();
        for (id, run) in runs {
            let Some(Worker { workspace, .. }) = &run.worker else {
                continue;
            };
            match used.iter_mut().find(|used| used.workspace == *workspace) {
                Some(shared) => shared.runs.push((id, run)),
                None => used.push(Self {
                    workspace: workspace.clone(),
                    runs: vec![(id, run)],
                }),
            }
        }
        for used in &mut used {
            used.runs.sort_by(|(a, _), (b, _)| a.cmp(b));
        }
        used
    }

    fn newest(&self) -> Option<run::Id> {
        self.runs.last().map(|(id, _)| id.clone())
    }

    fn is_left_by(&self, stopped: &BTreeSet<run::Id>) -> bool {
        let has_ended = self.runs.iter().all(|(_, run)| run.end.is_some());
        has_ended && self.runs.iter().any(|(id, _)| stopped.contains(id))
    }

    fn archive(&self, workspace: &Workspace) -> Result<(), Reason> {
        for (id, run) in &self.runs {
            let Some(worker) = &run.worker else {
                continue;
            };
            match Turn::of(&worker.agent).map_err(Reason::NotInspected)? {
                Turn::Ended => {}
                Turn::Going => return Err(Reason::TurnNotEnded(id.clone())),
            }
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
        if self.is_on_branch_of_a_probe(worktree)? {
            return Ok(());
        }
        let head = worktree.head()?;
        for (_, run) in &self.runs {
            if run.outcome() == Some(Outcome::Landed)
                && let Some(merged) = run.accepted_commit()
                && worktree.is_part_of(&head, merged)?
            {
                return Ok(());
            }
        }
        match worktree.origin_has(&head)? {
            true => Ok(()),
            false => Err(Reason::NotOnGitHub(head)),
        }
    }

    fn is_on_branch_of_a_probe(&self, worktree: &Checkout) -> Result<bool, Reason> {
        let Some(branch) = worktree.current_branch()? else {
            return Ok(false);
        };
        let mut runs = self.runs.iter().map(|(_, run)| run);
        Ok(runs.any(|run| run.kind == Kind::Probe && run.branch == branch))
    }
}

impl Studio {
    pub fn clean_runs(&self) -> Result<Cleaning, StudioError> {
        let listing = self.storage.tickets(Scope::Everywhere)?;
        let mut unreadable = Vec::new();
        for Damaged { id, reason } in listing.damaged {
            if id.is_some_and(|id| !listing.open.contains(&id)) {
                unreadable.push(reason);
            }
        }
        let mut used = Vec::new();
        for stored in listing.tickets {
            let ticket = stored.ticket;
            if ticket.fields.status.is_closed() {
                used.extend(self.used_by(&ticket.id, &mut unreadable)?);
            }
        }
        let cleaning = match used.is_empty() {
            true => Cleaning::default(),
            false => clean(used, &Workspace::all()?),
        };
        Ok(Cleaning {
            unreadable,
            ..cleaning
        })
    }

    pub(crate) fn clean_if_closed(&self, stored: &StoredTicket) -> Cleaning {
        if !stored.ticket.fields.status.is_closed() {
            return Cleaning::default();
        }
        let cleaning = self.clean_runs_of(&stored.ticket.id);
        cleaning.unwrap_or_else(|error| Cleaning {
            failure: Some(error),
            ..Cleaning::default()
        })
    }

    fn clean_runs_of(&self, ticket: &ticket::Id) -> Result<Cleaning, StudioError> {
        let mut unreadable = Vec::new();
        let used = self.used_by(ticket, &mut unreadable)?;
        Ok(Cleaning {
            unreadable,
            ..clean_if_listed(used)
        })
    }

    pub(crate) fn clean_after(&self, stopped: &BTreeSet<run::Id>) -> Cleaning {
        let tickets: BTreeSet<_> = stopped.iter().map(|run| &run.ticket).collect();
        let mut unreadable = Vec::new();
        let mut used = Vec::new();
        let mut failure = None;
        for ticket in tickets {
            match self.used_by(ticket, &mut unreadable) {
                Ok(found) => used.extend(found.into_iter().filter(|used| used.is_left_by(stopped))),
                Err(reason) => failure = Some(reason),
            }
        }
        Cleaning {
            unreadable,
            failure,
            ..clean_if_listed(used)
        }
    }

    fn used_by(
        &self,
        ticket: &ticket::Id,
        unreadable: &mut Vec<Unreadable>,
    ) -> Result<Vec<Used>, StudioError> {
        let mut runs = Vec::new();
        for Entry { id, run, .. } in self.storage.entries_of(ticket)? {
            match run {
                Ok(run) => runs.push((id, run)),
                Err(reason) => unreadable.push(reason),
            }
        }
        Ok(Used::by(runs))
    }
}

fn clean_if_listed(used: Vec<Used>) -> Cleaning {
    if used.is_empty() {
        return Cleaning::default();
    }
    match Workspace::all() {
        Ok(active) => clean(used, &active),
        Err(error) => {
            let error = Arc::new(error);
            let not_listed = |used| kept(used, Reason::NotListed(Arc::clone(&error)));
            Cleaning {
                kept: used.into_iter().filter_map(not_listed).collect(),
                ..Cleaning::default()
            }
        }
    }
}

fn kept(used: Used, reason: Reason) -> Option<Kept> {
    Some(Kept {
        run: used.newest()?,
        workspace: used.workspace,
        reason,
    })
}

fn clean(used: Vec<Used>, active: &[Workspace]) -> Cleaning {
    let mut cleaning = Cleaning::default();
    for used in used {
        let mut active = active.iter();
        let Some(workspace) = active.find(|active| active.id == used.workspace) else {
            continue;
        };
        match used.archive(workspace) {
            Ok(()) => cleaning.archived.extend(used.newest().map(|run| Archived {
                run,
                workspace: used.workspace,
            })),
            Err(reason) => cleaning.kept.extend(kept(used, reason)),
        }
    }
    cleaning
}
