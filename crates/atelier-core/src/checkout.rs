use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::domain::repository::{
    Branch, Commit, InvalidBranch, InvalidCommit, InvalidRemote, Remote, Settings,
};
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

    pub(crate) fn registered(settings: &Settings) -> Result<Self, Error> {
        let checkout = Self::containing(&settings.path)?;
        let remote = checkout.remote()?;
        match remote.is_same_project(&settings.remote) {
            true => Ok(checkout),
            false => Err(Error::OtherRemote(remote)),
        }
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
        let checkout = Self::registered(settings)?;
        let git = &checkout.git;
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
        let fetched = checkout.fetch(base)?;
        let fetched = fetched.as_str();
        if git.has_commits_beyond(fetched)? {
            return Err(Error::Diverged(base.clone()));
        }
        if git.commit_of("HEAD")? == fetched {
            return Ok(Refreshed::AlreadyCurrent);
        }
        git.fast_forward_to(fetched)?;
        Ok(Refreshed::Updated)
    }

    fn fetch(&self, branch: &Branch) -> Result<Commit, Error> {
        self.git.fetch_from_origin(branch.as_str())?;
        let fetched = format!("refs/remotes/origin/{branch}");
        Ok(self.git.commit_of(&fetched)?.parse()?)
    }

    pub(crate) fn origin(&self, base: &Branch, prefix: &str) -> Result<Origin, Error> {
        let pattern = format!("{prefix}*");
        let found = self.git.branches_on_origin(&[base.as_str(), &pattern])?;
        let base_commit: Commit = found
            .get(base.as_str())
            .ok_or_else(|| Error::NoSuchBranch(base.clone()))?
            .parse()?;
        self.git.fetch_without_updating_refs(base.as_str())?;
        self.git.commit_of(base_commit.as_str())?;
        self.try_to_move_tracking_branch(base, &base_commit);
        Ok(Origin {
            base_commit,
            branches: found.keys().filter_map(|name| name.parse().ok()).collect(),
        })
    }

    fn try_to_move_tracking_branch(&self, branch: &Branch, commit: &Commit) {
        self.git
            .move_tracking_branch(branch.as_str(), commit.as_str())
            .ok();
    }

    pub(crate) fn has_branch(&self, branch: &Branch) -> Result<bool, Error> {
        Ok(self.git.has_branch(branch.as_str())?)
    }

    pub(crate) fn current_branch(&self) -> Result<Option<Branch>, Error> {
        let name = self.git.current_branch()?;
        Ok(name.map(|name| name.parse()).transpose()?)
    }

    pub(crate) fn head(&self) -> Result<Commit, Error> {
        Ok(self.git.commit_of("HEAD")?.parse()?)
    }

    pub(crate) fn tip_of(&self, branch: &Branch) -> Result<Commit, Error> {
        let tip = self.git.commit_of(&format!("refs/heads/{branch}"))?;
        Ok(tip.parse()?)
    }

    pub(crate) fn delete_branch(&self, branch: &Branch) -> Result<(), Error> {
        Ok(self.git.delete_branch(branch.as_str())?)
    }
}

#[derive(Debug)]
pub(crate) struct Origin {
    pub(crate) base_commit: Commit,
    pub(crate) branches: Vec<Branch>,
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
    #[error(transparent)]
    Commit(#[from] InvalidCommit),
    #[error("origin has no branch {0}")]
    NoSuchBranch(Branch),
    #[error("it is on {current}, not {base}")]
    OtherBranch { current: String, base: Branch },
    #[error("it has uncommitted changes")]
    Dirty,
    #[error("it has commits that are not on origin/{0}")]
    Diverged(Branch),
    #[error(transparent)]
    Git(#[from] GitError),
}
