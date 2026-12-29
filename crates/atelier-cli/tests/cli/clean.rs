use std::fs;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, Dispatcher, sandbox};
use crate::paseo::{Agent, Fault};
use crate::support::Sandbox;
use crate::worker::{Worker, change, probe};

fn clean(sandbox: &Sandbox) -> (bool, Value) {
    let output = sandbox.atelier(&["run", "clean", "--json"]).output();
    let output = output.unwrap();
    let cleaning = serde_json::from_slice(&output.stdout).unwrap();
    (output.status.success(), cleaning)
}

fn scrap(dispatcher: &Dispatcher) -> Value {
    let scrap = ["ticket", "scrap", &dispatcher.ticket, "--json"];
    let scrapped = dispatcher.sandbox.succeed_as(ALICE, &scrap);
    let scrapped: Value = serde_json::from_str(&scrapped).unwrap();
    assert_eq!(scrapped["status"], "scrapped");
    scrapped["kept"].clone()
}

fn reason(kept: &Value, worker: &Worker, workspace: &str) -> String {
    assert_eq!(kept.as_array().unwrap().len(), 1, "{kept}");
    assert_eq!(kept[0]["run"], worker.id());
    assert_eq!(kept[0]["workspace"], workspace);
    assert!(!worker.dispatcher.sandbox.paseo.is_archived(&worker.agent));
    kept[0]["reason"].as_str().unwrap().to_owned()
}

fn kept_reason(worker: &Worker, workspace: &str) -> String {
    let (is_complete, cleaning) = clean(worker.dispatcher.sandbox);
    assert!(!is_complete);
    assert_eq!(cleaning["archived"], json!([]));
    reason(&cleaning["kept"], worker, workspace)
}

fn ended<'a>(dispatcher: &'a Dispatcher<'a>, kind: &str, report: &Value) -> Worker<'a> {
    let worker = Worker::start(dispatcher, kind);
    worker.reports(1, report);
    dispatcher.sandbox.paseo.end_turn(&worker.agent);
    assert_eq!(worker.collect().get("kept"), None);
    worker
}

#[test]
fn a_workspace_stays_when_its_run_ends_and_goes_when_the_ticket_closes() {
    let sandbox = sandbox();
    let first = Dispatcher::ready(&sandbox);
    let nothing = (true, json!({"archived": [], "kept": []}));
    for (kind, report) in [
        ("probe", probe("answered")),
        ("change", change("rejected")),
        ("change", change("failed")),
        ("change", change("completed")),
    ] {
        let dispatcher = first.another();
        let worker = ended(&dispatcher, kind, &report);
        assert_eq!(clean(&sandbox), nothing);
        assert!(!sandbox.paseo.is_archived(&worker.agent));

        assert_eq!(scrap(&dispatcher), json!([]));

        assert!(sandbox.paseo.is_archived(&worker.agent));
        assert_eq!(sandbox.paseo.workspaces(), 0);
        assert_eq!(clean(&sandbox), nothing);
    }
}

#[test]
fn a_ticket_that_is_done_without_a_pr_names_the_workspace_it_kept() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "probe");
    worker.reports(1, &probe("answered"));
    worker.collect();
    let workspace = worker.workspace();

    let accept = ["ticket", "accept", &dispatcher.ticket, "--json"];
    let accepted: Value = serde_json::from_str(&sandbox.succeed_as(ALICE, &accept)).unwrap();

    assert_eq!(accepted["status"], "done");
    let first = reason(&accepted["kept"], &worker, &workspace);
    assert!(first.contains(&worker.id()), "{first}");
    assert!(first.contains("has not ended"), "{first}");
    assert_eq!(kept_reason(&worker, &workspace), first);

    sandbox.paseo.end_turn(&worker.agent);
    let archived = json!([{"run": worker.id(), "workspace": workspace}]);
    let cleaned = json!({"archived": archived, "kept": []});
    assert_eq!(clean(&sandbox), (true, cleaned));
    assert!(sandbox.paseo.is_archived(&worker.agent));
}

#[test]
fn the_text_of_a_scrap_names_what_was_kept() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "probe");
    let text = sandbox.succeed_as(ALICE, &["ticket", "scrap", &dispatcher.ticket]);
    let kept = format!(
        "kept the workspace {} of {}",
        worker.workspace(),
        worker.id()
    );
    assert!(text.contains(&kept), "{text}");
}

#[test]
fn a_change_that_is_not_on_github_is_kept_until_it_is() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = ended(&dispatcher, "change", &change("failed"));
    let workspace = worker.workspace();
    let first = worker.commit();
    let kept = reason(&scrap(&dispatcher), &worker, &workspace);
    assert!(kept.contains(&first), "{kept}");

    let push = ["push", "--quiet", "origin", "HEAD"];
    worker.git(&push);
    let second = worker.commit();
    assert!(kept_reason(&worker, &workspace).contains(&second));

    worker.git(&push);
    worker.commit();
    worker.git(&push);
    worker.git(&["reset", "--quiet", "--hard", "HEAD~1"]);
    let note = format!("{}/note.md", worker.worktree());
    fs::write(&note, "unsaved\n").unwrap();
    assert!(kept_reason(&worker, &workspace).contains("uncommitted"));

    fs::remove_file(note).unwrap();
    assert!(clean(&sandbox).0);
    assert!(sandbox.paseo.is_archived(&worker.agent));
}

#[test]
fn a_probe_leaves_its_commits_on_the_local_branch() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = ended(&dispatcher, "probe", &probe("answered"));
    let commit = worker.commit();
    let note = format!("{}/note.md", worker.worktree());
    fs::write(&note, "unsaved\n").unwrap();
    let workspace = worker.workspace();
    let kept = reason(&scrap(&dispatcher), &worker, &workspace);
    assert!(kept.contains("uncommitted"), "{kept}");

    fs::remove_file(note).unwrap();
    assert!(clean(&sandbox).0);
    let tip = dispatcher.site.git(&["rev-parse", &worker.branch()]);
    assert_eq!(tip.trim(), commit);
}

#[test]
fn a_workspace_whose_directory_is_gone_is_kept_because_its_work_cannot_be_checked() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = ended(&dispatcher, "change", &change("failed"));
    fs::remove_dir_all(worker.worktree()).unwrap();
    let kept = reason(&scrap(&dispatcher), &worker, &worker.workspace());
    assert!(kept.contains("does not exist"), "{kept}");
}

#[test]
fn a_commit_counts_as_pushed_if_a_branch_that_was_never_fetched_contains_it() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = ended(&dispatcher, "change", &change("failed"));
    worker.commit();
    worker.git(&["push", "--quiet", "origin", "HEAD:side"]);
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

    assert_eq!(scrap(&dispatcher), json!([]));
    assert!(sandbox.paseo.is_archived(&worker.agent));
}

#[test]
fn trouble_with_paseo_keeps_the_workspace_but_never_the_ticket_open() {
    let sandbox = sandbox();
    let first = Dispatcher::ready(&sandbox);
    for (fault, expected) in [
        (Fault::KeepingDirectories, "is still there"),
        (Fault::Refusing("workspace archive"), "The fake refuses"),
        (Fault::Refusing("workspace ls"), "The fake refuses"),
    ] {
        let dispatcher = first.another();
        ended(&dispatcher, "probe", &probe("answered"));
        sandbox.paseo.fail_with(fault);
        let kept = scrap(&dispatcher)[0]["reason"].to_string();
        assert!(kept.contains(expected), "{kept}");
    }
    let error = sandbox.fail(&["run", "clean"]);
    assert!(error.contains("The fake refuses"), "{error}");
}

#[test]
fn a_workspace_without_its_agent_is_archived_and_an_unreadable_run_is_named() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let [gone, damaged] = ["probe", "probe"].map(|kind| Worker::start_elsewhere(&dispatcher, kind));
    scrap(&dispatcher);
    sandbox.paseo.set(&gone.agent, Agent::Deleted);
    let record = format!("archive/{}", damaged.path("run.json"));
    sandbox.write(&record, "{");
    let output = sandbox.atelier(&["run", "clean"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let [text, error] = [output.stdout, output.stderr].map(|out| String::from_utf8(out).unwrap());
    assert!(text.contains("archived the workspace"), "{text}");
    assert!(error.contains(&record), "{error}");
}

#[test]
fn a_shared_workspace_is_archived_once_and_not_while_any_worker_in_it_is_busy() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "change");
    first.abandon();
    let second = ended(&dispatcher, "probe", &probe("answered"));
    let workspace = second.workspace();
    let elsewhere = Worker::start_elsewhere(&dispatcher, "probe");
    sandbox.paseo.end_turn(&elsewhere.agent);
    let other = elsewhere.workspace();
    sandbox.paseo.set(&first.agent, Agent::Running);

    let kept = reason(&scrap(&dispatcher), &second, &workspace);

    assert!(kept.contains(&first.id()), "{kept}");
    assert!(sandbox.paseo.is_archived(&elsewhere.agent));
    assert_ne!(other, workspace);
    sandbox.paseo.end_turn(&first.agent);
    let archived = json!([{"run": second.id(), "workspace": workspace}]);
    let cleaned = json!({"archived": archived, "kept": []});
    assert_eq!(clean(&sandbox), (true, cleaned));
}
