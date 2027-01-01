use std::io::{self, Write};

use atelier_core::domain::run::{self, Outcome};
use atelier_core::domain::title::Title;
use atelier_core::domain::{agent, ticket};
use atelier_core::studio::runs::ending::LeftOpen;
use atelier_core::studio::stopping::{NotStopped, Stopped, StoppedRun};
use serde::Serialize;

use crate::output::merging::{UncleanedJson, kept_texts};
use crate::output::run::LeftOpenJson;

#[derive(Serialize)]
struct StoppedJson<'a> {
    thread: &'a agent::Id,
    stopped: Vec<StoppedRunJson<'a>>,
    #[serde(flatten)]
    uncleaned: UncleanedJson<'a>,
    not_stopped: Vec<NotStoppedJson<'a>>,
}

#[derive(Serialize)]
struct StoppedRunJson<'a> {
    run: &'a run::Id,
    title: &'a Title,
    outcome: Outcome,
    also_ended: &'a [run::Id],
    #[serde(flatten)]
    pull_request: LeftOpenJson<'a>,
    unsaved_report: Option<String>,
    left_behind: Vec<String>,
}

impl<'a> From<&'a StoppedRun> for StoppedRunJson<'a> {
    fn from(stopped: &'a StoppedRun) -> Self {
        Self {
            run: &stopped.id,
            title: &stopped.title,
            outcome: stopped.outcome,
            also_ended: &stopped.earlier,
            pull_request: LeftOpenJson::from(&stopped.pull_request),
            unsaved_report: stopped.unsaved_report.as_ref().map(ToString::to_string),
            left_behind: stopped
                .left_behind
                .iter()
                .map(ToString::to_string)
                .collect(),
        }
    }
}

#[derive(Serialize)]
struct NotStoppedJson<'a> {
    ticket: &'a ticket::Id,
    title: &'a Title,
    run: Option<&'a run::Id>,
    reason: String,
}

impl<'a> From<&'a NotStopped> for NotStoppedJson<'a> {
    fn from(failed: &'a NotStopped) -> Self {
        Self {
            ticket: &failed.ticket,
            title: &failed.title,
            run: failed.run.as_ref(),
            reason: failed.reason.to_string(),
        }
    }
}

pub(crate) fn json(stopped: &Stopped) -> io::Result<()> {
    super::json(&StoppedJson {
        thread: &stopped.thread,
        stopped: stopped.runs.iter().map(StoppedRunJson::from).collect(),
        uncleaned: UncleanedJson::from(&stopped.cleaning),
        not_stopped: stopped
            .not_stopped
            .iter()
            .map(NotStoppedJson::from)
            .collect(),
    })
}

pub(crate) fn text(out: &mut impl Write, stopped: &Stopped) -> io::Result<()> {
    if stopped.runs.is_empty() && stopped.not_stopped.is_empty() {
        let thread = &stopped.thread;
        writeln!(out, "thread {thread} has no unfinished run to stop")?;
    }
    for StoppedRun {
        id,
        title,
        outcome,
        earlier,
        pull_request,
        unsaved_report,
        left_behind,
    } in &stopped.runs
    {
        writeln!(out, "stopped {id} \"{title}\", which ended as {outcome}")?;
        if !earlier.is_empty() {
            writeln!(out, "  ended with it: {}", super::joined(earlier))?;
        }
        match pull_request {
            Some(LeftOpen {
                address,
                unsure: None,
            }) => writeln!(out, "  {address} stays open")?,
            Some(LeftOpen {
                address,
                unsure: Some(reason),
            }) => writeln!(out, "  {address} may still be open: {reason}")?,
            None => {}
        }
        if let Some(reason) = unsaved_report {
            writeln!(out, "  its last report could not be saved: {reason}")?;
        }
        for leftover in left_behind {
            writeln!(out, "  left behind {leftover}")?;
        }
    }
    kept_texts(out, &stopped.cleaning)?;
    for NotStopped {
        ticket,
        title,
        run,
        reason,
    } in &stopped.not_stopped
    {
        match run {
            Some(run) => writeln!(out, "could not stop {run} \"{title}\": {reason}")?,
            None => writeln!(
                out,
                "could not stop the work on {ticket} \"{title}\": {reason}"
            )?,
        }
    }
    Ok(())
}
