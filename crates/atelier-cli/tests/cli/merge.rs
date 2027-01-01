use std::process::Stdio;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, Dispatcher, sandbox};
use crate::github::{Fault, HEAD, MERGED_AT, NEWER};
use crate::support::Sandbox;
use crate::worker::{PR, Worker, change, probe, time};

const OTHER_PR: &str = "https://github.com/me/other/pull/7";
const SITE: &str = "repositories/site/config.toml";

pub fn deliver(worker: &Worker, minute: u8, pr: &str) {
    let mut report = change("completed");
    report["pr"] = json!(pr);
    worker.reports(minute, &report);
    worker.collect();
}

pub fn delivered<'a>(dispatcher: &'a Dispatcher<'a>) -> Worker<'a> {
    let worker = Worker::start(dispatcher);
    deliver(&worker, 1, PR);
    dispatcher.sandbox.github.open(PR, HEAD);
    worker
}

fn delivered_twice<'a>(dispatcher: &'a Dispatcher<'a>) -> [Worker<'a>; 2] {
    let sandbox = dispatcher.sandbox;
    let other = sandbox.checkout("other");
    sandbox.succeed(&["repository", "add", other.path(), "--merge", "auto"]);
    let second = Worker::start_in(dispatcher, "other");
    deliver(&second, 1, OTHER_PR);
    sandbox.github.open(OTHER_PR, NEWER);
    [delivered(dispatcher), second]
}

fn set(sandbox: &Sandbox, from: &str, to: &str) {
    let settings = sandbox.read(SITE);
    assert!(settings.contains(from), "{settings}");
    sandbox.write(SITE, &settings.replace(from, to));
    sandbox.succeed(&["commit", SITE]);
}

impl Dispatcher<'_> {
    pub fn accept(&self, checked: &[&str]) -> Value {
        let checked = checked.iter().flat_map(|commit| ["--checked", commit]);
        let args: Vec<_> = ["ticket", "accept", &self.ticket, "--json"]
            .into_iter()
            .chain(checked)
            .collect();
        serde_json::from_str(&self.sandbox.succeed_as(ALICE, &args)).unwrap()
    }

    pub fn accept_refused(&self, checked: &[&str]) -> String {
        let checked = checked.iter().flat_map(|commit| ["--checked", commit]);
        let args = ["ticket", "accept", &self.ticket].into_iter();
        self.refused_without_a_commit(&args.chain(checked).collect::<Vec<_>>())
    }

    pub fn merge(&self) -> Value {
        let args = ["ticket", "merge", &self.ticket, "--approved", "--json"];
        serde_json::from_str(&self.sandbox.succeed_as(ALICE, &args)).unwrap()
    }

    pub fn close(&self) -> Value {
        let args = ["ticket", "close", &self.ticket, "--json"];
        serde_json::from_str(&self.sandbox.succeed_as(ALICE, &args)).unwrap()
    }

    pub fn merge_refused(&self, options: &[&str]) -> String {
        self.refused_without_a_commit(&[&["ticket", "merge", &self.ticket], options].concat())
    }

    pub fn refused_without_a_commit(&self, args: &[&str]) -> String {
        let commits = self.sandbox.commits();
        let error = self.sandbox.fail_as(ALICE, args);
        assert_eq!(self.sandbox.commits(), commits);
        error
    }

    fn uncommitted(&self) -> String {
        let status = ["status", "--porcelain", "--", ".", ":!context.md"];
        self.sandbox.git(&status)
    }

    fn kinds_since(&self, count: usize) -> Vec<String> {
        let shown = self.sandbox.show(&self.ticket);
        let path = shown["path"].as_str().unwrap();
        let history = self
            .sandbox
            .read(&path.replace("ticket.md", "history.jsonl"));
        history
            .lines()
            .skip(count)
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .map(|event| event["kind"].as_str().unwrap().to_owned())
            .collect()
    }

    fn end_of(&self, worker: &Worker) -> Value {
        self.sandbox.json(&["run", "show", &worker.id()])["end"].clone()
    }
}

#[test]
fn an_accepted_ticket_is_merged_by_one_command_and_ready_again() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    set(&sandbox, "\"ask\"", "\"auto\"");
    let worker = delivered(&dispatcher);
    let earlier = dispatcher.kinds_since(0).len();
    let commits = sandbox.commits();

    let accepted = dispatcher.accept(&[HEAD]);

    assert_eq!(accepted["status"], "accepted");
    assert_eq!(sandbox.commits(), commits + 1);
    let saved = dispatcher.recorded("01")["accepted"].clone();
    assert_eq!(saved["commit"], HEAD);
    assert!(saved["at"].is_string());
    assert_eq!(dispatcher.kinds_since(earlier), ["status_changed"]);

    sandbox.paseo.end_turn(&worker.agent);
    let merge = ["ticket", "merge", &dispatcher.ticket, "--json"];
    let merged: Value = serde_json::from_str(&sandbox.succeed_as(ALICE, &merge)).unwrap();

    let landing = json!({"run": worker.id(), "pr": PR, "commit": HEAD, "merged_at": MERGED_AT});
    let options = merged["options"].as_array().unwrap();
    for (option, command) in options.iter().zip(["ticket close", "run start"]) {
        let command = format!("`atelier {command} {}", dispatcher.ticket);
        assert!(option.as_str().unwrap().contains(&command), "{option}");
    }
    assert_eq!(options.len(), 2);
    let expected = json!({
        "ticket": dispatcher.ticket,
        "status": "ready",
        "merged": [landing],
        "options": options,
        "kept": [],
    });
    assert_eq!(merged, expected);
    assert_eq!(
        sandbox.github.merges(),
        [format!("pr merge {PR} --rebase --match-head-commit {HEAD}")]
    );
    assert_eq!(sandbox.commits(), commits + 2);
    let shown = sandbox.show(&dispatcher.ticket);
    assert_eq!(shown["lease"], json!({"thread": ALICE, "state": "held"}));
    assert_eq!(shown["review"], "full");
    assert_eq!(shown["path"], format!("{}/ticket.md", dispatcher.folder));
    assert_eq!(sandbox.paseo.workspaces(), 1);
    assert!(!sandbox.paseo.is_archived(&worker.agent));
    let end = json!({"at": MERGED_AT, "outcome": "landed"});
    assert_eq!(dispatcher.end_of(&worker), end);
    assert_eq!(
        dispatcher.kinds_since(earlier),
        ["status_changed", "run_ended", "status_changed"]
    );
    let files = sandbox.files_in_last_commit();
    for file in ["history.jsonl", "ticket.md", "runs/01/run.json"] {
        let file = format!("{}/{file}", dispatcher.folder);
        assert!(files.contains(&file), "{files:?}");
    }
    assert_eq!(dispatcher.uncommitted(), "");
}

#[test]
fn under_ask_a_merge_waits_for_the_approval_of_the_user() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    let error = dispatcher.merge_refused(&[]);
    assert!(
        error.contains(PR) && error.contains("--approved"),
        "{error}"
    );
    assert!(sandbox.github.merges().is_empty());
    assert_eq!(dispatcher.merge()["status"], "ready");
}

#[test]
fn only_an_accepted_ticket_is_merged() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    let error = dispatcher.merge_refused(&["--approved"]);
    assert!(error.contains("only an accepted ticket"), "{error}");
    sandbox.github.merge_by_hand(PR, HEAD);
    dispatcher.merge_refused(&["--approved"]);
    assert_eq!(dispatcher.status(), "ready");
}

#[test]
fn accepting_needs_a_saved_report_from_every_run_that_counts() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    let second = Worker::start_elsewhere(&dispatcher);
    let error = dispatcher.accept_refused(&[HEAD]);
    assert!(
        error.contains(&second.id()) && error.contains("no saved report"),
        "{error}"
    );
    let mut report = change("failed");
    report["pr"] = Value::Null;
    second.reports(1, &report);
    second.collect();
    assert_eq!(dispatcher.accept(&[HEAD])["status"], "accepted");
}

#[test]
fn accepting_needs_the_newest_commit_of_each_pr_and_no_other() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    for checked in [&[][..], &[NEWER]] {
        let error = dispatcher.accept_refused(checked);
        assert!(error.contains(PR) && error.contains(HEAD), "{error}");
    }
    let error = dispatcher.accept_refused(&[HEAD, NEWER]);
    assert!(
        error.contains(NEWER) && error.contains("no PR of"),
        "{error}"
    );
    let short = [
        "ticket",
        "accept",
        &dispatcher.ticket,
        "--checked",
        "1e36698",
    ];
    let output = sandbox.atelier_as(ALICE, &short).output().unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("full hash"), "{error}");
}

#[test]
fn accepting_needs_a_pr_that_github_considers_ready() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    let running = json!([{
        "__typename": "CheckRun",
        "name": "flake",
        "status": "IN_PROGRESS",
        "conclusion": "",
    }]);
    for (changes, expected) in [
        (
            json!({"mergeStateStatus": "UNSTABLE", "statusCheckRollup": running}),
            "flake (pending)",
        ),
        (json!({"mergeStateStatus": "BLOCKED"}), "rules on GitHub"),
        (json!({"mergeStateStatus": "DIRTY"}), "conflicts"),
        (json!({"mergeStateStatus": "NEW"}), "NEW"),
        (json!({"isDraft": true}), "draft"),
        (json!({"state": "CLOSED", "closedAt": MERGED_AT}), "closed"),
        (json!({"baseRefName": "other"}), "targets other"),
    ] {
        sandbox.github.set(PR, HEAD, &changes);
        let error = dispatcher.accept_refused(&[HEAD]);
        assert!(
            error.contains("not ready") && error.contains(expected),
            "{error}"
        );
    }
    sandbox.github.open(PR, HEAD);
    sandbox.github.fail_with(Fault::Unreachable);
    let error = dispatcher.accept_refused(&[HEAD]);
    assert!(error.contains("api.github.com"), "{error}");
}

#[test]
fn a_pr_that_targets_another_branch_since_it_was_accepted_is_not_merged() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    let retargeted = json!({"baseRefName": "other"});
    sandbox.github.set(PR, HEAD, &retargeted);
    let error = dispatcher.merge_refused(&["--approved"]);
    assert!(error.contains("targets other"), "{error}");
    assert!(sandbox.github.merges().is_empty());
}

#[test]
fn a_lease_that_ends_while_github_answers_stops_the_merge() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    let atelier = env!("CARGO_BIN_EXE_atelier");
    let studio = sandbox.path("").display().to_string();
    let ticket = &dispatcher.ticket;
    sandbox.github.fail_with(Fault::AskedForMethodsAfter {
        command: format!("cd '{studio}' && '{atelier}' ticket release {ticket}"),
    });
    let merge = ["ticket", "merge", &dispatcher.ticket, "--approved"];
    let error = sandbox.fail_as(ALICE, &merge);
    assert!(error.contains("needs the lease"), "{error}");
    assert!(sandbox.github.merges().is_empty());
}

#[test]
fn a_run_that_failed_while_github_answers_is_not_merged() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    worker.reports(2, &change("failed"));
    let atelier = env!("CARGO_BIN_EXE_atelier");
    let studio = sandbox.path("").display().to_string();
    let run = worker.id();
    sandbox.github.fail_with(Fault::AskedForMethodsAfter {
        command: format!("cd '{studio}' && '{atelier}' run collect {run}"),
    });
    let merge = ["ticket", "merge", &dispatcher.ticket, "--approved"];
    let error = sandbox.fail_as(ALICE, &merge);
    assert!(error.contains("merge again"), "{error}");
    assert!(sandbox.github.merges().is_empty());
    assert_eq!(dispatcher.end_of(&worker)["outcome"], "failed");
}

#[test]
fn a_criterion_that_only_one_of_two_prs_meets_is_named() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let [_, other] = delivered_twice(&dispatcher);
    let mut report = change("completed");
    report["pr"] = json!(OTHER_PR);
    report["criteria"] = json!([{"id": "c1", "met": false, "reason": "No API"}]);
    other.reports(2, &report);
    other.collect();
    let accept = ["ticket", "accept", &dispatcher.ticket];
    let checked = ["--checked", HEAD, "--checked", NEWER];
    let mut accept = sandbox.atelier_as(ALICE, &[&accept[..], &checked].concat());
    let output = accept.output().unwrap();
    assert!(output.status.success());
    let warning = String::from_utf8(output.stderr).unwrap();
    assert!(
        warning.contains(&other.id()) && warning.contains("No API"),
        "{warning}"
    );
}

#[test]
fn a_merge_state_that_is_not_known_yet_is_asked_for_again() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    sandbox.github.fail_with(Fault::Undecided { times: 100 });
    let error = dispatcher.accept_refused(&[HEAD]);
    assert!(error.contains("has not worked out"), "{error}");
    sandbox.github.fail_with(Fault::Undecided { times: 2 });
    assert_eq!(dispatcher.accept(&[HEAD])["status"], "accepted");
}

#[test]
fn only_the_thread_that_holds_a_ready_ticket_accepts_and_merges_it() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::in_workstream(&sandbox);
    let ticket = dispatcher.ticket.as_str();
    let error = dispatcher.accept_refused(&[]);
    assert!(error.contains("only a ready ticket"), "{error}");
    sandbox.succeed(&["ticket", "ready", ticket]);
    delivered(&dispatcher);
    let accept = ["ticket", "accept", ticket, "--checked", HEAD];
    let merge = ["ticket", "merge", ticket, "--approved"];
    let error = sandbox.fail_as(BOB, &accept);
    assert!(error.contains(&format!("leased by thread {ALICE}")));
    assert!(sandbox.fail(&accept).contains("PASEO_AGENT_ID"));
    dispatcher.accept(&[HEAD]);
    let error = sandbox.fail_as(BOB, &merge);
    assert!(error.contains(&format!("leased by thread {ALICE}")));
    sandbox.succeed_as(ALICE, &["ticket", "release", ticket]);
    for command in [&accept[..], &merge] {
        let error = sandbox.fail_as(ALICE, command);
        assert!(error.contains("needs the lease"), "{error}");
    }
}

#[test]
fn accepting_names_the_criteria_that_the_latest_report_says_are_not_met() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let earlier = Worker::start(&dispatcher);
    deliver(&earlier, 1, PR);
    sandbox.paseo.end_turn(&earlier.agent);
    let latest = earlier.continued("gap", &[]);
    let mut report = change("completed");
    report["criteria"] = json!([{"id": "c1", "met": false, "reason": "No dates"}]);
    latest.reports(2, &report);
    latest.collect();
    sandbox.github.open(PR, HEAD);
    let accept = [
        "ticket",
        "accept",
        &dispatcher.ticket,
        "--checked",
        HEAD,
        "--json",
    ];
    let output = sandbox.atelier_as(ALICE, &accept).output().unwrap();
    assert!(output.status.success());
    let warning = String::from_utf8(output.stderr).unwrap();
    for part in ["c1 is not met", &latest.id(), "No dates"] {
        assert!(warning.contains(part), "{warning}");
    }
    let commits = sandbox.commits();
    dispatcher.accept(&[HEAD]);
    assert_eq!(sandbox.commits(), commits);

    let merged = dispatcher.merge();
    let runs: Vec<_> = merged["merged"].as_array().unwrap().iter().collect();
    assert_eq!(runs.len(), 2);
    assert_eq!(sandbox.github.merges().len(), 1);
    for worker in [earlier, latest] {
        assert_eq!(dispatcher.end_of(&worker)["outcome"], "landed");
    }
}

#[test]
fn with_two_prs_a_ticket_stays_accepted_until_both_have_merged() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let [site, other] = delivered_twice(&dispatcher);
    assert!(dispatcher.accept_refused(&[HEAD]).contains(OTHER_PR));
    dispatcher.accept(&[HEAD, NEWER]);
    let error = dispatcher.merge_refused(&[]);
    assert!(error.contains(PR) && !error.contains(OTHER_PR), "{error}");
    assert!(sandbox.github.merges().is_empty());

    sandbox.github.merge_by_hand(OTHER_PR, NEWER);
    let commits = sandbox.commits();
    let merge = ["ticket", "merge", &dispatcher.ticket, "--json"];
    let output = sandbox.atelier_as(ALICE, &merge).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let merged: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(merged["status"], "accepted");
    assert_eq!(merged["options"], json!([]));
    assert_eq!(merged["merged"][0]["run"], other.id());
    assert_eq!(sandbox.commits(), commits + 1);
    assert_eq!(dispatcher.end_of(&site), Value::Null);
    assert_eq!(dispatcher.end_of(&other)["outcome"], "landed");

    dispatcher.accept(&[HEAD]);
    let merged = dispatcher.merge();
    assert_eq!(merged["status"], "ready");
    assert_eq!(merged["merged"].as_array().unwrap().len(), 1);
    assert_eq!(sandbox.github.merges().len(), 1);
}

#[test]
fn two_prs_are_merged_by_one_command_with_a_commit_in_the_studio_for_each() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered_twice(&dispatcher);
    dispatcher.accept(&[HEAD, NEWER]);
    let commits = sandbox.commits();
    let merged = dispatcher.merge();
    assert_eq!(merged["status"], "ready");
    assert_eq!(merged["merged"].as_array().unwrap().len(), 2);
    assert_eq!(sandbox.commits(), commits + 2);
}

#[test]
fn a_run_that_delivered_nothing_does_not_keep_the_ticket_open() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    for outcome in ["rejected", "failed", "failed"] {
        let worker = Worker::start(&dispatcher);
        worker.reports(1, &change(outcome));
        worker.collect();
        sandbox.paseo.end_turn(&worker.agent);
        sandbox.succeed(&["ticket", "ready", &dispatcher.ticket]);
    }
    let mut abandoned = dispatcher.recorded("03");
    abandoned["end"]["outcome"] = json!("abandoned");
    let record = format!("{}/runs/03/run.json", dispatcher.folder);
    sandbox.write(&record, &abandoned.to_string());
    sandbox.git(&["commit", "--quiet", "--all", "-m", "abandon"]);
    let commits = sandbox.commits();

    let error = dispatcher.accept_refused(&[]);
    assert!(error.contains("`atelier ticket close"), "{error}");
    assert_eq!(dispatcher.status(), "ready");

    assert_eq!(dispatcher.close()["status"], "done");
    assert_eq!(sandbox.commits(), commits + 1);
    let changes = sandbox.status_changes(&dispatcher.ticket);
    let last: Vec<_> = changes.iter().map(|(_, to)| to.as_str()).collect();
    assert_eq!(last, ["ready", "draft", "ready", "done"]);
}

#[test]
fn a_ticket_from_before_that_also_had_a_probe_is_merged_like_any_other() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    let answered = Worker::start(&dispatcher);
    answered.reports(1, &probe("answered"));
    answered.collect();
    sandbox.paseo.end_turn(&answered.agent);
    dispatcher.write_kind(Some("feature"));
    delivered(&dispatcher);
    dispatcher.write_kind(None);
    assert_eq!(dispatcher.accept(&[HEAD])["status"], "accepted");
    assert_eq!(dispatcher.merge()["status"], "ready");
    assert_eq!(dispatcher.end_of(&answered)["outcome"], "answered");
}

#[test]
fn a_newer_commit_is_not_merged_until_it_is_accepted() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    sandbox.github.open(PR, NEWER);
    let error = dispatcher.merge_refused(&["--approved"]);
    assert!(error.contains(NEWER) && error.contains(HEAD), "{error}");
    assert!(sandbox.github.merges().is_empty());
    dispatcher.accept(&[NEWER]);
    assert_eq!(dispatcher.recorded("01")["accepted"]["commit"], NEWER);
    assert_eq!(dispatcher.merge()["merged"][0]["commit"], NEWER);
}

#[test]
fn a_merge_by_hand_is_only_recorded_and_needs_no_approval() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    sandbox.github.merge_by_hand(PR, HEAD);
    let text = sandbox.succeed_as(ALICE, &["ticket", "merge", &dispatcher.ticket]);
    assert!(text.contains(MERGED_AT), "{text}");
    let close = format!("`atelier ticket close {}`", dispatcher.ticket);
    assert!(text.contains("is ready") && text.contains(&close), "{text}");
    assert!(sandbox.github.merges().is_empty());
}

#[test]
fn another_commit_that_was_merged_lands_nothing_until_it_is_accepted() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    sandbox.github.merge_by_hand(PR, NEWER);
    let error = dispatcher.merge_refused(&["--approved"]);
    assert!(
        error.contains(NEWER) && error.contains("was merged"),
        "{error}"
    );
    assert_eq!(dispatcher.status(), "accepted");
    dispatcher.accept(&[NEWER]);
    let merged = dispatcher.merge();
    assert_eq!(merged["status"], "ready");
    assert_eq!(merged["merged"][0]["commit"], NEWER);
}

#[test]
fn an_interrupted_merge_is_finished_by_the_next_one() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    sandbox.refuse_commits();
    let error = dispatcher.merge_refused(&["--approved"]);
    assert!(error.contains("refused by the hook"), "{error}");
    assert_eq!(dispatcher.uncommitted(), "");
    std::fs::remove_file(sandbox.path(".git/hooks/pre-commit")).unwrap();

    assert_eq!(dispatcher.merge()["merged"][0]["merged_at"], MERGED_AT);
    assert_eq!(sandbox.github.merges().len(), 1);

    let commits = sandbox.commits();
    let again = dispatcher.merge();
    assert_eq!(again["status"], "ready");
    assert_eq!(again["options"].as_array().unwrap().len(), 2);
    assert_eq!(again["merged"], json!([]));
    assert_eq!(sandbox.commits(), commits);
    assert_eq!(worker.events().last().unwrap()["outcome"], "landed");
}

#[test]
fn merging_at_the_same_time_records_a_run_once() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    sandbox.github.merge_by_hand(PR, HEAD);
    let merges: Vec<_> = (0..3)
        .map(|_| {
            let mut merge = sandbox.atelier_as(ALICE, &["ticket", "merge", &dispatcher.ticket]);
            merge.stdout(Stdio::null()).spawn().unwrap()
        })
        .collect();
    for mut merge in merges {
        assert!(merge.wait().unwrap().success());
    }
    assert_eq!(worker.events().len(), 2);
    assert_eq!(dispatcher.status(), "ready");
}

#[test]
fn a_closed_ticket_archives_a_worker_that_was_still_busy_when_it_merges_again() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    assert_eq!(dispatcher.merge()["kept"], json!([]));
    let closed = dispatcher.close();
    assert_eq!(closed["kept"][0]["workspace"], worker.workspace());
    sandbox.paseo.end_turn(&worker.agent);
    let again = dispatcher.merge();
    assert_eq!(again["status"], "done");
    assert_eq!(again["options"], json!([]));
    assert_eq!(again["kept"], json!([]));
    assert!(sandbox.paseo.is_archived(&worker.agent));
}

#[test]
fn what_github_says_after_the_merge_decides_what_is_recorded() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    sandbox.github.fail_with(Fault::Queueing);
    let error = dispatcher.merge_refused(&["--approved"]);
    assert!(error.contains("not merged it yet"), "{error}");
    let refusal = "Repository rule violations found";
    sandbox.github.fail_with(Fault::RefusingMerges(refusal));
    let error = dispatcher.merge_refused(&["--approved"]);
    assert!(error.contains(refusal), "{error}");
    assert_eq!(dispatcher.status(), "accepted");
}

#[test]
fn a_merge_that_worked_although_gh_failed_is_recorded() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    sandbox.github.fail_with(Fault::FailingAfterMerges);
    assert_eq!(dispatcher.merge()["status"], "ready");
}

#[test]
fn the_merge_method_of_the_repository_is_used_if_github_allows_it() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    dispatcher.accept(&[HEAD]);
    sandbox.github.allow([true, false, true]);
    let error = dispatcher.merge_refused(&["--approved"]);
    assert!(error.contains("allows only: squash, merge"), "{error}");
    assert!(sandbox.github.merges().is_empty());
    set(&sandbox, "merge_method = \"rebase\"\n", "");
    dispatcher.merge_refused(&["--approved"]);
    set(
        &sandbox,
        "\"ask\"\n",
        "\"ask\"\nmerge_method = \"squash\"\n",
    );
    dispatcher.merge();
    assert!(sandbox.github.merges()[0].contains("--squash"));
}

#[test]
fn a_worker_whose_commit_was_merged_is_archived_after_its_branch_is_gone() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let list = dispatcher.site.git(&["worktree", "list"]);
    let line = list.lines().find(|line| line.contains(&worker.branch()));
    let path = line.unwrap().split_whitespace().next().unwrap();
    let empty = ["commit", "--quiet", "--allow-empty", "-m", "work"];
    sandbox.git(&[&["-C", path], &empty[..]].concat());
    let head = sandbox.git(&["-C", path, "rev-parse", "HEAD"]);
    let head = head.trim();
    deliver(&worker, 1, PR);
    sandbox.github.open(PR, head);
    dispatcher.accept(&[head]);
    sandbox.paseo.end_turn(&worker.agent);
    dispatcher.merge();
    assert_eq!(dispatcher.close()["kept"], json!([]));
    assert!(sandbox.paseo.is_archived(&worker.agent));
}

#[test]
fn a_run_is_shown_with_what_github_says_about_its_pr() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    assert_eq!(worker.show()["pull_request"], Value::Null);
    deliver(&worker, 1, PR);
    let checks = json!([
        {"__typename": "CheckRun", "name": "flake", "status": "COMPLETED", "conclusion": "SUCCESS"},
        {"__typename": "StatusContext", "context": "deploy", "state": "PENDING"},
    ]);
    let running = json!({"mergeStateStatus": "UNSTABLE", "statusCheckRollup": checks});
    sandbox.github.set(PR, HEAD, &running);
    let reason = "not every check has passed: deploy (pending)";
    let mut expected = json!({
        "url": PR,
        "state": "open",
        "draft": false,
        "head": HEAD,
        "merged_at": null,
        "checks": [
            {"name": "flake", "state": "passed"},
            {"name": "deploy", "state": "pending"},
        ],
        "ready": false,
        "reason": reason,
    });
    assert_eq!(worker.show()["pull_request"], expected);
    let text = sandbox.succeed(&["run", "show", &worker.id()]);
    for part in [reason, HEAD, "flake (passed), deploy (pending)"] {
        assert!(text.contains(part), "{part} is not in: {text}");
    }

    sandbox.github.open(PR, HEAD);
    for (field, value) in [
        ("checks", json!([])),
        ("ready", json!(true)),
        ("reason", json!(null)),
    ] {
        expected[field] = value;
    }
    assert_eq!(worker.show()["pull_request"], expected);
    sandbox.github.merge_by_hand(PR, HEAD);
    let shown = &worker.show()["pull_request"];
    assert_eq!(shown["state"], "merged");
    assert_eq!(shown["merged_at"], MERGED_AT);
    assert_eq!(shown["ready"], false);

    sandbox.github.fail_with(Fault::Unreachable);
    let shown = worker.show();
    assert_eq!(shown["pull_request"], Value::Null);
    assert!(shown["pull_request_error"].is_string());
    assert_eq!(shown["report"]["reported_at"], time(1));
}

#[test]
fn a_workstream_waits_for_the_user_once_its_last_open_ticket_closes() {
    let sandbox = sandbox();
    sandbox.add_workstream("Empty");
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    let awaiting = || {
        let listing = sandbox.json(&["workstream", "list"]);
        let listed = listing["workstreams"].as_array().unwrap().iter();
        let awaiting = listed.filter(|listed| listed["awaits_confirmation"] == true);
        let titles: Vec<_> = awaiting.map(|listed| listed["title"].to_string()).collect();
        titles
    };
    dispatcher.accept(&[HEAD]);
    assert!(awaiting().is_empty());
    dispatcher.merge();
    assert!(awaiting().is_empty());
    dispatcher.close();
    assert_eq!(awaiting(), ["\"Board\""]);
    let text = sandbox.succeed(&["workstream", "list"]);
    assert_eq!(text.matches("waiting for the user").count(), 1, "{text}");
}
