pub mod finding;

use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;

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
use crate::studio::cleanup::Cleaning;
use crate::studio::error::StudioError;
use crate::studio::merging::{Landing, Merge};
use crate::studio::outside::{Dossier, Failure, KnownRun, Source};
use crate::studio::reconciling::finding::Finding;
use crate::studio::tickets::save_edited;

#[derive(Debug, Default)]
pub struct Reconciled {
    pub corrections: Vec<Correction>,
    pub findings: Vec<Finding>,
    pub unchecked: Vec<Unchecked>,
    pub failed: Vec<FailedCorrection>,
}

impl Reconciled {
    pub fn is_complete(&self) -> bool {
        let mut corrections = self.corrections.iter();
        self.unchecked.is_empty()
            && self.failed.is_empty()
            && corrections.all(|correction| match correction {
                Correction::Closed { cleaning, .. } => !cleaning.has_trouble(),
                Correction::StartFailed { .. } | Correction::LeaseRemoved { .. } => true,
            })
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
    Closed {
        ticket: ticket::Id,
        landed: Vec<Landing>,
        cleaning: Cleaning,
    },
    LeaseRemoved {
        ticket: ticket::Id,
        thread: agent::Id,
    },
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
    Close,
    RemoveLease,
}

impl Display for Attempt {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::RecordEvents => write!(f, "record what happened"),
            Self::EndRun(run) => write!(f, "end {run}, whose start was interrupted"),
            Self::Close => write!(f, "close it"),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Progress {
    Settled,
    ChangedMeanwhile,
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
        let mut without_thread = Vec::new();
        let mut held: BTreeMap<agent::Id, Vec<ticket::Id>> = BTreeMap::new();
        for ticket in listing.tickets.into_iter().map(|stored| stored.ticket) {
            match ticket.fields.lease {
                Some(holder) => held.entry(holder).or_default().push(ticket.id),
                None => without_thread.push(ticket.id),
            }
        }
        for (holder, presence) in Presence::of_each(held.keys().collect()) {
            let tickets = held.remove(&holder).unwrap_or_default();
            match presence {
                Ok(Presence::Live) => {}
                Ok(Presence::Gone) => without_thread.extend(tickets),
                Err(reason) => reconciled.unchecked.push(Unchecked {
                    tickets,
                    failure: Failure::new(Source::Thread(holder), reason),
                }),
            }
        }
        without_thread.sort();
        for ticket in without_thread {
            match self.reconcile_ticket(&ticket, &mut reconciled) {
                Ok(()) | Err(StudioError::Leased { .. }) => {}
                Err(reason) => {
                    let failure = failure_of(&ticket, reason);
                    reconciled.could_not_check(&ticket, failure);
                }
            }
        }
        Ok(reconciled)
    }

    fn reconcile_ticket(
        &self,
        id: &ticket::Id,
        reconciled: &mut Reconciled,
    ) -> Result<(), StudioError> {
        self.end_interrupted_starts(id, reconciled)?;
        while self.compare(id, reconciled)? == Progress::ChangedMeanwhile {}
        Ok(())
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
            let undone = match self.undo_if_interrupted(&run) {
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
            return Ok(Progress::ChangedMeanwhile);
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
        let is_done_with = record.dossier.active().next().is_none() && outside.failures.is_empty();
        let thread = record.ticket.fields.lease.clone();
        let correction = match (merges, thread) {
            _ if !is_recorded || may_have_left_open => None,
            (Some(merges), _) => Some(Planned::Close(merges)),
            (None, Some(thread)) if is_done_with => Some(Planned::RemoveLease(thread)),
            _ => None,
        };
        let mut is_corrected = false;
        if let Some(correction) = correction {
            let Some(change) = self.begin_if_unchanged(&record)? else {
                return Ok(Progress::ChangedMeanwhile);
            };
            let attempt = correction.attempt();
            match self.carry_out(correction, change, &record.ticket) {
                Ok(correction) => {
                    reconciled.corrections.push(correction);
                    is_corrected = true;
                }
                Err(reason) => reconciled.could_not_correct(id, attempt, reason),
            }
        }
        for reason in failures {
            reconciled.could_not_correct(id, Attempt::RecordEvents, reason);
        }
        if !is_corrected {
            let findings = Finding::all_in(&record, &outside, &left_open);
            reconciled.findings.extend(findings);
        }
        for failure in outside.failures {
            reconciled.could_not_check(id, failure);
        }
        Ok(Progress::Settled)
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

    fn carry_out(
        &self,
        planned: Planned,
        mut change: Change<'_>,
        before: &Ticket,
    ) -> Result<Correction, StudioError> {
        let id = before.id.clone();
        match planned {
            Planned::Close(merges) => {
                let landed = self.land(change, &id, &merges)?;
                Ok(Correction::Closed {
                    cleaning: self.clean_if_closed(&self.ticket(&id)?),
                    ticket: id,
                    landed,
                })
            }
            Planned::RemoveLease(thread) => {
                let mut ticket = before.clone();
                ticket.fields.lease = None;
                save_edited(&mut change, before, ticket)?;
                change.commit(&format!("ticket: release {id}, whose thread is gone"))?;
                Ok(Correction::LeaseRemoved { ticket: id, thread })
            }
        }
    }
}

#[derive(Debug)]
enum Planned {
    Close(Vec<Merge>),
    RemoveLease(agent::Id),
}

impl Planned {
    fn attempt(&self) -> Attempt {
        match self {
            Self::Close(_) => Attempt::Close,
            Self::RemoveLease(_) => Attempt::RemoveLease,
        }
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
