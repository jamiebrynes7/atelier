use atelier_core::domain::title::Title;
use atelier_core::domain::workstream;
use atelier_core::studio::leases::Leases;
use atelier_core::studio::tickets::{Edited, TicketFilter};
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
    #[command(
        about = "List workstreams, oldest first",
        long_about = "List workstreams, oldest first. One whose tickets are all closed waits for the user to confirm it, or to add more work."
    )]
    List {
        #[arg(long, help = "Include closed workstreams")]
        archived: bool,
    },
    #[command(about = "Show a workstream and all its tickets")]
    Show { id: workstream::Id },
    #[command(about = "Change the title of a workstream")]
    Rename { id: workstream::Id, title: Title },
    #[command(
        about = "Close a workstream whose goal is met; only the user decides that",
        long_about = "Close a workstream whose goal is met, and archive it. Only the user decides that a goal is met. Refused while any of its tickets is open."
    )]
    Done { id: workstream::Id },
    #[command(
        about = "Close a workstream that will not be done; only the user decides that",
        long_about = "Close a workstream that will not be done, and archive it. Only the user decides that. Refused until its open tickets are scrapped or moved out."
    )]
    Scrap { id: workstream::Id },
    #[command(about = "Reopen a closed workstream; its closed tickets stay closed")]
    Reopen { id: workstream::Id },
}

impl WorkstreamArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let studio = self.context.open_studio()?;
        let json = self.context.json;
        let (stored, text) = match self.command {
            WorkstreamCommand::Add { title, body } => {
                let stored = studio.add_workstream(title, body_text(body)?)?;
                let id = &stored.workstream.id;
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
                    ..TicketFilter::default()
                })?;
                output::skipped(&listing.unreadable);
                let leases = Leases::of(&listing.tickets);
                match json {
                    true => output::workstream_with_tickets_json(&stored, &listing, &leases)?,
                    false => output::workstream_with_tickets_text(&stored, &listing, &leases)?,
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
                let stored = studio.close_workstream(&id, workstream::Closing::Done)?;
                (stored, format!("{id} is done"))
            }
            WorkstreamCommand::Scrap { id } => {
                let stored = studio.close_workstream(&id, workstream::Closing::Scrapped)?;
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
