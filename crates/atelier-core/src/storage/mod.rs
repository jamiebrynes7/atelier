pub mod change;
pub(crate) mod document;
pub mod edits;
pub mod error;
mod files;
pub mod history;
pub(crate) mod host;
pub mod init;
pub mod instructions;
pub mod kind;
pub(crate) mod lock;
pub(crate) mod outcome;
pub mod place;
pub mod repository;
pub mod run;
pub mod settings;
pub(crate) mod thread;
pub mod ticket;
pub(crate) mod waits;
pub mod workstream;

use std::path::{Path, PathBuf};

use crate::git::Git;
use crate::storage::error::{AtPath, Error};

const CONFIG: &str = "atelier.toml";

#[derive(Debug)]
pub struct Storage {
    root: PathBuf,
    git: Git,
}

impl Storage {
    pub fn open(root: &Path) -> Result<Self, Error> {
        if !root.join(CONFIG).is_file() {
            return Err(Error::NotAStudio(root.to_path_buf()));
        }
        Ok(Self::at(root))
    }

    pub fn containing(directory: &Path) -> Result<Self, Error> {
        directory
            .ancestors()
            .find(|ancestor| ancestor.join(CONFIG).is_file())
            .map(Self::at)
            .ok_or_else(|| Error::OutsideAStudio(directory.to_path_buf()))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn resolved_root(&self) -> Result<PathBuf, Error> {
        self.root.canonicalize().at_path(&self.root)
    }

    fn at(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            git: Git::in_directory(root),
        }
    }
}
