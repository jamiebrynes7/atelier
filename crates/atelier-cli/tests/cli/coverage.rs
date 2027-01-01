use std::fs;
use std::process::Output;

use serde_json::{Value, json};

use crate::criteria::{report_on, with_three};
use crate::dispatcher::{ALICE, Dispatcher, sandbox};
use crate::github::{HEAD, NEWER};
use crate::support::Sandbox;
use crate::worker::{PR, Worker};

const SECOND_PR: &str = "https://github.com/me/site/pull/42";

type Verdicts<'a> = &'a [(&'a str, bool)];

fn deliver(worker: &Worker, minute: u8, pr: &str, verdicts: Verdicts<'_>) {
    let mut report = report_on(verdicts);
    report["pr"] = json!(pr);
    worker.reports(minute, &report);
    worker.collect();
    let sandbox = worker.dispatcher.sandbox;
    sandbox.paseo.end_turn(&worker.agent);
}

fn start<'a>(dispatcher: &'a Dispatcher<'a>, criteria: &[&str]) -> Worker<'a> {
    let named = criteria.iter().flat_map(|id| ["--criterion", id]);
    Worker::of(dispatcher, &dispatcher.start(&named.collect::<Vec<_>>()))
}

fn texts(output: Output) -> [String; 2] {
    assert!(output.status.success(), "{output:?}");
    [output.stdout, output.stderr].map(|out| String::from_utf8(out).unwrap())
}

impl Dispatcher<'_> {
    fn land(&self, pr: &str, head: &str) {
        self.sandbox.github.open(pr, head);
        self.accept(&[head]);
        assert_eq!(self.merge()["status"], "ready");
    }

    fn uncovered(&self) -> Value {
        self.sandbox.show(&self.ticket)["uncovered_criteria"].clone()
    }

    fn shown(&self) -> String {
        self.sandbox.succeed(&["ticket", "show", &self.ticket])
    }
}

fn landed<'a>(dispatcher: &'a Dispatcher<'a>, verdicts: Verdicts<'_>) -> Worker<'a> {
    let criteria: Vec<_> = verdicts.iter().map(|(id, _)| *id).collect();
    let worker = start(dispatcher, &criteria);
    deliver(&worker, 1, PR, verdicts);
    dispatcher.land(PR, HEAD);
    worker
}

#[test]
fn what_no_landed_run_has_met_is_named_and_the_ticket_closes_anyway() {
    let sandbox = sandbox();
    let dispatcher = with_three(&sandbox);
    let text = dispatcher.shown();
    assert!(
        text.contains("  c3  The flag is gone\nnot covered: c1, c2, c3\n"),
        "{text}"
    );

    let worker = start(&dispatcher, &["c1", "c2"]);
    deliver(&worker, 1, PR, &[("c1", true), ("c2", false)]);
    assert_eq!(dispatcher.uncovered(), json!(["c1", "c2", "c3"]));
    dispatcher.land(PR, HEAD);

    assert_eq!(dispatcher.uncovered(), json!(["c2", "c3"]));
    let text = dispatcher.shown();
    assert!(text.contains("\nnot covered: c2, c3\n"), "{text}");
    let listed = sandbox.json(&["ticket", "list"]);
    assert_eq!(listed["tickets"][0].get("uncovered_criteria"), None);

    let close = ["ticket", "close", &dispatcher.ticket];
    let text = sandbox.succeed_as(ALICE, &close);
    let expected = format!(
        "closed {}\nnot covered by a landed run:\n  c2  The oldest come first\n  c3  The flag is gone\n",
        dispatcher.ticket
    );
    assert_eq!(text, expected);
    assert_eq!(dispatcher.status(), "done");
    assert_eq!(dispatcher.uncovered(), json!(["c2", "c3"]));
}

#[test]
fn with_everything_covered_there_is_nothing_to_name() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    landed(&dispatcher, &[("c1", true)]);
    assert_eq!(dispatcher.uncovered(), json!([]));
    let text = dispatcher.shown();
    assert!(!text.contains("not covered"), "{text}");
    assert_eq!(dispatcher.close()["uncovered_criteria"], json!([]));

    let bare = sandbox.add("Write to the team").id;
    assert_eq!(sandbox.show(&bare)["uncovered_criteria"], json!([]));
    let text = sandbox.succeed(&["ticket", "show", &bare]);
    assert!(!text.contains("not covered"), "{text}");
    sandbox.succeed(&["ticket", "ready", &bare]);
    let text = sandbox.succeed(&["ticket", "close", &bare]);
    assert_eq!(text, format!("closed {bare}\n"));
}

#[test]
fn a_criterion_that_was_reworded_since_is_not_covered() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    landed(&dispatcher, &[("c1", true)]);
    dispatcher.criterion("reword", &["c1", "They are listed by age"]);
    assert_eq!(dispatcher.uncovered(), json!(["c1"]));
    dispatcher.criterion("reword", &["c1", "They are listed"]);
    assert_eq!(dispatcher.uncovered(), json!([]));
    dispatcher.criterion("reword", &["c1", "They are listed by age"]);
    let closed = dispatcher.close();
    assert_eq!(closed["status"], "done");
    assert_eq!(closed["uncovered_criteria"], json!(["c1"]));
}

#[test]
fn the_latest_report_of_a_landed_run_on_the_current_text_decides() {
    let sandbox = sandbox();
    let dispatcher = with_three(&sandbox);
    landed(&dispatcher, &[("c1", true), ("c2", false), ("c3", true)]);
    assert_eq!(dispatcher.uncovered(), json!(["c2"]));

    let second = start(&dispatcher, &["c1", "c2", "c3"]);
    dispatcher.criterion("reword", &["c3", "No flag is left"]);
    let verdicts = [("c1", false), ("c2", true), ("c3", false)];
    deliver(&second, 2, SECOND_PR, &verdicts);
    assert_eq!(dispatcher.uncovered(), json!(["c2", "c3"]));
    dispatcher.land(SECOND_PR, NEWER);
    assert_eq!(dispatcher.uncovered(), json!(["c1", "c3"]));
    dispatcher.criterion("reword", &["c3", "The flag is gone"]);
    assert_eq!(dispatcher.uncovered(), json!(["c1", "c3"]));
}

#[test]
fn every_run_of_a_pr_counts_also_after_the_ticket_was_reopened() {
    let sandbox = sandbox();
    let dispatcher = with_three(&sandbox);
    let first = start(&dispatcher, &["c1"]);
    deliver(&first, 1, PR, &[("c1", true)]);
    let second = first.continued("gap", &["--criterion", "c2"]);
    deliver(&second, 2, PR, &[("c2", true)]);
    dispatcher.land(PR, HEAD);
    assert_eq!(dispatcher.uncovered(), json!(["c3"]));
    dispatcher.close();
    sandbox.succeed(&["ticket", "reopen", &dispatcher.ticket]);
    assert_eq!(dispatcher.uncovered(), json!(["c3"]));
}

#[test]
fn only_a_ticket_that_delivers_a_pr_says_what_is_covered() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let probe = dispatcher.another_of("probe").ticket;
    let idea = sandbox.add("Try another board").id;
    sandbox.succeed(&["ticket", "edit", &idea, "--kind", "idea"]);
    sandbox.succeed(&["ticket", "criterion", "add", &idea, "It is fun"]);
    for ticket in [&probe, &idea] {
        assert_eq!(sandbox.show(ticket).get("uncovered_criteria"), None);
        let text = sandbox.succeed(&["ticket", "show", ticket]);
        assert!(!text.contains("not covered"), "{text}");
    }
    dispatcher.write_kind(None);
    assert_eq!(dispatcher.uncovered(), json!(["c1"]));
}

fn assert_left_out(sandbox: &Sandbox, dispatcher: &Dispatcher, file: &str) {
    let args = ["ticket", "show", &dispatcher.ticket];
    let [text, warning] = texts(sandbox.atelier(&args).output().unwrap());
    assert!(text.contains("\nnot covered: c1\n"), "{text}");
    assert!(warning.contains(file), "{warning}");
}

#[test]
fn a_record_that_cannot_be_read_is_named_and_covers_nothing() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = landed(&dispatcher, &[("c1", true)]);
    let run = worker.path("run.json");
    let record = sandbox.read(&run);
    sandbox.write(&run, "{");
    assert_left_out(&sandbox, &dispatcher, &run);
    sandbox.write(&run, &record);

    let report = worker.path("report.json");
    fs::remove_file(sandbox.path(&report)).unwrap();
    assert_left_out(&sandbox, &dispatcher, &report);
    sandbox.write(&report, "{");
    assert_left_out(&sandbox, &dispatcher, &report);

    sandbox.git(&["commit", "--quiet", "--all", "-m", "by hand"]);
    let close = ["ticket", "close", &dispatcher.ticket, "--json"];
    let [closed, warning] = texts(sandbox.atelier_as(ALICE, &close).output().unwrap());
    let closed: Value = serde_json::from_str(&closed).unwrap();
    assert_eq!(closed["status"], "done");
    assert_eq!(closed["uncovered_criteria"], json!(["c1"]));
    assert!(warning.contains("report.json"), "{warning}");
}

#[test]
fn a_kind_that_cannot_be_used_does_not_hide_the_ticket() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = landed(&dispatcher, &[("c1", true)]);
    dispatcher.write_kind(Some("rollout"));
    assert_eq!(dispatcher.uncovered(), json!([]));
    sandbox.write(&worker.path("run.json"), "{");
    let args = ["ticket", "show", &dispatcher.ticket];
    let [text, warning] = texts(sandbox.atelier(&args).output().unwrap());
    assert!(
        text.contains("They are listed") && !text.contains("not covered"),
        "{text}"
    );
    assert!(warning.contains("could not tell"), "{warning}");
}
