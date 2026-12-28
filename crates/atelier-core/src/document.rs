use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use thiserror::Error;

const FENCE: &str = "---\n";

pub trait Fields: Serialize + DeserializeOwned {
    fn belong_in(&self, folder: &Path) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document<F> {
    pub fields: F,
    pub body: String,
}

#[derive(Debug, Error)]
pub enum MalformedDocument {
    #[error("the file is not UTF-8 text")]
    NotUtf8,
    #[error("the file does not start with a block of fields between `---` lines")]
    NoFields,
    #[error("the fields are invalid: {}", .0.without_snippet())]
    Fields(Box<serde_saphyr::Error>),
    #[error("its id does not match its folder")]
    IdDoesNotMatchFolder,
}

impl<F: Fields> Document<F> {
    pub(crate) fn parse(content: Vec<u8>) -> Result<Self, MalformedDocument> {
        let content = String::from_utf8(content).map_err(|_| MalformedDocument::NotUtf8)?;
        let rest = content
            .strip_prefix(FENCE)
            .ok_or(MalformedDocument::NoFields)?;
        let end = rest
            .match_indices(FENCE)
            .map(|(index, _)| index)
            .find(|&index| index == 0 || rest[..index].ends_with('\n'))
            .ok_or(MalformedDocument::NoFields)?;
        Ok(Self {
            fields: serde_saphyr::from_str(&content[..FENCE.len() + end])
                .map_err(|error| MalformedDocument::Fields(Box::new(error)))?,
            body: rest[end + FENCE.len()..].to_owned(),
        })
    }

    pub(crate) fn render(&self) -> Result<String, serde_saphyr::ser::Error> {
        let fields = serde_saphyr::to_string(&self.fields)?;
        let separator = if fields.ends_with('\n') { "" } else { "\n" };
        Ok(format!("{FENCE}{fields}{separator}{FENCE}{}", self.body))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::ticket::fields::Priority;
    use crate::ticket::{CreateArgs, Ticket};

    fn ticket(title: &str, label: &str, body: &str) -> Ticket {
        let mut ticket = Ticket::draft(
            "t-7k2m".parse().unwrap(),
            "2026-12-28T10:00:00Z".parse().unwrap(),
            CreateArgs {
                title: title.parse().unwrap(),
                priority: Priority::Normal,
                labels: BTreeSet::from([label.parse().unwrap()]),
                repositories: BTreeSet::from(["1.0".parse().unwrap()]),
                body: body.to_owned(),
            },
        );
        ticket.fields.criteria.add(title.parse().unwrap());
        ticket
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
            let content = ticket.render().unwrap();
            assert_eq!(
                Ticket::parse(content.clone().into_bytes()).unwrap(),
                ticket,
                "{content}"
            );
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
            let content = ticket.render().unwrap();
            assert_eq!(
                Ticket::parse(content.clone().into_bytes()).unwrap(),
                ticket,
                "{content}"
            );
        }
    }

    #[test]
    fn unknown_fields_are_refused_rather_than_lost() {
        let content = ticket("a", "b", "").render().unwrap();
        let content = content.replace("status:", "colour: red\nstatus:");
        assert!(matches!(
            Ticket::parse(content.clone().into_bytes()),
            Err(MalformedDocument::Fields(_))
        ));
    }
}
