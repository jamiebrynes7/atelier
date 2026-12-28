use std::path::{self, PathBuf};

use atelier_core::domain::repository::{Branch, MergePolicy, Name};
use atelier_core::studio::repositories;
use clap::{Args, Subcommand};

use crate::commands::Context;
use crate::failure::Failure;
use crate::output;

#[derive(Args)]
pub(crate) struct RepositoryArgs {
    #[command(flatten)]
    context: Context,
    #[command(subcommand)]
    command: RepositoryCommand,
}

#[derive(Subcommand)]
enum RepositoryCommand {
    #[command(
        about = "Register the project of a local checkout",
        long_about = "Register the project of a local checkout. To change its settings later, edit its config.toml and run `atelier commit` on it."
    )]
    Add(AddArgs),
    #[command(about = "List the registered repositories")]
    List,
    #[command(about = "Show a repository's settings, with the worker's defaults filled in")]
    Show { name: Name },
    #[command(
        about = "Fast-forward local checkouts to their base branches, all or those named",
        long_about = "Fast-forward local checkouts to their base branches, all or those named. A checkout that has uncommitted changes, is on another branch or has its own commits is left alone, and the command fails with the reason."
    )]
    Refresh { names: Vec<Name> },
}

#[derive(Args)]
struct AddArgs {
    #[arg(help = "The local checkout")]
    directory: PathBuf,
    #[arg(long, help = "Instead of the project's name on GitHub")]
    name: Option<Name>,
    #[arg(
        long,
        value_name = "BRANCH",
        help = "Where work starts from and is merged to, instead of origin's default branch"
    )]
    base: Option<Branch>,
    #[arg(
        long,
        value_name = "POLICY",
        default_value_t,
        help = "What happens to an accepted PR: auto merges it, ask asks the user"
    )]
    merge: MergePolicy,
}

impl RepositoryArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let studio = self.context.open_studio()?;
        let json = self.context.json;
        match self.command {
            RepositoryCommand::Add(args) => {
                let stored = studio.add_repository(repositories::AddArgs {
                    directory: path::absolute(args.directory).map_err(Failure::CurrentDirectory)?,
                    name: args.name,
                    base_branch: args.base,
                    merge_policy: args.merge,
                })?;
                let worker = studio.worker_settings(&stored.repository)?;
                match json {
                    true => output::repository_json(&stored, &worker)?,
                    false => output::line(&format!(
                        "added {} in {}",
                        stored.repository.name,
                        stored.folder.display()
                    ))?,
                }
            }
            RepositoryCommand::List => {
                let listing = studio.repositories()?;
                output::skipped(&listing.unreadable);
                match json {
                    true => output::repositories_json(&listing)?,
                    false => output::repositories_text(&listing)?,
                }
            }
            RepositoryCommand::Show { name } => {
                let stored = studio.repository(&name)?;
                let worker = studio.worker_settings(&stored.repository)?;
                match json {
                    true => output::repository_json(&stored, &worker)?,
                    false => output::repository_text(&stored, &worker)?,
                }
            }
            RepositoryCommand::Refresh { names } => {
                let report = studio.refresh_repositories(&names)?;
                output::skipped(&report.unreadable);
                match json {
                    true => output::refresh_json(&report)?,
                    false => output::refresh_text(&report)?,
                }
                if !report.is_complete() {
                    return Err(Failure::NotRefreshed);
                }
            }
        }
        Ok(())
    }
}
