use std::io::{self, Write};

use atelier_core::domain::repository::{Commit, PullRequest};
use atelier_core::domain::run::{self, Leftover};
use atelier_core::domain::title::Title;
use atelier_core::domain::{agent, ticket};
use atelier_core::studio::outside::Failure;
use atelier_core::studio::reconciling::finding::{Finding, Remedy, Situation};
use atelier_core::studio::reconciling::{
    Attempt, Correction, FailedCorrection, NotReplaced, Reconciled, Unchecked,
};
use serde::Serialize;

use crate::output::history::UnreachableJson;
use crate::output::merging::{LandingJson, close_option, landed_texts};
use crate::output::replacing::{self, ReplacedJson};

const CLAIM: &str = "have a thread claim the ticket";

#[derive(Serialize)]
struct ReconciledJson<'a> {
    corrected: Vec<CorrectionJson<'a>>,
    findings: Vec<FindingJson<'a>>,
    unchecked: Vec<UncheckedJson<'a>>,
    failed: Vec<FailedJson<'a>>,
    being_replaced: &'a [agent::Id],
    not_replaced: Vec<NotReplacedJson<'a>>,
}

#[derive(Serialize)]
struct NotReplacedJson<'a> {
    thread: &'a agent::Id,
    reason: String,
}

#[derive(Serialize)]
#[serde(tag = "correction", rename_all = "snake_case")]
enum CorrectionJson<'a> {
    StartFailed {
        ticket: &'a ticket::Id,
        run: &'a run::Id,
        left_behind: &'a [Leftover],
    },
    Landed {
        ticket: &'a ticket::Id,
        merged: Vec<LandingJson<'a>>,
    },
    LeaseRemoved {
        ticket: &'a ticket::Id,
        thread: &'a agent::Id,
    },
    ThreadReplaced(ReplacedJson<'a>),
}

impl<'a> From<&'a Correction> for CorrectionJson<'a> {
    fn from(correction: &'a Correction) -> Self {
        match correction {
            Correction::StartFailed { run, left_behind } => Self::StartFailed {
                ticket: &run.ticket,
                run,
                left_behind,
            },
            Correction::Landed { ticket, landed } => Self::Landed {
                ticket,
                merged: landed.iter().map(LandingJson::from).collect(),
            },
            Correction::LeaseRemoved { ticket, thread } => Self::LeaseRemoved { ticket, thread },
            Correction::ThreadReplaced(replaced) => Self::ThreadReplaced((&**replaced).into()),
        }
    }
}

#[derive(Serialize)]
struct FindingJson<'a> {
    ticket: &'a ticket::Id,
    title: &'a Title,
    #[serde(flatten)]
    situation: SituationJson<'a>,
    run: &'a run::Id,
    pr: Option<&'a PullRequest>,
    unsaved_report: bool,
    options: Vec<String>,
}

#[derive(Serialize)]
#[serde(tag = "finding", rename_all = "snake_case")]
enum SituationJson<'a> {
    ThreadGone,
    NotMerged,
    MergedNotClosed,
    MergedUnaccepted {
        merged: &'a Commit,
        accepted: Option<&'a Commit>,
    },
    ClosedUnmerged,
    WorkerGone,
}

impl<'a> From<&'a Finding> for FindingJson<'a> {
    fn from(finding: &'a Finding) -> Self {
        Self {
            ticket: &finding.ticket,
            title: &finding.title,
            situation: match &finding.situation {
                Situation::ThreadGone => SituationJson::ThreadGone,
                Situation::NotMerged => SituationJson::NotMerged,
                Situation::MergedNotClosed => SituationJson::MergedNotClosed,
                Situation::MergedUnaccepted { merged, accepted } => {
                    SituationJson::MergedUnaccepted {
                        merged,
                        accepted: accepted.as_ref(),
                    }
                }
                Situation::ClosedUnmerged => SituationJson::ClosedUnmerged,
                Situation::WorkerGone => SituationJson::WorkerGone,
            },
            run: &finding.run,
            pr: finding.pull_request.as_ref(),
            unsaved_report: finding.has_unsaved_report,
            options: options(finding),
        }
    }
}

#[derive(Serialize)]
struct UncheckedJson<'a> {
    tickets: &'a [ticket::Id],
    #[serde(flatten)]
    failure: UnreachableJson<'a>,
}

#[derive(Serialize)]
struct FailedJson<'a> {
    ticket: &'a ticket::Id,
    attempt: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    run: Option<&'a run::Id>,
    reason: String,
}

impl<'a> From<&'a FailedCorrection> for FailedJson<'a> {
    fn from(failed: &'a FailedCorrection) -> Self {
        let (attempt, run) = match &failed.attempt {
            Attempt::RecordEvents => ("record_events", None),
            Attempt::EndRun(run) => ("end_run", Some(run)),
            Attempt::Land => ("land", None),
            Attempt::RemoveLease => ("remove_lease", None),
        };
        Self {
            ticket: &failed.ticket,
            attempt,
            run,
            reason: failed.reason.to_string(),
        }
    }
}

pub(crate) fn json(reconciled: &Reconciled) -> io::Result<()> {
    let unchecked = reconciled.unchecked.iter();
    super::json(&ReconciledJson {
        corrected: reconciled
            .corrections
            .iter()
            .map(CorrectionJson::from)
            .collect(),
        findings: reconciled.findings.iter().map(FindingJson::from).collect(),
        unchecked: unchecked
            .map(|Unchecked { tickets, failure }| UncheckedJson {
                tickets,
                failure: failure.into(),
            })
            .collect(),
        failed: reconciled.failed.iter().map(FailedJson::from).collect(),
        being_replaced: &reconciled.being_replaced,
        not_replaced: reconciled
            .not_replaced
            .iter()
            .map(|NotReplaced { thread, reason }| NotReplacedJson {
                thread,
                reason: reason.to_string(),
            })
            .collect(),
    })
}

pub(crate) fn trouble(reconciled: &Reconciled) {
    for Unchecked { tickets, failure } in &reconciled.unchecked {
        let Failure { source, reason } = failure;
        let tickets = match tickets[..] {
            [] => "a ticket".to_owned(),
            _ => super::joined(tickets),
        };
        eprintln!("atelier: could not check {tickets}, because of {source}: {reason}");
    }
    for FailedCorrection {
        ticket,
        attempt,
        reason,
    } in &reconciled.failed
    {
        eprintln!("atelier: {ticket}: could not {attempt}: {reason}");
    }
    for NotReplaced { thread, reason } in &reconciled.not_replaced {
        eprintln!("atelier: could not replace thread {thread}: {reason}");
    }
    for thread in &reconciled.being_replaced {
        eprintln!(
            "atelier: another command is replacing or stopping thread {thread}, so it is left alone"
        );
    }
    for correction in &reconciled.corrections {
        if let Correction::ThreadReplaced(replaced) = correction {
            replacing::caveats(replaced);
        }
    }
}

pub(crate) fn text(reconciled: &Reconciled) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let Reconciled {
        corrections,
        findings,
        ..
    } = reconciled;
    if corrections.is_empty() && findings.is_empty() {
        let rest = match reconciled.is_complete() {
            true => "",
            false => " in what could be checked",
        };
        return writeln!(out, "nothing to correct or decide{rest}");
    }
    for correction in corrections {
        correction_text(&mut out, correction)?;
    }
    if !corrections.is_empty() && !findings.is_empty() {
        writeln!(out)?;
    }
    if !findings.is_empty() {
        writeln!(out, "for you to decide:")?;
    }
    for finding in findings {
        finding_text(&mut out, finding)?;
    }
    Ok(())
}

fn correction_text(out: &mut impl Write, correction: &Correction) -> io::Result<()> {
    match correction {
        Correction::StartFailed { run, left_behind } => {
            writeln!(out, "ended {run} as failed: its start was interrupted")?;
            for leftover in left_behind {
                writeln!(out, "  left behind: {leftover}")?;
            }
            Ok(())
        }
        Correction::Landed { ticket, landed } => {
            landed_texts(out, landed)?;
            writeln!(
                out,
                "returned {ticket} to ready: everything was merged as accepted"
            )
        }
        Correction::LeaseRemoved { ticket, thread } => {
            writeln!(out, "released {ticket}: its thread {thread} is gone")
        }
        Correction::ThreadReplaced(replaced) => replacing::text(out, replaced),
    }
}

fn finding_text(out: &mut impl Write, finding: &Finding) -> io::Result<()> {
    let Finding {
        ticket, title, run, ..
    } = finding;
    writeln!(out, "\n{ticket}  {title}")?;
    writeln!(out, "  {run}: {}", described(finding))?;
    if finding.has_unsaved_report {
        writeln!(
            out,
            "  its worker has made a report that is not saved; the thread that claims the ticket gets it"
        )?;
    }
    for option in options(finding) {
        writeln!(out, "  - {option}")?;
    }
    Ok(())
}

fn described(finding: &Finding) -> String {
    let pull_request = finding.pull_request.as_ref();
    let pull_request = pull_request.map_or_else(|| "its PR".to_owned(), ToString::to_string);
    match &finding.situation {
        Situation::ThreadGone if finding.pull_request.is_some() => {
            format!("{pull_request} is open, and no thread looks after it")
        }
        Situation::ThreadGone => "it is open, and no thread looks after it".to_owned(),
        Situation::NotMerged => {
            format!("the ticket is accepted, but {pull_request} is not merged yet")
        }
        Situation::MergedNotClosed => {
            format!("{pull_request} was merged, but the ticket is not closed")
        }
        Situation::MergedUnaccepted {
            merged,
            accepted: Some(accepted),
        } => format!("{pull_request} was merged at {merged}, but {accepted} was accepted"),
        Situation::MergedUnaccepted {
            merged,
            accepted: None,
        } => format!("{pull_request} was merged at {merged}, which was not accepted"),
        Situation::ClosedUnmerged => format!("{pull_request} was closed without being merged"),
        Situation::WorkerGone => "its worker is gone and never reported".to_owned(),
    }
}

fn options(finding: &Finding) -> Vec<String> {
    let remedies = finding.remedies().iter();
    remedies.map(|remedy| option(*remedy, finding)).collect()
}

fn option(remedy: Remedy, finding: &Finding) -> String {
    let Finding { ticket, run, .. } = finding;
    match remedy {
        Remedy::Claim => format!("{CLAIM}: `atelier ticket claim {ticket}`"),
        Remedy::Merge => format!("{CLAIM} and merge it: `atelier ticket merge {ticket}`"),
        Remedy::Close => close_option(ticket),
        Remedy::CheckWhatWasMerged => format!("{CLAIM} and check what was merged"),
        Remedy::ReplaceWorker => {
            format!("{CLAIM} and run `atelier run continue {run} --because gone --context <file>`")
        }
        Remedy::AbandonRun => {
            format!("{CLAIM} and run `atelier run end {run} --as abandoned --reason <text>`")
        }
        Remedy::ReopenPullRequest => "reopen the PR".to_owned(),
    }
}
