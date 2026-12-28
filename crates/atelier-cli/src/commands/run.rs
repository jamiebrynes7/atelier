use std::fs;
use std::path::Path;

use atelier_core::domain::brief::Passage;
use atelier_core::domain::worker::{Model, PermissionMode};
use atelier_core::domain::{repository, run, ticket};
use atelier_core::studio::runs;
use clap::{Args, Subcommand};

use crate::commands::{Context, calling_thread, stdin_text};
use crate::failure::Failure;
use crate::output;

#[derive(Args)]
pub(crate) struct RunArgs {
    #[command(flatten)]
    context: Context,
    #[command(subcommand)]
    command: RunCommand,
}

#[derive(Subcommand)]
enum RunCommand {
    #[command(
        about = "Start a worker for a ticket that the calling thread has leased",
        long_about = "Start a worker for a ticket that the calling thread has leased, in its own worktree of the project, from the latest commit of the base branch. The worker gets a brief made of --context, the ticket's title and criteria, the repository's brief.md and the report format. It can't see the ticket's body or the studio."
    )]
    Start(StartArgs),
}

#[derive(Args)]
struct StartArgs {
    ticket: ticket::Id,
    #[arg(
        long,
        help = "change delivers the ticket as a PR; probe answers a question and is never merged"
    )]
    kind: run::Kind,
    #[arg(
        long = "repo",
        value_name = "NAME",
        help = "The registered repository to work in"
    )]
    repository: repository::Name,
    #[arg(
        long,
        value_name = "FILE",
        help = "Markdown for this worker, or - for stdin: goal, decisions, spec excerpts, constraints and what is out of scope"
    )]
    context: String,
    #[arg(long, value_name = "ID", help = "Instead of the configured model")]
    model: Option<Model>,
    #[arg(
        long,
        value_name = "MODE",
        help = "Instead of the configured mode, and no looser than it"
    )]
    permission_mode: Option<PermissionMode>,
    #[arg(
        long,
        value_name = "TEXT",
        allow_hyphen_values = true,
        help = "What went wrong in an earlier run, for the worker to do better"
    )]
    previous: Option<Passage>,
}

impl RunArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let studio = self.context.open_studio()?;
        let RunCommand::Start(args) = self.command;
        let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
        let stored = studio.start_run(&args.try_into()?, &thread)?;
        match self.context.json {
            true => output::run_json(&stored)?,
            false => output::run_text(&stored)?,
        }
        Ok(())
    }
}

impl TryFrom<StartArgs> for runs::StartArgs {
    type Error = Failure;

    fn try_from(args: StartArgs) -> Result<Self, Self::Error> {
        let context = match args.context.as_str() {
            "-" => stdin_text(),
            file => fs::read_to_string(Path::new(file)),
        };
        Ok(Self {
            ticket: args.ticket,
            kind: args.kind,
            repository: args.repository,
            context: context
                .map_err(Failure::Context)?
                .parse()
                .map_err(Failure::BlankContext)?,
            model: args.model,
            permission_mode: args.permission_mode,
            previous: args.previous,
        })
    }
}
