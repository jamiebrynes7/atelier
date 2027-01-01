use std::collections::BTreeSet;
use std::io::{self, Write};

use atelier_core::domain::{agent, ticket};
use atelier_core::studio::error::StudioError;
use atelier_core::studio::replacing::{Caveat, Condition, Replaced};
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct ReplacedJson<'a> {
    thread: &'a agent::Id,
    was: &'static str,
    replaced_by: &'a agent::Id,
    title: &'a str,
    tickets: &'a BTreeSet<ticket::Id>,
}

impl<'a> From<&'a Replaced> for ReplacedJson<'a> {
    fn from(replaced: &'a Replaced) -> Self {
        Self {
            thread: &replaced.previous,
            was: match replaced.condition {
                Condition::Archived => "archived",
                Condition::Deleted => "deleted",
                Condition::Live => "live",
            },
            replaced_by: &replaced.thread,
            title: &replaced.title,
            tickets: &replaced.tickets,
        }
    }
}

pub(crate) fn json(replaced: &Replaced) -> io::Result<()> {
    super::json(&ReplacedJson::from(replaced))
}

pub(crate) fn text(out: &mut impl Write, replaced: &Replaced) -> io::Result<()> {
    let Replaced {
        previous,
        thread,
        title,
        tickets,
        ..
    } = replaced;
    let was = match replaced.condition {
        Condition::Archived => ", which was archived",
        Condition::Deleted => ", which was deleted",
        Condition::Live => "",
    };
    write!(
        out,
        "thread {thread} \"{title}\" replaces thread {previous}{was}"
    )?;
    match tickets.is_empty() {
        true => writeln!(out, "; there was no ticket to take over"),
        false => writeln!(out, ", and took over {}", super::joined(tickets)),
    }
}

pub(crate) fn caveats(replaced: &Replaced) {
    for caveat in &replaced.caveats {
        match caveat {
            Caveat::HistoryLeftOut(error) => eprintln!(
                "atelier: left a ticket out when looking for the workstream of the thread: {error}"
            ),
            Caveat::TicketNotMoved(unreadable) => eprintln!(
                "atelier: a ticket of thread {} could not be handed over, because it can't be read: {unreadable}",
                replaced.previous
            ),
            Caveat::WorkerNotLabelled { run, reason } => eprintln!(
                "atelier: the worker of {run} could not be labelled with its new thread in Paseo: {reason}"
            ),
            Caveat::WorkersNotLabelled { ticket, reason } => eprintln!(
                "atelier: the workers of {ticket} could not be labelled with their new thread in Paseo: {reason}"
            ),
        }
    }
}

pub(crate) fn not_archived(thread: &agent::Id, reason: &StudioError) {
    eprintln!(
        "atelier: thread {thread} was replaced, but could not be archived, so archive it in Paseo: {reason}"
    );
}
