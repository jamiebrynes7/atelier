use std::iter::successors;

use jiff::Timestamp;

use crate::domain::report::{Change, Findings, Statement};
use crate::domain::repository::{self, PullRequest};
use crate::domain::run::{self, Run};
use crate::storage::run::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;

pub(crate) fn refuse_open(runs: &[Stored]) -> Result<(), StudioError> {
    refuse_first_open(runs.iter())
}

pub(crate) fn refuse_open_in(
    repository: &repository::Name,
    runs: &[Stored],
) -> Result<(), StudioError> {
    let newest_first = runs.iter().rev();
    refuse_first_open(newest_first.filter(|stored| stored.run.repository == *repository))
}

fn refuse_first_open<'a>(mut runs: impl Iterator<Item = &'a Stored>) -> Result<(), StudioError> {
    match runs.find(|stored| stored.run.end.is_none()) {
        Some(open) => Err(StudioError::OpenRun {
            run: open.id.clone(),
            kind: open.run.kind,
            repository: open.run.repository.clone(),
        }),
        None => Ok(()),
    }
}

pub(crate) fn refuse_settled(stored: &Stored, runs: &[Stored]) -> Result<(), StudioError> {
    let run = &stored.id;
    if let Some(outcome) = stored.run.outcome() {
        return Err(StudioError::AlreadyEnded {
            run: run.clone(),
            outcome,
        });
    }
    match open_successor(run, runs.iter().map(|stored| (&stored.id, &stored.run))) {
        Some(by) => Err(StudioError::AlreadyContinued {
            run: run.clone(),
            by: by.clone(),
        }),
        None => Ok(()),
    }
}

pub(crate) fn open_successor<'a>(
    earlier: &run::Id,
    runs: impl Iterator<Item = (&'a run::Id, &'a Run)> + Clone,
) -> Option<&'a run::Id> {
    let open = runs.clone().filter(|(_, run)| run.end.is_none());
    let later = open.filter(|(id, run)| {
        ancestry(id, run, runs.clone()).any(|(_, run)| {
            let continues = run.continues.as_ref();
            continues.is_some_and(|continues| continues.run == *earlier)
        })
    });
    later.map(|(id, _)| id).max()
}

pub(crate) fn last_in_line<'a>(
    runs: impl Iterator<Item = (&'a run::Id, &'a Run)> + Clone,
) -> impl Iterator<Item = (&'a run::Id, &'a Run)> {
    let open = runs.clone().filter(|(_, run)| run.end.is_none());
    open.filter(move |(id, _)| open_successor(id, runs.clone()).is_none())
}

pub(crate) fn ancestry<'a>(
    id: &'a run::Id,
    run: &'a Run,
    runs: impl Iterator<Item = (&'a run::Id, &'a Run)> + Clone,
) -> impl Iterator<Item = (&'a run::Id, &'a Run)> {
    successors(Some((id, run)), move |(id, run)| {
        let continues = run.continues.as_ref()?;
        let mut older = runs.clone().filter(|(older, _)| older < id);
        older.find(|(older, _)| **older == continues.run)
    })
}

pub(crate) fn replaced_by<'a>(
    earlier: &run::Id,
    runs: impl IntoIterator<Item = (&'a run::Id, &'a Run)>,
) -> Option<&'a run::Id> {
    let successors = runs
        .into_iter()
        .filter(|(_, run)| run.goes_on_from(earlier));
    successors.map(|(id, _)| id).max()
}

#[derive(Debug)]
pub(crate) struct Reported<'a> {
    pub(crate) stored: &'a Stored,
    at: Timestamp,
    pub(crate) change: Change,
}

impl Reported<'_> {
    pub(crate) fn statements(&self) -> impl Iterator<Item = Statement<'_>> {
        Statement::all_in(&self.stored.id, &self.stored.run, self.at, &self.change)
    }
}

#[derive(Debug)]
pub(crate) struct Line<'a>(Vec<&'a Stored>);

impl<'a> Line<'a> {
    pub(crate) fn up_to(last: &'a Stored, runs: &'a [Stored]) -> Self {
        let known = runs.iter().map(|stored| (&stored.id, &stored.run));
        let earlier = ancestry(&last.id, &last.run, known).skip(1);
        let mut line = vec![last];
        line.extend(earlier.filter_map(|(id, _)| runs.iter().find(|stored| stored.id == *id)));
        Self(line)
    }

    pub(crate) fn earlier(&self) -> impl Iterator<Item = &'a Stored> {
        self.0.iter().skip(1).copied()
    }

    pub(crate) fn reports(&self, studio: &Studio) -> Result<Vec<Reported<'a>>, StudioError> {
        let mut reports = Vec::new();
        for &stored in &self.0 {
            if let Some(report) = studio.storage.report(stored)?
                && let Findings::Change(change) = report.findings
            {
                reports.push(Reported {
                    stored,
                    at: report.reported_at,
                    change,
                });
            }
        }
        Ok(reports)
    }

    pub(crate) fn pull_request(&self, studio: &Studio) -> Result<Option<PullRequest>, StudioError> {
        for stored in &self.0 {
            if let Some(Findings::Change(Change { pr: Some(pr), .. })) =
                studio.findings_of(stored)?
            {
                return Ok(Some(pr));
            }
        }
        Ok(None)
    }
}

impl Studio {
    fn findings_of(&self, stored: &Stored) -> Result<Option<Findings>, StudioError> {
        Ok(self.storage.report(stored)?.map(|report| report.findings))
    }
}
