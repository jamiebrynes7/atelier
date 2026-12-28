pub mod edits;
pub mod error;
pub mod history;
mod init;
mod places;
pub mod tickets;
pub mod triage;
pub mod workstreams;
mod write;

use std::path::{Path, PathBuf};

use crate::git::Git;
use crate::studio::error::StudioError;

const CONFIG: &str = ".atelier/config.toml";
const INBOX: &str = "inbox";
const WORKSTREAMS: &str = "workstreams";
const ARCHIVE: &str = "archive";

#[derive(Debug)]
pub struct Studio {
    root: PathBuf,
    git: Git,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Initialised {
    Created,
    AlreadyAStudio,
}

impl Studio {
    pub fn open(root: &Path) -> Result<Self, StudioError> {
        if !root.join(CONFIG).is_file() {
            return Err(StudioError::NotAStudio(root.to_path_buf()));
        }
        Ok(Self::at(root))
    }

    pub fn containing(directory: &Path) -> Result<Self, StudioError> {
        directory
            .ancestors()
            .find(|ancestor| ancestor.join(CONFIG).is_file())
            .map(Self::at)
            .ok_or_else(|| StudioError::OutsideAStudio(directory.to_path_buf()))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn at(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            git: Git::in_directory(root),
        }
    }
}
