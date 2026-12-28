use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::domain::repository::{Branch, InvalidBranch, InvalidRemote, Remote, Settings};
use crate::git::{Git, GitError};

#[derive(Debug)]
pub struct Checkout {
    path: PathBuf,
    git: Git,
}

impl Checkout {
    pub fn containing(directory: &Path) -> Result<Self, Error> {
        if !directory.is_dir() {
            return Err(Error::Missing);
        }
        let path = Git::in_directory(directory).top_level()?;
        Ok(Self {
            git: Git::in_directory(&path),
            path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn remote(&self) -> Result<Remote, Error> {
        let url = self.git.origin_url()?.ok_or(Error::NoOrigin)?;
        Ok(url.parse()?)
    }

    pub fn default_branch(&self) -> Result<Branch, Error> {
        let branch = self.git.origin_head()?.ok_or(Error::NoDefaultBranch)?;
        Ok(branch.parse()?)
    }

    pub fn refresh(settings: &Settings) -> Result<Refreshed, Error> {
        let checkout = Self::containing(&settings.path)?;
        let git = &checkout.git;
        let remote = checkout.remote()?;
        if !remote.is_same_project(&settings.remote) {
            return Err(Error::OtherRemote(remote));
        }
        let base = &settings.base_branch;
        let current = git.current_branch()?;
        if current.as_deref() != Some(base.as_str()) {
            return Err(Error::OtherBranch {
                current: current.unwrap_or_else(|| "no branch".to_owned()),
                base: base.clone(),
            });
        }
        if git.is_dirty()? {
            return Err(Error::Dirty);
        }
        git.fetch_from_origin(base.as_str())?;
        let fetched = git.commit_of(&format!("refs/remotes/origin/{base}"))?;
        if git.has_commits_beyond(&fetched)? {
            return Err(Error::Diverged(base.clone()));
        }
        if git.commit_of("HEAD")? == fetched {
            return Ok(Refreshed::AlreadyCurrent);
        }
        git.fast_forward_to(&fetched)?;
        Ok(Refreshed::Updated)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refreshed {
    Updated,
    AlreadyCurrent,
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("the directory does not exist")]
    Missing,
    #[error("it has no remote named `origin`; atelier needs one on GitHub")]
    NoOrigin,
    #[error(transparent)]
    Remote(#[from] InvalidRemote),
    #[error("its `origin` is now {0}, which is another project")]
    OtherRemote(Remote),
    #[error("its default branch is not known here; name it with --base")]
    NoDefaultBranch,
    #[error(transparent)]
    Branch(#[from] InvalidBranch),
    #[error("it is on {current}, not {base}")]
    OtherBranch { current: String, base: Branch },
    #[error("it has uncommitted changes")]
    Dirty,
    #[error("it has commits that are not on origin/{0}")]
    Diverged(Branch),
    #[error(transparent)]
    Git(#[from] GitError),
}
