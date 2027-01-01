use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::checkout::Checkout;
use crate::domain::agent;
use crate::domain::repository::{Branch, Commit};
use crate::domain::run::WorkspaceId;
use crate::domain::worker::{Model, PermissionMode, Provider, Thinking};
use crate::paseo::labels::Labels;
use crate::paseo::{Answer, Error};

const PATIENCE: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Workspace {
    #[serde(rename = "workspaceId")]
    pub(crate) id: WorkspaceId,
    #[serde(rename = "cwd")]
    pub(crate) directory: PathBuf,
}

impl Workspace {
    pub(crate) fn create(
        project: &Path,
        branch: &Branch,
        base: &Commit,
        title: &str,
    ) -> Result<Self, Error> {
        let project = project.to_string_lossy();
        let args = [
            "workspace",
            "create",
            "--json",
            "--isolation",
            "worktree",
            "--mode",
            "branch-off",
            "--path",
            &project,
            "--new-branch",
            branch.as_str(),
            "--base",
            base.as_str(),
            "--title",
            title,
        ];
        Answer::to(&args, PATIENCE)?.read()
    }

    pub(crate) fn create_in(directory: &Path, title: &str) -> Result<Self, Error> {
        let directory = directory.to_string_lossy();
        let args = [
            "workspace",
            "create",
            "--json",
            "--no-background",
            "--isolation",
            "local",
            "--path",
            &directory,
            "--title",
            title,
        ];
        Answer::to(&args, PATIENCE)?.read()
    }

    pub(crate) fn all() -> Result<Vec<Self>, Error> {
        let listed = Listed::all()?.into_iter();
        Ok(listed.map(|listed| listed.workspace).collect())
    }

    pub(crate) fn all_titled(title: &str) -> Result<Vec<Self>, Error> {
        Ok(Listed::all()?
            .into_iter()
            .filter(|listed| listed.name == title)
            .map(|listed| listed.workspace)
            .collect())
    }

    pub(crate) fn branch(&self) -> Option<Branch> {
        let worktree = Checkout::containing(&self.directory).ok()?;
        worktree.current_branch().ok()?
    }

    pub(crate) fn start(&self, agent: &NewAgent) -> Result<agent::Id, Error> {
        let NewAgent {
            provider,
            model,
            thinking,
            permission_mode,
            title,
            labels,
            prompt,
        } = agent;
        let (id, provider) = (self.id.to_string(), provider.to_string());
        let model = model.as_ref().map(ToString::to_string);
        let thinking = thinking.as_ref().map(ToString::to_string);
        let mode = permission_mode.as_ref().map(ToString::to_string);
        let labels: Vec<_> = labels.options().collect();
        let mut args = vec!["run", "--no-wait", "--json", "--workspace", &id];
        args.extend(["--provider", &provider, "--title", title]);
        args.extend(labels.iter().flat_map(|label| ["--label", label]));
        for (option, value) in [
            ("--model", &model),
            ("--thinking", &thinking),
            ("--mode", &mode),
        ] {
            if let Some(value) = value {
                args.extend([option, value]);
            }
        }
        args.extend(["--", prompt]);
        let Started { agent_id } = Answer::to(&args, PATIENCE)?.read()?;
        Ok(agent_id)
    }

    pub(crate) fn archive_with_its_agents(&self) -> Result<Option<KeptDirectory>, Error> {
        self.archive(&["--force"])
    }

    pub(crate) fn archive_unless_paseo_objects(&self) -> Result<Option<KeptDirectory>, Error> {
        self.archive(&[])
    }

    fn archive(&self, options: &[&str]) -> Result<Option<KeptDirectory>, Error> {
        let id = self.id.to_string();
        let args = [&["workspace", "archive", &id, "--json"], options].concat();
        let Archived { kept } = Answer::to(&args, PATIENCE)?.read()?;
        Ok(kept)
    }
}

#[derive(Debug)]
pub(crate) struct NewAgent<'a> {
    pub(crate) provider: &'a Provider,
    pub(crate) model: Option<&'a Model>,
    pub(crate) thinking: Option<&'a Thinking>,
    pub(crate) permission_mode: Option<&'a PermissionMode>,
    pub(crate) title: &'a str,
    pub(crate) labels: &'a Labels,
    pub(crate) prompt: &'a str,
}

#[derive(Deserialize)]
struct Archived {
    #[serde(default, rename = "directoryLeftBehind")]
    kept: Option<KeptDirectory>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct KeptDirectory {
    pub(crate) path: PathBuf,
    pub(crate) reason: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Listed {
    pub(crate) name: String,
    #[serde(flatten)]
    pub(crate) workspace: Workspace,
}

impl Listed {
    pub(crate) fn all() -> Result<Vec<Self>, Error> {
        let args = ["workspace", "ls", "--background", "--json"];
        Answer::to(&args, PATIENCE)?.read()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Started {
    agent_id: agent::Id,
}
