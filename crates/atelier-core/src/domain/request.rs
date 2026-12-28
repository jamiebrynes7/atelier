use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub requested_at: Timestamp,
    pub need: Need,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Need {
    pub kind: Kind,
    pub ask: Ask,
    #[serde(default)]
    pub link: Option<Link>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Review,
    UiCheck,
    Decision,
    Question,
}

impl Display for Kind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Review => "review",
            Self::UiCheck => "UI check",
            Self::Decision => "decision",
            Self::Question => "question",
        })
    }
}

text_type!(Ask, "what a worker asks");

text_type!(Link, "a link");
