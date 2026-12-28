use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

use crate::studio::Studio;
use crate::studio::error::{AtPath, StudioError};

const LOCK: &str = "atelier.lock";

#[derive(Debug)]
pub(crate) struct WriteLock {
    _file: File,
}

#[derive(Debug)]
pub(crate) enum FileChange {
    Write { path: PathBuf, content: Vec<u8> },
    Move { from: PathBuf, to: PathBuf },
}

#[derive(Debug)]
struct Undo {
    path: PathBuf,
    previous: Previous,
    created_directories: Vec<PathBuf>,
}

#[derive(Debug)]
enum Previous {
    Nothing,
    Content(Vec<u8>),
    ElsewhereAt(PathBuf),
}

impl FileChange {
    pub(crate) fn path(&self) -> &Path {
        match self {
            Self::Write { path, .. } => path,
            Self::Move { to, .. } => to,
        }
    }

    fn vacated(&self) -> Option<&Path> {
        match self {
            Self::Write { .. } => None,
            Self::Move { from, .. } => Some(from),
        }
    }
}

impl Studio {
    pub(crate) fn lock(&self) -> Result<WriteLock, StudioError> {
        let path = self.git.common_directory()?.join(LOCK);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .at_path(&path)?;
        file.lock().at_path(&path)?;
        Ok(WriteLock { _file: file })
    }

    pub(crate) fn commit(
        &self,
        _lock: &WriteLock,
        changes: &[FileChange],
        message: &str,
    ) -> Result<(), StudioError> {
        let mut undos = Vec::new();
        let written = changes.iter().try_for_each(|change| {
            undos.push(self.prepare(change)?);
            self.apply(change)
        });
        let mut paths: Vec<&Path> = changes
            .iter()
            .flat_map(|change| change.vacated().into_iter().chain([change.path()]))
            .collect();
        paths.sort();
        paths.dedup();
        let committed = written.and_then(|()| Ok(self.git.commit_only(&paths, message)?));
        committed.map_err(|cause| match self.undo(&undos) {
            Ok(()) => cause,
            Err(undo) => StudioError::UndoFailed {
                cause: Box::new(cause),
                undo: Box::new(undo),
            },
        })?;
        for path in changes.iter().filter_map(FileChange::vacated) {
            self.remove_empty_parents(path);
        }
        Ok(())
    }

    pub(crate) fn commit_as_written(
        &self,
        _lock: &WriteLock,
        paths: &[PathBuf],
        message: &str,
    ) -> Result<(), StudioError> {
        let mut new = Vec::new();
        for path in paths {
            if !self.git.is_tracked(path)? {
                new.push(path.as_path());
            }
        }
        let paths: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        let Err(cause) = self.git.commit_only(&paths, message) else {
            return Ok(());
        };
        if !new.is_empty() {
            self.git.forget(&new)?;
        }
        Err(cause.into())
    }

    fn remove_empty_parents(&self, path: &Path) {
        for directory in path.ancestors().skip(1) {
            let is_top_level = directory.components().count() < 2;
            if is_top_level || fs::remove_dir(self.root.join(directory)).is_err() {
                return;
            }
        }
    }

    fn prepare(&self, change: &FileChange) -> Result<Undo, StudioError> {
        let path = change.path();
        let absolute = self.root.join(path);
        let exists = absolute.try_exists().at_path(path)?;
        let previous = match change {
            FileChange::Move { to, .. } if exists => {
                return Err(StudioError::AlreadyExists(to.clone()));
            }
            FileChange::Move { from, .. } => Previous::ElsewhereAt(from.clone()),
            FileChange::Write { .. } if exists => {
                Previous::Content(fs::read(&absolute).at_path(path)?)
            }
            FileChange::Write { .. } => Previous::Nothing,
        };
        let created_directories = absolute
            .ancestors()
            .skip(1)
            .take_while(|directory| !directory.exists())
            .map(Path::to_path_buf)
            .collect();
        Ok(Undo {
            path: path.to_path_buf(),
            previous,
            created_directories,
        })
    }

    fn apply(&self, change: &FileChange) -> Result<(), StudioError> {
        let target = self.root.join(change.path());
        if let Some(directory) = target.parent() {
            fs::create_dir_all(directory).at_path(directory)?;
        }
        let content = match change {
            FileChange::Move { from, .. } => {
                return fs::rename(self.root.join(from), &target).at_path(from);
            }
            FileChange::Write { content, .. } => content,
        };
        let draft = target.with_added_extension("tmp");
        fs::write(&draft, content)
            .and_then(|()| fs::rename(&draft, &target))
            .inspect_err(|_| {
                fs::remove_file(&draft).ok();
            })
            .at_path(change.path())
    }

    fn undo(&self, undos: &[Undo]) -> Result<(), StudioError> {
        let mut created = Vec::new();
        for undo in undos.iter().rev() {
            let target = self.root.join(&undo.path);
            match &undo.previous {
                Previous::Content(content) => fs::write(&target, content).at_path(&undo.path)?,
                Previous::ElsewhereAt(origin) => {
                    if target.try_exists().at_path(&undo.path)? {
                        fs::rename(&target, self.root.join(origin)).at_path(&undo.path)?;
                    }
                    created.push(undo.path.as_path());
                }
                Previous::Nothing => {
                    if target.try_exists().at_path(&undo.path)? {
                        fs::remove_file(&target).at_path(&undo.path)?;
                    }
                    created.push(undo.path.as_path());
                }
            }
            for directory in &undo.created_directories {
                if directory.exists() {
                    fs::remove_dir(directory).at_path(directory)?;
                }
            }
        }
        if created.is_empty() {
            return Ok(());
        }
        Ok(self.git.forget(&created)?)
    }
}
