use std::path::{Path, PathBuf};
use std::time::Duration;

use thiserror::Error;

use crate::checkout;
use crate::domain::kind::Deliverable;
use crate::domain::report::Problems;
use crate::domain::repository::{Branch, Commit, MergeMethod, PullRequest};
use crate::domain::run::{self, FailedDispatch};
use crate::domain::worker::{Model, PermissionMode, Provider};
use crate::domain::{agent, criteria, host, instructions, kind, repository, ticket, workstream};
use crate::github;
use crate::github::pull_request::{LookUpFailed, Obstacle};
use crate::paseo;
use crate::paseo::labels::StudioDirectory;
use crate::paseo::{chat, labels, plugin};
use crate::storage;
use crate::storage::error::Unreadable;
use crate::storage::host::settings_file;
use crate::storage::kind::Unusable;
use crate::studio::import;
use crate::studio::outside::Source;
use crate::studio::replacing::Stray;
use crate::studio::slots::Occupant;
use crate::studio::threads::Conflict;

#[derive(Debug, Error)]
pub enum StudioError {
    #[error(transparent)]
    Storage(#[from] storage::error::Error),
    #[error("{id} is {status}; reopen it first")]
    TicketClosed {
        id: ticket::Id,
        status: ticket::Status,
    },
    #[error("{id} is {status}, so there is nothing to reopen")]
    TicketNotClosed {
        id: ticket::Id,
        status: ticket::Status,
    },
    #[error("only a draft can be marked `ready`, and {id} is {status}")]
    NotADraft {
        id: ticket::Id,
        status: ticket::Status,
    },
    #[error(
        "{id} is a draft in the inbox; move it into a workstream or have the user mark it ready"
    )]
    DraftInInbox { id: ticket::Id },
    #[error("{id} is leased by thread {holder}")]
    Leased { id: ticket::Id, holder: agent::Id },
    #[error(
        "{id} is leased by thread {holder}, and Paseo could not say whether that thread is gone: {reason}"
    )]
    LeaseUnclear {
        id: ticket::Id,
        holder: agent::Id,
        reason: paseo::Error,
    },
    #[error(
        "this thread serves another workstream than that of {id}: {conflict}; a thread serves only one, so claim it from a new thread"
    )]
    ServesAnother {
        id: ticket::Id,
        conflict: Box<Conflict>,
    },
    #[error(
        "{id} is leased by thread {holder}, which serves another workstream, {conflict}; release it first, and claim it from a new thread once it has moved"
    )]
    HolderServesAnother {
        id: ticket::Id,
        holder: agent::Id,
        conflict: Box<Conflict>,
    },
    #[error(
        "{id} is leased by thread {holder}, which serves another workstream, {conflict}, and Paseo could not say whether that thread is gone: {reason}"
    )]
    HolderUnclear {
        id: ticket::Id,
        holder: agent::Id,
        conflict: Box<Conflict>,
        reason: paseo::Error,
    },
    #[error("{id} is not leased, so there is nothing to release")]
    NotLeased { id: ticket::Id },
    #[error("{id} is {status}; reopen it first")]
    WorkstreamClosed {
        id: workstream::Id,
        status: workstream::Status,
    },
    #[error("{0} is open, so there is nothing to reopen")]
    WorkstreamNotClosed(workstream::Id),
    #[error("{id} still has open tickets: {}", list(tickets))]
    OpenTickets {
        id: workstream::Id,
        tickets: Vec<ticket::Id>,
    },
    #[error("{ticket} cannot wait for {blocker}, which is waiting for {ticket}")]
    CircularBlocker {
        ticket: ticket::Id,
        blocker: ticket::Id,
    },
    #[error("{ticket} cannot wait for itself")]
    OwnBlocker { ticket: ticket::Id },
    #[error(transparent)]
    UnknownCriterion(#[from] criteria::Unknown),
    #[error("{}: {source}", directory.display())]
    Checkout {
        directory: PathBuf,
        source: checkout::Error,
    },
    #[error("the host {host} has no checkout root; set `checkout_root` in {}", settings_file(*host).display())]
    NoCheckoutRoot { host: host::Name },
    #[error("{}: {source}", settings_file(*host).display())]
    UnknownHome {
        host: host::Name,
        source: host::UnknownHome,
    },
    #[error("that project is already registered, as {0}")]
    AlreadyRegistered(repository::Name),
    #[error("this needs the lease on {0}, and this thread does not hold it; claim it first")]
    LeaseNeeded(ticket::Id),
    #[error("a run needs a ticket that is ready, and {id} is {status}")]
    NotDispatchable {
        id: ticket::Id,
        status: ticket::Status,
    },
    #[error(transparent)]
    UnusableKind(#[from] Unusable),
    #[error("the kind of {id} can't be used, so no work on it can start: {reason}")]
    TicketOfUnusableKind { id: ticket::Id, reason: Unusable },
    #[error(
        "{run} can't be continued, because the kind of its ticket can't be used: {reason}; correct or restore the kind, finish the run as it is, or end it and then give the ticket another kind"
    )]
    ContinuesUnusableKind { run: run::Id, reason: Unusable },
    #[error(
        "the earlier runs of {id} delivered `{before}`, but its kind `{kind}` now delivers `{now}`, so no work on it can start; restore `delivers` in {}", file.display()
    )]
    DeliverableChanged {
        id: ticket::Id,
        kind: kind::Name,
        file: PathBuf,
        before: Deliverable,
        now: Deliverable,
    },
    #[error("{0} has no kind, which it needs before work on it can start")]
    NoKind(ticket::Id),
    #[error(
        "the kind of {id} is `{kind}`, which delivers nothing, so it needs another one before work on it can start"
    )]
    NothingToDeliver { id: ticket::Id, kind: kind::Name },
    #[error("{id} keeps its kind until {run} has ended")]
    KindInUse { id: ticket::Id, run: run::Id },
    #[error(
        "{id} can't change to the kind `{kind}`, which doesn't deliver the same: only a draft that never had a run can do that"
    )]
    DeliverySettled { id: ticket::Id, kind: kind::Name },
    #[error("the work text of the kind `{kind}` can't be used: {}{reason}", prefix(file.as_deref()))]
    WorkText {
        kind: kind::Name,
        file: Option<PathBuf>,
        reason: instructions::Invalid,
    },
    #[error("{0} delivers an answer and no code to review, so it takes no review level")]
    NoReviewOfAnswer(ticket::Id),
    #[error("{0} delivers an answer, so it is accepted with its outcome")]
    OutcomeNeeded(ticket::Id),
    #[error("{0} delivers a PR, and only a ticket that delivers an answer has an outcome")]
    OutcomeWithoutAnswer(ticket::Id),
    #[error("{0} delivers an answer and no PR, so there is no commit to check")]
    CheckedAnswer(ticket::Id),
    #[error("no run of {0} has answered its question, so there is nothing to accept")]
    NotAnswered(ticket::Id),
    #[error("{} is missing or empty, but it should hold the outcome of the probe {probe}, which this ticket was blocked by; restore it", path.display())]
    NoOutcome { probe: ticket::Id, path: PathBuf },
    #[error(
        "{blocker}, which {ticket} is blocked by, could not be read, so its outcome could be missing: {reason}; repair it, or unblock {ticket}"
    )]
    UnreadableBlocker {
        ticket: ticket::Id,
        blocker: ticket::Id,
        reason: Box<storage::error::Error>,
    },
    #[error("the kind of {0} changed while its run was prepared; start it again")]
    KindChanged(ticket::Id),
    #[error("no provider is set for the workers of {0}")]
    NoProvider(repository::Name),
    #[error("{provider} has no model {model}; it offers {}", list(offered))]
    UnknownModel {
        provider: Provider,
        model: Model,
        offered: Vec<Model>,
    },
    #[error(
        "the permission mode {requested} is not known to be as strict as {configured}, the configured one"
    )]
    LooserMode {
        requested: PermissionMode,
        configured: PermissionMode,
    },
    #[error("no permission mode is set, and paseo did not name the default one of {0}")]
    NoDefaultMode(Provider),
    #[error("a worker asks and reports through Atelier's Paseo plugin, which is not running: {0}")]
    PluginUnavailable(#[from] plugin::Unavailable),
    #[error("the host {host} is at its cap of {cap}; {}", held(occupants))]
    HostFull {
        host: host::Name,
        cap: usize,
        occupants: Vec<Occupant>,
    },
    #[error("{repository} already has a branch {branch}; delete or rename it first")]
    BranchTaken {
        repository: repository::Name,
        branch: Branch,
    },
    #[error("{run} failed: {failure}")]
    DispatchFailed {
        run: run::Id,
        failure: FailedDispatch,
    },
    #[error(
        "{run} failed: {failure}; that could not be recorded either, so the run keeps its slot: {unrecorded}"
    )]
    DispatchFailedUnrecorded {
        run: run::Id,
        failure: FailedDispatch,
        unrecorded: Box<StudioError>,
    },
    #[error("{run} is a {kind} in {repository} that is still open; {}", way_on(*.kind))]
    OpenRun {
        run: run::Id,
        kind: run::Kind,
        repository: repository::Name,
    },
    #[error("the turn of the worker of {run}, agent {agent}, has not ended")]
    TurnNotEnded { run: run::Id, agent: agent::Id },
    #[error("{} has uncommitted changes, left by an earlier run; commit them there or remove them first", .0.display())]
    UncommittedWork(PathBuf),
    #[error("the worktree {} is on no branch; finish or abort a rebase that is under way there, or switch it back to its branch", .0.display())]
    OnNoBranch(PathBuf),
    #[error("the worktree {} is on {current}, not on {expected}; switch it back first", directory.display())]
    OnOtherBranch {
        directory: PathBuf,
        current: Branch,
        expected: Branch,
    },
    #[error("only a change can be continued, and {0} is a probe")]
    NotAChange(run::Id),
    #[error("{run} has already ended, as {outcome}")]
    AlreadyEnded { run: run::Id, outcome: run::Outcome },
    #[error("{by} already continues {run} and is still open; continue or end {by} instead")]
    AlreadyContinued { run: run::Id, by: run::Id },
    #[error(
        "{run} can go on only while its ticket is ready or accepted, and the ticket is {status}"
    )]
    NotContinuable {
        run: run::Id,
        status: ticket::Status,
    },
    #[error(
        "the workspace of {0} is gone, so its work can't go on there; end it and start a new run"
    )]
    WorkspaceGone(run::Id),
    #[error("the worker of {0} has made a report that is not saved; collect it first")]
    NotCollected(run::Id),
    #[error(
        "{count} runs have already tried to repair CI of {pull_request}, so the user has to approve another"
    )]
    CiKeepsFailing {
        pull_request: PullRequest,
        count: usize,
    },
    #[error("another start of {0} has not finished; start it again")]
    StartGoing(run::Id),
    #[error("the dispatch of {0} has not finished, so it has no worker")]
    NoWorker(run::Id),
    #[error("{run} ended as {outcome} without a report")]
    EndedWithoutReport { run: run::Id, outcome: run::Outcome },
    #[error("the worker of {0} has just reported again")]
    ReportedAgain(run::Id),
    #[error("the worker of {0} has not reported")]
    NotReported(run::Id),
    #[error("could not read the chat of the worker of {run}: {reason}")]
    Chat { run: run::Id, reason: chat::Error },
    #[error("the latest report of {run} was not saved, because of:{problems}")]
    InvalidReport { run: run::Id, problems: Problems },
    #[error("only a ready ticket can be accepted, and {id} is {status}")]
    NotReady {
        id: ticket::Id,
        status: ticket::Status,
    },
    #[error("no PR of {id} waits to be merged, so there is nothing to accept")]
    NothingToAccept {
        id: ticket::Id,
        status: ticket::Status,
    },
    #[error("only a ready ticket can be closed, and {id} is {status}")]
    NotClosable {
        id: ticket::Id,
        status: ticket::Status,
    },
    #[error("{0} delivers an answer, so it is done only once its outcome is accepted")]
    ClosedByOutcome(ticket::Id),
    #[error("only an accepted ticket can be merged, and {id} is {status}")]
    NotAccepted {
        id: ticket::Id,
        status: ticket::Status,
    },
    #[error("{0} has no saved report; collect it first")]
    NoSavedReport(run::Id),
    #[error(transparent)]
    LookUp(#[from] LookUpFailed),
    #[error(
        "the newest commit of {pull_request} is {head}, which is not named as checked; check it first"
    )]
    Unchecked {
        pull_request: PullRequest,
        head: Commit,
    },
    #[error("{commit} was checked, but no PR of {ticket} has it as its newest commit")]
    CheckedElsewhere { ticket: ticket::Id, commit: Commit },
    #[error("{pull_request} is not ready to merge: {obstacle}")]
    NotMergeable {
        pull_request: PullRequest,
        obstacle: Obstacle,
    },
    #[error(
        "the runs that deliver {0} changed while its merge was prepared, so it was not merged; merge again"
    )]
    NoLongerAccepted(PullRequest),
    #[error("no commit of {0} was accepted; accept the ticket again")]
    NoAcceptedCommit(PullRequest),
    #[error(
        "the newest commit of {pull_request} is {head}, but {accepted} was accepted; check the newer one and accept the ticket again"
    )]
    NewerCommit {
        pull_request: PullRequest,
        head: Commit,
        accepted: Commit,
    },
    #[error(
        "{pull_request} was merged at {merged}, but {accepted} was accepted, so it is not recorded; check what was merged and accept the ticket again"
    )]
    OtherCommitMerged {
        pull_request: PullRequest,
        merged: Commit,
        accepted: Commit,
    },
    #[error("the user has to approve the merge of {}", list(.0))]
    ApprovalNeeded(Vec<PullRequest>),
    #[error("could not ask GitHub how it merges into {repository}: {reason}")]
    MethodsUnknown {
        repository: repository::Name,
        reason: github::Error,
    },
    #[error(
        "{repository} is set to merge by {method}, but on GitHub it allows only: {}",
        list(allowed)
    )]
    MethodNotAllowed {
        repository: repository::Name,
        method: MergeMethod,
        allowed: Vec<MergeMethod>,
    },
    #[error("{pull_request} was not merged: {reason}")]
    MergeFailed {
        pull_request: PullRequest,
        reason: github::Error,
    },
    #[error("GitHub took the request to merge {0}, but has not merged it yet; merge again later")]
    MergePending(PullRequest),
    #[error(transparent)]
    Paseo(#[from] paseo::Error),
    #[error(transparent)]
    Labels(#[from] labels::Error),
    #[error(transparent)]
    Import(#[from] import::Error),
    #[error(
        "this thread is already waiting; one wait covers all its runs, also those that start later"
    )]
    AlreadyWaiting,
    #[error("another command is replacing or stopping thread {0}")]
    ThreadBusy(agent::Id),
    #[error("not every run of thread {0} could be stopped, so it is not archived; try again")]
    WorkNotStopped(agent::Id),
    #[error("the work of thread {thread} was stopped, but it could not be archived: {reason}")]
    StoppedNotArchived {
        thread: agent::Id,
        reason: paseo::Error,
    },
    #[error("thread {0} is gone and holds no ticket, so there is nothing to take over")]
    NothingToTakeOver(agent::Id),
    #[error("the start of {0} has not finished; try again once it has")]
    StartNotFinished(run::Id),
    #[error("the thread holds tickets that can't be read, so repair them first: {}", list(.0))]
    HeldTicketsUnreadable(Vec<Unreadable>),
    #[error(
        "not all tickets of thread {0} and their runs can be read, so it is unclear whether it needs a replacement"
    )]
    NeedUnclear(agent::Id),
    #[error(
        "thread {thread} holds no ticket here and works for the studio {studio}; name that one with --studio, or claim a ticket here first"
    )]
    ThreadOfAnotherStudio {
        thread: agent::Id,
        studio: StudioDirectory,
    },
    #[error("agent {0} is a worker, and only a thread can be replaced or stopped")]
    WorkerNotAThread(agent::Id),
    #[error(
        "paseo does not know the settings of thread {0} any more, and the studio sets no provider"
    )]
    NoProviderForThread(agent::Id),
    #[error("the tickets that thread {0} holds have changed meanwhile")]
    LeasesChanged(agent::Id),
    #[error("{reason}, so nothing was handed over{}", left(left_behind.as_ref()))]
    NotReplaced {
        reason: Box<StudioError>,
        left_behind: Option<Stray>,
    },
    #[error("gave up after {} minutes of failures from {origin}: {reason}", lasted.as_secs() / 60)]
    Unreachable {
        origin: Source,
        reason: Box<StudioError>,
        lasted: Duration,
    },
    #[error("could not read the clock: {0}")]
    Clock(#[from] jiff::Error),
}

fn prefix(file: Option<&Path>) -> String {
    file.map_or_else(String::new, |file| format!("{}: ", file.display()))
}

fn way_on(kind: run::Kind) -> &'static str {
    match kind {
        run::Kind::Change => "continue it, or end it first",
        run::Kind::Probe => "collect its report, or end it first",
    }
}

fn left(behind: Option<&Stray>) -> String {
    behind.map_or_else(String::new, |stray| format!("; left behind: {stray}"))
}

fn held(occupants: &[Occupant]) -> String {
    match occupants {
        [] => "it takes no workers".to_owned(),
        occupants => format!("its slots are held by {}", list(occupants)),
    }
}

pub(crate) fn list(ids: &[impl ToString]) -> String {
    ids.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}
