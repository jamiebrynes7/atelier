use std::process::Stdio;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, Dispatcher, sandbox, wait_until};
use crate::paseo::{Agent, Fault};
use crate::support::stderr_of_refused;
use crate::worker::{PR, Worker, at, call, change, probe, time};

const LINK: &str = "obelus://session/ob-4k2m9x";

#[test]
fn a_report_is_saved_whatever_became_of_the_worker_and_whatever_follows_it() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    for (kind, report) in [
        ("change", change("completed")),
        ("probe", probe("answered")),
    ] {
        for state in [Agent::Closed, Agent::Archived] {
            let dispatcher = dispatcher.another();
            let worker = Worker::start(&dispatcher, kind);
            worker.reports(1, &report);
            let bash = json!({
                "type": "tool_call",
                "name": "Bash",
                "detail": {"type": "shell", "command": "echo", "output": "atelier_report"},
                "status": "completed",
            });
            sandbox.paseo.log(&worker.agent, &bash);
            sandbox.paseo.set(&worker.agent, state);

            let collected = worker.collect();

            let expected = at(1, report.clone());
            assert_eq!(worker.saved().unwrap(), expected);
            assert_eq!(collected["report"], expected);
            assert_eq!(collected["changed"], true);
            assert_eq!(collected["id"], *worker.id());
            assert_eq!(worker.show()["report"], expected);
        }
    }
}

#[test]
fn a_change_is_recorded_with_its_criteria_in_one_commit_and_stays_open() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let criterion = [
        "ticket",
        "criterion",
        "add",
        &dispatcher.ticket,
        "Oldest first",
    ];
    sandbox.succeed(&criterion);
    let worker = Worker::start(&dispatcher, "change");
    let mut report = change("completed");
    let unmet = json!({"id": "c2", "met": false, "reason": "No dates"});
    report["criteria"].as_array_mut().unwrap().push(unmet);
    worker.reports(1, &report);
    let commits = sandbox.commits();

    assert_eq!(worker.collect().get("end"), None);

    let reported = json!({
        "time": time(1),
        "kind": "reported",
        "run": worker.id(),
        "outcome": "completed",
        "met": 1,
        "total": 2,
    });
    assert_eq!(worker.events(), [reported]);
    assert_eq!(sandbox.commits(), commits + 1);
    let folder = &dispatcher.folder;
    let files = [
        format!("{folder}/history.jsonl"),
        worker.path("report.json"),
    ];
    assert_eq!(sandbox.files_in_last_commit(), files);
    assert_eq!(sandbox.show(&dispatcher.ticket)["status"], "ready");
    let text = sandbox.succeed(&["ticket", "history", &dispatcher.ticket]);
    assert!(text.contains("completed, 1 of 2 criteria met"), "{text}");
}

#[test]
fn a_report_that_settles_the_run_ends_it() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    for (kind, report, event) in [
        ("change", change("rejected"), "reported"),
        ("change", change("failed"), "reported"),
        ("probe", probe("answered"), "answered"),
        ("probe", probe("failed"), "answered"),
    ] {
        let outcome = &report["outcome"];
        let dispatcher = dispatcher.another();
        let worker = Worker::start(&dispatcher, kind);
        worker.reports(1, &report);

        let end = json!({"at": time(1), "outcome": outcome});
        assert_eq!(worker.collect()["end"], end);

        assert_eq!(dispatcher.recorded(&worker.number)["end"], end);
        let events = worker.events();
        assert_eq!(events[0]["kind"], event);
        assert_eq!(events[0].get("answer"), report.get("answer"));
        let ended = json!({
            "time": time(1),
            "kind": "run_ended",
            "run": worker.id(),
            "outcome": outcome,
        });
        assert_eq!(events[1..], [ended]);
        let folder = &dispatcher.folder;
        let mut files = vec![
            format!("{folder}/history.jsonl"),
            worker.path("report.json"),
            worker.path("run.json"),
        ];
        let is_rejected = outcome == "rejected";
        if is_rejected {
            files.push(format!("{folder}/ticket.md"));
        }
        assert_eq!(sandbox.files_in_last_commit(), files);
        let status = if is_rejected { "draft" } else { "ready" };
        assert_eq!(dispatcher.status(), status);
    }
}

#[test]
fn a_saved_report_frees_the_slot() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.cap_workers_at(1);
    for (kind, report) in [
        ("change", change("completed")),
        ("change", change("rejected")),
        ("probe", probe("answered")),
    ] {
        let (dispatcher, next) = (dispatcher.another(), dispatcher.another());
        let worker = Worker::start(&dispatcher, kind);
        worker.reports(1, &report);
        let error = next.fail("probe", &[]);
        assert!(error.contains("at its cap of 1"), "{error}");
        worker.collect();
    }
    dispatcher.start("probe", &[]);
}

#[test]
fn a_report_that_fails_the_check_is_not_saved_and_every_problem_is_named() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    worker.reports(1, &change("completed"));
    let mut report = change("completed");
    report["pr"] = json!("https://github.com/me/other/pull/41");
    report["criteria"] = json!([{"id": "c2", "met": false}]);
    report.as_object_mut().unwrap().remove("summary");
    worker.reports(2, &report);

    let error = worker.refused();

    for problem in [
        "pr: must be a pull request of me/site",
        "summary: is missing",
        "criteria[0].reason: is missing",
        "criteria: c1 is missing",
        "criteria: c2 is not a criterion of this run",
    ] {
        assert!(error.contains(problem), "{problem} is not in: {error}");
    }
    assert_eq!(worker.saved(), None);
    assert!(worker.events().is_empty());
}

#[test]
fn fields_the_cli_does_not_know_are_ignored_with_a_warning() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "probe");
    let mut report = probe("answered");
    report["mood"] = json!("good");
    worker.reports(1, &report);
    let collect = sandbox.atelier(&["run", "collect", &worker.id()]).output();
    let output = collect.unwrap();
    assert!(output.status.success());
    let warning = String::from_utf8(output.stderr).unwrap();
    assert!(
        warning.contains("ignored") && warning.contains("mood"),
        "{warning}"
    );
    assert_eq!(worker.saved().unwrap(), at(1, probe("answered")));
}

#[test]
fn a_newer_valid_report_replaces_the_saved_one_until_the_run_ends() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    worker.reports(1, &change("completed"));
    worker.collect();
    worker.reports(2, &json!({}));
    worker.refused();
    assert_eq!(worker.saved().unwrap(), at(1, change("completed")));

    worker.reports(3, &change("completed"));
    assert_eq!(worker.collect()["changed"], true);
    assert_eq!(worker.saved().unwrap(), at(3, change("completed")));
    worker.reports(4, &change("failed"));
    worker.collect();
    worker.reports(5, &change("completed"));

    assert_eq!(worker.collect()["changed"], false);

    assert_eq!(worker.saved().unwrap(), at(4, change("failed")));
    assert_eq!(dispatcher.recorded("01")["end"]["outcome"], "failed");
    let kinds = worker.events();
    let kinds: Vec<_> = kinds.iter().map(|event| &event["kind"]).collect();
    assert_eq!(kinds, ["reported", "reported", "reported", "run_ended"]);
}

#[test]
fn collecting_the_same_report_again_changes_nothing() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    for (kind, report) in [
        ("change", change("completed")),
        ("probe", probe("answered")),
    ] {
        let dispatcher = dispatcher.another();
        let worker = Worker::start(&dispatcher, kind);
        worker.reports(1, &report);
        let first = worker.collect();
        let commits = sandbox.commits();

        let mut again = worker.collect();

        assert_eq!(again["changed"], false);
        again["changed"] = json!(true);
        assert_eq!(again, first);
        let text = sandbox.succeed(&["run", "collect", &worker.id()]);
        assert!(text.starts_with("nothing "), "{text}");
        assert_eq!(sandbox.commits(), commits);
    }
}

#[test]
fn collecting_at_the_same_time_records_a_report_once() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    worker.reports(1, &change("completed"));
    let collects: Vec<_> = (0..4)
        .map(|_| {
            let mut collect = sandbox.atelier(&["run", "collect", &worker.id()]);
            collect.stdout(Stdio::null()).spawn().unwrap()
        })
        .collect();
    for mut collect in collects {
        assert!(collect.wait().unwrap().success());
    }
    assert_eq!(worker.events().len(), 1);
}

#[test]
fn a_run_that_ends_while_its_chat_is_read_is_returned_as_ended() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "probe");
    worker.reports(1, &probe("answered"));
    sandbox.paseo.pause("logs");
    let mut collect = sandbox.atelier(&["run", "collect", &worker.id(), "--json"]);
    let collect = collect.stdout(Stdio::piped()).spawn().unwrap();
    wait_until(|| sandbox.paseo.was_asked_to("logs"));

    let end = json!({"at": time(1), "outcome": "answered"});
    let mut run = dispatcher.recorded(&worker.number);
    run["end"] = end.clone();
    sandbox.write(&worker.path("run.json"), &run.to_string());
    let report = at(1, probe("answered"));
    sandbox.write(&worker.path("report.json"), &report.to_string());
    sandbox.paseo.resume("logs");

    let output = collect.wait_with_output().unwrap();
    let collected: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(collected["end"], end);
    assert_eq!(collected["changed"], false);
}

#[test]
fn without_a_report_collecting_says_why() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "probe");
    let refused = call("atelier_report", &probe("answered"), "Refused.", "failed");
    sandbox.paseo.log(&worker.agent, &refused);
    assert!(worker.refused().contains("has not reported"));

    sandbox.paseo.set(&worker.agent, Agent::Deleted);
    let error = worker.refused();
    assert!(error.contains("deleted from Paseo"), "{error}");

    dispatcher.end("01", "abandoned");
    sandbox.paseo.fail_with(Fault::Refusing("run"));
    dispatcher.fail("probe", &[]);
    let error = sandbox.fail(&["run", "collect", &dispatcher.run_id("02")]);
    assert!(
        error.contains("ended as failed without a report"),
        "{error}"
    );
    let error = sandbox.fail(&["run", "collect", &dispatcher.run_id("09")]);
    assert!(error.contains("no run has the id"), "{error}");
}

#[test]
fn what_the_worker_really_got_is_recorded_after_the_start_or_with_the_report() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let got = |number: &str| {
        let worker = dispatcher.recorded(number)["worker"].clone();
        ["provider", "model", "permission_mode"].map(|field| worker[field].clone())
    };
    let everything = [json!("claude"), json!("large"), json!("auto")];
    let first = Worker::start(&dispatcher, "change");
    assert_eq!(got("01"), everything);
    first.abandon();

    sandbox.paseo.fail_with(Fault::Vague);
    let worker = Worker::start(&dispatcher, "change");
    assert_eq!(got("02"), [json!("claude"), Value::Null, Value::Null]);
    sandbox
        .paseo
        .report_settings(&worker.agent, "large", "auto");
    worker.reports(1, &change("completed"));
    worker.collect();
    assert_eq!(got("02"), everything);
    let files = sandbox.files_in_last_commit();
    assert!(files.contains(&worker.path("run.json")), "{files:?}");
}

#[test]
fn a_dispatch_does_not_wait_for_what_the_worker_got() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    for fault in [None, Some(Fault::Refusing("inspect"))] {
        let dispatcher = dispatcher.another();
        match fault {
            None => sandbox.paseo.pause("inspect"),
            Some(fault) => {
                sandbox.paseo.resume("inspect");
                sandbox.paseo.fail_with(fault);
            }
        }
        dispatcher.start("probe", &[]);
        let worker = &dispatcher.recorded("01")["worker"];
        assert_eq!(worker.as_object().unwrap().len(), 2, "{worker}");
    }
}

#[test]
fn the_open_requests_of_active_runs_are_listed_with_where_to_answer() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let [asking, chatting] =
        ["change", "probe"].map(|kind| Worker::start_elsewhere(&dispatcher, kind));
    let reported = Worker::start(&dispatcher, "change");
    reported.asks(1, "question", "Is it over?", None);
    reported.reports(2, &change("completed"));
    reported.collect();
    reported.asks(3, "question", "Anything else?", None);
    asking.asks(5, "review", "Review the change", Some(LINK));
    chatting.asks(4, "decision", "Which date?", None);

    assert_eq!(
        sandbox.json(&["run", "requests"]),
        json!({
            "requests": [
                {
                    "run": chatting.id(),
                    "agent": chatting.agent,
                    "kind": "decision",
                    "ask": "Which date?",
                    "link": null,
                    "requested_at": time(4),
                },
                {
                    "run": asking.id(),
                    "agent": asking.agent,
                    "kind": "review",
                    "ask": "Review the change",
                    "link": LINK,
                    "requested_at": time(5),
                },
            ],
            "unreadable": [],
        })
    );
    let text = sandbox.succeed(&["run", "requests"]);
    for part in [
        "review: Review the change",
        LINK,
        &format!("in the worker's chat, agent {}", chatting.agent),
    ] {
        assert!(text.contains(part), "{part} is not in: {text}");
    }
    let request = &reported.show()["request"];
    assert_eq!(request["ask"], "Anything else?");
}

#[test]
fn a_request_is_listed_until_it_is_done_replaced_or_followed_by_a_report() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    let asked = || {
        let listed = sandbox.json(&["run", "requests"]);
        let requests = listed["requests"].as_array().unwrap().iter();
        let asks: Vec<_> = requests.map(|open| open["ask"].clone()).collect();
        assert_eq!(asks.first().unwrap_or(&Value::Null), &{
            let shown = worker.show();
            shown["request"]["ask"].clone()
        });
        asks
    };
    assert!(asked().is_empty());
    worker.asks(1, "question", "First?", None);
    assert_eq!(asked(), ["First?"]);
    worker.asks(2, "review", "Second?", Some(LINK));
    assert_eq!(asked(), ["Second?"]);
    worker.calls(3, "atelier_request_done", &json!({}));
    assert!(asked().is_empty());
    worker.asks(4, "question", "Third?", None);
    worker.reports(5, &change("completed"));
    assert!(asked().is_empty());
}

#[test]
fn a_chat_that_cannot_be_read_does_not_hide_the_other_requests() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let [deleted, damaged, asking] =
        ["probe", "probe", "change"].map(|kind| Worker::start_elsewhere(&dispatcher, kind));
    asking.asks(1, "question", "Which date?", None);
    sandbox.paseo.set(&deleted.agent, Agent::Deleted);
    sandbox.write(&damaged.path("run.json"), "{");

    let output = sandbox.atelier(&["run", "requests", "--json"]).output();
    let output = output.unwrap();
    let listed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(listed["requests"][0]["ask"], "Which date?");
    let unreadable = listed["unreadable"].as_array().unwrap();
    assert_eq!(unreadable.len(), 2);
    let error = stderr_of_refused(output);
    for run in [deleted.id(), damaged.id()] {
        assert!(unreadable.iter().any(|entry| entry["run"] == *run));
        assert!(error.contains(&run), "{error}");
    }

    let shown = deleted.show();
    assert_eq!(shown["request"], Value::Null);
    let reason = shown["request_error"].as_str().unwrap();
    assert!(reason.contains("deleted"), "{reason}");
}

#[test]
fn all_chats_are_read_at_the_same_time() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let kinds = ["probe", "probe", "change"];
    let workers = kinds.map(|kind| Worker::start_elsewhere(&dispatcher, kind));
    sandbox.paseo.pause("logs");
    let mut requests = sandbox.atelier(&["run", "requests"]);
    let mut requests = requests.stdout(Stdio::null()).spawn().unwrap();
    wait_until(|| {
        let was_read = |worker: &Worker| {
            let command = format!("logs {}", worker.agent);
            sandbox.paseo.was_asked_to(&command)
        };
        workers.iter().all(was_read)
    });
    sandbox.paseo.resume("logs");
    assert!(requests.wait().unwrap().success());
}

#[test]
fn a_run_is_shown_with_its_report_and_a_newer_request() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    let shown = worker.show();
    assert_eq!(shown["report"], Value::Null);
    assert_eq!(shown["request"], Value::Null);
    assert_eq!(shown.get("request_error"), None);

    let mut report = change("completed");
    report["decisions"] = json!(["Kept it small\nand simple"]);
    worker.reports(1, &report);
    worker.collect();
    worker.asks(2, "review", "Look again", Some(LINK));
    let commits = sandbox.commits();
    let text = sandbox.succeed_as(ALICE, &["run", "show", &worker.id()]);
    for part in [
        PR,
        LINK,
        "review: Look again",
        "c1  met: The test `stale`",
        "- Kept it small\n    and simple",
        "Icons: They need a designer",
        "model:       large",
    ] {
        assert!(text.contains(part), "{part} is not in: {text}");
    }
    assert_eq!(sandbox.commits(), commits);
}
