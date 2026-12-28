use std::fs;
use std::io;
use std::path::Path;

use serde::de::DeserializeOwned;
use thiserror::Error;

use crate::domain::settings::Settings;
use crate::storage::document::Malformed;
use crate::storage::error::{AtPath, Error, Unreadable};
use crate::storage::{CONFIG, Storage};

impl Storage {
    pub fn settings(&self) -> Result<Settings, Error> {
        let path = Path::new(CONFIG);
        match self.read_settings(path)? {
            Some(settings) => Ok(settings?),
            None => Err(Error::NotAStudio(self.root.clone())),
        }
    }

    pub(crate) fn read_settings<S: DeserializeOwned>(
        &self,
        path: &Path,
    ) -> Result<Option<Result<S, Unreadable>>, Error> {
        let content = match fs::read(self.root.join(path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            content => content.at_path(path)?,
        };
        let parsed = String::from_utf8(content)
            .map_err(|_| Malformed::NotUtf8)
            .and_then(|content| parse(&content).map_err(Malformed::Setting));
        Ok(Some(parsed.map_err(|reason| Unreadable {
            path: path.to_path_buf(),
            reason,
        })))
    }
}

fn parse<S: DeserializeOwned>(content: &str) -> Result<S, InvalidSetting> {
    toml::from_str(content).map_err(|error| {
        let start = error.span().map_or(0, |span| span.start);
        let before = content.get(..start).unwrap_or_default();
        let number = before.matches('\n').count() + 1;
        InvalidSetting {
            number,
            line: content
                .lines()
                .nth(number - 1)
                .unwrap_or_default()
                .trim()
                .to_owned(),
            message: error.message().replace('\n', ", "),
        }
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("line {number}, `{line}`: {message}")]
pub struct InvalidSetting {
    number: usize,
    line: String,
    message: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{host, repository};

    const VALID: &str = r#"remote = "git@github.com:me/site.git"
base_branch = "main"
merge_policy = "ask"

[worker]
model = "large"
"#;

    fn error(content: &str) -> String {
        parse::<repository::Settings>(content)
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn an_invalid_setting_is_named_with_the_reason() {
        parse::<repository::Settings>(VALID).unwrap();
        for (from, to, line, reason) in [
            (
                "\"ask\"",
                "\"watch\"",
                "line 3, `merge_policy",
                "not supported yet",
            ),
            (
                "\"ask\"",
                "\"later\"",
                "line 3, `merge_policy",
                "`auto` or `ask`",
            ),
            ("\"ask\"", "3", "line 3, `merge_policy", "expected a string"),
            ("model", "modle", "line 6, `modle", "unknown field"),
            ("github", "gitlab", "line 1, `remote", "not a GitHub"),
            (
                "base_branch = \"main\"\n",
                "",
                "",
                "missing field `base_branch`",
            ),
            ("base_branch", "path", "line 2, `path", "unknown field"),
            ("\"main\"", "\"main", "line 2, `base_branch", ""),
        ] {
            let message = error(&VALID.replace(from, to));
            assert!(
                message.contains(line) && message.contains(reason),
                "{message}"
            );
            assert_eq!(message.lines().count(), 1, "{message}");
        }
    }

    #[test]
    fn an_invalid_checkout_root_is_named_with_its_line() {
        for (root, reason) in [("\"code\"", "absolute path"), ("3", "expected a string")] {
            let content = format!("worker_cap = 1\ncheckout_root = {root}\n");
            let message = parse::<host::Settings>(&content).unwrap_err().to_string();
            let line = "line 2, `checkout_root";
            assert!(
                message.contains(line) && message.contains(reason),
                "{message}"
            );
        }
    }

    #[test]
    fn an_invalid_review_is_named_with_its_line() {
        for (reviews, line, reason) in [
            (
                "[[reviews]]\nskil = \"a\"",
                "line 2, `skil",
                "unknown field",
            ),
            (
                "[[reviews]]\nskill = \" \"",
                "line 2, `skill",
                "a skill must be",
            ),
            (
                "[[reviews]]",
                "line 1, `[[reviews]]",
                "missing field `skill`",
            ),
            (
                "reviews = [\"a\"]",
                "line 1, `reviews",
                "a table with a `skill`",
            ),
            (
                "[reviews]\nskill = \"a\"",
                "line 1, `[reviews]",
                "`[[reviews]]`",
            ),
            (
                "[[reviews]]\nskill = \"a\"\n\n[[reviews]]\nskill = \" a\"",
                "line 4, `[[reviews]]",
                "`a` is already used",
            ),
        ] {
            let studio = parse::<Settings>(reviews).unwrap_err().to_string();
            assert!(studio.contains(line) && studio.contains(reason), "{studio}");
            assert_eq!(studio.lines().count(), 1, "{studio}");
        }
    }

    #[test]
    fn a_repository_tells_no_reviews_from_reviews_not_set() {
        for reviews in [None, Some("[]"), Some("[{ skill = \"a\" }]")] {
            let line = reviews.map(|reviews| format!("reviews = {reviews}\n"));
            let content = line.unwrap_or_default() + VALID;
            let settings = parse::<repository::Settings>(&content).unwrap();
            let count = settings.reviews.as_ref().map(|it| it.items().len());
            assert_eq!(count, reviews.map(|it| it.matches("skill").count()));
            let written = toml::to_string(&settings).unwrap();
            assert_eq!(parse(&written), Ok(settings), "{written}");
        }
    }
}
