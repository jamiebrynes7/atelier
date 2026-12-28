use std::fs;
use std::path::Path;

use crate::storage::error::{AtPath, Error};
use crate::storage::files::FileChange;
use crate::storage::{CONFIG, Storage};

const LAYOUT: [&str; 4] = [
    CONFIG,
    "inbox/.gitkeep",
    "workstreams/.gitkeep",
    "archive/.gitkeep",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Initialised {
    Created,
    AlreadyAStudio,
}

impl Storage {
    pub fn init(directory: &Path) -> Result<(Self, Initialised), Error> {
        fs::create_dir_all(directory).at_path(directory)?;
        let root = directory.canonicalize().at_path(directory)?;
        let storage = Self::at(&root);
        match storage.git.top_level() {
            Err(_) if !root.join(".git").exists() => storage.git.init()?,
            Err(error) => return Err(error.into()),
            Ok(top_level) if top_level != root => {
                return Err(Error::BelowTheTopLevel {
                    directory: root,
                    top_level,
                });
            }
            Ok(_) => {}
        }

        let _change = storage.begin()?;
        let mut missing = Vec::new();
        for path in LAYOUT.map(Path::new) {
            if !root.join(path).try_exists().at_path(path)? {
                missing.push(FileChange::Write {
                    path: path.to_path_buf(),
                    content: Vec::new(),
                });
            }
        }
        if !missing
            .iter()
            .any(|change| change.path() == Path::new(CONFIG))
        {
            return Ok((storage, Initialised::AlreadyAStudio));
        }
        storage.commit_files(&missing, "studio: create the layout")?;
        Ok((storage, Initialised::Created))
    }
}
