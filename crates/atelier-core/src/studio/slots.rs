use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display, Formatter};

use crate::domain::{agent, host, run};
use crate::paseo;
use crate::paseo::presence::Presence;
use crate::storage::Storage;
use crate::storage::error::Unreadable;
use crate::storage::run::Entry;
use crate::studio::error::StudioError;
use crate::studio::runs::succession::open_successor;

#[derive(Debug)]
pub struct Occupant {
    pub run: run::Id,
    pub state: Occupancy,
}

impl Display for Occupant {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self { run, state } = self;
        match state {
            Occupancy::Working(agent) => write!(f, "{run} (agent {agent})"),
            Occupancy::Unclear { agent, reason } => {
                write!(f, "{run} (agent {agent}, which may be gone: {reason})")
            }
            Occupancy::Incomplete => write!(f, "{run} (its dispatch has not finished)"),
            Occupancy::Unreadable(error) => write!(f, "{run} (unreadable: {error})"),
        }
    }
}

#[derive(Debug)]
pub enum Occupancy {
    Working(agent::Id),
    Unclear {
        agent: agent::Id,
        reason: paseo::Error,
    },
    Incomplete,
    Unreadable(Unreadable),
}

#[derive(Debug, Default)]
pub(crate) struct Slots {
    presences: BTreeMap<agent::Id, Result<Presence, paseo::Error>>,
}

pub(crate) enum Room {
    Free,
    Full(Vec<Occupant>),
    Unknown(Vec<agent::Id>),
}

impl Slots {
    pub(crate) fn room(
        &mut self,
        storage: &Storage,
        host: host::Name,
        cap: usize,
        successor_of: Option<&run::Id>,
    ) -> Result<Room, StudioError> {
        let mut runs = storage.runs()?;
        let known = runs
            .iter()
            .filter_map(|entry| Some((&entry.id, entry.run.as_ref().ok()?)));
        let handed_over: BTreeSet<_> = runs
            .iter()
            .filter(|entry| self.may_occupy(entry, host))
            .filter(|entry| open_successor(&entry.id, known.clone()).is_some())
            .map(|entry| entry.id.clone())
            .collect();
        runs.retain(|entry| self.may_occupy(entry, host) && !handed_over.contains(&entry.id));
        let is_replaced = |entry: &Entry| Some(&entry.id) == successor_of;
        if runs.iter().filter(|entry| !is_replaced(entry)).count() < cap {
            return Ok(Room::Free);
        }
        let not_asked: Vec<_> = runs
            .iter()
            .filter_map(worker_of)
            .filter(|agent| !self.presences.contains_key(agent))
            .cloned()
            .collect();
        if !not_asked.is_empty() {
            return Ok(Room::Unknown(not_asked));
        }
        if runs.iter().any(is_replaced) {
            return Ok(Room::Free);
        }
        let occupants = runs.into_iter().map(|run| self.occupant(run)).collect();
        Ok(Room::Full(occupants))
    }

    pub(crate) fn ask_about(&mut self, agents: &[agent::Id]) {
        let answers = Presence::of_each(agents.iter().collect());
        self.presences.extend(answers);
    }

    fn may_occupy(&self, entry: &Entry, host: host::Name) -> bool {
        let is_elsewhere = entry.run.as_ref().is_ok_and(|run| run.host != host);
        let presence = worker_of(entry).and_then(|agent| self.presences.get(agent));
        entry.may_be_active() && !is_elsewhere && !matches!(presence, Some(Ok(Presence::Gone)))
    }

    fn occupant(&mut self, entry: Entry) -> Occupant {
        let state = match entry.run {
            Err(unreadable) => Occupancy::Unreadable(unreadable),
            Ok(run) => match run.worker {
                None => Occupancy::Incomplete,
                Some(worker) => match self.presences.remove(&worker.agent) {
                    Some(Err(reason)) => Occupancy::Unclear {
                        agent: worker.agent,
                        reason,
                    },
                    Some(Ok(_)) | None => Occupancy::Working(worker.agent),
                },
            },
        };
        Occupant {
            run: entry.id,
            state,
        }
    }
}

fn worker_of(entry: &Entry) -> Option<&agent::Id> {
    let run = entry.run.as_ref().ok()?;
    run.worker.as_ref().map(|worker| &worker.agent)
}
