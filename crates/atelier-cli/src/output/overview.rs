use std::io::{self, Write};

use atelier_core::domain::title::Title;
use atelier_core::domain::{agent, host, repository, run, ticket, workstream};
use atelier_core::studio::overview::{ActiveRun, Overview, Stage, Subject};
use jiff::Timestamp;
use serde::Serialize;

use crate::output::{self, UnreadableJson};

#[derive(Serialize)]
struct OverviewJson<'a> {
    workstreams: Vec<WorkstreamJson<'a>>,
    leases: Vec<LeaseJson<'a>>,
    runs: Vec<RunJson<'a>>,
    inbox_drafts: usize,
    unreadable: Vec<UnreadableJson<'a>>,
}

#[derive(Serialize)]
struct WorkstreamJson<'a> {
    id: &'a workstream::Id,
    #[serde(flatten)]
    fields: &'a workstream::Fields,
}

#[derive(Serialize)]
struct TicketJson<'a> {
    id: &'a ticket::Id,
    title: &'a Title,
}

#[derive(Serialize)]
struct LeaseJson<'a> {
    thread: &'a agent::Id,
    ticket: TicketJson<'a>,
    workstream: Option<&'a workstream::Id>,
}

#[derive(Serialize)]
struct RunJson<'a> {
    id: &'a run::Id,
    ticket: TicketJson<'a>,
    workstream: Option<&'a workstream::Id>,
    thread: Option<&'a agent::Id>,
    worker: Option<&'a agent::Id>,
    repository: &'a repository::Name,
    host: host::Name,
    dispatched_at: Timestamp,
    stage: Stage,
}

impl<'a> From<&'a Subject> for TicketJson<'a> {
    fn from(subject: &'a Subject) -> Self {
        Self {
            id: &subject.id,
            title: &subject.title,
        }
    }
}

impl<'a> From<&'a ActiveRun> for RunJson<'a> {
    fn from(active: &'a ActiveRun) -> Self {
        let ActiveRun {
            id,
            run,
            stage,
            thread,
            subject,
        } = active;
        Self {
            id,
            ticket: subject.into(),
            workstream: subject.home.workstream(),
            thread: thread.as_ref(),
            worker: run.worker.as_ref().map(|worker| &worker.agent),
            repository: &run.repository,
            host: run.host,
            dispatched_at: run.dispatched_at,
            stage: *stage,
        }
    }
}

pub(crate) fn json(overview: &Overview) -> io::Result<()> {
    output::json(&OverviewJson {
        workstreams: overview
            .workstreams
            .iter()
            .map(|workstream| WorkstreamJson {
                id: &workstream.id,
                fields: &workstream.fields,
            })
            .collect(),
        leases: overview
            .leases
            .iter()
            .map(|lease| LeaseJson {
                thread: &lease.thread,
                ticket: (&lease.subject).into(),
                workstream: lease.subject.home.workstream(),
            })
            .collect(),
        runs: overview.runs.iter().map(RunJson::from).collect(),
        inbox_drafts: overview.inbox_drafts,
        unreadable: UnreadableJson::list(&overview.unreadable),
    })
}

pub(crate) fn text(overview: &Overview) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "workstreams:")?;
    for workstream in &overview.workstreams {
        let fields = &workstream.fields;
        writeln!(
            out,
            "  {}  {:8}  {}",
            workstream.id, fields.status, fields.title
        )?;
    }
    writeln!(out, "leases:")?;
    for lease in &overview.leases {
        let Subject { id, title, .. } = &lease.subject;
        let home = home_of(&lease.subject);
        writeln!(out, "  {id}  {title}  ({home}, thread {})", lease.thread)?;
    }
    writeln!(out, "active runs:")?;
    for active in &overview.runs {
        let ActiveRun { id, run, stage, .. } = active;
        let worker = match &run.worker {
            Some(worker) => format!("worker {}", worker.agent),
            None => "no worker yet".to_owned(),
        };
        writeln!(
            out,
            "  {id}  {}  ({stage}, {} on {}, {worker})",
            active.subject.title, run.repository, run.host
        )?;
    }
    writeln!(out, "drafts in the inbox: {}", overview.inbox_drafts)
}

fn home_of(subject: &Subject) -> &str {
    let workstream = subject.home.workstream();
    workstream.map_or("inbox", workstream::Id::as_str)
}
