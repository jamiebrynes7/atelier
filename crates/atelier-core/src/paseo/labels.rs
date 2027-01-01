use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};
use std::path::PathBuf;

use serde_json::Value;
use thiserror::Error;

use crate::domain::{agent, repository, run, workstream};
use crate::paseo;
use crate::paseo::updating::update;

const STUDIO: &str = "atelier.studio";
const WORKSTREAM: &str = "atelier.workstream";
const THREAD: &str = "atelier.thread";
const TICKET: &str = "atelier.ticket";
const RUN: &str = "atelier.run";
const REPOSITORY: &str = "atelier.repository";

#[derive(Debug)]
pub(crate) struct Labels(Vec<Label>);

impl Labels {
    pub(crate) fn of_thread(studio: &StudioDirectory, workstream: Option<&workstream::Id>) -> Self {
        let studio = Label::new(STUDIO, studio.0.clone());
        let workstream = workstream.map(|id| Label::new(WORKSTREAM, id.to_string()));
        Self([studio].into_iter().chain(workstream).collect())
    }

    pub(crate) fn naming(thread: &agent::Id) -> Self {
        Self(vec![Label::new(THREAD, thread.to_string())])
    }

    pub(crate) fn of_worker(
        tools: Label,
        studio: &StudioDirectory,
        workstream: Option<&workstream::Id>,
        thread: &agent::Id,
        id: &run::Id,
        repository: &repository::Name,
    ) -> Self {
        let mut labels = vec![tools];
        labels.extend(Self::of_thread(studio, workstream).0);
        labels.extend([
            Label::new(THREAD, thread.to_string()),
            Label::new(TICKET, id.ticket.to_string()),
            Label::of_run(id),
            Label::new(REPOSITORY, repository.to_string()),
        ]);
        Self(labels)
    }

    pub(crate) fn options(&self) -> impl Iterator<Item = String> {
        self.0.iter().map(Label::option)
    }

    pub(crate) fn set_on(self, agent: &agent::Id) -> Result<(), Error> {
        let (settable, mut others): (Vec<_>, Vec<_>) =
            self.0.into_iter().partition(Label::survives_an_update);
        let options: Vec<_> = settable.iter().map(Label::option).collect();
        let args: Vec<_> = options
            .iter()
            .flat_map(|option| ["--label", option])
            .collect();
        if !args.is_empty() {
            update(agent, &args)?;
        }
        match others.pop() {
            Some(Label { name, value }) => Err(Error::Unsettable { name, value }),
            None => Ok(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioDirectory(String);

impl StudioDirectory {
    pub(crate) fn among(labels: &BTreeMap<String, Value>) -> Option<Self> {
        let directory = labels.get(STUDIO)?.as_str()?;
        Some(Self(directory.to_owned()))
    }
}

impl Display for StudioDirectory {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl TryFrom<PathBuf> for StudioDirectory {
    type Error = Error;

    fn try_from(path: PathBuf) -> Result<Self, Self::Error> {
        let text = path.into_os_string().into_string();
        text.map(Self).map_err(|path| Error::NotText(path.into()))
    }
}

#[derive(Debug)]
pub(crate) struct Label {
    name: &'static str,
    value: String,
}

impl Label {
    pub(crate) fn new(name: &'static str, value: String) -> Self {
        Self { name, value }
    }

    pub(crate) fn of_run(id: &run::Id) -> Self {
        Self::new(RUN, id.to_string())
    }

    pub(crate) fn option(&self) -> String {
        format!("{}={}", self.name, self.value)
    }

    fn survives_an_update(&self) -> bool {
        !self.value.contains(',') && self.value.trim() == self.value
    }
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("{} is not valid UTF-8, so it can't be a label", .0.display())]
    NotText(PathBuf),
    #[error(transparent)]
    Paseo(#[from] paseo::Error),
    #[error(
        "paseo splits labels at commas and trims them, so it can't set `{name}` to `{value}` on a running agent"
    )]
    Unsettable { name: &'static str, value: String },
}

impl Error {
    pub(crate) fn is_agent_not_found(&self) -> bool {
        matches!(self, Self::Paseo(error) if error.is_agent_not_found())
    }

    pub(crate) fn is_lasting(&self) -> bool {
        match self {
            Self::NotText(_) | Self::Unsettable { .. } => true,
            Self::Paseo(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Contract {
        labels: BTreeMap<String, String>,
    }

    #[test]
    fn the_plugin_reads_the_labels_of_a_worker() {
        let contract = include_str!("../../../../plugin/contract.json");
        let Contract { labels } = serde_json::from_str(contract).unwrap();
        let tools = Label::new("tools", String::new());
        let set = Labels::of_worker(
            tools,
            &StudioDirectory(labels[STUDIO].clone()),
            Some(&labels[WORKSTREAM].parse().unwrap()),
            &labels[THREAD].parse().unwrap(),
            &labels[RUN].parse().unwrap(),
            &labels[REPOSITORY].parse().unwrap(),
        );
        let set = set.0.into_iter().skip(1);
        let set: BTreeMap<_, _> = set
            .map(|label| (label.name.to_owned(), label.value))
            .collect();
        assert_eq!(set, labels);
    }
}
