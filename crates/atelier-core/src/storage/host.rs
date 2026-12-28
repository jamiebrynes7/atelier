use std::path::{Path, PathBuf};

use crate::domain::host::{Name, Settings};
use crate::storage::Storage;
use crate::storage::error::Error;
use crate::storage::repository::CONFIG_FILE;

pub(crate) const HOSTS: &str = "hosts";

impl Storage {
    pub(crate) fn host(&self, name: Name) -> Result<Settings, Error> {
        match self.read_settings(&settings_file(name))? {
            Some(settings) => Ok(settings?),
            None => Ok(Settings::default()),
        }
    }
}

pub(crate) fn settings_file(name: Name) -> PathBuf {
    Path::new(HOSTS).join(name.as_str()).join(CONFIG_FILE)
}
