pub mod merging;
pub mod pull_request;

use std::io;
use std::process::{Command, Output};
use std::time::Duration;

use serde::de::DeserializeOwned;
use thiserror::Error;

use crate::program;

const PROGRAM: &str = "gh";
const PATIENCE: Duration = Duration::from_secs(30);
const NEVER_ASK: (&str, &str) = ("GH_PROMPT_DISABLED", "1");

#[derive(Debug, Error)]
pub enum Error {
    #[error("could not run gh: {0}")]
    Run(io::Error),
    #[error("gh did not answer within {} seconds", .0.as_secs())]
    TimedOut(Duration),
    #[error("gh failed: {0}")]
    Refused(String),
    #[error("gh gave an unexpected answer: {0}")]
    Unexpected(#[from] serde_json::Error),
}

impl From<program::Error> for Error {
    fn from(error: program::Error) -> Self {
        match error {
            program::Error::Run(error) => Self::Run(error),
            program::Error::TimedOut(patience) => Self::TimedOut(patience),
        }
    }
}

fn run(args: &[&str]) -> Result<Vec<u8>, Error> {
    let (name, value) = NEVER_ASK;
    let mut command = Command::new(PROGRAM);
    command.args(args).env(name, value);
    let Output {
        status,
        stdout,
        stderr,
    } = program::run(&mut command, PATIENCE)?;
    if status.success() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&stderr);
    Err(Error::Refused(match stderr.trim() {
        "" => status.to_string(),
        reported => reported.to_owned(),
    }))
}

fn ask<T: DeserializeOwned>(args: &[&str]) -> Result<T, Error> {
    Ok(serde_json::from_slice(&run(args)?)?)
}
