use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

use crate::domain::kind::BuiltIn;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Look {
    pub icon: Icon,
    pub color: Color,
}

impl Look {
    fn of(icon: &str, color: Color) -> Self {
        Self {
            icon: Icon(icon.to_owned()),
            color,
        }
    }
}

impl From<BuiltIn> for Look {
    fn from(kind: BuiltIn) -> Self {
        match kind {
            BuiltIn::Feature => Self::of("sparkles", Color::Purple),
            BuiltIn::Bug => Self::of("bug", Color::Orange),
            BuiltIn::Refactor => Self::of("shuffle", Color::Teal),
            BuiltIn::Chore => Self::of("brush", Color::Gray),
            BuiltIn::Probe => Self::of("microscope", Color::Pink),
            BuiltIn::Idea => Self::of("lightbulb", Color::Yellow),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Icon(String);

impl Default for Icon {
    fn default() -> Self {
        Self("tag".to_owned())
    }
}

impl FromStr for Icon {
    type Err = InvalidLook;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let is_character = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
        let is_word = |word: &str| !word.is_empty() && word.chars().all(is_character);
        match text.split('-').all(is_word) {
            true => Ok(Self(text.to_owned())),
            false => Err(InvalidLook::Icon),
        }
    }
}

impl Display for Icon {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Color {
    #[default]
    Gray,
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
}

impl Color {
    const ALL: [Self; 9] = [
        Self::Gray,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Purple,
        Self::Pink,
    ];

    fn as_str(self) -> &'static str {
        match self {
            Self::Gray => "gray",
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Teal => "teal",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
        }
    }
}

impl FromStr for Color {
    type Err = InvalidLook;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut colors = Self::ALL.into_iter();
        colors
            .find(|color| color.as_str() == text)
            .ok_or(InvalidLook::Color)
    }
}

impl Display for Color {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InvalidLook {
    #[error(
        "`icon` is not written like the name of an icon on lucide.dev, such as `flask-conical`"
    )]
    Icon,
    #[error("`color` is not one of {}", Color::ALL.map(Color::as_str).join(", "))]
    Color,
}

#[derive(Debug)]
pub(crate) enum Given<T> {
    Usable(T),
    Invalid,
}

impl<T: FromStr> From<&str> for Given<T> {
    fn from(text: &str) -> Self {
        text.parse().map_or(Self::Invalid, Self::Usable)
    }
}

impl<T: Default> Given<T> {
    pub(crate) fn or_default(self) -> T {
        match self {
            Self::Usable(value) => value,
            Self::Invalid => T::default(),
        }
    }
}

impl<'de, T: FromStr> Deserialize<'de> for Given<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Text(String),
            Other(IgnoredAny),
        }

        Ok(match Written::deserialize(deserializer)? {
            Written::Text(text) => text.as_str().into(),
            Written::Other(_) => Self::Invalid,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_is_written_as_on_lucide_dev() {
        for text in ["rocket", "flask-conical", "arrow-down-0-1", "grid-2x2"] {
            assert_eq!(text.parse::<Icon>().unwrap().to_string(), text);
        }
        for text in ["", "Rocket", "flask_conical", "-a", "a--b", "a b", "🚀"] {
            assert_eq!(text.parse::<Icon>(), Err(InvalidLook::Icon), "{text:?}");
        }
    }

    #[test]
    fn a_color_is_one_of_those_that_have_a_name() {
        for color in Color::ALL {
            assert_eq!(color.to_string().parse(), Ok(color));
            assert_eq!(serde_json::to_value(color).unwrap(), color.as_str());
        }
        for text in ["", "Gray", "grey", "#3b9a57"] {
            assert_eq!(text.parse::<Color>(), Err(InvalidLook::Color), "{text:?}");
        }
    }
}
