use std::io::Write;
use std::process::Stdio;

use serde_json::json;

use crate::support::{Sandbox, stdout_of};

#[test]
fn a_new_ticket_is_a_normal_priority_draft_in_the_inbox() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.json(&["ticket", "add", "Fix the board"]);

    let id = ticket["id"].as_str().unwrap();
    let path = format!("inbox/{id}/ticket.md");
    assert!(id.starts_with("t-"), "{id}");
    assert_eq!(
        ticket,
        json!({
            "id": id,
            "title": "Fix the board",
            "kind": "change",
            "status": "draft",
            "priority": "normal",
            "created_at": ticket["created_at"],
            "labels": [],
            "repositories": [],
            "review": null,
            "blockers": [],
            "lease": null,
            "criteria": { "next": 1, "items": [] },
            "workstream": null,
            "open_blockers": [],
            "path": path,
            "body": "",
        })
    );
    let history = format!("inbox/{id}/history.jsonl");
    assert_eq!(sandbox.files_in_last_commit(), [history, path]);
}

#[test]
fn the_plugin_recognises_a_studio() {
    let contract = include_str!("../../../../plugin/contract.json");
    let contract: serde_json::Value = serde_json::from_str(contract).unwrap();
    let sandbox = Sandbox::studio();
    assert!(sandbox.path(contract["studio"].as_str().unwrap()).is_file());
}

#[test]
fn the_plugin_recognises_an_idea_in_the_inbox() {
    let contract = include_str!("../../../../plugin/contract.json");
    let contract: serde_json::Value = serde_json::from_str(contract).unwrap();
    let sandbox = Sandbox::studio();
    let idea = sandbox.add("Fix the board");
    let listed = || {
        let ticket = sandbox.json(&["ticket", "list"])["tickets"][0].take();
        json!({ "status": ticket["status"], "workstream": ticket["workstream"] })
    };
    assert_eq!(listed(), contract["idea"]);

    let workstream = sandbox.add_workstream("Board");
    sandbox.succeed(&["ticket", "move", &idea.id, &workstream.id]);
    assert_eq!(listed()["workstream"], workstream.id);
}

#[test]
fn a_ticket_keeps_the_priority_labels_repositories_and_body_it_was_given() {
    let sandbox = Sandbox::studio();
    sandbox.add_repository("obelus");
    sandbox.add_repository("atelier");
    let mut adding = sandbox
        .atelier(&[
            "ticket",
            "add",
            "Fix it",
            "--priority",
            "high",
            "--label",
            "ui",
            "--label",
            "bug",
            "--repo",
            "obelus",
            "--repo",
            "atelier",
            "--body",
            "-",
            "--json",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    adding
        .stdin
        .take()
        .unwrap()
        .write_all(b"## Goal\n\nIt works.")
        .unwrap();
    let added: serde_json::Value =
        serde_json::from_str(&stdout_of(adding.wait_with_output().unwrap())).unwrap();

    let id = added["id"].as_str().unwrap();
    let shown = sandbox.json(&["ticket", "show", id]);
    assert_eq!(shown, added);
    assert_eq!(shown["priority"], "high");
    assert_eq!(shown["labels"], json!(["bug", "ui"]));
    assert_eq!(shown["repositories"], json!(["atelier", "obelus"]));
    assert_eq!(shown["body"], "## Goal\n\nIt works.\n");

    let text = sandbox.succeed(&["ticket", "show", id]);
    for part in [
        id,
        "Fix it",
        "draft",
        "high",
        "bug, ui",
        "atelier, obelus",
        "It works.",
    ] {
        assert!(text.contains(part), "{part:?} is missing from {text}");
    }
}

#[test]
fn lists_are_sorted_by_priority() {
    let sandbox = Sandbox::studio();
    for priority in ["low", "high", "normal", "high"] {
        sandbox.succeed(&["ticket", "add", priority, "--priority", priority]);
    }

    let listing = sandbox.json(&["ticket", "list"]);
    let titles: Vec<_> = listing["tickets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ticket| ticket["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["high", "high", "normal", "low"]);

    let text = sandbox.succeed(&["ticket", "list"]);
    let last_words: Vec<_> = text
        .lines()
        .map(|line| line.split_whitespace().last().unwrap())
        .collect();
    assert_eq!(last_words, titles);
}

#[test]
fn tickets_of_equal_priority_are_listed_oldest_first() {
    let sandbox = Sandbox::studio();
    for (title, created_at) in [
        ("third", "2026-03-01T00:00:00Z"),
        ("first", "2025-12-31T00:00:00Z"),
        ("second", "2026-02-01T00:00:00Z"),
    ] {
        let ticket = sandbox.json(&["ticket", "add", title]);
        let path = ticket["path"].as_str().unwrap();
        let now = ticket["created_at"].as_str().unwrap();
        sandbox.write(path, &sandbox.read(path).replace(now, created_at));
    }
    let listing = sandbox.json(&["ticket", "list"]);
    let titles: Vec<_> = listing["tickets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ticket| ticket["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["first", "second", "third"]);
}

#[test]
fn an_edit_changes_only_the_fields_it_names() {
    let sandbox = Sandbox::studio();
    sandbox.add_repository("obelus");
    sandbox.add_repository("atelier");
    let added = sandbox.json(&[
        "ticket", "add", "Old", "--label", "bug", "--label", "ui", "--repo", "obelus", "--body",
        "Text",
    ]);
    let id = added["id"].as_str().unwrap();

    let edited = sandbox.json(&[
        "ticket",
        "edit",
        id,
        "--title",
        "New",
        "--priority",
        "low",
        "--remove-label",
        "bug",
        "--add-label",
        "cli",
        "--add-repo",
        "atelier",
        "--remove-repo",
        "obelus",
    ]);

    let mut expected = added.clone();
    expected["title"] = json!("New");
    expected["priority"] = json!("low");
    expected["labels"] = json!(["cli", "ui"]);
    expected["repositories"] = json!(["atelier"]);
    assert_eq!(edited, expected);
    assert_eq!(sandbox.json(&["ticket", "show", id]), expected);
}

#[test]
fn an_edit_that_changes_nothing_makes_no_commit() {
    let sandbox = Sandbox::studio();
    let id = sandbox.add("Same").id;
    let commits = sandbox.commits();
    let output = sandbox.succeed(&["ticket", "edit", &id, "--title", "Same"]);
    assert!(output.contains("nothing changed"), "{output}");
    assert_eq!(sandbox.commits(), commits);
}

#[test]
fn unusable_arguments_are_refused_before_anything_is_written() {
    let sandbox = Sandbox::studio();
    let id = sandbox.add("Existing").id;
    let commits = sandbox.commits();
    for args in [
        &["ticket", "add", " "][..],
        &["ticket", "add", "two\nlines"],
        &["ticket", "add", "a", "--priority", "urgent"],
        &["ticket", "add", "a", "--repo", "../obelus"],
        &["ticket", "show", "../inbox"],
        &["ticket", "edit", &id],
    ] {
        let output = sandbox.atelier(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    }
    assert_eq!(sandbox.commits(), commits);

    let error = sandbox.fail(&["ticket", "show", "t-none"]);
    assert!(error.contains("no ticket has the id t-none"), "{error}");
}

#[test]
fn a_malformed_ticket_is_named_and_left_alone_while_others_keep_working() {
    let sandbox = Sandbox::studio();
    let good = sandbox.add("Good");
    let broken = sandbox.add("Broken");
    let content = sandbox
        .read(&broken.path)
        .replace("priority: normal", "priority: urgent");
    assert!(content.contains("urgent"));
    sandbox.write(&broken.path, &content);
    sandbox.git(&["commit", "--quiet", "--all", "-m", "break it"]);

    for args in [
        &["ticket", "show", &broken.id][..],
        &["ticket", "edit", &broken.id, "--priority", "low"],
    ] {
        let error = sandbox.fail(args);
        assert!(error.contains(&broken.path), "{error}");
        assert!(error.contains("line 4"), "{error}");
        assert_eq!(error.lines().count(), 1, "{error}");
    }
    assert_eq!(sandbox.read(&broken.path), content);

    sandbox.succeed(&["ticket", "edit", &good.id, "--priority", "high"]);
    let added = sandbox.add("Later");
    let output = sandbox
        .atelier(&["ticket", "list", "--json"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stderr).contains(&broken.path));
    let listing: serde_json::Value = serde_json::from_str(&stdout_of(output)).unwrap();
    assert_eq!(listing["tickets"][0]["id"], good.id);
    assert_eq!(listing["tickets"][1]["id"], added.id);
    assert_eq!(listing["unreadable"][0]["path"], broken.path);
}

#[test]
fn a_ticket_is_known_by_the_name_of_its_folder() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Original");
    let content = sandbox.read(&ticket.path);
    assert!(!content.contains(&ticket.id), "{content}");

    sandbox.write("inbox/t-copy/ticket.md", &content);
    assert_eq!(sandbox.show("t-copy")["title"], "Original");

    let second = format!("archive/inbox/{}/ticket.md", ticket.id);
    sandbox.write(&second, &content);
    let error = sandbox.fail(&["ticket", "edit", &ticket.id, "--priority", "low"]);
    assert!(
        error.contains(&second) && error.contains(&ticket.path),
        "{error}"
    );
}

#[test]
fn a_ticket_in_a_folder_not_named_by_an_id_is_reported() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Good");
    sandbox.write("inbox/My notes/ticket.md", &sandbox.read(&ticket.path));
    sandbox.write("inbox/Other notes/notes.md", "ignored\n");
    let listing = sandbox.json(&["ticket", "list"]);
    assert_eq!(listing["tickets"].as_array().unwrap().len(), 1);
    let unreadable = listing["unreadable"].as_array().unwrap();
    assert_eq!(unreadable.len(), 1, "{unreadable:?}");
    assert_eq!(unreadable[0]["path"], "inbox/My notes/ticket.md");
    let reason = unreadable[0]["reason"].as_str().unwrap();
    assert!(reason.contains("not named by an id"), "{reason}");
}
