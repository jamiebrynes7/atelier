use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::criteria;
use crate::domain::run::{Kind, Run};
use crate::paseo::labels::Label;
use crate::paseo::{Answer, Error, PATIENCE};

const ID: &str = "atelier";
const LABEL: &str = "atelier-worker";
const RUNNING: &str = "running";
const DISABLED: &str = "disabled";

#[derive(Debug, Deserialize)]
pub(crate) struct Plugin {
    id: String,
    enabled: bool,
    status: String,
    #[serde(default)]
    error: Option<String>,
}

impl Plugin {
    pub(crate) fn find() -> Result<Option<Self>, Error> {
        let listed: Vec<Self> = Answer::to(&["plugin", "ls", "--json"], PATIENCE)?.read()?;
        Ok(listed.into_iter().find(|plugin| plugin.id == ID))
    }

    pub(crate) fn availability(self) -> Result<(), Unavailable> {
        match (self.enabled, self.status.as_str()) {
            (_, RUNNING) => Ok(()),
            (false, _) => Err(Unavailable::Disabled),
            (true, DISABLED) => Err(Unavailable::PluginsOff),
            (true, _) => Err(Unavailable::NotLoaded(
                self.error.unwrap_or_else(|| "no reason given".to_owned()),
            )),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Unavailable {
    #[error("it is not installed")]
    NotInstalled,
    #[error("it is disabled; `paseo plugin enable {ID}` enables it")]
    Disabled,
    #[error(
        "plugins are turned off in Paseo; `paseo daemon config set pluginsEnabled true` turns them on"
    )]
    PluginsOff,
    #[error("it is not loaded ({0}); `paseo plugin logs {ID}` may say more")]
    NotLoaded(String),
}

#[derive(Debug, Serialize)]
pub(crate) struct WorkerLabel {
    kind: Kind,
    criteria: Vec<criteria::Id>,
}

impl WorkerLabel {
    pub(crate) fn of(run: &Run) -> Self {
        Self {
            kind: run.kind,
            criteria: run.criteria.iter().map(|criterion| criterion.id).collect(),
        }
    }

    pub(crate) fn is_among(labels: &BTreeMap<String, Value>) -> bool {
        labels.contains_key(LABEL)
    }
}

impl From<WorkerLabel> for Label {
    fn from(label: WorkerLabel) -> Self {
        Self::new(LABEL, serde_json::json!(label).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Contract {
        plugin: String,
        label: String,
        workers: Vec<Worker>,
    }

    #[derive(Deserialize)]
    struct Worker {
        value: String,
        kind: Kind,
        criteria: Vec<criteria::Id>,
    }

    #[test]
    fn the_plugin_is_told_what_it_expects() {
        let contract = include_str!("../../../../plugin/contract.json");
        let contract: Contract = serde_json::from_str(contract).unwrap();
        assert_eq!(contract.plugin, ID);
        assert!(!contract.workers.is_empty());
        for Worker {
            value,
            kind,
            criteria,
        } in contract.workers
        {
            let label = Label::from(WorkerLabel { kind, criteria });
            assert_eq!(label.option(), format!("{}={value}", contract.label));
        }
    }
}
