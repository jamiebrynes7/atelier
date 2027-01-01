use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::domain::instructions::{Invalid, Name, Template, Values};
use crate::domain::passage::Passage;
use crate::storage::Storage;
use crate::storage::document::Malformed;
use crate::storage::error::{AtPath, Error, Unreadable};

pub(crate) const INSTRUCTIONS: &str = "instructions";
const EXTENSION: &str = ".md";

#[derive(Debug)]
pub struct Text {
    pub name: Name,
    pub origin: Origin,
    pub content: String,
}

impl Text {
    pub fn own_path(&self) -> PathBuf {
        path_of(self.name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    File,
    BuiltIn,
    BuiltInForEmptyFile,
}

#[derive(Debug)]
pub(crate) struct Named {
    name: Name,
    template: Template,
}

impl Named {
    pub(crate) fn fill(&self, values: &Values<'_>) -> Result<Passage, Error> {
        let filled = self.template.fill(values);
        filled.map_err(|reason| invalid(self.name, reason))
    }
}

impl Storage {
    pub(crate) fn instructions(&self, name: Name) -> Result<Text, Error> {
        let (origin, content) = match self.own_instructions(name)? {
            Some(own) if !own.is_empty() => (Origin::File, own),
            Some(_) => (Origin::BuiltInForEmptyFile, name.built_in().to_owned()),
            None => (Origin::BuiltIn, name.built_in().to_owned()),
        };
        Ok(Text {
            name,
            origin,
            content,
        })
    }

    pub(crate) fn template(&self, name: Name) -> Result<Named, Error> {
        let own = self.own_instructions(name)?;
        let source = own.unwrap_or_else(|| name.built_in().to_owned());
        match Template::parse(name.scope(), source) {
            Ok(template) => Ok(Named { name, template }),
            Err(reason) => Err(invalid(name, reason)),
        }
    }

    fn own_instructions(&self, name: Name) -> Result<Option<String>, Error> {
        let path = path_of(name);
        let content = match fs::read(self.root.join(&path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            content => content.at_path(&path)?,
        };
        String::from_utf8(content).map(Some).map_err(|_| {
            Error::Unreadable(Unreadable {
                path,
                reason: Malformed::NotUtf8,
            })
        })
    }
}

pub(crate) fn name_of(file: &str) -> Option<Name> {
    file.strip_suffix(EXTENSION)?.parse().ok()
}

fn path_of(name: Name) -> PathBuf {
    Path::new(INSTRUCTIONS).join(format!("{name}{EXTENSION}"))
}

fn invalid(name: Name, reason: Invalid) -> Error {
    Error::Unreadable(Unreadable {
        path: path_of(name),
        reason: Malformed::Instructions(reason),
    })
}
