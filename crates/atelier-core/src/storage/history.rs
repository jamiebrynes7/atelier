use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::error::Category;
use thiserror::Error;

use crate::domain::history::Event;
use crate::domain::ticket::{self, Home};
use crate::storage::Storage;
use crate::storage::error::{AtPath, Error};
use crate::storage::ticket::Damaged;

pub(crate) const FILE: &str = "history.jsonl";

#[derive(Debug)]
pub struct Stored {
    pub events: Vec<Event>,
    pub unreadable: Vec<UnreadableLine>,
    pub path: PathBuf,
}

impl Stored {
    pub(crate) fn complete(self) -> Result<Vec<Event>, Error> {
        let Self {
            events,
            unreadable,
            path,
        } = self;
        Lines { events, unreadable }.complete(&path)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Listing {
    pub(crate) histories: Vec<(Home, Vec<Event>)>,
    pub(crate) unreadable: Vec<Error>,
}

impl Storage {
    pub fn history(&self, id: &ticket::Id) -> Result<Stored, Error> {
        self.history_beside(&self.ticket(id)?.path)
    }

    pub(crate) fn history_beside(&self, ticket: &Path) -> Result<Stored, Error> {
        let path = ticket.with_file_name(FILE);
        let Lines { events, unreadable } = Lines::parse(&self.history_content(&path)?);
        Ok(Stored {
            events,
            unreadable,
            path,
        })
    }

    pub(crate) fn histories(&self) -> Result<Listing, Error> {
        let mut listing = Listing::default();
        for ticket in self.ticket_folders()? {
            let path = ticket.path.join(FILE);
            let content = self.history_content(&path);
            match content.and_then(|content| Lines::parse(&content).complete(&path)) {
                Ok(events) => listing.histories.push((ticket.home, events)),
                Err(error) => listing.unreadable.push(error),
            }
        }
        Ok(listing)
    }

    pub(crate) fn history_of_damaged(&self, ticket: &Damaged) -> Result<Vec<Event>, Error> {
        Ok(self.history_beside(&ticket.reason.path)?.events)
    }

    pub(crate) fn history_content(&self, path: &Path) -> Result<Vec<u8>, Error> {
        match fs::read(self.root.join(path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            content => content.at_path(path),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Lines {
    pub(crate) events: Vec<Event>,
    pub(crate) unreadable: Vec<UnreadableLine>,
}

impl Lines {
    pub(crate) fn parse(content: &[u8]) -> Self {
        let mut lines = Self::default();
        for (index, line) in content.split_inclusive(|&byte| byte == b'\n').enumerate() {
            match serde_json::from_slice(line) {
                Ok(event) => lines.events.push(event),
                Err(error) => lines.unreadable.push(UnreadableLine {
                    number: index + 1,
                    reason: error.into(),
                }),
            }
        }
        lines.events.sort_by_key(|event| event.time);
        lines
    }

    pub(crate) fn complete(self, path: &Path) -> Result<Vec<Event>, Error> {
        match self.unreadable.first() {
            Some(&line) => Err(Error::UnreadableHistory {
                path: path.to_path_buf(),
                line,
            }),
            None => Ok(self.events),
        }
    }
}

pub(crate) fn line(event: &Event) -> Result<Vec<u8>, serde_json::Error> {
    let mut line = serde_json::to_vec(event)?;
    line.push(b'\n');
    Ok(line)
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
        let kinds: Vec<_> = Lines::parse(content.as_bytes())
            .events
            .iter()
            .map(|event| event.kind.to_string())
            .collect();
        assert_eq!(kinds, ["created", "a", "b", "c"]);
    }

    #[test]
    fn each_unreadable_line_is_numbered_with_its_reason() {
        let mut content = CREATED_LINE.as_bytes().to_vec();
        content.extend(b"\n<<<<<<<\n{\"kind\":\"created\"}\n\n\xff\n");
        content.extend(CREATED_LINE.as_bytes());
        let history = Lines::parse(&content);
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
        let event = Lines::parse(CREATED_LINE.as_bytes()).events.remove(0);
        assert_eq!(
            line(&event).unwrap(),
            format!("{CREATED_LINE}\n").as_bytes()
        );
    }
}
