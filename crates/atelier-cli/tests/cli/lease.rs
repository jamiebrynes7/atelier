use std::process::Stdio;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::paseo::{Agent, Fault};
use crate::support::{AddedTicket, Sandbox, stderr_of_refused, stdout_of};

const ALICE: &str = "9a41f4ab-21ec-4eee-b0b1-63dd7261e336";
const BOB: &str = "335fb2cc-3f0b-4cc3-9901-7c250cb8cbaa";
const ROUNDS: usize = 25;
const STUDIOS: usize = 3;
const CLAIMANTS: usize = 8;

fn studio() -> Sandbox {
    let sandbox = Sandbox::studio();
    for thread in [ALICE, BOB] {
        sandbox.paseo.set(thread, Agent::Running);
    }
    sandbox
}

fn add_ready(sandbox: &Sandbox, title: &str) -> AddedTicket {
    let ticket = sandbox.add(title);
    sandbox.succeed(&["ticket", "ready", &ticket.id]);
    ticket
}

fn leased_to_alice(sandbox: &Sandbox) -> AddedTicket {
    let ticket = add_ready(sandbox, "Contended");
    sandbox.succeed_as(ALICE, &["ticket", "claim", &ticket.id]);
    ticket
}

fn lease(thread: &str, state: &str) -> Value {
    json!({ "thread": thread, "state": state })
}

fn events(sandbox: &Sandbox, id: &str) -> Vec<(String, String)> {
    let history = sandbox.json(&["ticket", "history", id]);
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let events = history["events"].as_array().unwrap();
    events
        .iter()
        .map(|event| (text(&event["kind"]), text(&event["thread"])))
        .filter(|(kind, _)| kind != "created" && kind != "status_changed")
        .collect()
}

fn leased(thread: &str) -> (String, String) {
    ("leased".to_owned(), thread.to_owned())
}

fn released(thread: &str) -> (String, String) {
    ("released".to_owned(), thread.to_owned())
}

#[test]
fn a_claimed_ticket_is_in_progress_under_the_thread() {
    let sandbox = studio();
    let ticket = add_ready(&sandbox, "Wanted");
    let claim = sandbox.succeed_as(ALICE, &["ticket", "claim", &ticket.id, "--json"]);
    let claimed: Value = serde_json::from_str(&claim).unwrap();
    assert_eq!(claimed["lease"], lease(ALICE, "held"));
    assert_eq!(sandbox.paseo.inspections(), 0);

    assert_eq!(
        sandbox.files_in_last_commit(),
        [ticket.history_path(), ticket.path.clone()]
    );
    assert!(sandbox.is_clean());
    let stored = sandbox.read(&ticket.path);
    assert!(stored.contains(&format!("\nlease: {ALICE}\n")), "{stored}");

    let shown = sandbox.show(&ticket.id);
    assert_eq!(shown["lease"], lease(ALICE, "held"));
    assert_eq!(shown["status"], "ready");
    let text = sandbox.succeed(&["ticket", "show", &ticket.id]);
    let in_progress = format!("in progress, held by thread {ALICE}");
    assert!(text.contains(&in_progress), "{text}");
    let text = sandbox.succeed(&["ticket", "list"]);
    assert!(text.contains("(in progress)"), "{text}");
}

#[test]
fn another_live_thread_is_refused_and_the_holder_changes_nothing() {
    let sandbox = studio();
    let ticket = leased_to_alice(&sandbox);
    let commits = sandbox.commits();

    for agent in [Agent::Running, Agent::Idle, Agent::Closed] {
        sandbox.paseo.set(ALICE, agent);
        let error = sandbox.fail_as(BOB, &["ticket", "claim", &ticket.id]);
        assert!(
            error.contains(&format!("leased by thread {ALICE}")),
            "{error}"
        );
        assert_eq!(sandbox.show(&ticket.id)["lease"], lease(ALICE, "held"));
    }

    let calls = sandbox.paseo.inspections();
    let output = sandbox.succeed_as(ALICE, &["ticket", "claim", &ticket.id]);
    assert!(output.contains("already leased"), "{output}");
    assert_eq!(sandbox.paseo.inspections(), calls);
    assert_eq!(sandbox.commits(), commits);
    assert_eq!(events(&sandbox, &ticket.id), [leased(ALICE)]);
}

#[test]
fn the_lease_of_an_archived_or_deleted_thread_is_dropped_and_taken_over() {
    for agent in [Agent::Archived, Agent::Deleted] {
        let sandbox = studio();
        let ticket = leased_to_alice(&sandbox);
        sandbox.paseo.set(ALICE, agent);

        assert_eq!(sandbox.show(&ticket.id)["lease"], lease(ALICE, "dropped"));
        let text = sandbox.succeed(&["ticket", "show", &ticket.id]);
        assert!(
            text.contains("dropped") && text.contains(ALICE) && !text.contains("in progress"),
            "{text}"
        );
        let text = sandbox.succeed(&["ticket", "list"]);
        assert!(text.contains("(lease dropped)"), "{text}");

        let commits = sandbox.commits();
        sandbox.succeed_as(BOB, &["ticket", "claim", &ticket.id]);
        assert_eq!(sandbox.commits(), commits + 1);
        assert_eq!(
            sandbox.files_in_last_commit(),
            [ticket.history_path(), ticket.path.clone()]
        );
        assert_eq!(sandbox.show(&ticket.id)["lease"], lease(BOB, "held"));
        assert_eq!(
            events(&sandbox, &ticket.id),
            [leased(ALICE), released(ALICE), leased(BOB)]
        );
    }
}

fn keeps_the_lease_of_an_archived_thread_despite(fault: Fault) {
    let sandbox = studio();
    let ticket = leased_to_alice(&sandbox);
    sandbox.paseo.set(ALICE, Agent::Archived);
    sandbox.paseo.fail_with(fault);

    thread::scope(|scope| {
        scope.spawn(|| assert_eq!(sandbox.show(&ticket.id)["lease"], lease(ALICE, "unknown")));
        scope.spawn(|| {
            let text = sandbox.succeed(&["ticket", "show", &ticket.id]);
            assert!(
                text.contains(ALICE) && text.contains("Paseo could not be asked"),
                "{text}"
            );
        });
        scope.spawn(|| {
            let text = sandbox.succeed(&["ticket", "list"]);
            assert!(text.contains("Paseo could not be asked"), "{text}");
        });
        for (caller, command) in [(BOB, "claim"), (BOB, "scrap"), ("", "scrap")] {
            let (sandbox, id) = (&sandbox, &ticket.id);
            scope.spawn(move || {
                let error = sandbox.fail_as(caller, &["ticket", command, id]);
                assert!(
                    error.contains(ALICE) && error.contains("Paseo could not say"),
                    "{error}"
                );
            });
        }
    });
    assert_eq!(events(&sandbox, &ticket.id), [leased(ALICE)]);
}

#[test]
fn no_lease_is_dropped_while_the_daemon_is_unreachable() {
    keeps_the_lease_of_an_archived_thread_despite(Fault::Unreachable);
}

#[test]
fn no_lease_is_dropped_because_of_an_unexpected_answer() {
    keeps_the_lease_of_an_archived_thread_despite(Fault::Garbled);
}

#[test]
fn no_lease_is_dropped_while_paseo_hangs() {
    keeps_the_lease_of_an_archived_thread_despite(Fault::Hanging);
}

#[test]
fn no_lease_is_dropped_where_paseo_is_not_installed() {
    keeps_the_lease_of_an_archived_thread_despite(Fault::Missing);
}

#[test]
fn a_draft_can_be_leased_in_a_workstream_but_not_in_the_inbox() {
    let sandbox = studio();
    let ticket = sandbox.add("Idea");
    let error = sandbox.fail_as(ALICE, &["ticket", "claim", &ticket.id]);
    assert!(error.contains("is a draft in the inbox"), "{error}");
    assert_eq!(sandbox.show(&ticket.id)["lease"], json!(null));

    let workstream = sandbox.add_workstream("Plan");
    sandbox.succeed(&["ticket", "move", &ticket.id, &workstream.id]);
    sandbox.succeed_as(ALICE, &["ticket", "claim", &ticket.id]);
    let shown = sandbox.json(&["workstream", "show", &workstream.id]);
    assert_eq!(shown["tickets"][0]["lease"], lease(ALICE, "held"));
    assert_eq!(shown["tickets"][0]["status"], "draft");
}

#[test]
fn a_blocked_ticket_can_be_leased_and_a_closed_one_cannot() {
    let sandbox = studio();
    let blocked = add_ready(&sandbox, "Later").id;
    let closed = sandbox.add("Never").id;
    sandbox.succeed(&["ticket", "block", &blocked, "--on", &closed]);
    sandbox.succeed_as(ALICE, &["ticket", "claim", &blocked]);

    sandbox.succeed(&["ticket", "scrap", &closed]);
    let error = sandbox.fail_as(ALICE, &["ticket", "claim", &closed]);
    assert!(error.contains("is scrapped; reopen it first"), "{error}");
}

#[test]
fn only_a_paseo_agent_can_claim_or_release() {
    let sandbox = studio();
    let ticket = add_ready(&sandbox, "Wanted");
    for command in ["claim", "release"] {
        let args = ["ticket", command, &ticket.id];
        for error in [sandbox.fail(&args), sandbox.fail_as("", &args)] {
            assert!(error.contains("PASEO_AGENT_ID is not set"), "{error}");
        }
        let error = sandbox.fail_as("9a41f4ab", &args);
        assert!(error.contains("not the full id"), "{error}");
    }
    assert_eq!(events(&sandbox, &ticket.id), []);
}

#[test]
fn only_the_holder_can_release() {
    let sandbox = studio();
    let ticket = leased_to_alice(&sandbox);
    let args = ["ticket", "release", &ticket.id];
    let error = sandbox.fail_as(BOB, &args);
    assert!(error.contains(ALICE), "{error}");

    sandbox.succeed_as(ALICE, &args);
    assert_eq!(
        sandbox.files_in_last_commit(),
        [ticket.history_path(), ticket.path.clone()]
    );
    assert_eq!(sandbox.show(&ticket.id)["lease"], json!(null));
    assert!(!sandbox.read(&ticket.path).contains("lease"));
    assert_eq!(
        events(&sandbox, &ticket.id),
        [leased(ALICE), released(ALICE)]
    );
    let text = sandbox.succeed(&["ticket", "history", &ticket.id]);
    for line in [
        format!("leased to thread {ALICE}"),
        format!("lease of thread {ALICE} ended"),
    ] {
        assert!(text.contains(&line), "{text}");
    }

    let error = sandbox.fail_as(ALICE, &args);
    assert!(error.contains("not leased"), "{error}");
    sandbox.succeed_as(BOB, &["ticket", "claim", &ticket.id]);
    assert_eq!(sandbox.paseo.inspections(), 0);
}

#[test]
fn a_ticket_is_not_scrapped_while_another_live_thread_holds_it() {
    let sandbox = studio();
    let ticket = leased_to_alice(&sandbox);
    let args = ["ticket", "scrap", &ticket.id];
    for error in [sandbox.fail(&args), sandbox.fail_as(BOB, &args)] {
        assert!(
            error.contains(&format!("leased by thread {ALICE}")),
            "{error}"
        );
    }
    assert_eq!(sandbox.show(&ticket.id)["status"], "ready");
}

#[test]
fn scrapping_by_the_holder_or_after_it_is_gone_ends_the_lease() {
    for holder_is_gone in [false, true] {
        let sandbox = studio();
        let ticket = leased_to_alice(&sandbox);
        let args = ["ticket", "scrap", &ticket.id];
        match holder_is_gone {
            true => {
                sandbox.paseo.set(ALICE, Agent::Archived);
                sandbox.succeed(&args);
            }
            false => {
                sandbox.succeed_as(ALICE, &args);
                assert_eq!(sandbox.paseo.inspections(), 0);
            }
        }
        let shown = sandbox.show(&ticket.id);
        assert_eq!(
            (&shown["status"], &shown["lease"]),
            (&json!("scrapped"), &json!(null))
        );
        assert!(
            sandbox
                .files_in_last_commit()
                .contains(&format!("archive/{}", ticket.history_path()))
        );
        assert_eq!(
            events(&sandbox, &ticket.id),
            [leased(ALICE), released(ALICE)]
        );
    }
}

#[test]
fn a_lease_does_not_restrict_other_changes() {
    let sandbox = studio();
    let workstream = sandbox.add_workstream("Plan");
    let ticket = leased_to_alice(&sandbox);
    for args in [
        &["ticket", "edit", &ticket.id, "--priority", "high"][..],
        &["ticket", "ready", &ticket.id, "--review", "light"],
        &["ticket", "move", &ticket.id, &workstream.id],
    ] {
        sandbox.succeed(args);
    }
    assert_eq!(sandbox.paseo.inspections(), 0);
    assert_eq!(sandbox.show(&ticket.id)["lease"], lease(ALICE, "held"));
    assert_eq!(events(&sandbox, &ticket.id), [leased(ALICE)]);
}

#[test]
fn a_listing_asks_once_per_holder_and_not_at_all_without_leases() {
    let sandbox = studio();
    let ids = ["a", "b", "c", "d"].map(|title| add_ready(&sandbox, title).id);
    sandbox.succeed(&["ticket", "list"]);
    sandbox.succeed(&["ticket", "show", &ids[0]]);
    assert_eq!(sandbox.paseo.inspections(), 0);

    for (id, thread) in ids.iter().zip([ALICE, ALICE, BOB]) {
        sandbox.succeed_as(thread, &["ticket", "claim", id]);
    }
    let listing = sandbox.json(&["ticket", "list"]);
    let mut leases: Vec<_> = listing["tickets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ticket| ticket["lease"]["thread"].as_str().unwrap_or("nobody"))
        .collect();
    leases.sort();
    assert_eq!(leases, [BOB, ALICE, ALICE, "nobody"]);
    assert_eq!(sandbox.paseo.inspections(), 2);
    sandbox.succeed(&["workstream", "list"]);
    assert_eq!(sandbox.paseo.inspections(), 2);
}

#[test]
fn a_lease_edited_by_hand_is_not_committed() {
    let sandbox = studio();
    let ticket = leased_to_alice(&sandbox);
    let content = sandbox.read(&ticket.path);
    let line = format!("lease: {ALICE}\n");
    for edited in ["", &format!("lease: {BOB}\n")] {
        sandbox.write(&ticket.path, &content.replace(&line, edited));
        let error = sandbox.fail(&["commit", &ticket.path]);
        assert!(error.contains("the field `lease`"), "{error}");
    }
}

#[test]
fn a_hanging_paseo_does_not_block_other_writers() {
    let sandbox = studio();
    let ticket = leased_to_alice(&sandbox);
    sandbox.paseo.fail_with(Fault::Hanging);
    let mut claiming = sandbox
        .atelier_as(BOB, &["ticket", "claim", &ticket.id])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    while sandbox.paseo.inspections() == 0 {
        assert_eq!(claiming.try_wait().unwrap(), None);
        thread::sleep(Duration::from_millis(5));
    }

    sandbox.succeed(&["ticket", "add", "Meanwhile"]);
    assert_eq!(claiming.try_wait().unwrap(), None);

    let error = stderr_of_refused(claiming.wait_with_output().unwrap());
    assert!(error.contains("did not answer"), "{error}");
}

fn claim_at_once(sandbox: &Sandbox, id: &str, threads: &[String]) -> String {
    let claims: Vec<_> = threads
        .iter()
        .map(|thread| {
            sandbox
                .atelier_as(thread, &["ticket", "claim", id])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let (won, lost): (Vec<_>, Vec<_>) = threads
        .iter()
        .zip(claims)
        .map(|(thread, claim)| (thread, claim.wait_with_output().unwrap()))
        .partition(|(_, output)| output.status.success());
    let [(winner, output)] = <[_; 1]>::try_from(won).unwrap();
    assert!(stdout_of(output).contains(winner.as_str()));
    for (_, output) in lost {
        let error = stderr_of_refused(output);
        assert!(
            error.contains(&format!("leased by thread {winner}")),
            "{error}"
        );
    }
    assert_eq!(sandbox.show(id)["lease"], lease(winner, "held"));
    winner.clone()
}

fn in_many_rounds(play: impl Fn(&Sandbox, &[String]) + Sync) {
    let threads: Vec<_> = (0..CLAIMANTS)
        .map(|n| format!("{n:08}-21ec-4eee-b0b1-63dd7261e336"))
        .collect();
    let play_in_one_studio = || {
        let sandbox = studio();
        for thread in &threads {
            sandbox.paseo.set(thread, Agent::Running);
        }
        for _ in 0..ROUNDS.div_ceil(STUDIOS) {
            play(&sandbox, &threads);
        }
    };
    thread::scope(|scope| {
        for _ in 0..STUDIOS {
            scope.spawn(play_in_one_studio);
        }
    });
}

#[test]
fn processes_claiming_one_ticket_at_once_have_one_winner() {
    in_many_rounds(|sandbox, threads| {
        let ticket = add_ready(sandbox, "Contended");
        let winner = claim_at_once(sandbox, &ticket.id, threads);
        assert_eq!(events(sandbox, &ticket.id), [leased(&winner)]);
    });
}

#[test]
fn processes_taking_over_one_dropped_lease_at_once_have_one_winner() {
    in_many_rounds(|sandbox, threads| {
        let ticket = leased_to_alice(sandbox);
        sandbox.paseo.set(ALICE, Agent::Archived);
        let winner = claim_at_once(sandbox, &ticket.id, threads);
        assert_eq!(
            events(sandbox, &ticket.id),
            [leased(ALICE), released(ALICE), leased(&winner)]
        );
    });
}
