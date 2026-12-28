pub(crate) mod criteria;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display, Formatter};
use std::fs;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::domain::ticket::{self, Label};
use crate::domain::title::Title;
use crate::domain::workstream;
use crate::storage;
use crate::storage::document::{self, Document};
use crate::storage::error::{AtPath, Unreadable};

const DIRECTORY: &str = ".beans";

text_type!(Id, "a bean's id");

#[derive(Debug, Clone)]
pub struct Bean {
    pub fields: Fields,
    pub body: String,
}

impl Bean {
    pub fn all_in(project: &Path) -> Result<BTreeMap<Id, Self>, Error> {
        let directory = project.join(DIRECTORY);
        if !directory.is_dir() {
            return Err(Error::NoBeans(project.to_path_buf()));
        }
        let mut paths = BTreeMap::new();
        let mut beans = BTreeMap::new();
        let mut unreadable = Vec::new();
        for path in files_in(&directory)? {
            let content = fs::read(&path).at_path(&path)?;
            let parsed = document::parse::<Fields>(content);
            let Document { fields, body } = match parsed {
                Ok(document) => document,
                Err(reason) => {
                    unreadable.push(Unreadable { path, reason });
                    continue;
                }
            };
            let id = id_of(&path)?;
            let body = body.strip_prefix('\n').unwrap_or(&body).to_owned();
            if let Some(first) = paths.insert(id.clone(), path.clone()) {
                return Err(Error::Duplicate {
                    id,
                    first,
                    second: path,
                });
            }
            beans.insert(id, Self { fields, body });
        }
        match unreadable.is_empty() {
            true => Ok(beans),
            false => Err(Error::Unreadable(unreadable)),
        }
    }

    pub fn is_epic(&self) -> bool {
        self.fields.kind == Type::Epic
    }
}

fn files_in(directory: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut files = Vec::new();
    let mut waiting = vec![directory.to_path_buf()];
    while let Some(directory) = waiting.pop() {
        for entry in fs::read_dir(&directory).at_path(&directory)? {
            let entry = entry.at_path(&directory)?;
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if entry.file_type().at_path(&path)?.is_dir() {
                waiting.push(path);
            } else if path.extension().is_some_and(|extension| extension == "md") {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn id_of(path: &Path) -> Result<Id, Error> {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let id = name.split_once("--").map_or(&*name, |(id, _)| id);
    id.parse().map_err(|_| Error::NoId(path.to_path_buf()))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub title: Title,
    pub status: Status,
    #[serde(rename = "type")]
    pub kind: Type,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub tags: BTreeSet<Label>,
    pub created_at: Timestamp,
    #[serde(rename = "updated_at")]
    _updated: Option<Timestamp>,
    #[serde(rename = "order")]
    _order: Option<String>,
    pub parent: Option<Id>,
    #[serde(default)]
    pub blocking: BTreeSet<Id>,
    #[serde(default)]
    pub blocked_by: BTreeSet<Id>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    InProgress,
    Todo,
    Draft,
    Completed,
    Scrapped,
}

impl Display for Status {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::InProgress => "in-progress",
            Self::Todo => "todo",
            Self::Draft => "draft",
            Self::Completed => "completed",
            Self::Scrapped => "scrapped",
        })
    }
}

impl From<Status> for ticket::Status {
    fn from(status: Status) -> Self {
        match status {
            Status::InProgress | Status::Todo | Status::Draft => Self::Draft,
            Status::Completed => Self::Done,
            Status::Scrapped => Self::Scrapped,
        }
    }
}

impl From<Status> for workstream::Status {
    fn from(status: Status) -> Self {
        match status {
            Status::InProgress | Status::Todo | Status::Draft => Self::Open,
            Status::Completed => Self::Done,
            Status::Scrapped => Self::Scrapped,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Type {
    Milestone,
    Epic,
    Bug,
    Feature,
    Task,
}

impl Display for Type {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Milestone => "milestone",
            Self::Epic => "epic",
            Self::Bug => "bug",
            Self::Feature => "feature",
            Self::Task => "task",
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Critical,
    High,
    #[default]
    Normal,
    Low,
    Deferred,
}

impl Display for Priority {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Critical => "critical",
            Self::High => "high",
            Self::Normal => "normal",
            Self::Low => "low",
            Self::Deferred => "deferred",
        })
    }
}

impl From<Priority> for ticket::Priority {
    fn from(priority: Priority) -> Self {
        match priority {
            Priority::Critical | Priority::High => Self::High,
            Priority::Normal => Self::Normal,
            Priority::Low | Priority::Deferred => Self::Low,
        }
    }
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("{} has no {DIRECTORY} directory", .0.display())]
    NoBeans(PathBuf),
    #[error("{} is not named by a bean's id", .0.display())]
    NoId(PathBuf),
    #[error("some beans cannot be read:{}", lines(.0))]
    Unreadable(Vec<Unreadable>),
    #[error("two beans have the id {id}: {}, {}", first.display(), second.display())]
    Duplicate {
        id: Id,
        first: PathBuf,
        second: PathBuf,
    },
    #[error(transparent)]
    File(#[from] storage::error::Error),
}

fn lines(unreadable: &[Unreadable]) -> String {
    unreadable
        .iter()
        .map(|unreadable| format!("\n  {unreadable}"))
        .collect()
}
