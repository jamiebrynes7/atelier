use std::fmt::{self, Display, Formatter};

use serde::{Deserialize, Serialize};

const DEFAULT_WORKER_CAP: usize = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Name {
    #[default]
    Local,
}

impl Name {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
        }
    }
}

impl Display for Name {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Settings {
    pub worker_cap: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            worker_cap: DEFAULT_WORKER_CAP,
        }
    }
}
