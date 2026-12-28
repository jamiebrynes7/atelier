use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::domain::{repository, thread, ticket};

const CREATED: &str = "created";
const IMPORTED: &str = "imported";
const STATUS_CHANGED: &str = "status_changed";
const LEASED: &str = "leased";
const RELEASED: &str = "released";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Record", into = "Record")]
pub struct Event {
    pub time: Timestamp,
    pub kind: Kind,
}

impl Event {
    pub(crate) fn status_changed(
        time: Timestamp,
        from: ticket::Status,
        to: ticket::Status,
    ) -> Self {
        Self {
            time,
            kind: Kind::StatusChanged(StatusChange { from, to }),
        }
    }
}

impl TryFrom<Record> for Event {
    type Error = serde_json::Error;

    fn try_from(record: Record) -> Result<Self, Self::Error> {
        Ok(Self {
            time: record.time,
            kind: match record.kind.as_str() {
                CREATED => Kind::Created,
                IMPORTED => Kind::Imported(Import::deserialize(Value::Object(record.details))?),
                STATUS_CHANGED => {
                    Kind::StatusChanged(StatusChange::deserialize(Value::Object(record.details))?)
                }
                LEASED => Kind::Leased(Holder::deserialize(Value::Object(record.details))?),
                RELEASED => Kind::Released(Holder::deserialize(Value::Object(record.details))?),
                _ => Kind::Unknown {
                    name: record.kind,
                    details: record.details,
                },
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Created,
    Imported(Import),
    StatusChanged(StatusChange),
    Leased(Holder),
    Released(Holder),
    Unknown {
        name: String,
        details: Map<String, Value>,
    },
}

impl Display for Kind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Created => CREATED,
            Self::Imported(_) => IMPORTED,
            Self::StatusChanged(_) => STATUS_CHANGED,
            Self::Leased(_) => LEASED,
            Self::Released(_) => RELEASED,
            Self::Unknown { name, .. } => name,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Import {
    pub repository: repository::Name,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct StatusChange {
    pub from: ticket::Status,
    pub to: ticket::Status,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Holder {
    pub thread: thread::Id,
}

#[derive(Serialize, Deserialize)]
struct Record {
    time: Timestamp,
    kind: String,
    #[serde(flatten)]
    details: Map<String, Value>,
}

impl From<Event> for Record {
    fn from(event: Event) -> Self {
        let kind = event.kind.to_string();
        let details = match event.kind {
            Kind::Created => Map::new(),
            Kind::Imported(Import { repository }) => {
                Map::from_iter([("repository".to_owned(), repository.to_string().into())])
            }
            Kind::StatusChanged(StatusChange { from, to }) => Map::from_iter([
                ("from".to_owned(), from.to_string().into()),
                ("to".to_owned(), to.to_string().into()),
            ]),
            Kind::Leased(Holder { thread }) | Kind::Released(Holder { thread }) => {
                Map::from_iter([("thread".to_owned(), thread.to_string().into())])
            }
            Kind::Unknown { details, .. } => details,
        };
        Self {
            time: event.time,
            kind,
            details,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(line: &str) -> Event {
        serde_json::from_str(line).unwrap()
    }

    #[test]
    fn an_unknown_kind_keeps_its_details() {
        let line = r#"{"time":"2026-12-28T10:00:00Z","kind":"teleported","to":{"host":"moon"}}"#;
        assert_eq!(event(line).kind.to_string(), "teleported");
        assert_eq!(serde_json::to_string(&event(line)).unwrap(), line);
    }

    #[test]
    fn a_change_of_status_survives_a_round_trip_and_needs_both_ends() {
        let line = r#"{"time":"2026-12-28T10:00:00Z","kind":"status_changed","from":"draft","to":"ready"}"#;
        assert_eq!(
            event(line).kind,
            Kind::StatusChanged(StatusChange {
                from: ticket::Status::Draft,
                to: ticket::Status::Ready,
            })
        );
        assert_eq!(serde_json::to_string(&event(line)).unwrap(), line);
        let damaged = line.replace(r#","to":"ready""#, "");
        assert!(serde_json::from_str::<Event>(&damaged).is_err());
    }

    #[test]
    fn a_lease_survives_a_round_trip_and_needs_its_thread() {
        let thread = r#","thread":"9a41f4ab-21ec-4eee-b0b1-63dd7261e336""#;
        for kind in [LEASED, RELEASED] {
            let line = format!(r#"{{"time":"2026-12-28T10:00:00Z","kind":"{kind}"{thread}}}"#);
            assert!(!matches!(event(&line).kind, Kind::Unknown { .. }));
            assert_eq!(serde_json::to_string(&event(&line)).unwrap(), line);
            let damaged = line.replace(thread, "");
            assert!(serde_json::from_str::<Event>(&damaged).is_err());
        }
    }
}
