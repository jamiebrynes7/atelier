use std::path::Path;

use thiserror::Error;

const ALPHABET: &[u8; 31] = b"23456789abcdefghjkmnpqrstuvwxyz";
const RANDOM_LENGTH: usize = 4;
const SLUG_LENGTH: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{text}` is not a {kind} id, which looks like `{prefix}7k2m`")]
pub struct Invalid {
    pub(crate) text: String,
    pub(crate) kind: &'static str,
    pub(crate) prefix: &'static str,
}

pub(crate) fn random(prefix: &str) -> Result<String, getrandom::Error> {
    let unbiased = u8::MAX - u8::MAX % ALPHABET.len() as u8;
    let mut id = String::from(prefix);
    while id.len() < prefix.len() + RANDOM_LENGTH {
        let mut byte = [0];
        getrandom::fill(&mut byte)?;
        if byte[0] < unbiased {
            id.push(ALPHABET[usize::from(byte[0]) % ALPHABET.len()].into());
        }
    }
    Ok(id)
}

pub(crate) fn is_valid(text: &str) -> bool {
    let is_word = |word: &str| {
        !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    };
    text.contains('-') && text.split('-').all(is_word)
}

pub(crate) fn folder_name(id: &str, title: &str) -> String {
    let mut name = id.to_owned();
    for word in title
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        if name.len() + 1 + word.len() > id.len() + 1 + SLUG_LENGTH {
            break;
        }
        name.push('-');
        name.push_str(word);
    }
    name
}

pub(crate) fn may_name(id: &str, folder: &Path) -> bool {
    folder
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix(id))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

macro_rules! id_type {
    ($name:ident, $kind:literal, $prefix:literal) => {
        #[derive(
            Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
        )]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            pub(crate) fn random() -> Result<Self, getrandom::Error> {
                crate::domain::id::random($prefix).map(Self)
            }

            pub(crate) fn folder_name(&self, title: &crate::domain::title::Title) -> String {
                crate::domain::id::folder_name(&self.0, &title.to_string())
            }

            pub(crate) fn may_name(&self, folder: &std::path::Path) -> bool {
                crate::domain::id::may_name(&self.0, folder)
            }
        }

        impl std::str::FromStr for $name {
            type Err = crate::domain::id::Invalid;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                if crate::domain::id::is_valid(text) {
                    return Ok(Self(text.to_owned()));
                }
                Err(crate::domain::id::Invalid {
                    text: text.to_owned(),
                    kind: $kind,
                    prefix: $prefix,
                })
            }
        }

        impl TryFrom<String> for $name {
            type Error = crate::domain::id::Invalid;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                text.parse()
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.pad(&self.0)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ticket::Id;

    fn folder(title: &str) -> String {
        let id: Id = "t-7k2m".parse().unwrap();
        id.folder_name(&title.parse().unwrap())
    }

    #[test]
    fn random_ids_parse() {
        for _ in 0..200 {
            let id = Id::random().unwrap();
            assert_eq!(id.to_string().parse(), Ok(id));
        }
    }

    #[test]
    fn ids_that_could_escape_a_folder_are_refused() {
        for text in [
            "", "t", "t-", "-t", "t--a", "../t-a", "t-a/b", "T-7K2M", "t-a b",
        ] {
            assert!(text.parse::<Id>().is_err(), "{text:?}");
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
        let id: Id = "t-7k2m".parse().unwrap();
        assert!(id.may_name(Path::new("t-7k2m")));
        assert!(id.may_name(Path::new("inbox/t-7k2m-title")));
        assert!(!id.may_name(Path::new("inbox/t-7k2mx-title")));
    }
}
