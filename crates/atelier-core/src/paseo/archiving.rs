use serde::de::IgnoredAny;

use crate::domain::agent::Id;
use crate::paseo::{AGENT_ALREADY_ARCHIVED, Answer, Error, PATIENCE};

pub(crate) fn archive(agent: &Id) -> Result<(), Error> {
    match ask("archive", agent) {
        Err(Error::Refused { code, .. }) if code == AGENT_ALREADY_ARCHIVED => Ok(()),
        Err(error) if error.is_agent_not_found() => Ok(()),
        answer => answer,
    }
}

pub(crate) fn stop_and_archive(agent: &Id) -> Result<(), Error> {
    ask("stop", agent)?;
    archive(agent)
}

fn ask(command: &str, agent: &Id) -> Result<(), Error> {
    let answer = Answer::to(&[command, agent.as_str(), "--json"], PATIENCE)?;
    answer.read::<IgnoredAny>().map(drop)
}
