use std::io::{self, Write};

use atelier_core::domain::ticket::{self, Status};
use atelier_core::domain::title::Title;
use atelier_core::studio::finished::{Finished, FinishedTicket};
use jiff::Timestamp;
use serde::Serialize;

use crate::output::{self, UnreadableJson};

#[derive(Serialize)]
struct FinishedJson<'a> {
    tickets: Vec<TicketJson<'a>>,
    unreadable: Vec<UnreadableJson<'a>>,
}

#[derive(Serialize)]
struct TicketJson<'a> {
    id: &'a ticket::Id,
    title: &'a Title,
    status: Status,
    closed_at: Timestamp,
}

impl<'a> From<&'a FinishedTicket> for TicketJson<'a> {
    fn from(ticket: &'a FinishedTicket) -> Self {
        let FinishedTicket {
            id,
            title,
            status,
            closed_at,
        } = ticket;
        Self {
            id,
            title,
            status: *status,
            closed_at: *closed_at,
        }
    }
}

pub(crate) fn json(finished: &Finished) -> io::Result<()> {
    output::json(&FinishedJson {
        tickets: finished.tickets.iter().map(TicketJson::from).collect(),
        unreadable: UnreadableJson::list(&finished.unreadable),
    })
}

pub(crate) fn text(out: &mut impl Write, finished: &Finished) -> io::Result<()> {
    for ticket in &finished.tickets {
        let FinishedTicket {
            id,
            title,
            status,
            closed_at,
        } = ticket;
        writeln!(out, "{closed_at}  {id}  {status:8}  {title}")?;
    }
    Ok(())
}
