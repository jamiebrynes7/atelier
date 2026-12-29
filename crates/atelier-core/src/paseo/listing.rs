use std::collections::BTreeMap;
use std::time::Duration;

use jiff::Timestamp;
use serde::Deserialize;
use serde_json::Value;

use crate::domain::agent::Id;
use crate::paseo::{Answer, CLOSED, ERROR, Error, IDLE};

const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub(crate) struct Listing(BTreeMap<String, Value>);

impl Listing {
    pub(crate) fn of_all_agents() -> Result<Self, Error> {
        Self::read(&Answer::to(&["ls", "-a", "-g", "--json"], PATIENCE)?)
    }

    fn read(answer: &Answer) -> Result<Self, Error> {
        let agents: Vec<Value> = answer.read()?;
        let by_id = agents.into_iter().filter_map(|agent| {
            let id = agent.get("id")?.as_str()?.to_owned();
            Some((id, agent))
        });
        Ok(Self(by_id.collect()))
    }

    pub(crate) fn agent(&self, id: &Id) -> Result<Option<Listed>, Error> {
        let Some(agent) = self.0.get(id.as_str()) else {
            return Ok(None);
        };
        let entry = Entry::deserialize(agent).map_err(Error::Unexpected)?;
        Ok(Some(entry.into()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Listed {
    pub(crate) state: State,
    pub(crate) last_message_at: Option<Timestamp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Working,
    BetweenTurns { since: Timestamp },
    Failed { at: Timestamp },
    Archived { at: Timestamp },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    status: String,
    updated_at: Timestamp,
    last_user_message_at: Option<Timestamp>,
    archived_at: Option<Timestamp>,
}

impl From<Entry> for Listed {
    fn from(entry: Entry) -> Self {
        Self {
            state: match (entry.archived_at, entry.status.as_str()) {
                (Some(at), _) => State::Archived { at },
                (None, ERROR) => State::Failed {
                    at: entry.updated_at,
                },
                (None, IDLE | CLOSED) => State::BetweenTurns {
                    since: entry.updated_at,
                },
                (None, _) => State::Working,
            },
            last_message_at: entry.last_user_message_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    use serde_json::json;

    use super::*;

    const AGENT: &str = "9a41f4ab-21ec-4eee-b0b1-63dd7261e336";
    const UPDATED: &str = "2026-12-28T10:00:00Z";
    const ARCHIVED: &str = "2026-12-28T11:00:00Z";

    fn listed(agents: &Value) -> Result<Option<Listed>, Error> {
        let answer = Answer {
            status: ExitStatus::from_raw(0),
            stdout: agents.to_string().into(),
            stderr: Vec::new(),
        };
        Listing::read(&answer)?.agent(&AGENT.parse().unwrap())
    }

    fn agent(changes: &Value) -> Listed {
        let mut agent = json!({
            "id": AGENT,
            "status": "idle",
            "updatedAt": UPDATED,
            "lastUserMessageAt": null,
            "archivedAt": null,
        });
        let changes = changes.as_object().unwrap().clone();
        agent.as_object_mut().unwrap().extend(changes);
        listed(&json!([agent])).unwrap().unwrap()
    }

    #[test]
    fn the_state_and_its_time_are_those_paseo_gives() {
        let since = UPDATED.parse().unwrap();
        for (changes, expected) in [
            (json!({}), State::BetweenTurns { since }),
            (json!({"status": "closed"}), State::BetweenTurns { since }),
            (json!({"status": "running"}), State::Working),
            (json!({"status": "new to us"}), State::Working),
            (json!({"status": "error"}), State::Failed { at: since }),
            (
                json!({"status": "error", "archivedAt": ARCHIVED}),
                State::Archived {
                    at: ARCHIVED.parse().unwrap(),
                },
            ),
        ] {
            assert_eq!(agent(&changes).state, expected, "{changes}");
        }
    }

    #[test]
    fn an_agent_that_is_not_understood_hides_no_other() {
        let other = json!({"id": "other", "status": 7});
        assert_eq!(listed(&json!([other])).unwrap(), None);
        assert!(listed(&json!([{"id": AGENT, "status": 7}])).is_err());
        assert!(listed(&json!({})).is_err());
    }
}
