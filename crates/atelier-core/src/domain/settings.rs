use serde::{Deserialize, Serialize};

use crate::domain::worker;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "worker::Settings::is_empty")]
    pub worker: worker::Settings,
}
