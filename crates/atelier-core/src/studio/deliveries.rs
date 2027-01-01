use std::mem;

use jiff::Timestamp;

use crate::domain::report::{Change, Findings, Statement};
use crate::domain::repository;
use crate::domain::repository::{Commit, PullRequest};
use crate::domain::run::Outcome;
use crate::domain::ticket;
use crate::github::pull_request::Target;
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;

#[derive(Debug)]
pub(crate) struct Delivery {
    pub(crate) pull_request: PullRequest,
    pub(crate) repository: repository::Name,
    earlier: Vec<Delivered>,
    latest: Delivered,
}

#[derive(Debug)]
pub(crate) struct Delivered {
    pub(crate) stored: Stored,
    reported_at: Timestamp,
    report: Change,
}

impl Delivery {
    fn delivered(&self) -> impl Iterator<Item = &Delivered> {
        self.earlier.iter().chain([&self.latest])
    }

    pub(crate) fn runs(&self) -> impl Iterator<Item = &Stored> {
        self.delivered().map(|delivered| &delivered.stored)
    }

    pub(crate) fn statements(&self) -> impl Iterator<Item = Statement<'_>> {
        self.delivered().flat_map(|delivered| {
            let Delivered {
                stored,
                reported_at,
                report,
            } = delivered;
            Statement::all_in(&stored.id, &stored.run, *reported_at, report)
        })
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
            let reported_at = report.reported_at;
            if let Findings::Change(report) = report.findings
                && let Some(pull_request) = report.pr.clone()
            {
                deliveries.add(
                    Delivered {
                        stored,
                        reported_at,
                        report,
                    },
                    pull_request,
                );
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
