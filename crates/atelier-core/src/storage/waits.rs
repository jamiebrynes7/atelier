use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::PathBuf;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::domain::history::Key;
use crate::domain::repository::Commit;
use crate::domain::{agent, run};
use crate::storage::Storage;
use crate::storage::error::{AtPath, Error};

const FOLDER: &str = "atelier-waits";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "of", rename_all = "snake_case")]
pub(crate) enum Mark {
    Event(Key),
    ReportRefused { run: run::Id, time: Timestamp },
    WorkerGone { run: run::Id },
    Permission { run: run::Id, id: String },
    Conflict { run: run::Id, commit: Commit },
}

impl Mark {
    pub(crate) fn run(&self) -> Option<&run::Id> {
        match self {
            Self::Event(key) => key.run.as_ref(),
            Self::ReportRefused { run, .. }
            | Self::WorkerGone { run }
            | Self::Permission { run, .. }
            | Self::Conflict { run, .. } => Some(run),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Notes {
    pub(crate) returned: BTreeSet<Mark>,
    #[serde(default)]
    pub(crate) seen_working: BTreeMap<run::Id, Timestamp>,
}

#[derive(Debug)]
pub(crate) struct WaitFile {
    path: PathBuf,
    _lock: File,
}

impl Storage {
    pub(crate) fn wait_file(&self, thread: &agent::Id) -> Result<Option<WaitFile>, Error> {
        let folder = self.git.common_directory()?.join(FOLDER);
        fs::create_dir_all(&folder).at_path(&folder)?;
        let path = folder.join(format!("{thread}.lock"));
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .at_path(&path)?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(WaitFile {
                path: folder.join(format!("{thread}.json")),
                _lock: lock,
            })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error).at_path(&path),
        }
    }
}

impl WaitFile {
    pub(crate) fn read(&self) -> Result<Notes, Error> {
        match fs::read(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Notes::default()),
            content => {
                Ok(serde_json::from_slice(&content.at_path(&self.path)?).unwrap_or_default())
            }
        }
    }

    pub(crate) fn save(&self, notes: &Notes) -> Result<(), Error> {
        let draft = self.path.with_extension("tmp");
        let content = serde_json::to_vec_pretty(notes)?;
        fs::write(&draft, content).at_path(&draft)?;
        fs::rename(&draft, &self.path).at_path(&self.path)
    }
}
