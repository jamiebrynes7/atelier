use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::domain::agent::Id;
use crate::domain::title::Title;
use crate::domain::worker::{Model, PermissionMode, Provider, Settings, Thinking};
use crate::paseo::{Answer, CLOSED, ERROR, Error, IDLE, PATIENCE};

const NO_MODEL: &str = "-";
const THINKING_IF_UNKNOWN: &str = "auto";
const MODE_IF_UNKNOWN: &str = "default";
const BETWEEN_TURNS: [&str; 3] = [IDLE, CLOSED, ERROR];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Inspected {
    id: String,
    pub(crate) archived: bool,
    #[serde(default, deserialize_with = "if_understood")]
    status: Option<String>,
    #[serde(default, deserialize_with = "if_understood")]
    name: Option<Title>,
    #[serde(default, deserialize_with = "if_understood")]
    provider: Option<Provider>,
    #[serde(default, deserialize_with = "if_understood")]
    model: Option<Model>,
    #[serde(default, deserialize_with = "if_understood")]
    thinking: Option<Thinking>,
    #[serde(default, deserialize_with = "if_understood")]
    mode: Option<PermissionMode>,
    #[serde(default, deserialize_with = "if_understood")]
    available_modes: Option<Vec<Mode>>,
    #[serde(default, deserialize_with = "if_understood")]
    pending_permissions: Option<Vec<Permission>>,
}

impl Inspected {
    pub(crate) fn of(agent: &Id, patience: Duration) -> Result<Self, Error> {
        let answer = Answer::to(&["inspect", agent.as_str(), "--json"], patience)?;
        Self::read(agent, &answer)
    }

    pub(super) fn read(agent: &Id, answer: &Answer) -> Result<Self, Error> {
        let inspected: Self = answer.read()?;
        match inspected.id == agent.as_str() {
            true => Ok(inspected),
            false => Err(Error::OtherAgent(inspected.id)),
        }
    }

    pub(crate) fn is_between_turns(&self) -> bool {
        let status = self.status.as_deref();
        self.archived || status.is_some_and(|status| BETWEEN_TURNS.contains(&status))
    }

    pub(crate) fn pending_permissions(self) -> Vec<Permission> {
        self.pending_permissions.unwrap_or_default()
    }

    pub(crate) fn title(&self) -> Option<Title> {
        self.name.clone()
    }

    pub(crate) fn thinking(&self) -> Option<Thinking> {
        let thinking = self.thinking.clone();
        thinking.filter(|level| level.as_ref() != THINKING_IF_UNKNOWN)
    }

    pub(crate) fn settings(self) -> Settings {
        let modes = self.available_modes.unwrap_or_default();
        let is_offered = |mode: &str| modes.iter().any(|offered| offered.id == mode);
        let is_known =
            |mode: &PermissionMode| mode.as_ref() != MODE_IF_UNKNOWN || is_offered(mode.as_ref());
        Settings {
            provider: self.provider,
            model: self.model.filter(|model| model.as_ref() != NO_MODEL),
            permission_mode: self.mode.filter(is_known),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Turn {
    Ended,
    Going,
}

impl Turn {
    pub(crate) fn of(agent: &Id) -> Result<Self, Error> {
        match Inspected::of(agent, PATIENCE) {
            Ok(inspected) if inspected.is_between_turns() => Ok(Self::Ended),
            Ok(_) => Ok(Self::Going),
            Err(error) if error.is_agent_not_found() => Ok(Self::Ended),
            Err(error) => Err(error),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Permission {
    pub(crate) id: String,
    pub(crate) tool: String,
}

#[derive(Debug, Deserialize)]
struct Mode {
    id: String,
}

fn if_understood<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    given: D,
) -> Result<Option<T>, D::Error> {
    Ok(T::deserialize(Value::deserialize(given)?).ok())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_thinking_level_counts_only_if_paseo_knows_one() {
        for (thinking, expected) in [
            (json!("high"), Some("high")),
            (json!("auto"), None),
            (json!(null), None),
            (json!(3), None),
        ] {
            let answer = json!({"Id": "a", "Archived": false, "Thinking": thinking});
            let inspected = serde_json::from_value::<Inspected>(answer).unwrap();
            let found = inspected.thinking().map(String::from);
            assert_eq!(found.as_deref(), expected, "{thinking}");
        }
    }

    #[test]
    fn what_paseo_fills_in_for_unknown_is_left_out() {
        let modes = json!([{"id": "default", "label": "Always Ask"}, {"id": "auto"}]);
        for (inspected, expected) in [
            (
                json!({"Provider": "claude", "Model": "large", "Mode": "auto", "AvailableModes": modes}),
                [Some("claude"), Some("large"), Some("auto")],
            ),
            (
                json!({"Provider": "claude", "Model": "-", "Mode": "default", "AvailableModes": modes}),
                [Some("claude"), None, Some("default")],
            ),
            (
                json!({"Provider": "codex", "Mode": "default", "AvailableModes": [{"id": "auto"}]}),
                [Some("codex"), None, None],
            ),
            (
                json!({"Provider": "pi", "Model": null, "Mode": "default", "AvailableModes": null}),
                [Some("pi"), None, None],
            ),
            (
                json!({"Provider": 1, "Model": ["large"], "Mode": "auto", "AvailableModes": "auto"}),
                [None, None, Some("auto")],
            ),
            (json!({}), [None, None, None]),
        ] {
            let mut answer = inspected.clone();
            answer["Id"] = json!("a");
            answer["Archived"] = json!(false);
            let settings = serde_json::from_value::<Inspected>(answer)
                .unwrap()
                .settings();
            let found = [
                settings.provider.map(String::from),
                settings.model.map(String::from),
                settings.permission_mode.map(String::from),
            ];
            assert_eq!(
                found,
                expected.map(|text| text.map(str::to_owned)),
                "{inspected}"
            );
        }
    }
}
