use std::time::Duration;

use serde::Deserialize;

use crate::domain::worker::{Model, PermissionMode, Provider};
use crate::paseo::{Answer, Error};

const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Deserialize)]
struct Offered {
    id: Model,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    provider: String,
    #[serde(default)]
    default_mode: Option<String>,
}

pub(crate) fn models(provider: &Provider) -> Result<Vec<Model>, Error> {
    let args = ["provider", "models", &provider.to_string(), "--json"];
    let offered: Vec<Offered> = Answer::to(&args, PATIENCE)?.read()?;
    Ok(offered.into_iter().map(|model| model.id).collect())
}

pub(crate) fn default_mode(provider: &Provider) -> Result<Option<PermissionMode>, Error> {
    let listed: Vec<Listed> = Answer::to(&["provider", "ls", "--json"], PATIENCE)?.read()?;
    Ok(listed
        .into_iter()
        .find(|listed| listed.provider == provider.to_string())
        .and_then(|listed| listed.default_mode?.parse().ok()))
}
