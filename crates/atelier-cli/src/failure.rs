use std::io;

use atelier_core::domain::thread;
use atelier_core::storage::error::Error;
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
    #[error("only a Paseo agent can hold a lease, and {AGENT_ID} is not set")]
    OutsidePaseo,
    #[error("{AGENT_ID}: {0}")]
    AgentId(#[from] thread::InvalidId),
    #[error("not every checkout is up to date")]
    NotRefreshed,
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
        _ => "",
    }
}
