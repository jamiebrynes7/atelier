use std::env;
use std::io::{self, Read};
use std::path::PathBuf;

use atelier_core::studio::Studio;
use atelier_core::studio::tickets::Edited;
use atelier_core::ticket::fields::{Label, Priority, RepositoryName, Title};
use atelier_core::ticket::id::TicketId;
use atelier_core::ticket::{self, Diff};
use clap::{Args, Subcommand};

use crate::failure::Failure;
use crate::output;

#[derive(Args)]
pub(crate) struct TicketArgs {
    #[arg(
        long,
        global = true,
        env = "ATELIER_STUDIO",
        value_name = "DIRECTORY",
        help = "The studio to use, instead of the one around the current directory"
    )]
    studio: Option<PathBuf>,
    #[arg(long, global = true, help = "Print JSON")]
    json: bool,
    #[command(subcommand)]
    command: TicketCommand,
}

#[derive(Subcommand)]
enum TicketCommand {
    #[command(about = "Add a draft ticket to the inbox")]
    Add(AddArgs),
    #[command(about = "List tickets, highest priority first, then oldest first")]
    List,
    #[command(about = "Show a ticket")]
    Show { id: TicketId },
    #[command(about = "Show what happened to a ticket, oldest first")]
    History { id: TicketId },
    #[command(about = "Change the fields of a ticket")]
    Edit(EditArgs),
}

#[derive(Args)]
struct AddArgs {
    title: Title,
    #[arg(long, default_value_t, help = "high, normal or low")]
    priority: Priority,
    #[arg(long = "label", value_name = "LABEL", help = "Repeat for several")]
    labels: Vec<Label>,
    #[arg(
        long = "repo",
        value_name = "NAME",
        help = "A repository the ticket is about; repeat for several"
    )]
    repositories: Vec<RepositoryName>,
    #[arg(
        long,
        default_value = "",
        hide_default_value = true,
        help = "Markdown, or - to read it from stdin"
    )]
    body: String,
}

#[derive(Args)]
struct EditArgs {
    id: TicketId,
    #[command(flatten)]
    changes: ChangeArgs,
}

#[derive(Args)]
#[group(required = true, multiple = true)]
struct ChangeArgs {
    #[arg(long)]
    title: Option<Title>,
    #[arg(long, help = "high, normal or low")]
    priority: Option<Priority>,
    #[arg(long = "add-label", value_name = "LABEL")]
    add_labels: Vec<Label>,
    #[arg(long = "remove-label", value_name = "LABEL")]
    remove_labels: Vec<Label>,
    #[arg(long = "add-repo", value_name = "NAME")]
    add_repositories: Vec<RepositoryName>,
    #[arg(long = "remove-repo", value_name = "NAME")]
    remove_repositories: Vec<RepositoryName>,
}

impl TicketArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let studio = match self.studio {
            Some(root) => Studio::open(&root)?,
            None => Studio::containing(&env::current_dir().map_err(Failure::CurrentDirectory)?)?,
        };
        match self.command {
            TicketCommand::Add(args) => {
                let stored = studio.add_ticket(args.into_create_args()?)?;
                match self.json {
                    true => output::ticket_json(&stored)?,
                    false => output::line(&format!(
                        "added {} in {}",
                        stored.ticket.fields.id,
                        stored.path.display()
                    ))?,
                }
            }
            TicketCommand::List => {
                let listing = studio.tickets()?;
                for unreadable in &listing.unreadable {
                    eprintln!("atelier: skipped {unreadable}");
                }
                match self.json {
                    true => output::listing_json(&listing)?,
                    false => output::listing_text(&listing)?,
                }
            }
            TicketCommand::Show { id } => {
                let stored = studio.ticket(&id)?;
                match self.json {
                    true => output::ticket_json(&stored)?,
                    false => output::ticket_text(&stored)?,
                }
            }
            TicketCommand::History { id } => {
                let stored = studio.history(&id)?;
                for line in stored.history.unreadable() {
                    eprintln!("atelier: skipped {}: {line}", stored.path.display());
                }
                match self.json {
                    true => output::history_json(&stored)?,
                    false => output::history_text(&stored)?,
                }
            }
            TicketCommand::Edit(EditArgs { id, changes }) => {
                let (stored, edited) = studio.edit_ticket(&id, changes.into())?;
                match (self.json, edited) {
                    (true, _) => output::ticket_json(&stored)?,
                    (false, Edited::Changed) => output::line(&format!("changed {id}"))?,
                    (false, Edited::Unchanged) => {
                        output::line(&format!("{id} already has those values; nothing changed"))?
                    }
                }
            }
        }
        Ok(())
    }
}

impl AddArgs {
    fn into_create_args(self) -> Result<ticket::CreateArgs, Failure> {
        let mut body = self.body;
        if body == "-" {
            body.clear();
            io::stdin()
                .read_to_string(&mut body)
                .map_err(Failure::Body)?;
        }
        if !body.is_empty() && !body.ends_with('\n') {
            body.push('\n');
        }
        Ok(ticket::CreateArgs {
            title: self.title,
            priority: self.priority,
            labels: self.labels.into_iter().collect(),
            repositories: self.repositories.into_iter().collect(),
            body,
        })
    }
}

impl From<ChangeArgs> for ticket::EditArgs {
    fn from(args: ChangeArgs) -> Self {
        Self {
            title: args.title,
            priority: args.priority,
            labels: Diff {
                add: args.add_labels,
                remove: args.remove_labels,
            },
            repositories: Diff {
                add: args.add_repositories,
                remove: args.remove_repositories,
            },
        }
    }
}
