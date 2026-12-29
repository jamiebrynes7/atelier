use std::fmt::{self, Display, Formatter};
use std::path::PathBuf;
use std::str::FromStr;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::domain::continuation::Continuation;
use crate::domain::criteria::Criterion;
use crate::domain::history::{self, Event, RunEnd};
use crate::domain::passage::Passage;
use crate::domain::repository::{self, Branch, Commit};
use crate::domain::title::Title;
use crate::domain::worker::{Model, PermissionMode, Provider, Settings};
use crate::domain::{agent, host, ticket};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub kind: Kind,
    pub repository: repository::Name,
    pub host: host::Name,
    pub branch: Branch,
    pub base_commit: Commit,
    pub criteria: Vec<Criterion>,
    pub dispatched_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continues: Option<Continuation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker: Option<Worker>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted: Option<Acceptance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<End>,
}

impl Run {
    #[must_use = "the history records the end of a run"]
    pub(crate) fn finish(&mut self, id: &Id, end: End) -> Event {
        let ended = Event {
            time: end.at,
            kind: history::Kind::RunEnded(RunEnd {
                run: id.clone(),
                outcome: end.outcome,
            }),
        };
        self.end = Some(end);
        ended
    }

    pub(crate) fn outcome(&self) -> Option<Outcome> {
        self.end.as_ref().map(|end| end.outcome)
    }

    pub(crate) fn goes_on_from(&self, earlier: &Id) -> bool {
        let continues = self.continues.as_ref();
        let is_named = continues.is_some_and(|continues| continues.run == *earlier);
        is_named && (self.worker.is_some() || self.end.is_none())
    }

    pub(crate) fn accepted_commit(&self) -> Option<&Commit> {
        self.accepted.as_ref().map(|accepted| &accepted.commit)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Id {
    pub ticket: ticket::Id,
    pub number: Number,
}

impl Id {
    pub(crate) fn branch(&self, title: &Title) -> Branch {
        Branch(match title.slug().as_str() {
            "" => self.to_string(),
            slug => format!("{self}-{slug}"),
        })
    }

    pub(crate) fn branch_prefix(ticket: &ticket::Id) -> String {
        format!("{ticket}-")
    }
}

impl FromStr for Id {
    type Err = InvalidId;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.rsplit_once('-')
            .and_then(|(ticket, number)| {
                Some(Self {
                    ticket: ticket.parse().ok()?,
                    number: number.parse().ok()?,
                })
            })
            .ok_or_else(|| InvalidId(text.to_owned()))
    }
}

impl TryFrom<String> for Id {
    type Error = InvalidId;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Id> for String {
    fn from(id: Id) -> Self {
        id.to_string()
    }
}

impl Display for Id {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&format!("{}-{}", self.ticket, self.number))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{0}` is not a run id, which looks like `t-7k2m-01`")]
pub struct InvalidId(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Number(u32);

impl Number {
    pub(crate) const FIRST: Self = Self(1);

    pub(crate) fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

impl FromStr for Number {
    type Err = InvalidNumber;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.parse()
            .map(Self)
            .ok()
            .filter(|number| *number >= Self::FIRST && number.to_string() == text)
            .ok_or(InvalidNumber)
    }
}

impl Display for Number {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}", self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a run is numbered from `01`")]
pub struct InvalidNumber;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Change,
    Probe,
}

impl Kind {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde passes fields by reference"
    )]
    pub(crate) fn is_change(&self) -> bool {
        *self == Self::Change
    }
}

impl FromStr for Kind {
    type Err = InvalidKind;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "change" => Ok(Self::Change),
            "probe" => Ok(Self::Probe),
            _ => Err(InvalidKind),
        }
    }
}

impl Display for Kind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Change => "change",
            Self::Probe => "probe",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a ticket is a `change` or a `probe`")]
pub struct InvalidKind;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Worker {
    pub agent: agent::Id,
    pub workspace: WorkspaceId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<Provider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Model>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_mode: Option<PermissionMode>,
}

impl Worker {
    pub(crate) fn new(agent: agent::Id, workspace: WorkspaceId) -> Self {
        Self {
            agent,
            workspace,
            provider: None,
            model: None,
            permission_mode: None,
        }
    }

    pub(crate) fn fill_in(&mut self, observed: Settings) {
        let known = Settings {
            provider: self.provider.take(),
            model: self.model.take(),
            permission_mode: self.permission_mode.take(),
        };
        let Settings {
            provider,
            model,
            permission_mode,
        } = known.or(observed);
        self.provider = provider;
        self.model = model;
        self.permission_mode = permission_mode;
    }

    pub(crate) fn is_fully_known(&self) -> bool {
        self.provider.is_some() && self.model.is_some() && self.permission_mode.is_some()
    }
}

text_type!(WorkspaceId, "a workspace id");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Acceptance {
    pub at: Timestamp,
    pub commit: Commit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct End {
    pub at: Timestamp,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Passage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed_dispatch: Option<FailedDispatch>,
}

impl End {
    pub(crate) fn new(at: Timestamp, outcome: Outcome) -> Self {
        Self {
            at,
            outcome,
            reason: None,
            failed_dispatch: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Landed,
    Answered,
    Rejected,
    Failed,
    Abandoned,
}

impl Display for Outcome {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Landed => "landed",
            Self::Answered => "answered",
            Self::Rejected => "rejected",
            Self::Failed => "failed",
            Self::Abandoned => "abandoned",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FailedDispatch {
    pub step: Step,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_behind: Vec<Leftover>,
}

impl Display for FailedDispatch {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "could not {}: {}", self.step, self.reason)?;
        match &self.left_behind[..] {
            [] => Ok(()),
            [first, rest @ ..] => {
                write!(f, "; left behind: {first}")?;
                rest.iter().try_for_each(|left| write!(f, ", {left}"))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case", deny_unknown_fields)]
pub enum Leftover {
    Workspace {
        id: WorkspaceId,
        directory: PathBuf,
        branch: Branch,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<agent::Id>,
        reason: String,
    },
    Worker {
        workspace: WorkspaceId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<agent::Id>,
        reason: String,
    },
    Directory {
        path: PathBuf,
        reason: String,
    },
    Branch {
        name: Branch,
        reason: String,
    },
    Unknown {
        branch: Branch,
        reason: String,
    },
}

impl Display for Leftover {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Workspace {
                id,
                directory,
                branch,
                agent,
                reason,
            } => {
                let directory = directory.display();
                write!(
                    f,
                    "the workspace {id} in {directory} on the branch {branch}"
                )?;
                match agent {
                    Some(agent) => write!(f, " with the agent {agent}")?,
                    None => write!(f, " with any agent in it")?,
                }
                write!(f, " ({reason})")
            }
            Self::Worker {
                workspace,
                agent,
                reason,
            } => {
                match agent {
                    Some(agent) => write!(f, "the agent {agent}")?,
                    None => write!(f, "possibly a new agent")?,
                }
                write!(
                    f,
                    " in the workspace {workspace}, to be archived without the workspace before the next start ({reason})"
                )
            }
            Self::Directory { path, reason } => {
                write!(f, "the directory {} ({reason})", path.display())
            }
            Self::Branch { name, reason } => write!(f, "the branch {name} ({reason})"),
            Self::Unknown { branch, reason } => {
                write!(f, "possibly a workspace for the branch {branch} ({reason})")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    CreateWorktree,
    SwitchBranch,
    StartWorker,
    RecordWorker,
}

impl Display for Step {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::CreateWorktree => "create the worktree",
            Self::SwitchBranch => "switch the worktree to the branch of the run",
            Self::StartWorker => "start the worker",
            Self::RecordWorker => "record the worker",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_id_is_its_ticket_and_a_number_of_two_digits_or_more() {
        for (text, ticket) in [
            ("t-7k2m-01", "t-7k2m"),
            ("t-7k2m-100", "t-7k2m"),
            ("a-b-01-02", "a-b-01"),
        ] {
            let id: Id = text.parse().unwrap();
            assert_eq!(id.ticket.as_str(), ticket);
            assert_eq!(id.to_string(), text);
        }
        for text in ["", "t-7k2m", "t-7k2m-1", "t-7k2m-00", "t-7k2m-001", "t-01"] {
            assert!(text.parse::<Id>().is_err(), "{text:?}");
        }
    }

    #[test]
    fn a_branch_says_what_its_run_is_about() {
        let id: Id = "t-7k2m-01".parse().unwrap();
        for (title, expected) in [
            ("Dispatch a worker", "t-7k2m-01-dispatch-a-worker"),
            ("日本語", "t-7k2m-01"),
        ] {
            let branch = id.branch(&title.parse().unwrap());
            assert_eq!(branch.as_str(), expected);
            assert!(expected.starts_with(&Id::branch_prefix(&id.ticket)));
            assert_eq!(expected.parse(), Ok(branch));
        }
    }

    #[test]
    fn numbers_continue_past_two_digits_and_sort_by_value() {
        let last: Number = "99".parse().unwrap();
        assert_eq!(last.next().to_string(), "100");
        assert!(last < last.next());
    }

    #[test]
    fn what_a_failed_dispatch_left_behind_reads_back_as_written() {
        let branch: Branch = "t-7k2m-01".parse().unwrap();
        let reason = "still running".to_owned();
        let workspace = |agent| Leftover::Workspace {
            id: "wks_1".parse().unwrap(),
            directory: "/worktrees/t-7k2m-01".into(),
            branch: branch.clone(),
            agent,
            reason: reason.clone(),
        };
        let left_behind = vec![
            workspace(None),
            workspace(Some(
                "9a41f4ab-21ec-4eee-b0b1-63dd7261e336".parse().unwrap(),
            )),
            Leftover::Directory {
                path: "/worktrees/t-7k2m-01".into(),
                reason: reason.clone(),
            },
            Leftover::Branch {
                name: branch.clone(),
                reason: reason.clone(),
            },
            Leftover::Unknown {
                branch: branch.clone(),
                reason: reason.clone(),
            },
        ];
        let written = serde_json::to_string(&left_behind).unwrap();
        let read: Vec<Leftover> = serde_json::from_str(&written).unwrap();
        assert_eq!(read, left_behind);
    }
}
