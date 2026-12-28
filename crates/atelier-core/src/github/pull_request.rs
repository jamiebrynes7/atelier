use std::fmt::{self, Display, Formatter};
use std::thread;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::domain::repository::{self, Branch, Commit};
use crate::github::{Error, ask};

const A_FEW_SECONDS: Duration = Duration::from_secs(6);
const PAUSE: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) address: repository::PullRequest,
    pub(crate) base: Branch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    pub address: repository::PullRequest,
    pub is_draft: bool,
    pub head: Commit,
    pub checks: Vec<Check>,
    pub readiness: Readiness,
}

#[derive(Debug, thiserror::Error)]
#[error("could not look up {pull_request}: {reason}")]
pub struct LookUpFailed {
    pull_request: repository::PullRequest,
    reason: Error,
}

impl PullRequest {
    pub(crate) fn look_up(target: &Target) -> Result<Self, LookUpFailed> {
        let address = target.address.to_string();
        let fields =
            "state,isDraft,headRefOid,baseRefName,mergedAt,mergeStateStatus,statusCheckRollup";
        match ask::<View>(&["pr", "view", &address, "--json", fields]) {
            Ok(view) => Ok(view.of(target)),
            Err(reason) => Err(LookUpFailed {
                pull_request: target.address.clone(),
                reason,
            }),
        }
    }

    pub(crate) fn look_up_when_decided(target: &Target) -> Result<Self, LookUpFailed> {
        Self::look_up_until(target, |seen| {
            seen.readiness != Readiness::Blocked(Obstacle::Undecided)
        })
    }

    pub(crate) fn look_up_when_merged(target: &Target) -> Result<Self, LookUpFailed> {
        Self::look_up_until(target, Self::is_merged)
    }

    fn look_up_until(
        target: &Target,
        is_settled: impl Fn(&Self) -> bool,
    ) -> Result<Self, LookUpFailed> {
        let started = Instant::now();
        loop {
            let seen = Self::look_up(target)?;
            if is_settled(&seen) || started.elapsed() >= A_FEW_SECONDS {
                return Ok(seen);
            }
            thread::sleep(PAUSE);
        }
    }

    pub(crate) fn is_merged(&self) -> bool {
        self.state() == State::Merged
    }

    pub fn state(&self) -> State {
        match self.readiness {
            Readiness::Merged { .. } => State::Merged,
            Readiness::Blocked(Obstacle::Closed) => State::Closed,
            Readiness::Ready | Readiness::Blocked(_) => State::Open,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    Merged { at: Timestamp },
    Blocked(Obstacle),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "Viewed")]
struct View {
    stage: Stage,
    is_draft: bool,
    head: Commit,
    base: Branch,
    checks: Vec<Check>,
    merge_state: MergeState,
}

impl View {
    fn of(self, target: &Target) -> PullRequest {
        PullRequest {
            readiness: self.readiness(&target.base),
            address: target.address.clone(),
            is_draft: self.is_draft,
            head: self.head,
            checks: self.checks,
        }
    }

    fn readiness(&self, expected_base: &Branch) -> Readiness {
        let unpassed = || {
            let checks = self.checks.iter();
            let unpassed = checks.filter(|check| check.state != CheckState::Passed);
            Unpassed(unpassed.cloned().collect())
        };
        Readiness::Blocked(match (self.stage, &self.merge_state) {
            (Stage::Merged { at }, _) => return Readiness::Merged { at },
            (Stage::Closed, _) => Obstacle::Closed,
            (Stage::Open, _) if self.is_draft => Obstacle::Draft,
            (Stage::Open, _) if self.base != *expected_base => Obstacle::OtherBase {
                base: self.base.clone(),
                expected: expected_base.clone(),
            },
            (Stage::Open, state) => match state {
                MergeState::Clean | MergeState::HasHooks => return Readiness::Ready,
                MergeState::Draft => Obstacle::Draft,
                MergeState::Unknown => Obstacle::Undecided,
                MergeState::Dirty => Obstacle::Conflicts,
                MergeState::Behind => Obstacle::Behind,
                MergeState::Blocked => Obstacle::Blocked(unpassed()),
                MergeState::Unstable => Obstacle::Checks(unpassed()),
                MergeState::Other(state) => Obstacle::Unfamiliar(state.clone()),
            },
        })
    }
}

#[derive(Debug, Clone, Copy)]
enum Stage {
    Open,
    Merged { at: Timestamp },
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum State {
    Open,
    Merged,
    Closed,
}

impl Display for State {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Open => "open",
            Self::Merged => "merged",
            Self::Closed => "closed",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RollupEntry")]
pub struct Check {
    pub name: String,
    pub state: CheckState,
}

impl Display for Check {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name, self.state)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckState {
    Passed,
    Failed,
    Pending,
}

impl Display for CheckState {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Pending => "pending",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Obstacle {
    #[error("it was closed without being merged")]
    Closed,
    #[error("it is a draft")]
    Draft,
    #[error("it targets {base}, but the base branch of its repository is {expected}")]
    OtherBase { base: Branch, expected: Branch },
    #[error("GitHub has not worked out yet whether it can be merged")]
    Undecided,
    #[error("it conflicts with its base branch")]
    Conflicts,
    #[error("its branch is behind its base branch")]
    Behind,
    #[error("the repository's rules on GitHub block it{0}")]
    Blocked(Unpassed),
    #[error("not every check has passed{0}")]
    Checks(Unpassed),
    #[error("its merge state on GitHub is {0}, which atelier does not know")]
    Unfamiliar(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unpassed(Vec<Check>);

impl Display for Unpassed {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let mut separator = ": ";
        for check in &self.0 {
            write!(f, "{separator}{check}")?;
            separator = ", ";
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MergeState {
    Clean,
    HasHooks,
    Unstable,
    Blocked,
    Behind,
    Dirty,
    Draft,
    Unknown,
    Other(String),
}

impl From<String> for MergeState {
    fn from(name: String) -> Self {
        match name.as_str() {
            "CLEAN" => Self::Clean,
            "HAS_HOOKS" => Self::HasHooks,
            "UNSTABLE" => Self::Unstable,
            "BLOCKED" => Self::Blocked,
            "BEHIND" => Self::Behind,
            "DIRTY" => Self::Dirty,
            "DRAFT" => Self::Draft,
            "UNKNOWN" => Self::Unknown,
            _ => Self::Other(name),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Viewed {
    state: State,
    is_draft: bool,
    head_ref_oid: Commit,
    base_ref_name: Branch,
    merged_at: Option<Timestamp>,
    merge_state_status: String,
    status_check_rollup: Option<Vec<Check>>,
}

#[derive(Debug, thiserror::Error)]
#[error("a merged pull request has no time of its merge")]
struct NoTimeOfMerge;

impl TryFrom<Viewed> for View {
    type Error = NoTimeOfMerge;

    fn try_from(viewed: Viewed) -> Result<Self, Self::Error> {
        Ok(Self {
            stage: match (viewed.state, viewed.merged_at) {
                (State::Open, _) => Stage::Open,
                (State::Closed, _) => Stage::Closed,
                (State::Merged, Some(at)) => Stage::Merged { at },
                (State::Merged, None) => return Err(NoTimeOfMerge),
            },
            is_draft: viewed.is_draft,
            head: viewed.head_ref_oid,
            base: viewed.base_ref_name,
            checks: viewed.status_check_rollup.unwrap_or_default(),
            merge_state: viewed.merge_state_status.into(),
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "__typename")]
enum RollupEntry {
    CheckRun {
        name: String,
        status: String,
        conclusion: Option<String>,
    },
    StatusContext {
        context: String,
        state: String,
    },
}

impl From<RollupEntry> for Check {
    fn from(entry: RollupEntry) -> Self {
        match entry {
            RollupEntry::CheckRun {
                name,
                status,
                conclusion,
            } => Self {
                name,
                state: match (status.as_str(), conclusion.as_deref()) {
                    ("COMPLETED", Some("SUCCESS" | "NEUTRAL" | "SKIPPED")) => CheckState::Passed,
                    ("COMPLETED", _) => CheckState::Failed,
                    _ => CheckState::Pending,
                },
            },
            RollupEntry::StatusContext { context, state } => Self {
                name: context,
                state: match state.as_str() {
                    "SUCCESS" => CheckState::Passed,
                    "PENDING" | "EXPECTED" => CheckState::Pending,
                    _ => CheckState::Failed,
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn viewed(change: Value) -> PullRequest {
        let mut view = json!({
            "state": "OPEN",
            "isDraft": false,
            "headRefOid": "1e36698bc421c0d3fcce19d287afb10c4cef5397",
            "baseRefName": "main",
            "mergedAt": null,
            "mergeStateStatus": "CLEAN",
            "statusCheckRollup": [],
        });
        let changes = change.as_object().unwrap().clone();
        view.as_object_mut().unwrap().extend(changes);
        let view: View = serde_json::from_value(view).unwrap();
        view.of(&Target {
            address: "https://github.com/me/site/pull/41".parse().unwrap(),
            base: "main".parse().unwrap(),
        })
    }

    #[test]
    fn only_a_clean_open_pull_request_that_is_no_draft_is_ready() {
        for state in ["CLEAN", "HAS_HOOKS"] {
            let seen = viewed(json!({"mergeStateStatus": state}));
            assert_eq!(seen.readiness, Readiness::Ready, "{state}");
        }
        for state in [
            "UNSTABLE", "BLOCKED", "BEHIND", "DIRTY", "DRAFT", "UNKNOWN", "NEW",
        ] {
            let seen = viewed(json!({"mergeStateStatus": state}));
            assert!(matches!(seen.readiness, Readiness::Blocked(_)), "{state}");
        }
        let stacked = Obstacle::OtherBase {
            base: "other".parse().unwrap(),
            expected: "main".parse().unwrap(),
        };
        for (change, expected) in [
            (json!({"isDraft": true}), Obstacle::Draft),
            (json!({"state": "CLOSED"}), Obstacle::Closed),
            (json!({"baseRefName": "other"}), stacked),
        ] {
            assert_eq!(viewed(change).readiness, Readiness::Blocked(expected));
        }
    }

    #[test]
    fn a_merged_pull_request_is_merged_whatever_branch_it_targeted() {
        let merged = json!({
            "state": "MERGED",
            "mergedAt": "2026-12-28T21:32:02Z",
            "baseRefName": "other",
        });
        let at = "2026-12-28T21:32:02Z".parse().unwrap();
        assert_eq!(viewed(merged).readiness, Readiness::Merged { at });
    }

    #[test]
    fn a_check_passes_only_with_a_conclusion_that_says_so() {
        let run = |status: &str, conclusion: &str| json!({"__typename": "CheckRun", "name": "ci", "status": status, "conclusion": conclusion});
        let context =
            |state: &str| json!({"__typename": "StatusContext", "context": "ci", "state": state});
        for (entry, expected) in [
            (run("COMPLETED", "SUCCESS"), CheckState::Passed),
            (run("COMPLETED", "SKIPPED"), CheckState::Passed),
            (run("COMPLETED", "NEUTRAL"), CheckState::Passed),
            (run("COMPLETED", "CANCELLED"), CheckState::Failed),
            (run("COMPLETED", "NEW"), CheckState::Failed),
            (run("IN_PROGRESS", ""), CheckState::Pending),
            (run("QUEUED", ""), CheckState::Pending),
            (context("SUCCESS"), CheckState::Passed),
            (context("EXPECTED"), CheckState::Pending),
            (context("PENDING"), CheckState::Pending),
            (context("ERROR"), CheckState::Failed),
        ] {
            let seen = viewed(json!({"statusCheckRollup": [entry]}));
            assert_eq!(seen.checks[0].name, "ci");
            assert_eq!(seen.checks[0].state, expected, "{entry}");
        }
    }

    #[test]
    fn the_checks_that_have_not_passed_are_named() {
        let seen = viewed(json!({
            "mergeStateStatus": "UNSTABLE",
            "statusCheckRollup": [
                {"__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SUCCESS"},
                {"__typename": "CheckRun", "name": "build", "status": "QUEUED", "conclusion": ""},
                {"__typename": "StatusContext", "context": "deploy", "state": "FAILURE"},
            ],
        }));
        let Readiness::Blocked(obstacle) = seen.readiness else {
            panic!("{:?}", seen.readiness);
        };
        assert_eq!(
            obstacle.to_string(),
            "not every check has passed: build (pending), deploy (failed)"
        );
    }
}
