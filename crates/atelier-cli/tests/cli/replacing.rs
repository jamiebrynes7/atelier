use std::process::Stdio;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, CONTEXT, Dispatcher, STUDIO, sandbox, wait_until};
use crate::github::{Fault as GitHubFault, HEAD};
use crate::paseo::{ARCHIVED_AT, Agent, Fault};
use crate::reconcile::trouble_shape;
use crate::support::{Sandbox, shape_of, stderr_of_refused, stdout_of};
use crate::worker::{PR, Worker, change, probe};

const WORKSPACE: &str = "wks_studio";
const TITLE: &str = "Board of PRs";

fn studio() -> Sandbox {
    let sandbox = sandbox();
    let root = sandbox.path("");
    sandbox.paseo.add_workspace(WORKSPACE, &root);
    let settings = json!({
        "Name": TITLE,
        "Provider": "codex",
        "Model": "small",
        "Thinking": "high",
        "Mode": "plan",
        "AvailableModes": [{"id": "plan"}],
        "workspaceId": WORKSPACE,
    });
    sandbox.paseo.change(ALICE, &settings);
    sandbox
}

fn contract() -> Value {
    serde_json::from_str(include_str!("../../../../plugin/contract.json")).unwrap()
}

fn archive(sandbox: &Sandbox, thread: &str) {
    let archived = json!({"Archived": true, "archivedAt": ARCHIVED_AT, "Status": "closed"});
    sandbox.paseo.change(thread, &archived);
}

fn reconcile(sandbox: &Sandbox) -> Value {
    sandbox.json(&["reconcile"])
}

fn replacement(reconciled: &Value) -> String {
    let corrected = reconciled["corrected"].as_array().unwrap();
    let mut replaced = corrected
        .iter()
        .filter(|entry| entry["correction"] == "thread_replaced");
    let thread = replaced.next().expect("a thread should be replaced")["replaced_by"].clone();
    assert!(replaced.next().is_none(), "{reconciled}");
    thread.as_str().unwrap().to_owned()
}

fn holder(sandbox: &Sandbox, ticket: &str) -> Value {
    sandbox.show(ticket)["lease"]["thread"].clone()
}

fn first_message(sandbox: &Sandbox) -> String {
    sandbox.paseo.option_of("run", "--").unwrap()
}

fn threads_started(sandbox: &Sandbox, workers: &[&Worker]) -> Vec<String> {
    let mut agents = sandbox.paseo.agents_in_workspaces();
    agents.retain(|agent| workers.iter().all(|worker| worker.agent != *agent));
    agents
}

fn assert_nothing_changed(sandbox: &Sandbox, worker: &Worker) {
    assert_eq!(holder(sandbox, &worker.dispatcher.ticket), ALICE);
    assert_eq!(
        sandbox.paseo.labels_of(&worker.agent)["atelier.thread"],
        ALICE
    );
    for thread in threads_started(sandbox, &[worker]) {
        assert!(
            sandbox.paseo.is_archived(&thread),
            "{thread} is still running"
        );
    }
}

#[test]
fn a_thread_archived_while_its_worker_runs_is_replaced_by_one_like_it() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let planned = dispatcher.another();
    archive(&sandbox, ALICE);
    let commits = sandbox.commits();

    let reconciled = sandbox.succeed_as(BOB, &["reconcile", "--json"]);
    let reconciled: Value = serde_json::from_str(&reconciled).unwrap();

    let thread = replacement(&reconciled);
    let mut tickets = [&*dispatcher.ticket, &*planned.ticket];
    tickets.sort_unstable();
    let replaced = json!({
        "correction": "thread_replaced",
        "thread": ALICE,
        "was": "archived",
        "replaced_by": thread,
        "title": TITLE,
        "tickets": tickets,
    });
    assert_eq!(reconciled["corrected"], json!([replaced]));
    assert_eq!(reconciled["findings"], json!([]));
    for (option, value) in [
        ("--title", TITLE),
        ("--provider", "codex"),
        ("--model", "small"),
        ("--thinking", "high"),
        ("--mode", "plan"),
        ("--workspace", WORKSPACE),
    ] {
        let found = sandbox.paseo.option_of("run", option);
        assert_eq!(found.as_deref(), Some(value), "{option}");
    }
    assert_eq!(sandbox.paseo.parent_of(&thread), "");
    for ticket in tickets {
        assert_eq!(holder(&sandbox, ticket), *thread);
        let last = sandbox.recorded_events(ticket).pop().unwrap();
        assert_eq!(last["kind"], "handed_over");
        assert_eq!([&last["from"], &last["to"]], [ALICE, &*thread]);
    }
    assert_eq!(sandbox.commits(), commits + 1);
    let labels = sandbox.paseo.labels_of(&thread);
    let of_worker = sandbox.paseo.labels_of(&worker.agent);
    for label in ["atelier.studio", "atelier.workstream"] {
        assert_eq!(labels[label], of_worker[label]);
    }
    assert_eq!(of_worker["atelier.thread"], thread);
    assert!(!sandbox.paseo.is_archived(&worker.agent));
    assert!(!sandbox.paseo.was_asked_to("stop"));

    let again = reconcile(&sandbox);
    assert_eq!(again["corrected"], json!([]));
    assert_eq!(threads_started(&sandbox, &[&worker]), [thread]);
}

#[test]
fn a_handover_is_shown_in_the_history_and_by_reconcile() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    archive(&sandbox, ALICE);
    let text = sandbox.succeed(&["reconcile"]);
    let [thread] = &threads_started(&sandbox, &[&worker])[..] else {
        panic!("one thread should have started");
    };
    let replaced =
        format!("thread {thread} \"{TITLE}\" replaces thread {ALICE}, which was archived");
    assert!(text.contains(&replaced), "{text}");
    assert!(text.contains(&dispatcher.ticket), "{text}");
    let history = sandbox.succeed(&["ticket", "history", &dispatcher.ticket]);
    let event = format!("handed over from thread {ALICE} to thread {thread}");
    assert!(history.contains(&event), "{history}");
}

#[test]
fn every_unfinished_run_of_a_ticket_that_is_not_accepted_gets_a_new_thread() {
    type Situation = fn(&Dispatcher, &Worker);
    let cases: [(&str, Situation); 4] = [
        ("its worker is gone", |dispatcher, worker| {
            dispatcher.sandbox.paseo.set(&worker.agent, Agent::Archived);
        }),
        ("its worker was deleted", |dispatcher, worker| {
            dispatcher.sandbox.paseo.set(&worker.agent, Agent::Deleted);
        }),
        ("its PR was closed", |dispatcher, worker| {
            deliver(worker);
            let closed = json!({"state": "CLOSED", "closedAt": ARCHIVED_AT});
            dispatcher.sandbox.github.set(PR, HEAD, &closed);
        }),
        ("its PR was merged", |dispatcher, worker| {
            deliver(worker);
            dispatcher.sandbox.github.merge_by_hand(PR, HEAD);
        }),
    ];
    std::thread::scope(|scope| {
        for (name, happen) in cases {
            scope.spawn(move || {
                let sandbox = studio();
                let dispatcher = Dispatcher::ready(&sandbox);
                let worker = Worker::start(&dispatcher);
                happen(&dispatcher, &worker);
                archive(&sandbox, ALICE);
                let reconciled = reconcile(&sandbox);
                let thread = replacement(&reconciled);
                assert_eq!(reconciled["findings"], json!([]), "{name}");
                assert_eq!(holder(&sandbox, &dispatcher.ticket), *thread, "{name}");
            });
        }
    });
}

#[test]
fn an_answer_that_nobody_checked_gets_a_new_thread() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &probe("answered"));
    sandbox.paseo.end_turn(&worker.agent);
    archive(&sandbox, ALICE);
    let reconciled = reconcile(&sandbox);
    assert_eq!(shape_of(&reconciled), shape_of(&contract()["reconciled"]));
    let thread = replacement(&reconciled);
    assert_eq!(holder(&sandbox, &dispatcher.ticket), *thread);
    let message = first_message(&sandbox);
    assert!(message.contains("a probe in site"), "{message}");
    assert!(!message.contains("Pull request:"), "{message}");
}

fn deliver(worker: &Worker) {
    worker.reports(1, &change("completed"));
    worker.dispatcher.sandbox.paseo.end_turn(&worker.agent);
    worker.collect();
    worker.dispatcher.sandbox.github.open(PR, HEAD);
}

#[test]
fn accepted_work_alone_starts_no_thread_but_goes_along_with_other_work() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let accepted = Worker::start(&dispatcher);
    deliver(&accepted);
    let accept = ["ticket", "accept", &dispatcher.ticket, "--checked", HEAD];
    sandbox.succeed_as(ALICE, &accept);
    let unfinished = dispatcher.another();
    archive(&sandbox, ALICE);

    let reconciled = reconcile(&sandbox);
    let corrections = reconciled["corrected"].as_array().unwrap();
    assert_eq!(corrections.len(), 1, "{reconciled}");
    assert_eq!(corrections[0]["correction"], "lease_removed");
    assert_eq!(reconciled["findings"][0]["finding"], "not_merged");
    assert!(threads_started(&sandbox, &[&accepted]).is_empty());

    sandbox.paseo.change(ALICE, &json!({"Archived": false}));
    sandbox.succeed_as(ALICE, &["ticket", "claim", &unfinished.ticket]);
    Worker::start(&unfinished);
    archive(&sandbox, ALICE);
    let reconciled = reconcile(&sandbox);
    let thread = replacement(&reconciled);
    assert_eq!(reconciled["findings"], json!([]));
    for ticket in [&dispatcher.ticket, &unfinished.ticket] {
        assert_eq!(holder(&sandbox, ticket), *thread);
    }
}

#[test]
fn a_ticket_that_landed_goes_to_the_new_thread_with_other_work_and_is_not_listed() {
    let sandbox = studio();
    let landed = Dispatcher::ready(&sandbox);
    deliver(&Worker::start(&landed));
    let accept = ["ticket", "accept", &landed.ticket, "--checked", HEAD];
    sandbox.succeed_as(ALICE, &accept);
    sandbox.github.merge_by_hand(PR, HEAD);
    let unfinished = landed.another();
    Worker::start(&unfinished);
    archive(&sandbox, ALICE);

    let reconciled = reconcile(&sandbox);

    let corrections = reconciled["corrected"].as_array().unwrap();
    assert_eq!(corrections.len(), 2, "{reconciled}");
    assert_eq!(corrections[0]["correction"], "landed");
    assert_eq!(corrections[1]["correction"], "thread_replaced");
    assert_eq!(reconciled["findings"], json!([]));
    assert_eq!(landed.status(), "ready");
    let close = format!("`atelier ticket close {}`", landed.ticket);
    let message = first_message(&sandbox);
    assert_eq!(message.matches(&close).count(), 1, "{message}");
    assert!(!message.contains(&format!("close {}`", unfinished.ticket)));
    for ticket in [&landed.ticket, &unfinished.ticket] {
        assert_eq!(holder(&sandbox, ticket), corrections[1]["replaced_by"]);
    }
}

#[test]
fn a_deleted_thread_is_replaced_by_one_named_after_its_work() {
    std::thread::scope(|scope| {
        for (thread, title) in [(ALICE, "Board"), (BOB, "Show old PRs")] {
            scope.spawn(move || {
                let sandbox = studio();
                let dispatcher = Dispatcher::ready(&sandbox);
                let ticket = match thread {
                    ALICE => dispatcher.ticket.clone(),
                    _ => only_in_the_inbox(&dispatcher, thread, title),
                };
                sandbox.succeed_as(thread, &start(&ticket));
                let settings = "[worker]\nprovider = \"claude\"\nmodel = \"small\"\n";
                sandbox.write(STUDIO, settings);
                sandbox.succeed(&["commit", STUDIO]);
                sandbox.paseo.set(thread, Agent::Deleted);

                let reconciled = reconcile(&sandbox);

                let new = replacement(&reconciled);
                assert_eq!(reconciled["corrected"][0]["was"], "deleted");
                assert_eq!(holder(&sandbox, &ticket), *new);
                let option = |name| sandbox.paseo.option_of("run", name);
                assert_eq!(option("--title").as_deref(), Some(title));
                assert_eq!(option("--provider").as_deref(), Some("claude"));
                assert_eq!(option("--model").as_deref(), Some("small"));
                assert_eq!(option("--thinking"), None);
                assert_new_workspace_is_on_the_studio(&sandbox);
                let message = first_message(&sandbox);
                assert!(message.contains("which was deleted"), "{message}");
                assert!(message.contains("its chat was deleted"), "{message}");
            });
        }
    });
}

fn start(ticket: &str) -> [&str; 7] {
    [
        "run",
        "start",
        ticket,
        "--repo",
        "site",
        "--context",
        "context.md",
    ]
}

fn only_in_the_inbox(dispatcher: &Dispatcher, thread: &str, title: &str) -> String {
    let sandbox = dispatcher.sandbox;
    let ticket = dispatcher.another().ticket;
    sandbox.succeed_as(ALICE, &["ticket", "release", &ticket]);
    sandbox.succeed(&["ticket", "edit", &ticket, "--title", title]);
    sandbox.succeed_as(thread, &["ticket", "claim", &ticket]);
    ticket
}

#[test]
fn a_thread_is_not_replaced_while_a_run_of_it_is_starting() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let other = dispatcher.another();
    sandbox.paseo.hold_next("run");
    let starting = sandbox.atelier_as(ALICE, &start(&other.ticket)).spawn();
    let mut starting = starting.unwrap();
    wait_until(|| sandbox.paseo.is_holding("run"));
    let error = sandbox.fail_as(ALICE, &["thread", "replace"]);
    assert!(error.contains("has not finished"), "{error}");
    assert!(!sandbox.paseo.is_archived(ALICE));
    archive(&sandbox, ALICE);
    let error = sandbox.fail(&["reconcile"]);
    assert!(error.contains("has not finished"), "{error}");
    assert_nothing_changed(&sandbox, &worker);

    sandbox.paseo.let_go("run");
    assert!(starting.wait().unwrap().success());
    let thread = replacement(&reconcile(&sandbox));
    let run = sandbox.json(&["run", "show", &format!("{}-01", other.ticket)]);
    let agent = run["worker"]["agent"].as_str().unwrap();
    for agent in [agent, &worker.agent] {
        assert_eq!(sandbox.paseo.labels_of(agent)["atelier.thread"], thread);
    }
}

#[test]
fn an_interrupted_start_is_named_as_one_in_the_handover() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.paseo.hold_next("run");
    let starting = sandbox
        .atelier_as(ALICE, &start(&dispatcher.ticket))
        .spawn();
    let mut starting = starting.unwrap();
    wait_until(|| sandbox.paseo.is_holding("run"));
    starting.kill().unwrap();
    starting.wait().unwrap();
    sandbox.paseo.let_go("run");
    wait_until(|| threads_started(&sandbox, &[]).len() == 1);
    let left_over = threads_started(&sandbox, &[]).remove(0);
    let replaced = sandbox.succeed_as(ALICE, &["thread", "replace", "--json"]);
    let replaced: Value = serde_json::from_str(&replaced).unwrap();
    assert_eq!(
        holder(&sandbox, &dispatcher.ticket),
        replaced["replaced_by"]
    );
    let message = first_message(&sandbox);
    let run = format!("{}-01", dispatcher.ticket);
    let label = format!(
        "atelier.run={}",
        sandbox.paseo.labels_of(&left_over)["atelier.run"]
    );
    for expected in [
        &format!("`paseo ls -g --background --label {label}`"),
        &format!("`atelier run end {run} --as abandoned"),
        &format!("on the branch `{run}-show-stale-prs`"),
    ] {
        assert!(message.contains(expected), "{expected} is not in {message}");
    }
}

#[test]
fn a_ticket_that_cannot_be_read_stops_a_live_thread_and_is_named_to_the_next_one() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let damaged = dispatcher.another();
    let path = format!("{}/ticket.md", damaged.folder);
    sandbox.write(&path, "damaged");
    let error = sandbox.fail_as(ALICE, &["thread", "replace"]);
    assert!(
        error.contains("repair them first") && error.contains(&path),
        "{error}"
    );
    assert_nothing_changed(&sandbox, &worker);
    assert!(!sandbox.paseo.is_archived(ALICE));

    archive(&sandbox, ALICE);
    let output = sandbox.atelier(&["reconcile", "--json"]).output().unwrap();
    let reconciled: Value = serde_json::from_slice(&output.stdout).unwrap();
    let thread = replacement(&reconciled);
    assert_eq!(holder(&sandbox, &dispatcher.ticket), *thread);
    let message = first_message(&sandbox);
    assert!(
        message.contains("isn't yours yet") && message.contains(&path),
        "{message}"
    );
}

#[test]
fn without_knowing_the_runs_of_a_ticket_no_lease_of_its_thread_is_removed() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let idle = dispatcher.another();
    let record = format!("{}/runs/01/run.json", dispatcher.folder);
    let content = sandbox.read(&record);
    let text = format!("{}/ticket.md", dispatcher.folder);
    for path in [&text, &record] {
        let content = sandbox.read(path);
        sandbox.write(path, "damaged");
        archive(&sandbox, ALICE);
        let output = sandbox.atelier(&["reconcile", "--json"]).output().unwrap();
        let reconciled: Value = serde_json::from_slice(&output.stdout).unwrap();
        let not_replaced = &reconciled["not_replaced"][0];
        assert_eq!(not_replaced["thread"], ALICE, "{path}");
        assert_eq!(shape_of(not_replaced), trouble_shape("not_replaced"));
        assert_eq!(reconciled["corrected"], json!([]), "{path}");
        assert_eq!(holder(&sandbox, &idle.ticket), ALICE, "{path}");
        sandbox.write(path, &content);
    }
    sandbox.write(&record, "damaged");

    let second = dispatcher.another_of("feature");
    sandbox.paseo.change(ALICE, &json!({"Archived": false}));
    sandbox.succeed_as(ALICE, &start(&second.ticket));
    archive(&sandbox, ALICE);
    let output = sandbox.atelier(&["reconcile", "--json"]).output().unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    let warning = format!("the workers of {} could not", dispatcher.ticket);
    assert!(errors.contains(&warning), "{errors}");
    let reconciled = serde_json::from_slice(&output.stdout).unwrap();
    let thread = replacement(&reconciled);
    sandbox.write(&record, &content);
    for ticket in [&dispatcher.ticket, &idle.ticket, &second.ticket] {
        assert_eq!(holder(&sandbox, ticket), *thread);
    }
    assert_eq!(
        sandbox.paseo.labels_of(&worker.agent)["atelier.thread"],
        ALICE
    );
}

#[test]
fn a_thread_of_another_studio_is_not_replaced_from_here() {
    let sandbox = studio();
    let other = json!({"labels": {"atelier.studio": "/elsewhere"}});
    sandbox.paseo.change(ALICE, &other);
    let error = sandbox.fail(&["thread", "replace", ALICE]);
    assert!(error.contains("works for the studio /elsewhere"), "{error}");
    assert!(!sandbox.paseo.is_archived(ALICE));
    assert!(threads_started(&sandbox, &[]).is_empty());
}

fn assert_new_workspace_is_on_the_studio(sandbox: &Sandbox) {
    let option = |name| sandbox.paseo.option_of("workspace create", name);
    assert_eq!(option("--isolation").as_deref(), Some("local"));
    let root = sandbox.path("").canonicalize().unwrap();
    assert_eq!(option("--path").as_deref(), root.to_str());
}

#[test]
fn a_thread_whose_workspace_is_archived_too_gets_a_new_one_on_the_studio() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    Worker::start(&dispatcher);
    archive(&sandbox, ALICE);
    sandbox.paseo.lose_workspace(WORKSPACE);
    let thread = replacement(&reconcile(&sandbox));
    assert_new_workspace_is_on_the_studio(&sandbox);
    assert_ne!(sandbox.paseo.workspace_of(&thread), WORKSPACE);
    assert_eq!(holder(&sandbox, &dispatcher.ticket), *thread);
}

#[test]
fn the_first_message_names_the_files_the_runs_and_what_was_said_last() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher);
    deliver(&first);
    let second = first.continued("ci", &[]);
    second.asks(2, "question", "Which one?", Some("obelus://session/1"));
    for number in 1..=6 {
        sandbox
            .paseo
            .say(ALICE, "user", &format!("Question {number}"));
        sandbox
            .paseo
            .say(ALICE, "assistant", &format!("Answer {number}"));
    }
    let long = format!("You may merge it.{}The end", "x".repeat(5000));
    sandbox.paseo.say(ALICE, "assistant", &long);
    archive(&sandbox, ALICE);

    reconcile(&sandbox);

    let message = first_message(&sandbox);
    let root = sandbox.path("").canonicalize().unwrap();
    let folder = root.join(&dispatcher.folder);
    let folder = folder.to_str().unwrap();
    for expected in [
        &format!("You replace the thread `{ALICE}`, which was archived."),
        "\"Board\"",
        &format!("### {}: Show stale PRs", dispatcher.ticket),
        &format!("`{folder}/ticket.md`"),
        &format!("`{folder}/history.jsonl`"),
        &format!("`{folder}/runs/02/brief.md`"),
        &format!("Unfinished run `{}`, a change in site", second.id()),
        &format!("agent `{}`", second.agent),
        &format!("Pull request: {PR}"),
        "Waits for the user, question: Which one? (obelus://session/1)",
        &format!("`paseo logs {ALICE} --filter text`"),
        "User:\n\n> Question 2\n",
        "> Answer 6\n> \n> You may merge it.",
        "characters left out]",
        "The end\n",
        "Check that you hold every ticket",
        "Check the state of each unfinished run before you act on it",
        "`atelier wait`",
        "without waiting for an answer",
        "An approval of a merge counts only if it is in a ticket or in the note",
    ] {
        assert!(
            message.contains(expected),
            "{expected} is not in:\n{message}"
        );
    }
    let without = [CONTEXT, "Question 1\n", "## Note", &first.agent];
    for unexpected in without {
        assert!(
            !message.contains(unexpected),
            "{unexpected} is in:\n{message}"
        );
    }
}

#[test]
fn a_chat_that_cannot_be_read_does_not_stop_the_replacement() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    Worker::start(&dispatcher);
    archive(&sandbox, ALICE);
    sandbox.paseo.fail_with(Fault::Refusing("logs"));
    let output = sandbox.atelier(&["reconcile", "--json"]).output().unwrap();
    let reconciled: Value = serde_json::from_slice(&output.stdout).unwrap();
    let thread = replacement(&reconciled);
    assert_eq!(holder(&sandbox, &dispatcher.ticket), *thread);
    let message = first_message(&sandbox);
    assert!(message.contains("They could not be read"), "{message}");
    assert!(message.contains("Open request: unknown"), "{message}");
}

#[test]
fn without_github_a_thread_is_replaced_all_the_same() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    deliver(&Worker::start(&dispatcher));
    archive(&sandbox, ALICE);
    sandbox.github.fail_with(GitHubFault::Unreachable);
    let output = sandbox.atelier(&["reconcile", "--json"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let reconciled: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reconciled["unchecked"][0]["source"], "pull_request");
    let thread = replacement(&reconciled);
    assert_eq!(holder(&sandbox, &dispatcher.ticket), *thread);
}

#[test]
fn without_paseo_no_thread_is_replaced() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    archive(&sandbox, ALICE);
    sandbox.paseo.fail_with(Fault::Unreachable);
    let commits = sandbox.commits();
    sandbox.fail(&["reconcile"]);
    sandbox.fail(&["thread", "replace", ALICE]);
    assert_eq!(sandbox.commits(), commits);
    sandbox.paseo.recover_from(Fault::Unreachable);
    assert_nothing_changed(&sandbox, &worker);
}

#[test]
fn two_reconciles_at_once_start_one_replacement() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    archive(&sandbox, ALICE);
    sandbox.paseo.hold_next("run");
    let mut first = sandbox.atelier(&["reconcile", "--json"]);
    let first = first.stdout(Stdio::piped()).spawn().unwrap();
    wait_until(|| sandbox.paseo.is_holding("run"));

    let second = sandbox.atelier(&["reconcile", "--json"]).output().unwrap();
    let errors = String::from_utf8(second.stderr.clone()).unwrap();
    assert!(errors.contains("another command is replacing"), "{errors}");
    let second: Value = serde_json::from_str(&stdout_of(second)).unwrap();
    assert_eq!(second["being_replaced"], json!([ALICE]));
    assert_eq!(second["corrected"], json!([]));
    assert_eq!(second["findings"], json!([]));
    let error = sandbox.fail(&["thread", "replace", ALICE]);
    assert!(error.contains("another command is replacing"), "{error}");
    sandbox.succeed_as(BOB, &["ticket", "add", "Meanwhile"]);

    sandbox.paseo.let_go("run");
    let first = stdout_of(first.wait_with_output().unwrap());
    let thread = replacement(&serde_json::from_str(&first).unwrap());
    assert_eq!(holder(&sandbox, &dispatcher.ticket), *thread);
    assert_eq!(reconcile(&sandbox)["corrected"], json!([]));
    assert_eq!(threads_started(&sandbox, &[&worker]), [thread]);
}

#[test]
fn a_replacement_that_cannot_be_started_changes_nothing_and_says_why() {
    let cases = [
        (Fault::Refusing("run"), false, None),
        (Fault::Refusing("run"), true, None),
        (Fault::Refusing("workspace create"), true, None),
        (Fault::GarbledAfter("run"), true, None),
        (
            Fault::GarbledAfter("run"),
            false,
            Some("possibly a new thread"),
        ),
        (
            Fault::GarbledAfter("workspace create"),
            true,
            Some("possibly a new workspace"),
        ),
    ];
    std::thread::scope(|scope| {
        for (fault, is_workspace_lost, left_behind) in cases {
            scope.spawn(move || {
                let sandbox = studio();
                let dispatcher = Dispatcher::ready(&sandbox);
                let worker = Worker::start(&dispatcher);
                archive(&sandbox, ALICE);
                if is_workspace_lost {
                    sandbox.paseo.lose_workspace(WORKSPACE);
                }
                let workspaces = sandbox.paseo.workspaces();
                let commits = sandbox.commits();
                sandbox.paseo.fail_with(fault);

                let output = sandbox.atelier(&["reconcile", "--json"]).output().unwrap();

                let reconciled: Value = serde_json::from_slice(&output.stdout).unwrap();
                let error = stderr_of_refused(output);
                let not_replaced = &reconciled["not_replaced"][0];
                assert_eq!(not_replaced["thread"], ALICE);
                let reason = not_replaced["reason"].as_str().unwrap();
                assert!(error.contains(reason), "{error}");
                assert_eq!(reconciled["corrected"], json!([]));
                assert_eq!(reconciled["findings"][0]["finding"], "thread_gone");
                assert_eq!(sandbox.commits(), commits, "{fault:?}");
                assert_eq!(reason.contains("left behind"), left_behind.is_some());
                match left_behind {
                    Some(left_behind) => assert!(reason.contains(left_behind), "{reason}"),
                    None => {
                        assert_nothing_changed(&sandbox, &worker);
                        assert_eq!(sandbox.paseo.workspaces(), workspaces, "{fault:?}");
                    }
                }

                sandbox.paseo.recover_from(fault);
                let thread = replacement(&reconcile(&sandbox));
                assert_eq!(holder(&sandbox, &dispatcher.ticket), *thread);
            });
        }
    });
}

#[test]
fn a_replacement_that_cannot_get_the_leases_is_archived() {
    std::thread::scope(|scope| {
        for is_workspace_lost in [false, true] {
            scope.spawn(move || {
                let sandbox = studio();
                let dispatcher = Dispatcher::ready(&sandbox);
                let worker = Worker::start(&dispatcher);
                archive(&sandbox, ALICE);
                if is_workspace_lost {
                    sandbox.paseo.lose_workspace(WORKSPACE);
                }
                let workspaces = sandbox.paseo.workspaces();
                sandbox.refuse_commits();
                let error = sandbox.fail(&["reconcile"]);
                assert!(error.contains("refused by the hook"), "{error}");
                assert_nothing_changed(&sandbox, &worker);
                assert_eq!(threads_started(&sandbox, &[&worker]).len(), 1);
                assert_eq!(sandbox.paseo.workspaces(), workspaces);
            });
        }
    });
}

#[test]
fn a_ticket_with_uncommitted_changes_is_refused_before_anything_is_started() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let path = format!("{}/ticket.md", dispatcher.folder);
    let edited = sandbox.read(&path) + "In capitals.\n";
    sandbox.write(&path, &edited);
    let error = sandbox.fail_as(ALICE, &["thread", "replace"]);
    assert!(error.contains("uncommitted changes"), "{error}");
    archive(&sandbox, ALICE);
    let error = sandbox.fail(&["reconcile"]);
    assert!(error.contains(&path), "{error}");
    assert!(threads_started(&sandbox, &[&worker]).is_empty());
    sandbox.succeed(&["commit", &path]);
    let thread = replacement(&reconcile(&sandbox));
    assert_eq!(holder(&sandbox, &dispatcher.ticket), *thread);
}

#[test]
fn a_second_handover_does_not_repeat_the_first() {
    let sandbox = studio();
    let replaced = sandbox.json(&["thread", "replace", ALICE]);
    let thread = replaced["replaced_by"].as_str().unwrap();
    let first = first_message(&sandbox);
    sandbox.paseo.say(thread, "user", &first);
    sandbox.paseo.say(thread, "assistant", "I hold no ticket");
    sandbox.json(&["thread", "replace", thread]);
    let second = first_message(&sandbox);
    assert!(second.contains("> I hold no ticket"), "{second}");
    assert!(second.contains("took over from the thread before it"));
    assert!(!second.contains(ALICE), "{second}");
}

#[test]
fn leases_that_changed_while_the_replacement_started_are_left_as_they_are() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let other = dispatcher.another();
    archive(&sandbox, ALICE);
    sandbox.paseo.hold_next("run");
    let mut reconciling = sandbox.atelier(&["reconcile"]);
    let reconciling = reconciling.stderr(Stdio::piped()).spawn().unwrap();
    wait_until(|| sandbox.paseo.is_holding("run"));
    sandbox.succeed_as(BOB, &["ticket", "claim", &other.ticket]);
    sandbox.paseo.let_go("run");
    let error = stderr_of_refused(reconciling.wait_with_output().unwrap());
    assert!(error.contains("have changed meanwhile"), "{error}");
    assert_eq!(holder(&sandbox, &other.ticket), BOB);
    assert_nothing_changed(&sandbox, &worker);
}

#[test]
fn a_replacement_that_was_interrupted_is_started_again() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    archive(&sandbox, ALICE);
    sandbox.paseo.hold_next("run");
    let mut interrupted = sandbox.atelier(&["reconcile"]).spawn().unwrap();
    wait_until(|| sandbox.paseo.is_holding("run"));
    interrupted.kill().unwrap();
    interrupted.wait().unwrap();
    sandbox.paseo.let_go("run");
    wait_until(|| threads_started(&sandbox, &[&worker]).len() == 1);
    let [left_over] = &threads_started(&sandbox, &[&worker])[..] else {
        panic!("one thread should be left over");
    };
    assert_eq!(holder(&sandbox, &dispatcher.ticket), ALICE);
    let thread = replacement(&reconcile(&sandbox));
    assert_ne!(thread, *left_over);
    assert_eq!(holder(&sandbox, &dispatcher.ticket), *thread);
}

#[test]
fn a_live_thread_hands_over_with_a_note_and_is_archived() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.write("note.md", "The user wants to see it first.\n");
    let replace = ["thread", "replace", "--note", "note.md", "--json"];

    let replaced = sandbox.succeed_as(ALICE, &replace);

    let replaced: Value = serde_json::from_str(&replaced).unwrap();
    let thread = replaced["replaced_by"].as_str().unwrap();
    let expected = json!({
        "thread": ALICE,
        "was": "live",
        "replaced_by": thread,
        "title": TITLE,
        "tickets": [dispatcher.ticket],
    });
    assert_eq!(replaced, expected);
    assert_eq!(holder(&sandbox, &dispatcher.ticket), thread);
    assert_eq!(
        sandbox.paseo.labels_of(&worker.agent)["atelier.thread"],
        thread
    );
    assert_eq!(sandbox.paseo.workspace_of(thread), WORKSPACE);
    assert_eq!(sandbox.paseo.parent_of(thread), "");
    assert!(sandbox.paseo.is_archived(ALICE));
    assert!(!sandbox.paseo.is_archived(thread));
    let message = first_message(&sandbox);
    assert!(message.contains("hands its work over to you"), "{message}");
    let note = "## Note of the previous thread\n\nThe user wants to see it first.\n";
    assert!(message.contains(note), "{message}");
}

#[test]
fn a_thread_without_a_ticket_can_hand_over_too_and_by_its_id() {
    let sandbox = studio();
    let replaced = sandbox.json(&["thread", "replace", ALICE]);
    assert_eq!(replaced["tickets"], json!([]));
    assert!(sandbox.paseo.is_archived(ALICE));
    let thread = replaced["replaced_by"].as_str().unwrap();
    let labels = sandbox.paseo.labels_of(thread);
    assert_eq!(labels.keys().collect::<Vec<_>>(), ["atelier.studio"]);
    let message = first_message(&sandbox);
    assert!(message.contains("It held no ticket."), "{message}");

    let error = sandbox.fail(&["thread", "replace", ALICE]);
    assert!(error.contains("nothing to take over"), "{error}");
    assert_eq!(threads_started(&sandbox, &[]), [thread]);
}

#[test]
fn a_new_thread_without_a_ticket_is_told_that_it_serves_no_workstream_yet() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.succeed_as(ALICE, &["ticket", "release", &dispatcher.ticket]);
    sandbox.json(&["thread", "replace", ALICE]);
    let message = first_message(&sandbox);
    let served =
        "The previous thread served, and you will once you claim a ticket of it, the workstream";
    assert!(message.contains(served), "{message}");
    assert!(!message.contains("You serve"), "{message}");
}

#[test]
fn a_live_thread_carries_on_if_it_cannot_be_replaced() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.paseo.fail_with(Fault::Refusing("run"));
    let error = sandbox.fail_as(ALICE, &["thread", "replace"]);
    assert!(error.contains("so nothing was handed over"), "{error}");
    assert!(!sandbox.paseo.is_archived(ALICE));
    assert_nothing_changed(&sandbox, &worker);
}

#[test]
fn what_cannot_be_done_after_the_handover_is_a_warning() {
    for (command, warning) in [
        ("archive", "could not be archived"),
        ("agent update", "could not be labelled"),
    ] {
        let sandbox = studio();
        let dispatcher = Dispatcher::ready(&sandbox);
        Worker::start(&dispatcher);
        sandbox.paseo.fail_with(Fault::Refusing(command));
        let mut replace = sandbox.atelier_as(ALICE, &["thread", "replace", "--json"]);
        let output = replace.output().unwrap();
        let errors = String::from_utf8(output.stderr.clone()).unwrap();
        assert!(errors.contains(warning), "{errors}");
        let replaced: Value = serde_json::from_str(&stdout_of(output)).unwrap();
        let thread = &replaced["replaced_by"];
        assert_eq!(holder(&sandbox, &dispatcher.ticket), *thread);
    }
}

#[test]
fn only_a_thread_is_replaced_and_only_with_a_note_that_says_something() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.write("blank.md", "\n");
    for (args, reason) in [
        (&["thread", "replace", &worker.agent][..], "is a worker"),
        (
            &["thread", "replace", ALICE, "--note", "blank.md"],
            "no text",
        ),
        (
            &["thread", "replace", ALICE, "--note", "gone.md"],
            "the note",
        ),
        (&["thread", "replace"], "PASEO_AGENT_ID"),
    ] {
        let error = sandbox.fail(args);
        assert!(error.contains(reason), "{error}");
    }
    assert_nothing_changed(&sandbox, &worker);
}

#[test]
fn a_new_thread_serves_the_workstream_of_those_before_it() {
    let sandbox = studio();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.succeed_as(ALICE, &["ticket", "release", &dispatcher.ticket]);
    dispatcher.another();
    let elsewhere = sandbox.add_workstream("Import");
    let other = sandbox.add("Import epics").id;
    sandbox.succeed(&["ticket", "move", &other, &elsewhere.id]);
    let mut thread = ALICE.to_owned();
    for _ in 0..2 {
        let replaced = sandbox.json(&["thread", "replace", &thread]);
        replaced["replaced_by"]
            .as_str()
            .unwrap()
            .clone_into(&mut thread);
        let labels = sandbox.paseo.labels_of(&thread);
        assert!(dispatcher.folder.contains(&labels["atelier.workstream"]));
        let error = sandbox.fail_as(&thread, &["ticket", "claim", &other]);
        assert!(error.contains("serves another workstream"), "{error}");
    }
    sandbox.succeed_as(&thread, &["ticket", "claim", &dispatcher.ticket]);
}
