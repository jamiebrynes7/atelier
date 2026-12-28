use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::storage::error::{AtPath, Error, Unreadable};
use crate::storage::place::{INBOX, TICKETS, WORKSTREAMS, unarchived};
use crate::storage::ticket::FILE as TICKET_FILE;
use crate::storage::workstream::FILE as WORKSTREAM_FILE;
use crate::storage::{Storage, document};

const SPECS: &str = "specs";

#[derive(Debug, Clone, Copy)]
enum Text {
    Ticket,
    Workstream,
    Spec,
}

impl Text {
    fn at(path: &Path) -> Option<Self> {
        let parts: Vec<_> = unarchived(path)
            .iter()
            .map(|part| part.to_str())
            .collect::<Option<_>>()?;
        match parts[..] {
            [INBOX, _, TICKET_FILE] => Some(Self::Ticket),
            [WORKSTREAMS, _, TICKETS, _, TICKET_FILE] => Some(Self::Ticket),
            [WORKSTREAMS, _, WORKSTREAM_FILE] => Some(Self::Workstream),
            [WORKSTREAMS, _, SPECS, _, ..] => Some(Self::Spec),
            _ => None,
        }
    }
}

impl Storage {
    pub fn commit_edits(&self, files: &[PathBuf]) -> Result<Vec<PathBuf>, Error> {
        let _change = self.begin()?;
        let root = self.root.canonicalize().at_path(&self.root)?;
        let mut edited = BTreeSet::new();
        for file in files {
            let absolute = file.canonicalize().at_path(file)?;
            let path = absolute
                .strip_prefix(&root)
                .map_err(|_| Error::NotEditable(file.clone()))?;
            let folder = path.parent().unwrap_or(path);
            match Text::at(path) {
                Some(Text::Ticket) => {
                    let ticket = self.read_ticket(folder)?.transpose()?;
                    self.check_fields(path, ticket.map(|ticket| ticket.fields))?;
                }
                Some(Text::Workstream) => {
                    let workstream = self.read_workstream(folder)?.transpose()?;
                    self.check_fields(path, workstream.map(|workstream| workstream.fields))?;
                }
                Some(Text::Spec) if absolute.is_file() => {}
                Some(Text::Spec) | None => return Err(Error::NotEditable(file.clone())),
            }
            if self.git.has_uncommitted_changes(path)? {
                edited.insert(path.to_path_buf());
            }
        }
        let edited: Vec<_> = edited.into_iter().collect();
        if !edited.is_empty() {
            self.commit_as_written(&edited, &message(&edited))?;
        }
        Ok(edited)
    }

    fn check_fields<F: Serialize + DeserializeOwned>(
        &self,
        path: &Path,
        current: Option<F>,
    ) -> Result<(), Error> {
        let Some(current) = current else {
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
            serde_json::to_value(&current)?,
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

fn changed_field(current: &Value, committed: &Value) -> Option<String> {
    current
        .as_object()?
        .iter()
        .find(|(name, value)| committed.get(name) != Some(value))
        .map(|(name, _)| name.clone())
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
