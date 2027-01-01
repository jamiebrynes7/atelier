use std::fs;

use jiff::Timestamp;
use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, Dispatcher, sandbox};
use crate::github::{HEAD, NEWER};
use crate::merge::{deliver, delivered};
use crate::paseo::{Agent, Fault};
use crate::support::Sandbox;
use crate::worker::{PR, Worker, change};

const SECOND_PR: &str = "https://github.com/me/site/pull/42";
const MARK: &str = "  (merged, not closed)";

fn merged<'a>(dispatcher: &'a Dispatcher<'a>) -> Worker<'a> {
    let worker = delivered(dispatcher);
    dispatcher.sandbox.paseo.end_turn(&worker.agent);
    dispatcher.accept(&[HEAD]);
    merge_now(dispatcher.sandbox, PR, HEAD);
    dispatcher.merge();
    worker
}

fn merge_now(sandbox: &Sandbox, pr: &str, head: &str) {
    let now = Timestamp::from_second(Timestamp::now().as_second()).unwrap();
    let merged = json!({"state": "MERGED", "mergedAt": now, "mergeStateStatus": "UNKNOWN"});
    sandbox.github.set(pr, head, &merged);
}

fn listed(sandbox: &Sandbox) -> Vec<(String, String)> {
    let reconciled = sandbox.json(&["reconcile"]);
    let findings = reconciled["findings"].as_array().unwrap().iter();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    findings
        .map(|finding| (text(&finding["run"]), text(&finding["finding"])))
        .collect()
}

fn list(sandbox: &Sandbox) -> String {
    sandbox.succeed(&["ticket", "list"])
}

fn is_marked(sandbox: &Sandbox, ticket: &str) -> bool {
    let listing = sandbox.json(&["ticket", "list"]);
    let mut tickets = listing["tickets"].as_array().unwrap().iter();
    let listed = tickets.find(|listed| listed["id"] == ticket).unwrap();
    listed["merged_not_closed"].as_bool().unwrap()
}

impl Dispatcher<'_> {
    fn close_refused(&self) -> String {
        self.refused_without_a_commit(&["ticket", "close", &self.ticket])
    }
}

#[test]
fn closing_a_merged_ticket_archives_it_with_its_workspace_in_one_commit() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = merged(&dispatcher);
    assert_eq!(sandbox.paseo.workspaces(), 1);
    let commits = sandbox.commits();

    let closed = dispatcher.close();

    assert_eq!(closed["status"], "done");
    assert_eq!(closed["lease"], Value::Null);
    assert_eq!(closed["kept"], json!([]));
    let path = format!("archive/{}/ticket.md", dispatcher.folder);
    assert_eq!(closed["path"], *path);
    assert!(!sandbox.path(&dispatcher.folder).exists());
    assert_eq!(sandbox.commits(), commits + 1);
    assert!(sandbox.files_in_last_commit().contains(&path));
    assert!(sandbox.paseo.is_archived(&worker.agent));
    assert_eq!(sandbox.paseo.workspaces(), 0);
    let events = sandbox.recorded_events(&dispatcher.ticket);
    let released = events.iter().filter(|event| event["kind"] == "released");
    assert_eq!(released.count(), 1);
    let last = sandbox.status_changes(&dispatcher.ticket).pop().unwrap();
    assert_eq!(last, ("ready".to_owned(), "done".to_owned()));
    let again = dispatcher.close_refused();
    assert!(again.contains("is done"), "{again}");
}

#[test]
fn a_ticket_takes_two_merged_prs_before_it_is_closed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let waiting = dispatcher.another();
    let block = ["ticket", "block", &waiting.ticket, "--on"];
    sandbox.succeed(&[&block[..], &[&dispatcher.ticket]].concat());
    let first = merged(&dispatcher);
    let pushed = dispatcher.site.push_from_elsewhere();
    let blocked = sandbox.show(&waiting.ticket)["open_blockers"].clone();
    assert_eq!(blocked, json!([dispatcher.ticket]));

    let second = Worker::start(&dispatcher);

    assert_eq!(second.workspace(), first.workspace());
    assert_eq!(dispatcher.recorded("02")["base_commit"], *pushed);
    assert_eq!(second.git(&["rev-parse", "HEAD"]).trim(), pushed);
    let branch = second.git(&["branch", "--show-current"]);
    assert_eq!(branch.trim(), second.branch());
    let error = dispatcher.merge_refused(&["--approved"]);
    assert!(error.contains("only an accepted ticket"), "{error}");

    deliver(&second, 1, SECOND_PR);
    sandbox.paseo.end_turn(&second.agent);
    sandbox.github.open(SECOND_PR, NEWER);
    dispatcher.accept(&[NEWER]);
    let merged = dispatcher.merge();
    assert_eq!(merged["status"], "ready");
    let landed = merged["merged"].as_array().unwrap();
    assert_eq!(landed.len(), 1);
    assert_eq!(landed[0]["run"], second.id());

    assert_eq!(dispatcher.close()["kept"], json!([]));
    for worker in [&first, &second] {
        assert_eq!(worker.show()["end"]["outcome"], "landed");
    }
    assert_eq!(sandbox.paseo.workspaces(), 0);
    let changes = sandbox.status_changes(&dispatcher.ticket);
    let statuses: Vec<_> = changes.iter().map(|(_, to)| to.as_str()).collect();
    assert_eq!(
        statuses,
        ["ready", "accepted", "ready", "accepted", "ready", "done"]
    );
    let blocked = sandbox.show(&waiting.ticket)["open_blockers"].clone();
    assert_eq!(blocked, json!([]));
}

#[test]
fn a_ticket_is_not_closed_while_work_on_it_is_open() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = delivered(&dispatcher);
    let error = dispatcher.close_refused();
    assert!(
        error.contains(&worker.id()) && error.contains("still open"),
        "{error}"
    );
    dispatcher.accept(&[HEAD]);
    let error = dispatcher.close_refused();
    assert!(error.contains("`atelier ticket merge"), "{error}");
    assert_eq!(dispatcher.status(), "accepted");
}

#[test]
fn a_draft_and_a_ticket_that_delivers_an_answer_are_not_closed() {
    let sandbox = sandbox();
    let draft = Dispatcher::in_workstream(&sandbox);
    let error = draft.close_refused();
    assert!(error.contains("is draft"), "{error}");
    let answering = draft.another_of("probe");
    let error = answering.close_refused();
    let accept = "`atelier ticket accept <ticket> --outcome";
    assert!(error.contains(accept), "{error}");
    assert_eq!(answering.status(), "ready");
}

#[test]
fn another_live_thread_keeps_a_ticket_from_being_closed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let close = ["ticket", "close", &dispatcher.ticket];
    for error in [sandbox.fail(&close), sandbox.fail_as(BOB, &close)] {
        let holder = format!("leased by thread {ALICE}");
        assert!(error.contains(&holder), "{error}");
    }
    assert_eq!(dispatcher.status(), "ready");

    sandbox.paseo.set(ALICE, Agent::Archived);
    let text = sandbox.succeed(&close);
    let uncovered = "not covered by a landed run:\n  c1  They are listed\n";
    assert_eq!(text, format!("closed {}\n{uncovered}", dispatcher.ticket));
    assert_eq!(dispatcher.status(), "done");
}

#[test]
fn a_ticket_without_a_holder_or_a_run_is_closed_without_a_thread() {
    let sandbox = sandbox();
    let ticket = sandbox.add("Write to the team").id;
    sandbox.succeed(&["ticket", "ready", &ticket]);
    sandbox.succeed(&["ticket", "close", &ticket]);
    assert_eq!(sandbox.show(&ticket)["status"], "done");
}

#[test]
fn a_workspace_that_cannot_be_archived_leaves_the_ticket_closed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = merged(&dispatcher);
    let note = format!("{}/note.md", worker.worktree());
    fs::write(&note, "unsaved").unwrap();

    let kept = dispatcher.close()["kept"].to_string();

    assert!(kept.contains("uncommitted"), "{kept}");
    assert_eq!(dispatcher.status(), "done");
    fs::remove_file(note).unwrap();
    sandbox.succeed(&["run", "clean"]);
    assert!(sandbox.paseo.is_archived(&worker.agent));
}

#[test]
fn with_no_pr_pending_accept_points_to_the_command_that_goes_on() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    merged(&dispatcher);
    let error = dispatcher.accept_refused(&[HEAD]);
    assert!(error.contains("`atelier ticket close"), "{error}");

    let second = Worker::start(&dispatcher);
    deliver(&second, 1, SECOND_PR);
    sandbox.github.open(SECOND_PR, NEWER);
    dispatcher.accept(&[NEWER]);
    second.abandon();
    assert_eq!(dispatcher.status(), "accepted");
    let error = dispatcher.accept_refused(&[]);
    assert!(
        error.contains("`atelier ticket merge") && !error.contains("ticket close"),
        "{error}"
    );
    let merged = dispatcher.merge();
    assert_eq!(merged["status"], "ready");
    assert_eq!(merged["merged"], json!([]));
    assert_eq!(merged["options"].as_array().unwrap().len(), 2);
}

#[test]
fn a_ticket_that_nobody_holds_after_its_merge_is_marked_and_listed_until_it_is_closed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let ticket = dispatcher.ticket.as_str();
    let worker = merged(&dispatcher);
    assert!(!is_marked(&sandbox, ticket));
    assert!(list(&sandbox).contains("(in progress)"));
    assert_eq!(listed(&sandbox), []);

    sandbox.paseo.set(ALICE, Agent::Archived);
    assert!(is_marked(&sandbox, ticket));
    let text = list(&sandbox);
    assert!(
        text.contains(MARK) && !text.contains("lease dropped"),
        "{text}"
    );
    let workstream = sandbox.show(ticket)["workstream"].clone();
    let show = ["workstream", "show", workstream.as_str().unwrap()];
    assert_eq!(sandbox.json(&show)["tickets"][0]["merged_not_closed"], true);
    assert!(sandbox.succeed(&show).contains(MARK));
    sandbox.paseo.fail_with(Fault::Unreachable);
    assert!(!is_marked(&sandbox, ticket));
    assert!(list(&sandbox).contains("Paseo could not be asked"));
    sandbox.paseo.recover_from(Fault::Unreachable);

    sandbox.paseo.set(ALICE, Agent::Running);
    dispatcher.release();
    assert!(list(&sandbox).contains(MARK));
    let finding = [(worker.id(), "merged_not_closed".to_owned())];
    for _ in 0..2 {
        assert_eq!(listed(&sandbox), finding);
    }

    sandbox.succeed_as(BOB, &["ticket", "claim", ticket]);
    assert_eq!(listed(&sandbox), []);
    sandbox.succeed_as(BOB, &["ticket", "close", ticket]);
    assert_eq!(listed(&sandbox), []);
}

#[test]
fn a_ticket_with_an_open_run_after_its_merge_is_not_marked() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    merged(&dispatcher);
    let second = Worker::start(&dispatcher);
    dispatcher.release();
    assert!(!is_marked(&sandbox, &dispatcher.ticket));
    let found = [(second.id(), "thread_gone".to_owned())];
    assert_eq!(listed(&sandbox), found);
}

#[test]
fn the_old_runs_of_a_ticket_that_was_made_ready_again_do_not_count() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let ticket = dispatcher.ticket.as_str();
    merged(&dispatcher);
    dispatcher.close();
    sandbox.succeed(&["ticket", "reopen", ticket]);
    sandbox.succeed(&["ticket", "ready", ticket]);

    assert!(!is_marked(&sandbox, ticket));
    assert_eq!(listed(&sandbox), []);
    sandbox.succeed_as(ALICE, &["ticket", "claim", ticket]);
    let error = dispatcher.merge_refused(&["--approved"]);
    assert!(error.contains("only an accepted ticket"), "{error}");

    let again = Worker::start(&dispatcher);
    let mut report = change("completed");
    report["pr"] = json!(SECOND_PR);
    again.reports(1, &report);
    again.collect();
    sandbox.github.open(SECOND_PR, NEWER);
    dispatcher.accept(&[NEWER]);
    merge_now(&sandbox, SECOND_PR, NEWER);
    dispatcher.merge();
    dispatcher.release();
    let finding = (again.id(), "merged_not_closed".to_owned());
    assert_eq!(listed(&sandbox), [finding]);
}

#[test]
fn a_ticket_whose_runs_cannot_be_read_is_listed_unmarked_with_a_warning() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = merged(&dispatcher);
    dispatcher.release();
    let record = worker.path("run.json");
    sandbox.write(&record, "{");
    let output = sandbox.atelier(&["ticket", "list"]).output().unwrap();
    assert!(output.status.success());
    let [text, error] = [output.stdout, output.stderr].map(|out| String::from_utf8(out).unwrap());
    assert!(
        text.contains(&dispatcher.ticket) && !text.contains(MARK),
        "{text}"
    );
    assert!(error.contains(&record), "{error}");
}

#[test]
fn a_history_with_a_damaged_line_is_named_and_not_guessed_from() {
    for (is_reopened, damaged) in [(false, "run_ended"), (true, "status_changed")] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        let ticket = dispatcher.ticket.as_str();
        merged(&dispatcher);
        if is_reopened {
            dispatcher.close();
            sandbox.succeed(&["ticket", "reopen", ticket]);
            sandbox.succeed(&["ticket", "ready", ticket]);
        } else {
            dispatcher.release();
        }
        let path = format!("{}/history.jsonl", dispatcher.folder);
        let history = sandbox.read(&path);
        let mut lines: Vec<_> = history.lines().collect();
        let last = lines.iter().rposition(|line| line.contains(damaged));
        lines[last.unwrap()] = "{";
        sandbox.write(&path, &(lines.join("\n") + "\n"));

        for (command, succeeds) in [(&["ticket", "list"][..], true), (&["reconcile"], false)] {
            let output = sandbox.atelier(command).output().unwrap();
            assert_eq!(output.status.success(), succeeds, "{output:?}");
            let [text, error] =
                [output.stdout, output.stderr].map(|out| String::from_utf8(out).unwrap());
            assert!(!text.contains("not closed"), "{text}");
            assert!(error.contains(&path), "{error}");
        }
    }
}
