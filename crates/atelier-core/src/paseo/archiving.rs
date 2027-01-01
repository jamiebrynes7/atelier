use std::time::Duration;

use serde::de::IgnoredAny;

use crate::domain::agent::Id;
use crate::paseo::{AGENT_ALREADY_ARCHIVED, Answer, Error, PATIENCE};

const PATIENCE_FOR_INTERRUPTING: Duration = Duration::from_secs(30);

pub(crate) fn archive(agent: &Id) -> Result<(), Error> {
    unless_gone(ask(&["archive", agent.as_str()], PATIENCE))
}

pub(crate) fn interrupt_and_archive(agent: &Id) -> Result<(), Error> {
    unless_gone(ask(
        &["archive", agent.as_str(), "--force"],
        PATIENCE_FOR_INTERRUPTING,
    ))
}

fn unless_gone(answer: Result<(), Error>) -> Result<(), Error> {
    match answer {
        Err(Error::Refused { code, .. }) if code == AGENT_ALREADY_ARCHIVED => Ok(()),
        Err(error) if error.is_agent_not_found() => Ok(()),
        answer => answer,
    }
}

pub(crate) fn interrupt(agent: &Id) -> Result<(), Error> {
    unless_gone(stop(agent))
}

pub(crate) fn stop_and_archive(agent: &Id) -> Result<(), Error> {
    stop(agent)?;
    archive(agent)
}

fn stop(agent: &Id) -> Result<(), Error> {
    ask(&["stop", agent.as_str()], PATIENCE_FOR_INTERRUPTING)
}

fn ask(command: &[&str], patience: Duration) -> Result<(), Error> {
    let answer = Answer::to(&[command, &["--json"]].concat(), patience)?;
    answer.read::<IgnoredAny>().map(drop)
}
