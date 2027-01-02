use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};
use tempfile::TempDir;

use crate::support::make_executable;

const SCRIPT: &str = include_str!("gh.sh");

pub const MERGED_AT: &str = "2041-01-01T10:00:00Z";
pub const OPENED_AT: &str = "2040-01-01T09:30:00Z";
pub const HEAD: &str = "1e36698bc421c0d3fcce19d287afb10c4cef5397";
pub const NEWER: &str = "2f47709cd532d1e4addf2ae398b0c21d5df064a8";

#[derive(Debug, Clone)]
pub enum Fault {
    RefusingMerges(&'static str),
    FailingAfterMerges,
    Queueing,
    Unreachable,
    Undecided { times: usize },
    AskedForMethodsAfter { command: String },
}

pub struct GitHub {
    directory: TempDir,
}

impl GitHub {
    pub fn install() -> Self {
        let github = Self {
            directory: tempfile::tempdir().unwrap(),
        };
        for directory in ["bin", "pulls"] {
            fs::create_dir(github.path(directory)).unwrap();
        }
        let program = github.path("bin/gh");
        fs::write(&program, SCRIPT).unwrap();
        make_executable(&program);
        github.allow([true, true, true]);
        github
    }

    pub fn programs(&self) -> PathBuf {
        self.path("bin")
    }

    pub fn open(&self, address: &str, head: &str) {
        self.set(address, head, &json!({}));
    }

    pub fn set(&self, address: &str, head: &str, changes: &Value) {
        let mut pull = json!({
            "state": "OPEN",
            "isDraft": false,
            "headRefOid": head,
            "baseRefName": "main",
            "createdAt": OPENED_AT,
            "mergedAt": null,
            "closedAt": null,
            "mergeStateStatus": "CLEAN",
            "mergeable": "MERGEABLE",
            "statusCheckRollup": [],
        });
        let changes = changes.as_object().unwrap().clone();
        pull.as_object_mut().unwrap().extend(changes);
        fs::write(self.pull(address), pull.to_string()).unwrap();
    }

    pub fn merge_by_hand(&self, address: &str, head: &str) {
        let merged =
            json!({"state": "MERGED", "mergedAt": MERGED_AT, "mergeStateStatus": "UNKNOWN"});
        self.set(address, head, &merged);
    }

    pub fn allow(&self, [squash, rebase, merge]: [bool; 3]) {
        let methods = json!({
            "squashMergeAllowed": squash,
            "rebaseMergeAllowed": rebase,
            "mergeCommitAllowed": merge,
        });
        fs::write(self.path("methods"), methods.to_string()).unwrap();
    }

    pub fn fail_with(&self, fault: Fault) {
        let (marker, content) = match fault {
            Fault::RefusingMerges(reason) => ("refusing-merges", reason.to_owned()),
            Fault::FailingAfterMerges => ("failing-after-merges", String::new()),
            Fault::Queueing => ("queueing", String::new()),
            Fault::Unreachable => ("unreachable", String::new()),
            Fault::AskedForMethodsAfter { command } => ("before-methods", command),
            Fault::Undecided { times } => ("undecided", "\n".repeat(times)),
        };
        fs::write(self.path(marker), content).unwrap();
    }

    pub fn recover(&self) {
        fs::remove_file(self.path("unreachable")).unwrap();
    }

    pub fn merges(&self) -> Vec<String> {
        let mut calls = self.calls();
        calls.retain(|call| call.starts_with("pr merge"));
        calls
    }

    pub fn calls(&self) -> Vec<String> {
        let calls = fs::read_to_string(self.path("calls")).unwrap_or_default();
        calls.lines().map(str::to_owned).collect()
    }

    fn pull(&self, address: &str) -> PathBuf {
        self.path("pulls").join(address.replace(['/', ':'], "_"))
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.directory.path().join(relative)
    }
}
