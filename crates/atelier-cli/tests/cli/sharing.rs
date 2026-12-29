use std::fs;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, Dispatcher, sandbox, wait_until};
use crate::paseo::Fault;
use crate::support::{stderr_of_refused, stdout_of};
use crate::worker::{Worker, change, probe};

fn head(worker: &Worker) -> [String; 2] {
    [
        worker.git(&["branch", "--show-current"]).trim().to_owned(),
        worker.git(&["rev-parse", "HEAD"]).trim().to_owned(),
    ]
}

fn refused(dispatcher: &Dispatcher, kind: &str) -> String {
    let sandbox = dispatcher.sandbox;
    let before = (sandbox.commits(), dispatcher.branches());
    let error = dispatcher.fail(kind, &[]);
    assert_eq!((sandbox.commits(), dispatcher.branches()), before);
    error
}

#[test]
fn a_later_run_works_in_the_same_workspace_on_a_branch_of_its_own() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "change");
    let commit = first.commit();
    first.abandon();
    let pushed = dispatcher.site.push_from_elsewhere();

    let second = Worker::start(&dispatcher, "probe");

    assert_eq!(second.workspace(), first.workspace());
    assert_eq!(sandbox.paseo.workspaces(), 1);
    assert_eq!(head(&second), [second.branch(), pushed.clone()]);
    assert_eq!(dispatcher.recorded("02")["base_commit"], *pushed);
    let tip = dispatcher.site.git(&["rev-parse", &first.branch()]);
    assert_eq!(tip.trim(), commit);
    assert!(sandbox.paseo.is_archived(&first.agent));
    assert!(!sandbox.paseo.is_archived(&second.agent));

    let [new, shared] = ["01", "02"].map(|number| dispatcher.brief(number));
    assert!(new.contains("a worktree made for this run"), "{new}");
    assert!(!shared.contains("made for this run"), "{shared}");
    let place = format!(
        "in the worktree that earlier runs of this ticket used, on the new branch `{}`",
        second.branch()
    );
    assert!(shared.contains(&place), "{shared}");
}

#[test]
fn a_run_is_refused_while_an_earlier_one_in_the_repository_is_open() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher, "change");
    let error = refused(&dispatcher, "probe");
    assert!(error.contains(&worker.id()), "{error}");
    assert!(error.contains("continue it, or end it"), "{error}");

    worker.reports(1, &change("completed"));
    worker.collect();
    sandbox.paseo.end_turn(&worker.agent);
    assert!(refused(&dispatcher, "change").contains(&worker.id()));

    let elsewhere = Worker::start_elsewhere(&dispatcher, "change");
    assert_ne!(elsewhere.workspace(), worker.workspace());
    dispatcher.end("01", "abandoned");
    let probing = Worker::start(&dispatcher, "probe");
    let error = refused(&dispatcher, "change");
    assert!(error.contains(&probing.id()), "{error}");
    assert!(error.contains("collect its report"), "{error}");
}

#[test]
fn of_two_starts_at_the_same_time_one_is_refused() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let starts = [(); 2].map(|()| dispatcher.spawn("probe"));
    let outputs = starts.map(|start| start.wait_with_output().unwrap());
    let (started, refused): (Vec<_>, Vec<_>) = outputs
        .into_iter()
        .partition(|output| output.status.success());
    assert_eq!((started.len(), refused.len()), (1, 1));
    for output in refused {
        let error = stderr_of_refused(output);
        assert!(error.contains("still open"), "{error}");
    }
    assert_eq!(sandbox.paseo.workspaces(), 1);
}

#[test]
fn uncommitted_changes_are_named_and_never_touched() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "change");
    first.abandon();
    let worktree = first.worktree();
    let note = format!("{worktree}/note.md");
    fs::write(&note, "unsaved\n").unwrap();

    let error = refused(&dispatcher, "change");

    assert!(
        error.contains(worktree.trim_start_matches("/private")) && error.contains("uncommitted"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(&note).unwrap(), "unsaved\n");
    assert_eq!(first.git(&["stash", "list"]), "");
    fs::remove_file(note).unwrap();
    dispatcher.start("change", &[]);
}

#[test]
fn a_worktree_on_no_branch_is_refused_because_its_commits_would_be_lost() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "probe");
    first.abandon();
    first.git(&["switch", "--quiet", "--detach"]);
    let error = refused(&dispatcher, "change");
    assert!(error.contains("is on no branch"), "{error}");
}

#[test]
fn a_run_is_refused_while_an_earlier_worker_is_still_at_work() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "probe");
    first.reports(1, &probe("answered"));
    first.collect();
    let error = refused(&dispatcher, "change");
    assert!(
        error.contains(&first.id()) && error.contains("has not ended"),
        "{error}"
    );
    sandbox.paseo.fail_with(Fault::Refusing("inspect"));
    sandbox.paseo.end_turn(&first.agent);
    let error = refused(&dispatcher, "change");
    assert!(error.contains("The fake refuses"), "{error}");
}

#[test]
fn a_workspace_that_is_gone_is_replaced_by_a_new_one() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "probe");
    first.abandon();
    sandbox.paseo.lose_workspace(&first.workspace());
    let second = Worker::start(&dispatcher, "probe");
    assert_ne!(second.workspace(), first.workspace());
    assert!(dispatcher.brief("02").contains("made for this run"));

    second.abandon();
    let gone = dispatcher.site.git(&["worktree", "list"]);
    let line = gone.lines().find(|line| line.contains(&second.branch()));
    let path = line.unwrap().split_whitespace().next().unwrap();
    fs::remove_dir_all(path).unwrap();
    let third = Worker::start(&dispatcher, "probe");
    assert_ne!(third.workspace(), second.workspace());
}

#[test]
fn of_several_workspaces_the_newest_that_is_still_there_is_used() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "probe");
    first.abandon();
    let neighbour = dispatcher.another();
    let other = Worker::start(&neighbour, "probe");
    other.abandon();
    let mut second = dispatcher.recorded("01");
    second["worker"]["workspace"] = json!(other.workspace());
    let record = format!("{}/runs/02/run.json", dispatcher.folder);
    sandbox.write(&record, &second.to_string());
    sandbox.git(&["add", &record]);
    sandbox.git(&["commit", "--quiet", "-m", "as it used to be"]);

    let third = Worker::start(&dispatcher, "probe");
    assert_eq!(third.workspace(), other.workspace());
    third.abandon();
    sandbox.paseo.lose_workspace(&other.workspace());
    assert_eq!(
        Worker::start(&dispatcher, "probe").workspace(),
        first.workspace()
    );
}

#[test]
fn a_start_that_fails_leaves_the_worktree_as_it_was() {
    for (fault, is_unsure) in [
        (Fault::Refusing("run"), false),
        (Fault::GarbledAfter("run"), true),
    ] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        let first = Worker::start(&dispatcher, "change");
        first.commit();
        first.abandon();
        let before = (head(&first), dispatcher.branches());
        dispatcher.site.push_from_elsewhere();
        sandbox.paseo.fail_with(fault);

        let error = dispatcher.fail("change", &[]);

        assert!(error.contains("could not start the worker"), "{error}");
        assert_eq!((head(&first), dispatcher.branches()), before);
        assert_eq!(sandbox.paseo.workspaces(), 1);
        assert!(!sandbox.paseo.is_archived(&first.agent));
        let end = &dispatcher.recorded("02")["end"];
        assert_eq!(end["outcome"], "failed");
        let left = &end["failed_dispatch"]["left_behind"];
        assert_eq!(left.is_array(), is_unsure, "{left}");
        assert_eq!(error.contains("left behind"), is_unsure, "{error}");
        if is_unsure {
            assert_eq!(left[0]["what"], "worker");
            assert!(error.contains("possibly a new agent"), "{error}");
        }

        sandbox.paseo.recover_from(fault);
        for agent in sandbox.paseo.agents_in_workspaces() {
            sandbox.paseo.end_turn(&agent);
        }
        let third = Worker::start(&dispatcher, "change");
        assert_eq!(third.workspace(), first.workspace());
    }
}

#[test]
fn a_worktree_that_cannot_be_switched_stays_where_it_is() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "change");
    first.abandon();
    let before = head(&first);
    let lock = first.git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "HEAD.lock",
    ]);
    fs::write(lock.trim(), "").unwrap();

    let error = dispatcher.fail("change", &[]);

    assert!(error.contains("could not switch the worktree"), "{error}");
    fs::remove_file(lock.trim()).unwrap();
    assert_eq!(head(&first), before);
    let failure = &dispatcher.recorded("02")["end"]["failed_dispatch"];
    assert_eq!(failure["step"], "switch_branch");
    assert_eq!(sandbox.paseo.agents_in_workspaces().len(), 1);
}

#[test]
fn a_start_that_was_ended_does_not_switch_the_worktree_of_a_newer_run() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    Worker::start(&dispatcher, "change").abandon();
    sandbox.paseo.hold_next("run");
    let late = dispatcher.spawn("change");
    wait_until(|| sandbox.paseo.is_holding("run"));
    dispatcher.end("02", "abandoned");
    let third = Worker::start(&dispatcher, "change");
    let before = head(&third);
    sandbox.paseo.let_go("run");

    let error = stderr_of_refused(late.wait_with_output().unwrap());

    assert!(error.contains("already ended, as abandoned"), "{error}");
    assert_eq!(head(&third), before);
    assert_eq!(before[0], third.branch());
    assert!(!dispatcher.branches().contains(&dispatcher.branch("02")));
    assert!(!sandbox.paseo.is_archived(&third.agent));
}

#[test]
fn a_file_that_git_ignores_is_not_overwritten() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "change");
    let local = format!("{}/local.txt", first.worktree());
    fs::write(&local, "theirs\n").unwrap();
    first.git(&["add", "local.txt"]);
    first.commit();
    first.git(&["push", "--quiet", "origin", "HEAD:main"]);
    first.git(&["rm", "--quiet", "local.txt"]);
    fs::write(format!("{}/.gitignore", first.worktree()), "local.txt\n").unwrap();
    first.git(&["add", ".gitignore"]);
    first.commit();
    first.abandon();
    fs::write(&local, "mine\n").unwrap();

    let error = dispatcher.fail("change", &[]);

    assert!(error.contains("could not switch the worktree"), "{error}");
    assert_eq!(fs::read_to_string(&local).unwrap(), "mine\n");
    assert_eq!(head(&first)[0], first.branch());
}

#[test]
fn a_worker_that_cannot_be_recorded_is_stopped_and_its_branch_is_removed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "change");
    first.abandon();
    let before = (head(&first), dispatcher.branches());
    sandbox.paseo.pause("run");
    let start = dispatcher.spawn("change");
    wait_until(|| dispatcher.branches().contains(&dispatcher.branch("02")));
    sandbox.refuse_commits();
    sandbox.paseo.resume("run");

    let error = stderr_of_refused(start.wait_with_output().unwrap());

    assert!(error.contains("could not record the worker"), "{error}");
    assert!(!error.contains("left behind"), "{error}");
    assert_eq!((head(&first), dispatcher.branches()), before);
    assert_eq!(sandbox.paseo.workspaces(), 1);
    assert!(!sandbox.paseo.is_archived(&first.agent));
    for agent in sandbox.paseo.agents_in_workspaces() {
        assert_eq!(sandbox.paseo.is_archived(&agent), agent != first.agent);
    }
}

#[test]
fn an_earlier_worker_that_cannot_be_archived_is_named_and_the_run_goes_on() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher, "probe");
    first.abandon();
    sandbox.paseo.fail_with(Fault::Refusing("archive"));
    let started: Value = dispatcher.start("probe", &[]);
    let kept = &started["kept_agents"];
    assert_eq!(kept[0]["run"], first.id());
    assert_eq!(kept[0]["agent"], *first.agent);
    assert!(kept[0]["reason"].as_str().unwrap().contains("refuses"));
    assert_eq!(dispatcher.recorded("02").get("end"), None);

    Worker::of(&dispatcher, &started).abandon();
    let args = dispatcher.args("probe", &[]);
    let text = stdout_of(sandbox.atelier_as(ALICE, &args).output().unwrap());
    let named = format!(
        "could not archive the agent {} of {}",
        first.agent,
        first.id()
    );
    assert!(text.contains(&named), "{text}");
}
