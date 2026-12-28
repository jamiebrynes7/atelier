use std::path::{self, PathBuf};

use atelier_core::domain::repository::{Branch, MergeMethod, MergePolicy, Name};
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
        long_about = "Register the project of a local checkout, which must be at <checkout_root>/github.com/<owner>/<name>. The root is set in the studio's hosts/local/config.toml. To change its settings later, edit its config.toml and run `atelier commit` on it."
    )]
    Add(AddArgs),
    #[command(about = "List the registered repositories")]
    List,
    #[command(about = "Show a repository's settings, with the studio's defaults filled in")]
    Show { name: Name },
    #[command(
        about = "Import the beans of a repository's checkout",
        long_about = "Import the beans of a repository's checkout as workstreams and tickets, which keep their ids. The checkout is only read. Importing again adds only new beans. Once it worked, delete .beans/ in the project, so that it has one tracker."
    )]
    Import {
        name: Name,
        #[arg(long, help = "Print the summary without importing anything")]
        preview: bool,
    },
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
    #[arg(
        long,
        value_name = "METHOD",
        default_value_t,
        help = "How GitHub merges a PR: squash, rebase or merge, which makes a merge commit"
    )]
    merge_method: MergeMethod,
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
                    merge_method: args.merge_method,
                })?;
                let worker = studio.worker_settings(&stored.repository)?;
                let root = studio.checkout_root()?;
                let place = root.map(|root| root.place_of(&stored.repository.settings.remote));
                match json {
                    true => output::repository_json(&stored, place.as_deref(), &worker)?,
                    false => output::line(&format!(
                        "added {} in {}",
                        stored.repository.name,
                        stored.folder.display()
                    ))?,
                }
            }
            RepositoryCommand::List => {
                let listing = studio.repositories()?;
                let root = studio.checkout_root()?;
                output::skipped(&listing.unreadable);
                match json {
                    true => output::repositories_json(&listing, root.as_ref())?,
                    false => output::repositories_text(&listing, root.as_ref())?,
                }
            }
            RepositoryCommand::Show { name } => {
                let stored = studio.repository(&name)?;
                let worker = studio.worker_settings(&stored.repository)?;
                let root = studio.checkout_root()?;
                let place = root.map(|root| root.place_of(&stored.repository.settings.remote));
                match json {
                    true => output::repository_json(&stored, place.as_deref(), &worker)?,
                    false => output::repository_text(&stored, place.as_deref(), &worker)?,
                }
            }
            RepositoryCommand::Import { name, preview } => {
                let summary = match preview {
                    true => studio.preview_import(&name)?,
                    false => studio.import_beans(&name)?,
                };
                match json {
                    true => output::import_json(&summary)?,
                    false => output::import_text(&summary)?,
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
