use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("{0} must be one line of text")]
pub struct Invalid(pub(crate) &'static str);

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("line {number}, `{line}`: {message}")]
pub struct InvalidLine {
    number: usize,
    line: String,
    message: String,
}

impl InvalidLine {
    pub(crate) fn new(content: &str, number: usize, message: impl AsRef<str>) -> Self {
        let line = content.lines().nth(number.saturating_sub(1));
        Self {
            number,
            line: line.unwrap_or_default().trim().to_owned(),
            message: message.as_ref().replace('\n', ", "),
        }
    }

    pub(crate) fn at(content: &str, place: usize, message: impl AsRef<str>) -> Self {
        let before = content.get(..place).unwrap_or_default();
        Self::new(content, before.matches('\n').count() + 1, message)
    }
}

pub(crate) fn one_line(text: &str) -> Option<String> {
    let text = text.trim();
    let breaks_line = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    (!text.is_empty() && !text.contains(breaks_line)).then(|| text.to_owned())
}

macro_rules! text_type {
    ($name:ident, $what:literal) => {
        #[derive(
            Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
        )]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl std::str::FromStr for $name {
            type Err = crate::domain::text::Invalid;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                crate::domain::text::one_line(text)
                    .map(Self)
                    .ok_or(crate::domain::text::Invalid($what))
            }
        }

        impl TryFrom<String> for $name {
            type Error = crate::domain::text::Invalid;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                text.parse()
            }
        }

        impl From<$name> for String {
            fn from(text: $name) -> Self {
                text.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.pad(&self.0)
            }
        }
    };
}
