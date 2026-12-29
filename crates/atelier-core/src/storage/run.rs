use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::domain::report::Report;
use crate::domain::run::{Id, InvalidNumber, Number, Run};
use crate::domain::ticket::{self, Home};
use crate::domain::workstream;
use crate::storage::Storage;
use crate::storage::document::Malformed;
use crate::storage::error::{AtPath, Error, Unreadable};
use crate::storage::lock::Lock;
use crate::storage::place::Scope;

pub(crate) const RUNS: &str = "runs";
pub(crate) const FILE: &str = "run.json";
pub(crate) const BRIEF_FILE: &str = "brief.md";
pub(crate) const REPORT_FILE: &str = "report.json";
const STARTS: &str = "atelier-starts";

#[derive(Debug)]
pub struct Stored {
    pub id: Id,
    pub run: Run,
    pub folder: PathBuf,
}

#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) id: Id,
    pub(crate) run: Result<Run, Unreadable>,
    pub(crate) has_report: bool,
}

impl Entry {
    pub(crate) fn may_be_active(&self) -> bool {
        let has_ended = self.run.as_ref().is_ok_and(|run| run.end.is_some());
        !has_ended && !self.has_report
    }
}

impl Storage {
    pub fn run(&self, id: &Id) -> Result<Stored, Error> {
        let folder = self.run_folder(id)?;
        match self.read_run(&folder)? {
            Some(run) => Ok(Stored {
                id: id.clone(),
                run: run?,
                folder,
            }),
            None => Err(Error::UnknownRun(id.clone())),
        }
    }

    pub(crate) fn report(&self, stored: &Stored) -> Result<Option<Report>, Error> {
        let path = stored.folder.join(REPORT_FILE);
        let content = match fs::read(self.root.join(&path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            content => content.at_path(&path)?,
        };
        match Report::parse(stored.run.kind, &content) {
            Ok(report) => Ok(Some(report)),
            Err(error) => Err(Error::Unreadable(Unreadable {
                path,
                reason: Malformed::Record(error),
            })),
        }
    }

    pub(crate) fn unused_run_number(&self, ticket: &ticket::Id) -> Result<Number, Error> {
        let runs = self.ticket(ticket)?.folder().join(RUNS);
        let folders = self.folders_in::<Number, InvalidNumber>(&runs)?;
        let last = folders
            .into_iter()
            .filter_map(|folder| folder.id.ok())
            .max();
        Ok(last.map_or(Number::FIRST, Number::next))
    }

    pub(crate) fn runs_of(&self, ticket: &ticket::Id) -> Result<Vec<Stored>, Error> {
        let folder = self.ticket(ticket)?.folder().to_path_buf();
        let mut runs = Vec::new();
        for Entry { id, run, .. } in self.runs_in(ticket, &folder)? {
            runs.push(Stored {
                folder: folder_in(&folder, id.number),
                run: run?,
                id,
            });
        }
        runs.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(runs)
    }

    pub(crate) fn runs(&self) -> Result<Vec<Entry>, Error> {
        let mut runs = Vec::new();
        for &shelf in Scope::Everywhere.shelves() {
            let mut homes = vec![Home::Inbox];
            let workstreams = self.folders_in::<workstream::Id, _>(&shelf.workstreams())?;
            homes.extend(
                workstreams
                    .into_iter()
                    .filter_map(|folder| folder.id.ok())
                    .map(Home::Workstream),
            );
            for home in homes {
                for ticket in self.folders_in::<ticket::Id, _>(&shelf.tickets(&home))? {
                    if let Ok(id) = ticket.id {
                        runs.extend(self.runs_in(&id, &ticket.path)?);
                    }
                }
            }
        }
        Ok(runs)
    }

    pub(crate) fn entries_of(&self, ticket: &ticket::Id) -> Result<Vec<Entry>, Error> {
        let folder = self.ticket(ticket)?.folder().to_path_buf();
        self.runs_in(ticket, &folder)
    }

    fn runs_in(&self, ticket: &ticket::Id, folder: &Path) -> Result<Vec<Entry>, Error> {
        let mut runs = Vec::new();
        for folder in self.folders_in::<Number, InvalidNumber>(&folder.join(RUNS))? {
            let Ok(number) = folder.id else {
                continue;
            };
            let Some(run) = self.read_run(&folder.path)? else {
                continue;
            };
            runs.push(Entry {
                id: Id {
                    ticket: ticket.clone(),
                    number,
                },
                run,
                has_report: self.root.join(&folder.path).join(REPORT_FILE).is_file(),
            });
        }
        Ok(runs)
    }

    pub(crate) fn try_to_lock_start(&self, id: &Id) -> Result<Option<Lock>, Error> {
        let folder = self.git.common_directory()?.join(STARTS);
        Lock::try_take(&folder.join(format!("{id}.lock")))
    }

    pub(crate) fn run_folder(&self, id: &Id) -> Result<PathBuf, Error> {
        let ticket = self.ticket(&id.ticket)?;
        Ok(folder_in(ticket.folder(), id.number))
    }

    fn read_run(&self, folder: &Path) -> Result<Option<Result<Run, Unreadable>>, Error> {
        let path = folder.join(FILE);
        let content = match fs::read(self.root.join(&path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            content => content.at_path(&path)?,
        };
        Ok(Some(serde_json::from_slice(&content).map_err(|error| {
            Unreadable {
                path,
                reason: Malformed::Record(error),
            }
        })))
    }
}

pub(crate) fn folder_in(ticket: &Path, number: Number) -> PathBuf {
    ticket.join(RUNS).join(number.to_string())
}

pub(crate) fn render(record: &impl Serialize) -> Result<Vec<u8>, serde_json::Error> {
    let mut content = serde_json::to_vec_pretty(record)?;
    content.push(b'\n');
    Ok(content)
}
