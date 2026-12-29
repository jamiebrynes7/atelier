use std::fs;
use std::process::Stdio;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, Dispatcher, sandbox, wait_until};
use crate::paseo::Agent;
use crate::support::{Sandbox, stderr_of_refused, stdout_of};
use crate::worker::{Worker, change, probe};

const OUTCOME: &str = "By age, says the user.\n\n- Unsure: drafts.\n";

fn state(sandbox: &Sandbox) -> (usize, String) {
    let status = ["status", "--porcelain", "--untracked-files=all"];
    (sandbox.commits(), sandbox.git(&status))
}

impl Dispatcher<'_> {
    fn accept_args<'b>(&'b self, options: &[&'b str]) -> Vec<&'b str> {
        [&["ticket", "accept", &self.ticket], options].concat()
    }

    fn accept_with(&self, outcome: &str) -> String {
        self.sandbox.write("found.md", outcome);
        let args = self.accept_args(&["--outcome", "found.md"]);
        self.sandbox.succeed_as(ALICE, &args)
    }

    fn not_accepted(&self, options: &[&str]) -> String {
        let before = state(self.sandbox);
        let error = self.sandbox.fail_as(ALICE, &self.accept_args(options));
        assert_eq!(state(self.sandbox), before);
        error
    }

    fn answered(&self) {
        let worker = Worker::start(self);
        worker.reports(1, &probe("answered"));
        worker.collect();
        self.sandbox.paseo.end_turn(&worker.agent);
    }

    fn outcome_path(&self) -> String {
        let shown = self.sandbox.show(&self.ticket);
        let path = shown["path"].as_str().unwrap();
        path.replace("ticket.md", "outcome.md")
    }

    fn block_on(&self, blocker: &Self) {
        let args = ["ticket", "block", &self.ticket, "--on", &blocker.ticket];
        self.sandbox.succeed(&args);
    }
}

#[test]
fn a_ticket_is_a_change_unless_it_is_said_to_be_a_probe() {
    let sandbox = Sandbox::studio();
    let change = sandbox.add("Build it");
    assert!(!sandbox.read(&change.path).contains("kind"));
    assert_eq!(sandbox.show(&change.id)["kind"], "change");

    let probe = sandbox.json(&["ticket", "add", "Is it fast?", "--kind", "probe"]);
    let id = probe["id"].as_str().unwrap();
    assert_eq!(probe["kind"], "probe");
    assert_eq!(sandbox.show(id), probe);
    let text = sandbox.succeed(&["ticket", "show", id]);
    assert!(text.contains("kind:         probe"), "{text}");
    let listed = sandbox.json(&["ticket", "list"]);
    let tickets = listed["tickets"].as_array().unwrap().iter();
    let kinds: Vec<_> = tickets
        .map(|ticket| (&ticket["id"], &ticket["kind"]))
        .collect();
    assert!(kinds.contains(&(&json!(change.id), &json!("change"))));
    assert!(kinds.contains(&(&json!(id), &json!("probe"))));
    for id in [id, &change.id] {
        let raw = sandbox.succeed(&["ticket", "show", id, "--json"]);
        assert_eq!(raw.matches("\"kind\"").count(), 1, "{raw}");
    }
    let text = sandbox.succeed(&["ticket", "list"]);
    assert_eq!(text.matches("(probe)").count(), 1, "{text}");
    assert!(text.contains("Is it fast?  (probe)"), "{text}");

    sandbox.succeed(&["ticket", "edit", &change.id, "--kind", "probe"]);
    assert_eq!(sandbox.show(&change.id)["kind"], "probe");
    sandbox.succeed(&["ticket", "edit", &change.id, "--kind", "change"]);
    assert!(!sandbox.read(&change.path).contains("kind"));
}

#[test]
fn the_kind_stays_once_a_ticket_is_ready_or_has_a_run() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let edit = |kind| ["ticket", "edit", &dispatcher.ticket, "--kind", kind];
    let commits = sandbox.commits();
    let error = sandbox.fail(&edit("probe"));
    assert!(error.contains("stays a change"), "{error}");
    assert_eq!(sandbox.commits(), commits);
    assert!(sandbox.succeed(&edit("change")).contains("nothing changed"));

    let worker = Worker::start(&dispatcher);
    worker.reports(1, &change("rejected"));
    worker.collect();
    assert_eq!(dispatcher.status(), "draft");
    let error = sandbox.fail(&edit("probe"));
    assert!(error.contains("stays a change"), "{error}");
}

#[test]
fn a_probe_is_approved_without_a_review_level() {
    let sandbox = Sandbox::studio();
    let probe = sandbox.json(&["ticket", "add", "Is it fast?", "--kind", "probe"]);
    let id = probe["id"].as_str().unwrap();
    for level in ["full", "light"] {
        let error = sandbox.fail(&["ticket", "ready", id, "--review", level]);
        assert!(error.contains("no review level"), "{error}");
    }
    assert_eq!(sandbox.show(id)["status"], "draft");
    let text = sandbox.succeed(&["ticket", "ready", id]);
    assert_eq!(text, format!("{id} is ready\n"));
    assert_eq!(sandbox.show(id)["review"], Value::Null);

    let change = sandbox.add("Build it").id;
    let text = sandbox.succeed(&["ticket", "ready", &change]);
    assert_eq!(text, format!("{change} is ready, with full review\n"));
}

#[test]
fn accepting_a_probe_saves_its_outcome_and_closes_it_in_one_commit() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    dispatcher.answered();
    let commits = sandbox.commits();

    let text = dispatcher.accept_with(OUTCOME);

    assert!(text.contains("saved its outcome"), "{text}");
    assert_eq!(sandbox.commits(), commits + 1);
    assert_eq!(dispatcher.status(), "done");
    let path = dispatcher.outcome_path();
    assert!(path.starts_with("archive/workstreams/"), "{path}");
    assert_eq!(sandbox.read(&path), OUTCOME);
    assert!(sandbox.files_in_last_commit().contains(&path));

    let shown = sandbox.show(&dispatcher.ticket);
    assert_eq!(shown["outcome"], OUTCOME.trim_end());
    assert_eq!(shown["lease"], Value::Null);
    let text = sandbox.succeed(&["ticket", "show", &dispatcher.ticket]);
    assert!(text.contains(OUTCOME), "{text}");
}

#[test]
fn an_outcome_can_come_from_stdin() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    dispatcher.answered();
    sandbox.write("found.md", OUTCOME);
    let mut accept = sandbox.atelier_as(ALICE, &dispatcher.accept_args(&["--outcome", "-"]));
    accept.stdin(Stdio::from(
        fs::File::open(sandbox.path("found.md")).unwrap(),
    ));
    stdout_of(accept.output().unwrap());
    assert_eq!(sandbox.read(&dispatcher.outcome_path()), OUTCOME);
}

#[test]
fn a_probe_without_an_outcome_or_an_answer_is_not_accepted() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    sandbox.write("found.md", OUTCOME);
    sandbox.write("empty.md", " \n");
    let with_outcome = ["--outcome", "found.md"];

    let error = dispatcher.not_accepted(&with_outcome);
    assert!(error.contains("has answered"), "{error}");
    let failed = Worker::start(&dispatcher);
    let error = dispatcher.not_accepted(&with_outcome);
    assert!(
        error.contains(&failed.id()) && error.contains("still open"),
        "{error}"
    );
    failed.reports(1, &probe("failed"));
    failed.collect();
    sandbox.paseo.end_turn(&failed.agent);
    assert_eq!(dispatcher.status(), "ready");
    let error = dispatcher.not_accepted(&with_outcome);
    assert!(error.contains("has answered"), "{error}");

    dispatcher.answered();
    let commit = dispatcher.site.head();
    for (options, expected) in [
        (&[][..], "with --outcome"),
        (&["--outcome", "empty.md"], "no text"),
        (&["--outcome", "none.md"], "could not read the outcome"),
        (&["--outcome", "found.md", "--checked", &commit], "no PR"),
    ] {
        let error = dispatcher.not_accepted(options);
        assert!(error.contains(expected), "{expected}: {error}");
    }
    let args = dispatcher.accept_args(&with_outcome);
    assert!(sandbox.fail_as(BOB, &args).contains("leased by"));

    let elsewhere = Worker::start_elsewhere(&dispatcher);
    let error = dispatcher.not_accepted(&with_outcome);
    assert!(error.contains(&elsewhere.id()), "{error}");
    elsewhere.abandon();
    dispatcher.accept_with(OUTCOME);
    assert_eq!(dispatcher.status(), "done");
}

#[test]
fn a_change_takes_no_outcome() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.write("found.md", OUTCOME);
    let error = dispatcher.not_accepted(&["--outcome", "found.md"]);
    assert!(error.contains("only a probe has an outcome"), "{error}");
}

#[test]
fn a_reopened_probe_keeps_its_outcome_until_a_new_one_replaces_it() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    dispatcher.answered();
    dispatcher.accept_with(OUTCOME);
    let ticket = &dispatcher.ticket;
    sandbox.succeed(&["ticket", "reopen", ticket]);
    assert_eq!(
        dispatcher.outcome_path(),
        format!("{}/outcome.md", dispatcher.folder)
    );
    assert_eq!(sandbox.read(&dispatcher.outcome_path()), OUTCOME);

    sandbox.succeed(&["ticket", "ready", ticket]);
    sandbox.succeed_as(ALICE, &["ticket", "claim", ticket]);
    let error = dispatcher.not_accepted(&[]);
    assert!(error.contains("--outcome"), "{error}");
    sandbox.write(&dispatcher.outcome_path(), "Not committed.\n");
    let error = dispatcher.not_accepted(&["--outcome", "found.md"]);
    assert!(error.contains("uncommitted changes"), "{error}");
    sandbox.write(&dispatcher.outcome_path(), OUTCOME);

    dispatcher.accept_with("By author.");
    assert_eq!(sandbox.read(&dispatcher.outcome_path()), "By author.\n");
}

#[test]
fn an_edited_outcome_is_committed_unless_it_is_empty_or_new() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    let by_hand = format!("{}/outcome.md", dispatcher.folder);
    sandbox.write(&by_hand, OUTCOME);
    let error = sandbox.fail(&["commit", &by_hand]);
    assert!(error.contains("was not saved by atelier"), "{error}");
    dispatcher.answered();
    for error in [error, dispatcher.not_accepted(&["--outcome", &by_hand])] {
        assert!(
            error.contains(&by_hand) && error.contains("out of the ticket's folder"),
            "{error}"
        );
    }
    fs::remove_file(sandbox.path(&by_hand)).unwrap();

    dispatcher.accept_with(OUTCOME);
    let path = dispatcher.outcome_path();
    sandbox.write(&path, "\n");
    let error = sandbox.fail(&["commit", &path]);
    assert!(
        error.contains(&path) && error.contains("is empty"),
        "{error}"
    );
    sandbox.write(&path, "Corrected.\n");
    sandbox.succeed(&["commit", &path]);
    assert_eq!(sandbox.files_in_last_commit(), [path]);
    assert_eq!(sandbox.show(&dispatcher.ticket)["outcome"], "Corrected.");
}

#[test]
fn a_brief_has_the_outcome_of_each_closed_probe_that_blocks_the_ticket() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let [answered, reopened, scrapped, behind] = [(); 4].map(|()| dispatcher.another_of("probe"));
    let delivered = dispatcher.another();
    for (probing, outcome) in [
        (&answered, OUTCOME),
        (&reopened, "Reopened."),
        (&scrapped, "Scrapped."),
        (&behind, "Behind."),
    ] {
        probing.answered();
        probing.accept_with(outcome);
    }
    answered
        .sandbox
        .succeed(&["ticket", "reopen", &reopened.ticket]);
    sandbox.succeed(&["ticket", "reopen", &scrapped.ticket]);
    sandbox.succeed(&["ticket", "scrap", &scrapped.ticket]);
    delivered.block_on(&behind);
    sandbox.succeed_as(ALICE, &delivered.accept_args(&[]));
    for blocker in [&answered, &reopened, &scrapped, &delivered] {
        dispatcher.block_on(blocker);
    }

    let first = Worker::start(&dispatcher);
    sandbox.paseo.end_turn(&first.agent);
    first.continued("gone", &[]);

    for number in ["01", "02"] {
        let brief = dispatcher.brief(number);
        let entry = format!(
            "## Outcomes of probes\n\nThis ticket waited for these probes. Each entry says what the probe found and what the user decided because of it.\n\n### {}: Show stale PRs\n\n{OUTCOME}\n## Criteria",
            answered.ticket
        );
        assert!(brief.contains(&entry), "{brief}");
        for absent in ["Reopened.", "Scrapped.", "Behind."] {
            assert!(!brief.contains(absent), "{absent}: {brief}");
        }
    }
}

#[test]
fn a_closed_probe_without_a_usable_outcome_refuses_the_start_and_names_the_file() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.paseo.end_turn(&worker.agent);
    let id = worker.id();
    let next = dispatcher.another();
    let probing = dispatcher.another_of("probe");
    probing.answered();
    probing.accept_with(OUTCOME);
    dispatcher.block_on(&probing);
    next.block_on(&probing);
    let path = probing.outcome_path();
    let (start, go_on) = (next.args(&[]), dispatcher.continuing(&id, "gone"));

    let is_refused_for = |cause: &str| {
        let workspaces = sandbox.paseo.workspaces();
        let before = (state(&sandbox), dispatcher.branches());
        for args in [&start, &go_on] {
            let error = sandbox.fail_as(ALICE, args);
            assert!(error.contains(cause), "{error}");
        }
        assert_eq!((state(&sandbox), dispatcher.branches()), before);
        assert_eq!(sandbox.paseo.workspaces(), workspaces);
    };
    sandbox.write(&path, " \n");
    is_refused_for(&path);
    fs::remove_file(sandbox.path(&path)).unwrap();
    is_refused_for(&path);
    sandbox.write(&path, OUTCOME);

    let ticket = path.replace("outcome.md", "ticket.md");
    let content = sandbox.read(&ticket);
    sandbox.write(&ticket, "<<<<<<< HEAD\n");
    is_refused_for(&format!("{}, which", probing.ticket));
    sandbox.write(&ticket, &content);
    sandbox.succeed_as(ALICE, &start);
}

#[test]
fn a_kind_that_changes_while_a_run_is_prepared_refuses_it() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let ticket = &dispatcher.ticket;
    sandbox.paseo.pause("plugin ls");
    let start = dispatcher.spawn();
    wait_until(|| sandbox.paseo.was_asked_to("plugin ls"));
    sandbox.succeed_as(ALICE, &["ticket", "scrap", ticket]);
    for args in [
        &["ticket", "reopen", ticket][..],
        &["ticket", "edit", ticket, "--kind", "probe"],
        &["ticket", "ready", ticket],
        &["ticket", "claim", ticket],
    ] {
        sandbox.succeed_as(ALICE, args);
    }
    sandbox.paseo.resume("plugin ls");
    let error = stderr_of_refused(start.wait_with_output().unwrap());
    assert!(
        error.contains("changed while its run was prepared"),
        "{error}"
    );
    dispatcher.assert_nothing_left();
}

#[test]
fn a_ticket_without_a_kind_keeps_the_probes_it_had() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &probe("answered"));
    worker.collect();
    sandbox.paseo.end_turn(&worker.agent);
    dispatcher.forget_kind();

    let ticket = &dispatcher.ticket;
    let is_readable = || {
        assert_eq!(sandbox.show(ticket)["kind"], "change");
        assert_eq!(worker.show()["kind"], "probe");
        assert_eq!(worker.show()["report"]["answer"], "Yes");
        let history = sandbox.succeed(&["ticket", "history", ticket]);
        assert!(history.contains("a probe in site"), "{history}");
    };
    is_readable();
    let later = Worker::start(&dispatcher);
    assert_eq!(later.show()["kind"], "change");
    later.abandon();
    sandbox.paseo.set(&later.agent, Agent::Running);
    let accepted = sandbox.succeed_as(ALICE, &dispatcher.accept_args(&[]));
    assert!(accepted.contains("kept the workspace"), "{accepted}");
    is_readable();
    sandbox.paseo.end_turn(&later.agent);
    sandbox.succeed(&["run", "clean"]);
    assert_eq!(sandbox.paseo.workspaces(), 0);
}
