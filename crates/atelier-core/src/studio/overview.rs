use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};

use serde::Serialize;

use crate::domain::run::{self, Run};
use crate::domain::ticket::{self, Home, Status, Ticket};
use crate::domain::title::Title;
use crate::domain::{agent, workstream};
use crate::storage::error::{Readable, Unreadable};
use crate::storage::place::Scope;
use crate::storage::run::Entry;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::runs::succession::last_in_line;

#[derive(Debug, Default)]
pub struct Overview {
    pub workstreams: Vec<workstream::Workstream>,
    pub leases: Vec<Lease>,
    pub runs: Vec<ActiveRun>,
    pub inbox_drafts: usize,
    pub unreadable: Vec<Unreadable>,
}

#[derive(Debug)]
pub struct Lease {
    pub thread: agent::Id,
    pub subject: Subject,
}

#[derive(Debug)]
pub struct ActiveRun {
    pub id: run::Id,
    pub run: Run,
    pub stage: Stage,
    pub thread: Option<agent::Id>,
    pub subject: Subject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Working,
    Reported,
    Accepted,
}

impl Stage {
    fn of(ticket: &Ticket, has_report: bool) -> Self {
        match ticket.fields.status {
            Status::Accepted => Self::Accepted,
            _ if has_report => Self::Reported,
            _ => Self::Working,
        }
    }
}

impl Display for Stage {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Working => "working",
            Self::Reported => "reported",
            Self::Accepted => "accepted",
        })
    }
}

#[derive(Debug, Clone)]
pub struct Subject {
    pub id: ticket::Id,
    pub title: Title,
    pub home: Home,
}

impl Subject {
    fn of(ticket: &Ticket) -> Self {
        Self {
            id: ticket.id.clone(),
            title: ticket.fields.title.clone(),
            home: ticket.home.clone(),
        }
    }
}

impl Overview {
    fn add(&mut self, ticket: &Ticket, entries: Vec<Entry>) {
        let subject = Subject::of(ticket);
        if ticket.is_inbox_draft() {
            self.inbox_drafts += 1;
        }
        let mut runs = Vec::new();
        let mut reported = BTreeSet::new();
        for Entry {
            id,
            run,
            has_report,
            ..
        } in entries
        {
            if has_report {
                reported.insert(id.clone());
            }
            match run {
                Ok(run) => runs.push((id, run)),
                Err(unreadable) => self.unreadable.push(unreadable),
            }
        }
        let active = last_in_line(runs.iter().map(|(id, run)| (id, run)));
        self.runs.extend(active.map(|(id, run)| ActiveRun {
            id: id.clone(),
            run: run.clone(),
            stage: Stage::of(ticket, reported.contains(id)),
            thread: ticket.fields.lease.clone(),
            subject: subject.clone(),
        }));
        if let Some(thread) = ticket.fields.lease.clone() {
            self.leases.push(Lease { thread, subject });
        }
    }

    fn sort(&mut self) {
        self.unreadable.sort_by(|a, b| a.path.cmp(&b.path));
        self.unreadable.dedup_by(|a, b| a.path == b.path);
        self.workstreams
            .sort_by(|a, b| (a.fields.created_at, &a.id).cmp(&(b.fields.created_at, &b.id)));
        self.runs
            .sort_by(|a, b| (a.run.dispatched_at, &a.id).cmp(&(b.run.dispatched_at, &b.id)));
    }
}

impl Studio {
    pub fn overview(&self) -> Result<Overview, StudioError> {
        let Readable {
            listing: workstreams,
            hidden,
        } = self.storage.readable_workstreams(Scope::Everywhere)?;
        let Readable {
            listing: mut tickets,
            hidden: hidden_tickets,
        } = self.storage.readable_tickets(Scope::Open)?;
        tickets.tickets.sort_by(|a, b| {
            let (a, b) = (&a.ticket, &b.ticket);
            (a.fields.created_at, &a.id).cmp(&(b.fields.created_at, &b.id))
        });
        let damaged = tickets.damaged.into_iter().map(|damaged| damaged.reason);
        let mut overview = Overview {
            workstreams: workstreams
                .workstreams
                .into_iter()
                .map(|stored| stored.workstream)
                .collect(),
            unreadable: [hidden, workstreams.unreadable, hidden_tickets]
                .into_iter()
                .flatten()
                .chain(damaged)
                .collect(),
            ..Overview::default()
        };
        for stored in &tickets.tickets {
            let runs = match self.storage.runs_in(&stored.ticket.id, stored.folder()) {
                Ok(runs) => runs,
                Err(error) => {
                    overview.unreadable.push(error.into_unreadable()?);
                    Vec::new()
                }
            };
            overview.add(&stored.ticket, runs);
        }
        overview.sort();
        Ok(overview)
    }
}
