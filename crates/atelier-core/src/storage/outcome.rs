use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::domain::passage::Passage;
use crate::storage::Storage;
use crate::storage::document::Malformed;
use crate::storage::error::{AtPath, Error, Unreadable};

pub(crate) const FILE: &str = "outcome.md";

#[derive(Debug)]
pub(crate) struct Stored {
    pub(crate) outcome: Option<Passage>,
    pub(crate) path: PathBuf,
}

impl Storage {
    pub(crate) fn outcome_beside(&self, ticket_file: &Path) -> Result<Stored, Error> {
        let path = ticket_file.with_file_name(FILE);
        Ok(Stored {
            outcome: self.read_outcome(&path)?,
            path,
        })
    }

    pub(crate) fn read_outcome(&self, path: &Path) -> Result<Option<Passage>, Error> {
        let content = match fs::read(self.root.join(path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            content => content.at_path(path)?,
        };
        let text = String::from_utf8(content).map_err(|_| Unreadable {
            path: path.to_path_buf(),
            reason: Malformed::NotUtf8,
        })?;
        Ok(text.parse().ok())
    }
}

pub(crate) fn render(outcome: &Passage) -> Vec<u8> {
    format!("{outcome}\n").into_bytes()
}
