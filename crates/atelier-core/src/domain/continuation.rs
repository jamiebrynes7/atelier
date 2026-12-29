use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::domain::repository::Commit;
use crate::domain::run;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Continuation {
    pub run: run::Id,
    pub because: Cause,
    pub from: Commit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cause {
    Ci,
    Conflict,
    Gap,
    User,
    Gone,
}

impl Cause {
    pub fn explained(self) -> &'static str {
        match self {
            Self::Ci => "CI failed on the pull request",
            Self::Conflict => "the pull request conflicts with its base branch",
            Self::Gap => "a criterion isn't really met",
            Self::User => "the user wants something changed after approving the work",
            Self::Gone => "its worker stopped or disappeared before it reported",
        }
    }
}

impl FromStr for Cause {
    type Err = InvalidCause;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "ci" => Ok(Self::Ci),
            "conflict" => Ok(Self::Conflict),
            "gap" => Ok(Self::Gap),
            "user" => Ok(Self::User),
            "gone" => Ok(Self::Gone),
            _ => Err(InvalidCause),
        }
    }
}

impl Display for Cause {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Ci => "ci",
            Self::Conflict => "conflict",
            Self::Gap => "gap",
            Self::User => "user",
            Self::Gone => "gone",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a run is continued because of `ci`, `conflict`, `gap`, `user` or `gone`")]
pub struct InvalidCause;
