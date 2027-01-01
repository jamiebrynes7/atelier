use std::io::{self, Write};

use atelier_core::domain::history::{
    ChangeReported, CiResult, Continued, Event, Holder, Kind, ProbeAnswered, Proposal, Requested,
    RunEnd, RunStart, Transfer, WorkerOf,
};
use atelier_core::domain::repository::PullRequest;
use atelier_core::domain::{agent, run, ticket};
use atelier_core::studio::outside::{Failure, LiveHistory, Source};
use serde::Serialize;

#[derive(Serialize)]
struct HistoryJson<'a> {
    events: Vec<EventJson<'a>>,
    unreadable: Vec<UnreadableLineJson>,
    unreachable: Vec<UnreachableJson<'a>>,
}

#[derive(Serialize)]
struct EventJson<'a> {
    #[serde(flatten)]
    event: &'a Event,
    recorded: bool,
}

impl<'a> EventJson<'a> {
    fn list(history: &'a LiveHistory) -> Vec<Self> {
        let entry = |recorded| move |event| Self { event, recorded };
        let recorded = history.stored.events.iter().map(entry(true));
        let unrecorded = history.unrecorded.iter().map(entry(false));
        let mut events: Vec<_> = recorded.chain(unrecorded).collect();
        events.sort_by_key(|listed| listed.event.time);
        events
    }
}

#[derive(Serialize)]
struct UnreadableLineJson {
    line: usize,
    reason: String,
}

#[derive(Serialize)]
pub(crate) struct UnreachableJson<'a> {
    #[serde(flatten)]
    source: SourceJson<'a>,
    reason: String,
}

impl<'a> From<&'a Failure> for UnreachableJson<'a> {
    fn from(Failure { source, reason }: &'a Failure) -> Self {
        Self {
            source: source.into(),
            reason: reason.to_string(),
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "source", rename_all = "snake_case")]
enum SourceJson<'a> {
    Studio,
    Ticket { ticket: &'a ticket::Id },
    Paseo,
    Thread { thread: &'a agent::Id },
    Worker { run: &'a run::Id },
    PullRequest { pr: &'a PullRequest },
}

impl<'a> From<&'a Source> for SourceJson<'a> {
    fn from(source: &'a Source) -> Self {
        match source {
            Source::Studio => Self::Studio,
            Source::Ticket(ticket) => Self::Ticket { ticket },
            Source::Paseo => Self::Paseo,
            Source::Thread(thread) => Self::Thread { thread },
            Source::Worker(run) => Self::Worker { run },
            Source::PullRequest(pr) => Self::PullRequest { pr },
        }
    }
}

pub(crate) fn json(history: &LiveHistory) -> io::Result<()> {
    super::json(&HistoryJson {
        events: EventJson::list(history),
        unreadable: history
            .stored
            .unreadable
            .iter()
            .map(|unreadable| UnreadableLineJson {
                line: unreadable.number,
                reason: unreadable.reason.to_string(),
            })
            .collect(),
        unreachable: history
            .unreachable
            .iter()
            .map(UnreachableJson::from)
            .collect(),
    })
}

pub(crate) fn text(history: &LiveHistory) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for EventJson { event, recorded } in EventJson::list(history) {
        let mark = match recorded {
            true => "",
            false => "  (not recorded yet)",
        };
        writeln!(out, "{}  {}{mark}", event.time, described(&event.kind))?;
    }
    Ok(())
}

pub(crate) fn described(kind: &Kind) -> String {
    match kind {
        Kind::StatusChanged(change) => {
            format!("status changed from {} to {}", change.from, change.to)
        }
        Kind::Imported(import) => format!("imported from {}", import.repository),
        Kind::Leased(Holder { thread }) => format!("leased to thread {thread}"),
        Kind::Released(Holder { thread }) => format!("lease of thread {thread} ended"),
        Kind::HandedOver(Transfer { from, to }) => {
            format!("handed over from thread {from} to thread {to}")
        }
        Kind::RunStarted(RunStart {
            run,
            run_kind,
            repository,
            host,
            continued,
        }) => {
            let started = format!("run {run} started, a {run_kind} in {repository} on {host}");
            match continued {
                Some(Continued { continues, because }) => {
                    format!("{started}; it continues {continues} because of `{because}`")
                }
                None => started,
            }
        }
        Kind::Reported(ChangeReported {
            run,
            outcome,
            met,
            total,
        }) => format!("run {run} reported: {outcome}, {met} of {total} criteria met"),
        Kind::Answered(ProbeAnswered { run, answer }) => format!("run {run} answered: {answer}"),
        Kind::RunEnded(RunEnd { run, outcome }) => format!("run {run} ended: {outcome}"),
        Kind::RequestOpened(requested) => {
            format!("run {} asks the user, {}", requested.run, asked(requested))
        }
        Kind::RequestClosed(requested) => format!(
            "run {} no longer asks the user, {}",
            requested.run,
            asked(requested)
        ),
        Kind::WorkerFailed(WorkerOf { run }) => format!("run {run}: its worker failed"),
        Kind::WorkerStopped(WorkerOf { run }) => format!("run {run}: its worker stopped"),
        Kind::PrOpened(Proposal { run, pr }) => format!("run {run}: {pr} was opened"),
        Kind::PrMerged(Proposal { run, pr }) => format!("run {run}: {pr} was merged"),
        Kind::PrClosed(Proposal { run, pr }) => {
            format!("run {run}: {pr} was closed without being merged")
        }
        Kind::CiPassed(CiResult {
            run,
            pr,
            commit,
            link,
        }) => format!("run {run}: CI passed for {commit} of {pr}, see {link}"),
        Kind::CiFailed(CiResult {
            run,
            pr,
            commit,
            link,
        }) => format!("run {run}: CI failed for {commit} of {pr}, see {link}"),
        Kind::Created | Kind::Unknown { .. } => kind.to_string(),
    }
}

fn asked(requested: &Requested) -> String {
    let Requested {
        request, ask, link, ..
    } = requested;
    match link {
        Some(link) => format!("{request}: {ask} ({link})"),
        None => format!("{request}: {ask}"),
    }
}
