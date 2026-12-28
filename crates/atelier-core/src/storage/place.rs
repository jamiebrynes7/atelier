use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::domain::title::Title;
use crate::domain::workstream;
use crate::storage::Storage;
use crate::storage::error::{AtPath, Error};

pub(crate) const INBOX: &str = "inbox";
pub(crate) const WORKSTREAMS: &str = "workstreams";
pub(crate) const TICKETS: &str = "tickets";
const ARCHIVE: &str = "archive";
const SLUG_LENGTH: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Home {
    Inbox,
    Workstream(workstream::Id),
    UnreadableWorkstream,
}

impl Home {
    pub fn workstream(&self) -> Option<&workstream::Id> {
        match self {
            Self::Workstream(id) => Some(id),
            Self::Inbox | Self::UnreadableWorkstream => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Open,
    Everywhere,
}

impl Scope {
    fn roots(self) -> &'static [&'static str] {
        match self {
            Self::Open => &[""],
            Self::Everywhere => &["", ARCHIVE],
        }
    }
}

impl Storage {
    pub(crate) fn ticket_folders(&self, scope: Scope) -> Result<Vec<PathBuf>, Error> {
        let mut folders = Vec::new();
        for root in scope.roots().iter().map(Path::new) {
            folders.extend(self.folders_in(&root.join(INBOX))?);
        }
        for workstream in self.workstream_folders(scope)? {
            folders.extend(self.folders_in(&workstream.join(TICKETS))?);
        }
        Ok(folders)
    }

    pub(crate) fn workstream_folders(&self, scope: Scope) -> Result<Vec<PathBuf>, Error> {
        let mut folders = Vec::new();
        for root in scope.roots().iter().map(Path::new) {
            folders.extend(self.folders_in(&root.join(WORKSTREAMS))?);
        }
        Ok(folders)
    }

    fn folders_in(&self, parent: &Path) -> Result<Vec<PathBuf>, Error> {
        let entries = match fs::read_dir(self.root.join(parent)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.at_path(parent)?,
        };
        let mut folders = Vec::new();
        for entry in entries {
            let entry = entry.at_path(parent)?;
            let name = entry.file_name();
            let is_folder = entry.file_type().at_path(parent)?.is_dir();
            if is_folder && !name.to_string_lossy().starts_with('.') {
                folders.push(parent.join(name));
            }
        }
        folders.sort();
        Ok(folders)
    }
}

pub(crate) fn is_archived(path: &Path) -> bool {
    path.starts_with(ARCHIVE)
}

pub(crate) fn unarchived(path: &Path) -> &Path {
    path.strip_prefix(ARCHIVE).unwrap_or(path)
}

pub(crate) fn filed(path: &Path, closed: bool) -> PathBuf {
    match closed {
        true => Path::new(ARCHIVE).join(unarchived(path)),
        false => unarchived(path).to_path_buf(),
    }
}

pub(crate) fn workstream_folder_name(ticket_folder: &Path) -> Option<&OsStr> {
    unarchived(ticket_folder)
        .strip_prefix(WORKSTREAMS)
        .ok()
        .and_then(|rest| rest.iter().next())
}

pub(crate) fn folder_name(id: &str, title: &Title) -> String {
    let mut name = id.to_owned();
    for word in title
        .to_string()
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

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(title: &str) -> String {
        folder_name("t-7k2m", &title.parse().unwrap())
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
        assert!(may_name("t-7k2m", Path::new("t-7k2m")));
        assert!(may_name("t-7k2m", Path::new("inbox/t-7k2m-title")));
        assert!(!may_name("t-7k2m", Path::new("inbox/t-7k2mx-title")));
    }

    #[test]
    fn filing_adds_or_removes_only_the_archive() {
        let open = Path::new("inbox/t-7k2m");
        let archived = Path::new("archive/inbox/t-7k2m");
        for path in [open, archived] {
            assert_eq!(filed(path, true), archived);
            assert_eq!(filed(path, false), open);
        }
    }
}
