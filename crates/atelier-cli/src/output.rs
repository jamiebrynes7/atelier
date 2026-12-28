use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use atelier_core::studio::error::UnreadableDocument;
use atelier_core::studio::history::StoredHistory;
use atelier_core::studio::tickets::{StoredTicket, TicketListing};
use atelier_core::studio::workstreams::{StoredWorkstream, WorkstreamListing};
use atelier_core::ticket::fields::TicketFields;
use atelier_core::ticket::history::{Event, EventKind};
use atelier_core::ticket::id::TicketId;
use atelier_core::workstream::WorkstreamFields;
use atelier_core::workstream::id::WorkstreamId;
use serde::Serialize;

#[derive(Serialize)]
struct TicketJson<'a> {
    #[serde(flatten)]
    fields: &'a TicketFields,
    workstream: Option<&'a WorkstreamId>,
    open_blockers: &'a BTreeSet<TicketId>,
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
struct WorkstreamJson<'a> {
    #[serde(flatten)]
    fields: &'a WorkstreamFields,
    path: &'a Path,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    open_tickets: Option<&'a [TicketId]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tickets: Option<Vec<TicketJson<'a>>>,
}

#[derive(Serialize)]
struct WorkstreamsJson<'a> {
    workstreams: Vec<WorkstreamJson<'a>>,
    unreadable: Vec<UnreadableJson<'a>>,
}

#[derive(Serialize)]
struct CommittedJson<'a> {
    committed: &'a [PathBuf],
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
            workstream: stored.workstream.as_ref(),
            open_blockers: &stored.open_blockers,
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

impl<'a> WorkstreamJson<'a> {
    fn full(stored: &'a StoredWorkstream) -> Self {
        Self {
            fields: &stored.workstream.fields,
            path: &stored.path,
            body: Some(&stored.workstream.body),
            open_tickets: None,
            tickets: None,
        }
    }
}

impl<'a> UnreadableJson<'a> {
    fn list(unreadable: &'a [UnreadableDocument]) -> Vec<Self> {
        unreadable
            .iter()
            .map(|unreadable| Self {
                path: &unreadable.path,
                reason: unreadable.reason.to_string(),
            })
            .collect()
    }
}

pub(crate) fn skipped(unreadable: &[UnreadableDocument]) {
    for unreadable in unreadable {
        eprintln!("atelier: skipped {unreadable}");
    }
}

pub(crate) fn committed_json(committed: &[PathBuf]) -> io::Result<()> {
    json(&CommittedJson { committed })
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
        unreadable: UnreadableJson::list(&listing.unreadable),
    })
}

pub(crate) fn workstream_json(stored: &StoredWorkstream) -> io::Result<()> {
    json(&WorkstreamJson::full(stored))
}

pub(crate) fn workstream_with_tickets_json(
    stored: &StoredWorkstream,
    listing: &TicketListing,
) -> io::Result<()> {
    json(&WorkstreamJson {
        tickets: Some(listing.tickets.iter().map(TicketJson::summary).collect()),
        ..WorkstreamJson::full(stored)
    })
}

pub(crate) fn workstreams_json(listing: &WorkstreamListing) -> io::Result<()> {
    json(&WorkstreamsJson {
        workstreams: listing
            .workstreams
            .iter()
            .map(|listed| WorkstreamJson {
                body: None,
                open_tickets: Some(&listed.open_tickets),
                ..WorkstreamJson::full(&listed.stored)
            })
            .collect(),
        unreadable: UnreadableJson::list(&listing.unreadable),
    })
}

pub(crate) fn workstream_with_tickets_text(
    stored: &StoredWorkstream,
    listing: &TicketListing,
) -> io::Result<()> {
    let fields = &stored.workstream.fields;
    line(&format!("{}  {}", fields.id, fields.title))?;
    line(&format!("status:  {}", fields.status))?;
    line(&format!("created: {}", fields.created_at))?;
    line(&format!("file:    {}", stored.path.display()))?;
    match stored.workstream.body.trim() {
        "" => {}
        body => line(&format!("\n{body}"))?,
    }
    if listing.tickets.is_empty() {
        return Ok(());
    }
    line("")?;
    listing_text(listing)
}

pub(crate) fn workstreams_text(listing: &WorkstreamListing) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let id_width = listing
        .workstreams
        .iter()
        .map(|listed| listed.stored.workstream.fields.id.to_string().len())
        .max()
        .unwrap_or_default();
    for listed in &listing.workstreams {
        let fields = &listed.stored.workstream.fields;
        writeln!(
            out,
            "{:id_width$}  {:8}  {:3} open  {}",
            fields.id,
            fields.status,
            listed.open_tickets.len(),
            fields.title
        )?;
    }
    Ok(())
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
    if let Some(review) = fields.review {
        writeln!(out, "review:       {review}")?;
    }
    if let Some(workstream) = &stored.workstream {
        writeln!(out, "workstream:   {workstream}")?;
    }
    if !stored.open_blockers.is_empty() {
        writeln!(out, "blocked by:   {}", joined(&stored.open_blockers))?;
    }
    writeln!(out, "created:      {}", fields.created_at)?;
    writeln!(out, "file:         {}", stored.path.display())?;
    if !fields.criteria.items().is_empty() {
        writeln!(out, "\ncriteria:")?;
    }
    for criterion in fields.criteria.items() {
        writeln!(out, "  {}  {}", criterion.id, criterion.text)?;
    }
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
        let blocked = match stored.open_blockers.is_empty() {
            true => String::new(),
            false => format!("  (blocked by {})", joined(&stored.open_blockers)),
        };
        writeln!(
            out,
            "{:id_width$}  {:6}  {:8}  {}{blocked}",
            fields.id, fields.priority, fields.status, fields.title
        )?;
    }
    Ok(())
}

pub(crate) fn history_json(stored: &StoredHistory) -> io::Result<()> {
    json(&HistoryJson {
        events: &stored.history.events,
        unreadable: stored
            .history
            .unreadable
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
    for event in &stored.history.events {
        match &event.kind {
            EventKind::StatusChanged(change) => writeln!(
                out,
                "{}  status changed from {} to {}",
                event.time, change.from, change.to
            )?,
            kind @ (EventKind::Created | EventKind::Unknown { .. }) => {
                writeln!(out, "{}  {kind}", event.time)?;
            }
        }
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
