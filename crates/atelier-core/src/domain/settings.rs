use serde::{Deserialize, Serialize};

use crate::domain::{capture, worker};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "worker::Settings::is_empty")]
    pub worker: worker::Settings,
    #[serde(default, skip_serializing_if = "capture::Settings::is_empty")]
    pub capture: capture::Settings,
}

impl Settings {
    pub(crate) fn with_fallbacks(self) -> Self {
        Self {
            capture: self.capture.or(&self.worker),
            worker: self.worker,
        }
    }
}
