use crate::domain::agent;
use crate::storage::Storage;
use crate::storage::error::Error;
use crate::storage::lock::Lock;

const REPLACEMENTS: &str = "atelier-replacements";

impl Storage {
    pub(crate) fn try_to_lock_replacement(
        &self,
        thread: &agent::Id,
    ) -> Result<Option<Lock>, Error> {
        let folder = self.git.common_directory()?.join(REPLACEMENTS);
        Lock::try_take(&folder.join(format!("{thread}.lock")))
    }
}
