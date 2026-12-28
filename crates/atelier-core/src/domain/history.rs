use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::error::Category;
use serde_json::{Map, Value};
use thiserror::Error;

use crate::domain::ticket;

const CREATED: &str = "created";
const STATUS_CHANGED: &str = "status_changed";

#[derive(Debug, Default)]
pub struct History {
    pub events: Vec<Event>,
    pub unreadable: Vec<UnreadableLine>,
}

impl History {
    pub(crate) fn parse(content: &[u8]) -> Self {
        let mut history = Self::default();
        for (index, line) in content.split_inclusive(|&byte| byte == b'\n').enumerate() {
            match serde_json::from_slice(line) {
                Ok(event) => history.events.push(event),
                Err(error) => history.unreadable.push(UnreadableLine {
                    number: index + 1,
                    reason: error.into(),
                }),
            }
        }
        history.events.sort_by_key(|event| event.time);
        history
    }
}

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

    pub(crate) fn to_line(&self) -> Result<Vec<u8>, serde_json::Error> {
        let mut line = serde_json::to_vec(self)?;
        line.push(b'\n');
        Ok(line)
    }
}

impl TryFrom<Record> for Event {
    type Error = serde_json::Error;

    fn try_from(record: Record) -> Result<Self, Self::Error> {
        Ok(Self {
            time: record.time,
            kind: match record.kind.as_str() {
                CREATED => Kind::Created,
                STATUS_CHANGED => {
                    Kind::StatusChanged(StatusChange::deserialize(Value::Object(record.details))?)
                }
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
    StatusChanged(StatusChange),
    Unknown {
        name: String,
        details: Map<String, Value>,
    },
}

impl Display for Kind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Created => CREATED,
            Self::StatusChanged(_) => STATUS_CHANGED,
            Self::Unknown { name, .. } => name,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct StatusChange {
    pub from: ticket::Status,
    pub to: ticket::Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("line {number}: {reason}")]
pub struct UnreadableLine {
    pub number: usize,
    pub reason: MalformedEvent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MalformedEvent {
    #[error("the event is not valid JSON")]
    NotJson,
    #[error("a field of the event is missing or invalid")]
    NotAnEvent,
}

impl From<serde_json::Error> for MalformedEvent {
    fn from(error: serde_json::Error) -> Self {
        match error.classify() {
            Category::Data => Self::NotAnEvent,
            Category::Syntax | Category::Eof | Category::Io => Self::NotJson,
        }
    }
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
            Kind::StatusChanged(StatusChange { from, to }) => Map::from_iter([
                ("from".to_owned(), from.to_string().into()),
                ("to".to_owned(), to.to_string().into()),
            ]),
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

    const CREATED_LINE: &str = r#"{"time":"2026-12-28T10:00:00Z","kind":"created"}"#;

    #[test]
    fn events_are_sorted_by_time_and_keep_file_order_when_equal() {
        let line = |minute: u8, kind: &str| {
            format!(r#"{{"time":"2026-12-28T10:0{minute}:00Z","kind":"{kind}"}}"#) + "\n"
        };
        let content = [line(2, "c"), line(1, "a"), line(1, "b"), line(0, "created")].concat();
        let kinds: Vec<_> = History::parse(content.as_bytes())
            .events
            .iter()
            .map(|event| event.kind.to_string())
            .collect();
        assert_eq!(kinds, ["created", "a", "b", "c"]);
    }

    #[test]
    fn an_unknown_kind_keeps_its_details() {
        let line = r#"{"time":"2026-12-28T10:00:00Z","kind":"teleported","to":{"host":"moon"}}"#;
        let history = History::parse(line.as_bytes());
        assert_eq!(history.events[0].kind.to_string(), "teleported");
        assert_eq!(serde_json::to_string(&history.events[0]).unwrap(), line);
    }

    #[test]
    fn a_change_of_status_survives_a_round_trip_and_needs_both_ends() {
        let line = r#"{"time":"2026-12-28T10:00:00Z","kind":"status_changed","from":"draft","to":"ready"}"#;
        let history = History::parse(line.as_bytes());
        assert_eq!(
            history.events[0].kind,
            Kind::StatusChanged(StatusChange {
                from: ticket::Status::Draft,
                to: ticket::Status::Ready,
            })
        );
        assert_eq!(serde_json::to_string(&history.events[0]).unwrap(), line);

        let damaged = line.replace(r#","to":"ready""#, "");
        let history = History::parse(damaged.as_bytes());
        assert_eq!(history.unreadable[0].reason, MalformedEvent::NotAnEvent);
    }

    #[test]
    fn each_unreadable_line_is_numbered_with_its_reason() {
        let mut content = CREATED_LINE.as_bytes().to_vec();
        content.extend(b"\n<<<<<<<\n{\"kind\":\"created\"}\n\n\xff\n");
        content.extend(CREATED_LINE.as_bytes());
        let history = History::parse(&content);
        assert_eq!(history.events.len(), 2);
        let unreadable: Vec<_> = history
            .unreadable
            .iter()
            .map(|line| (line.number, line.reason))
            .collect();
        assert_eq!(
            unreadable,
            [
                (2, MalformedEvent::NotJson),
                (3, MalformedEvent::NotAnEvent),
                (4, MalformedEvent::NotJson),
                (5, MalformedEvent::NotJson),
            ]
        );
    }

    #[test]
    fn an_event_is_written_as_one_line() {
        let event = History::parse(CREATED_LINE.as_bytes()).events.remove(0);
        let line = event.to_line().unwrap();
        assert_eq!(line, format!("{CREATED_LINE}\n").as_bytes());
    }
}
