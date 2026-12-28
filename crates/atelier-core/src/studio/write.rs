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
pub(crate) struct FileChange {
    pub(crate) path: PathBuf,
    pub(crate) content: Vec<u8>,
}

#[derive(Debug)]
struct Undo {
    path: PathBuf,
    previous: Option<Vec<u8>>,
    created_directories: Vec<PathBuf>,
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
            undos.push(self.prepare(&change.path)?);
            self.replace(change)
        });
        let paths: Vec<&Path> = changes.iter().map(|change| change.path.as_path()).collect();
        let committed = written.and_then(|()| Ok(self.git.commit_only(&paths, message)?));
        committed.map_err(|cause| match self.undo(&undos) {
            Ok(()) => cause,
            Err(undo) => StudioError::UndoFailed {
                cause: Box::new(cause),
                undo: Box::new(undo),
            },
        })
    }

    fn prepare(&self, path: &Path) -> Result<Undo, StudioError> {
        let absolute = self.root.join(path);
        let previous = match absolute.try_exists().at_path(path)? {
            true => Some(fs::read(&absolute).at_path(path)?),
            false => None,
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

    fn replace(&self, change: &FileChange) -> Result<(), StudioError> {
        let target = self.root.join(&change.path);
        let draft = target.with_added_extension("tmp");
        if let Some(directory) = target.parent() {
            fs::create_dir_all(directory).at_path(directory)?;
        }
        fs::write(&draft, &change.content)
            .and_then(|()| fs::rename(&draft, &target))
            .inspect_err(|_| {
                fs::remove_file(&draft).ok();
            })
            .at_path(&change.path)
    }

    fn undo(&self, undos: &[Undo]) -> Result<(), StudioError> {
        let mut created = Vec::new();
        for undo in undos.iter().rev() {
            let target = self.root.join(&undo.path);
            match &undo.previous {
                Some(content) => fs::write(&target, content).at_path(&undo.path)?,
                None => {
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
