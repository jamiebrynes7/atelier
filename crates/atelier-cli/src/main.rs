mod commands;
mod failure;
mod output;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::commands::studio::StudioCommand;
use crate::commands::ticket::TicketArgs;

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
    #[command(about = "Capture, list and change tickets")]
    Ticket(TicketArgs),
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Studio(command) => command.run(),
        Command::Ticket(args) => args.run(),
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
