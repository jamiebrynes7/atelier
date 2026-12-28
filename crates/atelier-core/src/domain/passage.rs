use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Passage(String);

impl FromStr for Passage {
    type Err = Blank;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.trim() {
            "" => Err(Blank),
            _ => Ok(Self(text.trim_end().trim_start_matches('\n').to_owned())),
        }
    }
}

impl TryFrom<String> for Passage {
    type Error = Blank;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Passage> for String {
    fn from(passage: Passage) -> Self {
        passage.0
    }
}

impl Display for Passage {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("it has no text")]
pub struct Blank;
