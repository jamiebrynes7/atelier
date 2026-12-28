use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::error::Category;
use serde_json::{Map, Value};
use thiserror::Error;

const CREATED: &str = "created";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Record", into = "Record")]
pub struct Event {
    pub time: Timestamp,
    pub kind: EventKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    Created,
    Unknown {
        name: String,
        details: Map<String, Value>,
    },
}

#[derive(Debug, Default)]
pub struct History {
    pub events: Vec<Event>,
    pub unreadable: Vec<UnreadableLine>,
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
    #[error("the event is not an object with a valid `time` and `kind`")]
    NotAnEvent,
}

#[derive(Serialize, Deserialize)]
struct Record {
    time: Timestamp,
    kind: String,
    #[serde(flatten)]
    details: Map<String, Value>,
}

impl Event {
    pub(crate) fn append_to(&self, content: &mut Vec<u8>) -> Result<(), serde_json::Error> {
        if content.last().is_some_and(|&byte| byte != b'\n') {
            content.push(b'\n');
        }
        serde_json::to_writer(&mut *content, self)?;
        content.push(b'\n');
        Ok(())
    }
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

impl From<Record> for Event {
    fn from(record: Record) -> Self {
        Self {
            time: record.time,
            kind: match record.kind.as_str() {
                CREATED => EventKind::Created,
                _ => EventKind::Unknown {
                    name: record.kind,
                    details: record.details,
                },
            },
        }
    }
}

impl From<Event> for Record {
    fn from(event: Event) -> Self {
        let kind = event.kind.to_string();
        let details = match event.kind {
            EventKind::Created => Map::new(),
            EventKind::Unknown { details, .. } => details,
        };
        Self {
            time: event.time,
            kind,
            details,
        }
    }
}

impl From<serde_json::Error> for MalformedEvent {
    fn from(error: serde_json::Error) -> Self {
        match error.classify() {
            Category::Data => Self::NotAnEvent,
            Category::Syntax | Category::Eof | Category::Io => Self::NotJson,
        }
    }
}

impl Display for EventKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Created => CREATED,
            Self::Unknown { name, .. } => name,
        })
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
    fn appending_starts_a_new_line_even_after_a_missing_line_break() {
        let event = History::parse(CREATED_LINE.as_bytes()).events.remove(0);
        let mut content = Vec::new();
        event.append_to(&mut content).unwrap();
        assert_eq!(content, format!("{CREATED_LINE}\n").as_bytes());
        content.pop();
        event.append_to(&mut content).unwrap();
        assert_eq!(History::parse(&content).events, [event.clone(), event]);
    }
}
