use std::path::PathBuf;

use thiserror::Error;

use crate::checkout;
use crate::domain::{criteria, repository, ticket, workstream};
use crate::storage;
use crate::studio::import;

#[derive(Debug, Error)]
pub enum StudioError {
    #[error(transparent)]
    Storage(#[from] storage::error::Error),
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
    #[error("{id} still has open tickets: {}", list(tickets))]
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
    #[error("{}: {source}", directory.display())]
    Checkout {
        directory: PathBuf,
        source: checkout::Error,
    },
    #[error("that project is already registered, as {0}")]
    AlreadyRegistered(repository::Name),
    #[error(transparent)]
    RepositoryName(#[from] repository::InvalidName),
    #[error(transparent)]
    Import(#[from] import::Error),
    #[error("could not read the clock: {0}")]
    Clock(#[from] jiff::Error),
}

fn list(ids: &[ticket::Id]) -> String {
    ids.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}
