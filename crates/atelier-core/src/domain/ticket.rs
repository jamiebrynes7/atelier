use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use jiff::Timestamp;
use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

use crate::domain::agent;
use crate::domain::criteria;
use crate::domain::kind;
use crate::domain::repository;
use crate::domain::title::Title;
use crate::domain::workstream;

id_type!(Id, "ticket", "t-");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    pub id: Id,
    pub home: Home,
    pub fields: Fields,
    pub body: String,
}

impl Ticket {
    pub(crate) fn draft(id: Id, created_at: Timestamp, args: CreateArgs) -> Self {
        Self {
            id,
            home: Home::Inbox,
            fields: Fields {
                title: args.title,
                kind: Some(args.kind),
                status: Status::Draft,
                priority: args.priority,
                created_at,
                labels: args.labels,
                repositories: args.repositories,
                review: None,
                blockers: BTreeSet::new(),
                lease: None,
                criteria: criteria::Criteria::default(),
            },
            body: args.body,
        }
    }

    pub(crate) fn is_inbox_draft(&self) -> bool {
        self.home == Home::Inbox && self.fields.status == Status::Draft
    }

    pub(crate) fn mentions(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        let fields = &self.fields;
        let criteria = fields.criteria.items().iter();
        [self.id.to_string(), fields.title.to_string()]
            .into_iter()
            .chain(fields.labels.iter().map(ToString::to_string))
            .chain(criteria.map(|criterion| criterion.text.to_string()))
            .any(|part| part.to_lowercase().contains(&text))
            || self.body.to_lowercase().contains(&text)
    }

    pub(crate) fn edit(&mut self, args: EditArgs) {
        if let Some(title) = args.title {
            self.fields.title = title;
        }
        if let Some(kind) = args.kind {
            self.fields.kind = Some(kind);
        }
        if let Some(priority) = args.priority {
            self.fields.priority = priority;
        }
        args.labels.apply_to(&mut self.fields.labels);
        args.repositories.apply_to(&mut self.fields.repositories);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub title: Title,
    #[serde(
        default,
        deserialize_with = "kind_if_any",
        skip_serializing_if = "Option::is_none"
    )]
    pub kind: Option<kind::Name>,
    pub status: Status,
    pub priority: Priority,
    pub created_at: Timestamp,
    #[serde(default)]
    pub labels: BTreeSet<Label>,
    #[serde(default)]
    pub repositories: BTreeSet<repository::Name>,
    #[serde(default)]
    pub review: Option<ReviewLevel>,
    #[serde(default)]
    pub blockers: BTreeSet<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease: Option<agent::Id>,
    #[serde(default)]
    pub criteria: criteria::Criteria,
}

fn kind_if_any<'de, D: Deserializer<'de>>(fields: D) -> Result<Option<kind::Name>, D::Error> {
    let name = Option::<kind::Name>::deserialize(fields)?;
    Ok(name.filter(|name| !name.stands_for_none()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Home {
    Inbox,
    Workstream(workstream::Id),
}

impl Home {
    pub fn workstream(&self) -> Option<&workstream::Id> {
        match self {
            Self::Inbox => None,
            Self::Workstream(id) => Some(id),
        }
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

impl Status {
    pub fn is_closed(self) -> bool {
        match self {
            Self::Draft | Self::Ready | Self::Accepted => false,
            Self::Done | Self::Scrapped => true,
        }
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    High,
    #[default]
    Normal,
    Low,
}

impl FromStr for Priority {
    type Err = InvalidPriority;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "high" => Ok(Self::High),
            "normal" => Ok(Self::Normal),
            "low" => Ok(Self::Low),
            _ => Err(InvalidPriority),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a priority is `high`, `normal` or `low`")]
pub struct InvalidPriority;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewLevel {
    #[default]
    Full,
    Light,
}

impl FromStr for ReviewLevel {
    type Err = InvalidReviewLevel;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "full" => Ok(Self::Full),
            "light" => Ok(Self::Light),
            _ => Err(InvalidReviewLevel),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a review level is `full` or `light`")]
pub struct InvalidReviewLevel;

text_type!(Label, "a label");

#[derive(Debug, Clone)]
pub struct CreateArgs {
    pub title: Title,
    pub kind: kind::Name,
    pub priority: Priority,
    pub labels: BTreeSet<Label>,
    pub repositories: BTreeSet<repository::Name>,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct EditArgs {
    pub title: Option<Title>,
    pub kind: Option<kind::Name>,
    pub priority: Option<Priority>,
    pub labels: Diff<Label>,
    pub repositories: Diff<repository::Name>,
}

#[derive(Debug, Clone)]
pub struct Diff<T> {
    pub add: Vec<T>,
    pub remove: Vec<T>,
}

impl<T: Ord> Diff<T> {
    fn apply_to(self, set: &mut BTreeSet<T>) {
        set.extend(self.add);
        for item in &self.remove {
            set.remove(item);
        }
    }
}
