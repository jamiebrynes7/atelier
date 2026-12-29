use std::process::Stdio;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, Dispatcher, sandbox, wait_until};
use crate::github::{self, HEAD};
use crate::paseo::{Agent, Fault};
use crate::support::stderr_of_refused;
use crate::worker::{PR, Worker, change, time};

fn delivered<'a>(dispatcher: &'a Dispatcher<'a>) -> Worker<'a> {
    let worker = Worker::start(dispatcher, "change");
    worker.reports(1, &change("completed"));
    worker.collect();
    let sandbox = dispatcher.sandbox;
    sandbox.paseo.end_turn(&worker.agent);
    sandbox.github.open(PR, HEAD);
    worker
}

fn refused(worker: &Worker, thread: &str) -> String {
    let sandbox = worker.dispatcher.sandbox;
    let commits = sandbox.commits();
    let id = worker.id();
    let end = ["run", "end", &id, "--as", "abandoned", "--reason", "Enough"];
    let error = sandbox.fail_as(thread, &end);
    assert_eq!(sandbox.commits(), commits);
    error
}

#[test]
fn a_run_is_abandoned_with_those_it_continued_and_the_ticket_stays_as_it_is() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = delivered(&dispatcher);
    let second = first.continued("ci", &[]);
    sandbox.paseo.end_turn(&second.agent);
    let commits = sandbox.commits();

    let ended = dispatcher.end("02", "abandoned");

    assert_eq!(ended["also_ended"], json!([first.id()]));
    assert_eq!(ended["ticket_status"], "ready");
    assert_eq!(ended["open_pull_request"], PR);
    assert_eq!(sandbox.commits(), commits + 1);
    for number in ["01", "02"] {
        let end = &dispatcher.recorded(number)["end"];
        let expected = json!({"at": end["at"], "outcome": "abandoned", "reason": "Enough"});
        assert_eq!(*end, expected);
    }
    let folder = &dispatcher.folder;
    let files = ["history.jsonl", "runs/01/run.json", "runs/02/run.json"];
    let files = files.map(|file| format!("{folder}/{file}"));
    assert_eq!(sandbox.files_in_last_commit(), files);
    let ends = dispatcher.run_events();
    let ends = ends.iter().filter(|event| event["kind"] == "run_ended");
    assert_eq!(ends.count(), 2);
    let shown = sandbox.succeed(&["run", "show", &second.id()]);
    assert!(shown.contains("reason:      Enough"), "{shown}");
    assert!(!sandbox.paseo.is_archived(&second.agent));
    assert!(sandbox.github.merges().is_empty());

    let error = refused(&second, ALICE);
    assert!(error.contains("already ended, as abandoned"), "{error}");
}

#[test]
fn a_rejected_run_makes_its_ticket_a_draft_by_hand_or_by_report() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    for by_hand in [true, false] {
        let dispatcher = dispatcher.another();
        let first = delivered(&dispatcher);
        let accept = ["ticket", "accept", &dispatcher.ticket, "--checked", HEAD];
        sandbox.succeed_as(ALICE, &accept);
        let second = first.continued("gap", &[]);
        sandbox.paseo.end_turn(&second.agent);
        let commits = sandbox.commits();
        match by_hand {
            true => {
                let ended = dispatcher.end("02", "rejected");
                assert_eq!(ended["ticket_status"], "draft");
                assert_eq!(ended["also_ended"], json!([first.id()]));
            }
            false => {
                second.reports(2, &change("rejected"));
                second.collect();
            }
        }
        assert_eq!(sandbox.commits(), commits + 1);
        let ends = ["01", "02"].map(|number| dispatcher.recorded(number)["end"].clone());
        for end in &ends {
            assert_eq!(end["outcome"], "rejected");
            assert_eq!(end.get("reason").is_some(), by_hand);
        }
        assert_eq!(dispatcher.status(), "draft");
        assert_eq!(sandbox.show(&dispatcher.ticket)["review"], Value::Null);
        let changes = sandbox.status_changes(&dispatcher.ticket);
        assert_eq!(changes.last().unwrap(), &("ready".into(), "draft".into()));
        let events = first.events();
        let ended = events.iter().find(|event| event["kind"] == "run_ended");
        assert_eq!(ended.unwrap()["outcome"], "rejected");
    }
}

#[test]
fn a_report_that_rejects_leaves_a_closed_ticket_closed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    sandbox.succeed_as(ALICE, &["ticket", "scrap", &dispatcher.ticket]);
    worker.reports(1, &change("rejected"));
    assert_eq!(worker.collect()["end"]["at"], time(1));
    assert_eq!(dispatcher.status(), "scrapped");
}

#[test]
fn a_run_is_ended_only_by_its_thread_and_between_turns() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    let error = refused(&worker, ALICE);
    assert!(
        error.contains("has not ended") && error.contains(&worker.agent),
        "{error}"
    );
    sandbox.paseo.end_turn(&worker.agent);
    let error = refused(&worker, BOB);
    assert!(error.contains("leased by thread"), "{error}");
    let continued = worker.continued("gone", &[]);
    let error = refused(&continued, ALICE);
    assert!(error.contains("has not ended"), "{error}");
    sandbox.paseo.set(&continued.agent, Agent::Deleted);
    dispatcher.end("02", "abandoned");
}

#[test]
fn a_run_that_another_one_continues_is_ended_with_that_one() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = delivered(&dispatcher);
    let second = first.continued("ci", &[]);
    let error = refused(&first, ALICE);
    assert!(error.contains(&second.id()), "{error}");
}

#[test]
fn an_older_run_of_a_line_is_not_ended_or_continued_while_a_later_one_is_open() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = delivered(&dispatcher);
    let second = first.continued("ci", &[]);
    sandbox.paseo.end_turn(&second.agent);
    let third = second.continued("gone", &[]);
    sandbox.paseo.end_turn(&third.agent);
    assert_eq!(dispatcher.recorded("02")["end"]["outcome"], "abandoned");
    let error = refused(&first, ALICE);
    assert!(error.contains(&third.id()), "{error}");
    let id = first.id();
    let error = sandbox.fail_as(ALICE, &dispatcher.continuing(&id, "ci"));
    assert!(error.contains(&third.id()), "{error}");
}

#[test]
fn a_report_that_is_not_saved_is_collected_before_the_run_is_ended() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    worker.reports(1, &change("rejected"));
    sandbox.paseo.end_turn(&worker.agent);
    let error = refused(&worker, ALICE);
    assert!(error.contains("collect it first"), "{error}");
}

#[test]
fn a_run_that_is_ended_during_its_dispatch_gets_no_worker() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = delivered(&dispatcher);
    let id = first.id();
    sandbox.paseo.pause("run");
    let commits = sandbox.commits();
    let mut start = sandbox.atelier_as(ALICE, &dispatcher.continuing(&id, "ci"));
    let start = start.stdout(Stdio::piped()).stderr(Stdio::piped());
    let start = start.spawn().unwrap();
    wait_until(|| sandbox.commits() > commits);
    dispatcher.end("02", "abandoned");
    sandbox.paseo.resume("run");

    let error = stderr_of_refused(start.wait_with_output().unwrap());

    assert!(error.contains("already ended, as abandoned"), "{error}");
    let run = dispatcher.recorded("02");
    assert_eq!(run["end"]["outcome"], "abandoned");
    assert_eq!(run["end"]["reason"], "Enough");
    assert_eq!(run["end"]["failed_dispatch"]["step"], "record_worker");
    assert_eq!(run.get("worker"), None);
    for agent in sandbox.paseo.agents_in_workspaces() {
        assert_eq!(sandbox.paseo.is_archived(&agent), agent != first.agent);
    }
    assert_eq!(dispatcher.recorded("01").get("end"), None);
}

#[test]
fn a_dispatch_that_was_interrupted_is_ended_and_the_earlier_run_goes_on() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = delivered(&dispatcher);
    let id = first.id();
    sandbox.paseo.pause("run");
    let commits = sandbox.commits();
    let mut start = sandbox.atelier_as(ALICE, &dispatcher.continuing(&id, "ci"));
    let mut start = start.spawn().unwrap();
    wait_until(|| sandbox.commits() > commits);
    start.kill().unwrap();
    start.wait().unwrap();
    sandbox.paseo.fail_with(Fault::Refusing("run"));
    sandbox.paseo.resume("run");
    sandbox.paseo.recover_from(Fault::Refusing("run"));

    let ended = dispatcher.end("02", "abandoned");

    assert_eq!(ended["also_ended"], json!([]));
    assert_eq!(dispatcher.recorded("01").get("end"), None);
    first.continued("ci", &[]);
}

#[test]
fn only_a_pr_that_may_still_be_open_is_named() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let text_of = |change: &dyn Fn()| {
        let dispatcher = dispatcher.another();
        let worker = delivered(&dispatcher);
        change();
        let id = worker.id();
        let end = ["run", "end", &id, "--as", "abandoned", "--reason", "Enough"];
        let output = sandbox.atelier_as(ALICE, &end).output().unwrap();
        assert!(output.status.success());
        [output.stdout, output.stderr].map(|out| String::from_utf8(out).unwrap())
    };
    let not_closed = format!("{PR} was not closed");
    let [text, _] = text_of(&|| {});
    assert!(text.contains(&not_closed), "{text}");
    let closed = json!({"state": "CLOSED", "closedAt": "2041-01-01T10:00:00Z"});
    let [text, _] = text_of(&|| sandbox.github.set(PR, HEAD, &closed));
    assert!(!text.contains(PR), "{text}");
    let [text, warning] = text_of(&|| sandbox.github.fail_with(github::Fault::Unreachable));
    assert!(text.contains(&not_closed), "{text}");
    assert!(
        warning.contains("may have been closed already"),
        "{warning}"
    );
    sandbox.github.recover();
    let dispatcher = dispatcher.another();
    delivered(&dispatcher);
    sandbox.github.fail_with(github::Fault::Unreachable);
    let ended = dispatcher.end("01", "abandoned");
    assert_eq!(ended["open_pull_request"], Value::Null);
    let error = &ended["unchecked_pull_request"];
    assert_eq!(error["url"], PR);
    assert!(error["error"].is_string(), "{error}");
}
