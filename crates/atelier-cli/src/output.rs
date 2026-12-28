use std::io::{self, Write};
use std::path::Path;

use atelier_core::studio::history::StoredHistory;
use atelier_core::studio::tickets::{StoredTicket, TicketListing};
use atelier_core::ticket::fields::TicketFields;
use atelier_core::ticket::history::Event;
use serde::Serialize;

#[derive(Serialize)]
struct TicketJson<'a> {
    #[serde(flatten)]
    fields: &'a TicketFields,
    path: &'a Path,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<&'a str>,
}

#[derive(Serialize)]
struct ListingJson<'a> {
    tickets: Vec<TicketJson<'a>>,
    unreadable: Vec<UnreadableJson<'a>>,
}

#[derive(Serialize)]
struct UnreadableJson<'a> {
    path: &'a Path,
    reason: String,
}

#[derive(Serialize)]
struct HistoryJson<'a> {
    events: &'a [Event],
    unreadable: Vec<UnreadableLineJson>,
}

#[derive(Serialize)]
struct UnreadableLineJson {
    line: usize,
    reason: String,
}

impl<'a> TicketJson<'a> {
    fn summary(stored: &'a StoredTicket) -> Self {
        Self {
            fields: &stored.ticket.fields,
            path: &stored.path,
            body: None,
        }
    }

    fn full(stored: &'a StoredTicket) -> Self {
        Self {
            body: Some(&stored.ticket.body),
            ..Self::summary(stored)
        }
    }
}

pub(crate) fn line(text: &str) -> io::Result<()> {
    writeln!(io::stdout(), "{text}")
}

pub(crate) fn ticket_json(stored: &StoredTicket) -> io::Result<()> {
    json(&TicketJson::full(stored))
}

pub(crate) fn listing_json(listing: &TicketListing) -> io::Result<()> {
    json(&ListingJson {
        tickets: listing.tickets.iter().map(TicketJson::summary).collect(),
        unreadable: listing
            .unreadable
            .iter()
            .map(|unreadable| UnreadableJson {
                path: &unreadable.path,
                reason: unreadable.reason.to_string(),
            })
            .collect(),
    })
}

pub(crate) fn ticket_text(stored: &StoredTicket) -> io::Result<()> {
    let fields = &stored.ticket.fields;
    let mut out = io::stdout().lock();
    writeln!(out, "{}  {}", fields.id, fields.title)?;
    writeln!(out, "status:       {}", fields.status)?;
    writeln!(out, "priority:     {}", fields.priority)?;
    if !fields.labels.is_empty() {
        writeln!(out, "labels:       {}", joined(&fields.labels))?;
    }
    if !fields.repositories.is_empty() {
        writeln!(out, "repositories: {}", joined(&fields.repositories))?;
    }
    writeln!(out, "created:      {}", fields.created_at)?;
    writeln!(out, "file:         {}", stored.path.display())?;
    match stored.ticket.body.trim() {
        "" => Ok(()),
        body => writeln!(out, "\n{body}"),
    }
}

pub(crate) fn listing_text(listing: &TicketListing) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let id_width = listing
        .tickets
        .iter()
        .map(|stored| stored.ticket.fields.id.to_string().len())
        .max()
        .unwrap_or_default();
    for stored in &listing.tickets {
        let fields = &stored.ticket.fields;
        writeln!(
            out,
            "{:id_width$}  {:6}  {:8}  {}",
            fields.id, fields.priority, fields.status, fields.title
        )?;
    }
    Ok(())
}

pub(crate) fn history_json(stored: &StoredHistory) -> io::Result<()> {
    json(&HistoryJson {
        events: stored.history.events(),
        unreadable: stored
            .history
            .unreadable()
            .iter()
            .map(|unreadable| UnreadableLineJson {
                line: unreadable.number,
                reason: unreadable.reason.to_string(),
            })
            .collect(),
    })
}

pub(crate) fn history_text(stored: &StoredHistory) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for event in stored.history.events() {
        writeln!(out, "{}  {}", event.time, event.kind)?;
    }
    Ok(())
}

fn json(value: &impl Serialize) -> io::Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, value)?;
    writeln!(out)
}

fn joined<T: ToString>(items: impl IntoIterator<Item = T>) -> String {
    items
        .into_iter()
        .map(|item| item.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}
