use std::path::PathBuf;

use crate::domain::agent;
use crate::storage::Storage;
use crate::storage::error::Error;
use crate::storage::lock::Lock;

const REPLACEMENTS: &str = "atelier-replacements";

impl Storage {
    pub(crate) fn try_to_lock_thread(&self, thread: &agent::Id) -> Result<Option<Lock>, Error> {
        let _dispatching = self.begin()?;
        Lock::try_take(&self.lock_of(thread)?)
    }

    pub(super) fn is_thread_locked(&self, thread: &agent::Id) -> Result<bool, Error> {
        Lock::is_taken(&self.lock_of(thread)?)
    }

    fn lock_of(&self, thread: &agent::Id) -> Result<PathBuf, Error> {
        let folder = self.git.common_directory()?.join(REPLACEMENTS);
        Ok(folder.join(format!("{thread}.lock")))
    }
}
