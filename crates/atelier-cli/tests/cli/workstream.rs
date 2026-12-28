use serde_json::json;

use crate::support::Sandbox;

#[test]
fn a_new_workstream_is_open_with_its_goal() {
    let sandbox = Sandbox::studio();
    let added = sandbox.json(&["workstream", "add", "Epics and ids", "--body", "The goal."]);
    let id = added["id"].as_str().unwrap();
    assert!(id.starts_with("w-"), "{id}");
    let path = format!("workstreams/{id}-epics-and-ids/workstream.md");
    assert_eq!(
        added,
        json!({
            "id": id,
            "title": "Epics and ids",
            "status": "open",
            "created_at": added["created_at"],
            "path": path,
            "body": "The goal.\n",
        })
    );
    assert_eq!(sandbox.files_in_last_commit(), [path]);

    sandbox.succeed(&["workstream", "rename", id, "Renamed"]);
    let shown = sandbox.json(&["workstream", "show", id]);
    assert_eq!(shown["title"], "Renamed");
    assert_eq!(shown["body"], "The goal.\n");
}

#[test]
fn a_workstream_closes_only_without_open_tickets_and_takes_its_specs_along() {
    let sandbox = Sandbox::studio();
    let workstream = sandbox.add_workstream("Finish");
    let [open, scrapped] = ["Open", "Scrapped"].map(|title| {
        let id = sandbox.add(title).id;
        sandbox.succeed(&["ticket", "move", &id, &workstream.id]);
        id
    });
    sandbox.succeed(&["ticket", "scrap", &scrapped]);
    let spec = format!("{}/specs/2026-12-28-plan.md", workstream.folder());
    sandbox.write(&spec, "# Plan\n");
    sandbox.succeed(&["commit", &spec]);

    for closing in ["done", "scrap"] {
        let error = sandbox.fail(&["workstream", closing, &workstream.id]);
        assert!(
            error.contains(&open) && !error.contains(&scrapped),
            "{error}"
        );
    }
    let listing = sandbox.json(&["workstream", "list"]);
    assert_eq!(listing["workstreams"][0]["open_tickets"], json!([open]));

    sandbox.succeed(&["ticket", "scrap", &open]);
    let done = sandbox.json(&["workstream", "done", &workstream.id]);
    assert_eq!(done["status"], "done");
    assert_eq!(done["path"], format!("archive/{}", workstream.path));
    assert_eq!(sandbox.read(&format!("archive/{spec}")), "# Plan\n");
    assert!(!sandbox.path(workstream.folder()).exists());
    assert_eq!(
        sandbox.json(&["workstream", "list"])["workstreams"],
        json!([])
    );
    let shown = sandbox.json(&["workstream", "show", &workstream.id]);
    assert_eq!(shown["tickets"].as_array().unwrap().len(), 2);
    assert!(sandbox.is_clean());
}

#[test]
fn reopening_a_ticket_reopens_its_closed_workstream_but_no_other_ticket() {
    let sandbox = Sandbox::studio();
    let workstream = sandbox.add_workstream("Back");
    let [back, stays] = ["Back", "Stays"].map(|title| {
        let id = sandbox.add(title).id;
        sandbox.succeed(&["ticket", "move", &id, &workstream.id]);
        sandbox.succeed(&["ticket", "scrap", &id]);
        id
    });
    sandbox.succeed(&["workstream", "scrap", &workstream.id]);
    let commits = sandbox.commits();

    sandbox.succeed(&["ticket", "reopen", &back]);

    assert_eq!(sandbox.commits(), commits + 1);
    let shown = sandbox.json(&["workstream", "show", &workstream.id]);
    assert_eq!(
        (&shown["status"], &shown["path"]),
        (&json!("open"), &json!(workstream.path))
    );
    assert_eq!(sandbox.listed(&["--workstream", &workstream.id]), [back]);
    assert_eq!(sandbox.show(&stays)["status"], "scrapped");
    assert!(sandbox.is_clean());
}

#[test]
fn a_closed_workstream_can_be_reopened_and_an_open_one_cannot() {
    let sandbox = Sandbox::studio();
    let id = sandbox.add_workstream("Twice").id;
    let error = sandbox.fail(&["workstream", "reopen", &id]);
    assert!(error.contains("nothing to reopen"), "{error}");
    sandbox.succeed(&["workstream", "done", &id]);
    let error = sandbox.fail(&["workstream", "scrap", &id]);
    assert!(error.contains("is done; reopen it first"), "{error}");
    let reopened = sandbox.json(&["workstream", "reopen", &id]);
    assert_eq!(reopened["status"], "open");
    assert!(sandbox.is_clean());
}

#[test]
fn tickets_of_an_unreadable_workstream_are_named_and_still_block() {
    let sandbox = Sandbox::studio();
    let [waiting, inside] = ["Waiting", "Inside"].map(|title| sandbox.add(title).id);
    let workstream = sandbox.add_workstream("Broken");
    sandbox.succeed(&["ticket", "move", &inside, &workstream.id]);
    sandbox.succeed(&["ticket", "block", &waiting, "--on", &inside]);
    let path = sandbox.show(&inside)["path"].clone();
    sandbox.write(&workstream.path, "no fields\n");

    let listing = sandbox.json(&["ticket", "list"]);
    assert_eq!(listing["tickets"].as_array().unwrap().len(), 1);
    assert_eq!(listing["tickets"][0]["id"], waiting);
    assert_eq!(listing["tickets"][0]["open_blockers"], json!([inside]));
    let unreadable = listing["unreadable"].as_array().unwrap();
    let ticket = unreadable.iter().find(|entry| entry["path"] == path);
    let reason = ticket.unwrap()["reason"].as_str().unwrap();
    assert!(reason.contains(&workstream.path), "{reason}");
}

#[test]
fn an_unreadable_workstream_does_not_hide_other_tickets() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Fine").id;
    let workstream = sandbox.add_workstream("Broken");
    sandbox.write(&workstream.path, "no fields\n");
    let output = sandbox.atelier(&["ticket", "list"]).output().unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains(&ticket));
    assert!(String::from_utf8_lossy(&output.stderr).contains(&workstream.path));
}
