pub mod error;
pub mod import;
mod launch;
pub mod leases;
pub mod repositories;
pub mod runs;
pub mod slots;
pub mod tickets;
pub mod triage;
pub mod workstreams;

use std::path::{Path, PathBuf};

use crate::storage::Storage;
use crate::storage::init::Initialised;
use crate::studio::error::StudioError;

#[derive(Debug)]
pub struct Studio {
    storage: Storage,
}

impl Studio {
    pub fn init(directory: &Path) -> Result<(Self, Initialised), StudioError> {
        let (storage, initialised) = Storage::init(directory)?;
        Ok((Self { storage }, initialised))
    }

    pub fn open(root: &Path) -> Result<Self, StudioError> {
        let storage = Storage::open(root)?;
        Ok(Self { storage })
    }

    pub fn containing(directory: &Path) -> Result<Self, StudioError> {
        let storage = Storage::containing(directory)?;
        Ok(Self { storage })
    }

    pub fn root(&self) -> &Path {
        self.storage.root()
    }

    pub fn commit_edits(&self, files: &[PathBuf]) -> Result<Vec<PathBuf>, StudioError> {
        Ok(self.storage.commit_edits(files)?)
    }
}
