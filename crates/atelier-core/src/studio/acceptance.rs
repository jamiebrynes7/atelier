use crate::domain::kind::Deliverable;
use crate::domain::passage::Passage;
use crate::domain::report::{Judged, Verdict};
use crate::domain::repository::Commit;
use crate::domain::run::{self, Acceptance};
use crate::domain::ticket::{self, Status, Ticket};
use crate::domain::{agent, criteria};
use crate::github::pull_request::{PullRequest, Readiness, Target};
use crate::program::ask_each;
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::cleanup::Cleaning;
use crate::studio::deliveries::{Delivered, Delivery, close_if_delivered};
use crate::studio::error::StudioError;
use crate::studio::leases::check_holder;
use crate::studio::tickets::{Edited, StoredTicket, now, save_edited};
use crate::studio::triage::refuse_closed;

#[derive(Debug, Clone)]
pub struct AcceptArgs {
    pub checked: Vec<Commit>,
    pub outcome: Option<Passage>,
}

#[derive(Debug)]
pub struct Accepted {
    pub stored: StoredTicket,
    pub unmet: Vec<Unmet>,
    pub edited: Edited,
    pub delivered: Deliverable,
    pub cleaning: Cleaning,
}

#[derive(Debug)]
pub struct Unmet {
    pub run: run::Id,
    pub criterion: criteria::Id,
    pub reason: Passage,
}

#[derive(Debug, Default)]
struct Seen(Vec<PullRequest>);

impl Seen {
    fn of(&self, delivery: &Delivery) -> Option<&PullRequest> {
        let mut seen = self.0.iter();
        seen.find(|seen| seen.address == delivery.pull_request)
    }

    fn look_up(&mut self, targets: Vec<Target>) -> Result<(), StudioError> {
        for answer in ask_each(targets, |target| PullRequest::look_up_when_decided(&target)) {
            self.0.push(answer?);
        }
        Ok(())
    }
}

impl Studio {
    pub fn accept_ticket(
        &self,
        id: &ticket::Id,
        thread: &agent::Id,
        args: AcceptArgs,
    ) -> Result<Accepted, StudioError> {
        let mut seen = Seen::default();
        let (mut change, before, deliveries) = loop {
            let change = self.storage.begin()?;
            let ticket = change.ticket(id)?.ticket;
            check_acceptable(&ticket, thread)?;
            if self.deliverable_of(&ticket)? == Some(Deliverable::Answer) {
                return self.accept_answer(change, ticket, args);
            }
            if args.outcome.is_some() {
                return Err(StudioError::OutcomeWithoutAnswer(id.clone()));
            }
            let deliveries = self.deliveries(id)?;
            let pending = deliveries.pending.iter();
            let missing = pending.filter(|delivery| seen.of(delivery).is_none());
            let missing: Vec<_> = missing
                .map(|delivery| self.target(&delivery.repository, &delivery.pull_request))
                .collect::<Result<_, _>>()?;
            if missing.is_empty() {
                break (change, ticket, deliveries);
            }
            drop(change);
            seen.look_up(missing)?;
        };
        let checked = &args.checked;
        let unmet = unmet(&before, &deliveries.pending);
        let mut accepted = Vec::new();
        for delivery in &deliveries.pending {
            if let Some(seen) = seen.of(delivery) {
                accepted.push((checked_commit(seen, checked)?, delivery));
            }
        }
        let accepted_commits = accepted.iter().map(|(commit, _)| commit);
        let expected = accepted_commits.chain(&deliveries.landed);
        if let Some(commit) = checked
            .iter()
            .find(|commit| !expected.clone().any(|known| known == *commit))
        {
            return Err(StudioError::CheckedElsewhere {
                ticket: id.clone(),
                commit: commit.clone(),
            });
        }

        let at = now()?;
        let mut ticket = before.clone();
        ticket.fields.status = Status::Accepted;
        let mut is_changed = ticket != before;
        save_edited(&mut change, &before, ticket.clone())?;
        let accepted_only = ticket.clone();
        close_if_delivered(&mut ticket, &deliveries.pending);
        if ticket != accepted_only {
            is_changed = true;
            save_edited(&mut change, &accepted_only, ticket)?;
        }
        for (commit, delivery) in accepted {
            for Stored { id, run, .. } in delivery.runs() {
                if run.accepted_commit() != Some(&commit) {
                    let commit = commit.clone();
                    let mut run = run.clone();
                    run.accepted = Some(Acceptance { at, commit });
                    is_changed = true;
                    change.save_run(id.clone(), run);
                }
            }
        }
        if is_changed {
            change.commit(&format!("ticket: accept {id}"))?;
        }
        drop(change);
        let stored = self.ticket(id)?;
        Ok(Accepted {
            cleaning: self.clean_if_closed(&stored),
            stored,
            unmet,
            delivered: Deliverable::PullRequest,
            edited: match is_changed {
                true => Edited::Changed,
                false => Edited::Unchanged,
            },
        })
    }
}

fn check_acceptable(ticket: &Ticket, thread: &agent::Id) -> Result<(), StudioError> {
    refuse_closed(ticket)?;
    check_holder(ticket, thread)?;
    match ticket.fields.status {
        Status::Ready | Status::Accepted => Ok(()),
        status @ (Status::Draft | Status::Done | Status::Scrapped) => Err(StudioError::NotReady {
            id: ticket.id.clone(),
            status,
        }),
    }
}

fn checked_commit(seen: &PullRequest, checked: &[Commit]) -> Result<Commit, StudioError> {
    let pull_request = seen.address.clone();
    let head = seen.head.clone();
    if !checked.contains(&head) {
        return Err(StudioError::Unchecked { pull_request, head });
    }
    match &seen.readiness {
        Readiness::Ready | Readiness::Merged { .. } => Ok(head),
        Readiness::Blocked(obstacle) => Err(StudioError::NotMergeable {
            pull_request,
            obstacle: obstacle.clone(),
        }),
    }
}

fn unmet(ticket: &Ticket, deliveries: &[Delivery]) -> Vec<Unmet> {
    let criteria = ticket.fields.criteria.items();
    let mut unmet = Vec::new();
    for Delivered { stored, report } in deliveries.iter().map(|delivery| &delivery.latest) {
        for Judged { id, verdict } in &report.criteria {
            if let Verdict::Unmet { reason } = verdict
                && criteria.iter().any(|criterion| criterion.id == *id)
            {
                unmet.push(Unmet {
                    run: stored.id.clone(),
                    criterion: *id,
                    reason: reason.clone(),
                });
            }
        }
    }
    unmet
}
