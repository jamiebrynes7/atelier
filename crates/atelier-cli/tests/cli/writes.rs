use std::collections::BTreeSet;
use std::process::Stdio;

use crate::support::{Sandbox, stdout_of};

const WRITERS: usize = 10;

#[test]
fn a_write_commits_only_its_own_file() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("First");
    sandbox.write("modified.md", "one\n");
    sandbox.git(&["add", "modified.md"]);
    sandbox.git(&["commit", "--quiet", "-m", "notes"]);
    sandbox.write("modified.md", "two\n");
    sandbox.write("staged.md", "staged\n");
    sandbox.git(&["add", "staged.md"]);
    sandbox.write("untracked.md", "untracked\n");
    let status = sandbox.git(&["status", "--porcelain"]);
    let commits = sandbox.commits();

    let second = sandbox.add("Second");
    assert_eq!(
        sandbox.files_in_last_commit(),
        [second.history_path(), second.path]
    );
    sandbox.succeed(&["ticket", "edit", &ticket.id, "--priority", "low"]);
    assert_eq!(sandbox.files_in_last_commit(), [ticket.path]);

    assert_eq!(sandbox.commits(), commits + 2);
    assert_eq!(sandbox.git(&["status", "--porcelain"]), status);
}

#[test]
fn processes_adding_at_once_all_succeed_with_their_own_id_and_commit() {
    let sandbox = Sandbox::studio();
    let before = sandbox.commits();
    let writers: Vec<_> = (0..WRITERS)
        .map(|_| {
            sandbox
                .atelier(&["ticket", "add", "Same title", "--json"])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let ids: BTreeSet<_> = writers
        .into_iter()
        .map(|writer| {
            let output = stdout_of(writer.wait_with_output().unwrap());
            let ticket: serde_json::Value = serde_json::from_str(&output).unwrap();
            ticket["id"].as_str().unwrap().to_owned()
        })
        .collect();

    assert_eq!(ids.len(), WRITERS);
    assert_eq!(sandbox.commits(), before + WRITERS);
    assert_eq!(sandbox.git(&["status", "--porcelain"]), "");
}

#[test]
fn processes_editing_one_ticket_at_once_lose_no_change() {
    let sandbox = Sandbox::studio();
    let id = sandbox.add("Contended").id;
    let labels: Vec<_> = (0..WRITERS).map(|n| format!("label-{n}")).collect();
    let writers: Vec<_> = labels
        .iter()
        .map(|label| {
            sandbox
                .atelier(&["ticket", "edit", &id, "--add-label", label])
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut writer in writers {
        assert!(writer.wait().unwrap().success());
    }
    assert_eq!(
        sandbox.json(&["ticket", "show", &id])["labels"],
        serde_json::json!(labels)
    );
}

#[test]
fn a_refused_commit_leaves_nothing_behind() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Existing");
    let content = sandbox.read(&ticket.path);
    sandbox.refuse_commits();

    for args in [
        &["ticket", "add", "New"][..],
        &["ticket", "edit", &ticket.id, "--priority", "low"],
    ] {
        let error = sandbox.fail(args);
        assert!(error.contains("refused by the hook"), "{error}");
        assert_eq!(sandbox.git(&["status", "--porcelain"]), "");
    }
    assert_eq!(sandbox.read(&ticket.path), content);
    let listing = sandbox.json(&["ticket", "list"]);
    assert_eq!(listing["tickets"].as_array().unwrap().len(), 1);
}

#[test]
fn an_edit_does_not_sweep_in_uncommitted_changes_to_the_file() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Edited by hand");
    let content = sandbox.read(&ticket.path) + "A note.\n";
    sandbox.write(&ticket.path, &content);
    let commits = sandbox.commits();

    let error = sandbox.fail(&["ticket", "edit", &ticket.id, "--priority", "low"]);

    assert!(error.contains("uncommitted changes"), "{error}");
    assert_eq!(sandbox.read(&ticket.path), content);
    assert_eq!(sandbox.commits(), commits);
}
