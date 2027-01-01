use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::Path;

use crate::storage::error::{AtPath, Error};

#[derive(Debug)]
pub(crate) struct Lock {
    _file: File,
}

impl Lock {
    pub(crate) fn wait_for(path: &Path) -> Result<Self, Error> {
        let file = open(path)?;
        file.lock().at_path(path)?;
        Ok(Self { _file: file })
    }

    pub(crate) fn try_take(path: &Path) -> Result<Option<Self>, Error> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).at_path(folder)?;
        }
        let file = open(path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error).at_path(path),
        }
    }

    pub(crate) fn is_taken(path: &Path) -> Result<bool, Error> {
        if !path.exists() {
            return Ok(false);
        }
        match open(path)?.try_lock_shared() {
            Ok(()) => Ok(false),
            Err(TryLockError::WouldBlock) => Ok(true),
            Err(TryLockError::Error(error)) => Err(error).at_path(path),
        }
    }
}

fn open(path: &Path) -> Result<File, Error> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .at_path(path)
}
