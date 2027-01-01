use std::collections::{BTreeMap, BTreeSet};

use crate::domain::history::{Kind, Requested, last_holder};
use crate::domain::request::Need;
use crate::domain::ticket::{self, Status};
use crate::domain::title::Title;
use crate::domain::{agent, run, workstream};
use crate::storage;
use crate::storage::error::Unreadable;
use crate::storage::place::Scope;
use crate::storage::ticket::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::outside::worker::see_workers;
use crate::studio::outside::{Dossier, KnownRun, Source, Standing};

#[derive(Debug)]
pub(in crate::studio) struct Held {
    thread: agent::Id,
    pub(in crate::studio) tickets: Vec<HeldTicket>,
    pub(in crate::studio) damaged: Vec<Unreadable>,
}

impl Held {
    pub(super) fn needs_a_thread(&self) -> Result<bool, StudioError> {
        let mut open = self.tickets.iter().filter(|held| !held.is_accepted());
        let has_worker = |known: &KnownRun| known.run.worker.is_some();
        if open.clone().any(|held| held.unfinished().any(has_worker)) {
            return Ok(true);
        }
        match self.damaged.is_empty() && open.all(|held| held.dossier.is_ok()) {
            true => Ok(false),
            false => Err(StudioError::NeedUnclear(self.thread.clone())),
        }
    }

    pub(super) fn ids(&self) -> BTreeSet<ticket::Id> {
        let tickets = self.tickets.iter();
        tickets.map(|held| held.stored.ticket.id.clone()).collect()
    }

    pub(super) fn unfinished(&self) -> impl Iterator<Item = &KnownRun> {
        self.tickets.iter().flat_map(HeldTicket::unfinished)
    }

    pub(super) fn first_title(&self) -> Option<&Title> {
        let first = self.tickets.first()?;
        Some(&first.stored.ticket.fields.title)
    }

    pub(super) fn workstream(&self) -> Option<&workstream::Id> {
        let mut tickets = self.tickets.iter();
        tickets.find_map(|held| held.stored.ticket.home.workstream())
    }
}

#[derive(Debug)]
pub(in crate::studio) struct HeldTicket {
    pub(in crate::studio) stored: Stored,
    pub(in crate::studio) dossier: Result<Dossier, StudioError>,
    pub(super) landed_and_idle: Result<Option<run::Id>, StudioError>,
}

impl HeldTicket {
    pub(in crate::studio) fn is_accepted(&self) -> bool {
        self.stored.ticket.fields.status == Status::Accepted
    }

    pub(in crate::studio) fn unfinished(&self) -> impl Iterator<Item = &KnownRun> {
        self.dossier.iter().flat_map(Dossier::unfinished)
    }
}

#[derive(Debug)]
pub(super) struct Served {
    pub(super) id: workstream::Id,
    pub(super) stored: Result<storage::workstream::Stored, storage::error::Error>,
}

#[derive(Debug, Default)]
pub(super) struct Requests {
    open: BTreeMap<run::Id, Need>,
    unread: BTreeMap<run::Id, String>,
}

impl Requests {
    pub(super) fn to_the_user(held: &Held) -> Self {
        let unfinished: Vec<_> = held.unfinished().collect();
        let mut failures = Vec::new();
        let mut requests = Self::default();
        for (run, seen) in see_workers(&unfinished, &mut failures) {
            match seen.requests(run) {
                Ok(found) => {
                    let current = found
                        .into_iter()
                        .filter(|found| found.standing == Standing::Current);
                    let open = current.filter_map(|found| match found.event.kind {
                        Kind::RequestOpened(Requested {
                            request, ask, link, ..
                        }) => Some(Need {
                            kind: request,
                            ask,
                            link,
                        }),
                        _ => None,
                    });
                    requests.open.extend(open.map(|need| (run.clone(), need)));
                }
                Err(reason) => {
                    requests.unread.insert(run.clone(), reason.to_string());
                }
            }
        }
        for failure in failures {
            let reason = failure.reason.to_string();
            match failure.source {
                Source::Worker(run) => {
                    requests.unread.insert(run, reason);
                }
                _ => {
                    for known in &unfinished {
                        requests.unread.insert(known.id.clone(), reason.clone());
                    }
                }
            }
        }
        requests
    }

    pub(super) fn of(&self, run: &run::Id) -> Result<Option<&Need>, &str> {
        match self.unread.get(run) {
            Some(reason) => Err(reason),
            None => Ok(self.open.get(run)),
        }
    }
}

impl Studio {
    pub(in crate::studio) fn held_by(&self, thread: &agent::Id) -> Result<Held, StudioError> {
        let listing = self.storage.tickets(Scope::Open)?;
        let mut tickets = Vec::new();
        for stored in listing.tickets {
            if stored.ticket.fields.lease.as_ref() == Some(thread) {
                let dossier = self.dossier(&stored.ticket.id);
                let landed = self.landed_and_idle(&stored.ticket);
                tickets.push(HeldTicket {
                    stored,
                    dossier,
                    landed_and_idle: landed.map(|landed| landed.map(|run| run.id)),
                });
            }
        }
        tickets.sort_by(|a, b| a.stored.ticket.id.cmp(&b.stored.ticket.id));
        let was_held = |damaged: &storage::ticket::Damaged| {
            let history = self.storage.history_of_damaged(damaged);
            history.is_ok_and(|events| last_holder(&events) == Some(thread))
        };
        let damaged = listing.damaged.into_iter().filter(was_held);
        Ok(Held {
            thread: thread.clone(),
            tickets,
            damaged: damaged.map(|damaged| damaged.reason).collect(),
        })
    }
}
