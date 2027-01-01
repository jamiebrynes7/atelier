use std::io;

use atelier_core::domain::agent;
use atelier_core::domain::passage;
use atelier_core::domain::ticket::Status;
use atelier_core::storage::error::Error;
use atelier_core::storage::kind::Unusable;
use atelier_core::studio::error::StudioError;
use thiserror::Error;

use crate::commands::AGENT_ID;

#[derive(Debug, Error)]
pub(crate) enum Failure {
    #[error("{0}{hint}", hint = hint(.0))]
    Studio(#[from] StudioError),
    #[error("could not find the current directory: {0}")]
    CurrentDirectory(io::Error),
    #[error("could not read the body from stdin: {0}")]
    Body(io::Error),
    #[error("could not read the context: {0}")]
    Context(io::Error),
    #[error("the context is what the worker works from: {0}")]
    BlankContext(passage::Blank),
    #[error("could not read the note: {0}")]
    Note(io::Error),
    #[error("the note is what the new thread should know: {0}")]
    BlankNote(passage::Blank),
    #[error("could not read the outcome: {0}")]
    Outcome(io::Error),
    #[error("the outcome is what other tickets build on: {0}")]
    BlankOutcome(passage::Blank),
    #[error("only a Paseo agent can do this, and {AGENT_ID} is not set")]
    OutsidePaseo,
    #[error("{AGENT_ID}: {0}")]
    AgentId(#[from] agent::InvalidId),
    #[error("not every checkout is up to date")]
    NotRefreshed,
    #[error("not every run could be read, so a request may be missing")]
    UnreadableRuns,
    #[error("not every workspace of a closed ticket could be archived")]
    NotCleaned,
    #[error("not everything could be checked or corrected")]
    NotReconciled,
    #[error("could not write the output: {0}")]
    Output(#[from] io::Error),
}

impl Failure {
    pub(crate) fn reader_left(&self) -> bool {
        matches!(self, Self::Output(error) if error.kind() == io::ErrorKind::BrokenPipe)
    }
}

fn hint(error: &StudioError) -> &'static str {
    match error {
        StudioError::Storage(Error::NotAStudio(_)) => "; create one with `atelier studio init`",
        StudioError::Storage(Error::OutsideAStudio(_)) => {
            "; name one with --studio or ATELIER_STUDIO"
        }
        StudioError::NoProviderForThread(_) => {
            "; set `provider` under [worker] in the studio's atelier.toml, and commit it"
        }
        StudioError::NoProvider(_) => {
            "; set `provider` under [worker] in the repository's config.toml or the studio's atelier.toml, and commit it"
        }
        StudioError::UnusableKind(Unusable::Unknown { .. }) => {
            "; `atelier kind list` describes them"
        }
        StudioError::NoKind(_)
        | StudioError::NothingToDeliver { .. }
        | StudioError::TicketOfUnusableKind {
            reason: Unusable::Unknown { .. },
            ..
        } => {
            "; set one with `atelier ticket edit <ticket> --kind <name>`, from those that `atelier kind list` describes"
        }
        StudioError::TicketOfUnusableKind {
            reason: Unusable::Broken { .. },
            ..
        } => {
            "; correct the kind, or set another kind with `atelier ticket edit <ticket> --kind <name>`"
        }
        StudioError::DeliverableChanged { .. } => {
            ", or set another kind with `atelier ticket edit <ticket> --kind <name>`"
        }
        StudioError::OutcomeNeeded(_) => "; name the file that holds it with --outcome",
        StudioError::ClosedByOutcome(_) => {
            "; accept it with `atelier ticket accept <ticket> --outcome <file>`"
        }
        StudioError::NotClosable {
            status: Status::Accepted,
            ..
        } => {
            "; `atelier ticket merge <ticket>` merges the PRs that are left and makes it ready again"
        }
        StudioError::NotClosable {
            status: Status::Draft,
            ..
        } => "; if it will not be done, scrap it with `atelier ticket scrap <ticket>`",
        StudioError::NothingToAccept {
            status: Status::Accepted,
            ..
        } => "; make the ticket ready again with `atelier ticket merge <ticket>`",
        StudioError::NothingToAccept { .. } => {
            "; if its work is finished, close it with `atelier ticket close <ticket>`"
        }
        StudioError::CiKeepsFailing { .. } => "; once they agreed, continue again with --approved",
        StudioError::ApprovalNeeded(_) => "; once they agreed, merge again with --approved",
        _ => "",
    }
}
