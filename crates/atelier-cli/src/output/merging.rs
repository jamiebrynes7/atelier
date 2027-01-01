use std::io::{self, Write};

use atelier_core::domain::criteria::Criterion;
use atelier_core::domain::repository::{Commit, PullRequest};
use atelier_core::domain::run::{self, WorkspaceId};
use atelier_core::domain::ticket;
use atelier_core::studio::acceptance::{Accepted, Unmet};
use atelier_core::studio::cleanup::{Archived, Cleaning, Kept};
use atelier_core::studio::closing::Closed;
use atelier_core::studio::leases::Leases;
use atelier_core::studio::merging::{Landing, Merged, NextStep};
use atelier_core::studio::tickets::{Edited, StoredTicket};
use atelier_core::studio::triage::Scrapped;
use jiff::Timestamp;
use serde::Serialize;

use crate::output::{TicketJson, UnreadableJson, json, uncovered};

#[derive(Serialize)]
struct MergedJson<'a> {
    ticket: &'a ticket::Id,
    status: ticket::Status,
    merged: Vec<LandingJson<'a>>,
    options: Vec<String>,
    #[serde(flatten)]
    uncleaned: UncleanedJson<'a>,
}

#[derive(Serialize)]
struct SettledJson<'a> {
    #[serde(flatten)]
    ticket: TicketJson<'a>,
    #[serde(flatten)]
    uncleaned: UncleanedJson<'a>,
}

#[derive(Serialize)]
pub(crate) struct LandingJson<'a> {
    run: &'a run::Id,
    pr: &'a PullRequest,
    commit: &'a Commit,
    merged_at: Timestamp,
}

impl<'a> From<&'a Landing> for LandingJson<'a> {
    fn from(landing: &'a Landing) -> Self {
        Self {
            run: &landing.run,
            pr: &landing.pull_request,
            commit: &landing.commit,
            merged_at: landing.merged_at,
        }
    }
}

#[derive(Serialize)]
struct CleaningJson<'a> {
    archived: Vec<ArchivedJson<'a>>,
    #[serde(flatten)]
    uncleaned: UncleanedJson<'a>,
}

#[derive(Serialize)]
pub(crate) struct UncleanedJson<'a> {
    kept: Vec<KeptJson<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unreadable: Vec<UnreadableJson<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cleaning_error: Option<String>,
}

impl<'a> From<&'a Cleaning> for UncleanedJson<'a> {
    fn from(cleaning: &'a Cleaning) -> Self {
        Self {
            kept: cleaning.kept.iter().map(KeptJson::from).collect(),
            unreadable: UnreadableJson::list(&cleaning.unreadable),
            cleaning_error: cleaning.failure.as_ref().map(ToString::to_string),
        }
    }
}

#[derive(Serialize)]
struct ArchivedJson<'a> {
    run: &'a run::Id,
    workspace: &'a WorkspaceId,
}

#[derive(Serialize)]
struct KeptJson<'a> {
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
    let mut out = io::stdout().lock();
    let text = match (ticket.fields.status, accepted.edited) {
        (ticket::Status::Done, _) => format!("accepted {id} and saved its outcome, so it is done"),
        (_, Edited::Changed) => format!("accepted {id}; it can be merged"),
        (_, Edited::Unchanged) => format!("{id} was already accepted; nothing changed"),
    };
    writeln!(out, "{text}")?;
    kept_texts(&mut out, &accepted.cleaning)
}

pub(crate) fn closed_text(closed: &Closed) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "closed {}", closed.stored.ticket.id)?;
    let uncovered = uncovered(&closed.coverage);
    if !uncovered.is_empty() {
        writeln!(out, "not covered by a landed run:")?;
        for Criterion { id, text } in uncovered {
            writeln!(out, "  {id}  {text}")?;
        }
    }
    kept_texts(&mut out, &closed.cleaning)
}

pub(crate) fn closed_json(closed: &Closed) -> io::Result<()> {
    json(&SettledJson {
        ticket: TicketJson::with_coverage(&closed.stored, &closed.coverage, &Leases::default()),
        uncleaned: UncleanedJson::from(&closed.cleaning),
    })
}

pub(crate) fn scrapped_text(scrapped: &Scrapped) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "scrapped {}", scrapped.stored.ticket.id)?;
    kept_texts(&mut out, &scrapped.cleaning)
}

pub(crate) fn settled_json(
    stored: &StoredTicket,
    cleaning: &Cleaning,
    leases: &Leases,
) -> io::Result<()> {
    json(&SettledJson {
        ticket: TicketJson::full(stored, leases),
        uncleaned: UncleanedJson::from(cleaning),
    })
}

pub(crate) fn merged_json(merged: &Merged) -> io::Result<()> {
    let ticket = &merged.stored.ticket;
    json(&MergedJson {
        ticket: &ticket.id,
        status: ticket.fields.status,
        merged: merged.landed.iter().map(LandingJson::from).collect(),
        options: options(merged),
        uncleaned: UncleanedJson::from(&merged.cleaning),
    })
}

pub(crate) fn merged_text(merged: &Merged) -> io::Result<()> {
    let mut out = io::stdout().lock();
    landed_texts(&mut out, &merged.landed)?;
    let ticket = &merged.stored.ticket;
    writeln!(out, "{} is {}", ticket.id, ticket.fields.status)?;
    for option in options(merged) {
        writeln!(out, "  - {option}")?;
    }
    kept_texts(&mut out, &merged.cleaning)
}

fn options(merged: &Merged) -> Vec<String> {
    let ticket = &merged.stored.ticket.id;
    let steps = merged.next_steps().iter();
    steps
        .map(|step| match step {
            NextStep::Close => close_option(ticket),
            NextStep::StartRun => format!(
                "start another run if more work follows: `atelier run start {ticket} --repo <name> --context <file>`"
            ),
        })
        .collect()
}

pub(crate) fn close_option(ticket: &ticket::Id) -> String {
    format!("close the ticket if its work is finished: `atelier ticket close {ticket}`")
}

pub(crate) fn cleaning_json(cleaning: &Cleaning) -> io::Result<()> {
    json(&CleaningJson {
        archived: cleaning
            .archived
            .iter()
            .map(|Archived { run, workspace }| ArchivedJson { run, workspace })
            .collect(),
        uncleaned: UncleanedJson::from(cleaning),
    })
}

pub(crate) fn cleaning_text(cleaning: &Cleaning) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for Archived { run, workspace } in &cleaning.archived {
        writeln!(out, "archived the workspace {workspace} of {run}")?;
    }
    kept_texts(&mut out, cleaning)
}

pub(crate) fn landed_texts(out: &mut impl Write, landed: &[Landing]) -> io::Result<()> {
    for Landing {
        run,
        pull_request,
        commit,
        merged_at,
    } in landed
    {
        writeln!(
            out,
            "{run} landed: {pull_request} was merged at {merged_at}, with {commit}"
        )?;
    }
    Ok(())
}

pub(crate) fn kept_texts(out: &mut impl Write, cleaning: &Cleaning) -> io::Result<()> {
    for Kept {
        run,
        workspace,
        reason,
    } in &cleaning.kept
    {
        writeln!(out, "kept the workspace {workspace} of {run}: {reason}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use atelier_core::studio::error::StudioError;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_cleanup_that_failed_does_not_look_like_a_complete_one() {
        let complete = Cleaning::default();
        let failed = Cleaning {
            failure: Some(StudioError::NoWorker("t-7k2m-01".parse().unwrap())),
            ..Cleaning::default()
        };
        let [complete, failed] = [complete, failed]
            .map(|cleaning| serde_json::to_value(UncleanedJson::from(&cleaning)).unwrap());
        assert_eq!(complete, json!({"kept": []}));
        assert!(failed["cleaning_error"].is_string(), "{failed}");
    }
}
