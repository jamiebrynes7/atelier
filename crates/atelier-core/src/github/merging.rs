use serde::Deserialize;

use crate::domain::repository::{Commit, MergeMethod, PullRequest, Remote};
use crate::github::{Error, ask, run};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AllowedMethods {
    squash_merge_allowed: bool,
    rebase_merge_allowed: bool,
    merge_commit_allowed: bool,
}

impl AllowedMethods {
    pub(crate) fn of(remote: &Remote) -> Result<Self, Error> {
        let project = remote.project().to_string();
        let fields = "squashMergeAllowed,rebaseMergeAllowed,mergeCommitAllowed";
        ask(&["repo", "view", &project, "--json", fields])
    }

    pub(crate) fn list(&self) -> Vec<MergeMethod> {
        [
            (self.squash_merge_allowed, MergeMethod::Squash),
            (self.rebase_merge_allowed, MergeMethod::Rebase),
            (self.merge_commit_allowed, MergeMethod::Merge),
        ]
        .into_iter()
        .filter_map(|(is_allowed, method)| is_allowed.then_some(method))
        .collect()
    }
}

pub(crate) fn merge(
    pull_request: &PullRequest,
    commit: &Commit,
    method: MergeMethod,
) -> Result<(), Error> {
    let address = pull_request.to_string();
    let method = match method {
        MergeMethod::Squash => "--squash",
        MergeMethod::Rebase => "--rebase",
        MergeMethod::Merge => "--merge",
    };
    let only = ["--match-head-commit", commit.as_str()];
    run(&[&["pr", "merge", &address, method], &only[..]].concat()).map(drop)
}
