use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::domain::history;
use crate::domain::ticket;
use crate::studio::Studio;
use crate::studio::error::{AtPath, StudioError};

pub(crate) const HISTORY_FILE: &str = "history.jsonl";

#[derive(Debug)]
pub struct StoredHistory {
    pub history: history::History,
    pub path: PathBuf,
}

impl Studio {
    pub fn history(&self, id: &ticket::Id) -> Result<StoredHistory, StudioError> {
        let path = self.ticket(id)?.path.with_file_name(HISTORY_FILE);
        let history = history::History::parse(&self.history_content(&path)?);
        Ok(StoredHistory { history, path })
    }

    pub(crate) fn appended_history(
        &self,
        event: &history::Event,
        ticket_folder: &Path,
    ) -> Result<Vec<u8>, StudioError> {
        let path = ticket_folder.join(HISTORY_FILE);
        if self.git.has_uncommitted_changes(&path)? {
            return Err(StudioError::UncommittedChanges(path));
        }
        let mut content = self.history_content(&path)?;
        if let Some(&line) = history::History::parse(&content).unreadable.first() {
            return Err(StudioError::UnreadableHistory { path, line });
        }
        if content.last().is_some_and(|&byte| byte != b'\n') {
            content.push(b'\n');
        }
        content.extend(event.to_line()?);
        Ok(content)
    }

    fn history_content(&self, path: &Path) -> Result<Vec<u8>, StudioError> {
        match fs::read(self.root.join(path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            content => content.at_path(path),
        }
    }
}

#[cfg(test)]
mod tests;
