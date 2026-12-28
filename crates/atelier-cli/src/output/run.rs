use std::io::{self, Write};
use std::path::Path;

use atelier_core::domain::agent;
use atelier_core::domain::passage::Passage;
use atelier_core::domain::report::{Findings, FollowUp, Judged, Report, Verdict};
use atelier_core::domain::repository::{self, Commit};
use atelier_core::domain::request::{self, Need, Request};
use atelier_core::domain::run::{self, End, Run};
use atelier_core::github::pull_request::{Check, PullRequest, Readiness};
use atelier_core::storage::run::Stored;
use atelier_core::studio::reports::{Collected, OpenRequest, Requests, Shown};
use atelier_core::studio::tickets::Edited;
use jiff::Timestamp;
use serde::Serialize;

use crate::output::merging::{KeptJson, kept_text};
use crate::output::{json, line};

#[derive(Serialize)]
struct RunJson<'a> {
    id: &'a run::Id,
    #[serde(flatten)]
    run: &'a Run,
    folder: &'a Path,
}

#[derive(Serialize)]
struct CollectedJson<'a> {
    #[serde(flatten)]
    run: RunJson<'a>,
    report: &'a Report,
    changed: bool,
    kept: Option<KeptJson<'a>>,
}

#[derive(Serialize)]
struct ShownJson<'a> {
    #[serde(flatten)]
    run: RunJson<'a>,
    report: Option<&'a Report>,
    request: Option<RequestJson<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    request_error: Option<String>,
    pull_request: Option<PullRequestJson<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pull_request_error: Option<String>,
}

#[derive(Serialize)]
struct PullRequestJson<'a> {
    url: &'a repository::PullRequest,
    state: String,
    draft: bool,
    head: &'a Commit,
    merged_at: Option<Timestamp>,
    checks: &'a [Check],
    ready: bool,
    reason: Option<String>,
}

impl<'a> From<&'a PullRequest> for PullRequestJson<'a> {
    fn from(seen: &'a PullRequest) -> Self {
        Self {
            url: &seen.address,
            state: seen.state().to_string(),
            draft: seen.is_draft,
            head: &seen.head,
            merged_at: match seen.readiness {
                Readiness::Merged { at } => Some(at),
                Readiness::Ready | Readiness::Blocked(_) => None,
            },
            checks: &seen.checks,
            ready: seen.readiness == Readiness::Ready,
            reason: match &seen.readiness {
                Readiness::Ready => None,
                Readiness::Merged { .. } => Some("it has already been merged".to_owned()),
                Readiness::Blocked(obstacle) => Some(obstacle.to_string()),
            },
        }
    }
}

#[derive(Serialize)]
struct RequestJson<'a> {
    kind: request::Kind,
    ask: &'a request::Ask,
    link: Option<&'a request::Link>,
    requested_at: Timestamp,
}

#[derive(Serialize)]
struct RequestsJson<'a> {
    requests: Vec<OpenRequestJson<'a>>,
    unreadable: Vec<UnreadableRunJson<'a>>,
}

#[derive(Serialize)]
struct OpenRequestJson<'a> {
    run: &'a run::Id,
    agent: &'a agent::Id,
    #[serde(flatten)]
    request: RequestJson<'a>,
}

#[derive(Serialize)]
struct UnreadableRunJson<'a> {
    run: &'a run::Id,
    reason: String,
}

impl<'a> From<&'a Stored> for RunJson<'a> {
    fn from(stored: &'a Stored) -> Self {
        Self {
            id: &stored.id,
            run: &stored.run,
            folder: &stored.folder,
        }
    }
}

impl<'a> From<&'a Request> for RequestJson<'a> {
    fn from(request: &'a Request) -> Self {
        Self {
            kind: request.need.kind,
            ask: &request.need.ask,
            link: request.need.link.as_ref(),
            requested_at: request.requested_at,
        }
    }
}

pub(crate) fn started_json(stored: &Stored) -> io::Result<()> {
    json(&RunJson::from(stored))
}

pub(crate) fn started_text(stored: &Stored) -> io::Result<()> {
    let Stored { id, run, .. } = stored;
    let mut out = io::stdout().lock();
    writeln!(out, "started {id}, a {} in {}", run.kind, run.repository)?;
    details(&mut out, stored)
}

fn details(out: &mut impl Write, stored: &Stored) -> io::Result<()> {
    let Stored { run, folder, .. } = stored;
    if let Some(worker) = &run.worker {
        writeln!(out, "agent:       {}", worker.agent)?;
        writeln!(out, "workspace:   {}", worker.workspace)?;
        if let Some(provider) = &worker.provider {
            writeln!(out, "provider:    {provider}")?;
        }
        if let Some(model) = &worker.model {
            writeln!(out, "model:       {model}")?;
        }
        if let Some(mode) = &worker.permission_mode {
            writeln!(out, "mode:        {mode}")?;
        }
    }
    writeln!(out, "branch:      {}", run.branch)?;
    writeln!(out, "base commit: {}", run.base_commit)?;
    writeln!(out, "folder:      {}", folder.display())
}

pub(crate) fn collected_json(collected: &Collected) -> io::Result<()> {
    json(&CollectedJson {
        run: RunJson::from(&collected.stored),
        report: &collected.report,
        changed: collected.edited == Edited::Changed,
        kept: collected.kept.as_ref().map(KeptJson::from),
    })
}

pub(crate) fn collected_text(collected: &Collected) -> io::Result<()> {
    let Stored { id, run, .. } = &collected.stored;
    let outcome = match &collected.report.findings {
        Findings::Change(change) => format!(
            "{}, with {} of {} criteria met",
            change.outcome,
            change.criteria_met(),
            change.criteria.len()
        ),
        Findings::Probe(probe) => probe.outcome.to_string(),
    };
    line(&match (collected.edited, &run.end) {
        (Edited::Changed, None) => format!("saved the report of {id}: {outcome}"),
        (Edited::Changed, Some(_)) => {
            format!("saved the report of {id}: {outcome}; the run has ended")
        }
        (Edited::Unchanged, None) => {
            format!("nothing new: the latest report of {id} is already saved ({outcome})")
        }
        (Edited::Unchanged, Some(_)) => {
            format!("nothing changed: {id} has ended, so its report stays as saved ({outcome})")
        }
    })?;
    match &collected.kept {
        Some(kept) => kept_text(&mut io::stdout().lock(), kept),
        None => Ok(()),
    }
}

pub(crate) fn shown_json(shown: &Shown) -> io::Result<()> {
    json(&ShownJson {
        run: RunJson::from(&shown.stored),
        report: shown.report.as_ref(),
        request: shown
            .request
            .as_ref()
            .ok()
            .and_then(Option::as_ref)
            .map(RequestJson::from),
        request_error: shown.request.as_ref().err().map(ToString::to_string),
        pull_request: shown
            .pull_request
            .as_ref()
            .ok()
            .and_then(Option::as_ref)
            .map(PullRequestJson::from),
        pull_request_error: shown.pull_request.as_ref().err().map(ToString::to_string),
    })
}

pub(crate) fn shown_text(shown: &Shown) -> io::Result<()> {
    let Stored { id, run, .. } = &shown.stored;
    let mut out = io::stdout().lock();
    writeln!(out, "{id}, a {} in {}", run.kind, run.repository)?;
    writeln!(out, "dispatched:  {}", run.dispatched_at)?;
    if let Some(End {
        at,
        outcome,
        failed_dispatch,
    }) = &run.end
    {
        writeln!(out, "ended:       {at}, {outcome}")?;
        if let Some(failure) = failed_dispatch {
            writeln!(out, "dispatch:    {failure}")?;
        }
    }
    details(&mut out, &shown.stored)?;
    match &shown.request {
        Ok(None) => writeln!(out, "request:     none")?,
        Ok(Some(Request { requested_at, need })) => {
            writeln!(out, "request:     {}: {}", need.kind, need.ask)?;
            writeln!(out, "asked:       {requested_at}")?;
            writeln!(out, "answer:      {}", where_to_answer(need))?;
        }
        Err(reason) => writeln!(out, "request:     not known: {reason}")?,
    }
    match &shown.pull_request {
        Ok(None) => {}
        Ok(Some(seen)) => pull_request_text(&mut out, seen)?,
        Err(reason) => writeln!(out, "pr state:    not known: {reason}")?,
    }
    match &shown.report {
        None => writeln!(out, "report:      none"),
        Some(report) => report_text(&mut out, report),
    }
}

fn pull_request_text(out: &mut impl Write, seen: &PullRequest) -> io::Result<()> {
    match &seen.readiness {
        Readiness::Ready => writeln!(out, "pr state:    ready to merge")?,
        Readiness::Merged { at } => writeln!(out, "pr state:    merged at {at}")?,
        Readiness::Blocked(obstacle) => {
            writeln!(out, "pr state:    not ready to merge: {obstacle}")?;
        }
    }
    writeln!(out, "pr commit:   {}", seen.head)?;
    match &seen.checks[..] {
        [] => writeln!(out, "pr checks:   none"),
        checks => {
            let checks: Vec<_> = checks.iter().map(ToString::to_string).collect();
            writeln!(out, "pr checks:   {}", checks.join(", "))
        }
    }
}

fn where_to_answer(need: &Need) -> String {
    match &need.link {
        Some(link) => link.to_string(),
        None => "in the worker's chat".to_owned(),
    }
}

fn indented(passage: &Passage) -> String {
    passage.to_string().replace('\n', "\n    ")
}

fn report_text(out: &mut impl Write, report: &Report) -> io::Result<()> {
    let time = report.reported_at;
    match &report.findings {
        Findings::Change(change) => {
            writeln!(out, "report:      {time}, {}", change.outcome)?;
            if let Some(pr) = &change.pr {
                writeln!(out, "pr:          {pr}")?;
            }
            writeln!(out, "\n{}", change.summary)?;
            if !change.criteria.is_empty() {
                writeln!(out, "\ncriteria:")?;
            }
            for Judged { id, verdict } in &change.criteria {
                match verdict {
                    Verdict::Met { evidence } => {
                        writeln!(out, "  {id}  met: {}", indented(evidence))?
                    }
                    Verdict::Unmet { reason } => {
                        writeln!(out, "  {id}  not met: {}", indented(reason))?
                    }
                }
            }
            if !change.decisions.is_empty() {
                writeln!(out, "\ndecisions:")?;
            }
            for decision in &change.decisions {
                writeln!(out, "  - {}", indented(decision))?;
            }
            if !change.follow_ups.is_empty() {
                writeln!(out, "\nfollow-ups:")?;
            }
            for FollowUp { title, why_not_now } in &change.follow_ups {
                writeln!(out, "  - {}: {}", indented(title), indented(why_not_now))?;
            }
            Ok(())
        }
        Findings::Probe(probe) => {
            writeln!(out, "report:      {time}, {}", probe.outcome)?;
            writeln!(out, "\nanswer: {}", probe.answer)?;
            writeln!(out, "\nevidence: {}", probe.evidence)?;
            writeln!(out, "\nrecommendation: {}", probe.recommendation)
        }
    }
}

pub(crate) fn requests_json(requests: &Requests) -> io::Result<()> {
    json(&RequestsJson {
        requests: requests
            .open
            .iter()
            .map(|open| OpenRequestJson {
                run: &open.run,
                agent: &open.agent,
                request: RequestJson::from(&open.request),
            })
            .collect(),
        unreadable: requests
            .unreadable
            .iter()
            .map(|unreadable| UnreadableRunJson {
                run: &unreadable.run,
                reason: unreadable.reason.to_string(),
            })
            .collect(),
    })
}

pub(crate) fn requests_text(requests: &Requests) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for OpenRequest {
        run,
        agent,
        request: Request { need, .. },
    } in &requests.open
    {
        writeln!(out, "{run}  {}: {}", need.kind, need.ask)?;
        match &need.link {
            Some(link) => writeln!(out, "  answer at {link}")?,
            None => writeln!(out, "  answer in the worker's chat, agent {agent}")?,
        }
    }
    Ok(())
}
