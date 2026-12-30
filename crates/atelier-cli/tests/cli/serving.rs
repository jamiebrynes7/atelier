use std::collections::BTreeMap;
use std::process::Stdio;
use std::thread::sleep;
use std::time::Duration;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, BOB, Dispatcher, sandbox};
use crate::paseo::{Agent, Fault};
use crate::support::{AddedWorkstream, Sandbox};
use crate::worker::Worker;

const ROUNDS: usize = 8;

struct Studio {
    sandbox: Sandbox,
    importer: AddedWorkstream,
    billing: AddedWorkstream,
}

impl Studio {
    fn new() -> Self {
        let sandbox = sandbox();
        Self {
            importer: sandbox.add_workstream("Importer"),
            billing: sandbox.add_workstream("Billing"),
            sandbox,
        }
    }

    fn in_inbox(&self) -> String {
        let id = self.sandbox.add("Wanted").id;
        self.sandbox.succeed(&["ticket", "ready", &id]);
        id
    }

    fn ticket_in(&self, workstream: &AddedWorkstream) -> String {
        let id = self.in_inbox();
        self.sandbox
            .succeed(&["ticket", "move", &id, &workstream.id]);
        id
    }

    fn claim(&self, id: &str) -> String {
        let mut claim = self.sandbox.atelier_as(ALICE, &["ticket", "claim", id]);
        let output = claim.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stderr).unwrap()
    }

    fn refuses_claim(&self, id: &str) -> String {
        let commits = self.sandbox.commits();
        let error = self.sandbox.fail_as(ALICE, &["ticket", "claim", id]);
        assert_eq!(self.sandbox.commits(), commits);
        assert_eq!(self.holder_of(id), None);
        error
    }

    fn release(&self, id: &str) {
        self.sandbox.succeed_as(ALICE, &["ticket", "release", id]);
    }

    fn holder_of(&self, id: &str) -> Option<String> {
        let shown = self.sandbox.show(id);
        shown["lease"]["thread"].as_str().map(str::to_owned)
    }

    fn home_of(&self, id: &str) -> Value {
        self.sandbox.show(id)["workstream"].clone()
    }

    fn root(&self) -> String {
        let root = self.sandbox.path("").canonicalize().unwrap();
        root.to_str().unwrap().trim_end_matches('/').to_owned()
    }

    fn labels(&self, workstream: Option<&AddedWorkstream>) -> BTreeMap<String, String> {
        let studio = ("atelier.studio".to_owned(), self.root());
        let workstream =
            workstream.map(|served| ("atelier.workstream".to_owned(), served.id.clone()));
        [studio].into_iter().chain(workstream).collect()
    }

    fn assert_serves_importer(&self, error: &str) {
        for part in [&self.importer.id, "Importer", "new thread"] {
            assert!(error.contains(part), "{error}");
        }
    }
}

#[test]
fn a_thread_claims_tickets_of_one_workstream_and_of_the_inbox() {
    let studio = Studio::new();
    studio.claim(&studio.in_inbox());
    studio.claim(&studio.ticket_in(&studio.importer));
    let other = studio.ticket_in(&studio.billing);
    studio.assert_serves_importer(&studio.refuses_claim(&other));

    studio.claim(&studio.ticket_in(&studio.importer));
    studio.claim(&studio.in_inbox());
    studio.sandbox.succeed_as(BOB, &["ticket", "claim", &other]);
}

#[test]
fn the_workstream_stays_after_the_leases_ended_and_it_was_closed_without_paseo() {
    let studio = Studio::new();
    let ticket = studio.ticket_in(&studio.importer);
    let other = studio.ticket_in(&studio.billing);
    studio.claim(&ticket);
    studio.release(&ticket);
    studio.sandbox.paseo.fail_with(Fault::Unreachable);
    studio.assert_serves_importer(&studio.refuses_claim(&other));

    studio.sandbox.succeed(&["ticket", "scrap", &ticket]);
    let close = ["workstream", "done", &studio.importer.id];
    studio.sandbox.succeed(&close);
    studio.assert_serves_importer(&studio.refuses_claim(&other));
    let warning = studio.claim(&studio.in_inbox());
    assert!(warning.contains("Cannot reach the daemon"), "{warning}");
}

#[test]
fn a_workstream_follows_the_tickets_that_were_moved() {
    let studio = Studio::new();
    let ticket = studio.ticket_in(&studio.importer);
    studio.claim(&ticket);
    studio.release(&ticket);
    let to_billing = ["ticket", "move", &ticket, &studio.billing.id];
    studio.sandbox.succeed(&to_billing);
    studio.claim(&studio.ticket_in(&studio.billing));
    let error = studio.refuses_claim(&studio.ticket_in(&studio.importer));
    assert!(error.contains("Billing"), "{error}");
}

#[test]
fn a_released_ticket_that_moves_away_does_not_take_its_former_holder_along() {
    let studio = Studio::new();
    studio.claim(&studio.ticket_in(&studio.importer));
    sleep(Duration::from_millis(1100));
    let misplaced = studio.in_inbox();
    studio.claim(&misplaced);
    let to_billing = ["ticket", "move", &misplaced, &studio.billing.id];
    studio.assert_serves_importer(&studio.sandbox.fail(&to_billing));
    studio.release(&misplaced);
    studio.sandbox.succeed(&to_billing);

    studio.claim(&studio.ticket_in(&studio.importer));
    assert_eq!(
        studio.sandbox.paseo.labels_of(ALICE),
        studio.labels(Some(&studio.importer))
    );
    studio.assert_serves_importer(&studio.refuses_claim(&misplaced));
}

#[test]
fn a_ticket_that_is_held_can_always_be_claimed_again() {
    let studio = Studio::new();
    let tickets = [(); 2].map(|()| studio.ticket_in(&studio.importer));
    for id in &tickets {
        studio.claim(id);
    }
    studio.sandbox.paseo.set(ALICE, Agent::Archived);
    let to_billing = ["ticket", "move", &tickets[0], &studio.billing.id];
    studio.sandbox.succeed(&to_billing);
    studio.sandbox.paseo.set(ALICE, Agent::Running);
    for id in &tickets {
        studio.claim(id);
    }
}

#[test]
fn a_leased_ticket_moves_only_into_the_workstream_of_its_holder() {
    let studio = Studio::new();
    let ticket = studio.in_inbox();
    studio.claim(&ticket);
    assert_eq!(studio.sandbox.paseo.labels_of(ALICE), studio.labels(None));
    let into = |workstream: &AddedWorkstream| {
        ["ticket", "move", &ticket, &workstream.id].map(str::to_owned)
    };
    let [to_importer, to_billing] = [&studio.importer, &studio.billing].map(into);
    let to_importer = to_importer.each_ref().map(String::as_str);
    let to_billing = to_billing.each_ref().map(String::as_str);

    studio.sandbox.succeed(&to_importer);
    assert_eq!(
        studio.sandbox.paseo.labels_of(ALICE),
        studio.labels(Some(&studio.importer))
    );
    let error = studio.refuses_claim(&studio.ticket_in(&studio.billing));
    studio.assert_serves_importer(&error);

    let error = studio.sandbox.fail(&to_billing);
    for part in [ALICE, &studio.importer.id, "Importer"] {
        assert!(error.contains(part), "{error}");
    }
    studio.sandbox.succeed(&to_importer);

    studio.sandbox.paseo.fail_with(Fault::Unreachable);
    let error = studio.sandbox.fail(&to_billing);
    assert!(error.contains("Paseo could not say"), "{error}");
    assert_eq!(studio.home_of(&ticket), json!(studio.importer.id));
    studio.sandbox.paseo.recover_from(Fault::Unreachable);

    studio.sandbox.paseo.set(ALICE, Agent::Archived);
    studio.sandbox.succeed(&to_billing);
    assert_eq!(studio.home_of(&ticket), json!(studio.billing.id));
}

#[test]
fn a_move_counts_even_if_the_holder_cannot_be_labelled() {
    let studio = Studio::new();
    let ticket = studio.in_inbox();
    studio.claim(&ticket);
    let refusing = Fault::Refusing("agent update");
    studio.sandbox.paseo.fail_with(refusing);
    let args = ["ticket", "move", &ticket, &studio.importer.id, "--json"];
    let output = studio.sandbox.atelier(&args).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let moved: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(moved["workstream"], studio.importer.id);
    let warning = String::from_utf8(output.stderr).unwrap();
    assert!(warning.contains("The fake refuses"), "{warning}");
}

#[test]
fn a_damaged_history_is_left_out_with_a_warning() {
    let studio = Studio::new();
    let damaged = studio.ticket_in(&studio.importer);
    studio.claim(&damaged);
    let path = studio.sandbox.show(&damaged)["path"].clone();
    let path = path.as_str().unwrap().replace("ticket.md", "history.jsonl");
    let content = studio.sandbox.read(&path);
    studio.sandbox.write(&path, &format!("<<<<<<<\n{content}"));

    let ticket = studio.in_inbox();
    let warning = studio.claim(&ticket);
    assert!(
        warning.contains(&damaged) && warning.contains("line 1"),
        "{warning}"
    );
    let args = ["ticket", "move", &ticket, &studio.billing.id];
    let output = studio.sandbox.atelier(&args).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let warning = String::from_utf8(output.stderr).unwrap();
    assert!(warning.contains(&damaged), "{warning}");
}

#[test]
fn a_refusal_names_the_histories_it_could_not_read() {
    let studio = Studio::new();
    let held = studio.ticket_in(&studio.importer);
    let from_inbox = studio.in_inbox();
    studio.claim(&held);
    studio.claim(&from_inbox);
    let damaged = studio.in_inbox();
    let path = studio.sandbox.show(&damaged)["path"].clone();
    let path = path.as_str().unwrap().replace("ticket.md", "history.jsonl");
    studio.sandbox.write(&path, "<<<<<<<\n");

    let claim = studio.refuses_claim(&studio.ticket_in(&studio.billing));
    let args = ["ticket", "move", &from_inbox, &studio.billing.id];
    for error in [claim, studio.sandbox.fail(&args)] {
        assert!(
            error.contains(&damaged) && error.contains("Importer"),
            "{error}"
        );
    }
}

#[test]
fn the_rule_stands_without_the_title_of_the_workstream() {
    let studio = Studio::new();
    studio.claim(&studio.ticket_in(&studio.importer));
    let from_inbox = studio.in_inbox();
    studio.claim(&from_inbox);
    let other = studio.ticket_in(&studio.billing);
    studio.sandbox.write(&studio.importer.path, "damaged");

    let error = studio.refuses_claim(&other);
    assert!(error.contains(&studio.importer.id), "{error}");
    assert!(error.contains("new thread"), "{error}");
    studio.sandbox.paseo.set(ALICE, Agent::Archived);
    let args = ["ticket", "move", &from_inbox, &studio.billing.id];
    studio.sandbox.succeed(&args);
}

#[test]
fn another_workstream_is_the_reason_even_if_another_thread_holds_the_ticket() {
    let studio = Studio::new();
    studio.claim(&studio.ticket_in(&studio.importer));
    let other = studio.ticket_in(&studio.billing);
    studio.sandbox.succeed_as(BOB, &["ticket", "claim", &other]);
    let inspections = studio.sandbox.paseo.inspections();
    let error = studio.sandbox.fail_as(ALICE, &["ticket", "claim", &other]);
    studio.assert_serves_importer(&error);
    assert_eq!(studio.sandbox.paseo.inspections(), inspections);
}

#[test]
fn a_move_labels_a_holder_whose_workstream_came_from_another_ticket() {
    let studio = Studio::new();
    let [released, held] = [studio.in_inbox(), studio.in_inbox()];
    studio.claim(&released);
    studio.claim(&held);
    studio.release(&released);
    for (id, workstream) in [(&released, None), (&held, Some(&studio.importer))] {
        let args = ["ticket", "move", id, &studio.importer.id];
        studio.sandbox.succeed(&args);
        assert_eq!(
            studio.sandbox.paseo.labels_of(ALICE),
            studio.labels(workstream)
        );
    }
}

#[test]
fn claims_of_one_thread_at_once_end_up_in_one_workstream() {
    let studio = Studio::new();
    for round in 0..ROUNDS {
        let thread = format!("{round:08}-21ec-4eee-b0b1-63dd7261e336");
        studio.sandbox.paseo.set(&thread, Agent::Running);
        let tickets = [&studio.importer, &studio.billing].map(|home| studio.ticket_in(home));
        let claims = tickets.each_ref().map(|id| {
            studio
                .sandbox
                .atelier_as(&thread, &["ticket", "claim", id])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        });
        let succeeded = claims.map(|mut claim| claim.wait().unwrap().success());
        assert_ne!(succeeded[0], succeeded[1]);
    }
}

#[test]
fn a_lease_labels_the_thread_with_its_studio_and_the_workstream_it_serves() {
    let studio = Studio::new();
    let paseo = &studio.sandbox.paseo;
    studio.claim(&studio.in_inbox());
    assert_eq!(paseo.labels_of(ALICE), studio.labels(None));
    studio.claim(&studio.ticket_in(&studio.importer));
    let labels = studio.labels(Some(&studio.importer));
    assert_eq!(paseo.labels_of(ALICE), labels);
    studio.claim(&studio.in_inbox());
    assert_eq!(paseo.labels_of(ALICE), labels);
    let asked = paseo.option_of("agent update", "--label").unwrap();
    assert_eq!(asked, format!("atelier.studio={}", studio.root()));
}

#[test]
fn a_lease_without_labels_counts_and_claiming_again_sets_them() {
    let studio = Studio::new();
    let ticket = studio.ticket_in(&studio.importer);
    let refusing = Fault::Refusing("agent update");
    studio.sandbox.paseo.fail_with(refusing);
    let warning = studio.claim(&ticket);
    assert!(warning.contains("The fake refuses"), "{warning}");
    assert_eq!(studio.holder_of(&ticket).as_deref(), Some(ALICE));
    assert_eq!(studio.sandbox.paseo.labels_of(ALICE), BTreeMap::new());

    studio.sandbox.paseo.recover_from(refusing);
    assert_eq!(studio.claim(&ticket), "");
    assert_eq!(
        studio.sandbox.paseo.labels_of(ALICE),
        studio.labels(Some(&studio.importer))
    );
}

#[test]
fn a_studio_that_paseo_would_misread_is_not_set_as_a_label() {
    for name in ["mine, all", "trailing "] {
        let studio = Studio::new();
        let ticket = studio.ticket_in(&studio.importer);
        let outside = tempfile::tempdir().unwrap();
        let place = outside.path().join(name);
        std::fs::rename(studio.sandbox.path(""), &place).unwrap();
        let claim = [
            "ticket",
            "claim",
            &ticket,
            "--studio",
            place.to_str().unwrap(),
        ];
        std::fs::create_dir(studio.sandbox.path("")).unwrap();
        let output = studio.sandbox.atelier_as(ALICE, &claim).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let warning = String::from_utf8(output.stderr).unwrap();
        assert!(
            warning.contains("atelier.studio") && warning.contains(name),
            "{warning}"
        );
        assert!(!warning.contains("tries again"), "{warning}");
        let workstream = ("atelier.workstream".to_owned(), studio.importer.id.clone());
        assert_eq!(
            studio.sandbox.paseo.labels_of(ALICE),
            BTreeMap::from([workstream])
        );
    }
}

#[test]
fn workers_start_with_labels_that_say_where_they_belong() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    let root = sandbox.path("").canonicalize().unwrap();
    let workstream = sandbox.show(&dispatcher.ticket)["workstream"].clone();
    let expected = |run: &str| {
        json!({
            "atelier-worker": r#"{"criteria":["c1"],"kind":"change"}"#,
            "atelier.studio": root.to_str().unwrap().trim_end_matches('/'),
            "atelier.workstream": workstream,
            "atelier.thread": ALICE,
            "atelier.ticket": dispatcher.ticket,
            "atelier.run": run,
            "atelier.repository": "site",
        })
    };
    let labels = |worker: &Worker| json!(sandbox.paseo.labels_of(&worker.agent));
    assert_eq!(labels(&worker), expected(&worker.id()));

    sandbox.paseo.end_turn(&worker.agent);
    let next = worker.continued("user", &[]);
    assert_eq!(labels(&next), expected(&next.id()));
    assert!(!sandbox.paseo.labels_of(ALICE).contains_key("atelier.run"));

    let in_inbox = dispatcher.another();
    let labels = labels(&Worker::start(&in_inbox));
    assert_eq!(labels.get("atelier.workstream"), None);
    assert_eq!(labels["atelier.ticket"], in_inbox.ticket);
}
