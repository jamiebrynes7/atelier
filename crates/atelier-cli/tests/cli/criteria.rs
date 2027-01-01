use serde_json::{Value, json};

use crate::dispatcher::{ALICE, Dispatcher, sandbox};
use crate::github::HEAD;
use crate::support::Sandbox;
use crate::worker::{PR, Worker, change};

const OLDEST: &str = "The oldest come first";
const FLAG: &str = "The flag is gone";

pub fn with_three(sandbox: &Sandbox) -> Dispatcher<'_> {
    let dispatcher = Dispatcher::ready(sandbox);
    for text in [OLDEST, FLAG] {
        dispatcher.criterion("add", &[text]);
    }
    dispatcher
}

pub fn report_on(verdicts: &[(&str, bool)]) -> Value {
    let judged = verdicts.iter().map(|(id, met)| match met {
        true => json!({"id": id, "met": true, "evidence": format!("A test of {id}")}),
        false => json!({"id": id, "met": false, "reason": format!("No time for {id}")}),
    });
    let mut report = change("completed");
    report["criteria"] = judged.collect();
    report
}

fn deliver(worker: &Worker, minute: u8, verdicts: &[(&str, bool)]) {
    worker.reports(minute, &report_on(verdicts));
    worker.collect();
    let sandbox = worker.dispatcher.sandbox;
    sandbox.paseo.end_turn(&worker.agent);
}

fn ids(run: &Value) -> Vec<&str> {
    let criteria = run["criteria"].as_array().unwrap().iter();
    criteria.map(|item| item["id"].as_str().unwrap()).collect()
}

impl Dispatcher<'_> {
    pub fn criterion(&self, command: &str, args: &[&str]) {
        let command = ["ticket", "criterion", command, &self.ticket];
        self.sandbox.succeed(&[&command[..], args].concat());
    }

    fn accept_warning(&self) -> String {
        let accept = ["ticket", "accept", &self.ticket, "--checked", HEAD];
        let output = self.sandbox.atelier_as(ALICE, &accept).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stderr).unwrap()
    }
}

#[test]
fn a_run_gets_only_the_criteria_it_is_about_and_has_to_report_on_exactly_those() {
    let sandbox = sandbox();
    let dispatcher = with_three(&sandbox);
    let named = ["c3", "c1", "c3"].map(|id| ["--criterion", id]).concat();

    let worker = Worker::of(&dispatcher, &dispatcher.start(&named));

    let recorded = dispatcher.recorded("01");
    assert_eq!(
        recorded["criteria"],
        json!([{"id": "c1", "text": "They are listed"}, {"id": "c3", "text": FLAG}])
    );
    assert_eq!(recorded["criteria_chosen"], true);
    let brief = dispatcher.brief("01");
    assert!(
        brief.contains(&format!("- c1: They are listed\n- c3: {FLAG}\n")),
        "{brief}"
    );
    assert!(
        !brief.contains("- c2") && !brief.contains(OLDEST),
        "{brief}"
    );
    let label = r#"atelier-worker={"criteria":["c1","c3"],"kind":"change"}"#;
    let given = sandbox.paseo.option_of("run", "--label");
    assert_eq!(given.as_deref(), Some(label));

    worker.reports(1, &report_on(&[("c1", true), ("c2", true)]));
    let error = worker.refused();
    for problem in ["c3 is missing", "c2 is not a criterion of this run"] {
        assert!(error.contains(problem), "{error}");
    }
    deliver(&worker, 2, &[("c1", true), ("c3", false)]);
    assert_eq!(worker.saved().unwrap()["criteria"][1]["id"], "c3");
}

#[test]
fn a_run_that_names_no_criteria_gets_all_and_its_record_stays_as_it_was() {
    let sandbox = sandbox();
    let dispatcher = with_three(&sandbox);
    dispatcher.start(&[]);
    let recorded = dispatcher.recorded("01");
    assert_eq!(ids(&recorded), ["c1", "c2", "c3"]);
    assert_eq!(recorded.get("criteria_chosen"), None);
}

#[test]
fn a_criterion_the_ticket_does_not_have_is_refused_before_anything_starts() {
    let sandbox = sandbox();
    let dispatcher = with_three(&sandbox);
    dispatcher.criterion("remove", &["c2"]);
    for unknown in ["c2", "c9"] {
        let error = dispatcher.refused(&["--criterion", "c1", "--criterion", unknown]);
        let expected = format!("the ticket has no criterion {unknown}");
        assert!(error.contains(&expected), "{error}");
    }

    let worker = Worker::start(&dispatcher);
    sandbox.paseo.end_turn(&worker.agent);
    let id = worker.id();
    let going_on = [
        dispatcher.continuing(&id, "gone"),
        vec!["--criterion", "c9"],
    ]
    .concat();
    let agents = sandbox.paseo.agents_in_workspaces().len();
    let error = dispatcher.refused_without_a_commit(&going_on);
    assert!(error.contains("has no criterion c9"), "{error}");
    assert_eq!(sandbox.paseo.agents_in_workspaces().len(), agents);
}

#[test]
fn a_run_that_goes_on_gets_the_chosen_criteria_as_they_are_now() {
    let sandbox = sandbox();
    let dispatcher = with_three(&sandbox);
    let named = ["--criterion", "c1", "--criterion", "c3"];
    let first = Worker::of(&dispatcher, &dispatcher.start(&named));
    sandbox.paseo.end_turn(&first.agent);
    dispatcher.criterion("reword", &["c1", "They are listed by age"]);
    dispatcher.criterion("remove", &["c3"]);

    let second = first.continued("gone", &[]);

    let recorded = dispatcher.recorded("02");
    let reworded = json!([{"id": "c1", "text": "They are listed by age"}]);
    assert_eq!(recorded["criteria"], reworded);
    assert_eq!(recorded["criteria_chosen"], true);
    let brief = dispatcher.brief("02");
    assert!(brief.contains("- c1: They are listed by age\n"), "{brief}");
    assert!(!brief.contains(OLDEST) && !brief.contains(FLAG), "{brief}");

    sandbox.paseo.end_turn(&second.agent);
    dispatcher.criterion("remove", &["c1"]);
    second.continued("gone", &[]);
    let recorded = dispatcher.recorded("03");
    assert_eq!(recorded["criteria"], json!([]));
    assert_eq!(recorded["criteria_chosen"], true);
    let brief = dispatcher.brief("03");
    assert!(!brief.contains("## Criteria"), "{brief}");
}

#[test]
fn a_run_that_goes_on_can_be_about_other_criteria() {
    let sandbox = sandbox();
    let dispatcher = with_three(&sandbox);
    let first = Worker::start(&dispatcher);
    deliver(&first, 1, &[("c1", true), ("c2", false), ("c3", false)]);

    let second = first.continued("gap", &["--criterion", "c2"]);

    assert_eq!(ids(&dispatcher.recorded("02")), ["c2"]);
    assert_eq!(dispatcher.recorded("02")["criteria_chosen"], true);
    let brief = dispatcher.brief("02");
    assert!(brief.contains("- c2 is not met: No time for c2"), "{brief}");
    assert!(
        !brief.contains("- c1") && !brief.contains("- c3"),
        "{brief}"
    );
    sandbox.paseo.end_turn(&second.agent);
    let third = second.continued("gone", &["--criterion", "c3"]);
    assert_eq!(ids(&dispatcher.recorded("03")), ["c3"]);
    sandbox.paseo.end_turn(&third.agent);
    third.continued("gone", &[]);
    assert_eq!(ids(&dispatcher.recorded("04")), ["c3"]);
}

#[test]
fn a_brief_tells_what_was_last_said_of_each_of_its_criteria() {
    let sandbox = sandbox();
    let dispatcher = with_three(&sandbox);
    let first = Worker::start(&dispatcher);
    deliver(&first, 1, &[("c1", false), ("c2", false), ("c3", true)]);
    let second = first.continued("gap", &["--criterion", "c2"]);
    deliver(&second, 2, &[("c2", true)]);
    dispatcher.criterion("reword", &["c3", "No flag is left"]);

    second.continued("gap", &["--criterion", "c1", "--criterion", "c3"]);

    let brief = dispatcher.brief("03");
    let first = first.id();
    for line in [
        format!("- c1 is not met, said run `{first}`: No time for c1\n"),
        format!("- c3, as it was worded then, is met, said run `{first}`: A test of c3\n"),
    ] {
        assert!(brief.contains(&line), "{line} is not in: {brief}");
    }
    assert!(!brief.contains("- c2"), "{brief}");
}

#[test]
fn a_run_that_goes_on_from_one_with_all_criteria_gets_all_that_there_are_now() {
    let sandbox = sandbox();
    let dispatcher = with_three(&sandbox);
    let first = Worker::start(&dispatcher);
    sandbox.paseo.end_turn(&first.agent);
    dispatcher.criterion("remove", &["c2"]);
    dispatcher.criterion("add", &["It is fast"]);
    first.continued("gone", &[]);
    let recorded = dispatcher.recorded("02");
    assert_eq!(ids(&recorded), ["c1", "c3", "c4"]);
    assert_eq!(recorded.get("criteria_chosen"), None);
}

#[test]
fn accepting_goes_by_the_latest_report_on_each_criterion_of_a_pr() {
    let sandbox = sandbox();
    let dispatcher = with_three(&sandbox);
    sandbox.github.open(PR, HEAD);
    let first = Worker::start(&dispatcher);
    deliver(&first, 1, &[("c1", false), ("c2", false), ("c3", true)]);
    let second = first.continued("gap", &["--criterion", "c2"]);
    deliver(&second, 2, &[("c2", true)]);

    let warning = dispatcher.accept_warning();
    let unmet = format!("c1 is not met, says the report of {}", first.id());
    assert!(warning.contains(&unmet), "{warning}");
    assert!(
        !warning.contains("c2 is") && !warning.contains("c3 is"),
        "{warning}"
    );

    let third = second.continued("gap", &["--criterion", "c1", "--criterion", "c3"]);
    deliver(&third, 3, &[("c1", true), ("c3", false)]);
    let warning = dispatcher.accept_warning();
    let unmet = format!("c3 is not met, says the report of {}", third.id());
    assert!(warning.contains(&unmet), "{warning}");
    assert!(!warning.contains("c1 is"), "{warning}");
}
