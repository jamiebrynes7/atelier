use std::fs;
use std::os::unix::fs::PermissionsExt;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, Dispatcher, sandbox};
use crate::paseo::Fault;
use crate::support::{AddedTicket, Sandbox};
use crate::worker::{Worker, probe};

const FINISHED: [&str; 2] = ["thread", "finished"];

fn finished_by(sandbox: &Sandbox, thread: &str) -> Value {
    sandbox.json(&["thread", "finished", thread])
}

fn ids(found: &Value) -> Vec<&str> {
    let tickets = found["tickets"].as_array().unwrap().iter();
    tickets
        .map(|ticket| ticket["id"].as_str().unwrap())
        .collect()
}

fn unreadable(found: &Value) -> Vec<&str> {
    let unreadable = found["unreadable"].as_array().unwrap().iter();
    unreadable
        .map(|item| item["path"].as_str().unwrap())
        .collect()
}

fn claimed(sandbox: &Sandbox, title: &str, thread: &str) -> AddedTicket {
    let ticket = sandbox.add(title);
    sandbox.succeed(&["ticket", "edit", &ticket.id, "--kind", "chore"]);
    sandbox.succeed(&["ticket", "ready", &ticket.id]);
    sandbox.succeed_as(thread, &["ticket", "claim", &ticket.id]);
    ticket
}

fn archived(ticket: &AddedTicket, file: &str) -> String {
    format!("archive/inbox/{}/{file}", ticket.id)
}

fn date_back(sandbox: &Sandbox, ticket: &AddedTicket, time: &str) {
    let path = archived(ticket, "history.jsonl");
    let history = sandbox.read(&path);
    let lines = history.lines().map(|line| {
        let mut event: Value = serde_json::from_str(line).unwrap();
        event["time"] = time.into();
        event.to_string()
    });
    sandbox.write(&path, &lines.collect::<Vec<_>>().join("\n"));
}

#[test]
fn the_plugin_can_read_what_a_thread_finished() {
    let contract: Value =
        serde_json::from_str(include_str!("../../../../plugin/contract.json")).unwrap();
    let sample = &contract["finished"];
    let (thread, printed) = (&sample["thread"], &sample["printed"]);
    let sandbox = Sandbox::studio();
    let write = |folder: &str, ticket: &Value| {
        let (title, status, time) = (&ticket["title"], &ticket["status"], &ticket["closed_at"]);
        let fields =
            format!("title: {title}\nstatus: {status}\npriority: normal\ncreated_at: {time}\n");
        sandbox.write(
            &format!("{folder}/ticket.md"),
            &format!("---\n{fields}---\n"),
        );
        let closed = json!({"time": time, "kind": "status_changed", "from": "ready", "to": status});
        let released = json!({"time": time, "kind": "released", "thread": thread});
        let history = format!("{closed}\n{released}\n");
        sandbox.write(&format!("{folder}/history.jsonl"), &history);
    };
    for ticket in printed["tickets"].as_array().unwrap() {
        write(
            &format!("archive/inbox/{}", ticket["id"].as_str().unwrap()),
            ticket,
        );
    }
    for unreadable in printed["unreadable"].as_array().unwrap() {
        let path = unreadable["path"].as_str().unwrap();
        write(path.rsplit_once('/').unwrap().0, &printed["tickets"][0]);
        sandbox.write(path, "oops\n");
    }
    assert_eq!(finished_by(&sandbox, thread.as_str().unwrap()), *printed);
}

#[test]
fn a_thread_finished_what_it_held_when_it_was_closed_and_the_last_one_comes_first() {
    let sandbox = sandbox();
    let [closed, scrapped, open, released, reopened, anothers] = [
        "Closed",
        "Scrapped",
        "Open",
        "Released",
        "Reopened",
        "Another's",
    ]
    .map(|title| claimed(&sandbox, title, ALICE));
    let never_held = sandbox.add("Never held");
    sandbox.succeed(&["ticket", "scrap", &never_held.id]);
    for ticket in [&released, &anothers] {
        sandbox.succeed_as(ALICE, &["ticket", "release", &ticket.id]);
    }
    sandbox.succeed(&["ticket", "close", &released.id]);
    sandbox.succeed_as(BOB, &["ticket", "claim", &anothers.id]);
    sandbox.succeed_as(BOB, &["ticket", "close", &anothers.id]);
    sandbox.succeed_as(ALICE, &["ticket", "close", &reopened.id]);
    sandbox.succeed(&["ticket", "reopen", &reopened.id]);
    sandbox.succeed_as(ALICE, &["ticket", "close", &closed.id]);
    sandbox.succeed_as(ALICE, &["ticket", "scrap", &scrapped.id]);
    date_back(&sandbox, &closed, "2026-12-30T10:00:00Z");
    date_back(&sandbox, &scrapped, "2026-12-29T10:00:00Z");

    let found = finished_by(&sandbox, ALICE);
    let (id, title) = ("id", "title");
    let expected = json!([
        {id: closed.id, title: "Closed", "status": "done", "closed_at": "2026-12-30T10:00:00Z"},
        {id: scrapped.id, title: "Scrapped", "status": "scrapped", "closed_at": "2026-12-29T10:00:00Z"},
    ]);
    assert_eq!(found["tickets"], expected);
    assert_eq!(ids(&finished_by(&sandbox, BOB)), [&*anothers.id]);

    date_back(&sandbox, &closed, "2026-12-28T10:00:00Z");
    let text = sandbox.succeed_as(ALICE, &FINISHED);
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    for (line, parts) in lines.iter().zip([
        ["2026-12-29", &*scrapped.id, "scrapped"],
        ["2026-12-28", &*closed.id, "Closed"],
    ]) {
        assert!(parts.iter().all(|part| line.contains(part)), "{text}");
    }
    assert!(!text.contains(&open.id));
}

#[test]
fn a_ticket_that_is_closed_again_belongs_to_its_last_closing() {
    let sandbox = sandbox();
    let ticket = claimed(&sandbox, "Twice", ALICE);
    sandbox.succeed_as(ALICE, &["ticket", "close", &ticket.id]);
    assert_eq!(ids(&finished_by(&sandbox, ALICE)), [&*ticket.id]);
    sandbox.succeed(&["ticket", "reopen", &ticket.id]);
    assert_eq!(ids(&finished_by(&sandbox, ALICE)), [""; 0]);
    sandbox.succeed(&["ticket", "ready", &ticket.id]);
    sandbox.succeed_as(BOB, &["ticket", "claim", &ticket.id]);
    sandbox.succeed_as(BOB, &["ticket", "scrap", &ticket.id]);
    assert_eq!(ids(&finished_by(&sandbox, ALICE)), [""; 0]);
    let found = finished_by(&sandbox, BOB);
    assert_eq!(found["tickets"][0]["status"], "scrapped");
}

#[test]
fn an_accepted_answer_finishes_a_probe() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &probe("answered"));
    worker.collect();
    sandbox.write("outcome.md", "By age.\n");
    let accept = [
        "ticket",
        "accept",
        &dispatcher.ticket,
        "--outcome",
        "outcome.md",
    ];
    sandbox.succeed_as(ALICE, &accept);
    assert_eq!(ids(&finished_by(&sandbox, ALICE)), [&*dispatcher.ticket]);
}

#[test]
fn it_asks_neither_paseo_nor_github_and_needs_a_thread() {
    let sandbox = sandbox();
    let ticket = claimed(&sandbox, "Closed", ALICE);
    sandbox.succeed_as(ALICE, &["ticket", "close", &ticket.id]);
    let commits = sandbox.commits();
    sandbox.paseo.fail_with(Fault::Missing);
    assert!(sandbox.succeed_as(ALICE, &FINISHED).contains(&ticket.id));
    assert_eq!(
        finished_by(&sandbox, BOB),
        json!({"tickets": [], "unreadable": []})
    );
    assert_eq!(sandbox.commits(), commits);
    let error = sandbox.fail(&FINISHED);
    assert!(error.contains("Paseo"), "{error}");
}

#[test]
fn what_cannot_be_read_is_named_unless_it_is_known_to_be_anothers() {
    let sandbox = sandbox();
    let titles = ["Fine", "Garbled", "Bare", "Damaged", "Lost", "Locked"];
    let [fine, garbled, bare, damaged, lost, locked] = titles.map(|title| {
        let ticket = claimed(&sandbox, title, ALICE);
        sandbox.succeed_as(ALICE, &["ticket", "close", &ticket.id]);
        ticket
    });
    let garbled = archived(&garbled, "ticket.md");
    sandbox.write(&garbled, "no fields\n");
    fs::remove_file(sandbox.path(&archived(&bare, "history.jsonl"))).unwrap();
    let bare = archived(&bare, "ticket.md");
    sandbox.write(&bare, "no fields\n");
    let damaged = archived(&damaged, "history.jsonl");
    let history = sandbox.read(&damaged);
    sandbox.write(&damaged, &format!("{history}oops\n"));
    let lost = archived(&lost, "history.jsonl");
    sandbox.write(&lost, "oops\n");
    let locked = archived(&locked, "history.jsonl");
    fs::set_permissions(sandbox.path(&locked), fs::Permissions::from_mode(0o0)).unwrap();

    for (thread, listed, mut named) in [
        (
            ALICE,
            vec![&*fine.id],
            vec![&garbled, &bare, &damaged, &lost, &locked],
        ),
        (BOB, vec![], vec![&bare, &lost, &locked]),
    ] {
        named.sort_unstable();
        let found = finished_by(&sandbox, thread);
        assert_eq!(ids(&found), listed);
        assert_eq!(unreadable(&found), named);
    }
}
