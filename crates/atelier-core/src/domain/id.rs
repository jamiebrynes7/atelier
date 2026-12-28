use thiserror::Error;

const ALPHABET: &[u8; 31] = b"23456789abcdefghjkmnpqrstuvwxyz";
const RANDOM_LENGTH: usize = 4;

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

            pub fn as_str(&self) -> &str {
                &self.0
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
    use crate::domain::ticket::Id;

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
}
