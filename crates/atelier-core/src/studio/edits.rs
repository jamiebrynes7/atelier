use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::document::{Document, Fields};
use crate::studio::error::{AtPath, StudioError, UnreadableDocument};
use crate::studio::places::{TICKETS, restored};
use crate::studio::tickets::TICKET_FILE;
use crate::studio::workstreams::WORKSTREAM_FILE;
use crate::studio::{INBOX, Studio, WORKSTREAMS};
use crate::ticket::fields::TicketFields;
use crate::workstream::WorkstreamFields;

const SPECS: &str = "specs";

#[derive(Debug, Clone, Copy)]
enum Text {
    Ticket,
    Workstream,
    Spec,
}

impl Text {
    fn at(path: &Path) -> Option<Self> {
        let parts: Vec<_> = restored(path)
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

impl Studio {
    pub fn commit_edits(&self, files: &[PathBuf]) -> Result<Vec<PathBuf>, StudioError> {
        let lock = self.lock()?;
        let root = self.root.canonicalize().at_path(&self.root)?;
        let mut edited = BTreeSet::new();
        for file in files {
            let absolute = file.canonicalize().at_path(file)?;
            let path = absolute
                .strip_prefix(&root)
                .map_err(|_| StudioError::NotEditable(file.clone()))?;
            match Text::at(path) {
                Some(Text::Ticket) => self.check_fields::<TicketFields>(path, TICKET_FILE)?,
                Some(Text::Workstream) => {
                    self.check_fields::<WorkstreamFields>(path, WORKSTREAM_FILE)?;
                }
                Some(Text::Spec) if absolute.is_file() => {}
                Some(Text::Spec) | None => return Err(StudioError::NotEditable(file.clone())),
            }
            if self.git.has_uncommitted_changes(path)? {
                edited.insert(path.to_path_buf());
            }
        }
        let edited: Vec<_> = edited.into_iter().collect();
        if !edited.is_empty() {
            self.commit_as_written(&lock, &edited, &message(&edited))?;
        }
        Ok(edited)
    }

    fn check_fields<F: Fields>(&self, path: &Path, file: &str) -> Result<(), StudioError> {
        let folder = path.parent().unwrap_or(path);
        let Some(current) = self.read_document::<F>(folder, file)?.transpose()? else {
            return Err(StudioError::NotEditable(path.to_path_buf()));
        };
        if !self.git.is_tracked(path)? {
            return Err(StudioError::NotCreatedHere(path.to_path_buf()));
        }
        let committed = Document::<F>::parse(self.git.committed_content(path)?.into_bytes())
            .map_err(|reason| UnreadableDocument {
                path: path.to_path_buf(),
                reason,
            })?;
        let (current, committed) = (
            serde_json::to_value(&current.fields)?,
            serde_json::to_value(&committed.fields)?,
        );
        match changed_field(&current, &committed) {
            Some(field) => Err(StudioError::FieldChangedByHand {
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
