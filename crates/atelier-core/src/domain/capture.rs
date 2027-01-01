use serde::{Deserialize, Serialize};

use crate::domain::worker::{self, Model, Provider};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub provider: Option<Provider>,
    pub model: Option<Model>,
}

impl Settings {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn or(self, worker: &worker::Settings) -> Self {
        let provider = self.provider.or_else(|| worker.provider.clone());
        let worker_model = match provider == worker.provider {
            true => worker.model.clone(),
            false => None,
        };
        Self {
            provider,
            model: self.model.or(worker_model),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_comes_from_the_worker_but_never_the_model_of_another_provider() {
        for (capture, worker, expected) in [
            ([None, None], [None, None], [None, None]),
            (
                [None, None],
                [Some("claude"), Some("large")],
                [Some("claude"), Some("large")],
            ),
            (
                [None, Some("small")],
                [Some("claude"), Some("large")],
                [Some("claude"), Some("small")],
            ),
            (
                [Some("claude"), None],
                [Some("claude"), Some("large")],
                [Some("claude"), Some("large")],
            ),
            (
                [Some("codex"), None],
                [Some("claude"), Some("large")],
                [Some("codex"), None],
            ),
            (
                [Some("codex"), None],
                [None, Some("large")],
                [Some("codex"), None],
            ),
            (
                [Some("codex"), Some("mini")],
                [Some("claude"), Some("large")],
                [Some("codex"), Some("mini")],
            ),
        ] {
            let settings = |[provider, model]: [Option<&str>; 2]| Settings {
                provider: provider.map(|name| name.parse().unwrap()),
                model: model.map(|name| name.parse().unwrap()),
            };
            let Settings { provider, model } = settings(worker);
            let worker = worker::Settings {
                provider,
                model,
                permission_mode: None,
            };
            assert_eq!(settings(capture).or(&worker), settings(expected));
        }
    }
}
