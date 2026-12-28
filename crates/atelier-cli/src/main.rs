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
