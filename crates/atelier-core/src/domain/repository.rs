use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::domain::review::Reviews;
use crate::domain::worker;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    pub name: Name,
    pub settings: Settings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub remote: Remote,
    pub base_branch: Branch,
    pub merge_policy: MergePolicy,
    #[serde(default, skip_serializing_if = "worker::Settings::is_empty")]
    pub worker: worker::Settings,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviews: Option<Reviews>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Name(String);

impl Name {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Name {
    type Err = InvalidName;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
        if text.starts_with(|c: char| c.is_ascii_alphanumeric()) && text.chars().all(allowed) {
            return Ok(Self(text.to_owned()));
        }
        Err(InvalidName)
    }
}

impl TryFrom<String> for Name {
    type Error = InvalidName;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Name> for String {
    fn from(name: Name) -> Self {
        name.0
    }
}

impl Display for Name {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error(
    "a repository name may contain letters, digits, `.`, `_` and `-`, and starts with a letter or digit"
)]
pub struct InvalidName;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Remote {
    url: String,
    project: String,
}

impl Remote {
    const HOST: &str = "github.com";

    pub fn host(&self) -> &str {
        Self::HOST
    }

    pub fn project(&self) -> &str {
        &self.project
    }

    pub fn is_same_project(&self, other: &Self) -> bool {
        self.project.eq_ignore_ascii_case(&other.project)
    }

    pub fn project_name(&self) -> &str {
        self.project
            .rsplit_once('/')
            .map_or(&*self.project, |(_, name)| name)
    }
}

impl FromStr for Remote {
    type Err = InvalidRemote;

    fn from_str(url: &str) -> Result<Self, Self::Err> {
        let (user, rest) = match url.split_once("://") {
            Some(("https" | "ssh", rest)) => match rest.split_once('@') {
                Some((user, rest)) => (user, rest.strip_prefix(Self::HOST).and_then(after_slash)),
                None => ("", rest.strip_prefix(Self::HOST).and_then(after_slash)),
            },
            Some(_) => ("", None),
            None => match url.split_once('@') {
                Some((user, rest)) => (
                    user,
                    rest.strip_prefix(Self::HOST)
                        .and_then(|rest| rest.strip_prefix(':')),
                ),
                None => ("", None),
            },
        };
        if !matches!(user, "" | "git") {
            return Err(InvalidRemote::Credentials);
        }
        let project = rest
            .map(|rest| rest.trim_end_matches('/'))
            .map(|rest| rest.strip_suffix(".git").unwrap_or(rest))
            .filter(|project| {
                let parts: Vec<_> = project.split('/').collect();
                parts.len() == 2 && parts.iter().all(|part| part.parse::<Name>().is_ok())
            })
            .ok_or(InvalidRemote::NotOnGitHub)?;
        Ok(Self {
            url: url.to_owned(),
            project: project.to_owned(),
        })
    }
}

fn after_slash(rest: &str) -> Option<&str> {
    rest.strip_prefix('/')
}

impl TryFrom<String> for Remote {
    type Error = InvalidRemote;

    fn try_from(url: String) -> Result<Self, Self::Error> {
        url.parse()
    }
}

impl From<Remote> for String {
    fn from(remote: Remote) -> Self {
        remote.url
    }
}

impl Display for Remote {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&self.url)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InvalidRemote {
    #[error("the remote is not a GitHub repository, which atelier needs")]
    NotOnGitHub,
    #[error("the remote's address holds a user or token; use one without")]
    Credentials,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Branch(pub(in crate::domain) String);

impl Branch {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Branch {
    type Err = InvalidBranch;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let forbidden = |c: char| {
            c.is_whitespace() || c.is_control() || matches!(c, '~' | '^' | ':' | '?' | '*' | '[')
        };
        let is_valid = !text.is_empty()
            && !text.starts_with(['-', '/', '+'])
            && !text.contains("..")
            && !text.contains('\\')
            && !text.contains(forbidden);
        is_valid.then(|| Self(text.to_owned())).ok_or(InvalidBranch)
    }
}

impl TryFrom<String> for Branch {
    type Error = InvalidBranch;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Branch> for String {
    fn from(branch: Branch) -> Self {
        branch.0
    }
}

impl Display for Branch {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("that is not a name git allows for a branch")]
pub struct InvalidBranch;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Commit(String);

impl Commit {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Commit {
    type Err = InvalidCommit;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let is_hash = matches!(text.len(), 40 | 64)
            && text.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
        is_hash
            .then(|| Self(text.to_owned()))
            .ok_or_else(|| InvalidCommit(text.to_owned()))
    }
}

impl TryFrom<String> for Commit {
    type Error = InvalidCommit;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Commit> for String {
    fn from(commit: Commit) -> Self {
        commit.0
    }
}

impl Display for Commit {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{0}` is not the full hash of a commit")]
pub struct InvalidCommit(String);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum MergePolicy {
    Auto,
    #[default]
    Ask,
}

impl FromStr for MergePolicy {
    type Err = InvalidMergePolicy;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "auto" => Ok(Self::Auto),
            "ask" => Ok(Self::Ask),
            "watch" => Err(InvalidMergePolicy::Watch),
            _ => Err(InvalidMergePolicy::Unknown),
        }
    }
}

impl TryFrom<String> for MergePolicy {
    type Error = InvalidMergePolicy;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<MergePolicy> for String {
    fn from(policy: MergePolicy) -> Self {
        policy.to_string()
    }
}

impl Display for MergePolicy {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Auto => "auto",
            Self::Ask => "ask",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InvalidMergePolicy {
    #[error("a merge policy is `auto` or `ask`")]
    Unknown,
    #[error("the merge policy `watch` is not supported yet; use `auto` or `ask`")]
    Watch,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_of_a_github_address_names_the_same_project() {
        let first: Remote = "git@github.com:me/site.com.git".parse().unwrap();
        assert_eq!(first.project_name(), "site.com");
        for url in [
            "git@github.com:me/site.com",
            "ssh://git@github.com/me/site.com.git",
            "https://github.com/Me/Site.com",
            "https://github.com/me/site.com/",
        ] {
            assert!(url.parse::<Remote>().unwrap().is_same_project(&first));
        }
    }

    #[test]
    fn other_addresses_are_refused() {
        for url in [
            "",
            "/srv/git/site.git",
            "git@gitlab.com:me/site.git",
            "https://github.com.evil.example/me/site",
            "https://github.com/me",
            "git@github.com:me/../site",
            "file://github.com/me/site",
        ] {
            assert_eq!(
                url.parse::<Remote>(),
                Err(InvalidRemote::NotOnGitHub),
                "{url}"
            );
        }
        assert_eq!(
            "https://me:token@github.com/me/site".parse::<Remote>(),
            Err(InvalidRemote::Credentials)
        );
    }

    #[test]
    fn branches_that_git_could_misread_are_refused() {
        for text in ["", "-f", "a b", "a..b", "+main", "a:b", "main~1"] {
            assert!(text.parse::<Branch>().is_err(), "{text:?}");
        }
        assert!("release/1.0".parse::<Branch>().is_ok());
    }
}
