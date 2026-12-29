mod commands;
mod failure;
mod output;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::commands::commit::CommitArgs;
use crate::commands::repository::RepositoryArgs;
use crate::commands::run::RunArgs;
use crate::commands::studio::StudioCommand;
use crate::commands::ticket::TicketArgs;
use crate::commands::wait::WaitArgs;
use crate::commands::workstream::WorkstreamArgs;

#[derive(Parser)]
#[command(
    name = "atelier",
    version,
    about = "Orchestrate coding agents across many repositories",
    arg_required_else_help = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(
        subcommand,
        about = "Manage the studio, the repository that holds tickets and specs"
    )]
    Studio(StudioCommand),
    #[command(about = "Register projects and keep their checkouts up to date")]
    Repository(RepositoryArgs),
    #[command(about = "Capture, triage and list tickets")]
    Ticket(TicketArgs),
    #[command(about = "Group tickets into workstreams, and close those")]
    Workstream(WorkstreamArgs),
    #[command(about = "Start workers and record what they do")]
    Run(RunArgs),
    #[command(
        about = "Wait until something happens to the runs of the calling thread",
        long_about = "Wait until something happens to the runs that have not ended, on the tickets that the calling thread holds: a report, a request for the user, CI that finished, a PR that was merged or closed or has a conflict, or a worker that failed, stopped without a report or needs a permission. Run it in the background and end the turn. A new report is checked and saved, as by `atelier run collect`. What it returns is in the ticket's history. It checks every 30 seconds, and returns each event once, also one that happened while nothing was waiting. Without a run in flight it returns at once."
    )]
    Wait(WaitArgs),
    #[command(about = "Commit edits to texts and settings")]
    Commit(CommitArgs),
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Studio(command) => command.run(),
        Command::Repository(args) => args.run(),
        Command::Ticket(args) => args.run(),
        Command::Workstream(args) => args.run(),
        Command::Run(args) => args.run(),
        Command::Wait(args) => args.run(),
        Command::Commit(args) => args.run(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) if failure.reader_left() => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("atelier: {failure}");
            ExitCode::FAILURE
        }
    }
}
