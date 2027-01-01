use std::io;

use crate::domain::criteria::Criterion;
use crate::domain::kind::Deliverable;
use crate::domain::report::{Findings, Report, Statement};
use crate::domain::run::Outcome;
use crate::domain::ticket::Ticket;
use crate::storage::document::Malformed;
use crate::storage::error::{Error, Unreadable};
use crate::storage::run::{REPORT_FILE, Stored};
use crate::studio::Studio;
use crate::studio::error::StudioError;

#[derive(Debug)]
pub struct Coverage {
    pub uncovered: Vec<Criterion>,
    pub unreadable: Vec<Unreadable>,
}

impl Studio {
    pub(crate) fn coverage_of(&self, ticket: &Ticket) -> Result<Option<Coverage>, StudioError> {
        if self.deliverable_of(ticket)? != Some(Deliverable::PullRequest) {
            return Ok(None);
        }
        let mut unreadable = Vec::new();
        let mut landed = Vec::new();
        for entry in self.storage.entries_of(&ticket.id)? {
            let stored = match entry.into_stored() {
                Ok(stored) if stored.run.outcome() == Some(Outcome::Landed) => stored,
                Ok(_) => continue,
                Err(reason) => {
                    unreadable.push(reason);
                    continue;
                }
            };
            match self.report_of_landed(&stored) {
                Ok(report) => landed.push((stored, report)),
                Err(error) => unreadable.push(error.into_unreadable()?),
            }
        }
        let mut statements = Vec::new();
        for (stored, report) in &landed {
            if let Findings::Change(change) = &report.findings {
                let Stored { id, run, .. } = stored;
                statements.extend(Statement::all_in(id, run, report.reported_at, change));
            }
        }
        Ok(Some(Coverage {
            uncovered: Statement::uncovered(ticket.fields.criteria.items(), statements),
            unreadable,
        }))
    }

    fn report_of_landed(&self, stored: &Stored) -> Result<Report, Error> {
        let missing = || Unreadable {
            path: stored.folder.join(REPORT_FILE),
            reason: Malformed::NotRead(io::ErrorKind::NotFound.into()),
        };
        let report = self.storage.report(stored)?;
        Ok(report.ok_or_else(missing)?)
    }
}
