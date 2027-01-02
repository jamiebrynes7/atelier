pub mod acceptance;
pub mod cleanup;
pub mod closing;
pub mod coverage;
mod deliveries;
pub mod error;
pub mod finished;
pub mod import;
pub mod instructions;
pub(crate) mod kinds;
pub mod leases;
pub mod merging;
pub mod outcomes;
pub mod outside;
pub mod overview;
pub mod reconciling;
pub mod replacing;
pub mod reports;
pub mod repositories;
pub mod runs;
pub mod slots;
pub mod stopping;
pub mod threads;
pub mod tickets;
pub mod triage;
pub mod waiting;
pub mod workstreams;

use std::path::{Path, PathBuf};

use crate::domain::settings::Settings;
use crate::storage::Storage;
use crate::storage::init::Initialised;
use crate::studio::error::StudioError;

#[derive(Debug)]
pub struct Studio {
    storage: Storage,
    home: Option<PathBuf>,
}

impl Studio {
    pub fn init(
        directory: &Path,
        home: Option<PathBuf>,
    ) -> Result<(Self, Initialised), StudioError> {
        let (storage, initialised) = Storage::init(directory)?;
        Ok((Self { storage, home }, initialised))
    }

    pub fn open(root: &Path, home: Option<PathBuf>) -> Result<Self, StudioError> {
        let storage = Storage::open(root)?;
        Ok(Self { storage, home })
    }

    pub fn containing(directory: &Path, home: Option<PathBuf>) -> Result<Self, StudioError> {
        let storage = Storage::containing(directory)?;
        Ok(Self { storage, home })
    }

    pub fn root(&self) -> &Path {
        self.storage.root()
    }

    pub fn settings(&self) -> Result<Settings, StudioError> {
        Ok(self.storage.settings()?.with_fallbacks())
    }

    pub fn commit_edits(&self, files: &[PathBuf]) -> Result<Vec<PathBuf>, StudioError> {
        Ok(self.storage.commit_edits(files)?)
    }
}
