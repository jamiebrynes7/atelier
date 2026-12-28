use std::fs;
use std::path::Path;

use atelier_core::domain::passage::Passage;
use atelier_core::domain::worker::{Model, PermissionMode};
use atelier_core::domain::{repository, run, ticket};
use atelier_core::studio::cleanup::UnreadableRecord;
use atelier_core::studio::reports::UnreadableRun;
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
    #[command(
        about = "Save the latest report from a worker's chat with its run",
        long_about = "Save the latest report from a worker's chat with its run, and record it in the ticket's history. It frees the worker's slot. A probe ends with it, and so does a change that reported rejected or failed; the worker and its workspace are then archived, as by `atelier run clean`. A report that is incomplete is not saved, and every problem is named; the worker isn't told."
    )]
    Collect { run: run::Id },
    #[command(
        about = "Show a run, its report, its PR on GitHub and what its worker is waiting for"
    )]
    Show { run: run::Id },
    #[command(
        about = "List what workers are waiting for the user to do",
        long_about = "List what workers are waiting for the user to do, longest waiting first, for every run that has not ended and has no saved report. If a worker's chat can't be read, the others are still listed, and the command fails."
    )]
    Requests,
    #[command(
        about = "Archive the workers of runs that have ended, with their workspaces",
        long_about = "Archive the workers of runs that have ended, with their workspaces. That is done when a run ends, but a worker is kept while its turn hasn't ended, or if its worktree has uncommitted changes or a commit that is not on GitHub. This tries those again. The command fails if it had to keep any, with the reasons."
    )]
    Clean,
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
        let json = self.context.json;
        match self.command {
            RunCommand::Start(args) => {
                let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
                let stored = studio.start_run(&args.try_into()?, &thread)?;
                match json {
                    true => output::run::started_json(&stored)?,
                    false => output::run::started_text(&stored)?,
                }
            }
            RunCommand::Collect { run } => {
                let collected = studio.collect_report(&run)?;
                if !collected.ignored.is_empty() {
                    let fields = collected.ignored.join(", ");
                    eprintln!("atelier: ignored fields in the report of {run}: {fields}");
                }
                match json {
                    true => output::run::collected_json(&collected)?,
                    false => output::run::collected_text(&collected)?,
                }
            }
            RunCommand::Show { run } => {
                let shown = studio.show_run(&run)?;
                match json {
                    true => output::run::shown_json(&shown)?,
                    false => output::run::shown_text(&shown)?,
                }
            }
            RunCommand::Requests => {
                let requests = studio.open_requests()?;
                match json {
                    true => output::run::requests_json(&requests)?,
                    false => output::run::requests_text(&requests)?,
                }
                for UnreadableRun { run, reason } in &requests.unreadable {
                    eprintln!("atelier: {run}: {reason}");
                }
                if !requests.unreadable.is_empty() {
                    return Err(Failure::UnreadableRuns);
                }
            }
            RunCommand::Clean => {
                let cleaning = studio.clean_runs()?;
                match json {
                    true => output::merging::cleaning_json(&cleaning)?,
                    false => output::merging::cleaning_text(&cleaning)?,
                }
                for UnreadableRecord { run, reason } in &cleaning.unreadable {
                    eprintln!("atelier: {run}: {reason}");
                }
                if !cleaning.is_complete() {
                    return Err(Failure::NotCleaned);
                }
            }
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
