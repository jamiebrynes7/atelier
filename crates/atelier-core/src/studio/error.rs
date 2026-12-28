use std::path::PathBuf;

use thiserror::Error;

use crate::checkout;
use crate::domain::report::Problems;
use crate::domain::repository::Branch;
use crate::domain::run::{self, FailedDispatch};
use crate::domain::worker::{Model, PermissionMode, Provider};
use crate::domain::{agent, criteria, host, repository, ticket, workstream};
use crate::paseo;
use crate::paseo::{chat, plugin};
use crate::storage;
use crate::storage::host::settings_file;
use crate::studio::import;
use crate::studio::slots::Occupant;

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
    #[error(
        "{id} is a draft in the inbox; move it into a workstream or have the user mark it ready"
    )]
    DraftInInbox { id: ticket::Id },
    #[error("{id} is leased by thread {holder}")]
    Leased { id: ticket::Id, holder: agent::Id },
    #[error(
        "{id} is leased by thread {holder}, and Paseo could not say whether that thread is gone: {reason}"
    )]
    LeaseUnclear {
        id: ticket::Id,
        holder: agent::Id,
        reason: paseo::Error,
    },
    #[error("{id} is not leased, so there is nothing to release")]
    NotLeased { id: ticket::Id },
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
    #[error("the host {host} has no checkout root; set `checkout_root` in {}", settings_file(*host).display())]
    NoCheckoutRoot { host: host::Name },
    #[error("{}: {source}", settings_file(*host).display())]
    UnknownHome {
        host: host::Name,
        source: host::UnknownHome,
    },
    #[error("that project is already registered, as {0}")]
    AlreadyRegistered(repository::Name),
    #[error("a run needs the lease on {0}, and this thread does not hold it; claim it first")]
    LeaseNeeded(ticket::Id),
    #[error("a {kind} needs a ticket that is {}, and {id} is {status}", dispatchable(*.kind))]
    NotDispatchable {
        id: ticket::Id,
        status: ticket::Status,
        kind: run::Kind,
    },
    #[error("no provider is set for the workers of {0}")]
    NoProvider(repository::Name),
    #[error("{provider} has no model {model}; it offers {}", list(offered))]
    UnknownModel {
        provider: Provider,
        model: Model,
        offered: Vec<Model>,
    },
    #[error(
        "the permission mode {requested} is not known to be as strict as {configured}, the configured one"
    )]
    LooserMode {
        requested: PermissionMode,
        configured: PermissionMode,
    },
    #[error("no permission mode is set, and paseo did not name the default one of {0}")]
    NoDefaultMode(Provider),
    #[error("a worker asks and reports through Atelier's Paseo plugin, which is not running: {0}")]
    PluginUnavailable(#[from] plugin::Unavailable),
    #[error("the host {host} is at its cap of {cap}; {}", held(occupants))]
    HostFull {
        host: host::Name,
        cap: usize,
        occupants: Vec<Occupant>,
    },
    #[error("{repository} already has a branch {branch}; delete or rename it first")]
    BranchTaken {
        repository: repository::Name,
        branch: Branch,
    },
    #[error("{run} failed: {failure}")]
    DispatchFailed {
        run: run::Id,
        failure: FailedDispatch,
    },
    #[error(
        "{run} failed: {failure}; that could not be recorded either, so the run keeps its slot: {unrecorded}"
    )]
    DispatchFailedUnrecorded {
        run: run::Id,
        failure: FailedDispatch,
        unrecorded: Box<StudioError>,
    },
    #[error("the dispatch of {0} has not finished, so it has no worker")]
    NoWorker(run::Id),
    #[error("{run} ended as {outcome} without a report")]
    EndedWithoutReport { run: run::Id, outcome: run::Outcome },
    #[error("the worker of {0} has not reported")]
    NotReported(run::Id),
    #[error("could not read the chat of the worker of {run}: {reason}")]
    Chat { run: run::Id, reason: chat::Error },
    #[error("the latest report of {run} was not saved, because of:{problems}")]
    InvalidReport { run: run::Id, problems: Problems },
    #[error(transparent)]
    Paseo(#[from] paseo::Error),
    #[error(transparent)]
    Import(#[from] import::Error),
    #[error("could not read the clock: {0}")]
    Clock(#[from] jiff::Error),
}

fn dispatchable(kind: run::Kind) -> String {
    let statuses: Vec<_> = kind.accepts().iter().map(ToString::to_string).collect();
    statuses.join(" or ")
}

fn held(occupants: &[Occupant]) -> String {
    match occupants {
        [] => "it takes no workers".to_owned(),
        occupants => format!("its slots are held by {}", list(occupants)),
    }
}

fn list(ids: &[impl ToString]) -> String {
    ids.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}
