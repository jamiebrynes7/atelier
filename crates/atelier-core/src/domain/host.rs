use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

const DEFAULT_WORKER_CAP: usize = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Name {
    #[default]
    Local,
}

impl Name {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
        }
    }
}

impl Display for Name {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Settings {
    pub worker_cap: usize,
    pub checkout_root: Option<CheckoutRoot>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            worker_cap: DEFAULT_WORKER_CAP,
            checkout_root: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct CheckoutRoot(String);

impl CheckoutRoot {
    const HOME: &str = "~/";

    pub fn resolve(&self, home: Option<&Path>) -> Result<PathBuf, UnknownHome> {
        match self.0.strip_prefix(Self::HOME) {
            Some(rest) => {
                let home = home.filter(|home| home.is_absolute()).ok_or(UnknownHome)?;
                Ok(home.join(rest.trim_start_matches('/')))
            }
            None => Ok(PathBuf::from(&self.0)),
        }
    }
}

impl TryFrom<String> for CheckoutRoot {
    type Error = InvalidCheckoutRoot;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        match text.starts_with(Self::HOME) || Path::new(&text).is_absolute() {
            true => Ok(Self(text)),
            false => Err(InvalidCheckoutRoot),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a checkout root is an absolute path, or one that starts with `~/`")]
pub struct InvalidCheckoutRoot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the checkout root starts with `~/`, and the home directory is not known")]
pub struct UnknownHome;

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(root: &str, home: Option<&str>) -> Result<PathBuf, UnknownHome> {
        let root = CheckoutRoot::try_from(root.to_owned()).unwrap();
        root.resolve(home.map(Path::new))
    }

    #[test]
    fn a_root_is_absolute_or_in_the_home_directory() {
        let home = Some("/home/me");
        assert_eq!(resolved("/srv/code", home), Ok("/srv/code".into()));
        assert_eq!(resolved("/srv/code", None), Ok("/srv/code".into()));
        assert_eq!(resolved("~/code", home), Ok("/home/me/code".into()));
        assert_eq!(resolved("~//code", home), Ok("/home/me/code".into()));
        for unknown in [None, Some(""), Some("me")] {
            assert_eq!(resolved("~/code", unknown), Err(UnknownHome));
        }
    }

    #[test]
    fn other_roots_are_refused() {
        for text in ["", "code", "./code", "~", "~me/code", "$HOME/code"] {
            let root = CheckoutRoot::try_from(text.to_owned());
            assert_eq!(root, Err(InvalidCheckoutRoot), "{text:?}");
        }
    }
}
