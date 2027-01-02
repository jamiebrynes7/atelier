use std::fs;
use std::process::{Output, Stdio};

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, Dispatcher, sandbox, wait_until};
use crate::github::HEAD;
use crate::paseo::{Agent, Fault};
use crate::support::{Sandbox, shape_of, stderr_of_refused};
use crate::worker::{PR, Worker, change, probe, time};

const STOP: [&str; 4] = ["thread", "stop", ALICE, "--json"];

const REASON_THAT_ANOTHER_TRY_LOOKS_FOR: &str = "The user stopped the work of the thread.";

fn contract() -> Value {
    let contract = include_str!("../../../../plugin/contract.json");
    serde_json::from_str::<Value>(contract).unwrap()["stopped"].take()
}

fn stop(sandbox: &Sandbox) -> Value {
    serde_json::from_str(&sandbox.succeed(&STOP)).unwrap()
}

fn incomplete(sandbox: &Sandbox) -> (Value, String) {
    let output = sandbox.atelier(&STOP).output().unwrap();
    let stopped = serde_json::from_slice(&output.stdout).unwrap();
    (stopped, stderr_of_refused(output))
}

fn lease(dispatcher: &Dispatcher) -> Value {
    dispatcher.sandbox.show(&dispatcher.ticket)["lease"].clone()
}

fn holder(dispatcher: &Dispatcher) -> Value {
    lease(dispatcher)["thread"].clone()
}

fn outcome(worker: &Worker) -> Value {
    worker.dispatcher.recorded(&worker.number)["end"]["outcome"].clone()
}

fn leave_unsaved_work(worker: &Worker) {
    fs::write(format!("{}/note.md", worker.worktree()), "unsaved\n").unwrap();
}

#[test]
fn every_unfinished_run_is_abandoned_and_its_ticket_freed_before_the_thread_is_archived() {
    let sandbox = sandbox();
    let reported = Dispatcher::ready(&sandbox);
    let first = Worker::start(&reported);
    first.reports(1, &change("completed"));
    first.collect();
    sandbox.paseo.end_turn(&first.agent);
    sandbox.github.open(PR, HEAD);
    let second = first.continued("ci", &[]);
    second.reports(2, &change("completed"));
    let working = reported.another();
    let worker = Worker::start(&working);
    let planned = reported.another();

    let stopped = stop(&sandbox);

    let of = |worker: &Worker, earlier: Value, pull_request: Value| {
        json!({
            "run": worker.id(),
            "title": "Show stale PRs",
            "outcome": "abandoned",
            "also_ended": earlier,
            "open_pull_request": pull_request,
            "unsaved_report": null,
            "left_behind": [],
        })
    };
    let mut expected = [
        of(&second, json!([first.id()]), json!(PR)),
        of(&worker, json!([]), Value::Null),
    ];
    expected.sort_by_key(|run| run["run"].as_str().unwrap().to_owned());
    assert_eq!(stopped["stopped"], json!(expected));
    assert_eq!(stopped["kept"], json!([]));
    assert_eq!(stopped["not_stopped"], json!([]));
    assert_eq!(second.saved().unwrap()["reported_at"], time(2));
    for worker in [&first, &second, &worker] {
        let end = &worker.dispatcher.recorded(&worker.number)["end"];
        assert_eq!(end["outcome"], "abandoned");
        assert_eq!(end["reason"], REASON_THAT_ANOTHER_TRY_LOOKS_FOR);
        assert!(sandbox.paseo.is_archived(&worker.agent));
    }
    assert_eq!(sandbox.paseo.workspaces(), 0);
    for dispatcher in [&reported, &working] {
        assert_eq!(dispatcher.status(), "ready");
        assert_eq!(lease(dispatcher), Value::Null);
        let events = sandbox.recorded_events(&dispatcher.ticket);
        assert!(events.iter().any(|event| event["kind"] == "released"));
    }
    assert!(sandbox.paseo.is_archived(ALICE));
    assert_eq!(holder(&planned), ALICE);

    let reconciled = sandbox.json(&["reconcile"]);
    let freed = json!([{
        "correction": "lease_removed",
        "ticket": planned.ticket,
        "thread": ALICE,
    }]);
    assert_eq!(reconciled["corrected"], freed);
    assert_eq!(reconciled["not_replaced"], json!([]));
}

#[test]
fn an_accepted_ticket_is_left_to_its_merge() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &change("completed"));
    worker.collect();
    sandbox.paseo.end_turn(&worker.agent);
    sandbox.github.open(PR, HEAD);
    let accept = ["ticket", "accept", &dispatcher.ticket, "--checked", HEAD];
    sandbox.succeed_as(ALICE, &accept);
    let commits = sandbox.commits();

    let text = sandbox.succeed(&["thread", "stop", ALICE]);

    assert!(text.contains("no unfinished run"), "{text}");
    assert_eq!(sandbox.commits(), commits);
    assert_eq!(dispatcher.recorded("01").get("end"), None);
    assert!(!sandbox.paseo.is_archived(&worker.agent));
    assert!(sandbox.paseo.is_archived(ALICE));
}

#[test]
fn what_is_still_starting_is_named_and_another_try_carries_on() {
    let sandbox = sandbox();
    let delivered = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&delivered);
    worker.reports(1, &change("completed"));
    sandbox.github.open(PR, HEAD);
    let unsaved = delivered.another();
    let keeping = Worker::start(&unsaved);
    leave_unsaved_work(&keeping);
    let starting = delivered.another();
    sandbox.paseo.hold_next("run");
    let start = starting.spawn();
    wait_until(|| sandbox.paseo.is_holding("run"));

    let (mut stopped, error) = incomplete(&sandbox);

    assert!(error.contains("is not archived"), "{error}");
    assert_eq!(stopped["stopped"].as_array().unwrap().len(), 2);
    let [kept] = &stopped["kept"].as_array().unwrap()[..] else {
        panic!("one workspace should be kept: {stopped}");
    };
    assert_eq!(kept["run"], keeping.id());
    assert!(kept["reason"].as_str().unwrap().contains("uncommitted"));
    assert!(!sandbox.paseo.is_archived(&keeping.agent));
    assert!(sandbox.paseo.is_archived(&worker.agent));
    let failed = &stopped["not_stopped"][0];
    assert_eq!(failed["run"], starting.run_id("01"));
    let reason = failed["reason"].as_str().unwrap();
    assert!(reason.contains("has not finished"), "{reason}");
    assert!(!sandbox.paseo.is_archived(ALICE));
    assert_eq!(holder(&starting), ALICE);
    for freed in [&delivered, &unsaved] {
        assert_eq!(lease(freed), Value::Null);
    }
    let runs = stopped["stopped"].as_array_mut().unwrap();
    runs.retain(|run| run["run"] == *worker.id());
    assert_eq!(shape_of(&stopped), shape_of(&contract()));

    sandbox.paseo.let_go("run");
    assert!(start.wait_with_output().unwrap().status.success());
    let stopped = stop(&sandbox);
    assert_eq!(stopped["stopped"][0]["run"], starting.run_id("01"));
    assert_eq!(stopped["stopped"].as_array().unwrap().len(), 1);
    assert!(sandbox.paseo.is_archived(ALICE));
    assert_eq!(lease(&starting), Value::Null);
}

#[test]
fn a_thread_that_is_being_stopped_starts_no_other_run() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    Worker::start(&dispatcher);
    let planned = dispatcher.another();
    sandbox.paseo.hold_next("workspace archive");
    let mut stop = sandbox.atelier(&STOP);
    let stopping = stop.stdout(Stdio::piped()).spawn().unwrap();
    wait_until(|| sandbox.paseo.is_holding("workspace archive"));

    let error = stderr_of_refused(planned.spawn().wait_with_output().unwrap());
    assert!(error.contains("replacing or stopping"), "{error}");

    sandbox.paseo.let_go("workspace archive");
    assert!(stopping.wait_with_output().unwrap().status.success());
    assert!(sandbox.paseo.is_archived(ALICE));
    assert_eq!(sandbox.json(&["overview"])["runs"], json!([]));
}

#[test]
fn a_ticket_that_is_released_meanwhile_is_no_obstacle() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.paseo.hold_next("workspace archive");
    let mut stop = sandbox.atelier(&STOP);
    let stopping = stop.stdout(Stdio::piped()).spawn().unwrap();
    wait_until(|| sandbox.paseo.is_holding("workspace archive"));
    dispatcher.release();
    sandbox.paseo.let_go("workspace archive");
    let output = stopping.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(outcome(&worker), "abandoned");
    assert!(sandbox.paseo.is_archived(ALICE));
}

#[test]
fn a_stop_that_was_cut_off_is_carried_on_with_the_workers_it_left() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher);
    first.reports(1, &change("completed"));
    first.collect();
    sandbox.paseo.end_turn(&first.agent);
    sandbox.github.open(PR, HEAD);
    let second = first.continued("ci", &[]);
    leave_unsaved_work(&second);
    let working = dispatcher.another();
    let other = Worker::start(&working);
    sandbox.paseo.hold_next("workspace archive");
    let mut stopping = sandbox.atelier(&STOP).spawn().unwrap();
    wait_until(|| sandbox.paseo.is_holding("workspace archive"));
    stopping.kill().unwrap();
    stopping.wait().unwrap();
    sandbox.paseo.let_go("workspace archive");
    wait_until(|| sandbox.paseo.is_archived(&other.agent));
    assert_eq!(holder(&dispatcher), ALICE);

    let stopped = stop(&sandbox);

    let runs = stopped["stopped"].as_array().unwrap();
    let mut ids: Vec<_> = runs.iter().map(|run| run["run"].clone()).collect();
    ids.sort_by_key(ToString::to_string);
    let mut expected = [json!(second.id()), json!(other.id())];
    expected.sort_by_key(ToString::to_string);
    assert_eq!(ids, expected);
    let continued = runs.iter().find(|run| run["run"] == second.id()).unwrap();
    assert_eq!(continued["also_ended"], json!([first.id()]));
    assert_eq!(continued["open_pull_request"], PR);
    assert_eq!(stopped["kept"][0]["run"], second.id());
    assert_eq!(lease(&dispatcher), Value::Null);
    assert_eq!(lease(&working), Value::Null);
    assert!(sandbox.paseo.is_archived(ALICE));
}

#[test]
fn a_worker_that_is_gone_is_no_obstacle() {
    for state in [Agent::Archived, Agent::Deleted] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        let worker = Worker::start(&dispatcher);
        sandbox.paseo.set(&worker.agent, state);
        let stopped = stop(&sandbox);
        assert_eq!(stopped["stopped"][0]["unsaved_report"], Value::Null);
        assert_eq!(outcome(&worker), "abandoned");
        assert_eq!(lease(&dispatcher), Value::Null);
        assert!(sandbox.paseo.is_archived(ALICE));
    }
}

#[test]
fn a_start_that_was_interrupted_is_undone_and_what_it_left_is_named() {
    for command in ["workspace create", "run"] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        dispatcher.interrupt_start(command);
        dispatcher.finish_after_all(command);
        let has_agent = command == "run";
        let stopped = stop(&sandbox);
        let run = &stopped["stopped"][0];
        assert_eq!(run["outcome"], "failed");
        let left_behind = run["left_behind"].as_array().unwrap();
        assert_eq!(left_behind.len(), usize::from(has_agent), "{stopped}");
        assert_eq!(lease(&dispatcher), Value::Null);
        assert!(sandbox.paseo.is_archived(ALICE));
    }
}

#[test]
fn a_report_that_cannot_be_saved_is_said_and_stops_nothing() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &probe("answered"));
    let stopped = stop(&sandbox);
    let reason = stopped["stopped"][0]["unsaved_report"].as_str().unwrap();
    assert!(reason.contains(&worker.id()), "{reason}");
    assert_eq!(worker.saved(), None);
    assert_eq!(outcome(&worker), "abandoned");
    assert!(sandbox.paseo.is_archived(ALICE));
}

#[test]
fn a_report_that_ends_its_run_keeps_its_outcome_and_the_ticket_is_freed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &change("failed"));
    let stopped = stop(&sandbox);
    assert_eq!(stopped["stopped"][0]["outcome"], "failed");
    assert_eq!(outcome(&worker), "failed");
    assert_eq!(lease(&dispatcher), Value::Null);
    assert_eq!(dispatcher.status(), "ready");
    assert!(sandbox.paseo.is_archived(ALICE));
}

#[test]
fn a_worker_that_cannot_be_interrupted_keeps_its_run_and_the_thread() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.paseo.fail_with(Fault::Refusing("stop"));
    let commits = sandbox.commits();
    let (stopped, _) = incomplete(&sandbox);
    assert_eq!(stopped["not_stopped"][0]["run"], worker.id());
    assert_eq!(sandbox.commits(), commits);
    assert_eq!(holder(&dispatcher), ALICE);
    assert!(!sandbox.paseo.is_archived(ALICE));
}

#[test]
fn a_ticket_with_uncommitted_edits_is_refused_before_its_worker_is_interrupted() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let file = format!("{}/ticket.md", dispatcher.folder);
    sandbox.write(&file, &(sandbox.read(&file) + "\nA thought\n"));
    let (stopped, _) = incomplete(&sandbox);
    let reason = stopped["not_stopped"][0]["reason"].as_str().unwrap();
    assert!(reason.contains("uncommitted"), "{reason}");
    assert!(!sandbox.paseo.was_asked_to("stop"));
    assert!(!sandbox.paseo.is_archived(&worker.agent));

    sandbox.succeed(&["commit", &file]);
    stop(&sandbox);
    assert_eq!(outcome(&worker), "abandoned");
}

#[test]
fn a_record_that_cannot_be_read_keeps_the_thread() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.write(&worker.path("run.json"), "{");
    let (stopped, _) = incomplete(&sandbox);
    let failed = stopped["not_stopped"].as_array().unwrap();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0]["ticket"], dispatcher.ticket);
    assert_eq!(failed[0]["run"], Value::Null);
    assert!(!sandbox.paseo.is_archived(ALICE));
}

#[test]
fn a_thread_that_stops_itself_has_everything_done_and_said_before_it_is_archived() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    leave_unsaved_work(&worker);
    worker.reports(1, &change("completed"));
    sandbox.github.open(PR, HEAD);
    sandbox.paseo.hold_next("archive");
    let mut stop = sandbox.atelier_as(ALICE, &["thread", "stop"]);
    let stopping = stop.stdout(Stdio::piped()).spawn().unwrap();
    wait_until(|| sandbox.paseo.is_holding("archive"));
    assert_eq!(outcome(&worker), "abandoned");
    assert_eq!(lease(&dispatcher), Value::Null);

    let error = sandbox.fail(&["thread", "replace", ALICE]);
    assert!(error.contains("replacing or stopping"), "{error}");

    sandbox.paseo.let_go("archive");
    let Output { stdout, status, .. } = stopping.wait_with_output().unwrap();
    assert!(status.success());
    let text = String::from_utf8(stdout).unwrap();
    for expected in [
        &*format!("stopped {} \"Show stale PRs\"", worker.id()),
        &*format!("{PR} stays open"),
        &*format!("kept the workspace {}", worker.workspace()),
    ] {
        assert!(text.contains(expected), "{text}");
    }
    assert!(sandbox.paseo.is_archived(ALICE));
}

#[test]
fn a_thread_is_not_stopped_while_it_is_replaced() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.paseo.hold_next("run");
    let mut replace = sandbox.atelier(&["thread", "replace", ALICE]);
    let mut replacing = replace.spawn().unwrap();
    wait_until(|| sandbox.paseo.is_holding("run"));
    let error = sandbox.fail(&STOP);
    assert!(error.contains("replacing or stopping"), "{error}");
    sandbox.paseo.let_go("run");
    replacing.wait().unwrap();
    assert_eq!(dispatcher.recorded("01").get("end"), None);
    assert!(!sandbox.paseo.is_archived(&worker.agent));
}

#[test]
fn a_thread_that_could_not_be_archived_is_said_and_archived_by_another_try() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    Worker::start(&dispatcher);
    sandbox.paseo.fail_with(Fault::Refusing("archive"));
    let (stopped, error) = incomplete(&sandbox);
    assert_eq!(stopped["not_stopped"], json!([]));
    assert!(error.contains("could not be archived"), "{error}");
    sandbox.paseo.recover_from(Fault::Refusing("archive"));
    assert_eq!(stop(&sandbox)["stopped"], json!([]));
    assert!(sandbox.paseo.is_archived(ALICE));
}

#[test]
fn only_the_work_of_the_named_thread_is_stopped_and_a_worker_is_no_thread() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let error = sandbox.fail(&["thread", "stop", &worker.agent]);
    assert!(error.contains("is a worker"), "{error}");
    let error = sandbox.fail(&["thread", "stop"]);
    assert!(error.contains("PASEO_AGENT_ID"), "{error}");
    sandbox.succeed(&["thread", "stop", BOB]);
    assert!(sandbox.paseo.is_archived(BOB));
    assert_eq!(dispatcher.recorded("01").get("end"), None);
    assert_eq!(holder(&dispatcher), ALICE);
}
