pub(crate) mod archiving;
pub mod chat;
pub(crate) mod conversation;
pub(crate) mod inspect;
pub mod labels;
pub(crate) mod listing;
pub mod plugin;
pub mod presence;
pub(crate) mod prompt;
pub(crate) mod provider;
pub mod updating;
pub(crate) mod workspace;

use std::io;
use std::process::{Command, ExitStatus, Output};
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use thiserror::Error;

use crate::program;

const PROGRAM: &str = "paseo";
pub(crate) const PATIENCE: Duration = Duration::from_secs(5);
const CALLER: &str = "PASEO_AGENT_ID";
const AGENT_NOT_FOUND: &str = "AGENT_NOT_FOUND";
const AGENT_ALREADY_ARCHIVED: &str = "AGENT_ALREADY_ARCHIVED";
const IDLE: &str = "idle";
const CLOSED: &str = "closed";
const ERROR: &str = "error";

#[derive(Deserialize)]
struct Refusal {
    error: RefusalReason,
}

#[derive(Deserialize)]
struct RefusalReason {
    code: String,
    #[serde(default)]
    message: String,
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("paseo was not asked")]
    NotAsked,
    #[error("could not run paseo: {0}")]
    Run(io::Error),
    #[error("paseo did not answer within {} seconds", .0.as_secs())]
    TimedOut(Duration),
    #[error("paseo reported {code}: {message}")]
    Refused { code: String, message: String },
    #[error("paseo gave an unexpected answer: {0}")]
    Unexpected(serde_json::Error),
    #[error("paseo failed: {0}")]
    Failed(String),
    #[error("paseo knows the agent, but did not list it")]
    NotListed,
    #[error("paseo answered about another agent, {0}")]
    OtherAgent(String),
}

impl Error {
    pub(crate) fn is_agent_not_found(&self) -> bool {
        matches!(self, Self::Refused { code, .. } if code == AGENT_NOT_FOUND)
    }

    pub(crate) fn may_have_been_carried_out(&self) -> bool {
        match self {
            Self::Refused { .. } | Self::Run(_) | Self::NotAsked => false,
            Self::TimedOut(_)
            | Self::Unexpected(_)
            | Self::Failed(_)
            | Self::NotListed
            | Self::OtherAgent(_) => true,
        }
    }
}

impl From<program::Error> for Error {
    fn from(error: program::Error) -> Self {
        match error {
            program::Error::Run(error) => Self::Run(error),
            program::Error::TimedOut(patience) => Self::TimedOut(patience),
        }
    }
}

#[derive(Debug)]
struct Answer {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Answer {
    fn to(args: &[&str], patience: Duration) -> Result<Self, Error> {
        let mut command = Command::new(PROGRAM);
        command.args(args).env_remove(CALLER);
        let Output {
            status,
            stdout,
            stderr,
        } = program::run(&mut command, patience)?;
        Ok(Self {
            status,
            stdout,
            stderr,
        })
    }

    fn read<T: DeserializeOwned>(&self) -> Result<T, Error> {
        if self.status.success() {
            return serde_json::from_slice(&self.stdout).map_err(Error::Unexpected);
        }
        let progress = self
            .stderr
            .split_inclusive(|&byte| byte == b'\n')
            .take_while(|line| !line.starts_with(b"{"))
            .map(<[u8]>::len)
            .sum();
        let Refusal { error } =
            serde_json::from_slice(&self.stderr[progress..]).map_err(|unexpected| {
                match String::from_utf8_lossy(&self.stderr).lines().next() {
                    Some(line) if progress == self.stderr.len() => Error::Failed(line.to_owned()),
                    Some(_) | None => Error::Unexpected(unexpected),
                }
            })?;
        Err(Error::Refused {
            code: error.code,
            message: error.message,
        })
    }
}
