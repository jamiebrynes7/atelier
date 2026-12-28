use atelier_core::studio::tickets::{Edited, TicketFilter};
use atelier_core::ticket::fields::Title;
use atelier_core::workstream::Closing;
use atelier_core::workstream::id::WorkstreamId;
use clap::{Args, Subcommand};

use crate::commands::{Context, body_text};
use crate::failure::Failure;
use crate::output;

#[derive(Args)]
pub(crate) struct WorkstreamArgs {
    #[command(flatten)]
    context: Context,
    #[command(subcommand)]
    command: WorkstreamCommand,
}

#[derive(Subcommand)]
enum WorkstreamCommand {
    #[command(about = "Add a workstream: a goal with an end, and its tickets")]
    Add {
        title: Title,
        #[arg(
            long,
            default_value = "",
            hide_default_value = true,
            help = "The goal, as markdown, or - to read it from stdin"
        )]
        body: String,
    },
    #[command(about = "List workstreams, oldest first")]
    List {
        #[arg(long, help = "Include closed workstreams")]
        archived: bool,
    },
    #[command(about = "Show a workstream and all its tickets")]
    Show { id: WorkstreamId },
    #[command(about = "Change the title of a workstream")]
    Rename { id: WorkstreamId, title: Title },
    #[command(
        about = "Close a workstream whose goal is met; only the user decides that",
        long_about = "Close a workstream whose goal is met, and archive it. Only the user decides that a goal is met. Refused while any of its tickets is open."
    )]
    Done { id: WorkstreamId },
    #[command(
        about = "Close a workstream that will not be done; only the user decides that",
        long_about = "Close a workstream that will not be done, and archive it. Only the user decides that. Refused until its open tickets are scrapped or moved out."
    )]
    Scrap { id: WorkstreamId },
    #[command(about = "Reopen a closed workstream; its closed tickets stay closed")]
    Reopen { id: WorkstreamId },
}

impl WorkstreamArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let studio = self.context.open_studio()?;
        let json = self.context.json;
        let (stored, text) = match self.command {
            WorkstreamCommand::Add { title, body } => {
                let stored = studio.add_workstream(title, body_text(body)?)?;
                let id = &stored.workstream.fields.id;
                let text = format!("added {id} in {}", stored.path.display());
                (stored, text)
            }
            WorkstreamCommand::List { archived } => {
                let listing = studio.workstreams(archived)?;
                output::skipped(&listing.unreadable);
                match json {
                    true => output::workstreams_json(&listing)?,
                    false => output::workstreams_text(&listing)?,
                }
                return Ok(());
            }
            WorkstreamCommand::Show { id } => {
                let stored = studio.workstream(&id)?;
                let listing = studio.tickets(&TicketFilter {
                    include_archived: true,
                    workstream: Some(id),
                    text: None,
                })?;
                output::skipped(&listing.unreadable);
                match json {
                    true => output::workstream_with_tickets_json(&stored, &listing)?,
                    false => output::workstream_with_tickets_text(&stored, &listing)?,
                }
                return Ok(());
            }
            WorkstreamCommand::Rename { id, title } => {
                let (stored, edited) = studio.rename_workstream(&id, title)?;
                let text = match edited {
                    Edited::Changed => format!("changed {id}"),
                    Edited::Unchanged => format!("{id} already has that title; nothing changed"),
                };
                (stored, text)
            }
            WorkstreamCommand::Done { id } => {
                let stored = studio.close_workstream(&id, Closing::Done)?;
                (stored, format!("{id} is done"))
            }
            WorkstreamCommand::Scrap { id } => {
                let stored = studio.close_workstream(&id, Closing::Scrapped)?;
                (stored, format!("scrapped {id}"))
            }
            WorkstreamCommand::Reopen { id } => {
                let stored = studio.reopen_workstream(&id)?;
                (stored, format!("reopened {id}"))
            }
        };
        match json {
            true => output::workstream_json(&stored)?,
            false => output::line(&text)?,
        }
        Ok(())
    }
}
