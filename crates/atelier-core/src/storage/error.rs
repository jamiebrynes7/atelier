use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::domain::{repository, run, ticket, workstream};
use crate::git::GitError;
use crate::storage::document::Malformed;
use crate::storage::history::UnreadableLine;

#[derive(Debug, Error)]
pub enum Error {
    #[error("{} is not a studio", .0.display())]
    NotAStudio(PathBuf),
    #[error("{} is not inside a studio", .0.display())]
    OutsideAStudio(PathBuf),
    #[error("{} is inside the git repository {}; a studio must be at its top", directory.display(), top_level.display())]
    BelowTheTopLevel {
        directory: PathBuf,
        top_level: PathBuf,
    },
    #[error("no ticket has the id {0}")]
    UnknownTicket(ticket::Id),
    #[error("several tickets have the id {id}: {}", list(paths))]
    DuplicateTicket { id: ticket::Id, paths: Vec<PathBuf> },
    #[error("no workstream has the id {0}")]
    UnknownWorkstream(workstream::Id),
    #[error("several workstreams have the id {id}: {}", list(paths))]
    DuplicateWorkstream {
        id: workstream::Id,
        paths: Vec<PathBuf>,
    },
    #[error("no repository is registered as {0}")]
    UnknownRepository(repository::Name),
    #[error("no run has the id {0}")]
    UnknownRun(run::Id),
    #[error(transparent)]
    Unreadable(#[from] Unreadable),
    #[error("{}: {line}", path.display())]
    UnreadableHistory { path: PathBuf, line: UnreadableLine },
    #[error("{} already exists", .0.display())]
    AlreadyExists(PathBuf),
    #[error("{} has uncommitted changes; commit or discard them first", .0.display())]
    UncommittedChanges(PathBuf),
    #[error("{} is not the text of a ticket, workstream, spec, outcome, brief, instructions or kind, nor a file of settings", .0.display())]
    NotEditable(PathBuf),
    #[error("{} was not created by atelier; add tickets, workstreams and repositories with its commands", .0.display())]
    NotCreatedHere(PathBuf),
    #[error("{} was not saved by atelier; move it out of the ticket's folder and accept the probe with it from there", .0.display())]
    OutcomeNotSaved(PathBuf),
    #[error("{} has uncommitted changes; move a new outcome out of the ticket's folder, restore what was there, and accept the probe with it from its new place", .0.display())]
    UncommittedOutcome(PathBuf),
    #[error("{} is empty, but other tickets rely on the outcome of the probe", .0.display())]
    EmptyOutcome(PathBuf),
    #[error("{} is the record of a run, which only atelier writes; restore it", .0.display())]
    RunChangedByHand(PathBuf),
    #[error("{}: the field `{field}` was changed by hand; restore it and use a command to change it", path.display())]
    FieldChangedByHand { path: PathBuf, field: String },
    #[error("could not write the fields: {0}")]
    Fields(#[from] serde_saphyr::ser::Error),
    #[error("could not write the settings: {0}")]
    Settings(#[from] toml::ser::Error),
    #[error("could not convert to JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("could not generate an id: {0}")]
    Random(#[from] getrandom::Error),
    #[error("{}: {source}", path.display())]
    File { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Git(#[from] GitError),
    #[error("{cause}; undoing the change also failed: {undo}")]
    UndoFailed { cause: Box<Error>, undo: Box<Error> },
}

impl Error {
    pub(crate) fn into_unreadable(self) -> Result<Unreadable, Self> {
        match self {
            Self::File { path, source } => Ok(Unreadable {
                path,
                reason: Malformed::NotRead(source),
            }),
            Self::Unreadable(unreadable) => Ok(unreadable),
            Self::UnreadableHistory { path, line } => Ok(Unreadable {
                path,
                reason: Malformed::Event(line),
            }),
            error => Err(error),
        }
    }
}

#[derive(Debug, Error)]
#[error("{}: {reason}", path.display())]
pub struct Unreadable {
    pub path: PathBuf,
    pub reason: Malformed,
}

#[derive(Debug)]
pub(crate) struct Readable<T> {
    pub(crate) listing: T,
    pub(crate) hidden: Vec<Unreadable>,
}

impl<T> Readable<T> {
    pub(crate) fn complete(self) -> Result<T, Error> {
        match self.hidden.into_iter().next() {
            Some(hidden) => Err(hidden.into()),
            None => Ok(self.listing),
        }
    }
}

pub(crate) trait AtPath<T> {
    fn at_path(self, path: &Path) -> Result<T, Error>;
}

impl<T> AtPath<T> for io::Result<T> {
    fn at_path(self, path: &Path) -> Result<T, Error> {
        self.map_err(|source| Error::File {
            path: path.to_path_buf(),
            source,
        })
    }
}

fn list(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}
