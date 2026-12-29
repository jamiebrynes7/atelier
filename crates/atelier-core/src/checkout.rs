use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::domain::repository::{
    Branch, Commit, InvalidBranch, InvalidCommit, InvalidRemote, Remote,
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

    fn is_at(&self, place: &Path) -> Result<bool, Error> {
        let own = fs::canonicalize(&self.path).map_err(Error::Links)?;
        match fs::canonicalize(place) {
            Ok(place) => Ok(own == place),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(Error::Links(error)),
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

    pub(crate) fn refresh(&self, base: &Branch) -> Result<Refreshed, Error> {
        let git = &self.git;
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
        let fetched = self.fetch(base)?;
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
        self.git.fetch_without_updating_refs([base.as_str()])?;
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

    pub(crate) fn is_dirty(&self) -> Result<bool, Error> {
        Ok(self.git.is_dirty()?)
    }

    pub(crate) fn origin_has(&self, commit: &Commit) -> Result<bool, Error> {
        let git = &self.git;
        let branches = git.branches_on_origin(&["*"])?;
        let is_known = || git.is_part_of_any(commit.as_str(), tips(&branches));
        if branches.is_empty() {
            return Ok(false);
        }
        if is_known()? {
            return Ok(true);
        }
        git.fetch_without_updating_refs(branches.keys().map(String::as_str))?;
        Ok(is_known()?)
    }

    pub(crate) fn is_part_of(&self, commit: &Commit, tip: &Commit) -> Result<bool, Error> {
        let git = &self.git;
        Ok(git.is_part_of_any(commit.as_str(), [tip.as_str()])?)
    }

    pub(crate) fn tip_of(&self, branch: &Branch) -> Result<Commit, Error> {
        let tip = self.git.commit_of(&format!("refs/heads/{branch}"))?;
        Ok(tip.parse()?)
    }

    pub(crate) fn delete_unless_changed(
        &self,
        branch: &Branch,
        base: &Commit,
    ) -> Result<(), KeptBranch> {
        match self.tip_of(branch)? == *base {
            true => Ok(self.git.delete_branch(branch.as_str())?),
            false => Err(KeptBranch::HasCommits),
        }
    }

    pub(crate) fn switch_to(&self, branch: &Branch) -> Result<(), Error> {
        Ok(self.git.switch_to(branch.as_str())?)
    }

    pub(crate) fn switch_to_new(&self, branch: &Branch, base: &Commit) -> Result<(), Error> {
        Ok(self.git.switch_to_new(branch.as_str(), base.as_str())?)
    }

    pub(crate) fn left_at(&self, base: &Commit) -> Result<Commit, Error> {
        Ok(self.git.merge_base("HEAD", base.as_str())?.parse()?)
    }
}

fn tips(branches: &BTreeMap<String, String>) -> impl Iterator<Item = &str> {
    branches.values().map(String::as_str)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root(PathBuf);

impl Root {
    pub(crate) fn new(directory: PathBuf) -> Self {
        Self(directory)
    }

    pub fn place_of(&self, remote: &Remote) -> PathBuf {
        let project = remote.project().to_string();
        self.0.join(remote.host()).join(project)
    }

    pub(crate) fn checkout_of(&self, project: &Remote) -> Result<Checkout, Error> {
        let place = self.place_of(project);
        let checkout = Checkout::containing(&place)?;
        if !checkout.is_at(&place)? {
            return Err(Error::Within(checkout.path));
        }
        let remote = checkout.remote()?;
        match remote.is_same_project(project) {
            true => Ok(checkout),
            false => Err(Error::OtherRemote(remote)),
        }
    }

    pub(crate) fn check_place(&self, checkout: &Checkout, project: &Remote) -> Result<(), Error> {
        let place = self.place_of(project);
        match checkout.is_at(&place)? {
            true => Ok(()),
            false => Err(Error::Misplaced(place)),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Origin {
    pub(crate) base_commit: Commit,
    pub(crate) branches: Vec<Branch>,
}

#[derive(Debug, Error)]
pub(crate) enum KeptBranch {
    #[error("it has new commits")]
    HasCommits,
    #[error(transparent)]
    Checkout(#[from] Error),
    #[error(transparent)]
    Git(#[from] GitError),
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
    #[error("it is not a checkout itself, but a directory in the checkout {}", .0.display())]
    Within(PathBuf),
    #[error("the checkout of this project belongs at {}", .0.display())]
    Misplaced(PathBuf),
    #[error("could not find out where it is: {0}")]
    Links(io::Error),
    #[error(
        "it has no remote named `origin`; if the project has no repository on GitHub yet, create a private one, add it as `origin` and push"
    )]
    NoOrigin,
    #[error(transparent)]
    Remote(#[from] InvalidRemote),
    #[error("its `origin` is {0}, which is another project")]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_of_an_address_has_the_place_that_ghq_gives_it() {
        let root = Root::new("/code".into());
        for url in [
            "git@github.com:Me/site.com.git",
            "git@github.com:Me/site.com",
            "ssh://git@github.com/Me/site.com.git",
            "https://github.com/Me/site.com.git",
            "https://github.com/Me/site.com/",
        ] {
            assert_eq!(
                root.place_of(&url.parse().unwrap()),
                Path::new("/code/github.com/Me/site.com"),
                "{url}"
            );
        }
    }
}
