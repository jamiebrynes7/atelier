use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, Dispatcher, sandbox};
use crate::paseo::Fault;
use crate::support::Sandbox;
use crate::worker::{Worker, at, change};

const CREATED_AT: &str = "2026-12-28T10:00:00Z";

fn contract() -> Value {
    serde_json::from_str(include_str!("../../../../plugin/contract.json")).unwrap()
}

fn overview(sandbox: &Sandbox) -> Value {
    sandbox.json(&["overview"])
}

fn ids(listed: &Value) -> Vec<&str> {
    let listed = listed.as_array().unwrap().iter();
    listed.map(|item| item["id"].as_str().unwrap()).collect()
}

fn write_ticket(sandbox: &Sandbox, home: &Value, ticket: &Value, status: &str, lease: &Value) {
    let folder = folder(home, ticket);
    let title = &ticket["title"];
    let content = format!(
        "---\ntitle: {title}\nstatus: {status}\npriority: normal\ncreated_at: {CREATED_AT}\nlease: {lease}\n---\n"
    );
    sandbox.write(&format!("{folder}/ticket.md"), &content);
}

fn folder(home: &Value, ticket: &Value) -> String {
    let id = ticket["id"].as_str().unwrap();
    match home.as_str() {
        Some(workstream) => format!("workstreams/{workstream}/tickets/{id}"),
        None => format!("inbox/{id}"),
    }
}

#[test]
fn the_plugin_can_read_the_overview_of_a_studio() {
    let expected = contract()["overview"].take();
    let sandbox = Sandbox::studio();
    for workstream in expected["workstreams"].as_array().unwrap() {
        let (id, status) = (workstream["id"].as_str().unwrap(), &workstream["status"]);
        let shelf = if status == "open" { "" } else { "archive/" };
        let content = format!(
            "---\ntitle: {}\nstatus: {status}\ncreated_at: {}\n---\n",
            workstream["title"], workstream["created_at"]
        );
        sandbox.write(&format!("{shelf}workstreams/{id}/workstream.md"), &content);
    }
    for run in expected["runs"].as_array().unwrap() {
        let home = &run["workstream"];
        let is_accepted = run["stage"] == "accepted";
        let status = if is_accepted { "accepted" } else { "ready" };
        write_ticket(&sandbox, home, &run["ticket"], status, &run["thread"]);
        let mut record = json!({
            "kind": "change",
            "repository": run["repository"],
            "host": run["host"],
            "branch": run["id"],
            "base_commit": "a".repeat(40),
            "criteria": [],
            "dispatched_at": run["dispatched_at"],
        });
        if !run["worker"].is_null() {
            record["worker"] = json!({"agent": run["worker"], "workspace": "wks_1"});
        }
        let folder = format!("{}/runs/01", folder(home, &run["ticket"]));
        sandbox.write(&format!("{folder}/run.json"), &record.to_string());
        if run["stage"] != "working" {
            let report = at(1, change("completed"));
            sandbox.write(&format!("{folder}/report.json"), &report.to_string());
        }
    }
    for lease in expected["leases"].as_array().unwrap() {
        let home = &lease["workstream"];
        write_ticket(&sandbox, home, &lease["ticket"], "ready", &lease["thread"]);
    }
    for number in 0..expected["inbox_drafts"].as_u64().unwrap() {
        let draft = json!({"id": format!("t-draft{number}"), "title": "Wanted"});
        write_ticket(&sandbox, &Value::Null, &draft, "draft", &Value::Null);
    }
    for unreadable in expected["unreadable"].as_array().unwrap() {
        sandbox.write(unreadable["path"].as_str().unwrap(), "no fields\n");
    }
    assert_eq!(overview(&sandbox), expected);
}

#[test]
fn the_plugin_finds_the_studio_that_a_label_names() {
    let names = contract()["studio_label"].take();
    let name = |key: &str| names[key].as_str().unwrap().to_owned();
    let sandbox = sandbox();
    let outside = tempfile::tempdir().unwrap();
    let outside = outside.path().canonicalize().unwrap();
    let real = outside.join(name("to"));
    symlink(&real, outside.join(name("link"))).unwrap();
    sandbox.succeed(&["studio", "init", real.to_str().unwrap()]);

    let given = outside.join(name("given"));
    let given = given.to_str().unwrap();
    let added = sandbox.json(&[
        "ticket", "add", "Wanted", "--kind", "bug", "--studio", given,
    ]);
    let id = added["id"].as_str().unwrap();
    sandbox.succeed(&["ticket", "ready", id, "--studio", given]);
    sandbox.succeed_as(ALICE, &["ticket", "claim", id, "--studio", given]);
    let expected = outside.join(name("label")).to_str().unwrap().to_owned();
    assert_eq!(sandbox.paseo.labels_of(ALICE)["atelier.studio"], expected);
}

#[test]
fn it_shows_current_leases_and_runs_without_paseo_or_github() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let inbox = dispatcher.another();
    let closed = sandbox.add_workstream("Old reports").id;
    sandbox.succeed(&["workstream", "scrap", &closed]);
    sandbox.add("An idea");
    sandbox.paseo.fail_with(Fault::Missing);

    let found = overview(&sandbox);
    assert_eq!(ids(&found["workstreams"]).len(), 2);
    assert!(ids(&found["workstreams"]).contains(&closed.as_str()));
    let leases = found["leases"].as_array().unwrap();
    assert_eq!(leases.len(), 2);
    let lease_on = |id: &str| {
        let lease = leases.iter().find(|lease| lease["ticket"]["id"] == id);
        lease.unwrap()
    };
    assert_eq!(lease_on(&dispatcher.ticket)["thread"], ALICE);
    assert_eq!(lease_on(&inbox.ticket)["workstream"], Value::Null);
    assert_eq!(ids(&found["runs"]), [worker.id()]);
    let run = &found["runs"][0];
    assert_eq!(run["thread"], ALICE);
    assert_eq!(run["worker"], *worker.agent);
    assert_eq!(
        run["workstream"],
        lease_on(&dispatcher.ticket)["workstream"]
    );
    assert_eq!(found["inbox_drafts"], 1);

    let text = sandbox.succeed(&["overview"]);
    for part in ["Board", "Old reports", &worker.id(), &worker.agent, ALICE] {
        assert!(text.contains(part), "{text}");
    }
    assert!(text.ends_with("drafts in the inbox: 1\n"), "{text}");
}

#[test]
fn a_run_belongs_to_whoever_holds_its_ticket_now() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    Worker::start(&dispatcher);
    let holder = || overview(&sandbox)["runs"][0]["thread"].take();
    sandbox.succeed_as(ALICE, &["ticket", "release", &dispatcher.ticket]);
    assert_eq!(holder(), Value::Null);
    sandbox.succeed_as(BOB, &["ticket", "claim", &dispatcher.ticket]);
    assert_eq!(holder(), BOB);
}

#[test]
fn a_run_has_reported_once_its_report_is_saved_and_a_continued_one_works_again() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher);
    let stage = || overview(&sandbox)["runs"][0]["stage"].take();
    first.reports(1, &change("completed"));
    assert_eq!(stage(), "working");
    first.collect();
    assert_eq!(stage(), "reported");
    sandbox.paseo.end_turn(&first.agent);
    first.continued("ci", &[]);
    assert_eq!(stage(), "working");
}

#[test]
fn only_the_last_run_of_a_line_is_active_until_it_ends() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher);
    first.reports(1, &change("completed"));
    first.collect();
    let active = || {
        let found = overview(&sandbox);
        ids(&found["runs"])
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(active(), [first.id()]);
    sandbox.paseo.end_turn(&first.agent);
    let second = first.continued("ci", &[]);
    assert_eq!(active(), [second.id()]);
    second.abandon();
    assert_eq!(active(), [""; 0]);
}

#[test]
fn a_file_that_cannot_be_read_is_named_and_the_rest_is_shown() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let locked = sandbox.add("Locked").path;
    let garbled = sandbox.add_workstream("Garbled").path;
    let broken = dispatcher.another();
    let record = format!("{}/runs/01/run.json", broken.folder);
    sandbox.write(&garbled, "no fields\n");
    sandbox.write(&record, "{");
    fs::set_permissions(sandbox.path(&locked), fs::Permissions::from_mode(0o0)).unwrap();

    let found = overview(&sandbox);
    let unreadable = found["unreadable"].as_array().unwrap();
    let mut paths: Vec<_> = unreadable
        .iter()
        .map(|unreadable| unreadable["path"].as_str().unwrap())
        .collect();
    paths.sort_unstable();
    let mut expected = [&*garbled, &*locked, &*record];
    expected.sort_unstable();
    assert_eq!(paths, expected);
    assert_eq!(ids(&found["runs"]), [worker.id()]);
    assert_eq!(found["leases"].as_array().unwrap().len(), 2);
}

fn while_locked<T>(sandbox: &Sandbox, folders: &[&str], look: impl FnOnce() -> T) -> T {
    let allow = |mode| {
        for folder in folders {
            let permissions = fs::Permissions::from_mode(mode);
            fs::set_permissions(sandbox.path(folder), permissions).unwrap();
        }
    };
    for folder in folders {
        fs::create_dir_all(sandbox.path(folder)).unwrap();
    }
    allow(0o0);
    let seen = look();
    allow(0o755);
    seen
}

fn unreadable(found: &Value) -> Vec<&str> {
    let unreadable = found["unreadable"].as_array().unwrap().iter();
    unreadable
        .map(|item| item["path"].as_str().unwrap())
        .collect()
}

#[test]
fn a_folder_that_cannot_be_read_is_named_and_the_rest_is_shown() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let runs = format!("{}/runs", dispatcher.another().folder);
    let workstream = sandbox.add_workstream("Hidden").id;
    let tickets = format!("workstreams/{workstream}/tickets");
    let closed = "archive/workstreams";
    let locked = [closed, &runs, &tickets];
    let found = while_locked(&sandbox, &locked, || overview(&sandbox));
    assert_eq!(unreadable(&found), locked);
    assert_eq!(ids(&found["runs"]), [worker.id()]);
    assert_eq!(found["leases"].as_array().unwrap().len(), 2);

    let found = while_locked(&sandbox, &["workstreams"], || overview(&sandbox));
    assert_eq!(unreadable(&found), ["workstreams"]);
    assert_eq!(found["leases"].as_array().unwrap().len(), 1);
}

#[test]
fn other_commands_take_no_folder_of_tickets_for_an_empty_one() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    Worker::start(&dispatcher);
    let tickets = Path::new(&dispatcher.folder).parent().unwrap();
    let tickets = tickets.to_str().unwrap();
    while_locked(&sandbox, &[tickets], || {
        for command in [["ticket", "list"], ["run", "clean"]] {
            let error = sandbox.fail(&command);
            assert!(error.contains(tickets), "{error}");
        }
        let wait = ["wait", "--json", "--timeout", "0s"];
        let waited: Value = serde_json::from_str(&sandbox.succeed_as(ALICE, &wait)).unwrap();
        assert_eq!(waited["ended"], "timed_out");
    });
}
