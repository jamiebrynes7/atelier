use std::fs;
use std::io;
use std::path::Path;

use serde::de::DeserializeOwned;

use crate::domain::settings::Settings;
use crate::domain::text::InvalidLine;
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

pub(crate) fn parse<S: DeserializeOwned>(content: &str) -> Result<S, InvalidLine> {
    toml::from_str(content).map_err(|error| {
        let start = error.span().map_or(0, |span| span.start);
        InvalidLine::at(content, start, error.message())
    })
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
    fn reviews_are_an_unknown_setting() {
        let studio = parse::<Settings>("[[reviews]]\nskill = \"a\"\n").map(drop);
        let content = format!("{VALID}\n[[reviews]]\nskill = \"a\"\n");
        let repository = parse::<repository::Settings>(&content).map(drop);
        for (parsed, line) in [(studio, "line 1, "), (repository, "line 8, ")] {
            let message = parsed.unwrap_err().to_string();
            assert!(
                message.starts_with(line) && message.contains("unknown field `reviews`"),
                "{message}"
            );
        }
    }
}
