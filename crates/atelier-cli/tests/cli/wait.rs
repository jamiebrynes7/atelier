use std::fs;
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, Dispatcher, sandbox, wait_until};
use crate::github::{Fault as GitHubFault, HEAD, MERGED_AT, NEWER, OPENED_AT};
use crate::paseo::{ARCHIVED_AT, Agent, Fault, UPDATED_AT};
use crate::support::Sandbox;
use crate::waiter::{Printed, Waiter};
use crate::worker::{PR, Worker, call, change, probe, time};

const LINK: &str = "obelus://session/ob-4k2m9x";
const MINUTE: Duration = Duration::from_mins(1);
const FINISHED: &str = "2040-01-01T10:20:00Z";

fn wait(sandbox: &Sandbox) -> Value {
    let args = ["wait", "--json", "--timeout", "0s"];
    serde_json::from_str(&sandbox.succeed_as(ALICE, &args)).unwrap()
}

fn assert_nothing_new(sandbox: &Sandbox) {
    assert_eq!(wait(sandbox), json!({"ended": "timed_out", "events": []}));
}

fn delivered<'a>(dispatcher: &'a Dispatcher<'a>) -> Worker<'a> {
    let worker = Worker::start(dispatcher);
    worker.reports(1, &change("completed"));
    let sandbox = dispatcher.sandbox;
    sandbox.paseo.end_turn(&worker.agent);
    sandbox.github.open(PR, HEAD);
    assert_eq!(wait(sandbox)["events"][0]["kind"], "reported");
    worker
}

fn checked(conclusion: &str, completed_at: &str) -> Value {
    json!({
        "__typename": "CheckRun",
        "name": "flake",
        "workflowName": "CI",
        "status": "COMPLETED",
        "conclusion": conclusion,
        "startedAt": OPENED_AT,
        "completedAt": completed_at,
        "detailsUrl": "https://github.com/me/site/actions/runs/1",
    })
}

fn running() -> Value {
    let mut check = checked("", "0001-01-01T00:00:00Z");
    check["name"] = json!("flake-check");
    check["status"] = json!("QUEUED");
    check["startedAt"] = json!("0001-01-01T00:00:00Z");
    check
}

fn set_checks(sandbox: &Sandbox, head: &str, state: &str, checks: &[Value]) {
    let changes = json!({"mergeStateStatus": state, "statusCheckRollup": checks});
    sandbox.github.set(PR, head, &changes);
}

fn kinds(worker: &Worker) -> Vec<String> {
    let events = worker.events();
    let kind = |event: &Value| event["kind"].as_str().unwrap().to_owned();
    events.iter().map(kind).collect()
}

fn prompts(worker: &Worker, pending: &Value) {
    let pending = json!({"PendingPermissions": pending});
    let paseo = &worker.dispatcher.sandbox.paseo;
    paseo.change(&worker.agent, &pending);
}

fn bash_prompt() -> Value {
    json!([{"id": "one", "tool": "Bash"}])
}

fn asks_twice(worker: &Worker) {
    worker.asks(1, "question", "Which date?", None);
    prompts(worker, &bash_prompt());
    let ended = Waiter::start(worker.dispatcher.sandbox).ended();
    assert_eq!(ended, "01 request_opened, 01 permission_needed");
}

fn closes_both(worker: &Worker, minute: u8) {
    worker.calls(minute, "atelier_request_done", &json!({}));
    prompts(worker, &json!([]));
}

fn dirty_history(dispatcher: &Dispatcher) -> String {
    let path = format!("{}/history.jsonl", dispatcher.folder);
    let content = dispatcher.sandbox.read(&path);
    dispatcher.sandbox.write(&path, &format!("{content}oops\n"));
    content
}

#[test]
fn a_report_is_collected_when_the_turn_ends_and_returned_once() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &change("completed"));
    sandbox.github.open(PR, HEAD);
    assert_nothing_new(&sandbox);
    assert_eq!(worker.saved(), None);

    sandbox.paseo.end_turn(&worker.agent);
    let expected = json!({
        "ticket": dispatcher.ticket,
        "time": time(1),
        "kind": "reported",
        "run": worker.id(),
        "outcome": "completed",
        "met": 1,
        "total": 1,
    });
    assert_eq!(
        wait(&sandbox),
        json!({"ended": "events", "events": [expected]})
    );
    assert!(worker.saved().is_some());
    assert!(!sandbox.paseo.is_archived(&worker.agent));
    assert_nothing_new(&sandbox);

    let kinds = kinds(&worker);
    assert_eq!(kinds, ["pr_opened", "reported"]);
    assert_eq!(worker.events()[0]["time"], OPENED_AT);
    assert_eq!(worker.events()[0]["pr"], PR);
}

#[test]
fn a_report_that_ends_its_run_is_returned_also_after_a_wait_that_was_killed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &probe("answered"));
    sandbox.paseo.end_turn(&worker.agent);

    let killed = Waiter::start_with(&sandbox, Printed::KilledBefore, None);
    assert_eq!(killed.ended(), "01 answered");
    assert!(!sandbox.paseo.is_archived(&worker.agent));
    assert_eq!(wait(&sandbox)["events"][0]["kind"], "answered");

    let nothing = json!({"ended": "nothing_in_flight", "events": []});
    assert_eq!(wait(&sandbox), nothing);
    let text = sandbox.succeed_as(ALICE, &["wait"]);
    assert!(text.contains("nothing is in flight"), "{text}");
}

#[test]
fn a_request_that_the_last_report_closed_is_recorded_as_closed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.asks(1, "question", "Which date?", None);
    assert_eq!(wait(&sandbox)["events"][0]["kind"], "request_opened");
    worker.reports(2, &probe("answered"));
    sandbox.paseo.end_turn(&worker.agent);

    assert_eq!(Waiter::start(&sandbox).ended(), "01 answered");
    let mut kinds = kinds(&worker);
    kinds.sort();
    let expected = ["answered", "request_closed", "request_opened", "run_ended"];
    assert_eq!(kinds, expected);
}

#[test]
fn a_report_with_problems_is_returned_with_them_and_not_saved() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let mut report = change("completed");
    report.as_object_mut().unwrap().remove("summary");
    worker.reports(1, &report);
    sandbox.paseo.end_turn(&worker.agent);

    let expected = json!({
        "ticket": dispatcher.ticket,
        "time": time(1),
        "kind": "report_refused",
        "run": worker.id(),
        "problems": ["summary: is missing"],
    });
    assert_eq!(wait(&sandbox)["events"], json!([expected]));
    assert_eq!(worker.saved(), None);
    assert!(worker.events().is_empty());
    assert_nothing_new(&sandbox);

    worker.reports(2, &change("completed"));
    sandbox.github.open(PR, HEAD);
    assert_eq!(wait(&sandbox)["events"][0]["kind"], "reported");
}

#[test]
fn every_request_is_recorded_and_only_an_open_one_is_returned() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.asks(1, "question", "Which date?", None);
    worker.calls(2, "atelier_request_done", &json!({}));
    worker.asks(3, "decision", "Which colour?", None);
    worker.asks(4, "ui_check", "Look at it", Some(LINK));
    let commits = sandbox.commits();

    let opened = json!({
        "time": time(4),
        "kind": "request_opened",
        "run": worker.id(),
        "request": "ui_check",
        "ask": "Look at it",
        "link": LINK,
    });
    let mut returned = opened.clone();
    returned["ticket"] = json!(dispatcher.ticket);
    assert_eq!(wait(&sandbox)["events"], json!([returned]));

    assert_eq!(sandbox.commits(), commits + 1);
    let events = worker.events();
    assert_eq!(events.last(), Some(&opened));
    let recorded: Vec<_> = events
        .iter()
        .map(|event| {
            let [time, kind, ask] = ["time", "kind", "ask"].map(|key| event[key].as_str().unwrap());
            format!("{} {kind} {ask}", &time[14..16])
        })
        .collect();
    assert_eq!(
        recorded,
        [
            "01 request_opened Which date?",
            "02 request_closed Which date?",
            "03 request_opened Which colour?",
            "04 request_closed Which colour?",
            "04 request_opened Look at it",
        ]
    );
    assert_nothing_new(&sandbox);
    assert_eq!(sandbox.commits(), commits + 1);
}

#[test]
fn what_was_returned_as_open_is_returned_once_when_it_is_closed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    asks_twice(&worker);
    assert_nothing_new(&sandbox);
    closes_both(&worker, 2);

    let killed = Waiter::start_with(&sandbox, Printed::KilledBefore, None);
    assert_eq!(killed.ended(), "01 request_closed, 01 prompt_closed");
    let events = wait(&sandbox)["events"].clone();
    let request = json!({
        "ticket": dispatcher.ticket,
        "time": time(2),
        "kind": "request_closed",
        "run": worker.id(),
        "request": "question",
        "ask": "Which date?",
    });
    let prompt = json!({
        "ticket": dispatcher.ticket,
        "time": events[0]["time"],
        "kind": "prompt_closed",
        "run": worker.id(),
        "prompt": "permission",
        "tool": "Bash",
    });
    assert_eq!(events, json!([prompt, request]));
    assert_nothing_new(&sandbox);
    assert_eq!(kinds(&worker), ["request_opened", "request_closed"]);

    worker.asks(3, "question", "Which colour?", None);
    assert_eq!(Waiter::start(&sandbox).ended(), "01 request_opened");
    worker.calls(4, "atelier_request_done", &json!({}));
    let text = sandbox.succeed_as(ALICE, &["wait", "--timeout", "0s"]);
    let line =
        "no longer asks the user, question: Which colour?\n  the answer is in the worker's chat\n";
    assert!(text.contains(line) && text.contains(&worker.id()), "{text}");
}

#[test]
fn what_was_never_returned_as_open_closes_silently() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.asks(1, "question", "Which date?", None);
    worker.calls(2, "atelier_request_done", &json!({}));
    assert_nothing_new(&sandbox);
    assert_eq!(kinds(&worker), ["request_opened", "request_closed"]);

    worker.asks(3, "question", "Which colour?", None);
    prompts(&worker, &bash_prompt());
    let killed = Waiter::start_with(&sandbox, Printed::KilledBefore, None);
    assert_eq!(killed.ended(), "01 request_opened, 01 permission_needed");
    closes_both(&worker, 4);
    assert_nothing_new(&sandbox);
}

#[test]
fn a_replaced_request_is_not_returned_as_closed_but_one_that_was_done_is() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.asks(1, "question", "Which date?", None);
    assert_eq!(Waiter::start(&sandbox).ended(), "01 request_opened");
    worker.asks(2, "question", "Which colour?", None);
    assert_eq!(Waiter::start(&sandbox).ended(), "01 request_opened");
    worker.calls(3, "atelier_request_done", &json!({}));
    worker.asks(4, "question", "Which size?", None);
    let events = wait(&sandbox)["events"].clone();
    let events = events.as_array().unwrap().iter();
    let told: Vec<_> = events
        .map(|event| (&event["kind"], &event["ask"]))
        .collect();
    let expected = [
        (&json!("request_closed"), &json!("Which colour?")),
        (&json!("request_opened"), &json!("Which size?")),
    ];
    assert_eq!(told, expected);
    assert_nothing_new(&sandbox);
}

#[test]
fn a_request_that_replaced_one_returned_as_open_is_returned_when_it_is_closed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.asks(1, "question", "Which date?", None);
    assert_eq!(Waiter::start(&sandbox).ended(), "01 request_opened");
    worker.asks(2, "question", "Which colour?", None);
    let killed = Waiter::start_with(&sandbox, Printed::KilledBefore, None);
    assert_eq!(killed.ended(), "01 request_opened");
    worker.asks(3, "question", "Which size?", None);
    worker.calls(4, "atelier_request_done", &json!({}));
    let events = wait(&sandbox)["events"].clone();
    assert_eq!(events.as_array().unwrap().len(), 1);
    assert_eq!(events[0]["kind"], "request_closed");
    assert_eq!(events[0]["ask"], "Which size?");
    assert_nothing_new(&sandbox);
}

#[test]
fn a_report_says_by_itself_that_nothing_is_open_any_more() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    let worker = Worker::start(&dispatcher);
    asks_twice(&worker);
    closes_both(&worker, 2);
    worker.reports(3, &probe("answered"));
    assert_nothing_new(&sandbox);
    sandbox.paseo.end_turn(&worker.agent);
    assert_eq!(Waiter::start(&sandbox).ended(), "01 answered");
}

#[test]
fn a_report_hides_the_closing_of_a_prompt_that_was_still_pending_when_it_was_made() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    prompts(&worker, &bash_prompt());
    assert_eq!(Waiter::start(&sandbox).ended(), "01 permission_needed");
    worker.reports(1, &change("completed"));
    assert_nothing_new(&sandbox);
    prompts(&worker, &json!([]));
    assert_nothing_new(&sandbox);
}

#[test]
fn a_closing_outlasts_trouble_that_was_not_returned() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    asks_twice(&worker);
    closes_both(&worker, 2);
    sandbox.paseo.set(&worker.agent, Agent::Failed);
    let killed = Waiter::start_with(&sandbox, Printed::KilledBefore, None);
    assert_eq!(killed.ended(), "01 worker_failed");
    sandbox.paseo.set(&worker.agent, Agent::Running);
    let ended = Waiter::start(&sandbox).ended();
    assert_eq!(ended, "01 request_closed, 01 prompt_closed");
}

#[test]
fn a_closing_after_trouble_that_was_returned_waits_until_the_worker_goes_on() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    asks_twice(&worker);
    sandbox.paseo.set(&worker.agent, Agent::Failed);
    prompts(&worker, &bash_prompt());
    assert_eq!(Waiter::start(&sandbox).ended(), "01 worker_failed");
    closes_both(&worker, 2);
    assert_nothing_new(&sandbox);
    sandbox.paseo.set(&worker.agent, Agent::Running);
    let ended = Waiter::start(&sandbox).ended();
    assert_eq!(ended, "01 request_closed, 01 prompt_closed");
}

#[test]
fn a_prompt_that_is_pending_again_after_its_closing_was_returned_is_new() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    prompts(&worker, &bash_prompt());
    assert_eq!(Waiter::start(&sandbox).ended(), "01 permission_needed");
    prompts(&worker, &json!([]));
    assert_eq!(Waiter::start(&sandbox).ended(), "01 prompt_closed");
    prompts(&worker, &bash_prompt());
    assert_eq!(Waiter::start(&sandbox).ended(), "01 permission_needed");
}

#[test]
fn a_prompt_that_is_pending_again_after_its_worker_was_gone_is_new() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    prompts(&worker, &bash_prompt());
    assert_eq!(Waiter::start(&sandbox).ended(), "01 permission_needed");
    sandbox.paseo.set(&worker.agent, Agent::Archived);
    assert_eq!(Waiter::start(&sandbox).ended(), "01 worker_stopped");
    sandbox.paseo.set(&worker.agent, Agent::Running);
    prompts(&worker, &bash_prompt());
    assert_eq!(Waiter::start(&sandbox).ended(), "01 permission_needed");
}

#[test]
fn a_report_from_before_a_question_does_not_hide_that_it_was_closed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = delivered(&dispatcher);
    worker.asks(2, "question", "Which date?", None);
    prompts(&worker, &bash_prompt());
    let ended = Waiter::start(&sandbox).ended();
    assert_eq!(ended, "01 request_opened, 01 permission_needed");
    closes_both(&worker, 3);
    let ended = Waiter::start(&sandbox).ended();
    assert_eq!(ended, "01 request_closed, 01 prompt_closed");
}

#[test]
fn trouble_says_by_itself_that_nothing_is_open_any_more() {
    for (state, trouble) in [
        (Agent::Failed, "01 worker_failed"),
        (Agent::Archived, "01 worker_stopped"),
        (Agent::Deleted, "01 worker_stopped"),
    ] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        let worker = Worker::start(&dispatcher);
        asks_twice(&worker);
        closes_both(&worker, 2);
        sandbox.paseo.set(&worker.agent, state);
        assert_eq!(Waiter::start(&sandbox).ended(), trouble);
        if !matches!(state, Agent::Deleted) {
            sandbox.paseo.set(&worker.agent, Agent::Running);
        }
        assert_nothing_new(&sandbox);
    }
}

#[test]
fn after_an_update_only_what_is_still_seen_open_is_returned_when_it_is_closed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let file = format!(".git/atelier-waits/{ALICE}.json");
    let update = || {
        let mut notes: Value = serde_json::from_str(&sandbox.read(&file)).unwrap();
        let notes = notes.as_object_mut().unwrap();
        notes.retain(|field, _| ["returned", "seen_working"].contains(&field.as_str()));
        sandbox.write(&file, &json!(notes).to_string());
    };
    asks_twice(&worker);
    update();
    closes_both(&worker, 2);
    assert_nothing_new(&sandbox);

    worker.asks(3, "question", "Which colour?", None);
    prompts(&worker, &json!([{"id": "two", "tool": "Bash"}]));
    let ended = Waiter::start(&sandbox).ended();
    assert_eq!(ended, "01 request_opened, 01 permission_needed");
    update();
    assert_nothing_new(&sandbox);
    closes_both(&worker, 4);
    let ended = Waiter::start(&sandbox).ended();
    assert_eq!(ended, "01 request_closed, 01 prompt_closed");
}

#[test]
fn ci_is_finished_when_two_checks_in_a_row_show_the_same_result() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = delivered(&dispatcher);
    let mut waiter = Waiter::start(&sandbox);
    let passed = checked("SUCCESS", FINISHED);
    assert_eq!(waiter.check(), None);
    set_checks(&sandbox, HEAD, "BLOCKED", std::slice::from_ref(&passed));
    assert_eq!(waiter.next(), None);
    set_checks(&sandbox, HEAD, "BLOCKED", &[passed.clone(), running()]);
    assert_eq!(waiter.next(), None);
    let mut late = checked("SUCCESS", "2040-01-01T10:21:00Z");
    late["name"] = json!("flake-check");
    set_checks(&sandbox, HEAD, "CLEAN", &[passed.clone(), late.clone()]);
    assert_eq!(waiter.next(), None);
    sandbox.github.fail_with(GitHubFault::Unreachable);
    assert_eq!(waiter.next(), None);
    sandbox.github.recover();
    assert_eq!(waiter.next(), None);
    assert!(!kinds(&worker).contains(&"ci_passed".to_owned()));
    assert_eq!(waiter.next().unwrap(), "01 ci_passed");

    let expected = json!({
        "time": "2040-01-01T10:21:00Z",
        "kind": "ci_passed",
        "run": worker.id(),
        "pr": PR,
        "commit": HEAD,
        "link": format!("{PR}/checks"),
    });
    assert_eq!(worker.events().last(), Some(&expected));

    let mut waiter = Waiter::start(&sandbox);
    assert_eq!(waiter.check(), None);
    assert_eq!(waiter.next(), None);
    let failed = checked("FAILURE", "2040-01-01T10:40:00Z");
    set_checks(&sandbox, HEAD, "BLOCKED", &[passed, late, failed.clone()]);
    assert_eq!(waiter.next(), None);
    set_checks(&sandbox, NEWER, "BLOCKED", &[failed]);
    assert_eq!(waiter.next(), None);
    assert_eq!(waiter.next().unwrap(), "01 ci_failed");
    let last = worker.events().pop().unwrap();
    assert_eq!(last["commit"], NEWER);
    assert_eq!(last["link"], "https://github.com/me/site/actions/runs/1");
}

#[test]
fn an_event_that_was_recorded_first_is_returned_and_says_why_a_merge_is_blocked() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = delivered(&dispatcher);
    set_checks(&sandbox, HEAD, "BEHIND", &[checked("SUCCESS", FINISHED)]);
    let mut killed = Waiter::start_with(&sandbox, Printed::KilledBefore, None);
    assert_eq!(killed.check(), None);
    assert_eq!(killed.next().unwrap(), "01 ci_passed");
    let commits = sandbox.commits();

    let expected = json!({
        "ticket": dispatcher.ticket,
        "time": FINISHED,
        "kind": "ci_passed",
        "run": worker.id(),
        "pr": PR,
        "commit": HEAD,
        "link": format!("{PR}/checks"),
        "reason": "its branch is behind its base branch",
    });
    assert_eq!(wait(&sandbox)["events"], json!([expected]));
    assert_eq!(sandbox.commits(), commits);
    assert_nothing_new(&sandbox);

    set_checks(&sandbox, NEWER, "BEHIND", &[checked("SUCCESS", MERGED_AT)]);
    let mut killed = Waiter::start_with(&sandbox, Printed::KilledBefore, None);
    assert_eq!(killed.check(), None);
    assert_eq!(killed.next().unwrap(), "01 ci_passed");
    let text = sandbox.succeed_as(ALICE, &["wait"]);
    let expected = "not ready to merge: its branch is behind its base branch";
    assert!(text.contains(expected), "{text}");
}

#[test]
fn a_merge_or_a_close_on_github_and_a_conflict_are_returned_once() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = delivered(&dispatcher);
    sandbox
        .github
        .set(PR, HEAD, &json!({"mergeStateStatus": "DIRTY"}));
    let conflict = wait(&sandbox)["events"][0].clone();
    assert_eq!(conflict["kind"], "pr_conflict");
    assert_eq!(conflict["pr"], PR);
    assert_eq!(conflict["run"], *worker.id());
    assert_nothing_new(&sandbox);
    sandbox.github.open(PR, HEAD);
    assert_nothing_new(&sandbox);
    sandbox
        .github
        .set(PR, HEAD, &json!({"mergeStateStatus": "DIRTY"}));
    assert_eq!(wait(&sandbox)["events"][0]["kind"], "pr_conflict");

    let closed = json!({"state": "CLOSED", "closedAt": FINISHED});
    sandbox.github.set(PR, HEAD, &closed);
    assert_eq!(wait(&sandbox)["events"][0]["kind"], "pr_closed");
    assert_nothing_new(&sandbox);
    sandbox.github.merge_by_hand(PR, HEAD);
    let merged = wait(&sandbox)["events"][0].clone();
    assert_eq!(merged["kind"], "pr_merged");
    assert_eq!(merged["time"], MERGED_AT);
    assert_nothing_new(&sandbox);
    assert_eq!(
        kinds(&worker),
        ["pr_opened", "reported", "pr_closed", "pr_merged"]
    );
}

#[test]
fn a_worker_at_a_permission_prompt_is_returned_once_for_each_prompt() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    for (id, kinds) in [
        ("one", &["permission_needed"][..]),
        ("two", &["prompt_closed", "permission_needed"]),
    ] {
        prompts(&worker, &json!([{"id": id, "tool": "Bash"}]));
        let events = wait(&sandbox)["events"].clone();
        assert_eq!(events.as_array().unwrap().len(), kinds.len());
        for (event, kind) in events.as_array().unwrap().iter().zip(kinds) {
            assert_eq!(event["kind"], *kind);
            assert_eq!(event["tool"], "Bash");
            assert_eq!(event["run"], *worker.id());
        }
        assert_nothing_new(&sandbox);
    }
    assert!(worker.events().is_empty());
}

#[test]
fn a_question_in_a_prompt_is_returned_once_with_its_text() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let prompt = |id: &str| json!({"id": id, "tool": "AskUserQuestion"});
    let asks = |questions: Value| {
        let mut asked = call("", &json!({"questions": questions}), "", "running");
        asked["name"] = json!("AskUserQuestion");
        sandbox.paseo.log(&worker.agent, &asked);
    };
    let pending = |pending: Value| prompts(&worker, &pending);
    asks(json!([{"question": "Red?"}, {"question": "Large?"}, {"question": "Bold?"}]));
    asks(json!([{"question": "Tea?"}]));
    pending(json!([prompt("one"), {"id": "two", "tool": "Bash"}, prompt("three"), prompt("four")]));
    let text = sandbox.succeed_as(ALICE, &["wait", "--timeout", "0s"]);
    for line in [
        "asks the user `Red?` and 2 more questions\n  the user answers in the worker's chat\n",
        "waits for permission to use Bash\n",
        "asks the user `Tea?`\n",
        "asks the user a question\n",
    ] {
        assert!(text.contains(line), "{line} is not in: {text}");
    }
    assert_nothing_new(&sandbox);

    pending(json!([]));
    let text = sandbox.succeed_as(ALICE, &["wait", "--timeout", "0s"]);
    for line in [
        "no longer asks the user `Red?` and 2 more questions\n  how it ended is in the worker's chat\n",
        "no longer waits for permission to use Bash\n  how it ended is in the worker's chat\n",
        "no longer asks the user `Tea?`\n",
        "no longer asks the user a question\n",
    ] {
        assert!(text.contains(line), "{line} is not in: {text}");
    }
    assert_nothing_new(&sandbox);

    pending(json!([prompt("five"), prompt("six"), prompt("seven")]));
    let events = wait(&sandbox)["events"].clone();
    let asked = |question: Value, more: Value| {
        json!({
            "ticket": dispatcher.ticket,
            "time": events[0]["time"],
            "run": worker.id(),
            "kind": "question_asked",
            "question": question,
            "more": more,
        })
    };
    let expected = [
        asked(json!("Red?"), json!(2)),
        asked(json!("Tea?"), json!(0)),
        asked(Value::Null, Value::Null),
    ];
    assert_eq!(events, json!(expected));
    assert_nothing_new(&sandbox);
    assert!(worker.events().is_empty());
}

#[test]
fn a_worker_that_failed_or_is_gone_is_returned_at_once() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let [failed, archived, deleted] = [(); 3].map(|()| Worker::start_elsewhere(&dispatcher));
    for (worker, state) in [
        (&failed, Agent::Failed),
        (&archived, Agent::Archived),
        (&deleted, Agent::Deleted),
    ] {
        sandbox.paseo.set(&worker.agent, state);
    }
    let commits = sandbox.commits();

    let returned = wait(&sandbox);
    let events = returned["events"].as_array().unwrap();
    let mut kinds: Vec<_> = events
        .iter()
        .map(|event| (event["run"].clone(), event["kind"].clone()))
        .collect();
    kinds.sort_by_key(|(run, _)| run.to_string());
    assert_eq!(
        kinds,
        [
            (json!(failed.id()), json!("worker_failed")),
            (json!(archived.id()), json!("worker_stopped")),
            (json!(deleted.id()), json!("worker_stopped")),
        ]
    );
    assert_eq!(sandbox.commits(), commits + 1);
    assert_eq!(failed.events()[0]["time"], UPDATED_AT);
    assert_eq!(archived.events()[0]["time"], ARCHIVED_AT);

    let read = json!({"updatedAt": "2040-01-01T09:30:00Z"});
    sandbox.paseo.change(&failed.agent, &read);
    assert_nothing_new(&sandbox);
    assert_eq!(sandbox.commits(), commits + 1);
}

#[test]
fn a_silent_worker_has_stopped_after_twenty_minutes_awake() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let ended = json!({"updatedAt": "2040-01-01T11:55:00Z"});
    sandbox.paseo.end_turn(&worker.agent);
    sandbox.paseo.change(&worker.agent, &ended);

    let mut waiter = Waiter::start(&sandbox);
    assert_eq!(waiter.check(), None);
    waiter.pass(14 * MINUTE, Duration::ZERO);
    assert_eq!(waiter.check(), None);
    waiter.pass(MINUTE / 2, 300 * MINUTE);
    assert_eq!(waiter.check(), None);
    waiter.pass(19 * MINUTE, Duration::ZERO);
    assert_eq!(waiter.check(), None);
    waiter.pass(MINUTE, Duration::ZERO);
    assert_eq!(waiter.check().unwrap(), "01 worker_stopped");
    let expected =
        json!({"time": "2040-01-01T11:55:00Z", "kind": "worker_stopped", "run": worker.id()});
    assert_eq!(worker.events(), [expected]);

    let renamed = json!({"updatedAt": "2040-01-01T11:58:00Z"});
    sandbox.paseo.change(&worker.agent, &renamed);
    let mut waiter = Waiter::start(&sandbox);
    assert_eq!(waiter.check(), None);
    waiter.pass(60 * MINUTE, Duration::ZERO);
    assert_eq!(waiter.check(), None);

    let working = json!({"status": "running"});
    sandbox.paseo.change(&worker.agent, &working);
    assert_eq!(waiter.next(), None);
    let stopped = json!({"status": "idle", "updatedAt": "2040-01-01T13:01:00Z"});
    sandbox.paseo.change(&worker.agent, &stopped);
    waiter.pass(30 * MINUTE, Duration::ZERO);
    assert_eq!(waiter.check().unwrap(), "01 worker_stopped");
    assert_eq!(worker.events().len(), 2);
}

#[test]
fn an_idle_worker_that_has_a_reason_to_be_idle_has_not_stopped() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let asking = Worker::start_elsewhere(&dispatcher);
    let reported = delivered(&dispatcher);
    asking.asks(1, "question", "Which date?", None);
    sandbox.paseo.end_turn(&asking.agent);
    assert_eq!(Waiter::start(&sandbox).ended(), "01 request_opened");
    let mut waiter = Waiter::start(&sandbox);
    assert_eq!(waiter.check(), None);

    let messaged = json!({"lastUserMessageAt": time(5), "updatedAt": time(6)});
    sandbox.paseo.change(&reported.agent, &messaged);
    assert_eq!(waiter.next().unwrap(), "02 worker_stopped");
}

#[test]
fn changes_at_the_same_time_are_returned_together_in_one_commit() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let merged = delivered(&dispatcher);
    let asking = Worker::start_elsewhere(&dispatcher);
    let archived = Worker::start_elsewhere(&dispatcher);
    sandbox.github.merge_by_hand(PR, HEAD);
    asking.asks(2, "question", "Which date?", None);
    sandbox.paseo.set(&archived.agent, Agent::Archived);
    let commits = sandbox.commits();
    let ended = Waiter::start(&sandbox).ended();
    assert_eq!(ended, "02 request_opened, 03 worker_stopped, 01 pr_merged");
    assert_eq!(sandbox.commits(), commits + 1);
    assert_eq!(kinds(&merged).last().unwrap(), "pr_merged");
    let text = sandbox.git(&["show", "--format=%s", "--name-only", "HEAD"]);
    assert_eq!(
        text.lines().filter(|line| line.contains("history")).count(),
        1
    );
}

#[test]
fn a_thread_hears_only_of_its_own_tickets_and_a_new_one_of_what_still_holds() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.asks(1, "question", "Which date?", None);
    worker.calls(2, "atelier_request_done", &json!({}));
    worker.asks(3, "question", "Which colour?", None);
    let by_bob = || -> Value {
        let args = ["wait", "--json", "--timeout", "0s"];
        serde_json::from_str(&sandbox.succeed_as(BOB, &args)).unwrap()
    };
    assert_eq!(by_bob()["ended"], "nothing_in_flight");
    assert_eq!(wait(&sandbox)["events"].as_array().unwrap().len(), 1);

    sandbox.paseo.set(ALICE, Agent::Archived);
    sandbox.succeed_as(BOB, &["ticket", "claim", &dispatcher.ticket]);
    let events = by_bob()["events"].clone();
    assert_eq!(events.as_array().unwrap().len(), 1);
    assert_eq!(events[0]["ask"], "Which colour?");
    assert_eq!(wait(&sandbox)["ended"], "nothing_in_flight");
}

#[test]
fn a_second_wait_is_refused_until_the_first_ends_or_is_killed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    Worker::start(&dispatcher);
    let mut first = Waiter::start(&sandbox);
    assert_eq!(first.check(), None);
    let error = sandbox.fail_as(ALICE, &["wait"]);
    assert!(error.contains("already waiting"), "{error}");

    let later = Worker::start_elsewhere(&dispatcher);
    later.asks(1, "question", "Which date?", None);
    assert_eq!(first.next().unwrap(), "02 request_opened");

    let mut second = Waiter::start(&sandbox);
    assert_eq!(second.check(), None);
    second.kill();
    assert_nothing_new(&sandbox);
}

#[test]
fn an_outage_ends_the_wait_after_fifteen_minutes_awake_in_a_row() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    for source in ["Paseo", "GitHub"] {
        let fail = || match source {
            "Paseo" => sandbox.paseo.fail_with(Fault::Unreachable),
            _ => sandbox.github.fail_with(GitHubFault::Unreachable),
        };
        let recover = || match source {
            "Paseo" => sandbox.paseo.recover_from(Fault::Unreachable),
            _ => sandbox.github.recover(),
        };
        let mut waiter = Waiter::start(&sandbox);
        assert_eq!(waiter.check(), None);
        fail();
        assert_eq!(waiter.next(), None);
        waiter.pass(14 * MINUTE, Duration::ZERO);
        assert_eq!(waiter.check(), None);
        recover();
        assert_eq!(waiter.next(), None);
        fail();
        assert_eq!(waiter.next(), None);
        waiter.pass(MINUTE, 300 * MINUTE);
        assert_eq!(waiter.check(), None);
        waiter.pass(14 * MINUTE, Duration::ZERO);
        let error = waiter.check().unwrap();
        assert!(
            error.starts_with("error: gave up after 15 minutes") && error.contains(source),
            "{error}"
        );
        recover();
    }
    assert_nothing_new(&sandbox);
}

#[test]
fn an_event_is_returned_only_once_it_could_be_recorded() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.asks(1, "question", "Which date?", None);
    let hook = sandbox.path(".git/hooks/pre-commit");
    sandbox.refuse_commits();
    let mut waiter = Waiter::start(&sandbox);
    assert_eq!(waiter.check(), None);
    fs::remove_file(hook).unwrap();
    let content = dirty_history(&dispatcher);
    assert_eq!(waiter.next(), None);
    waiter.pass(16 * MINUTE, Duration::ZERO);
    let error = waiter.check().unwrap();
    assert!(error.contains(&dispatcher.ticket), "{error}");
    sandbox.write(&format!("{}/history.jsonl", dispatcher.folder), &content);
    assert_eq!(wait(&sandbox)["events"][0]["kind"], "request_opened");
}

#[test]
fn a_timeout_counts_the_time_asleep() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    Worker::start(&dispatcher);
    let mut waiter = Waiter::start_with(&sandbox, Printed::Fully, Some(115 * MINUTE));
    assert_eq!(waiter.check(), None);
    waiter.pass(MINUTE, 113 * MINUTE);
    assert_eq!(waiter.check(), None);
    waiter.pass(MINUTE, Duration::ZERO);
    assert_eq!(waiter.check().unwrap(), "timed out");
    let text = sandbox.succeed_as(ALICE, &["wait", "--timeout", "0s"]);
    assert!(text.contains("timed out"), "{text}");
}

#[test]
fn a_wait_needs_a_thread_and_a_timeout_that_is_a_duration() {
    let sandbox = sandbox();
    assert!(sandbox.fail(&["wait"]).contains("PASEO_AGENT_ID"));
    for timeout in ["soon", "-5m", "5"] {
        let argument = format!("--timeout={timeout}");
        let output = sandbox.atelier_as(ALICE, &["wait", &argument]).output();
        assert_eq!(output.unwrap().status.code(), Some(2), "{timeout}");
    }
    for timeout in ["115m", "90s", "2h"] {
        let text = sandbox.succeed_as(ALICE, &["wait", "--timeout", timeout]);
        assert!(text.contains("nothing is in flight"), "{text}");
    }
}

#[test]
fn the_text_says_what_to_do_next() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.cap_workers_at(4);
    let [asking, refused, prompted] = [(); 3].map(|()| Worker::start_elsewhere(&dispatcher));
    let reported = Worker::start(&dispatcher);
    reported.reports(1, &change("completed"));
    refused.reports(1, &json!({"outcome": "completed"}));
    for worker in [&reported, &refused] {
        sandbox.paseo.end_turn(&worker.agent);
    }
    asking.asks(1, "review", "Review the change", Some(LINK));
    let pending = json!({"PendingPermissions": [{"id": "one", "tool": "Bash"}]});
    sandbox.paseo.change(&prompted.agent, &pending);
    sandbox
        .github
        .set(PR, HEAD, &json!({"mergeStateStatus": "DIRTY"}));
    let text = sandbox.succeed_as(ALICE, &["wait"]);
    for part in [
        &format!("{}: run {} reported", dispatcher.ticket, reported.id()),
        "1 of 1 criteria met",
        &format!("atelier run show {}", reported.id()),
        LINK,
        "pr: is missing",
        "permission to use Bash",
        &format!("{PR} conflicts"),
    ] {
        assert!(text.contains(part), "{part} is not in: {text}");
    }
}

#[test]
fn a_history_shows_what_is_not_recorded_yet_without_recording_it() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.asks(1, "question", "Which date?", None);
    let args = ["ticket", "history", &dispatcher.ticket];
    let last = || {
        let history = sandbox.json(&args);
        assert_eq!(history["unreachable"], json!([]));
        history["events"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone()
    };
    let commits = sandbox.commits();
    assert_eq!(last()["ask"], "Which date?");
    assert_eq!(last()["recorded"], false);
    assert!(sandbox.succeed(&args).contains("(not recorded yet)"));
    assert_eq!(sandbox.commits(), commits);

    wait(&sandbox);
    assert_eq!(last()["recorded"], true);
    assert!(!sandbox.succeed(&args).contains("not recorded"));

    sandbox.paseo.fail_with(Fault::Unreachable);
    let output = sandbox.atelier(&[&args[..], &["--json"]].concat()).output();
    let output = output.unwrap();
    assert!(output.status.success());
    let history: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(history["unreachable"][0]["source"], "paseo");
    let reason = history["unreachable"][0]["reason"].as_str().unwrap();
    assert!(reason.contains("DAEMON_UNREACHABLE"), "{reason}");
    let warning = String::from_utf8(output.stderr).unwrap();
    assert!(warning.contains("may be missing"), "{warning}");
}

#[test]
fn a_history_shows_ci_only_once_no_late_check_is_likely() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    let shows_ci = |finished: Timestamp| {
        let check = checked("SUCCESS", &finished.to_string());
        set_checks(&sandbox, HEAD, "CLEAN", &[check]);
        let history = sandbox.json(&["ticket", "history", &dispatcher.ticket]);
        let events = history["events"].as_array().unwrap().iter();
        events.clone().any(|event| event["kind"] == "ci_passed")
    };
    assert!(!shows_ci(Timestamp::now()));
    assert!(shows_ci(Timestamp::now() - SignedDuration::from_mins(1)));
}

#[test]
fn a_run_that_cannot_be_read_is_not_mistaken_for_nothing_in_flight() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.write(&worker.path("run.json"), "{");
    assert_nothing_new(&sandbox);
}

#[test]
fn a_ticket_that_cannot_be_read_is_still_held_and_forgets_nothing() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.asks(1, "question", "Which date?", None);
    assert_eq!(wait(&sandbox)["events"][0]["kind"], "request_opened");
    let other = sandbox.json(&["ticket", "add", "Another", "--kind", "probe"]);
    let other = other["id"].as_str().unwrap().to_owned();
    sandbox.succeed(&["ticket", "criterion", "add", &other, "It works"]);
    sandbox.succeed(&["ticket", "ready", &other]);
    sandbox.succeed_as(ALICE, &["ticket", "claim", &other]);
    let mut start = vec!["run", "start", &other, "--repo", "site"];
    start.extend(["--context", "context.md", "--json"]);
    let started: Value = serde_json::from_str(&sandbox.succeed_as(ALICE, &start)).unwrap();

    let path = format!("{}/ticket.md", dispatcher.folder);
    let content = sandbox.read(&path);
    sandbox.write(&path, "<<<<<<< HEAD\n");
    let its_worker = Worker {
        dispatcher: &dispatcher,
        number: "01".to_owned(),
        agent: started["worker"]["agent"].as_str().unwrap().to_owned(),
    };
    its_worker.reports(2, &probe("answered"));
    sandbox.paseo.end_turn(&its_worker.agent);
    let events = wait(&sandbox)["events"].clone();
    assert_eq!(events.as_array().unwrap().len(), 1);
    assert_eq!(events[0]["ticket"], other);

    let args = ["wait", "--json", "--timeout", "0s"];
    let output = sandbox.atelier_as(ALICE, &args).output().unwrap();
    let waited: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(waited["ended"], "timed_out");
    let warning = String::from_utf8(output.stderr).unwrap();
    assert!(warning.contains(&dispatcher.ticket), "{warning}");

    sandbox.write(&path, &content);
    assert_nothing_new(&sandbox);
}

#[test]
fn a_worker_that_wakes_while_it_is_looked_at_has_not_stopped() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.paseo.end_turn(&worker.agent);
    sandbox.paseo.pause("logs");
    let mut waiter = Waiter::start(&sandbox);
    wait_until(|| sandbox.paseo.was_asked_to("logs"));
    sandbox.paseo.set(&worker.agent, Agent::Running);
    sandbox.paseo.resume("logs");
    assert_eq!(waiter.check(), None);
    assert!(worker.events().is_empty());
}

#[test]
fn an_outage_that_goes_on_is_shown_when_the_wait_ends() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    let asking = Worker::start_elsewhere(&dispatcher);
    sandbox.github.fail_with(GitHubFault::Unreachable);
    for ended in ["timed_out", "events"] {
        let args = ["wait", "--json", "--timeout", "0s"];
        let output = sandbox.atelier_as(ALICE, &args).output().unwrap();
        let waited: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(waited["ended"], ended);
        let warning = String::from_utf8(output.stderr).unwrap();
        assert!(warning.contains(&format!("GitHub, for {PR}")), "{warning}");
        asking.asks(1, "question", "Which date?", None);
    }
}

#[test]
fn a_report_that_is_replaced_while_it_is_looked_at_is_left_to_the_next_check() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &probe("answered"));
    sandbox.paseo.end_turn(&worker.agent);
    sandbox.paseo.pause("ls");
    let mut waiter = Waiter::start(&sandbox);
    wait_until(|| sandbox.paseo.was_asked_to("ls"));
    worker.reports(2, &probe("answered"));
    sandbox.paseo.resume("ls");
    assert_eq!(waiter.check(), None);
    assert_eq!(worker.saved(), None);
    assert_eq!(waiter.next().unwrap(), "01 answered");
}

#[test]
fn a_damaged_ticket_of_another_thread_hides_no_events() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let other = sandbox.add("Another");
    sandbox.write(&other.path, "<<<<<<< HEAD\n");
    let history = sandbox.path(&other.history_path());
    fs::remove_file(&history).unwrap();
    fs::create_dir(&history).unwrap();
    worker.asks(1, "question", "Which date?", None);
    assert_eq!(wait(&sandbox)["events"][0]["kind"], "request_opened");
}
