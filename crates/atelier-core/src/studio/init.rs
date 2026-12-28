use std::fs;
use std::path::Path;

use crate::studio::error::{AtPath, StudioError};
use crate::studio::write::FileChange;
use crate::studio::{CONFIG, Initialised, Studio};

const LAYOUT: [&str; 4] = [
    CONFIG,
    "inbox/.gitkeep",
    "workstreams/.gitkeep",
    "archive/.gitkeep",
];

impl Studio {
    pub fn init(directory: &Path) -> Result<(Self, Initialised), StudioError> {
        fs::create_dir_all(directory).at_path(directory)?;
        let root = directory.canonicalize().at_path(directory)?;
        let studio = Self::at(&root);
        match studio.git.top_level() {
            Err(_) if !root.join(".git").exists() => studio.git.init()?,
            Err(error) => return Err(error.into()),
            Ok(top_level) if top_level != root => {
                return Err(StudioError::BelowTheTopLevel {
                    directory: root,
                    top_level,
                });
            }
            Ok(_) => {}
        }

        let lock = studio.lock()?;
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
            return Ok((studio, Initialised::AlreadyAStudio));
        }
        studio.commit(&lock, &missing, "studio: create the layout")?;
        Ok((studio, Initialised::Created))
    }
}
