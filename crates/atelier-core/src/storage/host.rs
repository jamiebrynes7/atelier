use std::path::Path;

use crate::domain::host::{Name, Settings};
use crate::storage::Storage;
use crate::storage::error::Error;
use crate::storage::repository::CONFIG_FILE;

pub(crate) const HOSTS: &str = "hosts";

impl Storage {
    pub(crate) fn host(&self, name: Name) -> Result<Settings, Error> {
        let path = Path::new(HOSTS).join(name.as_str()).join(CONFIG_FILE);
        match self.read_settings(&path)? {
            Some(settings) => Ok(settings?),
            None => Ok(Settings::default()),
        }
    }
}
