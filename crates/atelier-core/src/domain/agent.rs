use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::domain::text::one_line;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Id(String);

impl Id {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Id {
    type Err = InvalidId;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match Uuid::try_parse(text) {
            Ok(uuid) if uuid.to_string() == text => Ok(Self(text.to_owned())),
            _ => Err(InvalidId(text.to_owned())),
        }
    }
}

impl TryFrom<String> for Id {
    type Error = InvalidId;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Id> for String {
    fn from(id: Id) -> Self {
        id.0
    }
}

impl Display for Id {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{0}` is not the full id of a Paseo agent, a UUID in lower case")]
pub struct InvalidId(String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name(String);

impl Name {
    pub const LONGEST: usize = 40;
}

impl AsRef<str> for Name {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl FromStr for Name {
    type Err = InvalidName;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        one_line(text)
            .filter(|name| name.chars().count() <= Self::LONGEST)
            .map(Self)
            .ok_or(InvalidName)
    }
}

impl Display for Name {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a name is one line of 1 to {} characters", Name::LONGEST)]
pub struct InvalidName;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_full_id_is_accepted() {
        let full = "9a41f4ab-21ec-4eee-b0b1-63dd7261e336";
        assert_eq!(full.parse::<Id>().unwrap().as_str(), full);
        for text in [
            "",
            "9a41f4ab",
            "--json",
            "9a41f4ab-21ec-4eee-b0b1-63dd7261e33",
            "9a41f4ab-21ec-4eee-b0b1-63dd7261e336-",
            "9a41f4ab21ec4eeeb0b163dd7261e336",
            "9A41F4AB-21EC-4EEE-B0B1-63DD7261E336",
            "9a41f4ab-21ec-4eee-b0b1-63dd7261e33g",
            "9A41f4ab-21ec-4eee-b0b1-63dd7261e336",
            "{9a41f4ab-21ec-4eee-b0b1-63dd7261e336}",
            "urn:uuid:9a41f4ab-21ec-4eee-b0b1-63dd7261e336",
        ] {
            assert!(text.parse::<Id>().is_err(), "{text:?}");
        }
    }

    #[test]
    fn any_version_and_variant_is_accepted() {
        for text in [
            "00000000-0000-0000-0000-000000000000",
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
            "9a41f4ab-21ec-0eee-00b1-63dd7261e336",
        ] {
            assert_eq!(text.parse::<Id>().unwrap().as_str(), text);
        }
    }

    #[test]
    fn a_name_is_trimmed_and_its_characters_are_counted() {
        let longest = "é".repeat(Name::LONGEST);
        for (text, name) in [("  Sidebar ", "Sidebar"), (&longest, &longest)] {
            assert_eq!(text.parse::<Name>().unwrap().as_ref(), name);
        }
        let too_long = format!("{longest}é");
        for text in ["", "  ", "two\nlines", "a\ttab", "a\u{2028}b", &too_long] {
            assert_eq!(text.parse::<Name>(), Err(InvalidName), "{text:?}");
        }
    }
}
