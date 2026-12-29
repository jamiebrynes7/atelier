use std::fs;
use std::process::Stdio;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, CONTEXT, Dispatcher, sandbox, wait_until};
use crate::github::HEAD;
use crate::paseo::{Agent, Fault};
use crate::support::{Sandbox, stderr_of_refused};
use crate::waiter::Waiter;
use crate::worker::{PR, Worker, change};

fn delivered<'a>(dispatcher: &'a Dispatcher<'a>) -> Worker<'a> {
    let worker = Worker::start(dispatcher, "change");
    deliver(&worker, 1);
    dispatcher.sandbox.github.open(PR, HEAD);
    worker
}

fn deliver(worker: &Worker, minute: u8) {
    worker.reports(minute, &change("completed"));
    worker.collect();
    let sandbox = worker.dispatcher.sandbox;
    sandbox.paseo.end_turn(&worker.agent);
}

fn fail(worker: &Worker, because: &str) -> String {
    let id = worker.id();
    let dispatcher = worker.dispatcher;
    let args = dispatcher.continuing(&id, because);
    dispatcher.sandbox.fail_as(ALICE, &args)
}

fn refused(worker: &Worker, because: &str) -> String {
    let sandbox = worker.dispatcher.sandbox;
    let commits = sandbox.commits();
    let agents = sandbox.paseo.agents_in_workspaces().len();
    let error = fail(worker, because);
    assert_eq!(sandbox.commits(), commits, "{error}");
    assert_eq!(sandbox.paseo.agents_in_workspaces().len(), agents);
    error
}

fn accept(sandbox: &Sandbox, ticket: &str) {
    sandbox.succeed_as(ALICE, &["ticket", "accept", ticket, "--checked", HEAD]);
}

#[test]
fn a_new_worker_goes_on_in_the_same_workspace_and_both_runs_land_with_the_pr() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = delivered(&dispatcher);
    let head = first.commit();
    accept(&sandbox, &dispatcher.ticket);

    let second = first.continued("ci", &[]);

    let recorded = dispatcher.recorded("02");
    assert_eq!(
        recorded["continues"],
        json!({"run": first.id(), "because": "ci", "from": head})
    );
    assert_eq!(recorded["branch"], *first.branch());
    assert_eq!(recorded["base_commit"], *dispatcher.site.head());
    assert_eq!(second.workspace(), first.workspace());
    assert_eq!(dispatcher.branches().lines().count(), 2);
    assert_eq!(dispatcher.recorded("01").get("end"), None);
    assert!(sandbox.paseo.is_archived(&first.agent));
    assert_eq!(dispatcher.status(), "ready");

    let started = &dispatcher.run_events()[1];
    assert_eq!(started["kind"], "run_started");
    assert_eq!(started["run"], *second.id());
    assert_eq!(started["continues"], *first.id());
    assert_eq!(started["because"], "ci");
    let text = sandbox.succeed(&["ticket", "history", &dispatcher.ticket]);
    let line = format!("it continues {} because of `ci`", first.id());
    assert!(text.contains(&line), "{text}");
    assert_eq!(first.show()["continued_by"], *second.id());
    assert_eq!(first.show().get("continues"), None);
    assert_eq!(second.show()["continued_by"], Value::Null);
    assert_eq!(second.show()["continues"]["run"], *first.id());
    for (worker, line) in [
        (&first, format!("continued:   by {}", second.id())),
        (&second, format!("continues:   {}", first.id())),
    ] {
        let text = sandbox.succeed(&["run", "show", &worker.id()]);
        assert!(text.contains(&line), "{text}");
    }

    let accepting = ["ticket", "accept", &dispatcher.ticket, "--checked", HEAD];
    let error = sandbox.fail_as(ALICE, &accepting);
    assert!(error.contains(&second.id()), "{error}");
    deliver(&second, 2);
    accept(&sandbox, &dispatcher.ticket);
    let merge = [
        "ticket",
        "merge",
        &dispatcher.ticket,
        "--approved",
        "--json",
    ];
    let merged: Value = serde_json::from_str(&sandbox.succeed_as(ALICE, &merge)).unwrap();
    assert_eq!(merged["status"], "done");
    assert_eq!(merged["merged"].as_array().unwrap().len(), 2);
    assert_eq!(sandbox.github.merges().len(), 1);
}

#[test]
fn the_start_is_in_the_same_commit_as_the_run_and_the_takeover_in_that_of_its_worker() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "change");
    sandbox.paseo.end_turn(&first.agent);
    first.continued("gone", &[]);
    let folder = &dispatcher.folder;
    let started = sandbox.git(&["show", "--format=", "--name-only", "HEAD~1"]);
    for file in ["history.jsonl", "runs/02/brief.md", "runs/02/run.json"] {
        assert!(started.contains(&format!("{folder}/{file}")), "{started}");
    }
    let taken = ["history.jsonl", "runs/01/run.json", "runs/02/run.json"];
    let taken = taken.map(|file| format!("{folder}/{file}"));
    assert_eq!(sandbox.files_in_last_commit(), taken);
}

#[test]
fn a_run_that_never_reported_ends_as_abandoned_and_hands_over_its_slot() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.cap_workers_at(1);
    let first = Worker::start(&dispatcher, "change");
    sandbox.paseo.end_turn(&first.agent);
    let second = first.continued("gone", &[]);
    assert_eq!(dispatcher.recorded("01")["end"]["outcome"], "abandoned");
    assert!(sandbox.paseo.is_archived(&first.agent));

    dispatcher.cap_workers_at(0);
    sandbox.paseo.set(&second.agent, Agent::Idle);
    let third = second.continued("gone", &[]);
    let error = dispatcher.another().fail("probe", &[]);
    assert!(error.contains(&third.id()), "{error}");
    assert!(!error.contains(&second.id()), "{error}");
}

#[test]
fn on_a_full_host_a_run_that_has_no_slot_is_not_continued() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.cap_workers_at(1);
    let first = delivered(&dispatcher);
    let neighbour = dispatcher.another();
    let busy = Worker::start(&neighbour, "probe");
    let error = refused(&first, "ci");
    assert!(
        error.contains("at its cap of 1") && error.contains(&busy.id()),
        "{error}"
    );
    assert!(!sandbox.paseo.is_archived(&first.agent));
}

#[test]
fn what_cannot_go_on_is_refused_and_nothing_changes() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let busy = Worker::start(&dispatcher, "change");
    let error = refused(&busy, "gap");
    assert!(
        error.contains("has not ended") && error.contains(&busy.agent),
        "{error}"
    );

    sandbox.paseo.end_turn(&busy.agent);
    let id = busy.id();
    let args = dispatcher.continuing(&id, "gap");
    let error = sandbox.fail_as(BOB, &args);
    assert!(error.contains(&format!("leased by thread {ALICE}")));
    busy.git(&["switch", "--quiet", "--create", "aside"]);
    let error = refused(&busy, "gap");
    assert!(error.contains("is on aside"), "{error}");
    busy.git(&["switch", "--quiet", &busy.branch()]);

    let worktree = busy.worktree();
    sandbox.paseo.lose_workspace(&busy.workspace());
    let error = refused(&busy, "gone");
    assert!(error.contains("is gone"), "{error}");
    assert!(fs::exists(worktree).unwrap());

    busy.abandon();
    let error = refused(&busy, "gap");
    assert!(error.contains("already ended, as abandoned"), "{error}");
    let probing = Worker::start(&dispatcher, "probe");
    sandbox.paseo.end_turn(&probing.agent);
    let error = refused(&probing, "gap");
    assert!(error.contains("is a probe"), "{error}");
}

#[test]
fn a_report_that_is_not_saved_is_collected_first() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "change");
    first.reports(1, &json!({"outcome": "completed"}));
    first.reports(2, &change("completed"));
    sandbox.paseo.end_turn(&first.agent);
    let error = refused(&first, "gap");
    assert!(error.contains("collect it first"), "{error}");
    first.collect();
    first.reports(3, &json!({"outcome": "completed"}));
    first.continued("gap", &[]);
    assert_eq!(dispatcher.recorded("01").get("end"), None);
}

#[test]
fn only_the_last_run_of_a_line_goes_on_until_that_one_ends() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = delivered(&dispatcher);
    let second = first.continued("conflict", &[]);
    let error = refused(&first, "conflict");
    assert!(error.contains(&second.id()), "{error}");

    second.reports(2, &change("failed"));
    second.collect();
    sandbox.paseo.end_turn(&second.agent);
    let third = first.continued("conflict", &[]);
    assert_eq!(first.show()["continued_by"], *third.id());
    assert!(sandbox.paseo.is_archived(&second.agent));
    assert_eq!(dispatcher.recorded("01").get("end"), None);
}

#[test]
fn a_start_that_fails_leaves_the_earlier_run_as_it_was() {
    for fault in [Fault::Refusing("run"), Fault::GarbledAfter("run")] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        let first = delivered(&dispatcher);
        let head = first.commit();
        fs::write(format!("{}/note.md", first.worktree()), "unsaved\n").unwrap();
        accept(&sandbox, &dispatcher.ticket);
        let before = (dispatcher.recorded("01"), dispatcher.branches());
        sandbox.paseo.fail_with(fault);

        let error = fail(&first, "ci");

        assert!(error.contains("could not start the worker"), "{error}");
        let end = &dispatcher.recorded("02")["end"];
        assert_eq!(end["outcome"], "failed");
        assert_eq!(end["failed_dispatch"]["step"], "start_worker");
        let after = (dispatcher.recorded("01"), dispatcher.branches());
        assert_eq!(after, before);
        assert_eq!(first.git(&["rev-parse", "HEAD"]).trim(), head);
        assert_eq!(first.git(&["status", "--porcelain"]), "?? note.md\n");
        assert_eq!(sandbox.paseo.workspaces(), 1);
        assert!(!sandbox.paseo.is_archived(&first.agent));
        assert_eq!(dispatcher.status(), "accepted");
        assert_eq!(first.show()["continued_by"], Value::Null);
    }
}

#[test]
fn a_worker_that_cannot_be_recorded_is_stopped_and_nothing_else() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = delivered(&dispatcher);
    let id = first.id();
    sandbox.paseo.pause("run");
    let started = sandbox.paseo.agents_in_workspaces().len();
    let mut start = sandbox.atelier_as(ALICE, &dispatcher.continuing(&id, "ci"));
    let start = start.stdout(Stdio::piped()).stderr(Stdio::piped());
    let commits = sandbox.commits();
    let start = start.spawn().unwrap();
    wait_until(|| sandbox.commits() > commits);
    sandbox.refuse_commits();
    sandbox.paseo.resume("run");

    let error = stderr_of_refused(start.wait_with_output().unwrap());

    assert!(error.contains("could not record the worker"), "{error}");
    let agents = sandbox.paseo.agents_in_workspaces();
    assert_eq!(agents.len(), started + 1);
    for agent in agents {
        assert_eq!(sandbox.paseo.is_archived(&agent), agent != first.agent);
    }
    assert_eq!(sandbox.paseo.workspaces(), 1);
    assert_eq!(dispatcher.recorded("01").get("end"), None);
}

#[test]
fn after_three_runs_for_a_failed_ci_the_user_has_to_approve_another() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let mut worker = delivered(&dispatcher);
    for (minute, because) in [(2, "ci"), (3, "gap"), (4, "ci"), (5, "ci")] {
        worker = worker.continued(because, &[]);
        deliver(&worker, minute);
    }

    let error = refused(&worker, "ci");

    assert!(
        error.contains(PR) && error.contains("--approved"),
        "{error}"
    );
    let approved = worker.continued("ci", &["--approved"]);
    deliver(&approved, 6);
    refused(&approved, "ci");
    approved.continued("conflict", &[]);
}

#[test]
fn the_brief_hands_over_what_the_earlier_run_knew() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "change");
    first.commit();
    let base = dispatcher.site.push_from_elsewhere();
    first.git(&["fetch", "--quiet", "origin", "main"]);
    first.git(&["rebase", "--quiet", &base]);
    let head = first.git(&["rev-parse", "HEAD"]);
    let head = head.trim();
    fs::write(format!("{}/note.md", first.worktree()), "unsaved\n").unwrap();
    let mut report = change("completed");
    report["criteria"] = json!([{"id": "c1", "met": false, "reason": "No dates"}]);
    first.reports(1, &report);
    first.collect();
    sandbox.paseo.end_turn(&first.agent);
    sandbox.write("context.md", "The check `flake` fails.\n");

    let second = first.continued("ci", &[]);

    let brief = dispatcher.brief("02");
    for part in [
        &format!("It continues run `{}`", first.id()),
        &format!("on the same branch `{}`", first.branch()),
        &format!("start from commit `{head}`"),
        "has uncommitted work",
        &format!("The pull request is {PR}."),
        &format!("`git diff {base}...HEAD`"),
        &format!("`git diff {head} HEAD`"),
        "`ci`: CI failed on the pull request.\n\nThe check `flake` fails.",
        "- c1: They are listed",
        "They are on the board",
        "- c1 is not met: No dates",
        "- Kept it small",
        "- Icons: They need a designer",
        "1. Find the cause before you change anything.",
        "`atelier_report`",
    ] {
        assert!(brief.contains(part), "{part} is not in: {brief}");
    }
    for absent in [CONTEXT.trim(), "Settle your approach", "made for this run"] {
        assert!(!brief.contains(absent), "{absent} is in: {brief}");
    }
    assert_eq!(dispatcher.recorded("02")["base_commit"], *base);

    fs::remove_file(format!("{}/note.md", first.worktree())).unwrap();
    sandbox.paseo.end_turn(&second.agent);
    second.continued("gone", &[]);
    let brief = dispatcher.brief("03");
    assert!(brief.contains("has no uncommitted work"), "{brief}");
    let reported = format!("Run `{}` reported the change as completed", first.id());
    assert!(brief.contains(&reported), "{brief}");
    assert!(brief.contains(PR), "{brief}");
}

#[test]
fn a_run_that_reported_nothing_is_handed_over_without_a_pr() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "change");
    sandbox.paseo.set(&first.agent, Agent::Deleted);
    first.continued("gone", &[]);
    let brief = dispatcher.brief("02");
    for part in [
        "No earlier run reported a pull request.",
        "No earlier run reported anything.",
    ] {
        assert!(brief.contains(part), "{part} is not in: {brief}");
    }
}

#[test]
fn a_wait_hears_nothing_of_a_worker_that_was_replaced_and_ci_goes_to_the_newest_run() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = delivered(&dispatcher);
    assert_eq!(Waiter::start(&sandbox).ended(), "01 reported");
    let second = first.continued("gap", &[]);
    first.asks(2, "question", "Still there?", None);
    let mut waiter = Waiter::start(&sandbox);
    assert_eq!(waiter.check(), None);
    let history = sandbox.json(&["ticket", "history", &dispatcher.ticket]);
    let is_stopped = |event: &Value| event["kind"] == "worker_stopped";
    assert!(!history["events"].as_array().unwrap().iter().any(is_stopped));

    second.reports(3, &change("completed"));
    sandbox.paseo.end_turn(&second.agent);
    assert_eq!(waiter.next().unwrap(), "02 reported");
    let conflict = json!({"mergeStateStatus": "DIRTY"});
    sandbox.github.set(PR, HEAD, &conflict);
    assert_eq!(Waiter::start(&sandbox).ended(), "02 pr_conflict");
}

#[test]
fn a_worker_that_is_replaced_while_it_is_looked_at_has_not_stopped() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = delivered(&dispatcher);
    assert_eq!(Waiter::start(&sandbox).ended(), "01 reported");
    first.asks(2, "question", "Which one?", None);
    sandbox.paseo.pause("ls");
    let mut waiter = Waiter::start(&sandbox);
    wait_until(|| sandbox.paseo.was_asked_to("ls"));
    first.continued("gap", &[]);
    sandbox.paseo.resume("ls");
    assert_eq!(waiter.check(), None);
    assert_eq!(first.events().len(), 2);
}

#[test]
fn the_reason_is_one_of_five() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    let id = worker.id();
    let args = dispatcher.continuing(&id, "boredom");
    let output = sandbox.atelier_as(ALICE, &args).output().unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(error.contains("`ci`, `conflict`, `gap`, `user`"), "{error}");
}
