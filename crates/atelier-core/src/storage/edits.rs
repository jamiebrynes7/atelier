use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::domain::settings::Settings;
use crate::domain::{host, instructions, repository, ticket, workstream};
use crate::storage::error::{AtPath, Error, Unreadable};
use crate::storage::host::HOSTS;
use crate::storage::instructions::{INSTRUCTIONS, name_of};
use crate::storage::kind::{KINDS, is_part};
use crate::storage::outcome::FILE as OUTCOME_FILE;
use crate::storage::place::{INBOX, TICKETS, WORKSTREAMS, unarchived};
use crate::storage::repository::{BRIEF_FILE, CONFIG_FILE, REPOSITORIES};
use crate::storage::run::RUNS;
use crate::storage::ticket::FILE as TICKET_FILE;
use crate::storage::workstream::FILE as WORKSTREAM_FILE;
use crate::storage::{CONFIG, Storage, document};

const SPECS: &str = "specs";

#[derive(Debug, Clone, Copy)]
enum Text {
    Ticket,
    Outcome,
    Workstream,
    Prose,
    RepositorySettings,
    StudioSettings,
    HostSettings,
    Instructions(instructions::Name),
    Kind,
    Run,
}

impl Text {
    fn at(path: &Path) -> Option<Self> {
        let local = host::Name::Local.as_str();
        match names(path)?[..] {
            [CONFIG] => Some(Self::StudioSettings),
            [HOSTS, host, CONFIG_FILE] if host == local => Some(Self::HostSettings),
            [REPOSITORIES, _, CONFIG_FILE] => Some(Self::RepositorySettings),
            [REPOSITORIES, _, BRIEF_FILE] => Some(Self::Prose),
            [INSTRUCTIONS, file] => name_of(file).map(Self::Instructions),
            [KINDS, _, file] if is_part(file) => Some(Self::Kind),
            _ => Self::of_work(unarchived(path)),
        }
    }

    fn of_work(path: &Path) -> Option<Self> {
        match names(path)?[..] {
            [INBOX, _, RUNS, ..] => Some(Self::Run),
            [WORKSTREAMS, _, TICKETS, _, RUNS, ..] => Some(Self::Run),
            [INBOX, _, TICKET_FILE] => Some(Self::Ticket),
            [WORKSTREAMS, _, TICKETS, _, TICKET_FILE] => Some(Self::Ticket),
            [INBOX, _, OUTCOME_FILE] => Some(Self::Outcome),
            [WORKSTREAMS, _, TICKETS, _, OUTCOME_FILE] => Some(Self::Outcome),
            [WORKSTREAMS, _, WORKSTREAM_FILE] => Some(Self::Workstream),
            [WORKSTREAMS, _, SPECS, _, ..] => Some(Self::Prose),
            _ => None,
        }
    }
}

impl Storage {
    pub fn commit_edits(&self, files: &[PathBuf]) -> Result<Vec<PathBuf>, Error> {
        let _change = self.begin()?;
        let root = self.resolved_root()?;
        let mut edited = BTreeSet::new();
        for file in files {
            let absolute = file.canonicalize().at_path(file)?;
            let path = absolute
                .strip_prefix(&root)
                .map_err(|_| Error::NotEditable(file.clone()))?;
            match Text::at(path) {
                Some(Text::Ticket) => self.check_fields::<ticket::Fields>(path)?,
                Some(Text::Outcome) => self.check_outcome(path)?,
                Some(Text::Workstream) => self.check_fields::<workstream::Fields>(path)?,
                Some(Text::StudioSettings) => self.check_settings::<Settings>(path)?,
                Some(Text::RepositorySettings) => {
                    self.check_settings::<repository::Settings>(path)?;
                }
                Some(Text::HostSettings) => {
                    self.read_settings::<host::Settings>(path)?.transpose()?;
                }
                Some(Text::Instructions(name)) => {
                    self.template(name)?;
                }
                Some(Text::Kind) => self.check_kind_of(path)?,
                Some(Text::Run) => return Err(Error::RunChangedByHand(path.to_path_buf())),
                Some(Text::Prose) if absolute.is_file() => {}
                Some(Text::Prose) | None => return Err(Error::NotEditable(file.clone())),
            }
            if self.git.first_uncommitted_of(&[path])?.is_some() {
                edited.insert(path.to_path_buf());
            }
        }
        let edited: Vec<_> = edited.into_iter().collect();
        if !edited.is_empty() {
            self.commit_as_written(&edited, &message(&edited))?;
        }
        Ok(edited)
    }

    fn check_settings<S: DeserializeOwned>(&self, path: &Path) -> Result<(), Error> {
        self.read_settings::<S>(path)?.transpose()?;
        match self.git.is_tracked(path)? {
            true => Ok(()),
            false => Err(Error::NotCreatedHere(path.to_path_buf())),
        }
    }

    fn check_outcome(&self, path: &Path) -> Result<(), Error> {
        if !self.git.is_tracked(path)? {
            return Err(Error::OutcomeNotSaved(path.to_path_buf()));
        }
        match self.read_outcome(path)? {
            Some(_) => Ok(()),
            None => Err(Error::EmptyOutcome(path.to_path_buf())),
        }
    }

    fn check_fields<F: Serialize + DeserializeOwned>(&self, path: &Path) -> Result<(), Error> {
        let Some(current) = self.read_document::<F>(path)?.transpose()? else {
            return Err(Error::NotEditable(path.to_path_buf()));
        };
        if !self.git.is_tracked(path)? {
            return Err(Error::NotCreatedHere(path.to_path_buf()));
        }
        let committed = self.git.committed_content(path)?.into_bytes();
        let committed = document::parse::<F>(committed).map_err(|reason| Unreadable {
            path: path.to_path_buf(),
            reason,
        })?;
        let (current, committed) = (
            serde_json::to_value(&current.fields)?,
            serde_json::to_value(&committed.fields)?,
        );
        match changed_field(&current, &committed) {
            Some(field) => Err(Error::FieldChangedByHand {
                path: path.to_path_buf(),
                field,
            }),
            None => Ok(()),
        }
    }
}

fn names(path: &Path) -> Option<Vec<&str>> {
    path.iter().map(|part| part.to_str()).collect()
}

fn changed_field(current: &Value, committed: &Value) -> Option<String> {
    let (current, committed) = (current.as_object()?, committed.as_object()?);
    current
        .keys()
        .chain(committed.keys())
        .find(|&name| current.get(name) != committed.get(name))
        .cloned()
}

fn message(edited: &[PathBuf]) -> String {
    let names: Vec<_> = edited
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    match &names[..] {
        [name] => format!("studio: edit {name}"),
        _ => format!("studio: edit {} files\n\n{}", names.len(), names.join("\n")),
    }
}
