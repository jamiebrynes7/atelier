use jiff::{SignedDuration, Timestamp};

use crate::domain::agent;
use crate::domain::history::{Event, Kind, Requested, WorkerOf};
use crate::domain::run;
use crate::paseo::chat::{self, Chat, Closing};
use crate::paseo::inspect::Inspected;
use crate::paseo::listing::{Listed, Listing, State};
use crate::paseo::prompt::Prompt;
use crate::paseo::{self, PATIENCE};
use crate::program::ask_each;
use crate::studio::error::StudioError;
use crate::studio::outside::{Failure, Found, KnownRun, Source, Standing};

const IDLE_BEFORE_STOPPED: SignedDuration = SignedDuration::from_mins(20);

#[derive(Debug)]
pub(crate) enum WorkerSeen {
    Deleted,
    Present {
        listed: Listed,
        chat: Chat,
        prompts: Vec<Prompt>,
    },
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Idleness {
    pub(crate) now: Timestamp,
    pub(crate) woke_at: Option<Timestamp>,
    pub(crate) seen_working_at: Option<Timestamp>,
}

impl Idleness {
    pub(crate) fn without_observations(now: Timestamp) -> Self {
        Self {
            now,
            woke_at: None,
            seen_working_at: None,
        }
    }
}

impl WorkerSeen {
    fn of(
        agent: &agent::Id,
        asked: Option<Asked>,
        listing: &Listing,
    ) -> Result<Self, paseo::Error> {
        let Some(Asked { chat, prompts }) = asked else {
            return Ok(Self::Deleted);
        };
        let listed = listing.agent(agent)?.ok_or(paseo::Error::NotListed)?;
        Ok(Self::Present {
            prompts: match listed.state {
                State::Archived { .. } => Vec::new(),
                State::Working | State::BetweenTurns { .. } | State::Failed { .. } => prompts,
            },
            listed,
            chat,
        })
    }

    pub(crate) fn prompts(&self) -> &[Prompt] {
        match self {
            Self::Deleted => &[],
            Self::Present { prompts, .. } => prompts,
        }
    }

    pub(crate) fn is_gone(&self) -> bool {
        match self {
            Self::Deleted => true,
            Self::Present { listed, .. } => matches!(listed.state, State::Archived { .. }),
        }
    }

    pub(crate) fn is_working(&self) -> bool {
        match self {
            Self::Deleted => false,
            Self::Present { listed, .. } => listed.state == State::Working,
        }
    }

    pub(crate) fn reported_at(&self) -> Option<Timestamp> {
        match self {
            Self::Deleted => None,
            Self::Present { chat, .. } => chat.latest_report().map(|call| call.at),
        }
    }

    pub(crate) fn has_reported_after(&self, time: Option<Timestamp>) -> bool {
        self.reported_at() > time
    }

    pub(crate) fn reported_in_a_finished_turn_at(&self) -> Option<Timestamp> {
        match self {
            Self::Present { listed, chat, .. } if listed.state != State::Working => {
                chat.latest_report().map(|call| call.at)
            }
            Self::Present { .. } | Self::Deleted => None,
        }
    }

    pub(crate) fn requests(&self, run: &run::Id) -> Result<Vec<Found>, StudioError> {
        let Self::Present { chat, .. } = self else {
            return Ok(Vec::new());
        };
        let mut found = Vec::new();
        let mut replaced = Vec::new();
        for closed in chat.closed_requests() {
            let requested = Requested::by(run, closed.request.need);
            let opened_at = closed.request.requested_at;
            let opened = Kind::RequestOpened(requested.clone());
            let opened = Found::new(run, opened_at, opened, Standing::Past);
            let mut closes = std::mem::take(&mut replaced);
            closes.push(opened.event.key());
            let standing = match closed.closing {
                Closing::Done if !self.has_reported_after(Some(opened_at)) => {
                    Standing::Closes(closes)
                }
                Closing::Replaced => {
                    replaced = closes;
                    Standing::Past
                }
                Closing::Done | Closing::Reported => Standing::Past,
            };
            let closing = Kind::RequestClosed(requested);
            found.push(opened);
            found.push(Found::new(run, closed.closed_at, closing, standing));
        }
        let open = chat.open_request();
        if let Some(open) = open.map_err(|reason| unanswered(run, reason))? {
            let opened = Kind::RequestOpened(Requested::by(run, open.need));
            let found_open = Found::new(run, open.requested_at, opened, Standing::Current);
            found.push(found_open);
        }
        Ok(found)
    }

    pub(crate) fn trouble(
        &self,
        run: &run::Id,
        recorded: &[Event],
        idleness: Idleness,
    ) -> Option<Found> {
        let of_run = || WorkerOf { run: run.clone() };
        let stopped = Kind::WorkerStopped(of_run());
        let failed = Kind::WorkerFailed(of_run());
        let latest = |kind: &Kind| {
            let same = recorded.iter().filter(|event| event.kind == *kind);
            same.map(|event| event.time).max()
        };
        let (time, kind) = match self {
            Self::Deleted => (latest(&stopped).unwrap_or(idleness.now), stopped),
            Self::Present {
                listed,
                chat,
                prompts,
            } => {
                let last_active_at = listed
                    .last_message_at
                    .max(chat.last_call_at())
                    .max(idleness.seen_working_at);
                let since_it_was_active =
                    |kind: &Kind| latest(kind).filter(|time| Some(*time) >= last_active_at);
                match listed.state {
                    State::Working => return None,
                    State::Archived { at } => (at, stopped),
                    State::Failed { at } => (since_it_was_active(&failed).unwrap_or(at), failed),
                    State::BetweenTurns { since } => {
                        let is_expected = !prompts.is_empty()
                            || chat.has_open_request()
                            || chat
                                .latest_report()
                                .is_some_and(|report| Some(report.at) >= listed.last_message_at);
                        if is_expected {
                            return None;
                        }
                        let known = since_it_was_active(&stopped);
                        let idle_since = Some(since).max(idleness.woke_at).unwrap_or(since);
                        let idle_for = idleness.now.duration_since(idle_since);
                        if known.is_none() && idle_for < IDLE_BEFORE_STOPPED {
                            return None;
                        }
                        (known.unwrap_or(since), stopped)
                    }
                }
            }
        };
        Some(Found::new(run, time, kind, Standing::Current))
    }
}

#[derive(Debug)]
struct Asked {
    chat: Chat,
    prompts: Vec<Prompt>,
}

impl Asked {
    fn of(agent: &agent::Id) -> Result<Option<Self>, chat::Error> {
        let inspected = match Inspected::of(agent, PATIENCE) {
            Err(error) if error.is_agent_not_found() => return Ok(None),
            inspected => inspected?,
        };
        let chat = match Chat::of(agent) {
            Err(chat::Error::AgentDeleted) => return Ok(None),
            chat => chat?,
        };
        Ok(Some(Self {
            prompts: Prompt::all(inspected.pending_permissions(), &chat),
            chat,
        }))
    }
}

fn unanswered(run: &run::Id, reason: chat::Error) -> StudioError {
    match reason {
        chat::Error::Paseo(error) => error.into(),
        chat::Error::AgentDeleted | chat::Error::UnclearRequest(_) => StudioError::Chat {
            run: run.clone(),
            reason,
        },
    }
}

pub(crate) fn see_workers<'a>(
    active: &[&'a KnownRun],
    failures: &mut Vec<Failure>,
) -> Vec<(&'a run::Id, WorkerSeen)> {
    let workers: Vec<_> = active
        .iter()
        .filter_map(|known| Some((&known.id, known.run.worker.as_ref()?)))
        .collect();
    if workers.is_empty() {
        return Vec::new();
    }
    let answers = ask_each(workers, |(run, worker)| {
        (run, &worker.agent, Asked::of(&worker.agent))
    });
    let listing = match Listing::of_all_agents() {
        Ok(listing) => listing,
        Err(reason) => {
            failures.push(Failure::new(Source::Paseo, reason));
            return Vec::new();
        }
    };
    let mut seen = Vec::new();
    for (run, agent, asked) in answers {
        match asked.and_then(|asked| Ok(WorkerSeen::of(agent, asked, &listing)?)) {
            Ok(worker) => seen.push((run, worker)),
            Err(reason) => {
                let reason = unanswered(run, reason);
                failures.push(Failure::new(Source::Worker(run.clone()), reason));
            }
        }
    }
    seen
}
