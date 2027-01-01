use std::collections::{BTreeMap, BTreeSet};

use crate::domain::history::Kind;
use crate::domain::run::{self, End, Leftover, Outcome};
use crate::domain::title::Title;
use crate::domain::{agent, ticket};
use crate::paseo::archiving::{interrupt, interrupt_and_archive};
use crate::paseo::chat;
use crate::storage::lock::Lock;
use crate::studio::Studio;
use crate::studio::cleanup::Cleaning;
use crate::studio::error::StudioError;
use crate::studio::outside::Dossier;
use crate::studio::replacing::Condition;
use crate::studio::replacing::held::HeldTicket;
use crate::studio::replacing::predecessor::Predecessor;
use crate::studio::reports::check_turn_ended;
use crate::studio::runs::ending::{GivenUp, LeftOpen};
use crate::studio::tickets::now;

const STOPPED_BY_THE_USER: &str = "The user stopped the work of the thread.";

#[derive(Debug)]
#[must_use = "the thread goes on until it is archived"]
pub struct Stopped {
    pub thread: agent::Id,
    pub runs: Vec<StoppedRun>,
    pub cleaning: Cleaning,
    pub not_stopped: Vec<NotStopped>,
    condition: Condition,
    _lock: Lock,
}

impl Stopped {
    pub fn archive_thread(self) -> Result<(), StudioError> {
        let thread = self.thread;
        if !self.not_stopped.is_empty() {
            return Err(StudioError::WorkNotStopped(thread));
        }
        match self.condition {
            Condition::Live => interrupt_and_archive(&thread)
                .map_err(|reason| StudioError::StoppedNotArchived { thread, reason }),
            Condition::Archived | Condition::Deleted => Ok(()),
        }
    }
}

#[derive(Debug)]
pub struct StoppedRun {
    pub id: run::Id,
    pub title: Title,
    pub outcome: Outcome,
    pub earlier: Vec<run::Id>,
    pub pull_request: Option<LeftOpen>,
    pub unsaved_report: Option<StudioError>,
    pub left_behind: Vec<Leftover>,
}

#[derive(Debug)]
pub struct NotStopped {
    pub ticket: ticket::Id,
    pub title: Title,
    pub run: Option<run::Id>,
    pub reason: StudioError,
}

#[derive(Debug, Default)]
struct Progress {
    runs: Vec<StoppedRun>,
    not_stopped: Vec<NotStopped>,
}

impl Progress {
    fn next_of(&self, held: &HeldTicket) -> Option<run::Id> {
        let unfinished = held.unfinished().map(|known| known.id.clone());
        let to_release = held.dossier.iter().flat_map(given_up_since_the_lease);
        let stopped = self.stopped();
        let mut runs = unfinished.chain(to_release);
        runs.find(|run| !self.has_failed_on(run) && !stopped.contains(run))
    }

    fn has_failed_on(&self, run: &run::Id) -> bool {
        let mut failed = self.not_stopped.iter();
        failed.any(|failed| failed.run.as_ref() == Some(run))
    }

    fn stopped(&self) -> BTreeSet<run::Id> {
        let runs = self.runs.iter();
        runs.flat_map(|run| [&run.id].into_iter().chain(&run.earlier))
            .cloned()
            .collect()
    }
}

impl Studio {
    pub fn stop_thread(&self, thread: &agent::Id) -> Result<Stopped, StudioError> {
        let lock = self.storage.try_to_lock_thread(thread)?;
        let lock = lock.ok_or_else(|| StudioError::ThreadBusy(thread.clone()))?;
        let predecessor = Predecessor::of(thread)?;
        let held = self.held_by(thread)?;
        if !held.damaged.is_empty() {
            return Err(StudioError::HeldTicketsUnreadable(held.damaged));
        }
        if held.tickets.is_empty() {
            predecessor.check_studio(&self.studio_directory()?)?;
        }
        let mut progress = Progress::default();
        while self.stop_next_runs(thread, &mut progress)? {}
        let cleaning = self.clean_after(&progress.stopped());
        self.release_stopped(thread, &mut progress);
        Ok(Stopped {
            thread: thread.clone(),
            cleaning,
            runs: progress.runs,
            not_stopped: progress.not_stopped,
            condition: predecessor.condition,
            _lock: lock,
        })
    }

    fn stop_next_runs(
        &self,
        thread: &agent::Id,
        progress: &mut Progress,
    ) -> Result<bool, StudioError> {
        let mut tried = false;
        for held in self.held_by(thread)?.tickets {
            if held.is_accepted() {
                continue;
            }
            let run = progress.next_of(&held);
            let ticket = held.stored.ticket;
            let title = ticket.fields.title;
            let attempt = match (&run, held.dossier) {
                (Some(run), _) => self.stop_run(run, title.clone(), thread),
                (None, Ok(_)) => continue,
                (None, Err(reason)) => Err(reason),
            };
            let is_known = |failed: &NotStopped| failed.ticket == ticket.id && run.is_none();
            match attempt {
                Ok(stopped) => progress.runs.push(stopped),
                Err(_) if progress.not_stopped.iter().any(is_known) => continue,
                Err(reason) => progress.not_stopped.push(NotStopped {
                    ticket: ticket.id,
                    title,
                    run,
                    reason,
                }),
            }
            tried = true;
        }
        Ok(tried)
    }

    fn release_stopped(&self, thread: &agent::Id, progress: &mut Progress) {
        let mut stopped: BTreeMap<_, _> = progress
            .runs
            .iter()
            .map(|run| (run.id.ticket.clone(), run.title.clone()))
            .collect();
        for failed in &progress.not_stopped {
            stopped.remove(&failed.ticket);
        }
        for (ticket, title) in stopped {
            match self.release_ticket(&ticket, thread) {
                Ok(_) | Err(StudioError::NotLeased { .. } | StudioError::Leased { .. }) => {}
                Err(reason) => progress.not_stopped.push(NotStopped {
                    ticket,
                    title,
                    run: None,
                    reason,
                }),
            }
        }
    }

    fn stop_run(
        &self,
        id: &run::Id,
        title: Title,
        thread: &agent::Id,
    ) -> Result<StoppedRun, StudioError> {
        self.storage.begin()?.check_editable(&id.ticket)?;
        let mut left_behind = Vec::new();
        let mut unsaved_report = None;
        let run = self.storage.run(id)?.run;
        match &run.worker {
            _ if run.end.is_some() => {}
            Some(worker) => {
                interrupt(&worker.agent)?;
                check_turn_ended(id, &worker.agent)?;
                unsaved_report = self.collect_report(id).err().filter(hides_a_report);
            }
            None => {
                let undone = self.undo_if_interrupted(id, Some(thread))?;
                let undone = undone.ok_or_else(|| StudioError::StartNotFinished(id.clone()))?;
                left_behind = undone.record(self)?;
            }
        }
        let abandoned = End {
            reason: STOPPED_BY_THE_USER.parse().ok(),
            ..End::new(now()?, Outcome::Abandoned)
        };
        let GivenUp {
            outcome,
            earlier,
            pull_request,
        } = self.give_up(id, thread, abandoned)?;
        Ok(StoppedRun {
            id: id.clone(),
            title,
            outcome,
            earlier,
            pull_request,
            unsaved_report,
            left_behind,
        })
    }
}

fn given_up_since_the_lease(dossier: &Dossier) -> Vec<run::Id> {
    let events = &dossier.recorded;
    let leased = events
        .iter()
        .rposition(|event| event.kind.new_holder().is_some());
    let since = &events[leased.unwrap_or_default()..];
    let ended: BTreeSet<_> = since
        .iter()
        .filter_map(|event| match &event.kind {
            Kind::RunEnded(ended) => Some(&ended.run),
            _ => None,
        })
        .collect();
    let given_up = dossier.runs.iter().filter(|known| {
        let end = known.run.end.as_ref();
        let reason = end.and_then(|end| end.reason.as_ref());
        ended.contains(&known.id)
            && reason.is_some_and(|reason| reason.to_string() == STOPPED_BY_THE_USER)
    });
    let given_up: Vec<_> = given_up.collect();
    let continued: BTreeSet<_> = given_up
        .iter()
        .filter_map(|known| known.run.continues.as_ref())
        .map(|continues| &continues.run)
        .collect();
    let last = given_up
        .iter()
        .filter(|known| !continued.contains(&known.id));
    last.map(|known| known.id.clone()).collect()
}

fn hides_a_report(error: &StudioError) -> bool {
    let is_deleted = matches!(
        error,
        StudioError::Chat {
            reason: chat::Error::AgentDeleted,
            ..
        }
    );
    !is_deleted && !matches!(error, StudioError::NotReported(_))
}
