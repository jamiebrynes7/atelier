pub mod finding;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;

use crate::domain::report::Report;
use crate::domain::run::{self, Leftover, Outcome};
use crate::domain::ticket::{self, Status, Ticket};
use crate::domain::{agent, repository};
use crate::github::pull_request::State;
use crate::paseo::presence::Presence;
use crate::storage;
use crate::storage::change::Change;
use crate::storage::place::Scope;
use crate::storage::ticket::Damaged;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::merging::Landing;
use crate::studio::outside::{Dossier, Failure, KnownRun, Source};
use crate::studio::reconciling::finding::{Finding, Situation};
use crate::studio::replacing::{Replaced, Takeover};
use crate::studio::tickets::save_edited;

#[derive(Debug, Default)]
pub struct Reconciled {
    pub corrections: Vec<Correction>,
    pub findings: Vec<Finding>,
    pub unchecked: Vec<Unchecked>,
    pub failed: Vec<FailedCorrection>,
    pub being_replaced: Vec<agent::Id>,
    pub not_replaced: Vec<NotReplaced>,
}

impl Reconciled {
    pub fn is_complete(&self) -> bool {
        self.unchecked.is_empty() && self.failed.is_empty() && self.not_replaced.is_empty()
    }

    fn drop_findings_of(&mut self, tickets: &BTreeSet<ticket::Id>) {
        self.findings
            .retain(|finding| !tickets.contains(&finding.ticket));
    }

    fn could_not_check(&mut self, ticket: &ticket::Id, failure: Failure) {
        self.unchecked.push(Unchecked {
            tickets: vec![ticket.clone()],
            failure,
        });
    }

    fn could_not_correct(&mut self, ticket: &ticket::Id, attempt: Attempt, reason: StudioError) {
        self.failed.push(FailedCorrection {
            ticket: ticket.clone(),
            attempt,
            reason,
        });
    }
}

#[derive(Debug)]
pub enum Correction {
    StartFailed {
        run: run::Id,
        left_behind: Vec<Leftover>,
    },
    Landed {
        ticket: ticket::Id,
        landed: Vec<Landing>,
    },
    LeaseRemoved {
        ticket: ticket::Id,
        thread: agent::Id,
    },
    ThreadReplaced(Box<Replaced>),
}

#[derive(Debug)]
pub struct NotReplaced {
    pub thread: agent::Id,
    pub reason: StudioError,
}

#[derive(Debug)]
pub struct Unchecked {
    pub tickets: Vec<ticket::Id>,
    pub failure: Failure,
}

#[derive(Debug)]
pub struct FailedCorrection {
    pub ticket: ticket::Id,
    pub attempt: Attempt,
    pub reason: StudioError,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attempt {
    RecordEvents,
    EndRun(run::Id),
    Land,
    RemoveLease,
}

impl Display for Attempt {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::RecordEvents => write!(f, "record what happened"),
            Self::EndRun(run) => write!(f, "end {run}, whose start was interrupted"),
            Self::Land => write!(f, "record that its PRs were merged"),
            Self::RemoveLease => write!(f, "remove its lease"),
        }
    }
}

#[derive(Debug)]
struct Record {
    ticket: Ticket,
    dossier: Dossier,
}

impl Record {
    fn ended_without_landing(&self) -> Vec<&KnownRun> {
        let address = |known: &KnownRun| known.report.as_ref()?.pull_request().cloned();
        let active: Vec<repository::PullRequest> =
            self.dossier.active().filter_map(address).collect();
        let ended = self.dossier.runs.iter().filter(|known| {
            let outcome = known.run.outcome();
            outcome.is_some_and(|outcome| outcome != Outcome::Landed)
        });
        ended
            .filter(|known| address(known).is_some_and(|address| !active.contains(&address)))
            .collect()
    }
}

#[derive(Debug)]
enum Progress {
    Settled,
    LeaseUnneeded(Box<Record>),
    Changed,
}

impl Studio {
    pub fn reconcile(&self) -> Result<Reconciled, StudioError> {
        let mut reconciled = Reconciled::default();
        let listing = self.storage.tickets(Scope::Open)?;
        for Damaged { id, reason } in listing.damaged {
            let source = id.clone().map_or(Source::Studio, Source::Ticket);
            reconciled.unchecked.push(Unchecked {
                tickets: id.into_iter().collect(),
                failure: Failure::new(source, storage::error::Error::Unreadable(reason)),
            });
        }
        let mut without_thread = BTreeSet::new();
        let mut gone = Vec::new();
        let mut held: BTreeMap<agent::Id, Vec<ticket::Id>> = BTreeMap::new();
        for ticket in listing.tickets.into_iter().map(|stored| stored.ticket) {
            match ticket.fields.lease {
                Some(holder) => held.entry(holder).or_default().push(ticket.id),
                None => {
                    without_thread.insert(ticket.id);
                }
            }
        }
        for (holder, presence) in Presence::of_each(held.keys().collect()) {
            let tickets = held.remove(&holder).unwrap_or_default();
            match presence {
                Ok(Presence::Live) => {}
                Ok(Presence::Gone) => {
                    without_thread.extend(tickets.iter().cloned());
                    gone.push((holder, BTreeSet::from_iter(tickets)));
                }
                Err(reason) => reconciled.unchecked.push(Unchecked {
                    tickets,
                    failure: Failure::new(Source::Thread(holder), reason),
                }),
            }
        }
        let mut unneeded = BTreeMap::new();
        for ticket in without_thread.clone() {
            match self.reconcile_ticket(&ticket, &mut reconciled) {
                Ok(None) | Err(StudioError::Leased { .. }) => {}
                Ok(Some(record)) => {
                    unneeded.insert(ticket, record);
                }
                Err(reason) => {
                    without_thread.remove(&ticket);
                    let failure = failure_of(&ticket, reason);
                    reconciled.could_not_check(&ticket, failure);
                }
            }
        }
        for (holder, tickets) in gone {
            match self.replace_if_needed(&holder) {
                Ok(Takeover::Replaced(replaced)) => {
                    without_thread.retain(|id| !tickets.contains(id));
                    reconciled.drop_findings_of(&tickets);
                    let correction = Correction::ThreadReplaced(replaced);
                    reconciled.corrections.push(correction);
                }
                Ok(Takeover::UnderWay) => {
                    without_thread.retain(|id| !tickets.contains(id));
                    reconciled.drop_findings_of(&tickets);
                    reconciled.being_replaced.push(holder);
                }
                Ok(Takeover::NotNeeded { held }) => {
                    reconciled.drop_findings_of(&(&tickets - &held));
                    let unneeded = held.iter().filter_map(|id| unneeded.remove(id));
                    for record in unneeded.collect::<Vec<_>>() {
                        self.remove_lease(record, &mut reconciled);
                    }
                }
                Err(reason) => reconciled.not_replaced.push(NotReplaced {
                    thread: holder,
                    reason,
                }),
            }
        }
        for ticket in without_thread {
            match self.find_merged_not_closed(&ticket) {
                Ok(finding) => reconciled.findings.extend(finding),
                Err(reason) => {
                    let failure = failure_of(&ticket, reason);
                    reconciled.could_not_check(&ticket, failure);
                }
            }
        }
        Ok(reconciled)
    }

    fn find_merged_not_closed(&self, id: &ticket::Id) -> Result<Option<Finding>, StudioError> {
        let ticket = self.storage.ticket(id)?.ticket;
        let Some(landed) = self.landed_and_idle(&ticket)? else {
            return Ok(None);
        };
        if let Some(holder) = &ticket.fields.lease
            && Presence::of(holder)? == Presence::Live
        {
            return Ok(None);
        }
        let report = self.storage.report(&landed)?;
        Ok(Some(Finding::new(
            &ticket,
            (&landed.id, &landed.run),
            report.as_ref().and_then(Report::pull_request).cloned(),
            Situation::MergedNotClosed,
        )))
    }

    fn remove_lease(&self, record: Record, reconciled: &mut Reconciled) {
        let id = record.ticket.id.clone();
        match self.try_to_remove_lease(record, reconciled) {
            Ok(()) | Err(StudioError::Leased { .. }) => {}
            Err(reason) => reconciled.could_not_correct(&id, Attempt::RemoveLease, reason),
        }
    }

    fn try_to_remove_lease(
        &self,
        mut record: Record,
        reconciled: &mut Reconciled,
    ) -> Result<(), StudioError> {
        loop {
            let Some(change) = self.begin_if_unchanged(&record)? else {
                match self.reconcile_ticket(&record.ticket.id, reconciled)? {
                    Some(changed) => record = changed,
                    None => return Ok(()),
                }
                continue;
            };
            let Some(thread) = record.ticket.fields.lease.clone() else {
                return Ok(());
            };
            let id = record.ticket.id.clone();
            self.release_dropped(change, &record.ticket)?;
            let correction = Correction::LeaseRemoved { ticket: id, thread };
            reconciled.corrections.push(correction);
            return Ok(());
        }
    }

    fn release_dropped(&self, mut change: Change<'_>, before: &Ticket) -> Result<(), StudioError> {
        let mut ticket = before.clone();
        ticket.fields.lease = None;
        save_edited(&mut change, before, ticket)?;
        let message = format!("ticket: release {}, whose thread is gone", before.id);
        Ok(change.commit(&message)?)
    }

    fn reconcile_ticket(
        &self,
        id: &ticket::Id,
        reconciled: &mut Reconciled,
    ) -> Result<Option<Record>, StudioError> {
        self.end_interrupted_starts(id, reconciled)?;
        loop {
            match self.compare(id, reconciled)? {
                Progress::Settled => return Ok(None),
                Progress::LeaseUnneeded(record) => return Ok(Some(*record)),
                Progress::Changed => {}
            }
        }
    }

    fn end_interrupted_starts(
        &self,
        id: &ticket::Id,
        reconciled: &mut Reconciled,
    ) -> Result<(), StudioError> {
        for stored in self.storage.runs_of(id)? {
            if stored.run.worker.is_some() || stored.run.end.is_some() {
                continue;
            }
            let run = stored.id;
            let undone = match self.undo_if_interrupted(&run, None) {
                Ok(Some(undone)) => undone,
                Ok(None) => continue,
                Err(claimed @ StudioError::Leased { .. }) => return Err(claimed),
                Err(reason) => {
                    reconciled.could_not_check(id, failure_of(id, reason));
                    continue;
                }
            };
            match undone.record(self) {
                Ok(left_behind) => reconciled
                    .corrections
                    .push(Correction::StartFailed { run, left_behind }),
                Err(reason) => reconciled.could_not_correct(id, Attempt::EndRun(run), reason),
            }
        }
        Ok(())
    }

    fn compare(
        &self,
        id: &ticket::Id,
        reconciled: &mut Reconciled,
    ) -> Result<Progress, StudioError> {
        let Some(record) = self.record_to_compare(id)? else {
            return Ok(Progress::Settled);
        };
        let mut outside = self.look_outside(&record.dossier, Timestamp::now());
        let ended = record.ended_without_landing();
        let mut unseen = Vec::new();
        let mut left_open = self.see_pull_requests(&ended, &mut unseen);
        left_open.retain(|seen| seen.pull_request.state() == State::Open);
        let may_have_left_open = !left_open.is_empty() || !unseen.is_empty();
        outside.failures.extend(unseen);

        let Some(change) = self.begin_if_unchanged(&record)? else {
            return Ok(Progress::Changed);
        };
        let found = std::mem::take(&mut outside.found);
        let failures = match self.record_unrecorded(change, found, &record.dossier) {
            Ok(recording) => recording
                .failures
                .into_iter()
                .map(|failure| failure.reason)
                .collect(),
            Err(reason) => vec![reason],
        };
        let is_recorded = failures.is_empty();
        let merges = match record.ticket.fields.status {
            Status::Accepted => self.merged_as_accepted(id, &outside.pull_requests)?,
            _ => None,
        };
        let can_be_corrected = is_recorded && !may_have_left_open;
        let is_done_with = can_be_corrected
            && merges.is_none()
            && record.ticket.fields.lease.is_some()
            && record.dossier.active().next().is_none()
            && outside.failures.is_empty();
        let mut is_landed = false;
        if let Some(merges) = merges.filter(|_| can_be_corrected) {
            let Some(change) = self.begin_if_unchanged(&record)? else {
                return Ok(Progress::Changed);
            };
            match self.land(change, id, &merges) {
                Ok(landed) => {
                    let ticket = id.clone();
                    let correction = Correction::Landed { ticket, landed };
                    reconciled.corrections.push(correction);
                    is_landed = true;
                }
                Err(reason) => reconciled.could_not_correct(id, Attempt::Land, reason),
            }
        }
        for reason in failures {
            reconciled.could_not_correct(id, Attempt::RecordEvents, reason);
        }
        if !is_landed {
            let findings = Finding::all_in(&record, &outside, &left_open);
            reconciled.findings.extend(findings);
        }
        for failure in outside.failures {
            reconciled.could_not_check(id, failure);
        }
        Ok(if is_landed {
            Progress::Changed
        } else if is_done_with {
            Progress::LeaseUnneeded(Box::new(record))
        } else {
            Progress::Settled
        })
    }

    fn record_to_compare(&self, id: &ticket::Id) -> Result<Option<Record>, StudioError> {
        let ticket = self.storage.ticket(id)?.ticket;
        if ticket.fields.status.is_closed() {
            return Ok(None);
        }
        let dossier = self.dossier(id)?;
        let is_concerned = ticket.fields.lease.is_some() || dossier.active().next().is_some();
        Ok(is_concerned.then_some(Record { ticket, dossier }))
    }

    fn begin_if_unchanged(&self, record: &Record) -> Result<Option<Change<'_>>, StudioError> {
        let (change, ticket) = self.begin_unless_held(&record.ticket.id, None)?;
        let is_unchanged =
            ticket == record.ticket && self.dossier(&ticket.id)?.runs == record.dossier.runs;
        Ok(is_unchanged.then_some(change))
    }
}

fn failure_of(ticket: &ticket::Id, reason: StudioError) -> Failure {
    match reason {
        StudioError::LeaseUnclear { holder, reason, .. } => {
            Failure::new(Source::Thread(holder), reason)
        }
        StudioError::Paseo(reason) => Failure::new(Source::Paseo, reason),
        reason => Failure::new(Source::Ticket(ticket.clone()), reason),
    }
}
