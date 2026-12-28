pub mod id;

use std::fmt::{self, Display, Formatter};
use std::path::Path;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::document::{Document, Fields};
use crate::ticket::fields::Title;
use crate::workstream::id::WorkstreamId;

pub type Workstream = Document<WorkstreamFields>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkstreamFields {
    pub id: WorkstreamId,
    pub title: Title,
    pub status: WorkstreamStatus,
    pub created_at: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkstreamStatus {
    Open,
    Done,
    Scrapped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    Done,
    Scrapped,
}

impl Fields for WorkstreamFields {
    fn belong_in(&self, folder: &Path) -> bool {
        self.id.may_name(folder)
    }
}

impl From<Closing> for WorkstreamStatus {
    fn from(closing: Closing) -> Self {
        match closing {
            Closing::Done => Self::Done,
            Closing::Scrapped => Self::Scrapped,
        }
    }
}

impl Display for WorkstreamStatus {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Open => "open",
            Self::Done => "done",
            Self::Scrapped => "scrapped",
        })
    }
}
