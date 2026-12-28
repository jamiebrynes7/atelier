use std::fmt::{self, Display, Formatter};
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ticket::fields::Title;

const ALPHABET: &[u8; 31] = b"23456789abcdefghjkmnpqrstuvwxyz";
const RANDOM_LENGTH: usize = 4;
const SLUG_LENGTH: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TicketId(String);

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{0}` is not a ticket id, which looks like `t-7k2m`")]
pub struct InvalidTicketId(String);

impl TicketId {
    pub(crate) fn random() -> Result<Self, getrandom::Error> {
        let unbiased = u8::MAX - u8::MAX % ALPHABET.len() as u8;
        let mut id = String::from("t-");
        while id.len() < "t-".len() + RANDOM_LENGTH {
            let mut byte = [0];
            getrandom::fill(&mut byte)?;
            if byte[0] < unbiased {
                id.push(ALPHABET[usize::from(byte[0]) % ALPHABET.len()].into());
            }
        }
        Ok(Self(id))
    }

    pub(crate) fn folder_name(&self, title: &Title) -> String {
        let mut name = self.0.clone();
        let title = title.to_string().to_lowercase();
        for word in title
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
        {
            if name.len() + 1 + word.len() > self.0.len() + 1 + SLUG_LENGTH {
                break;
            }
            name.push('-');
            name.push_str(word);
        }
        name
    }

    pub(crate) fn may_name(&self, folder: &Path) -> bool {
        folder
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix(&self.0))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
    }
}

impl FromStr for TicketId {
    type Err = InvalidTicketId;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let is_word = |word: &str| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        };
        if text.contains('-') && text.split('-').all(is_word) {
            return Ok(Self(text.to_owned()));
        }
        Err(InvalidTicketId(text.to_owned()))
    }
}

impl TryFrom<String> for TicketId {
    type Error = InvalidTicketId;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<TicketId> for String {
    fn from(id: TicketId) -> Self {
        id.0
    }
}

impl Display for TicketId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(title: &str) -> String {
        let id: TicketId = "t-7k2m".parse().unwrap();
        id.folder_name(&title.parse().unwrap())
    }

    #[test]
    fn random_ids_parse() {
        for _ in 0..200 {
            let id = TicketId::random().unwrap();
            assert_eq!(id.to_string().parse(), Ok(id));
        }
    }

    #[test]
    fn ids_that_could_escape_a_folder_are_refused() {
        for text in [
            "", "t", "t-", "-t", "t--a", "../t-a", "t-a/b", "T-7K2M", "t-a b",
        ] {
            assert!(text.parse::<TicketId>().is_err(), "{text:?}");
        }
    }

    #[test]
    fn folder_names_use_the_words_of_the_title() {
        assert_eq!(
            folder("Fix the: Board's  JSON!"),
            "t-7k2m-fix-the-board-s-json"
        );
        assert_eq!(folder("日本語"), "t-7k2m");
        assert_eq!(folder(&"a".repeat(SLUG_LENGTH + 1)), "t-7k2m");
        assert!(folder(&"word ".repeat(40)).len() <= "t-7k2m-".len() + SLUG_LENGTH);
    }

    #[test]
    fn an_id_names_only_folders_it_starts_as_a_whole() {
        let id: TicketId = "t-7k2m".parse().unwrap();
        assert!(id.may_name(Path::new("t-7k2m")));
        assert!(id.may_name(Path::new("inbox/t-7k2m-title")));
        assert!(!id.may_name(Path::new("inbox/t-7k2mx-title")));
    }
}
