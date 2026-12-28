use std::mem;

use crate::domain::report::{Change, Findings};
use crate::domain::repository;
use crate::domain::repository::{Commit, PullRequest};
use crate::domain::run::Outcome;
use crate::domain::ticket::{self, Status, Ticket};
use crate::github::pull_request::Target;
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;

#[derive(Debug)]
pub(crate) struct Delivery {
    pub(crate) pull_request: PullRequest,
    pub(crate) repository: repository::Name,
    earlier: Vec<Delivered>,
    pub(crate) latest: Delivered,
}

#[derive(Debug)]
pub(crate) struct Delivered {
    pub(crate) stored: Stored,
    pub(crate) report: Change,
}

impl Delivery {
    pub(crate) fn runs(&self) -> impl Iterator<Item = &Stored> {
        let runs = self.earlier.iter().chain([&self.latest]);
        runs.map(|delivered| &delivered.stored)
    }

    pub(crate) fn accepted_commit(&self) -> Option<&Commit> {
        self.latest.stored.run.accepted_commit()
    }
}

#[derive(Debug, Default)]
pub(crate) struct Deliveries {
    pub(crate) pending: Vec<Delivery>,
    pub(crate) landed: Vec<Commit>,
}

impl Deliveries {
    fn add(&mut self, latest: Delivered, pull_request: PullRequest) {
        let mut pending = self.pending.iter_mut();
        match pending.find(|delivery| delivery.pull_request == pull_request) {
            Some(delivery) => {
                let earlier = mem::replace(&mut delivery.latest, latest);
                delivery.earlier.push(earlier);
            }
            None => self.pending.push(Delivery {
                pull_request,
                repository: latest.stored.run.repository.clone(),
                earlier: Vec::new(),
                latest,
            }),
        }
    }
}

pub(crate) fn close_if_delivered(ticket: &mut Ticket, pending: &[Delivery]) {
    if pending.is_empty() && ticket.fields.status == Status::Accepted {
        ticket.fields.status = Status::Done;
    }
}

impl Studio {
    pub(crate) fn deliveries(&self, ticket: &ticket::Id) -> Result<Deliveries, StudioError> {
        let mut deliveries = Deliveries::default();
        for stored in self.storage.runs_of(ticket)? {
            match stored.run.outcome() {
                Some(Outcome::Landed) => {
                    deliveries
                        .landed
                        .extend(stored.run.accepted_commit().cloned());
                    continue;
                }
                Some(
                    Outcome::Answered | Outcome::Rejected | Outcome::Failed | Outcome::Abandoned,
                ) => continue,
                None => {}
            }
            let report = self
                .storage
                .report(&stored)?
                .ok_or_else(|| StudioError::NoSavedReport(stored.id.clone()))?;
            if let Findings::Change(report) = report.findings
                && let Some(pull_request) = report.pr.clone()
            {
                deliveries.add(Delivered { stored, report }, pull_request);
            }
        }
        Ok(deliveries)
    }

    pub(crate) fn target(
        &self,
        repository: &repository::Name,
        address: &PullRequest,
    ) -> Result<Target, StudioError> {
        let settings = self.storage.repository(repository)?.repository.settings;
        Ok(Target {
            address: address.clone(),
            base: settings.base_branch,
        })
    }
}
