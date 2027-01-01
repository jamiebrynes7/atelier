use std::fs;
use std::process::{Child, Stdio};
use std::time::Duration;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, Dispatcher, sandbox, wait_until};
use crate::github::{Fault as GitHubFault, HEAD, MERGED_AT, NEWER};
use crate::paseo::{Agent, Fault};
use crate::support::{Sandbox, shape_of, stdout_of};
use crate::worker::{PR, Worker, change, probe};

const OTHER_PR: &str = "https://github.com/me/other-1/pull/7";
const A_WHILE: Duration = Duration::from_secs(1);
const EVERY_ACTION: [&str; 5] = [
    "workspace create",
    "workspace archive",
    "run",
    "stop",
    "archive",
];

fn reconcile(sandbox: &Sandbox) -> Value {
    sandbox.json(&["reconcile"])
}

fn reconciling(sandbox: &Sandbox) -> Child {
    let mut command = sandbox.atelier(&["reconcile", "--json"]);
    command.stdout(Stdio::piped()).spawn().unwrap()
}

fn reconcile_with_trouble(sandbox: &Sandbox) -> (Value, String) {
    let output = sandbox.atelier(&["reconcile", "--json"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    (
        serde_json::from_slice(&output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn nothing() -> Value {
    json!({"corrected": [], "findings": [], "unchecked": [], "failed": [], "being_replaced": [], "not_replaced": []})
}

fn found(reconciled: &Value) -> Vec<[String; 2]> {
    let findings = reconciled["findings"].as_array().unwrap().iter();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    findings
        .map(|finding| [text(&finding["run"]), text(&finding["finding"])])
        .collect()
}

fn assert_only_listed_again(sandbox: &Sandbox, first: &Value) {
    let commits = sandbox.commits();
    let second = reconcile(sandbox);
    assert_eq!(sandbox.commits(), commits);
    assert_eq!(second["corrected"], json!([]));
    assert_eq!(second["findings"], first["findings"]);
}

pub fn trouble_shape(of: &str) -> Value {
    let contract = include_str!("../../../../plugin/contract.json");
    let contract: Value = serde_json::from_str(contract).unwrap();
    shape_of(&contract["reconcile_troubles"][of])
}

fn deliver(worker: &Worker, pr: &str) {
    let mut report = change("completed");
    report["pr"] = json!(pr);
    worker.reports(1, &report);
    worker.dispatcher.sandbox.paseo.end_turn(&worker.agent);
    worker.collect();
    worker.dispatcher.sandbox.github.open(pr, HEAD);
}

fn delivered<'a>(dispatcher: &'a Dispatcher<'a>) -> Worker<'a> {
    let worker = Worker::start(dispatcher);
    deliver(&worker, PR);
    worker
}

fn close_by_hand(sandbox: &Sandbox, pr: &str) {
    let closed = json!({"state": "CLOSED", "closedAt": MERGED_AT});
    sandbox.github.set(pr, HEAD, &closed);
}

fn archive_thread(sandbox: &Sandbox) {
    sandbox.paseo.set(ALICE, Agent::Archived);
}

impl Dispatcher<'_> {
    fn accept_head(&self) {
        let args = ["ticket", "accept", &self.ticket, "--checked", HEAD];
        self.sandbox.succeed_as(ALICE, &args);
    }

    fn holder(&self) -> Value {
        self.sandbox.show(&self.ticket)["lease"]["thread"].clone()
    }

    pub fn release(&self) {
        let release = ["ticket", "release", &self.ticket];
        self.sandbox.succeed_as(ALICE, &release);
    }

    fn kinds(&self) -> Vec<String> {
        let events = self.sandbox.recorded_events(&self.ticket);
        let kinds = events.iter().map(|event| event["kind"].as_str().unwrap());
        kinds.map(str::to_owned).collect()
    }

    fn interrupt(&self, args: &[&str], command: &str) {
        self.sandbox.paseo.hold_next(command);
        let mut start = self.sandbox.atelier_as(ALICE, args).spawn().unwrap();
        wait_until(|| self.sandbox.paseo.is_holding(command));
        start.kill().unwrap();
        start.wait().unwrap();
    }

    pub fn interrupt_start(&self, command: &str) {
        self.interrupt(&self.args(&[]), command);
    }

    pub fn finish_after_all(&self, command: &str) {
        let paseo = &self.sandbox.paseo;
        let state = || (paseo.workspaces(), paseo.agents_in_workspaces().len());
        let before = state();
        paseo.let_go(command);
        wait_until(|| state() != before);
    }

    fn assert_start_failed(&self, number: &str, reconciled: &Value) -> Value {
        let run = self.run_id(number);
        let corrected = &reconciled["corrected"][0];
        assert_eq!(corrected["correction"], "start_failed", "{reconciled}");
        assert_eq!(corrected["run"], *run);
        let end = &self.recorded(number)["end"];
        assert_eq!(end["outcome"], "failed");
        let failure = &end["failed_dispatch"];
        assert_eq!(failure["reason"], "the start was interrupted");
        let left_behind = corrected["left_behind"].clone();
        let recorded = failure.get("left_behind").cloned();
        assert_eq!(recorded.unwrap_or(json!([])), left_behind);
        left_behind
    }
}

#[test]
fn a_ticket_that_a_thread_looks_after_is_left_alone() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    close_by_hand(&sandbox, PR);
    dispatcher.another().interrupt_start("workspace create");
    sandbox.add("Nobody's, without a run");
    let commits = sandbox.commits();
    assert_eq!(reconcile(&sandbox), nothing());
    assert_eq!(
        sandbox.succeed(&["reconcile"]),
        "nothing to correct or decide\n"
    );
    assert_eq!(sandbox.commits(), commits);
}

#[test]
fn the_lease_of_a_thread_that_is_gone_is_removed_if_nothing_is_open() {
    for gone in [Agent::Archived, Agent::Deleted] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        Worker::start(&dispatcher).abandon();
        sandbox.paseo.set(ALICE, gone);

        let reconciled = reconcile(&sandbox);

        let removed = json!({
            "correction": "lease_removed",
            "ticket": dispatcher.ticket,
            "thread": ALICE,
        });
        assert_eq!(reconciled["corrected"], json!([removed]));
        assert_eq!(found(&reconciled).len(), 0);
        assert_eq!(dispatcher.holder(), Value::Null);
        assert_eq!(dispatcher.status(), "ready");
        assert_eq!(dispatcher.kinds().last().unwrap(), "released");
        assert_eq!(reconcile(&sandbox), nothing());
    }
}

#[test]
fn an_accepted_ticket_whose_prs_were_merged_lands_as_by_a_merge_and_is_listed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let site = delivered(&dispatcher);
    let other = Worker::start_elsewhere(&dispatcher);
    deliver(&other, OTHER_PR);
    dispatcher.accept_head();
    for pr in [PR, OTHER_PR] {
        sandbox.github.merge_by_hand(pr, HEAD);
    }
    archive_thread(&sandbox);

    let reconciled = reconcile(&sandbox);

    let landing = |worker: &Worker, pr| json!({"run": worker.id(), "pr": pr, "commit": HEAD, "merged_at": MERGED_AT});
    let landed = json!({
        "correction": "landed",
        "ticket": dispatcher.ticket,
        "merged": [landing(&site, PR), landing(&other, OTHER_PR)],
    });
    let released = json!({
        "correction": "lease_removed",
        "ticket": dispatcher.ticket,
        "thread": ALICE,
    });
    assert_eq!(reconciled["corrected"], json!([landed, released]));
    let finding = &reconciled["findings"][0];
    assert_eq!(
        found(&reconciled),
        [[other.id(), "merged_not_closed".into()]]
    );
    assert_eq!(finding["pr"], OTHER_PR);
    let options = finding["options"].as_array().unwrap();
    assert_eq!(options.len(), 2);
    for (option, command) in options.iter().zip(["close", "claim"]) {
        let command = format!("`atelier ticket {command} {}`", dispatcher.ticket);
        assert!(option.as_str().unwrap().contains(&command), "{option}");
    }
    let shown = sandbox.show(&dispatcher.ticket);
    assert_eq!(shown["status"], "ready");
    assert_eq!(shown["lease"], Value::Null);
    let path = format!("{}/ticket.md", dispatcher.folder);
    assert_eq!(shown["path"], *path);
    let end = json!({"at": MERGED_AT, "outcome": "landed"});
    for worker in [&site, &other] {
        assert_eq!(worker.show()["end"], end);
    }
    assert_eq!(sandbox.paseo.workspaces(), 2);
    assert!(dispatcher.kinds().contains(&"pr_merged".to_owned()));
    assert!(sandbox.github.merges().is_empty());
    let text = sandbox.succeed(&["reconcile"]);
    assert!(text.contains("the ticket is not closed"), "{text}");
    assert_only_listed_again(&sandbox, &reconciled);
}

#[test]
fn an_accepted_ticket_is_ready_again_once_the_run_that_blocked_its_merge_was_ended() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let site = delivered(&dispatcher);
    let other = Worker::start_elsewhere(&dispatcher);
    deliver(&other, OTHER_PR);
    dispatcher.accept_head();
    sandbox.github.merge_by_hand(PR, HEAD);
    close_by_hand(&sandbox, OTHER_PR);
    let mut merge = sandbox.atelier_as(ALICE, &["ticket", "merge", &dispatcher.ticket]);
    assert!(!merge.output().unwrap().status.success());
    other.abandon();
    assert_eq!(dispatcher.status(), "accepted");
    archive_thread(&sandbox);

    let reconciled = reconcile(&sandbox);

    let corrected = reconciled["corrected"].as_array().unwrap();
    assert_eq!(corrected.len(), 2, "{reconciled}");
    assert_eq!(corrected[0]["correction"], "landed");
    assert_eq!(corrected[0]["merged"], json!([]));
    assert_eq!(corrected[1]["correction"], "lease_removed");
    assert_eq!(
        found(&reconciled),
        [[site.id(), "merged_not_closed".into()]]
    );
    assert_eq!(dispatcher.status(), "ready");
    assert_eq!(dispatcher.holder(), Value::Null);
    assert_eq!(sandbox.paseo.workspaces(), 2);
    assert_only_listed_again(&sandbox, &reconciled);
}

#[test]
fn an_open_pr_of_an_ended_run_keeps_a_ticket_accepted() {
    for is_landed in [false, true] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        delivered(&dispatcher);
        let other = Worker::start_elsewhere(&dispatcher);
        deliver(&other, OTHER_PR);
        dispatcher.accept_head();
        sandbox.github.merge_by_hand(PR, HEAD);
        if is_landed {
            close_by_hand(&sandbox, OTHER_PR);
            let mut merge = sandbox.atelier_as(ALICE, &["ticket", "merge", &dispatcher.ticket]);
            assert!(!merge.output().unwrap().status.success());
            sandbox.github.open(OTHER_PR, HEAD);
        }
        other.abandon();
        archive_thread(&sandbox);

        let reconciled = reconcile(&sandbox);

        assert_eq!(reconciled["corrected"], json!([]), "{is_landed}");
        assert_eq!(found(&reconciled), [[other.id(), "thread_gone".into()]]);
        assert_eq!(reconciled["findings"][0]["pr"], OTHER_PR);
        assert_eq!(dispatcher.status(), "accepted");
        assert_eq!(dispatcher.holder(), ALICE);
        assert_only_listed_again(&sandbox, &reconciled);

        sandbox.github.fail_with(GitHubFault::Unreachable);
        let (reconciled, _) = reconcile_with_trouble(&sandbox);
        assert_eq!(reconciled["corrected"], json!([]));
        sandbox.github.recover();
        close_by_hand(&sandbox, OTHER_PR);
        let reconciled = reconcile(&sandbox);
        assert_eq!(reconciled["corrected"][0]["correction"], "landed");
    }
}

#[test]
fn a_merge_that_cannot_be_recorded_is_an_error_and_leaves_the_ticket_accepted() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    let other = Worker::start_elsewhere(&dispatcher);
    deliver(&other, OTHER_PR);
    dispatcher.accept_head();
    sandbox.github.merge_by_hand(PR, HEAD);
    other.abandon();
    archive_thread(&sandbox);
    reconcile(&sandbox);
    close_by_hand(&sandbox, OTHER_PR);
    sandbox.refuse_commits();

    let (reconciled, errors) = reconcile_with_trouble(&sandbox);

    assert_eq!(reconciled["failed"][0]["attempt"], "land");
    assert_eq!(reconciled["corrected"], json!([]));
    assert!(errors.contains("refused by the hook"), "{errors}");
    assert_eq!(dispatcher.status(), "accepted");
    assert_eq!(dispatcher.holder(), ALICE);
}

#[test]
fn an_accepted_ticket_with_an_open_pr_needs_a_merge_and_keeps_its_lease() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    let other = Worker::start_elsewhere(&dispatcher);
    deliver(&other, OTHER_PR);
    dispatcher.accept_head();
    sandbox.github.merge_by_hand(PR, HEAD);
    archive_thread(&sandbox);

    let reconciled = reconcile(&sandbox);

    assert_eq!(found(&reconciled), [[other.id(), "not_merged".into()]]);
    let options = reconciled["findings"][0]["options"].to_string();
    assert!(options.contains("atelier ticket merge"), "{options}");
    assert_eq!(dispatcher.holder(), ALICE);
    assert_eq!(dispatcher.status(), "accepted");
    assert_eq!(dispatcher.recorded("01").get("end"), None);
    assert!(sandbox.github.merges().is_empty());
    assert_only_listed_again(&sandbox, &reconciled);
}

#[test]
fn each_situation_is_listed_with_what_can_be_done_and_changes_nothing() {
    type Situation = fn(&Dispatcher, &Worker);
    let cases: [(&str, Situation, &[&str]); 7] = [
        ("thread_gone", |_, _| {}, &["ticket claim"]),
        (
            "thread_gone",
            |_, worker| deliver(worker, PR),
            &["ticket claim"],
        ),
        (
            "not_merged",
            |dispatcher, worker| {
                deliver(worker, PR);
                dispatcher.accept_head();
            },
            &["ticket merge"],
        ),
        (
            "merged_unaccepted",
            |dispatcher, worker| {
                deliver(worker, PR);
                dispatcher.sandbox.github.merge_by_hand(PR, HEAD);
            },
            &["check what was merged"],
        ),
        (
            "merged_unaccepted",
            |dispatcher, worker| {
                deliver(worker, PR);
                dispatcher.accept_head();
                dispatcher.sandbox.github.merge_by_hand(PR, NEWER);
            },
            &["check what was merged"],
        ),
        (
            "closed_unmerged",
            |dispatcher, worker| {
                deliver(worker, PR);
                close_by_hand(dispatcher.sandbox, PR);
            },
            &["--as abandoned --reason <text>`", "reopen the PR"],
        ),
        (
            "worker_gone",
            |dispatcher, worker| {
                let paseo = &dispatcher.sandbox.paseo;
                paseo.set(&worker.agent, Agent::Archived);
            },
            &[
                "--because gone --context <file>`",
                "--as abandoned --reason <text>`",
            ],
        ),
    ];
    std::thread::scope(|scope| {
        for (expected, happen, options) in cases {
            scope.spawn(move || {
                let sandbox = sandbox();
                let dispatcher = Dispatcher::ready(&sandbox);
                let worker = Worker::start(&dispatcher);
                happen(&dispatcher, &worker);
                dispatcher.release();
                let state = || {
                    let ticket = sandbox.read(&format!("{}/ticket.md", dispatcher.folder));
                    (ticket, dispatcher.recorded("01"))
                };
                let before = state();

                let reconciled = reconcile(&sandbox);

                assert_eq!(found(&reconciled), [[worker.id(), expected.to_owned()]]);
                assert_eq!(reconciled["corrected"], json!([]), "{expected}");
                assert_eq!(state(), before, "{expected}");
                let text = sandbox.succeed(&["reconcile"]);
                let listed = reconciled["findings"][0]["options"].as_array().unwrap();
                assert_eq!(listed.len(), options.len(), "{listed:?}");
                for (option, expected) in listed.iter().zip(options) {
                    let option = option.as_str().unwrap();
                    assert!(option.contains(expected), "{option}");
                    assert!(text.contains(option), "{text}");
                }
                assert!(text.contains("Show stale PRs"), "{text}");
                assert_only_listed_again(&sandbox, &reconciled);
            });
        }
    });
}

#[test]
fn what_was_merged_is_named_beside_what_was_accepted() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    dispatcher.accept_head();
    sandbox.github.merge_by_hand(PR, NEWER);
    archive_thread(&sandbox);
    let finding = reconcile(&sandbox)["findings"][0].clone();
    assert_eq!(finding["pr"], PR);
    assert_eq!(finding["merged"], NEWER);
    assert_eq!(finding["accepted"], HEAD);
}

#[test]
fn a_ticket_without_a_lease_counts_while_a_run_is_open() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.succeed_as(ALICE, &["ticket", "release", &dispatcher.ticket]);
    sandbox.paseo.set(&worker.agent, Agent::Deleted);
    let reconciled = reconcile(&sandbox);
    assert_eq!(found(&reconciled), [[worker.id(), "worker_gone".into()]]);
    let options = reconciled["findings"][0]["options"].to_string();
    assert!(!options.contains("run continue"), "{options}");
}

#[test]
fn a_report_that_is_not_saved_is_named_and_left_to_the_next_thread() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &probe("answered"));
    sandbox.paseo.set(&worker.agent, Agent::Archived);
    dispatcher.release();
    let reconciled = reconcile(&sandbox);
    assert_eq!(found(&reconciled), [[worker.id(), "thread_gone".into()]]);
    assert_eq!(reconciled["findings"][0]["unsaved_report"], true);
    assert_eq!(worker.saved(), None);
    let text = sandbox.succeed(&["reconcile"]);
    assert!(text.contains("a report that is not saved"), "{text}");
}

#[test]
fn two_runs_in_different_situations_are_two_findings() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let site = delivered(&dispatcher);
    close_by_hand(&sandbox, PR);
    let other = Worker::start_elsewhere(&dispatcher);
    dispatcher.release();
    let reconciled = reconcile(&sandbox);
    let expected = [
        [site.id(), "closed_unmerged".into()],
        [other.id(), "thread_gone".into()],
    ];
    assert_eq!(found(&reconciled), expected);
}

#[test]
fn a_run_that_another_one_continues_is_no_finding_of_its_own() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let second = delivered(&dispatcher).continued("ci", &[]);
    dispatcher.release();
    let reconciled = reconcile(&sandbox);
    assert_eq!(found(&reconciled), [[second.id(), "thread_gone".into()]]);
    assert_eq!(reconciled["findings"][0]["pr"], PR);

    sandbox.paseo.set(&second.agent, Agent::Archived);
    let reconciled = reconcile(&sandbox);
    assert_eq!(found(&reconciled), [[second.id(), "worker_gone".into()]]);

    close_by_hand(&sandbox, PR);
    let reconciled = reconcile(&sandbox);
    let closed = [[second.id(), "closed_unmerged".into()]];
    assert_eq!(found(&reconciled), closed);
}

#[test]
fn a_pr_that_outlived_its_run_keeps_the_lease() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = delivered(&dispatcher);
    dispatcher.end("01", "rejected");
    archive_thread(&sandbox);
    let reconciled = reconcile(&sandbox);
    assert_eq!(found(&reconciled), [[worker.id(), "thread_gone".into()]]);
    assert_eq!(reconciled["findings"][0]["pr"], PR);
    assert_eq!(dispatcher.holder(), ALICE);

    close_by_hand(&sandbox, PR);
    let reconciled = reconcile(&sandbox);
    assert_eq!(reconciled["corrected"][0]["correction"], "lease_removed");
    assert_eq!(found(&reconciled).len(), 0);
}

#[test]
fn a_thread_that_paseo_cannot_be_asked_about_does_not_count_as_gone() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    archive_thread(&sandbox);
    sandbox.paseo.fail_with(Fault::Unreachable);
    let commits = sandbox.commits();

    let (reconciled, errors) = reconcile_with_trouble(&sandbox);

    let unchecked = &reconciled["unchecked"][0];
    assert_eq!(unchecked["tickets"], json!([dispatcher.ticket]));
    assert_eq!(unchecked["source"], "thread");
    assert_eq!(unchecked["thread"], ALICE);
    assert!(errors.contains("Cannot reach the daemon"), "{errors}");
    assert!(errors.contains(&dispatcher.ticket), "{errors}");
    assert_eq!(sandbox.commits(), commits);

    sandbox.paseo.recover_from(Fault::Unreachable);
    assert_eq!(reconcile(&sandbox)["corrected"][0]["thread"], ALICE);
}

#[test]
fn without_github_what_depends_on_it_waits_and_the_rest_is_done() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    delivered(&dispatcher);
    dispatcher.accept_head();
    sandbox.github.merge_by_hand(PR, HEAD);
    let free = dispatcher.another();
    let outlived = dispatcher.another();
    deliver(
        &Worker::start(&outlived),
        "https://github.com/me/site/pull/42",
    );
    outlived.end("01", "rejected");
    archive_thread(&sandbox);
    sandbox.github.fail_with(GitHubFault::Unreachable);

    let (reconciled, errors) = reconcile_with_trouble(&sandbox);

    let corrected = reconciled["corrected"].as_array().unwrap();
    assert_eq!(corrected.len(), 1, "{reconciled}");
    assert_eq!(corrected[0]["ticket"], *free.ticket);
    assert_eq!(found(&reconciled).len(), 0);
    let unchecked = reconciled["unchecked"].as_array().unwrap();
    assert_eq!(unchecked.len(), 2);
    assert!(
        unchecked
            .iter()
            .all(|entry| entry["source"] == "pull_request")
    );
    assert!(errors.contains("api.github.com"), "{errors}");
    assert_eq!(dispatcher.status(), "accepted");
    assert_eq!(outlived.holder(), ALICE);

    sandbox.github.recover();
    reconcile(&sandbox);
    assert_eq!(dispatcher.status(), "ready");
}

#[test]
fn a_worker_that_cannot_be_looked_at_is_not_taken_for_gone() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.paseo.set(&worker.agent, Agent::Archived);
    dispatcher.release();
    sandbox.paseo.fail_with(Fault::Refusing("ls"));
    let (reconciled, _) = reconcile_with_trouble(&sandbox);
    assert_eq!(found(&reconciled).len(), 0);
    let unchecked = &reconciled["unchecked"][0];
    assert_eq!(unchecked["source"], "paseo");
    assert_eq!(shape_of(unchecked), trouble_shape("unchecked"));
}

#[test]
fn a_ticket_that_cannot_be_read_hides_no_other() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let damaged = dispatcher.another();
    sandbox.succeed_as(ALICE, &["ticket", "release", &damaged.ticket]);
    let path = format!("{}/ticket.md", damaged.folder);
    sandbox.write(&path, "damaged");
    archive_thread(&sandbox);
    let (reconciled, errors) = reconcile_with_trouble(&sandbox);
    assert_eq!(reconciled["corrected"][0]["ticket"], *dispatcher.ticket);
    assert_eq!(reconciled["unchecked"][0]["ticket"], *damaged.ticket);
    assert!(errors.contains(&path), "{errors}");
}

#[test]
fn a_correction_that_failed_is_an_error_and_named() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    archive_thread(&sandbox);
    sandbox.refuse_commits();
    let (reconciled, errors) = reconcile_with_trouble(&sandbox);
    let failed = &reconciled["failed"][0];
    assert_eq!(failed["ticket"], *dispatcher.ticket);
    assert_eq!(shape_of(failed), trouble_shape("failed"));
    assert_eq!(failed["attempt"], "remove_lease");
    assert_eq!(reconciled["corrected"], json!([]));
    assert!(errors.contains("refused by the hook"), "{errors}");
    assert_eq!(dispatcher.holder(), ALICE);
}

#[test]
fn what_happened_outside_is_recorded_once() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.asks(0, "question", "Which one?", None);
    deliver(&worker, PR);
    close_by_hand(&sandbox, PR);
    dispatcher.release();

    let reconciled = reconcile(&sandbox);

    let kinds = dispatcher.kinds();
    let count = |kind: &str| kinds.iter().filter(|recorded| *recorded == kind).count();
    for kind in ["request_opened", "request_closed", "pr_opened", "pr_closed"] {
        assert_eq!(count(kind), 1, "{kinds:?}");
    }
    assert_only_listed_again(&sandbox, &reconciled);
    assert_eq!(dispatcher.kinds(), kinds);
}

#[test]
fn a_ticket_that_is_claimed_meanwhile_is_left_to_its_thread() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.paseo.set(&worker.agent, Agent::Archived);
    archive_thread(&sandbox);
    sandbox.paseo.hold_next("ls");
    let reconciling = reconciling(&sandbox);
    wait_until(|| sandbox.paseo.is_holding("ls"));
    sandbox.succeed_as(BOB, &["ticket", "claim", &dispatcher.ticket]);
    let commits = sandbox.commits();
    sandbox.paseo.let_go("ls");
    let reconciled = stdout_of(reconciling.wait_with_output().unwrap());
    let reconciled: Value = serde_json::from_str(&reconciled).unwrap();
    assert_eq!(reconciled, nothing());
    assert_eq!(sandbox.commits(), commits);
    assert_eq!(dispatcher.holder(), BOB);
}

#[test]
fn an_interrupted_start_of_a_ticket_claimed_meanwhile_is_left_to_its_thread() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.interrupt_start("run");
    archive_thread(&sandbox);
    sandbox.paseo.hold_next("inspect");
    let reconciling = reconciling(&sandbox);
    wait_until(|| sandbox.paseo.is_holding("inspect"));
    sandbox.succeed_as(BOB, &["ticket", "claim", &dispatcher.ticket]);
    let commits = sandbox.commits();
    sandbox.paseo.let_go("inspect");
    let reconciled = stdout_of(reconciling.wait_with_output().unwrap());
    let reconciled: Value = serde_json::from_str(&reconciled).unwrap();
    assert_eq!(reconciled, nothing());
    assert_eq!(sandbox.commits(), commits);
    assert_eq!(dispatcher.recorded("01").get("end"), None);
    assert_eq!(sandbox.paseo.workspaces(), 1);
    assert!(!sandbox.paseo.was_asked_to("workspace archive"));
}

#[test]
fn a_claim_waits_until_an_interrupted_start_is_undone_and_recorded() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.interrupt_start("run");
    archive_thread(&sandbox);
    sandbox.paseo.hold_next("workspace archive");
    let reconciling = reconciling(&sandbox);
    wait_until(|| sandbox.paseo.is_holding("workspace archive"));
    let claim = ["ticket", "claim", &dispatcher.ticket];
    let mut claiming = sandbox.atelier_as(BOB, &claim).spawn().unwrap();
    std::thread::sleep(A_WHILE);
    assert!(claiming.try_wait().unwrap().is_none());
    sandbox.paseo.let_go("workspace archive");
    assert!(claiming.wait().unwrap().success());
    let reconciled = stdout_of(reconciling.wait_with_output().unwrap());
    let reconciled = serde_json::from_str(&reconciled).unwrap();
    dispatcher.assert_start_failed("01", &reconciled);
    assert_eq!(dispatcher.holder(), BOB);
}

#[test]
fn an_agent_that_starts_while_reconcile_waits_for_the_studio_is_kept() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.interrupt_start("run");
    archive_thread(&sandbox);
    let lock = fs::File::create(sandbox.path(".git/atelier.lock")).unwrap();
    lock.lock().unwrap();
    let reconciling = reconciling(&sandbox);
    std::thread::sleep(A_WHILE);
    dispatcher.finish_after_all("run");
    let agents = sandbox.paseo.agents_in_workspaces();
    sandbox.paseo.end_turn(&agents[0]);
    drop(lock);

    let reconciled = stdout_of(reconciling.wait_with_output().unwrap());

    let reconciled = serde_json::from_str(&reconciled).unwrap();
    let left_behind = dispatcher.assert_start_failed("01", &reconciled);
    assert_eq!(left_behind[0]["agent"], *agents[0]);
    assert!(!sandbox.paseo.is_archived(&agents[0]));
    assert_eq!(sandbox.paseo.workspaces(), 1);
}

#[test]
fn a_ticket_that_changed_meanwhile_is_compared_again() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &change("failed"));
    sandbox.paseo.end_turn(&worker.agent);
    archive_thread(&sandbox);
    sandbox.paseo.hold_next("ls");
    let reconciling = reconciling(&sandbox);
    wait_until(|| sandbox.paseo.is_holding("ls"));
    close_by_hand(&sandbox, PR);
    worker.collect();
    sandbox.paseo.let_go("ls");
    let reconciled = stdout_of(reconciling.wait_with_output().unwrap());
    let reconciled: Value = serde_json::from_str(&reconciled).unwrap();
    assert_eq!(reconciled["corrected"][0]["correction"], "lease_removed");
    assert_eq!(found(&reconciled).len(), 0);
}

#[test]
fn an_interrupted_start_that_left_nothing_or_an_untouched_workspace_is_undone() {
    for (command, is_finished) in [
        ("workspace create", false),
        ("workspace create", true),
        ("run", false),
    ] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        dispatcher.cap_workers_at(1);
        dispatcher.interrupt_start(command);
        if is_finished {
            dispatcher.finish_after_all(command);
        }
        let title = ["--title", "Renamed meanwhile"];
        let edit = ["ticket", "edit", &dispatcher.ticket];
        sandbox.succeed(&[&edit[..], &title].concat());
        archive_thread(&sandbox);

        let reconciled = reconcile(&sandbox);

        let left_behind = dispatcher.assert_start_failed("01", &reconciled);
        assert_eq!(left_behind, json!([]), "{command}");
        dispatcher.assert_nothing_left();
        assert_eq!(reconciled["corrected"][1]["correction"], "lease_removed");
        assert_eq!(reconcile(&sandbox), nothing());
        sandbox.paseo.set(ALICE, Agent::Running);
        dispatcher.another().start(&[]);
    }
}

#[test]
fn an_interrupted_start_keeps_and_names_what_someone_worked_on() {
    type Work = fn(&Worker);
    let cases: [(Work, &str); 2] = [
        (
            |worker| {
                worker.commit();
            },
            "it has new commits",
        ),
        (
            |worker| fs::write(format!("{}/note.md", worker.worktree()), "new").unwrap(),
            "it has uncommitted changes",
        ),
    ];
    for (work, reason) in cases {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        dispatcher.interrupt_start("run");
        work(&Worker {
            dispatcher: &dispatcher,
            number: "01".to_owned(),
            agent: String::new(),
        });
        archive_thread(&sandbox);

        let reconciled = reconcile(&sandbox);

        let left_behind = dispatcher.assert_start_failed("01", &reconciled);
        assert_eq!(left_behind[0]["what"], "workspace");
        assert_eq!(left_behind[0]["branch"], *dispatcher.branch("01"));
        assert_eq!(left_behind[0]["reason"], reason);
        assert_eq!(left_behind.as_array().unwrap().len(), 1);
        assert_eq!(sandbox.paseo.workspaces(), 1);
        assert!(dispatcher.branches().contains(&dispatcher.branch("01")));
        assert_eq!(reconcile(&sandbox), nothing());
    }
}

#[test]
fn an_agent_of_an_interrupted_start_is_named_and_left_alone() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.interrupt_start("run");
    dispatcher.finish_after_all("run");
    let [agent] = &sandbox.paseo.agents_in_workspaces()[..] else {
        panic!("one agent should have started");
    };
    archive_thread(&sandbox);
    for action in EVERY_ACTION {
        sandbox.paseo.fail_with(Fault::Refusing(action));
    }

    let text = sandbox.succeed(&["reconcile"]);

    assert!(text.contains(agent), "{text}");
    let end = &dispatcher.recorded("01")["end"];
    assert_eq!(end["outcome"], "failed");
    let left_behind = &end["failed_dispatch"]["left_behind"];
    assert_eq!(left_behind[0]["agent"], **agent);
    assert!(!sandbox.paseo.is_archived(agent));
    assert_eq!(sandbox.paseo.workspaces(), 1);
}

#[test]
fn a_workspace_that_could_not_be_removed_is_named() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.interrupt_start("run");
    archive_thread(&sandbox);
    let refusal = Fault::Refusing("workspace archive");
    sandbox.paseo.fail_with(refusal);
    let reconciled = reconcile(&sandbox);
    let left_behind = dispatcher.assert_start_failed("01", &reconciled);
    let reason = left_behind[0]["reason"].as_str().unwrap();
    assert!(reason.contains("The fake refuses"), "{reason}");
}

#[test]
fn a_start_that_is_still_going_is_left_alone() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.paseo.hold_next("run");
    let start = dispatcher.spawn();
    wait_until(|| sandbox.paseo.is_holding("run"));
    archive_thread(&sandbox);
    let commits = sandbox.commits();

    assert_eq!(reconcile(&sandbox), nothing());

    assert_eq!(sandbox.commits(), commits);
    sandbox.paseo.let_go("run");
    stdout_of(start.wait_with_output().unwrap());
    let reconciled = reconcile(&sandbox);
    let corrected = &reconciled["corrected"][0];
    assert_eq!(corrected["correction"], "thread_replaced");
    assert_eq!(corrected["tickets"], json!([dispatcher.ticket]));
}

#[test]
fn an_interrupted_start_is_not_ended_while_paseo_cannot_say_what_it_left() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.interrupt_start("run");
    archive_thread(&sandbox);
    let refusal = Fault::Refusing("workspace ls");
    sandbox.paseo.fail_with(refusal);
    let (reconciled, _) = reconcile_with_trouble(&sandbox);
    assert_eq!(reconciled["corrected"], json!([]));
    assert_eq!(reconciled["unchecked"][0]["source"], "paseo");
    assert_eq!(dispatcher.recorded("01").get("end"), None);
    assert_eq!(dispatcher.holder(), ALICE);

    sandbox.paseo.recover_from(refusal);
    dispatcher.assert_start_failed("01", &reconcile(&sandbox));
}

#[test]
fn a_workspace_of_an_earlier_run_is_only_named() {
    for is_agent_started in [false, true] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        let first = Worker::start(&dispatcher);
        first.abandon();
        dispatcher.interrupt_start("run");
        if is_agent_started {
            dispatcher.finish_after_all("run");
        }
        archive_thread(&sandbox);

        let reconciled = reconcile(&sandbox);

        let left_behind = dispatcher.assert_start_failed("02", &reconciled);
        let [left] = &left_behind.as_array().unwrap()[..] else {
            panic!("{left_behind}");
        };
        assert_eq!(left["id"], *first.workspace());
        assert_eq!(left["branch"], *dispatcher.branch("02"));
        let agent = left.get("agent").and_then(Value::as_str);
        assert_eq!(agent.is_some(), is_agent_started);
        assert_ne!(agent, Some(&*first.agent));
        assert_eq!(sandbox.paseo.workspaces(), 1);
        assert!(dispatcher.branches().contains(&dispatcher.branch("02")));
    }
}

#[test]
fn an_interrupted_continuation_leaves_the_workspace_and_its_branch() {
    for is_agent_started in [false, true] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        let first = delivered(&dispatcher);
        let run = first.id();
        dispatcher.interrupt(&dispatcher.continuing(&run, "ci"), "run");
        if is_agent_started {
            dispatcher.finish_after_all("run");
        }
        dispatcher.release();

        let reconciled = reconcile(&sandbox);

        let left_behind = dispatcher.assert_start_failed("02", &reconciled);
        let left_behind = left_behind.as_array().unwrap();
        assert_eq!(left_behind.len(), usize::from(is_agent_started));
        for left in left_behind {
            assert_eq!(left["what"], "worker");
            assert_ne!(left["agent"], *first.agent);
        }
        assert_eq!(found(&reconciled), [[run, "thread_gone".into()]]);
        assert_eq!(sandbox.paseo.workspaces(), 1);
        assert!(dispatcher.branches().contains(&first.branch()));
        assert_only_listed_again(&sandbox, &reconciled);
    }
}

#[test]
fn a_workspace_in_another_repository_is_not_left_by_an_interrupted_start() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    worker.git(&["checkout", "--quiet", "--detach"]);
    let elsewhere = dispatcher.other_repository();
    let options = ["--repo", &elsewhere, "--context", "context.md"];
    let start = [&["run", "start", &dispatcher.ticket][..], &options].concat();
    dispatcher.interrupt(&start, "run");
    dispatcher.release();

    let reconciled = reconcile(&sandbox);

    let left_behind = dispatcher.assert_start_failed("02", &reconciled);
    assert_eq!(left_behind, json!([]));
    assert_eq!(found(&reconciled), [[worker.id(), "thread_gone".into()]]);
    assert_eq!(sandbox.paseo.workspaces(), 1);
}
