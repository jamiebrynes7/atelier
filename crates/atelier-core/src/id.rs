use std::path::Path;

use thiserror::Error;

const ALPHABET: &[u8; 31] = b"23456789abcdefghjkmnpqrstuvwxyz";
const RANDOM_LENGTH: usize = 4;
pub(crate) const SLUG_LENGTH: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{text}` is not a {kind} id, which looks like `{prefix}7k2m`")]
pub struct InvalidId {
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
                crate::id::random($prefix).map(Self)
            }

            pub(crate) fn folder_name(&self, title: &crate::ticket::fields::Title) -> String {
                crate::id::folder_name(&self.0, &title.to_string())
            }

            pub(crate) fn may_name(&self, folder: &std::path::Path) -> bool {
                crate::id::may_name(&self.0, folder)
            }
        }

        impl std::str::FromStr for $name {
            type Err = crate::id::InvalidId;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                if crate::id::is_valid(text) {
                    return Ok(Self(text.to_owned()));
                }
                Err(crate::id::InvalidId {
                    text: text.to_owned(),
                    kind: $kind,
                    prefix: $prefix,
                })
            }
        }

        impl TryFrom<String> for $name {
            type Error = crate::id::InvalidId;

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
