use std::collections::BTreeMap;

use jiff::Timestamp;

use crate::domain::agent;
use crate::domain::repository::{self, Commit, MergeMethod, MergePolicy, Settings};
use crate::domain::run::{self, End, Outcome};
use crate::domain::ticket::{self, Status};
use crate::github::merging::{AllowedMethods, merge};
use crate::github::pull_request::{Obstacle, PullRequest, Readiness, Target};
use crate::program::ask_each;
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::cleanup::Kept;
use crate::studio::deliveries::{Delivery, close_if_delivered};
use crate::studio::error::StudioError;
use crate::studio::leases::check_holder;
use crate::studio::tickets::{StoredTicket, save_edited};
use crate::studio::triage::refuse_closed;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    Given,
    NotGiven,
}

#[derive(Debug)]
pub struct Merged {
    pub stored: StoredTicket,
    pub landed: Vec<Landing>,
    pub kept: Vec<Kept>,
    pub refusal: Option<StudioError>,
}

#[derive(Debug)]
pub struct Landing {
    pub run: run::Id,
    pub pull_request: repository::PullRequest,
    pub commit: Commit,
    pub merged_at: Timestamp,
}

#[derive(Debug)]
struct Mergeable {
    target: Target,
    repository: repository::Name,
    commit: Commit,
}

#[derive(Debug)]
struct Merge {
    pull_request: repository::PullRequest,
    commit: Commit,
    at: Timestamp,
}

enum Progress {
    ToMerge,
    AlreadyDone,
}

enum Standing {
    Mergeable(Mergeable),
    Merged(Merge),
}

impl Standing {
    fn look_up(accepted: Mergeable) -> Result<Self, StudioError> {
        let seen = PullRequest::look_up_when_decided(&accepted.target)?;
        Self::of(seen, accepted)
    }

    fn of(seen: PullRequest, accepted: Mergeable) -> Result<Self, StudioError> {
        let is_accepted = seen.head == accepted.commit;
        let pull_request = seen.address;
        match seen.readiness {
            Readiness::Merged { at } if is_accepted => Ok(Self::Merged(Merge {
                pull_request,
                commit: accepted.commit,
                at,
            })),
            Readiness::Merged { .. } => Err(StudioError::OtherCommitMerged {
                pull_request,
                merged: seen.head,
                accepted: accepted.commit,
            }),
            Readiness::Blocked(obstacle) if is_accepted || obstacle == Obstacle::Closed => {
                Err(StudioError::NotMergeable {
                    pull_request,
                    obstacle,
                })
            }
            Readiness::Ready if is_accepted => Ok(Self::Mergeable(accepted)),
            Readiness::Ready | Readiness::Blocked(_) => Err(StudioError::NewerCommit {
                pull_request,
                head: seen.head,
                accepted: accepted.commit,
            }),
        }
    }
}

impl Studio {
    pub fn merge_ticket(
        &self,
        id: &ticket::Id,
        thread: &agent::Id,
        approval: Approval,
    ) -> Result<Merged, StudioError> {
        let mut landed = Vec::new();
        let refusal = match self.land_all(id, thread, approval, &mut landed) {
            Err(refusal) if landed.is_empty() => return Err(refusal),
            result => result.err(),
        };
        Ok(Merged {
            kept: self.clean_runs_of(id)?,
            stored: self.ticket(id)?,
            landed,
            refusal,
        })
    }

    fn land_all(
        &self,
        id: &ticket::Id,
        thread: &agent::Id,
        approval: Approval,
        landed: &mut Vec<Landing>,
    ) -> Result<(), StudioError> {
        match self.check_mergeable(id, thread)? {
            Progress::AlreadyDone => return Ok(()),
            Progress::ToMerge => {}
        }
        let pending = self.deliveries(id)?.pending;
        if pending.is_empty() {
            return self.close_delivered(id);
        }
        let mut waiting = Vec::new();
        let mut refusals = Vec::new();
        let accepted = pending.iter().map(|delivery| self.accepted(delivery));
        for standing in ask_each(accepted.collect(), |accepted| Standing::look_up(accepted?)) {
            match standing {
                Ok(Standing::Merged(merge)) => landed.extend(self.land(id, &merge)?),
                Ok(Standing::Mergeable(mergeable)) => waiting.push(mergeable),
                Err(refusal) => refusals.push(refusal),
            }
        }
        if let Some(refusal) = refusals.into_iter().next() {
            return Err(refusal);
        }
        for (mergeable, method) in self.permitted(waiting, approval)? {
            match self.check_mergeable(id, thread)? {
                Progress::AlreadyDone => return Ok(()),
                Progress::ToMerge => self.check_still_accepted(id, &mergeable)?,
            }
            let merge = carry_out(mergeable, method)?;
            landed.extend(self.land(id, &merge)?);
        }
        Ok(())
    }

    fn check_mergeable(
        &self,
        id: &ticket::Id,
        thread: &agent::Id,
    ) -> Result<Progress, StudioError> {
        let ticket = self.storage.ticket(id)?.ticket;
        if ticket.fields.status == Status::Done {
            return Ok(Progress::AlreadyDone);
        }
        refuse_closed(&ticket)?;
        check_holder(&ticket, thread)?;
        match ticket.fields.status {
            Status::Accepted => Ok(Progress::ToMerge),
            status => Err(StudioError::NotAccepted {
                id: id.clone(),
                status,
            }),
        }
    }

    fn check_still_accepted(
        &self,
        id: &ticket::Id,
        mergeable: &Mergeable,
    ) -> Result<(), StudioError> {
        let address = &mergeable.target.address;
        let is_accepted = self.deliveries(id)?.pending.iter().any(|delivery| {
            delivery.pull_request == *address
                && delivery.accepted_commit() == Some(&mergeable.commit)
        });
        match is_accepted {
            true => Ok(()),
            false => Err(StudioError::NoLongerAccepted(address.clone())),
        }
    }

    fn accepted(&self, delivery: &Delivery) -> Result<Mergeable, StudioError> {
        let pull_request = &delivery.pull_request;
        let Some(commit) = delivery.accepted_commit() else {
            return Err(StudioError::NoAcceptedCommit(pull_request.clone()));
        };
        Ok(Mergeable {
            target: self.target(&delivery.repository, pull_request)?,
            repository: delivery.repository.clone(),
            commit: commit.clone(),
        })
    }

    fn permitted(
        &self,
        waiting: Vec<Mergeable>,
        approval: Approval,
    ) -> Result<Vec<(Mergeable, MergeMethod)>, StudioError> {
        let mut settings: BTreeMap<_, Settings> = BTreeMap::new();
        for Mergeable { repository, .. } in &waiting {
            let stored = self.storage.repository(repository)?;
            settings.insert(repository.clone(), stored.repository.settings);
        }
        let needs_approval: Vec<_> = waiting
            .iter()
            .filter(|mergeable| settings[&mergeable.repository].merge_policy == MergePolicy::Ask)
            .map(|mergeable| mergeable.target.address.clone())
            .collect();
        if approval == Approval::NotGiven && !needs_approval.is_empty() {
            return Err(StudioError::ApprovalNeeded(needs_approval));
        }
        for (repository, settings) in &settings {
            check_method(repository, settings)?;
        }
        Ok(waiting
            .into_iter()
            .map(|mergeable| {
                let method = settings[&mergeable.repository].merge_method;
                (mergeable, method)
            })
            .collect())
    }

    fn land(&self, id: &ticket::Id, merge: &Merge) -> Result<Vec<Landing>, StudioError> {
        let mut change = self.storage.begin()?;
        let (landing, pending): (Vec<_>, Vec<_>) = self
            .deliveries(id)?
            .pending
            .into_iter()
            .partition(|delivery| delivery.pull_request == merge.pull_request);
        let runs: Vec<_> = landing.iter().flat_map(Delivery::runs).collect();
        if runs.is_empty() {
            return Ok(Vec::new());
        }
        let mut landed = Vec::new();
        for Stored {
            id: run,
            run: record,
            ..
        } in runs
        {
            let mut record = record.clone();
            let end = End {
                at: merge.at,
                outcome: Outcome::Landed,
                failed_dispatch: None,
            };
            let ended = record.finish(run, end);
            change.record(id.clone(), ended);
            change.save_run(run.clone(), record);
            landed.push(Landing {
                run: run.clone(),
                pull_request: merge.pull_request.clone(),
                commit: merge.commit.clone(),
                merged_at: merge.at,
            });
        }
        let names: Vec<_> = landed
            .iter()
            .map(|landing| landing.run.to_string())
            .collect();
        let names = names.join(", ");
        let before = change.ticket(id)?.ticket;
        let mut ticket = before.clone();
        close_if_delivered(&mut ticket, &pending);
        let message = if ticket == before {
            format!("run: land {names}")
        } else {
            save_edited(&mut change, &before, ticket)?;
            format!("ticket: close {id}, which {names} landed")
        };
        change.commit(&message)?;
        Ok(landed)
    }

    fn close_delivered(&self, id: &ticket::Id) -> Result<(), StudioError> {
        self.change_ticket(id, &format!("ticket: close {id}"), |ticket| {
            close_if_delivered(ticket, &self.deliveries(id)?.pending);
            Ok(())
        })
        .map(drop)
    }
}

fn check_method(repository: &repository::Name, settings: &Settings) -> Result<(), StudioError> {
    let allowed = match AllowedMethods::of(&settings.remote) {
        Ok(allowed) => allowed.list(),
        Err(reason) => {
            return Err(StudioError::MethodsUnknown {
                repository: repository.clone(),
                reason,
            });
        }
    };
    match allowed.contains(&settings.merge_method) {
        true => Ok(()),
        false => Err(StudioError::MethodNotAllowed {
            repository: repository.clone(),
            method: settings.merge_method,
            allowed,
        }),
    }
}

fn carry_out(mergeable: Mergeable, method: MergeMethod) -> Result<Merge, StudioError> {
    let target = &mergeable.target;
    let pull_request = target.address.clone();
    let requested = merge(&pull_request, &mergeable.commit, method);
    let seen = match &requested {
        Ok(()) => PullRequest::look_up_when_merged(target),
        Err(_) => PullRequest::look_up(target),
    };
    match (requested, seen) {
        (_, Ok(seen)) if seen.is_merged() => match Standing::of(seen, mergeable)? {
            Standing::Merged(merge) => Ok(merge),
            Standing::Mergeable(_) => Err(StudioError::MergePending(pull_request)),
        },
        (Err(reason), _) => Err(StudioError::MergeFailed {
            pull_request,
            reason,
        }),
        (Ok(()), Err(failed)) => Err(failed.into()),
        (Ok(()), Ok(_)) => Err(StudioError::MergePending(pull_request)),
    }
}
