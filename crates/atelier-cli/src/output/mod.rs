pub(crate) mod finished;
pub(crate) mod history;
pub(crate) mod kind;
pub(crate) mod merging;
pub(crate) mod overview;
pub(crate) mod reconciling;
pub(crate) mod replacing;
pub(crate) mod run;
pub(crate) mod stopping;
pub(crate) mod studio;
pub(crate) mod wait;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use atelier_core::beans;
use atelier_core::checkout::{Refreshed, Root};
use atelier_core::domain::agent;
use atelier_core::domain::criteria::Criterion;
use atelier_core::domain::passage::Passage;
use atelier_core::domain::ticket::{self, Ticket};
use atelier_core::domain::workstream;
use atelier_core::domain::{criteria, kind as kinds, repository, worker};
use atelier_core::storage::error::Unreadable;
use atelier_core::storage::instructions::{self, Origin};
use atelier_core::storage::repository as repository_files;
use atelier_core::storage::workstream::Stored as StoredWorkstream;
use atelier_core::studio::Studio;
use atelier_core::studio::cleanup::Cleaning;
use atelier_core::studio::closing::MergedNotClosed;
use atelier_core::studio::coverage::Coverage;
use atelier_core::studio::error::StudioError;
use atelier_core::studio::import::Summary;
use atelier_core::studio::leases::{Lease, Leases, State};
use atelier_core::studio::outcomes::ShownTicket;
use atelier_core::studio::outside::Failure;
use atelier_core::studio::repositories::{Refresh, RefreshReport};
use atelier_core::studio::threads::{Caveats, Unlabelled};
use atelier_core::studio::tickets::{StoredTicket, TicketListing};
use atelier_core::studio::workstreams::WorkstreamListing;
use serde::Serialize;

pub(crate) struct Tickets<'a> {
    listing: &'a TicketListing,
    leases: Leases,
    merged_not_closed: MergedNotClosed,
}

impl<'a> Tickets<'a> {
    pub(crate) fn look_up(studio: &Studio, listing: &'a TicketListing) -> Self {
        let leases = Leases::of(&listing.tickets);
        let merged_not_closed = studio.merged_not_closed(listing, &leases);
        for Failure { source, reason } in &merged_not_closed.unchecked {
            eprintln!(
                "atelier: a ticket may be merged and not closed without being marked, because of {source}: {reason}"
            );
        }
        Self {
            listing,
            leases,
            merged_not_closed,
        }
    }

    fn is_merged_not_closed(&self, stored: &StoredTicket) -> bool {
        self.merged_not_closed.tickets.contains(&stored.ticket.id)
    }
}

#[derive(Serialize)]
struct TicketJson<'a> {
    id: &'a ticket::Id,
    #[serde(flatten)]
    fields: ticket::Fields,
    kind: Option<&'a kinds::Name>,
    lease: Option<LeaseJson<'a>>,
    workstream: Option<&'a workstream::Id>,
    open_blockers: &'a BTreeSet<ticket::Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    merged_not_closed: Option<bool>,
    path: &'a Path,
    #[serde(skip_serializing_if = "Option::is_none")]
    uncovered_criteria: Option<Vec<criteria::Id>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome: Option<&'a Passage>,
}

#[derive(Serialize)]
struct LeaseJson<'a> {
    thread: &'a agent::Id,
    state: &'static str,
}

#[derive(Serialize)]
struct NamedThreadJson<'a> {
    thread: &'a agent::Id,
    name: &'a str,
}

#[derive(Serialize)]
struct ListingJson<'a> {
    tickets: Vec<TicketJson<'a>>,
    unreadable: Vec<UnreadableJson<'a>>,
}

#[derive(Serialize)]
struct WorkstreamJson<'a> {
    id: &'a workstream::Id,
    #[serde(flatten)]
    fields: &'a workstream::Fields,
    path: &'a Path,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    open_tickets: Option<&'a [ticket::Id]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    awaits_confirmation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tickets: Option<Vec<TicketJson<'a>>>,
}

#[derive(Serialize)]
struct WorkstreamsJson<'a> {
    workstreams: Vec<WorkstreamJson<'a>>,
    unreadable: Vec<UnreadableJson<'a>>,
}

#[derive(Serialize)]
struct InstructionsJson<'a> {
    name: String,
    path: Option<PathBuf>,
    text: &'a str,
}

#[derive(Serialize)]
struct RepositoryJson<'a> {
    name: &'a repository::Name,
    #[serde(flatten)]
    settings: &'a repository::Settings,
    path: Option<PathBuf>,
    folder: &'a Path,
}

#[derive(Serialize)]
struct ResolvedRepositoryJson<'a> {
    name: &'a repository::Name,
    remote: &'a repository::Remote,
    path: Option<&'a Path>,
    base_branch: &'a repository::Branch,
    merge_policy: repository::MergePolicy,
    merge_method: repository::MergeMethod,
    worker: &'a worker::Settings,
    folder: &'a Path,
}

#[derive(Serialize)]
struct RepositoriesJson<'a> {
    repositories: Vec<RepositoryJson<'a>>,
    unreadable: Vec<UnreadableJson<'a>>,
}

#[derive(Serialize)]
struct RefreshReportJson<'a> {
    repositories: Vec<RefreshJson<'a>>,
    unreadable: Vec<UnreadableJson<'a>>,
}

#[derive(Serialize)]
struct RefreshJson<'a> {
    name: &'a repository::Name,
    outcome: &'static str,
    reason: Option<String>,
}

#[derive(Serialize)]
struct ImportJson<'a> {
    already_imported: usize,
    workstreams: Vec<MappedJson<beans::Status, workstream::Status>>,
    tickets: Vec<MappedJson<beans::Status, ticket::Status>>,
    priorities: Vec<MappedJson<beans::Priority, ticket::Priority>>,
    labels: &'a BTreeMap<ticket::Label, usize>,
    in_workstreams: usize,
    in_inbox: usize,
    criteria_moved: usize,
    criteria_left: &'a [beans::Id],
    notes: Vec<NoteJson<'a>>,
}

#[derive(Serialize)]
struct MappedJson<F, T> {
    from: F,
    to: T,
    count: usize,
}

#[derive(Serialize)]
struct NoteJson<'a> {
    id: &'a beans::Id,
    note: String,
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

impl<'a> TicketJson<'a> {
    fn list(tickets: &'a Tickets<'a>) -> Vec<Self> {
        let listed = |stored| Self {
            merged_not_closed: Some(tickets.is_merged_not_closed(stored)),
            ..Self::summary(stored, &tickets.leases)
        };
        tickets.listing.tickets.iter().map(listed).collect()
    }

    fn summary(stored: &'a StoredTicket, leases: &'a Leases) -> Self {
        Self {
            id: &stored.ticket.id,
            fields: ticket::Fields {
                kind: None,
                lease: None,
                ..stored.ticket.fields.clone()
            },
            kind: stored.ticket.fields.kind.as_ref(),
            lease: leases.on(&stored.ticket).map(LeaseJson::from),
            workstream: stored.ticket.home.workstream(),
            open_blockers: &stored.open_blockers,
            merged_not_closed: None,
            path: &stored.path,
            uncovered_criteria: None,
            body: None,
            outcome: None,
        }
    }

    fn full(stored: &'a StoredTicket, leases: &'a Leases) -> Self {
        Self {
            body: Some(&stored.ticket.body),
            ..Self::summary(stored, leases)
        }
    }

    fn with_coverage(
        stored: &'a StoredTicket,
        coverage: &Result<Option<Coverage>, StudioError>,
        leases: &'a Leases,
    ) -> Self {
        let coverage = coverage.as_ref().ok().and_then(Option::as_ref);
        let ids = |coverage: &Coverage| coverage.uncovered.iter().map(|item| item.id).collect();
        Self {
            uncovered_criteria: coverage.map(ids),
            ..Self::full(stored, leases)
        }
    }
}

impl<'a> From<Lease<'a>> for LeaseJson<'a> {
    fn from(lease: Lease<'a>) -> Self {
        Self {
            thread: lease.thread,
            state: match lease.state {
                State::Held => "held",
                State::Dropped => "dropped",
                State::Unknown(_) => "unknown",
            },
        }
    }
}

impl<'a> WorkstreamJson<'a> {
    fn full(stored: &'a StoredWorkstream) -> Self {
        Self {
            id: &stored.workstream.id,
            fields: &stored.workstream.fields,
            path: &stored.path,
            body: Some(&stored.workstream.body),
            open_tickets: None,
            awaits_confirmation: None,
            tickets: None,
        }
    }
}

impl<'a> UnreadableJson<'a> {
    fn list(unreadable: &'a [Unreadable]) -> Vec<Self> {
        unreadable
            .iter()
            .map(|unreadable| Self {
                path: &unreadable.path,
                reason: unreadable.reason.to_string(),
            })
            .collect()
    }
}

pub(crate) fn unreachable(failures: &[Failure]) {
    for Failure { source, reason } in failures {
        eprintln!("atelier: newer events may be missing, from {source}: {reason}");
    }
}

pub(crate) fn unfinished(cleaning: &Cleaning) {
    skipped(&cleaning.unreadable);
    if let Some(error) = &cleaning.failure {
        eprintln!("atelier: could not archive the workspaces of the ticket: {error}");
    }
}

pub(crate) fn uncovered(coverage: &Result<Option<Coverage>, StudioError>) -> &[Criterion] {
    match coverage {
        Ok(Some(coverage)) => &coverage.uncovered,
        Ok(None) | Err(_) => &[],
    }
}

pub(crate) fn coverage_caveats(coverage: &Result<Option<Coverage>, StudioError>) {
    match coverage {
        Ok(Some(Coverage { unreadable, .. })) => {
            for unreadable in unreadable {
                eprintln!("atelier: what a run says of the criteria is left out: {unreadable}");
            }
        }
        Ok(None) => {}
        Err(reason) => {
            eprintln!("atelier: could not tell which criteria are covered: {reason}");
        }
    }
}

pub(crate) fn caveats(caveats: &Caveats) {
    for error in &caveats.left_out {
        eprintln!(
            "atelier: left a ticket out when looking for the workstream of the thread: {error}"
        );
    }
    if let Some(unlabelled) = &caveats.unlabelled {
        let Unlabelled { thread, reason } = unlabelled;
        let advice = match unlabelled.is_lasting() {
            true => "",
            false => {
                "; the next `atelier ticket claim` of the thread tries again, also for a ticket that it holds"
            }
        };
        eprintln!(
            "atelier: not every label of thread {thread} could be set in Paseo: {reason}{advice}"
        );
    }
}

pub(crate) fn naming_reminder() {
    eprintln!(
        "atelier: this is the first lease of this thread, so name it after its work with `atelier thread name \"<name>\"`, in at most {} characters; if the user already chose a name, leave it alone",
        agent::Name::LONGEST
    );
}

pub(crate) fn kind_reminder(ticket: &Ticket) {
    if let Some(kind) = &ticket.fields.kind {
        eprintln!(
            "atelier: {} is of the kind `{kind}`; `atelier kind show {kind}` says what it needs before it is ready",
            ticket.id
        );
    }
}

pub(crate) fn skipped(unreadable: &[Unreadable]) {
    for unreadable in unreadable {
        eprintln!("atelier: skipped {unreadable}");
    }
}

pub(crate) fn committed_json(committed: &[PathBuf]) -> io::Result<()> {
    json(&CommittedJson { committed })
}

pub(crate) fn instructions_json(text: &instructions::Text) -> io::Result<()> {
    json(&InstructionsJson {
        name: text.name.to_string(),
        path: match text.origin {
            Origin::File => Some(text.own_path()),
            Origin::BuiltIn | Origin::BuiltInForEmptyFile => None,
        },
        text: &text.content,
    })
}

pub(crate) fn instructions_text(text: &instructions::Text) -> io::Result<()> {
    let path = text.own_path();
    let path = path.display();
    match text.origin {
        Origin::File => eprintln!("atelier: from {path}"),
        Origin::BuiltIn => eprintln!("atelier: built in; to change it, save it as {path}"),
        Origin::BuiltInForEmptyFile => {
            eprintln!("atelier: built in; {path} is empty, which a run refuses");
        }
    }
    let mut out = io::stdout().lock();
    out.write_all(text.content.as_bytes())?;
    out.flush()
}

pub(crate) fn named_thread_json(thread: &agent::Id, name: &agent::Name) -> io::Result<()> {
    json(&NamedThreadJson {
        thread,
        name: name.as_ref(),
    })
}

pub(crate) fn line(text: &str) -> io::Result<()> {
    writeln!(io::stdout(), "{text}")
}

pub(crate) fn ticket_json(stored: &StoredTicket, leases: &Leases) -> io::Result<()> {
    json(&TicketJson::full(stored, leases))
}

pub(crate) fn shown_ticket_json(shown: &ShownTicket, leases: &Leases) -> io::Result<()> {
    json(&TicketJson {
        outcome: shown.outcome.as_ref(),
        ..TicketJson::with_coverage(&shown.stored, &shown.coverage, leases)
    })
}

pub(crate) fn listing_json(tickets: &Tickets<'_>) -> io::Result<()> {
    json(&ListingJson {
        tickets: TicketJson::list(tickets),
        unreadable: UnreadableJson::list(&tickets.listing.unreadable),
    })
}

pub(crate) fn workstream_json(stored: &StoredWorkstream) -> io::Result<()> {
    json(&WorkstreamJson::full(stored))
}

pub(crate) fn workstream_with_tickets_json(
    stored: &StoredWorkstream,
    tickets: &Tickets<'_>,
) -> io::Result<()> {
    json(&WorkstreamJson {
        tickets: Some(TicketJson::list(tickets)),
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
                awaits_confirmation: Some(listed.awaits_confirmation),
                ..WorkstreamJson::full(&listed.stored)
            })
            .collect(),
        unreadable: UnreadableJson::list(&listing.unreadable),
    })
}

pub(crate) fn workstream_with_tickets_text(
    stored: &StoredWorkstream,
    tickets: &Tickets<'_>,
) -> io::Result<()> {
    let fields = &stored.workstream.fields;
    line(&format!("{}  {}", stored.workstream.id, fields.title))?;
    line(&format!("status:  {}", fields.status))?;
    line(&format!("created: {}", fields.created_at))?;
    line(&format!("file:    {}", stored.path.display()))?;
    match stored.workstream.body.trim() {
        "" => {}
        body => line(&format!("\n{body}"))?,
    }
    if tickets.listing.tickets.is_empty() {
        return Ok(());
    }
    line("")?;
    listing_text(tickets)
}

pub(crate) fn workstreams_text(listing: &WorkstreamListing) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let id_width = listing
        .workstreams
        .iter()
        .map(|listed| listed.stored.workstream.id.to_string().len())
        .max()
        .unwrap_or_default();
    for listed in &listing.workstreams {
        let fields = &listed.stored.workstream.fields;
        let waiting = match listed.awaits_confirmation {
            true => "  (waiting for the user to confirm it)",
            false => "",
        };
        writeln!(
            out,
            "{:id_width$}  {:8}  {:3} open  {}{waiting}",
            listed.stored.workstream.id,
            fields.status,
            listed.open_tickets.len(),
            fields.title
        )?;
    }
    Ok(())
}

pub(crate) fn ticket_text(shown: &ShownTicket, leases: &Leases) -> io::Result<()> {
    let ShownTicket {
        stored,
        outcome,
        coverage,
    } = shown;
    let fields = &stored.ticket.fields;
    let mut out = io::stdout().lock();
    writeln!(out, "{}  {}", stored.ticket.id, fields.title)?;
    writeln!(out, "kind:         {}", kind_label(fields))?;
    writeln!(out, "status:       {}", fields.status)?;
    if let Some(Lease { thread, state }) = leases.on(&stored.ticket) {
        let lease = match state {
            State::Held => format!("in progress, held by thread {thread}"),
            State::Dropped => format!("dropped, was held by thread {thread}"),
            State::Unknown(reason) => {
                format!("held by thread {thread}, but Paseo could not be asked: {reason}")
            }
        };
        writeln!(out, "lease:        {lease}")?;
    }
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
    if let Some(workstream) = stored.ticket.home.workstream() {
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
    let uncovered = uncovered(coverage);
    if !uncovered.is_empty() {
        let ids = uncovered.iter().map(|criterion| criterion.id);
        writeln!(out, "not covered: {}", joined(ids))?;
    }
    match stored.ticket.body.trim() {
        "" => {}
        body => writeln!(out, "\n{body}")?,
    }
    match outcome {
        Some(outcome) => writeln!(out, "\noutcome:\n\n{outcome}"),
        None => Ok(()),
    }
}

pub(crate) fn listing_text(tickets: &Tickets<'_>) -> io::Result<()> {
    let listing = tickets.listing;
    let mut out = io::stdout().lock();
    let id_width = listing
        .tickets
        .iter()
        .map(|stored| stored.ticket.id.to_string().len())
        .max()
        .unwrap_or_default();
    let kind_width = listing
        .tickets
        .iter()
        .map(|stored| kind_label(&stored.ticket.fields).len())
        .max()
        .unwrap_or_default();
    for stored in &listing.tickets {
        let fields = &stored.ticket.fields;
        let blocked = match stored.open_blockers.is_empty() {
            true => String::new(),
            false => format!("  (blocked by {})", joined(&stored.open_blockers)),
        };
        let lease = tickets.leases.on(&stored.ticket);
        let note = match lease.map(|lease| lease.state) {
            _ if tickets.is_merged_not_closed(stored) => "  (merged, not closed)",
            None => "",
            Some(State::Held) => "  (in progress)",
            Some(State::Dropped) => "  (lease dropped)",
            Some(State::Unknown(_)) => "  (leased; Paseo could not be asked)",
        };
        writeln!(
            out,
            "{:id_width$}  {:6}  {:8}  {:kind_width$}  {}{note}{blocked}",
            stored.ticket.id,
            fields.priority,
            fields.status,
            kind_label(fields),
            fields.title
        )?;
    }
    Ok(())
}

fn kind_label(fields: &ticket::Fields) -> &str {
    fields.kind.as_ref().map_or("no kind", kinds::Name::as_str)
}

pub(crate) fn repository_json(
    stored: &repository_files::Stored,
    place: Option<&Path>,
    worker: &worker::Settings,
) -> io::Result<()> {
    let settings = &stored.repository.settings;
    json(&ResolvedRepositoryJson {
        name: &stored.repository.name,
        remote: &settings.remote,
        path: place,
        base_branch: &settings.base_branch,
        merge_policy: settings.merge_policy,
        merge_method: settings.merge_method,
        worker,
        folder: &stored.folder,
    })
}

pub(crate) fn repositories_json(
    listing: &repository_files::Listing,
    root: Option<&Root>,
) -> io::Result<()> {
    json(&RepositoriesJson {
        repositories: listing
            .repositories
            .iter()
            .map(|stored| RepositoryJson {
                name: &stored.repository.name,
                settings: &stored.repository.settings,
                path: root.map(|root| root.place_of(&stored.repository.settings.remote)),
                folder: &stored.folder,
            })
            .collect(),
        unreadable: UnreadableJson::list(&listing.unreadable),
    })
}

pub(crate) fn repository_text(
    stored: &repository_files::Stored,
    place: Option<&Path>,
    worker: &worker::Settings,
) -> io::Result<()> {
    let settings = &stored.repository.settings;
    let mut out = io::stdout().lock();
    writeln!(out, "{}", stored.repository.name)?;
    writeln!(out, "remote:          {}", settings.remote)?;
    if let Some(place) = place {
        writeln!(out, "path:            {}", place.display())?;
    }
    writeln!(out, "base branch:     {}", settings.base_branch)?;
    writeln!(out, "merge policy:    {}", settings.merge_policy)?;
    writeln!(out, "merge method:    {}", settings.merge_method)?;
    writeln!(out, "provider:        {}", or_not_set(&worker.provider))?;
    writeln!(out, "model:           {}", or_not_set(&worker.model))?;
    let mode = or_not_set(&worker.permission_mode);
    writeln!(out, "permission mode: {mode}")?;
    writeln!(out, "folder:          {}", stored.folder.display())
}

fn or_not_set<T: ToString>(value: &Option<T>) -> String {
    value
        .as_ref()
        .map_or_else(|| "not set".to_owned(), ToString::to_string)
}

pub(crate) fn repositories_text(
    listing: &repository_files::Listing,
    root: Option<&Root>,
) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for stored in &listing.repositories {
        let repository = &stored.repository;
        match root.map(|root| root.place_of(&repository.settings.remote)) {
            Some(place) => writeln!(out, "{}  {}", repository.name, place.display())?,
            None => writeln!(out, "{}", repository.name)?,
        }
    }
    Ok(())
}

pub(crate) fn refresh_json(report: &RefreshReport) -> io::Result<()> {
    json(&RefreshReportJson {
        repositories: report
            .refreshes
            .iter()
            .map(|refresh| RefreshJson {
                name: &refresh.name,
                outcome: match refresh.outcome {
                    Ok(Refreshed::Updated) => "updated",
                    Ok(Refreshed::AlreadyCurrent) => "current",
                    Err(_) => "refused",
                },
                reason: refresh.outcome.as_ref().err().map(ToString::to_string),
            })
            .collect(),
        unreadable: UnreadableJson::list(&report.unreadable),
    })
}

pub(crate) fn refresh_text(report: &RefreshReport) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for Refresh { name, outcome } in &report.refreshes {
        match outcome {
            Ok(Refreshed::Updated) => writeln!(out, "{name}: updated")?,
            Ok(Refreshed::AlreadyCurrent) => writeln!(out, "{name}: already up to date")?,
            Err(reason) => writeln!(out, "{name}: not refreshed, {reason}")?,
        }
    }
    Ok(())
}

pub(crate) fn import_json(summary: &Summary) -> io::Result<()> {
    json(&ImportJson {
        already_imported: summary.already_imported,
        workstreams: mapped::<_, workstream::Status>(&summary.workstreams),
        tickets: mapped::<_, ticket::Status>(&summary.tickets),
        priorities: mapped::<_, ticket::Priority>(&summary.priorities),
        labels: &summary.labels,
        in_workstreams: summary.in_workstreams,
        in_inbox: summary.in_inbox,
        criteria_moved: summary.criteria_moved,
        criteria_left: &summary.criteria_left,
        notes: summary
            .notes
            .iter()
            .map(|(id, note)| NoteJson {
                id,
                note: note.to_string(),
            })
            .collect(),
    })
}

fn mapped<F: Copy, T: From<F>>(counts: &BTreeMap<F, usize>) -> Vec<MappedJson<F, T>> {
    let mapped = |(&from, &count): (&F, &usize)| MappedJson {
        from,
        to: from.into(),
        count,
    };
    counts.iter().map(mapped).collect()
}

pub(crate) fn import_text(summary: &Summary) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "epics to workstreams:")?;
    for (&from, count) in &summary.workstreams {
        writeln!(
            out,
            "  {from} to {}: {count}",
            workstream::Status::from(from)
        )?;
    }
    writeln!(out, "other beans to tickets:")?;
    for (&from, count) in &summary.tickets {
        writeln!(out, "  {from} to {}: {count}", ticket::Status::from(from))?;
    }
    writeln!(out, "  in workstreams: {}", summary.in_workstreams)?;
    writeln!(out, "  in the inbox: {}", summary.in_inbox)?;
    writeln!(out, "ticket priorities:")?;
    for (&from, count) in &summary.priorities {
        writeln!(out, "  {from} to {}: {count}", ticket::Priority::from(from))?;
    }
    writeln!(out, "ticket labels:")?;
    for (label, count) in &summary.labels {
        writeln!(out, "  {label}: {count}")?;
    }
    writeln!(
        out,
        "tickets whose criteria moved out of the body: {}",
        summary.criteria_moved
    )?;
    if !summary.criteria_left.is_empty() {
        writeln!(out, "criteria left in the body, not only open checkboxes:")?;
    }
    for id in &summary.criteria_left {
        writeln!(out, "  {id}")?;
    }
    if !summary.notes.is_empty() {
        writeln!(out, "noted in the body:")?;
    }
    for (id, note) in &summary.notes {
        writeln!(out, "  {id}: {note}")?;
    }
    writeln!(out, "already imported: {}", summary.already_imported)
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
