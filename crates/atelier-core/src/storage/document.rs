use std::fs;
use std::io;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use thiserror::Error;

use crate::domain::kind::definition::{NotDefinable, Problem};
use crate::domain::repository::InvalidName;
use crate::domain::text::InvalidLine;
use crate::domain::{id, instructions};
use crate::storage::Storage;
use crate::storage::error::{Error, Unreadable};
use crate::storage::history::UnreadableLine;

const FENCE: &str = "---\n";

#[derive(Debug)]
pub(crate) struct Document<F> {
    pub(crate) fields: F,
    pub(crate) body: String,
}

impl Storage {
    pub(crate) fn read_document<F: DeserializeOwned>(
        &self,
        path: &Path,
    ) -> Result<Option<Result<Document<F>, Unreadable>>, Error> {
        let content = match fs::read(self.root.join(path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            content => content.map_err(Malformed::NotRead),
        };
        Ok(Some(content.and_then(parse).map_err(|reason| Unreadable {
            path: path.to_path_buf(),
            reason,
        })))
    }
}

pub(crate) fn parse<F: DeserializeOwned>(content: Vec<u8>) -> Result<Document<F>, Malformed> {
    let content = String::from_utf8(content).map_err(|_| Malformed::NotUtf8)?;
    let rest = content.strip_prefix(FENCE).ok_or(Malformed::NoFields)?;
    let end = rest
        .match_indices(FENCE)
        .map(|(index, _)| index)
        .find(|&index| index == 0 || rest[..index].ends_with('\n'))
        .ok_or(Malformed::NoFields)?;
    Ok(Document {
        fields: serde_saphyr::from_str(&content[..FENCE.len() + end])
            .map_err(|error| Malformed::Fields(Box::new(error)))?,
        body: rest[end + FENCE.len()..].to_owned(),
    })
}

pub(crate) fn render(
    fields: &impl Serialize,
    body: &str,
) -> Result<String, serde_saphyr::ser::Error> {
    let fields = serde_saphyr::to_string(fields)?;
    let separator = if fields.ends_with('\n') { "" } else { "\n" };
    Ok(format!("{FENCE}{fields}{separator}{FENCE}{body}"))
}

#[derive(Debug, Error)]
pub enum Malformed {
    #[error("it can't be read: {0}")]
    NotRead(io::Error),
    #[error("the file is not UTF-8 text")]
    NotUtf8,
    #[error("the file does not start with a block of fields between `---` lines")]
    NoFields,
    #[error("the fields are invalid: {}", .0.without_snippet())]
    Fields(Box<serde_saphyr::Error>),
    #[error("its folder is not named by an id: {0}")]
    NotNamedById(id::Invalid),
    #[error("its folder is not named by a repository: {0}")]
    RepositoryName(InvalidName),
    #[error(transparent)]
    Setting(InvalidLine),
    #[error(transparent)]
    Instructions(instructions::Invalid),
    #[error("its folder can't define a kind: {0}")]
    KindName(NotDefinable),
    #[error(transparent)]
    Kind(Problem),
    #[error("the record is invalid: {0}")]
    Record(serde_json::Error),
    #[error(transparent)]
    Event(UnreadableLine),
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::domain::kind::BuiltIn;
    use crate::domain::ticket::{CreateArgs, Home, Priority, Ticket};

    fn ticket(title: &str, label: &str, body: &str) -> Ticket {
        let mut ticket = Ticket::draft(
            "t-7k2m".parse().unwrap(),
            "2026-12-28T10:00:00Z".parse().unwrap(),
            CreateArgs {
                title: title.parse().unwrap(),
                kind: BuiltIn::Bug.into(),
                priority: Priority::Normal,
                labels: BTreeSet::from([label.parse().unwrap()]),
                repositories: BTreeSet::from(["1.0".parse().unwrap()]),
                body: body.to_owned(),
            },
        );
        ticket.fields.criteria.add(title.parse().unwrap());
        ticket
    }

    fn parsed(content: &str) -> Result<Ticket, Malformed> {
        let Document { fields, body } = parse(content.to_owned().into_bytes())?;
        Ok(Ticket {
            id: "t-7k2m".parse().unwrap(),
            home: Home::Inbox,
            fields,
            body,
        })
    }

    #[test]
    fn text_that_yaml_could_misread_survives_a_round_trip() {
        let texts = [
            "no",
            "null",
            "~",
            "1e3",
            "0x10",
            "2026-12-28",
            "a: b",
            "a #b",
            "# a",
            "- a",
            "---",
            "...",
            "'",
            "\"",
            "\\n",
            "{a}",
            "[a]",
            "&a",
            "*a",
            "!a",
            "%a",
            "@a",
            "`a`",
            "a:",
            "?",
            "|",
            ">",
            "日本語 🎨",
            "=",
            "<<",
        ];
        for text in texts.into_iter().chain([&*"long words ".repeat(60)]) {
            let ticket = ticket(text, text, "");
            let content = render(&ticket.fields, &ticket.body).unwrap();
            assert_eq!(parsed(&content).unwrap(), ticket, "{content}");
        }
    }

    #[test]
    fn a_body_is_kept_byte_for_byte() {
        for body in [
            "",
            "\n",
            "no newline",
            "\n---\n\n---\nid: x\n",
            "a\r\nb  \n\n",
        ] {
            let ticket = ticket("a", "b", body);
            let content = render(&ticket.fields, &ticket.body).unwrap();
            assert_eq!(parsed(&content).unwrap(), ticket, "{content}");
        }
    }

    #[test]
    fn a_ticket_has_a_kind_only_if_its_field_names_one() {
        let bug = render(&ticket("a", "b", "").fields, "").unwrap();
        let without = bug.replace("kind: bug\n", "");
        assert_ne!(without, bug);
        let with = |kind: &str| bug.replace("kind: bug", &format!("kind: {kind}"));
        for (content, kind) in [
            (&without, None),
            (&with("change"), None),
            (&bug, Some("bug")),
            (&with("security-fix"), Some("security-fix")),
        ] {
            let ticket = parsed(content).unwrap();
            let kind = kind.map(|name| name.parse().unwrap());
            assert_eq!(ticket.fields.kind, kind);
            let saved = render(&ticket.fields, "").unwrap();
            assert_eq!(saved.contains("kind:"), kind.is_some(), "{saved}");
        }
        assert!(matches!(parsed(&with("Bug")), Err(Malformed::Fields(_))));
    }

    #[test]
    fn unknown_fields_are_refused_rather_than_lost() {
        let content = render(&ticket("a", "b", "").fields, "").unwrap();
        let content = content.replace("status:", "colour: red\nstatus:");
        assert!(matches!(parsed(&content), Err(Malformed::Fields(_))));
    }
}
