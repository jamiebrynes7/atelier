use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::domain::worker;

const HOST: &str = "github.com";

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
    #[serde(default)]
    pub merge_method: MergeMethod,
    #[serde(default, skip_serializing_if = "worker::Settings::is_empty")]
    pub worker: worker::Settings,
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
    project: Project,
}

impl Remote {
    pub fn host(&self) -> &str {
        HOST
    }

    pub fn is_same_project(&self, other: &Self) -> bool {
        self.project == other.project
    }

    pub fn project_name(&self) -> &Name {
        &self.project.name
    }

    pub(crate) fn project(&self) -> &Project {
        &self.project
    }

    pub(crate) fn has(&self, pull_request: &PullRequest) -> bool {
        self.project == pull_request.project
    }
}

impl FromStr for Remote {
    type Err = InvalidRemote;

    fn from_str(url: &str) -> Result<Self, Self::Err> {
        let (user, rest) = match url.split_once("://") {
            Some(("https" | "ssh", rest)) => match rest.split_once('@') {
                Some((user, rest)) => (user, rest.strip_prefix(HOST).and_then(after_slash)),
                None => ("", rest.strip_prefix(HOST).and_then(after_slash)),
            },
            Some(_) => ("", None),
            None => match url.split_once('@') {
                Some((user, rest)) => (
                    user,
                    rest.strip_prefix(HOST)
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
            .and_then(Project::parse)
            .ok_or(InvalidRemote::NotOnGitHub)?;
        Ok(Self {
            url: url.to_owned(),
            project,
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Project {
    owner: Name,
    name: Name,
}

impl Project {
    fn of(owner: &str, name: &str) -> Option<Self> {
        Some(Self {
            owner: owner.parse().ok()?,
            name: name.parse().ok()?,
        })
    }

    fn parse(path: &str) -> Option<Self> {
        let (owner, name) = path.split_once('/')?;
        Self::of(owner, name)
    }
}

impl PartialEq for Project {
    fn eq(&self, other: &Self) -> bool {
        self.owner.0.eq_ignore_ascii_case(&other.owner.0)
            && self.name.0.eq_ignore_ascii_case(&other.name.0)
    }
}

impl Eq for Project {}

impl Display for Project {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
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
pub struct PullRequest {
    project: Project,
    number: u64,
}

impl FromStr for PullRequest {
    type Err = InvalidPullRequest;

    fn from_str(address: &str) -> Result<Self, Self::Err> {
        let (_, path) = address
            .trim()
            .split_once("://")
            .filter(|(scheme, _)| {
                let allowed = ["https", "http"];
                allowed
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(scheme))
            })
            .ok_or(InvalidPullRequest)?;
        let path = path.split(['?', '#']).next().unwrap_or_default();
        match path.split('/').collect::<Vec<_>>()[..] {
            [host, owner, name, "pull", number, ..] if host.eq_ignore_ascii_case(HOST) => {
                Ok(Self {
                    project: Project::of(owner, name).ok_or(InvalidPullRequest)?,
                    number: number.parse().map_err(|_| InvalidPullRequest)?,
                })
            }
            _ => Err(InvalidPullRequest),
        }
    }
}

impl TryFrom<String> for PullRequest {
    type Error = InvalidPullRequest;

    fn try_from(address: String) -> Result<Self, Self::Error> {
        address.parse()
    }
}

impl From<PullRequest> for String {
    fn from(pull_request: PullRequest) -> Self {
        pull_request.to_string()
    }
}

impl Display for PullRequest {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self { project, number } = self;
        write!(f, "https://{HOST}/{project}/pull/{number}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("must be the address of a pull request, https://{HOST}/<owner>/<name>/pull/<number>")]
pub struct InvalidPullRequest;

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

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum MergeMethod {
    Squash,
    #[default]
    Rebase,
    Merge,
}

impl FromStr for MergeMethod {
    type Err = InvalidMergeMethod;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "squash" => Ok(Self::Squash),
            "rebase" => Ok(Self::Rebase),
            "merge" => Ok(Self::Merge),
            _ => Err(InvalidMergeMethod),
        }
    }
}

impl TryFrom<String> for MergeMethod {
    type Error = InvalidMergeMethod;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<MergeMethod> for String {
    fn from(method: MergeMethod) -> Self {
        method.to_string()
    }
}

impl Display for MergeMethod {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Squash => "squash",
            Self::Rebase => "rebase",
            Self::Merge => "merge",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a merge method is `squash`, `rebase` or `merge`")]
pub struct InvalidMergeMethod;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_of_a_github_address_names_the_same_project() {
        let first: Remote = "git@github.com:me/site.com.git".parse().unwrap();
        assert_eq!(first.project_name().as_str(), "site.com");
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
    fn a_pull_request_belongs_to_the_project_in_its_address() {
        let remote: Remote = "git@github.com:me/site.git".parse().unwrap();
        for (address, plain, expected) in [
            (
                "https://github.com/me/site/pull/41",
                "me/site/pull/41",
                true,
            ),
            (
                "https://github.com/Me/Site/pull/41/",
                "Me/Site/pull/41",
                true,
            ),
            (
                "https://github.com/me/site/pull/41/files?w=1",
                "me/site/pull/41",
                true,
            ),
            (
                "http://github.com/me/site/pull/41#issue-1",
                "me/site/pull/41",
                true,
            ),
            (
                "https://github.com/me/other/pull/41",
                "me/other/pull/41",
                false,
            ),
            (
                "https://github.com/me/site/pull/41\n",
                "me/site/pull/41",
                true,
            ),
            (
                "HTTPS://GitHub.com/me/site/pull/41",
                "me/site/pull/41",
                true,
            ),
        ] {
            let pull_request: PullRequest = address.parse().unwrap();
            assert_eq!(pull_request.to_string(), format!("https://{HOST}/{plain}"));
            assert_eq!(remote.has(&pull_request), expected, "{address}");
        }
        for address in [
            "",
            "41",
            "github.com/me/site/pull/41",
            "ftp://github.com/me/site/pull/41",
            "https://github.com/me/site/issues/41",
            "https://github.com/me/site/pull/",
            "https://github.com/me/site/pull/new",
            "https://github.com.evil.example/me/site/pull/41",
            "https://me@github.com/me/site/pull/41",
        ] {
            assert_eq!(address.parse::<PullRequest>(), Err(InvalidPullRequest));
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
