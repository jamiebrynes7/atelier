use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};
use std::path::Path;
use std::str::FromStr;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::document::Fields;
use crate::ticket::criteria::Criteria;
use crate::ticket::id::TicketId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TicketFields {
    pub id: TicketId,
    pub title: Title,
    pub status: Status,
    pub priority: Priority,
    pub created_at: Timestamp,
    #[serde(default)]
    pub labels: BTreeSet<Label>,
    #[serde(default)]
    pub repositories: BTreeSet<RepositoryName>,
    #[serde(default)]
    pub review: Option<ReviewLevel>,
    #[serde(default)]
    pub blockers: BTreeSet<TicketId>,
    #[serde(default)]
    pub criteria: Criteria,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewLevel {
    #[default]
    Full,
    Light,
}

impl Fields for TicketFields {
    fn belong_in(&self, folder: &Path) -> bool {
        self.id.may_name(folder)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Draft,
    Ready,
    Accepted,
    Done,
    Scrapped,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    High,
    #[default]
    Normal,
    Low,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Title(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Label(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RepositoryName(String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CriterionText(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InvalidField {
    #[error("a title must be one line of text")]
    Title,
    #[error("a label must be one line of text")]
    Label,
    #[error(
        "a repository name may contain letters, digits, `.`, `_` and `-`, and starts with a letter or digit"
    )]
    RepositoryName,
    #[error("a criterion must be one line of text")]
    CriterionText,
    #[error("a review level is `full` or `light`")]
    ReviewLevel,
    #[error("a priority is `high`, `normal` or `low`")]
    Priority,
}

impl Status {
    pub fn is_closed(self) -> bool {
        match self {
            Self::Draft | Self::Ready | Self::Accepted => false,
            Self::Done | Self::Scrapped => true,
        }
    }
}

impl FromStr for Title {
    type Err = InvalidField;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        one_line(text).map(Self).ok_or(InvalidField::Title)
    }
}

impl FromStr for Label {
    type Err = InvalidField;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        one_line(text).map(Self).ok_or(InvalidField::Label)
    }
}

impl FromStr for CriterionText {
    type Err = InvalidField;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        one_line(text).map(Self).ok_or(InvalidField::CriterionText)
    }
}

impl FromStr for ReviewLevel {
    type Err = InvalidField;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "full" => Ok(Self::Full),
            "light" => Ok(Self::Light),
            _ => Err(InvalidField::ReviewLevel),
        }
    }
}

impl Display for ReviewLevel {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Full => "full",
            Self::Light => "light",
        })
    }
}

impl FromStr for RepositoryName {
    type Err = InvalidField;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
        if text.starts_with(|c: char| c.is_ascii_alphanumeric()) && text.chars().all(allowed) {
            return Ok(Self(text.to_owned()));
        }
        Err(InvalidField::RepositoryName)
    }
}

impl FromStr for Priority {
    type Err = InvalidField;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "high" => Ok(Self::High),
            "normal" => Ok(Self::Normal),
            "low" => Ok(Self::Low),
            _ => Err(InvalidField::Priority),
        }
    }
}

impl Display for Priority {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::High => "high",
            Self::Normal => "normal",
            Self::Low => "low",
        })
    }
}

impl Display for Status {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Draft => "draft",
            Self::Ready => "ready",
            Self::Accepted => "accepted",
            Self::Done => "done",
            Self::Scrapped => "scrapped",
        })
    }
}

macro_rules! text_field {
    ($($name:ident),*) => {$(
        impl TryFrom<String> for $name {
            type Error = InvalidField;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                text.parse()
            }
        }

        impl From<$name> for String {
            fn from(field: $name) -> Self {
                field.0
            }
        }

        impl Display for $name {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                f.pad(&self.0)
            }
        }
    )*};
}

text_field!(Title, Label, RepositoryName, CriterionText);

fn one_line(text: &str) -> Option<String> {
    let text = text.trim();
    let breaks_line = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    (!text.is_empty() && !text.contains(breaks_line)).then(|| text.to_owned())
}
