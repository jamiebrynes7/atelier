use std::collections::BTreeSet;

use atelier_core::domain::continuation::Cause;
use atelier_core::domain::passage::Passage;
use atelier_core::domain::worker::{Model, PermissionMode};
use atelier_core::domain::{criteria, repository, run, ticket};
use atelier_core::studio::merging::Approval;
use atelier_core::studio::reports::UnreadableRun;
use atelier_core::studio::runs::ending::Verdict;
use atelier_core::studio::runs::{WorkerChoice, continuing, ending, starting};
use clap::{Args, Subcommand};

use crate::commands::{Context, calling_thread, file_text};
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
        long_about = "Start a worker for a ticket that the calling thread has leased, on a new branch from the latest commit of the base branch. The ticket has to be ready, and its kind says what the run delivers, a PR or an answer, and how the worker goes about it. The runs of a ticket in one repository share a workspace, with a worktree of the project: the first run creates it, and later ones switch it to their own branch. So it is refused while an earlier run of the ticket in that repository is open, while the turn of an earlier worker there has not ended, or if the worktree has uncommitted changes. The earlier workers are archived once the new one has started. The worker gets a brief made of --context, the ticket's title, its criteria or those named with --criterion, the work text of its kind, the outcomes of the probes that blocked it, the repository's brief.md and the report format. It can't see the ticket's body or the studio."
    )]
    Start(StartArgs),
    #[command(
        about = "Start a new worker that goes on with the work of an earlier run",
        long_about = "Start a new worker that goes on with the work of an earlier run, in its workspace and on its branch and PR. It is a run of its own, with a brief and a report. If the earlier run has reported, it stays open and lands together with this one; if not, it ends as abandoned. Its worker is archived once the new one has started. If the earlier run was given only some of the ticket's criteria, this one gets the same ones, as they are worded now and without those removed since; otherwise it gets all. An accepted ticket is ready again, because the accepted commit will be replaced. Refused if the earlier run has ended, if its worker's turn has not ended, or if its workspace is gone."
    )]
    Continue(ContinueArgs),
    #[command(
        about = "End a run by hand that will not deliver anything",
        long_about = "End a run by hand that will not deliver anything, and the earlier runs that it continued. After abandoned the ticket stays as it is; after rejected it is a draft again, because its design was wrong. An open PR is named, but not closed, and the workspace stays until the ticket closes. Refused while the worker's turn has not ended."
    )]
    End(EndArgs),
    #[command(
        about = "Save the latest report from a worker's chat with its run",
        long_about = "Save the latest report from a worker's chat with its run, and record it in the ticket's history. It frees the worker's slot. A probe ends with it, and so does a change that reported rejected or failed. A rejected change also ends the runs that it continued and makes the ticket a draft again, because its design was wrong. A report that is incomplete is not saved, and every problem is named; the worker isn't told."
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
        about = "Archive the workspaces of closed tickets that had to be kept",
        long_about = "Archive the workspaces of closed tickets that had to be kept, with their workers. That is done when a ticket closes, but a workspace is kept while the turn of a worker in it hasn't ended, or if its worktree has uncommitted changes. That of a change is also kept if its commit is not on GitHub. This tries those again. The command fails if it had to keep any, with the reasons."
    )]
    Clean,
}

#[derive(Args)]
struct StartArgs {
    ticket: ticket::Id,
    #[arg(
        long = "repo",
        value_name = "NAME",
        help = "The registered repository to work in"
    )]
    repository: repository::Name,
    #[arg(
        long = "criterion",
        value_name = "ID",
        help = "A criterion that this run is about, such as c1, if the work takes several runs; repeat for several. Without it the run gets all"
    )]
    criteria: Option<Vec<criteria::Id>>,
    #[arg(
        long,
        value_name = "FILE",
        help = "Markdown for this worker, or - for stdin: goal, decisions, spec excerpts, constraints and what is out of scope"
    )]
    context: String,
    #[command(flatten)]
    worker: WorkerArgs,
    #[arg(
        long,
        value_name = "TEXT",
        allow_hyphen_values = true,
        help = "What went wrong in an earlier run, for the worker to do better"
    )]
    previous: Option<Passage>,
}

#[derive(Args)]
struct ContinueArgs {
    run: run::Id,
    #[arg(
        long,
        value_name = "ci|conflict|gap|user|gone",
        help = "ci: CI failed; conflict: the PR conflicts with its base branch; gap: a criterion isn't really met; user: the user wants something changed after approving; gone: the worker stopped or disappeared before it reported"
    )]
    because: Cause,
    #[arg(
        long = "criterion",
        value_name = "ID",
        help = "A criterion that this run is about instead of those of the earlier run; repeat for several"
    )]
    criteria: Option<Vec<criteria::Id>>,
    #[arg(
        long,
        value_name = "FILE",
        help = "Markdown for this worker, or - for stdin: what is wrong, and what you know about it"
    )]
    context: String,
    #[command(flatten)]
    worker: WorkerArgs,
    #[arg(
        long,
        help = "The user agreed to another run for a failed CI, after three for the same PR"
    )]
    approved: bool,
}

#[derive(Args)]
struct EndArgs {
    run: run::Id,
    #[arg(
        long = "as",
        value_name = "abandoned|rejected",
        help = "abandoned leaves the ticket as it is; rejected says that the design was wrong"
    )]
    verdict: Verdict,
    #[arg(
        long,
        value_name = "TEXT",
        allow_hyphen_values = true,
        help = "Why, for the record"
    )]
    reason: Passage,
}

#[derive(Args)]
struct WorkerArgs {
    #[arg(long, value_name = "ID", help = "Instead of the configured model")]
    model: Option<Model>,
    #[arg(
        long,
        value_name = "MODE",
        help = "Instead of the configured mode, and no looser than it"
    )]
    permission_mode: Option<PermissionMode>,
}

impl From<WorkerArgs> for WorkerChoice {
    fn from(args: WorkerArgs) -> Self {
        Self {
            model: args.model,
            permission_mode: args.permission_mode,
        }
    }
}

impl RunArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let studio = self.context.open_studio()?;
        let json = self.context.json;
        match self.command {
            RunCommand::Start(args) => {
                let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
                let dispatched = studio.start_run(&args.try_into()?, &thread)?;
                match json {
                    true => output::run::dispatched_json(&dispatched)?,
                    false => output::run::dispatched_text(&dispatched)?,
                }
            }
            RunCommand::Continue(args) => {
                let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
                let dispatched = studio.continue_run(&args.try_into()?, &thread)?;
                match json {
                    true => output::run::dispatched_json(&dispatched)?,
                    false => output::run::dispatched_text(&dispatched)?,
                }
            }
            RunCommand::End(args) => {
                let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
                let ended = studio.end_run(&args.into(), &thread)?;
                if let Some(left) = &ended.pull_request
                    && let Some(reason) = &left.unsure
                {
                    let address = &left.address;
                    eprintln!("atelier: {address} may have been closed already: {reason}");
                }
                match json {
                    true => output::run::ended_json(&ended)?,
                    false => output::run::ended_text(&ended)?,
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
                output::unfinished(&cleaning);
                if !cleaning.is_complete() {
                    return Err(Failure::NotCleaned);
                }
            }
        }
        Ok(())
    }
}

impl TryFrom<StartArgs> for starting::StartArgs {
    type Error = Failure;

    fn try_from(args: StartArgs) -> Result<Self, Self::Error> {
        Ok(Self {
            ticket: args.ticket,
            repository: args.repository,
            criteria: args.criteria.map(BTreeSet::from_iter),
            context: context(&args.context)?,
            worker: args.worker.into(),
            previous: args.previous,
        })
    }
}

impl TryFrom<ContinueArgs> for continuing::ContinueArgs {
    type Error = Failure;

    fn try_from(args: ContinueArgs) -> Result<Self, Self::Error> {
        Ok(Self {
            run: args.run,
            because: args.because,
            criteria: args.criteria.map(BTreeSet::from_iter),
            context: context(&args.context)?,
            worker: args.worker.into(),
            approval: match args.approved {
                true => Approval::Given,
                false => Approval::NotGiven,
            },
        })
    }
}

impl From<EndArgs> for ending::EndArgs {
    fn from(args: EndArgs) -> Self {
        Self {
            run: args.run,
            verdict: args.verdict,
            reason: args.reason,
        }
    }
}

fn context(file: &str) -> Result<Passage, Failure> {
    file_text(file)
        .map_err(Failure::Context)?
        .parse()
        .map_err(Failure::BlankContext)
}
