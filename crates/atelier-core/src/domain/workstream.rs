use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::domain::title::Title;

id_type!(Id, "workstream", "w-");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workstream {
    pub id: Id,
    pub fields: Fields,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub title: Title,
    pub status: Status,
    pub created_at: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Open,
    Done,
    Scrapped,
}

impl Status {
    pub fn is_closed(self) -> bool {
        match self {
            Self::Open => false,
            Self::Done | Self::Scrapped => true,
        }
    }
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
