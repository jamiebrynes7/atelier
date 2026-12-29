use std::fs;

use serde_json::json;

use crate::support::{Sandbox, stdout_of};

#[test]
fn a_new_ticket_starts_its_history_when_it_was_created() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.json(&["ticket", "add", "New"]);
    let id = ticket["id"].as_str().unwrap();
    let created_at = ticket["created_at"].as_str().unwrap();

    assert_eq!(
        sandbox.json(&["ticket", "history", id]),
        json!({
            "events": [{ "time": created_at, "kind": "created", "recorded": true }],
            "unreadable": [],
            "unreachable": [],
        })
    );
    assert_eq!(
        sandbox.succeed(&["ticket", "history", id]),
        format!("{created_at}  created\n")
    );
}

#[test]
fn an_archived_ticket_is_found_by_id_but_not_listed() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Old");
    fs::create_dir_all(sandbox.path("archive/inbox")).unwrap();
    let folder = ticket.path.strip_suffix("/ticket.md").unwrap();
    sandbox.git(&["mv", folder, "archive/inbox/"]);
    sandbox.git(&["commit", "--quiet", "-m", "archive it"]);

    let history = sandbox.json(&["ticket", "history", &ticket.id]);
    assert_eq!(history["events"][0]["kind"], "created");
    assert_eq!(sandbox.json(&["ticket", "list"])["tickets"], json!([]));
}

#[test]
fn a_ticket_from_before_histories_has_an_empty_one() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Older");
    sandbox.git(&["rm", "--quiet", &ticket.history_path()]);
    sandbox.git(&["commit", "--quiet", "-m", "as it used to be"]);

    let history = sandbox.json(&["ticket", "history", &ticket.id]);
    assert_eq!(
        history,
        json!({ "events": [], "unreadable": [], "unreachable": [] })
    );
    sandbox.succeed(&["ticket", "edit", &ticket.id, "--priority", "low"]);
}

#[test]
fn events_that_cannot_be_read_or_are_unknown_do_not_hide_the_others() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Mixed");
    let path = ticket.history_path();
    let newer = r#"{"time":"2020-01-01T00:00:00Z","kind":"teleported","to":"moon"}"#;
    sandbox.write(&path, &format!("{}oops\n{newer}\n", sandbox.read(&path)));

    let output = sandbox
        .atelier(&["ticket", "history", &ticket.id, "--json"])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(errors.contains(&format!("{path}: line 2")), "{errors}");
    let history: serde_json::Value = serde_json::from_str(&stdout_of(output)).unwrap();
    assert_eq!(history["events"][0]["kind"], "teleported");
    assert_eq!(history["events"][0]["to"], "moon");
    assert_eq!(history["events"][1]["kind"], "created");
    assert_eq!(history["unreadable"][0]["line"], 2);

    let text = sandbox.succeed(&["ticket", "history", &ticket.id]);
    assert!(text.contains("teleported"), "{text}");
}
