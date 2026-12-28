use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::studio::Studio;
use crate::studio::error::{AtPath, StudioError};
use crate::studio::tickets::StoredTicket;
use crate::studio::write::{FileChange, WriteLock};
use crate::ticket::history::{Event, History};
use crate::ticket::id::TicketId;

const HISTORY_FILE: &str = "history.jsonl";

#[derive(Debug)]
pub struct StoredHistory {
    pub history: History,
    pub path: PathBuf,
}

impl Studio {
    pub fn history(&self, id: &TicketId) -> Result<StoredHistory, StudioError> {
        let path = self.ticket(id)?.path.with_file_name(HISTORY_FILE);
        let history = self.read_history(&path)?;
        Ok(StoredHistory { history, path })
    }

    pub(crate) fn commit_ticket(
        &self,
        lock: &WriteLock,
        stored: &StoredTicket,
        event: Option<Event>,
        message: &str,
    ) -> Result<(), StudioError> {
        let mut changes = vec![FileChange {
            path: stored.path.clone(),
            content: stored.ticket.render()?.into_bytes(),
        }];
        if let Some(event) = event {
            let path = stored.path.with_file_name(HISTORY_FILE);
            let mut history = self.read_history(&path)?;
            history
                .append(event)
                .map_err(|source| StudioError::History {
                    path: path.clone(),
                    source,
                })?;
            changes.push(FileChange {
                path,
                content: history.into_bytes(),
            });
        }
        for change in &changes {
            if self.git.has_uncommitted_changes(&change.path)? {
                return Err(StudioError::UncommittedChanges(change.path.clone()));
            }
        }
        self.commit(lock, &changes, message)
    }

    fn read_history(&self, path: &Path) -> Result<History, StudioError> {
        let content = match fs::read(self.root.join(path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            content => content.at_path(path)?,
        };
        Ok(History::parse(content))
    }
}

#[cfg(test)]
mod tests;
