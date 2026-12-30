use serde::de::IgnoredAny;

use crate::domain::agent::{Id, Name};
use crate::paseo::{Answer, Error, PATIENCE};

pub fn rename(agent: &Id, name: &Name) -> Result<(), Error> {
    update(agent, &["--name", name.as_ref()])
}

pub(crate) fn update(agent: &Id, options: &[&str]) -> Result<(), Error> {
    let command = ["agent", "update", agent.as_str(), "--json"];
    let answer = Answer::to(&[&command, options].concat(), PATIENCE)?;
    answer.read::<IgnoredAny>().map(drop)
}
