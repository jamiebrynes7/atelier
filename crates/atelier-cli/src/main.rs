mod commands;
mod failure;
mod output;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::commands::commit::CommitArgs;
use crate::commands::kind::KindArgs;
use crate::commands::overview::OverviewArgs;
use crate::commands::reconcile::ReconcileArgs;
use crate::commands::repository::RepositoryArgs;
use crate::commands::run::RunArgs;
use crate::commands::studio::StudioCommand;
use crate::commands::thread::ThreadArgs;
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
    #[command(about = "Show the kinds of tickets, what each needs and how its workers go about it")]
    Kind(KindArgs),
    #[command(about = "Name threads, and hand one over to a new one")]
    Thread(ThreadArgs),
    #[command(about = "Group tickets into workstreams, and close those")]
    Workstream(WorkstreamArgs),
    #[command(about = "Start workers and record what they do")]
    Run(RunArgs),
    #[command(
        about = "Show the workstreams, who holds which ticket, and the active runs",
        long_about = "Show the workstreams, closed ones included, which thread holds which ticket, the runs that have not ended, and the number of drafts in the inbox. A run that another one continues is left out. It reads only the studio's files, so it is fast and works without Paseo and GitHub. It doesn't know whether an agent still exists. A file that can't be read is named, and everything else is shown."
    )]
    Overview(OverviewArgs),
    #[command(
        about = "Wait until something happens to the runs of the calling thread",
        long_about = "Wait until something happens to the runs that have not ended, on the tickets that the calling thread holds: a report, a request or a question for the user, CI that finished, a PR that was merged or closed or has a conflict, or a worker that failed, stopped without a report or needs a permission. It also returns when a request, a question or a permission prompt that it returned as open is closed, unless the worker has reported, failed or stopped by then. Run it in the background and end the turn. A new report is checked and saved, as by `atelier run collect`. Most of what it returns is in the ticket's history, but not a permission or a question that a worker's prompt asks for, nor that such a prompt was closed. It checks every 30 seconds, and returns each event once, also one that happened while nothing was waiting. Without a run in flight it returns at once."
    )]
    Wait(WaitArgs),
    #[command(
        about = "Bring the records of tickets that no thread looks after up to date",
        long_about = "Compare the records of open tickets that no thread looks after with Paseo and GitHub: those whose thread is archived or deleted, and those without a lease that have an open run. What is safe is corrected. The runs of an accepted ticket whose PRs were all merged as accepted have landed, and the ticket is ready again; a run whose start was interrupted ends as failed, and a lease is removed if no run and no PR is open. If a thread is gone and one of its tickets has an unfinished run and is not accepted, a new thread is started that takes over all its tickets, as by `atelier thread replace`. Everything else is listed with what can be done about it, such as accepted work that is not merged yet, and every ticket whose work was merged but that was not closed, with a lease or without. It merges nothing, closes no ticket or PR and leaves every working agent alone. It fails if something could not be checked or corrected, and does the rest anyway. Anyone can run it, at any time."
    )]
    Reconcile(ReconcileArgs),
    #[command(about = "Commit edits to texts and settings")]
    Commit(CommitArgs),
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Studio(command) => command.run(),
        Command::Repository(args) => args.run(),
        Command::Ticket(args) => args.run(),
        Command::Kind(args) => args.run(),
        Command::Thread(args) => args.run(),
        Command::Workstream(args) => args.run(),
        Command::Run(args) => args.run(),
        Command::Overview(args) => args.run(),
        Command::Wait(args) => args.run(),
        Command::Reconcile(args) => args.run(),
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
