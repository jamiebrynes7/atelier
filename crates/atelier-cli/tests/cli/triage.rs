use serde_json::json;

use crate::support::Sandbox;

fn change(from: &str, to: &str) -> (String, String) {
    (from.to_owned(), to.to_owned())
}

#[test]
fn a_ticket_moves_from_the_inbox_and_between_workstreams_keeping_its_id() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Travel");
    let first = sandbox.add_workstream("First");
    let second = sandbox.add_workstream("Second");
    let name = ticket.path.split('/').nth(1).unwrap().to_owned();

    for workstream in [&first, &second] {
        let moved = sandbox.json(&["ticket", "move", &ticket.id, &workstream.id]);
        assert_eq!(moved["id"], ticket.id);
        assert_eq!(moved["workstream"], workstream.id);
        assert_eq!(
            moved["path"],
            format!("{}/tickets/{name}/ticket.md", workstream.folder())
        );
        assert!(sandbox.is_clean());
    }
    assert!(!sandbox.path("inbox").join(&name).exists());
    assert!(!sandbox.path(first.folder()).join("tickets").exists());
    let history = sandbox.json(&["ticket", "history", &ticket.id]);
    assert_eq!(history["events"][0]["kind"], "created");

    let commits = sandbox.commits();
    sandbox.succeed(&["ticket", "move", &ticket.id, &second.id]);
    assert_eq!(sandbox.commits(), commits);
}

#[test]
fn a_ticket_cannot_move_into_a_closed_or_unknown_workstream() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Stay");
    let workstream = sandbox.add_workstream("Over");
    sandbox.succeed(&["workstream", "done", &workstream.id]);
    let error = sandbox.fail(&["ticket", "move", &ticket.id, &workstream.id]);
    assert!(error.contains("is done; reopen it first"), "{error}");
    let error = sandbox.fail(&["ticket", "move", &ticket.id, "w-none"]);
    assert!(error.contains("no workstream has the id w-none"), "{error}");
    assert_eq!(sandbox.show(&ticket.id)["path"], ticket.path);
}

#[test]
fn ready_records_a_review_level_in_the_inbox_and_in_a_workstream() {
    let sandbox = Sandbox::studio();
    let inbox = sandbox.add("Urgent");
    let planned = sandbox.add("Planned");
    let workstream = sandbox.add_workstream("Plan");
    sandbox.succeed(&["ticket", "move", &planned.id, &workstream.id]);

    let ready = sandbox.json(&["ticket", "ready", &inbox.id]);
    assert_eq!(
        (&ready["status"], &ready["review"]),
        (&json!("ready"), &json!("full"))
    );
    let files = sandbox.files_in_last_commit();
    assert_eq!(files, [inbox.history_path(), inbox.path.clone()]);
    let ready = sandbox.json(&["ticket", "ready", &planned.id, "--review", "light"]);
    assert_eq!(
        (&ready["status"], &ready["review"]),
        (&json!("ready"), &json!("light"))
    );

    sandbox.succeed(&["ticket", "ready", &inbox.id, "--review", "light"]);
    assert_eq!(sandbox.show(&inbox.id)["review"], "light");
    assert_eq!(
        sandbox.status_changes(&inbox.id),
        [change("draft", "ready")]
    );

    let help = sandbox.succeed(&["ticket", "ready", "--help"]);
    assert!(help.contains("Only the user decides"), "{help}");
}

#[test]
fn criteria_keep_their_ids() {
    let sandbox = Sandbox::studio();
    let id = sandbox.add("Checked").id;
    for text in ["one", "two", "three"] {
        sandbox.succeed(&["ticket", "criterion", "add", &id, text]);
    }
    sandbox.succeed(&["ticket", "criterion", "remove", &id, "c3"]);
    sandbox.succeed(&["ticket", "criterion", "remove", &id, "c1"]);
    sandbox.succeed(&["ticket", "criterion", "reword", &id, "c2", "second: 2"]);
    let output = sandbox.succeed(&["ticket", "criterion", "add", &id, "four"]);
    assert_eq!(output, format!("added c4 to {id}\n"));
    assert_eq!(
        sandbox.show(&id)["criteria"]["items"],
        json!([{ "id": "c2", "text": "second: 2" }, { "id": "c4", "text": "four" }])
    );
    let error = sandbox.fail(&["ticket", "criterion", "remove", &id, "c1"]);
    assert!(error.contains("no criterion c1"), "{error}");
}

#[test]
fn a_ticket_is_blocked_until_its_blockers_close() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Later").id;
    let blocker = sandbox.add("First").id;
    sandbox.succeed(&["ticket", "block", &ticket, "--on", &blocker]);

    assert_eq!(sandbox.show(&ticket)["open_blockers"], json!([blocker]));
    let blocked = format!("blocked by {blocker}");
    let listed = sandbox.succeed(&["ticket", "list", "--search", "later"]);
    assert!(listed.contains(&blocked), "{listed}");

    sandbox.succeed(&["ticket", "scrap", &blocker]);
    let shown = sandbox.show(&ticket);
    assert_eq!(shown["open_blockers"], json!([]));
    assert_eq!(shown["blockers"], json!([blocker]));
    let listed = sandbox.succeed(&["ticket", "list"]);
    assert!(!listed.contains("blocked"), "{listed}");

    sandbox.succeed(&["ticket", "reopen", &blocker]);
    assert_eq!(sandbox.show(&ticket)["open_blockers"], json!([blocker]));
    let scrapped = sandbox.json(&["ticket", "scrap", &ticket]);
    assert_eq!(scrapped["open_blockers"], json!([]));
    sandbox.succeed(&["ticket", "reopen", &ticket]);
    sandbox.succeed(&["ticket", "unblock", &ticket, "--on", &blocker]);
    assert_eq!(sandbox.show(&ticket)["blockers"], json!([]));
}

#[test]
fn blockers_that_can_never_be_met_are_refused() {
    let sandbox = Sandbox::studio();
    let [a, b, c] = ["a", "b", "c"].map(|title| sandbox.add(title).id);
    sandbox.succeed(&["ticket", "block", &a, "--on", &b]);
    sandbox.succeed(&["ticket", "block", &b, "--on", &c]);
    let commits = sandbox.commits();
    for (id, blocker, reason) in [
        (&a, "t-none", "no ticket has the id t-none"),
        (&a, a.as_str(), "cannot wait for itself"),
        (&c, a.as_str(), "which is waiting for"),
    ] {
        let error = sandbox.fail(&["ticket", "block", id, "--on", blocker]);
        assert!(error.contains(reason), "{error}");
    }
    assert_eq!(sandbox.commits(), commits);
}

#[test]
fn a_scrapped_ticket_is_archived_out_of_lists_but_still_found() {
    let sandbox = Sandbox::studio();
    let workstream = sandbox.add_workstream("Going on");
    let kept = sandbox.add("Kept idea").id;
    let scrapped = sandbox.add("Scrapped idea").id;
    sandbox.succeed(&["ticket", "move", &scrapped, &workstream.id]);
    let open_path = sandbox.show(&scrapped)["path"].clone();

    let shown = sandbox.json(&["ticket", "scrap", &scrapped]);
    assert_eq!(shown["status"], "scrapped");
    assert_eq!(shown["workstream"], workstream.id);
    let archived = format!("archive/{}", open_path.as_str().unwrap());
    assert_eq!(shown["path"], archived);
    assert!(sandbox.path(&workstream.path).exists());

    assert_eq!(sandbox.listed(&[]), [kept.as_str()]);
    assert_eq!(sandbox.listed(&["--search", "IDEA"]), [kept]);
    let everything = sandbox.listed(&["--search", "scrapped", "--archived"]);
    assert_eq!(everything, [scrapped.as_str()]);

    for args in [["ticket", "scrap"], ["ticket", "ready"]] {
        let error = sandbox.fail(&[&args[..], &[&scrapped]].concat());
        assert!(error.contains("is scrapped; reopen it first"), "{error}");
    }

    sandbox.succeed(&["ticket", "reopen", &scrapped]);
    let shown = sandbox.show(&scrapped);
    assert_eq!(
        (&shown["status"], &shown["path"]),
        (&json!("draft"), &open_path)
    );
    assert_eq!(
        sandbox.status_changes(&scrapped),
        [change("draft", "scrapped"), change("scrapped", "draft")]
    );
    assert!(sandbox.is_clean());
}

#[test]
fn a_reopened_ticket_needs_approval_again() {
    let sandbox = Sandbox::studio();
    let id = sandbox.add("Again").id;
    let error = sandbox.fail(&["ticket", "reopen", &id]);
    assert!(error.contains("nothing to reopen"), "{error}");
    sandbox.succeed(&["ticket", "ready", &id]);
    sandbox.succeed(&["ticket", "scrap", &id]);
    let reopened = sandbox.json(&["ticket", "reopen", &id]);
    assert_eq!(
        (&reopened["status"], &reopened["review"]),
        (&json!("draft"), &json!(null))
    );
}

#[test]
fn a_refused_commit_moves_everything_back() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Stuck");
    let workstream = sandbox.add_workstream("Empty");
    let content = sandbox.read(&ticket.path);
    sandbox.refuse_commits();
    for args in [
        &["ticket", "scrap", &ticket.id][..],
        &["ticket", "move", &ticket.id, &workstream.id],
        &["workstream", "done", &workstream.id],
    ] {
        let error = sandbox.fail(args);
        assert!(error.contains("refused by the hook"), "{error}");
        assert!(sandbox.is_clean());
        assert_eq!(sandbox.read(&ticket.path), content);
        assert!(!sandbox.path("archive/inbox").exists());
        assert!(!sandbox.path("archive/workstreams").exists());
        assert!(!sandbox.path(workstream.folder()).join("tickets").exists());
    }
    assert_eq!(sandbox.status_changes(&ticket.id), []);
}

#[test]
fn a_ticket_with_uncommitted_files_is_not_moved() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Busy");
    let notes = ticket.path.replace("ticket.md", "notes.md");
    sandbox.write(&notes, "unsaved\n");
    let error = sandbox.fail(&["ticket", "scrap", &ticket.id]);
    assert!(error.contains("uncommitted changes"), "{error}");
    assert_eq!(sandbox.read(&notes), "unsaved\n");
    assert_eq!(sandbox.show(&ticket.id)["status"], "draft");
}
