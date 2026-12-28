use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::document::{Document, Fields, MalformedDocument};
use crate::studio::error::{AtPath, StudioError, UnreadableDocument};
use crate::studio::{ARCHIVE, INBOX, Studio, WORKSTREAMS};

pub(crate) const TICKETS: &str = "tickets";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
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

pub(crate) fn is_archived(path: &Path) -> bool {
    path.starts_with(ARCHIVE)
}

pub(crate) fn archived(path: &Path) -> PathBuf {
    Path::new(ARCHIVE).join(restored(path))
}

pub(crate) fn restored(path: &Path) -> &Path {
    path.strip_prefix(ARCHIVE).unwrap_or(path)
}

pub(crate) fn workstream_folder_name(ticket_folder: &Path) -> Option<&OsStr> {
    restored(ticket_folder)
        .strip_prefix(WORKSTREAMS)
        .ok()
        .and_then(|rest| rest.iter().next())
}

impl Studio {
    pub(crate) fn ticket_folders(&self, scope: Scope) -> Result<Vec<PathBuf>, StudioError> {
        let mut folders = Vec::new();
        for root in scope.roots().iter().map(Path::new) {
            folders.extend(self.folders_in(&root.join(INBOX))?);
        }
        for workstream in self.workstream_folders(scope)? {
            folders.extend(self.folders_in(&workstream.join(TICKETS))?);
        }
        Ok(folders)
    }

    pub(crate) fn workstream_folders(&self, scope: Scope) -> Result<Vec<PathBuf>, StudioError> {
        let mut folders = Vec::new();
        for root in scope.roots().iter().map(Path::new) {
            folders.extend(self.folders_in(&root.join(WORKSTREAMS))?);
        }
        Ok(folders)
    }

    fn folders_in(&self, parent: &Path) -> Result<Vec<PathBuf>, StudioError> {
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

    pub(crate) fn read_document<F: Fields>(
        &self,
        folder: &Path,
        file: &str,
    ) -> Result<Option<Result<Document<F>, UnreadableDocument>>, StudioError> {
        let path = folder.join(file);
        let content = match fs::read(self.root.join(&path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            content => content.at_path(&path)?,
        };
        let parsed = Document::<F>::parse(content).and_then(|document| {
            match document.fields.belong_in(folder) {
                true => Ok(document),
                false => Err(MalformedDocument::IdDoesNotMatchFolder),
            }
        });
        Ok(Some(
            parsed.map_err(|reason| UnreadableDocument { path, reason }),
        ))
    }
}
