use std::io::{self, Write};

use atelier_core::domain::repository::{Commit, PullRequest};
use atelier_core::domain::run::{self, WorkspaceId};
use atelier_core::domain::ticket;
use atelier_core::studio::acceptance::{Accepted, Unmet};
use atelier_core::studio::cleanup::{Archived, Cleaning, Kept};
use atelier_core::studio::merging::{Landing, Merged};
use atelier_core::studio::tickets::Edited;
use jiff::Timestamp;
use serde::Serialize;

use crate::output::{json, line};

#[derive(Serialize)]
struct MergedJson<'a> {
    ticket: &'a ticket::Id,
    status: ticket::Status,
    merged: Vec<LandingJson<'a>>,
    kept: Vec<KeptJson<'a>>,
}

#[derive(Serialize)]
struct LandingJson<'a> {
    run: &'a run::Id,
    pr: &'a PullRequest,
    commit: &'a Commit,
    merged_at: Timestamp,
}

#[derive(Serialize)]
struct CleaningJson<'a> {
    archived: Vec<ArchivedJson<'a>>,
    kept: Vec<KeptJson<'a>>,
}

#[derive(Serialize)]
struct ArchivedJson<'a> {
    run: &'a run::Id,
    workspace: &'a WorkspaceId,
}

#[derive(Serialize)]
pub(crate) struct KeptJson<'a> {
    run: &'a run::Id,
    workspace: &'a WorkspaceId,
    reason: String,
}

impl<'a> From<&'a Kept> for KeptJson<'a> {
    fn from(kept: &'a Kept) -> Self {
        Self {
            run: &kept.run,
            workspace: &kept.workspace,
            reason: kept.reason.to_string(),
        }
    }
}

pub(crate) fn unmet(unmet: &[Unmet]) {
    for Unmet {
        run,
        criterion,
        reason,
    } in unmet
    {
        eprintln!("atelier: {criterion} is not met, says the report of {run}: {reason}");
    }
}

pub(crate) fn accepted_text(accepted: &Accepted) -> io::Result<()> {
    let ticket = &accepted.stored.ticket;
    let id = &ticket.id;
    line(&match (ticket.fields.status, accepted.edited) {
        (ticket::Status::Done, _) => format!("accepted {id}; it has no PR to merge, so it is done"),
        (_, Edited::Changed) => format!("accepted {id}; it can be merged"),
        (_, Edited::Unchanged) => format!("{id} was already accepted; nothing changed"),
    })
}

pub(crate) fn merged_json(merged: &Merged) -> io::Result<()> {
    let ticket = &merged.stored.ticket;
    json(&MergedJson {
        ticket: &ticket.id,
        status: ticket.fields.status,
        merged: merged
            .landed
            .iter()
            .map(|landing| LandingJson {
                run: &landing.run,
                pr: &landing.pull_request,
                commit: &landing.commit,
                merged_at: landing.merged_at,
            })
            .collect(),
        kept: merged.kept.iter().map(KeptJson::from).collect(),
    })
}

pub(crate) fn merged_text(merged: &Merged) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for Landing {
        run,
        pull_request,
        commit,
        merged_at,
    } in &merged.landed
    {
        writeln!(
            out,
            "{run} landed: {pull_request} was merged at {merged_at}, with {commit}"
        )?;
    }
    let ticket = &merged.stored.ticket;
    writeln!(out, "{} is {}", ticket.id, ticket.fields.status)?;
    merged
        .kept
        .iter()
        .try_for_each(|kept| kept_text(&mut out, kept))
}

pub(crate) fn cleaning_json(cleaning: &Cleaning) -> io::Result<()> {
    json(&CleaningJson {
        archived: cleaning
            .archived
            .iter()
            .map(|Archived { run, workspace }| ArchivedJson { run, workspace })
            .collect(),
        kept: cleaning.kept.iter().map(KeptJson::from).collect(),
    })
}

pub(crate) fn cleaning_text(cleaning: &Cleaning) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for Archived { run, workspace } in &cleaning.archived {
        writeln!(out, "archived the workspace {workspace} of {run}")?;
    }
    let mut kept = cleaning.kept.iter();
    kept.try_for_each(|kept| kept_text(&mut out, kept))
}

pub(crate) fn kept_text(out: &mut impl Write, kept: &Kept) -> io::Result<()> {
    let Kept {
        run,
        workspace,
        reason,
    } = kept;
    writeln!(out, "kept the workspace {workspace} of {run}: {reason}")
}
