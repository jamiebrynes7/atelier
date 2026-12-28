use std::path::PathBuf;
use std::thread;

use crate::checkout::{self, Checkout, Refreshed};
use crate::domain::repository::{Branch, MergePolicy, Name, Repository, Settings};
use crate::domain::review::Reviews;
use crate::domain::worker;
use crate::storage::error::Unreadable;
use crate::storage::repository::{Listing, Stored};
use crate::studio::Studio;
use crate::studio::error::StudioError;

#[derive(Debug, Clone)]
pub struct AddArgs {
    pub directory: PathBuf,
    pub name: Option<Name>,
    pub base_branch: Option<Branch>,
    pub merge_policy: MergePolicy,
}

#[derive(Debug)]
pub struct Refresh {
    pub name: Name,
    pub outcome: Result<Refreshed, checkout::Error>,
}

#[derive(Debug, Default)]
pub struct RefreshReport {
    pub refreshes: Vec<Refresh>,
    pub unreadable: Vec<Unreadable>,
}

impl RefreshReport {
    pub fn is_complete(&self) -> bool {
        self.unreadable.is_empty() && self.refreshes.iter().all(|refresh| refresh.outcome.is_ok())
    }
}

impl Studio {
    pub fn add_repository(&self, args: AddArgs) -> Result<Stored, StudioError> {
        let refused = |source| StudioError::Checkout {
            directory: args.directory.clone(),
            source,
        };
        let checkout = Checkout::containing(&args.directory).map_err(refused)?;
        let remote = checkout.remote().map_err(refused)?;
        let base_branch = match args.base_branch {
            Some(branch) => branch,
            None => checkout.default_branch().map_err(refused)?,
        };
        let name = match args.name {
            Some(name) => name,
            None => remote.project_name().parse()?,
        };

        let mut change = self.storage.begin()?;
        let registered = self.storage.repositories()?;
        if let Some(unreadable) = registered.unreadable.into_iter().next() {
            return Err(crate::storage::error::Error::from(unreadable).into());
        }
        for Stored { repository, .. } in registered.repositories {
            if repository.name == name || repository.settings.remote.is_same_project(&remote) {
                return Err(StudioError::AlreadyRegistered(repository.name));
            }
        }
        change.add_repository(Repository {
            name: name.clone(),
            settings: Settings {
                remote,
                path: checkout.path().to_path_buf(),
                base_branch,
                merge_policy: args.merge_policy,
                worker: worker::Settings::default(),
                reviews: None,
            },
        });
        change.commit(&format!("repository: add {name}"))?;
        Ok(self.storage.repository(&name)?)
    }

    pub fn repositories(&self) -> Result<Listing, StudioError> {
        Ok(self.storage.repositories()?)
    }

    pub fn repository(&self, name: &Name) -> Result<Stored, StudioError> {
        Ok(self.storage.repository(name)?)
    }

    pub fn worker_settings(
        &self,
        repository: &Repository,
    ) -> Result<worker::Settings, StudioError> {
        let defaults = self.storage.settings()?.worker;
        Ok(repository.settings.worker.clone().or(defaults))
    }

    pub fn reviews(&self, repository: &Repository) -> Result<Reviews, StudioError> {
        match &repository.settings.reviews {
            Some(reviews) => Ok(reviews.clone()),
            None => Ok(self.storage.settings()?.reviews),
        }
    }

    pub fn refresh_repositories(&self, names: &[Name]) -> Result<RefreshReport, StudioError> {
        let Listing {
            repositories,
            unreadable,
        } = match names {
            [] => self.storage.repositories()?,
            names => Listing {
                repositories: names
                    .iter()
                    .map(|name| self.storage.repository(name))
                    .collect::<Result<_, _>>()?,
                unreadable: Vec::new(),
            },
        };
        let refreshes = thread::scope(|scope| {
            let running: Vec<_> = repositories
                .iter()
                .map(|stored| scope.spawn(|| Checkout::refresh(&stored.repository.settings)))
                .collect();
            running
                .into_iter()
                .zip(&repositories)
                .map(|(refresh, stored)| Refresh {
                    name: stored.repository.name.clone(),
                    outcome: refresh
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
                })
                .collect()
        });
        Ok(RefreshReport {
            refreshes,
            unreadable,
        })
    }

    pub(crate) fn check_registered<'a>(
        &self,
        names: impl IntoIterator<Item = &'a Name>,
    ) -> Result<(), StudioError> {
        for name in names {
            self.storage.repository(name)?;
        }
        Ok(())
    }
}
