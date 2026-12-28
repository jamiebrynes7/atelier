use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::domain::repository::{InvalidName, Name, Repository};
use crate::storage::Storage;
use crate::storage::document::Malformed;
use crate::storage::error::{AtPath, Error, Unreadable};
use crate::storage::files::FileChange;

pub(crate) const REPOSITORIES: &str = ".atelier/repositories";
pub(crate) const CONFIG_FILE: &str = "config.toml";
pub(crate) const BRIEF_FILE: &str = "brief.md";

#[derive(Debug)]
pub struct Stored {
    pub repository: Repository,
    pub folder: PathBuf,
}

#[derive(Debug, Default)]
pub struct Listing {
    pub repositories: Vec<Stored>,
    pub unreadable: Vec<Unreadable>,
}

impl Storage {
    pub fn repository(&self, name: &Name) -> Result<Stored, Error> {
        let folder = folder(name);
        match self.read_settings(&folder.join(CONFIG_FILE))? {
            Some(settings) => Ok(Stored {
                repository: Repository {
                    name: name.clone(),
                    settings: settings?,
                },
                folder,
            }),
            None => Err(Error::UnknownRepository(name.clone())),
        }
    }

    pub fn repositories(&self) -> Result<Listing, Error> {
        let mut listing = Listing::default();
        for folder in self.folders_in::<Name, InvalidName>(Path::new(REPOSITORIES))? {
            let path = folder.path.join(CONFIG_FILE);
            let Some(settings) = self.read_settings(&path)? else {
                continue;
            };
            match (folder.id, settings) {
                (Ok(name), Ok(settings)) => listing.repositories.push(Stored {
                    repository: Repository { name, settings },
                    folder: folder.path,
                }),
                (Err(invalid), _) => listing.unreadable.push(Unreadable {
                    path,
                    reason: Malformed::RepositoryName(invalid),
                }),
                (Ok(_), Err(error)) => listing.unreadable.push(error),
            }
        }
        Ok(listing)
    }

    pub(crate) fn repository_brief(&self, name: &Name) -> Result<String, Error> {
        let path = folder(name).join(BRIEF_FILE);
        match fs::read_to_string(self.root.join(&path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            content => content.at_path(&path),
        }
    }

    pub(crate) fn new_repository_files(
        &self,
        repository: &Repository,
    ) -> Result<Vec<FileChange>, Error> {
        let folder = folder(&repository.name);
        if self.root.join(&folder).exists() {
            return Err(Error::AlreadyExists(folder));
        }
        Ok(vec![
            FileChange::Write {
                path: folder.join(CONFIG_FILE),
                content: toml::to_string(&repository.settings)?.into_bytes(),
            },
            FileChange::Write {
                path: folder.join(BRIEF_FILE),
                content: Vec::new(),
            },
        ])
    }
}

fn folder(name: &Name) -> PathBuf {
    Path::new(REPOSITORIES).join(name.as_str())
}
