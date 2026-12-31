use serde::{Deserialize, Serialize};

use crate::domain::questions::Questions;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wants {
    Permission { tool: String },
    Answer(Option<Questions>),
}
