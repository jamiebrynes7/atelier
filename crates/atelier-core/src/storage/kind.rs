use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::domain::kind::definition::{DefinableName, Definition, Invalid, Part};
use crate::domain::kind::{BuiltIn, Kind, Name};
use crate::storage::Storage;
use crate::storage::document::Malformed;
use crate::storage::error::{Error, Unreadable};
use crate::storage::place::Folder;
use crate::storage::repository::CONFIG_FILE;
use crate::storage::settings;

pub(crate) const KINDS: &str = "kinds";

#[derive(Debug)]
pub struct Stored {
    pub kind: Kind,
    pub problem_of_look: Option<Unreadable>,
    own_parts: Vec<Part>,
}

impl Stored {
    pub fn origin(&self) -> Origin {
        match (BuiltIn::named(&self.kind.name), &self.own_parts[..]) {
            (Some(_), []) => Origin::BuiltIn,
            (Some(_), _) => Origin::Overridden,
            (None, _) => Origin::Studio,
        }
    }

    pub fn own_files(&self) -> impl Iterator<Item = PathBuf> {
        let parts = self.own_parts.iter();
        parts.map(|&part| self.place_of(part))
    }

    pub(crate) fn own_file(&self, part: Part) -> Option<PathBuf> {
        let is_own = self.own_parts.contains(&part);
        is_own.then(|| self.place_of(part))
    }

    pub(crate) fn place_of(&self, part: Part) -> PathBuf {
        path_of(&self.kind.name, part)
    }
}

impl From<BuiltIn> for Stored {
    fn from(kind: BuiltIn) -> Self {
        Self {
            kind: kind.into(),
            problem_of_look: None,
            own_parts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    BuiltIn,
    Overridden,
    Studio,
}

#[derive(Debug)]
pub struct Kinds {
    pub usable: Vec<Stored>,
    pub broken: Vec<Unreadable>,
}

impl Kinds {
    pub fn take(mut self, name: &Name) -> Result<Stored, Unusable> {
        let folder = folder_of(name);
        let mut broken = self.broken.into_iter();
        if let Some(problem) = broken.find(|broken| broken.path.starts_with(&folder)) {
            return Err(Unusable::Broken {
                name: name.clone(),
                problem: Box::new(problem),
            });
        }
        match self.usable.iter().position(|own| own.kind.name == *name) {
            Some(place) => Ok(self.usable.swap_remove(place)),
            None => Err(Unusable::Unknown {
                name: name.clone(),
                known: self.usable.into_iter().map(|own| own.kind.name).collect(),
            }),
        }
    }

    fn add(&mut self, own: Stored) {
        let mut usable = self.usable.iter_mut();
        match usable.find(|known| known.kind.name == own.kind.name) {
            Some(known) => *known = own,
            None => self.usable.push(own),
        }
    }

    fn add_broken(&mut self, folder: &Path, problem: Unreadable) {
        self.usable
            .retain(|known| folder_of(&known.kind.name) != folder);
        self.broken.push(problem);
    }
}

#[derive(Debug, Error)]
pub enum Unusable {
    #[error(
        "there is no kind `{name}`{}; the kinds are {}",
        undefined(name),
        listed(known)
    )]
    Unknown { name: Name, known: Vec<Name> },
    #[error("the kind `{name}` is broken: {problem}")]
    Broken {
        name: Name,
        problem: Box<Unreadable>,
    },
}

fn undefined(name: &Name) -> String {
    match name.as_str().parse::<DefinableName>() {
        Ok(_) => format!(", and no {}", path_of(name, Part::Config).display()),
        Err(_) => String::new(),
    }
}

fn listed(names: &[Name]) -> String {
    let names: Vec<_> = names.iter().map(Name::as_str).collect();
    names.join(", ")
}

impl Storage {
    pub(crate) fn kinds(&self) -> Result<Kinds, Error> {
        let mut kinds = Kinds {
            usable: BuiltIn::ALL.map(Stored::from).into(),
            broken: Vec::new(),
        };
        for Folder { path: folder, id } in self.folders_in::<DefinableName, _>(Path::new(KINDS))? {
            let files = Part::ALL.map(|part| folder.join(file_of(part)));
            let may_exist = |file: &PathBuf| self.root.join(file).try_exists().unwrap_or(true);
            let Some(file) = files.into_iter().find(may_exist) else {
                continue;
            };
            let own = match id {
                Ok(name) => self.own_kind(&folder, name),
                Err(reason) => Err(Unreadable {
                    path: file,
                    reason: Malformed::KindName(reason),
                }),
            };
            match own {
                Ok(own) => kinds.add(own),
                Err(problem) => kinds.add_broken(&folder, problem),
            }
        }
        Ok(kinds)
    }

    pub(crate) fn check_kind_of(&self, file: &Path) -> Result<(), Unreadable> {
        let folder = file.parent().unwrap_or(file);
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        let name = name.parse().map_err(|reason| Unreadable {
            path: file.to_path_buf(),
            reason: Malformed::KindName(reason),
        })?;
        match self.own_kind(folder, name)?.problem_of_look {
            Some(problem) => Err(problem),
            None => Ok(()),
        }
    }

    fn own_kind(&self, folder: &Path, name: DefinableName) -> Result<Stored, Unreadable> {
        let mut own_parts = Vec::new();
        let mut read = |part| {
            let text = self.text_if_any(&folder.join(file_of(part)))?;
            own_parts.extend(text.is_some().then_some(part));
            Ok(text)
        };
        let config = read(Part::Config)?;
        let definition = Definition {
            config: config
                .as_deref()
                .map(settings::parse)
                .transpose()
                .map_err(|invalid| Unreadable {
                    path: folder.join(file_of(Part::Config)),
                    reason: Malformed::Setting(invalid),
                })?,
            ready: read(Part::Ready)?,
            work: read(Part::Work)?,
        };
        let unusable = |Invalid { part, problem }| Unreadable {
            path: folder.join(file_of(part)),
            reason: Malformed::Kind(problem),
        };
        let problem_of_look = definition.problem_of_look().map(unusable);
        Ok(Stored {
            kind: definition.of(name).map_err(unusable)?,
            own_parts,
            problem_of_look,
        })
    }

    fn text_if_any(&self, path: &Path) -> Result<Option<String>, Unreadable> {
        let text = match fs::read(self.root.join(path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => Err(Malformed::NotRead(error)),
            Ok(content) => String::from_utf8(content).map_err(|_| Malformed::NotUtf8),
        };
        text.map(Some).map_err(|reason| Unreadable {
            path: path.to_path_buf(),
            reason,
        })
    }
}

pub(crate) fn is_part(file: &str) -> bool {
    Part::ALL.into_iter().any(|part| file_of(part) == file)
}

fn file_of(part: Part) -> &'static str {
    match part {
        Part::Config => CONFIG_FILE,
        Part::Ready => "ready.md",
        Part::Work => "work.md",
    }
}

fn folder_of(name: &Name) -> PathBuf {
    Path::new(KINDS).join(name.as_str())
}

fn path_of(name: &Name, part: Part) -> PathBuf {
    folder_of(name).join(file_of(part))
}
