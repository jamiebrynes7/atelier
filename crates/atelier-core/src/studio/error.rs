use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::git::GitError;
use crate::ticket::file::MalformedTicket;
use crate::ticket::history::UnreadableLine;
use crate::ticket::id::TicketId;

#[derive(Debug, Error)]
pub enum StudioError {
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
    UnknownTicket(TicketId),
    #[error("several tickets have the id {id}: {}", list(paths))]
    DuplicateTicket { id: TicketId, paths: Vec<PathBuf> },
    #[error(transparent)]
    Unreadable(#[from] UnreadableTicket),
    #[error("{} has uncommitted changes; commit or discard them first", .0.display())]
    UncommittedChanges(PathBuf),
    #[error("could not write the ticket's fields: {0}")]
    Fields(#[from] serde_saphyr::ser::Error),
    #[error("could not write the ticket's event: {0}")]
    Event(#[from] serde_json::Error),
    #[error("{}: {line}", path.display())]
    UnreadableHistory { path: PathBuf, line: UnreadableLine },
    #[error("could not generate an id: {0}")]
    Random(#[from] getrandom::Error),
    #[error("could not read the clock: {0}")]
    Clock(#[from] jiff::Error),
    #[error("{}: {source}", path.display())]
    File { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Git(#[from] GitError),
    #[error("{cause}; undoing the change also failed: {undo}")]
    UndoFailed {
        cause: Box<StudioError>,
        undo: Box<StudioError>,
    },
}

#[derive(Debug, Error)]
#[error("{}: {reason}", path.display())]
pub struct UnreadableTicket {
    pub path: PathBuf,
    pub reason: MalformedTicket,
}

pub(crate) trait AtPath<T> {
    fn at_path(self, path: &Path) -> Result<T, StudioError>;
}

impl<T> AtPath<T> for io::Result<T> {
    fn at_path(self, path: &Path) -> Result<T, StudioError> {
        self.map_err(|source| StudioError::File {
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
