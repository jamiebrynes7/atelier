use std::collections::BTreeSet;

use jiff::{SignedDuration, Timestamp};

use crate::clock::Moment;
use crate::domain::agent;
use crate::domain::history::{Event, Kind, last_holder};
use crate::domain::run::{self, Outcome};
use crate::domain::ticket;
use crate::github::pull_request::Conflict;
use crate::storage;
use crate::storage::error::Unreadable;
use crate::storage::place::Scope;
use crate::storage::ticket::Damaged;
use crate::storage::waits::{Mark, Notes, SeenPrompt, WaitFile};
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::outside::pull_request::{PullRequestSeen, UnsettledCi};
use crate::studio::outside::worker::{Idleness, WorkerSeen, see_workers};
use crate::studio::outside::{Dossier, Failure, Found, KnownRun, Source, Standing};
use crate::studio::waiting::IgnoredFields;
use crate::studio::waiting::news::{News, What};
use crate::studio::waiting::outages::Outages;

const SHORTEST_SLEEP: SignedDuration = SignedDuration::from_secs(10);

#[derive(Debug)]
pub(super) struct Watch<'a> {
    studio: &'a Studio,
    thread: agent::Id,
    file: WaitFile,
    notes: Notes,
    outages: Outages,
    last_ci: Vec<UnsettledCi>,
    last_check: Moment,
    woke_at: Option<Timestamp>,
    held: BTreeSet<ticket::Id>,
    pub(super) ignored: Vec<IgnoredFields>,
    pub(super) unreadable: Vec<Unreadable>,
}

#[derive(Debug)]
pub(super) struct Checked {
    pub(super) news: Vec<News>,
    pub(super) is_anything_in_flight: bool,
    pub(super) failures: Vec<Failure>,
}

#[derive(Debug, Default)]
struct Look {
    news: Vec<News>,
    has_active_runs: bool,
}

#[derive(Debug, Default)]
struct Seen {
    news: Vec<News>,
    found: Vec<Found>,
    pull_requests: Vec<PullRequestSeen>,
    gone: BTreeSet<run::Id>,
    troubled: BTreeSet<run::Id>,
}

impl<'a> Watch<'a> {
    pub(super) fn begin(
        studio: &'a Studio,
        thread: &agent::Id,
        now: Moment,
    ) -> Result<Self, StudioError> {
        let file = studio.storage.wait_file(thread)?;
        let file = file.ok_or(StudioError::AlreadyWaiting)?;
        Ok(Self {
            studio,
            thread: thread.clone(),
            notes: file.read()?,
            file,
            outages: Outages::default(),
            last_ci: Vec::new(),
            last_check: now,
            woke_at: None,
            held: BTreeSet::new(),
            ignored: Vec::new(),
            unreadable: Vec::new(),
        })
    }

    pub(super) fn check(&mut self, now: Moment) -> Result<Checked, StudioError> {
        self.notice_sleep(now);
        let mut failures = Vec::new();
        let look = self.look(now.time, &mut failures);
        let Look {
            news,
            has_active_runs,
        } = look.unwrap_or_else(|reason| {
            failures.push(Failure::new(Source::Studio, reason));
            Look::default()
        });
        let mut sources = Vec::new();
        failures.retain(|failure| {
            let is_first = !sources.contains(&failure.source);
            sources.push(failure.source.clone());
            is_first
        });
        self.outages.update(&failures, now.awake);
        if news.is_empty() {
            failures = self.outages.tolerate(failures, now.awake)?;
        }
        Ok(Checked {
            news,
            is_anything_in_flight: has_active_runs || !failures.is_empty(),
            failures,
        })
    }

    fn notice_sleep(&mut self, now: Moment) {
        let passed = now.time.duration_since(self.last_check.time);
        let awake = now.awake.saturating_sub(self.last_check.awake);
        let awake = SignedDuration::try_from(awake).unwrap_or(SignedDuration::MAX);
        if passed.saturating_sub(awake) >= SHORTEST_SLEEP {
            self.woke_at = Some(now.time);
        }
        self.last_check = now;
    }

    fn look(&mut self, now: Timestamp, failures: &mut Vec<Failure>) -> Result<Look, StudioError> {
        let before = self.notes.clone();
        let mut dossiers = self.dossiers(failures)?;
        let mut seen = Seen::default();
        if self.see_workers(&dossiers, now, &mut seen, failures) == Collecting::Changed {
            dossiers = self.dossiers(failures)?;
        }
        self.see_pull_requests(&dossiers, now, &mut seen, failures);
        if self.notes != before {
            self.file.save(&self.notes)?;
        }

        let recording = self.studio.record_outside(seen.found, &dossiers);
        failures.extend(recording.failures);
        let mut news = seen.news;
        for found in recording.recorded {
            let is_news = match &found.standing {
                Standing::Current => true,
                Standing::Closes(requests) => {
                    let mut requests = requests.iter();
                    requests.any(|request| self.notes.has_told_as_open(request))
                }
                Standing::Past => false,
            };
            if is_news {
                let is_gone = seen.gone.contains(&found.run);
                news.push(News::recorded(found, is_gone, &seen.pull_requests));
            }
        }
        news.extend(dossiers.iter().flat_map(settled_news));
        news.retain(|news| !self.notes.returned.contains(&news.mark));
        let mut news = without_covered_closings(news, &seen.troubled);
        self.keep_held(&mut news, failures);
        news.sort_by(|a, b| (a.time, &a.run).cmp(&(b.time, &b.run)));
        Ok(Look {
            news,
            has_active_runs: active_runs(&dossiers).next().is_some(),
        })
    }

    fn dossiers(&mut self, failures: &mut Vec<Failure>) -> Result<Vec<Dossier>, StudioError> {
        let listing = self.studio.storage.tickets(Scope::Open)?;
        let tickets = listing.tickets.into_iter().map(|stored| stored.ticket);
        self.held = tickets
            .filter(|ticket| ticket.fields.lease.as_ref() == Some(&self.thread))
            .map(|ticket| ticket.id)
            .collect();
        let mut dossiers = Vec::new();
        for ticket in &self.held {
            match self.studio.dossier(ticket) {
                Ok(dossier) => dossiers.push(dossier),
                Err(reason) => {
                    failures.push(Failure::new(Source::Ticket(ticket.clone()), reason));
                }
            }
        }
        self.unreadable.clear();
        for damaged in listing.damaged {
            let history = self.studio.storage.history_of_damaged(&damaged);
            let Damaged { id, reason } = damaged;
            let Some(id) = id else {
                self.unreadable.push(reason);
                continue;
            };
            let reason = match history {
                Ok(events) if last_holder(&events) != Some(&self.thread) => {
                    self.unreadable.push(reason);
                    continue;
                }
                Ok(_) => storage::error::Error::Unreadable(reason),
                Err(error) => error,
            };
            failures.push(Failure::new(Source::Ticket(id.clone()), reason));
            self.held.insert(id);
        }
        Ok(dossiers)
    }

    fn see_workers(
        &mut self,
        dossiers: &[Dossier],
        now: Timestamp,
        seen: &mut Seen,
        failures: &mut Vec<Failure>,
    ) -> Collecting {
        let mut collecting = Collecting::Unchanged;
        let active: Vec<_> = dossiers.iter().flat_map(Dossier::with_worker).collect();
        for (run, worker) in see_workers(&active, failures) {
            let known = active.iter().find(|known| known.id == *run);
            let recorded = dossiers
                .iter()
                .find(|dossier| dossier.ticket == run.ticket)
                .map_or(&[][..], |dossier| &dossier.recorded);
            if worker.is_working() {
                self.note_working(run, recorded, now);
            }
            let idleness = Idleness {
                now,
                woke_at: self.woke_at,
                seen_working_at: self.notes.seen_working.get(run).copied(),
            };
            let trouble = worker.trouble(run, recorded, idleness);
            match worker.requests(run) {
                Ok(requests) => {
                    let open = requests
                        .iter()
                        .filter(|found| found.standing == Standing::Current);
                    let open = open.map(|found| found.event.key());
                    self.notes.seen_requests.extend(open);
                    seen.found.extend(requests);
                }
                Err(reason) => failures.push(Failure::new(Source::Worker(run.clone()), reason)),
            }
            if trouble.is_some() {
                seen.troubled.insert(run.clone());
            }
            seen.found.extend(trouble);
            if worker.is_gone() {
                seen.gone.insert(run.clone());
            } else {
                let gone = Mark::WorkerGone { run: run.clone() };
                self.notes.returned.remove(&gone);
            }
            for prompt in self.follow_prompts(run, &worker) {
                let mark = Mark::prompt_closed(run, &prompt.id);
                let what = What::PromptClosed(prompt.wants);
                seen.news.push(News::new(run, now, what, mark));
            }
            for prompt in worker.prompts() {
                let what = What::PromptOpened(prompt.wants.clone());
                let mark = Mark::prompt(run, &prompt.id);
                seen.news.push(News::new(run, now, what, mark));
            }
            let saved_at = known
                .and_then(|known| known.report.as_ref())
                .map(|report| report.reported_at);
            if self.collect(run, &worker, saved_at, seen, failures) == Collecting::Changed {
                collecting = Collecting::Changed;
            }
        }
        collecting
    }

    fn note_working(&mut self, run: &run::Id, recorded: &[Event], now: Timestamp) {
        let last_trouble = recorded
            .iter()
            .filter(|event| event.kind.run() == Some(run))
            .filter(|event| event.kind.is_trouble())
            .map(|event| event.time)
            .max();
        if last_trouble.is_some() && last_trouble >= self.notes.seen_working.get(run).copied() {
            self.notes.seen_working.insert(run.clone(), now);
        }
    }

    fn follow_prompts(&mut self, run: &run::Id, worker: &WorkerSeen) -> Vec<SeenPrompt> {
        let Notes {
            returned,
            seen_prompts,
            ..
        } = &mut self.notes;
        let mut earlier = seen_prompts.remove(run).unwrap_or_default();
        let mut seen = Vec::new();
        for prompt in worker.prompts() {
            let place = earlier.iter().position(|known| known.id == prompt.id);
            let known = place.map(|place| earlier.remove(place));
            seen.push(SeenPrompt {
                id: prompt.id.clone(),
                wants: prompt.wants.clone(),
                reported_before: known
                    .map_or_else(|| worker.reported_at(), |known| known.reported_before),
            });
        }
        let mut closed = earlier;
        closed.retain(|prompt| {
            returned.contains(&Mark::prompt(run, &prompt.id))
                && !worker.has_reported_after(prompt.reported_before)
        });
        seen.extend(closed.iter().cloned());
        returned.retain(|mark| match mark {
            Mark::Prompt { run: asking, id } => {
                asking != run || seen.iter().any(|prompt| prompt.id == *id)
            }
            Mark::Event(_)
            | Mark::ReportRefused { .. }
            | Mark::WorkerGone { .. }
            | Mark::PromptClosed { .. }
            | Mark::Conflict { .. } => true,
        });
        if !seen.is_empty() {
            seen_prompts.insert(run.clone(), seen);
        }
        closed
    }

    fn collect(
        &mut self,
        run: &run::Id,
        worker: &WorkerSeen,
        saved_at: Option<Timestamp>,
        seen: &mut Seen,
        failures: &mut Vec<Failure>,
    ) -> Collecting {
        let reported_at = worker.reported_in_a_finished_turn_at();
        let Some(time) = reported_at.filter(|at| Some(*at) > saved_at) else {
            return Collecting::Unchanged;
        };
        match self.studio.collect_report_made_at(run, time) {
            Ok(collected) => {
                if !collected.ignored.is_empty() {
                    self.ignored.push(IgnoredFields {
                        run: run.clone(),
                        fields: collected.ignored,
                    });
                }
                return Collecting::Changed;
            }
            Err(StudioError::InvalidReport { problems, .. }) => {
                let mark = Mark::ReportRefused {
                    run: run.clone(),
                    time,
                };
                let what = What::ReportRefused(problems);
                seen.news.push(News::new(run, time, what, mark));
            }
            Err(StudioError::ReportedAgain(_)) => {}
            Err(StudioError::EndedWithoutReport { .. }) => return Collecting::Changed,
            Err(reason) => {
                let source = match reason {
                    StudioError::Chat { .. } => Source::Worker(run.clone()),
                    _ => Source::Ticket(run.ticket.clone()),
                };
                failures.push(Failure::new(source, reason));
            }
        }
        Collecting::Unchanged
    }

    fn see_pull_requests(
        &mut self,
        dossiers: &[Dossier],
        now: Timestamp,
        seen: &mut Seen,
        failures: &mut Vec<Failure>,
    ) {
        let active: Vec<_> = active_runs(dossiers).collect();
        let mut looks = Vec::new();
        for found in self.studio.see_pull_requests(&active, failures) {
            seen.found.extend(found.changes());
            let pull_request = &found.pull_request;
            if let Some(ci) = found.finished_ci() {
                looks.push(ci.clone());
                seen.found.extend(ci.confirmed_by(&self.last_ci, dossiers));
            }
            let mark = Mark::Conflict {
                run: found.run.clone(),
                commit: pull_request.head.clone(),
            };
            match pull_request.conflict {
                Conflict::Present => {
                    let what = What::Conflict(pull_request.address.clone());
                    seen.news.push(News::new(&found.run, now, what, mark));
                }
                Conflict::Absent => {
                    self.notes.returned.remove(&mark);
                }
                Conflict::Undecided => {}
            }
            seen.pull_requests.push(found);
        }
        self.last_ci = looks;
    }

    fn keep_held(&self, news: &mut Vec<News>, failures: &mut Vec<Failure>) {
        let tickets: BTreeSet<_> = news.iter().map(|news| news.run.ticket.clone()).collect();
        for id in tickets {
            let is_held = match self.studio.storage.ticket(&id) {
                Ok(stored) => stored.ticket.fields.lease.as_ref() == Some(&self.thread),
                Err(reason) => {
                    failures.push(Failure::new(Source::Ticket(id.clone()), reason));
                    false
                }
            };
            if !is_held {
                news.retain(|news| news.run.ticket != id);
            }
        }
    }

    pub(super) fn mark_returned(&mut self, news: Vec<News>) -> Result<(), StudioError> {
        for news in news {
            for mark in news.covers.into_iter().chain([news.mark]) {
                self.notes.mark_returned(mark);
            }
        }
        let held = &self.held;
        let is_held = |run: &run::Id| held.contains(&run.ticket);
        let returned = &mut self.notes.returned;
        returned.retain(|mark| mark.run().is_some_and(is_held));
        self.notes.seen_working.retain(|run, _| is_held(run));
        self.notes.seen_prompts.retain(|run, _| is_held(run));
        let seen_requests = &mut self.notes.seen_requests;
        seen_requests.retain(|key| key.run.as_ref().is_some_and(is_held));
        Ok(self.file.save(&self.notes)?)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Collecting {
    Changed,
    Unchanged,
}

impl News {
    fn recorded(found: Found, is_gone: bool, pull_requests: &[PullRequestSeen]) -> Self {
        let Found { run, event, .. } = found;
        let mark = match &event.kind {
            Kind::WorkerStopped(_) if is_gone => Mark::WorkerGone { run: run.clone() },
            _ => Mark::Event(event.key()),
        };
        let seen = pull_requests.iter().find(|seen| seen.run == run);
        let what = match (event.kind, seen) {
            (Kind::CiPassed(result), Some(seen)) => What::CiPassed {
                result,
                readiness: seen.pull_request.readiness.clone(),
            },
            (kind, _) => What::Recorded(kind),
        };
        Self::new(&run, event.time, what, mark)
    }
}

fn without_covered_closings(news: Vec<News>, troubled: &BTreeSet<run::Id>) -> Vec<News> {
    let is_covered = |news: &News| news.is_closing() && troubled.contains(&news.run);
    let (covered, mut news): (Vec<_>, Vec<_>) = news.into_iter().partition(is_covered);
    for closing in covered {
        let mut others = news.iter_mut();
        let trouble = others.find(|other| other.run == closing.run && other.is_trouble());
        if let Some(trouble) = trouble {
            trouble.covers.push(closing.mark);
        }
    }
    news
}

fn active_runs(dossiers: &[Dossier]) -> impl Iterator<Item = &KnownRun> {
    dossiers.iter().flat_map(Dossier::active)
}

fn settled_news(dossier: &Dossier) -> Vec<News> {
    let mut settled = Vec::new();
    for known in &dossier.runs {
        settled.extend(report_of(known));
        settled.extend(fate_of_pull_request(known, dossier));
    }
    let news = |found| News::recorded(found, false, &[]);
    settled.into_iter().map(news).collect()
}

fn report_of(known: &KnownRun) -> Option<Found> {
    let report = known.report.as_ref()?;
    let is_current = match &known.run.end {
        None => true,
        Some(end) => {
            end.at == report.reported_at && report.findings.end_of_run() == Some(end.outcome)
        }
    };
    is_current.then(|| {
        Found::current(
            &known.id,
            report.reported_at,
            Kind::of_report(&known.id, &report.findings),
        )
    })
}

fn fate_of_pull_request(known: &KnownRun, dossier: &Dossier) -> Option<Found> {
    let outcome = known.run.outcome()?;
    let events = dossier.recorded.iter();
    let last = events
        .filter(|event| event.kind.run() == Some(&known.id))
        .filter(|event| matches!(event.kind, Kind::PrMerged(_) | Kind::PrClosed(_)))
        .max_by_key(|event| event.time)?;
    match (&last.kind, outcome) {
        (Kind::PrClosed(_), Outcome::Landed) => None,
        (kind, _) => Some(Found::current(&known.id, last.time, kind.clone())),
    }
}
