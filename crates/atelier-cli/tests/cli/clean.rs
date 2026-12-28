use serde_json::{Value, json};

use crate::dispatcher::{Dispatcher, sandbox};
use crate::paseo::{Agent, Fault};
use crate::support::Sandbox;
use crate::worker::{Worker, change, probe};

fn worktree(sandbox: &Sandbox, worker: &Worker, args: &[&str]) -> String {
    let branch = worker.branch();
    let list = worker
        .dispatcher
        .site
        .git(&["worktree", "list", "--porcelain"]);
    let path = list
        .lines()
        .filter_map(|line| line.strip_prefix("worktree "))
        .find(|path| path.ends_with(&branch))
        .unwrap();
    sandbox.git(&[&["-C", path], args].concat())
}

fn commit(sandbox: &Sandbox, worker: &Worker) -> String {
    let empty = ["commit", "--quiet", "--allow-empty", "-m", "work"];
    worktree(sandbox, worker, &empty);
    let head = worktree(sandbox, worker, &["rev-parse", "HEAD"]);
    head.trim().to_owned()
}

fn clean(sandbox: &Sandbox) -> (bool, Value) {
    let output = sandbox.atelier(&["run", "clean", "--json"]).output();
    let output = output.unwrap();
    let cleaning = serde_json::from_slice(&output.stdout).unwrap();
    (output.status.success(), cleaning)
}

fn kept_reason(sandbox: &Sandbox, worker: &Worker) -> String {
    let (is_complete, cleaning) = clean(sandbox);
    assert!(!is_complete);
    assert_eq!(cleaning["archived"], json!([]));
    let kept = &cleaning["kept"][0];
    assert_eq!(kept["run"], worker.id());
    assert_eq!(kept["workspace"], worker.workspace());
    assert!(!sandbox.paseo.is_archived(&worker.agent));
    kept["reason"].as_str().unwrap().to_owned()
}

#[test]
fn a_worker_is_archived_with_the_report_that_ends_its_run() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    for (kind, report) in [
        ("probe", probe("answered")),
        ("change", change("rejected")),
        ("change", change("failed")),
    ] {
        let worker = Worker::start(&dispatcher, kind);
        worker.reports(1, &report);
        sandbox.paseo.end_turn(&worker.agent);

        assert_eq!(worker.collect()["kept"], Value::Null);

        assert!(sandbox.paseo.is_archived(&worker.agent));
        assert_eq!(sandbox.paseo.workspaces(), 0);
    }
    assert_eq!(clean(&sandbox), (true, json!({"archived": [], "kept": []})));
}

#[test]
fn the_worker_of_a_completed_change_stays() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    worker.reports(1, &change("completed"));
    sandbox.paseo.end_turn(&worker.agent);
    assert_eq!(worker.collect()["kept"], Value::Null);
    assert_eq!(clean(&sandbox), (true, json!({"archived": [], "kept": []})));
    assert!(!sandbox.paseo.is_archived(&worker.agent));
}

#[test]
fn a_worker_is_kept_until_its_turn_has_ended() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "probe");
    worker.reports(1, &probe("answered"));

    let kept = &worker.collect()["kept"];

    assert_eq!(kept["run"], worker.id());
    assert_eq!(kept["workspace"], worker.workspace());
    let reason = kept["reason"].as_str().unwrap();
    assert!(reason.contains("turn has not ended"), "{reason}");
    assert_eq!(kept_reason(&sandbox, &worker), reason);
    let text = sandbox.succeed(&["run", "collect", &worker.id()]);
    assert!(text.contains(&worker.workspace()), "{text}");

    sandbox.paseo.end_turn(&worker.agent);
    let archived = json!([{"run": worker.id(), "workspace": worker.workspace()}]);
    let cleaned = json!({"archived": archived, "kept": []});
    assert_eq!(clean(&sandbox), (true, cleaned));
    assert!(sandbox.paseo.is_archived(&worker.agent));
}

#[test]
fn work_that_is_not_on_github_is_kept_until_it_is() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    worker.reports(1, &change("failed"));
    sandbox.paseo.end_turn(&worker.agent);
    let first = commit(&sandbox, &worker);
    let reason = worker.collect()["kept"]["reason"].to_string();
    assert!(reason.contains(&first), "{reason}");

    let push = ["push", "--quiet", "origin", "HEAD"];
    worktree(&sandbox, &worker, &push);
    let second = commit(&sandbox, &worker);
    assert!(kept_reason(&sandbox, &worker).contains(&second));

    worktree(&sandbox, &worker, &push);
    commit(&sandbox, &worker);
    worktree(&sandbox, &worker, &push);
    worktree(&sandbox, &worker, &["reset", "--quiet", "--hard", "HEAD~1"]);
    let note = worktree(&sandbox, &worker, &["rev-parse", "--show-toplevel"]);
    let note = format!("{}/note.md", note.trim());
    std::fs::write(&note, "unsaved\n").unwrap();
    assert!(kept_reason(&sandbox, &worker).contains("uncommitted"));

    std::fs::remove_file(note).unwrap();
    assert!(clean(&sandbox).0);
    assert!(sandbox.paseo.is_archived(&worker.agent));
}

#[test]
fn a_workspace_whose_directory_is_gone_is_kept_because_its_work_cannot_be_checked() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    worker.reports(1, &change("failed"));
    sandbox.paseo.end_turn(&worker.agent);
    let path = worktree(&sandbox, &worker, &["rev-parse", "--show-toplevel"]);
    std::fs::remove_dir_all(path.trim()).unwrap();
    worker.collect();
    let reason = kept_reason(&sandbox, &worker);
    assert!(reason.contains("does not exist"), "{reason}");
}

#[test]
fn a_commit_counts_as_pushed_if_a_branch_that_was_never_fetched_contains_it() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    worker.reports(1, &change("failed"));
    sandbox.paseo.end_turn(&worker.agent);
    commit(&sandbox, &worker);
    worktree(
        &sandbox,
        &worker,
        &["push", "--quiet", "origin", "HEAD:side"],
    );
    let elsewhere = tempfile::tempdir().unwrap();
    let clone = elsewhere.path().join("clone");
    let clone = clone.to_str().unwrap();
    let origin = dispatcher.site.git(&["remote", "get-url", "origin"]);
    sandbox.git(&["clone", "--quiet", "--branch", "side", origin.trim(), clone]);
    for args in [
        &["commit", "--quiet", "--allow-empty", "-m", "on top"][..],
        &["push", "--quiet", "origin", "side"],
    ] {
        sandbox.git(&[&["-C", clone], args].concat());
    }

    assert_eq!(worker.collect()["kept"], Value::Null);
    assert!(sandbox.paseo.is_archived(&worker.agent));
}

#[test]
fn trouble_with_paseo_keeps_the_worker_but_never_the_report() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    for (fault, expected) in [
        (Fault::KeepingDirectories, "is still there"),
        (Fault::Refusing("workspace archive"), "The fake refuses"),
        (Fault::Refusing("workspace ls"), "The fake refuses"),
    ] {
        let worker = Worker::start(&dispatcher, "probe");
        worker.reports(1, &probe("answered"));
        sandbox.paseo.end_turn(&worker.agent);
        sandbox.paseo.fail_with(fault);
        let reason = worker.collect()["kept"]["reason"].to_string();
        assert!(reason.contains(expected), "{reason}");
        assert!(worker.saved().is_some());
    }
    let error = sandbox.fail(&["run", "clean"]);
    assert!(error.contains("The fake refuses"), "{error}");
}

#[test]
fn a_workspace_without_its_agent_is_archived_and_an_unreadable_run_is_named() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let [gone, damaged] = ["probe", "probe"].map(|kind| {
        let worker = Worker::start(&dispatcher, kind);
        worker.reports(1, &probe("answered"));
        worker.collect();
        worker
    });
    sandbox.paseo.set(&gone.agent, Agent::Deleted);
    sandbox.write(&damaged.path("run.json"), "{");
    let output = sandbox.atelier(&["run", "clean"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let [text, error] = [output.stdout, output.stderr].map(|out| String::from_utf8(out).unwrap());
    assert!(text.contains("archived the workspace"), "{text}");
    assert!(error.contains(&damaged.id()), "{error}");
}
