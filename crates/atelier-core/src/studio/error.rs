use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::domain::criteria;
use crate::domain::document;
use crate::domain::history;
use crate::domain::ticket;
use crate::domain::workstream;
use crate::git::GitError;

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
    UnknownTicket(ticket::Id),
    #[error("several tickets have the id {id}: {}", list(paths))]
    DuplicateTicket { id: ticket::Id, paths: Vec<PathBuf> },
    #[error(transparent)]
    Unreadable(#[from] UnreadableDocument),
    #[error("no workstream has the id {0}")]
    UnknownWorkstream(workstream::Id),
    #[error("several workstreams have the id {id}: {}", list(paths))]
    DuplicateWorkstream {
        id: workstream::Id,
        paths: Vec<PathBuf>,
    },
    #[error("{id} is {status}; reopen it first")]
    TicketClosed {
        id: ticket::Id,
        status: ticket::Status,
    },
    #[error("{id} is {status}, so there is nothing to reopen")]
    TicketNotClosed {
        id: ticket::Id,
        status: ticket::Status,
    },
    #[error("only a draft can be marked `ready`, and {id} is {status}")]
    NotADraft {
        id: ticket::Id,
        status: ticket::Status,
    },
    #[error("{id} is {status}; reopen it first")]
    WorkstreamClosed {
        id: workstream::Id,
        status: workstream::Status,
    },
    #[error("{0} is open, so there is nothing to reopen")]
    WorkstreamNotClosed(workstream::Id),
    #[error("{id} still has open tickets: {}", list_ids(tickets))]
    OpenTickets {
        id: workstream::Id,
        tickets: Vec<ticket::Id>,
    },
    #[error("{ticket} cannot wait for {blocker}, which is waiting for {ticket}")]
    CircularBlocker {
        ticket: ticket::Id,
        blocker: ticket::Id,
    },
    #[error("{ticket} cannot wait for itself")]
    OwnBlocker { ticket: ticket::Id },
    #[error(transparent)]
    UnknownCriterion(#[from] criteria::Unknown),
    #[error("{} is missing, so the workstream is unknown", .0.display())]
    NoWorkstreamFile(PathBuf),
    #[error("{} already exists", .0.display())]
    AlreadyExists(PathBuf),
    #[error("{} is not the text of a ticket, a workstream or a spec", .0.display())]
    NotEditable(PathBuf),
    #[error("{} was not created by atelier; add tickets and workstreams with its commands", .0.display())]
    NotCreatedHere(PathBuf),
    #[error("{}: the field `{field}` was changed by hand; restore it and use a command to change it", path.display())]
    FieldChangedByHand { path: PathBuf, field: String },
    #[error("{} has uncommitted changes; commit or discard them first", .0.display())]
    UncommittedChanges(PathBuf),
    #[error("could not write the fields: {0}")]
    Fields(#[from] serde_saphyr::ser::Error),
    #[error("could not convert to JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{}: {line}", path.display())]
    UnreadableHistory {
        path: PathBuf,
        line: history::UnreadableLine,
    },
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
pub struct UnreadableDocument {
    pub path: PathBuf,
    pub reason: document::Malformed,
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

fn list_ids(ids: &[ticket::Id]) -> String {
    ids.iter()
        .map(ticket::Id::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}
