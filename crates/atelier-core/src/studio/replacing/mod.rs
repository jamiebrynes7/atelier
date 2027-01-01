mod handover;
pub(super) mod held;
pub(super) mod predecessor;

use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};
use std::path::Path;

use crate::domain::history::{Event, Kind, Transfer};
use crate::domain::passage::Passage;
use crate::domain::run::{self, WorkspaceId};
use crate::domain::worker::{Model, PermissionMode, Provider, Thinking};
use crate::domain::{agent, ticket};
use crate::paseo;
use crate::paseo::archiving::interrupt_and_archive;
use crate::paseo::conversation::Message;
use crate::paseo::labels::Labels;
use crate::paseo::workspace::{NewAgent, Workspace};
use crate::storage;
use crate::storage::error::Unreadable;
use crate::storage::lock::Lock;
use crate::studio::Studio;
use crate::studio::error::{StudioError, list};
use crate::studio::outside::KnownRun;
use crate::studio::replacing::handover::Handover;
use crate::studio::replacing::held::{Held, HeldTicket, Requests, Served};
use crate::studio::replacing::predecessor::Predecessor;
use crate::studio::threads::Past;
use crate::studio::tickets::now;

const MESSAGES_HANDED_OVER: usize = 10;
const UNTITLED: &str = "Untitled thread";

#[derive(Debug)]
#[must_use = "the previous thread goes on until it is archived"]
pub struct HandedOver {
    pub replaced: Replaced,
    _lock: Lock,
}

impl HandedOver {
    pub fn archive_previous(self) -> Result<(), StudioError> {
        match self.replaced.condition {
            Condition::Live => Ok(interrupt_and_archive(&self.replaced.previous)?),
            Condition::Archived | Condition::Deleted => Ok(()),
        }
    }
}

#[derive(Debug)]
pub struct Replaced {
    pub previous: agent::Id,
    pub condition: Condition,
    pub thread: agent::Id,
    pub title: String,
    pub tickets: BTreeSet<ticket::Id>,
    pub caveats: Vec<Caveat>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    Live,
    Archived,
    Deleted,
}

#[derive(Debug)]
pub enum Caveat {
    HistoryLeftOut(storage::error::Error),
    TicketNotMoved(Unreadable),
    WorkerNotLabelled {
        run: run::Id,
        reason: StudioError,
    },
    WorkersNotLabelled {
        ticket: ticket::Id,
        reason: StudioError,
    },
}

#[derive(Debug)]
pub enum Stray {
    Thread {
        agent: Option<agent::Id>,
        workspace: WorkspaceId,
        reason: String,
    },
    Workspace {
        id: Option<WorkspaceId>,
        reason: String,
    },
}

impl Display for Stray {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Thread {
                agent: Some(agent),
                workspace,
                reason,
            } => write!(
                f,
                "the new thread {agent} in the workspace {workspace} ({reason})"
            ),
            Self::Thread {
                agent: None,
                workspace,
                reason,
            } => write!(
                f,
                "possibly a new thread in the workspace {workspace}, which holds no ticket ({reason})"
            ),
            Self::Workspace {
                id: Some(id),
                reason,
            } => write!(f, "the new workspace {id} with any agent in it ({reason})"),
            Self::Workspace { id: None, reason } => {
                write!(f, "possibly a new workspace on the studio ({reason})")
            }
        }
    }
}

#[derive(Debug)]
pub(super) enum Takeover {
    Replaced(Box<Replaced>),
    UnderWay,
    NotNeeded { held: BTreeSet<ticket::Id> },
}

#[derive(Debug)]
enum Site {
    Existing(Workspace),
    Created(Workspace),
}

impl Site {
    fn create(studio: &Path, title: &str) -> Result<Self, (paseo::Error, Option<Stray>)> {
        Workspace::create_in(studio, title)
            .map(Self::Created)
            .map_err(|error| {
                let may_exist = error.may_have_been_carried_out();
                let left_behind = may_exist.then(|| Stray::Workspace {
                    id: None,
                    reason: error.to_string(),
                });
                (error, left_behind)
            })
    }

    fn workspace(&self) -> &Workspace {
        match self {
            Self::Existing(workspace) | Self::Created(workspace) => workspace,
        }
    }

    fn archive_created(workspace: &Workspace) -> Option<Stray> {
        let reason = workspace.archive_with_its_agents().err()?;
        Some(Stray::Workspace {
            id: Some(workspace.id.clone()),
            reason: reason.to_string(),
        })
    }

    fn undo_unstarted(&self, error: &paseo::Error) -> Option<Stray> {
        match self {
            Self::Created(workspace) => Self::archive_created(workspace),
            Self::Existing(workspace) => {
                let may_exist = error.may_have_been_carried_out();
                may_exist.then(|| Stray::Thread {
                    agent: None,
                    workspace: workspace.id.clone(),
                    reason: error.to_string(),
                })
            }
        }
    }

    fn undo_started(&self, agent: &agent::Id) -> Option<Stray> {
        match self {
            Self::Created(workspace) => Self::archive_created(workspace),
            Self::Existing(workspace) => {
                let reason = interrupt_and_archive(agent).err()?;
                Some(Stray::Thread {
                    agent: Some(agent.clone()),
                    workspace: workspace.id.clone(),
                    reason: reason.to_string(),
                })
            }
        }
    }
}

#[derive(Debug)]
struct Successor {
    title: String,
    provider: Provider,
    model: Option<Model>,
    thinking: Option<Thinking>,
    permission_mode: Option<PermissionMode>,
    labels: Labels,
    first_message: String,
}

impl Successor {
    fn start_in(&self, workspace: &Workspace) -> Result<agent::Id, paseo::Error> {
        workspace.start(&NewAgent {
            provider: &self.provider,
            model: self.model.as_ref(),
            thinking: self.thinking.as_ref(),
            permission_mode: self.permission_mode.as_ref(),
            title: &self.title,
            labels: &self.labels,
            prompt: &self.first_message,
        })
    }
}

impl Studio {
    pub fn replace_thread(
        &self,
        thread: &agent::Id,
        note: Option<&Passage>,
    ) -> Result<HandedOver, StudioError> {
        let lock = self.storage.try_to_lock_thread(thread)?;
        let lock = lock.ok_or_else(|| StudioError::ThreadBusy(thread.clone()))?;
        let predecessor = Predecessor::of(thread)?;
        let held = self.held_by(thread)?;
        let has_ticket = !held.tickets.is_empty();
        match predecessor.condition {
            Condition::Archived | Condition::Deleted if has_ticket => {}
            _ if !held.damaged.is_empty() => {
                return Err(StudioError::HeldTicketsUnreadable(held.damaged));
            }
            Condition::Live if has_ticket => {}
            Condition::Live => predecessor.check_studio(&self.studio_directory()?)?,
            Condition::Archived | Condition::Deleted => {
                return Err(StudioError::NothingToTakeOver(thread.clone()));
            }
        }
        Ok(HandedOver {
            replaced: self.replace(predecessor, &held.ids(), note, &lock)?,
            _lock: lock,
        })
    }

    pub(super) fn replace_if_needed(&self, thread: &agent::Id) -> Result<Takeover, StudioError> {
        let held = self.held_by(thread)?;
        if !held.needs_a_thread()? {
            return Ok(Takeover::NotNeeded { held: held.ids() });
        }
        let Some(lock) = self.storage.try_to_lock_thread(thread)? else {
            return Ok(Takeover::UnderWay);
        };
        let held = self.held_by(thread)?;
        let tickets = held.ids();
        if !held.needs_a_thread()? {
            return Ok(Takeover::NotNeeded { held: tickets });
        }
        let predecessor = Predecessor::of(thread)?;
        if predecessor.condition == Condition::Live {
            return Ok(Takeover::NotNeeded { held: tickets });
        }
        let replaced = self.replace(predecessor, &tickets, None, &lock)?;
        Ok(Takeover::Replaced(Box::new(replaced)))
    }

    fn replace(
        &self,
        predecessor: Predecessor,
        tickets: &BTreeSet<ticket::Id>,
        note: Option<&Passage>,
        _lock: &Lock,
    ) -> Result<Replaced, StudioError> {
        let previous = &predecessor.id;
        let change = self.storage.begin()?;
        for ticket in tickets {
            change.check_editable(ticket)?;
        }
        let held = self.still_held(previous, tickets)?;
        let past = Past::of(previous, &change)?;
        drop(change);
        let workstream = past.workstream().or(held.workstream()).cloned();
        let served = workstream.map(|id| Served {
            stored: self.storage.workstream(&id),
            id,
        });
        let successor = self.successor(&predecessor, &held, served.as_ref(), note)?;
        let failed = |reason: StudioError, left_behind: Option<Stray>| StudioError::NotReplaced {
            reason: Box::new(reason),
            left_behind,
        };
        let site = match &predecessor.workspace {
            Some(workspace) => Site::Existing(workspace.clone()),
            None => Site::create(&self.storage.resolved_root()?, &successor.title)
                .map_err(|(error, left_behind)| failed(error.into(), left_behind))?,
        };
        let thread = successor.start_in(site.workspace()).map_err(|error| {
            let left_behind = site.undo_unstarted(&error);
            failed(error.into(), left_behind)
        })?;
        self.move_leases(previous, &thread, tickets)
            .map_err(|reason| failed(reason, site.undo_started(&thread)))?;

        let mut caveats: Vec<_> = past
            .left_out()
            .into_iter()
            .map(Caveat::HistoryLeftOut)
            .collect();
        caveats.extend(held.damaged.into_iter().map(Caveat::TicketNotMoved));
        caveats.extend(self.label_workers(tickets, &thread));
        Ok(Replaced {
            previous: predecessor.id,
            condition: predecessor.condition,
            thread,
            title: successor.title,
            tickets: tickets.clone(),
            caveats,
        })
    }

    fn still_held(
        &self,
        thread: &agent::Id,
        tickets: &BTreeSet<ticket::Id>,
    ) -> Result<Held, StudioError> {
        let held = self.held_by(thread)?;
        if held.ids() != *tickets {
            return Err(StudioError::LeasesChanged(thread.clone()));
        }
        for KnownRun { id, run, .. } in held.unfinished() {
            if run.worker.is_none() && self.storage.try_to_lock_start(id)?.is_none() {
                return Err(StudioError::StartNotFinished(id.clone()));
            }
        }
        Ok(held)
    }

    fn successor(
        &self,
        predecessor: &Predecessor,
        held: &Held,
        workstream: Option<&Served>,
        note: Option<&Passage>,
    ) -> Result<Successor, StudioError> {
        let studio = self.storage.resolved_root()?;
        let (settings, thinking) = match &predecessor.settings.provider {
            Some(_) => (predecessor.settings.clone(), predecessor.thinking.clone()),
            None => (self.storage.settings()?.worker, None),
        };
        let provider = settings
            .provider
            .ok_or_else(|| StudioError::NoProviderForThread(predecessor.id.clone()))?;
        let of_workstream = workstream.and_then(|served| served.stored.as_ref().ok());
        let title = predecessor.title.as_ref();
        let title = title
            .or(of_workstream.map(|stored| &stored.workstream.fields.title))
            .or(held.first_title());
        let handover = Handover {
            previous: &predecessor.id,
            condition: predecessor.condition,
            studio: &studio,
            workstream,
            held,
            requests: &Requests::to_the_user(held),
            note,
            messages: &Message::last_of(&predecessor.id, MESSAGES_HANDED_OVER),
        };
        Ok(Successor {
            title: title.map_or_else(|| UNTITLED.to_owned(), ToString::to_string),
            provider,
            model: settings.model,
            thinking,
            permission_mode: settings.permission_mode,
            labels: Labels::of_thread(
                &self.studio_directory()?,
                workstream.map(|served| &served.id),
            ),
            first_message: handover.to_string(),
        })
    }

    fn move_leases(
        &self,
        from: &agent::Id,
        to: &agent::Id,
        tickets: &BTreeSet<ticket::Id>,
    ) -> Result<(), StudioError> {
        let mut change = self.storage.begin()?;
        let held = self.still_held(from, tickets)?.tickets;
        if held.is_empty() {
            return Ok(());
        }
        let time = now()?;
        for HeldTicket { stored, .. } in held {
            let mut ticket = stored.ticket;
            let transfer = Transfer {
                from: from.clone(),
                to: to.clone(),
            };
            let event = Event {
                time,
                kind: Kind::HandedOver(transfer),
            };
            change.record(ticket.id.clone(), event);
            ticket.fields.lease = Some(to.clone());
            change.save_ticket(ticket);
        }
        let message = format!("ticket: hand over {} from {from} to {to}", list_of(tickets));
        Ok(change.commit(&message)?)
    }

    fn label_workers(&self, tickets: &BTreeSet<ticket::Id>, thread: &agent::Id) -> Vec<Caveat> {
        let mut caveats = Vec::new();
        for ticket in tickets {
            let dossier = match self.dossier(ticket) {
                Ok(dossier) => dossier,
                Err(reason) => {
                    caveats.push(Caveat::WorkersNotLabelled {
                        ticket: ticket.clone(),
                        reason,
                    });
                    continue;
                }
            };
            for known in dossier.unfinished() {
                let labelled = match &known.run.worker {
                    Some(worker) => Labels::naming(thread).set_on(&worker.agent),
                    None => continue,
                };
                match labelled {
                    Err(reason) if !reason.is_agent_not_found() => {
                        caveats.push(Caveat::WorkerNotLabelled {
                            run: known.id.clone(),
                            reason: reason.into(),
                        });
                    }
                    Ok(()) | Err(_) => {}
                }
            }
        }
        caveats
    }
}

fn list_of(tickets: &BTreeSet<ticket::Id>) -> String {
    list(&tickets.iter().collect::<Vec<_>>())
}
