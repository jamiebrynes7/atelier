use std::fmt::{self, Display, Formatter};
use std::path::Path;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::domain::document::{self, Document};
use crate::domain::title::Title;

id_type!(Id, "workstream", "w-");

pub type Workstream = Document<Fields>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub id: Id,
    pub title: Title,
    pub status: Status,
    pub created_at: Timestamp,
}

impl document::Fields for Fields {
    fn belong_in(&self, folder: &Path) -> bool {
        self.id.may_name(folder)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Open,
    Done,
    Scrapped,
}

impl From<Closing> for Status {
    fn from(closing: Closing) -> Self {
        match closing {
            Closing::Done => Self::Done,
            Closing::Scrapped => Self::Scrapped,
        }
    }
}

impl Display for Status {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Open => "open",
            Self::Done => "done",
            Self::Scrapped => "scrapped",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    Done,
    Scrapped,
}
