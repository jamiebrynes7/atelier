use crate::support::Sandbox;

#[test]
fn only_the_named_edits_are_committed() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Described");
    let other = sandbox.add("Also edited");
    let workstream = sandbox.add_workstream("Goal");
    let spec = format!("{}/specs/2026-12-28-design.md", workstream.folder());
    for path in [&ticket.path, &other.path, &workstream.path] {
        sandbox.write(path, &(sandbox.read(path) + "More text.\n"));
    }
    sandbox.write(&spec, "# Design\n");
    let commits = sandbox.commits();

    let output = sandbox.succeed(&["commit", &ticket.path, &workstream.path, &spec]);

    assert_eq!(output.lines().count(), 3, "{output}");
    assert_eq!(sandbox.commits(), commits + 1);
    let mut expected = [ticket.path.clone(), workstream.path, spec];
    expected.sort();
    assert_eq!(sandbox.files_in_last_commit(), expected);
    let status = sandbox.git(&["status", "--porcelain"]);
    assert_eq!(status, format!(" M {}\n", other.path));

    let output = sandbox.succeed(&["commit", &ticket.path]);
    assert_eq!(output, "no edits to commit\n");
}

#[test]
fn a_field_changed_by_hand_is_refused_by_name() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Fields");
    let workstream = sandbox.add_workstream("Fields too");
    let commits = sandbox.commits();
    for (path, from, to, field) in [
        (&ticket.path, "status: draft", "status: ready", "status"),
        (&ticket.path, "next: 1", "next: 2", "criteria"),
        (&workstream.path, "status: open", "status: done", "status"),
    ] {
        let content = sandbox.read(path);
        assert!(content.contains(from), "{content}");
        sandbox.write(path, &(content.replace(from, to) + "Text.\n"));
        let error = sandbox.fail(&["commit", path]);
        assert!(error.contains(&format!("`{field}`")), "{error}");
        assert!(error.contains(path), "{error}");
        sandbox.write(path, &content);
    }
    assert_eq!(sandbox.commits(), commits);
}

#[test]
fn files_that_are_not_text_of_the_studio_are_refused() {
    let sandbox = Sandbox::studio();
    let ticket = sandbox.add("Real");
    let by_hand = "inbox/t-hand-made/ticket.md";
    sandbox.write(by_hand, &sandbox.read(&ticket.path));
    sandbox.write("README.md", "notes\n");
    for (path, reason) in [
        (by_hand, "was not created by atelier"),
        ("README.md", "is not the text of"),
        (&ticket.history_path(), "is not the text of"),
        ("/etc/hosts", "is not the text of"),
        ("inbox/none.md", "inbox/none.md"),
    ] {
        let error = sandbox.fail(&["commit", path]);
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn the_archive_holds_no_settings() {
    let sandbox = Sandbox::studio();
    for path in [
        "archive/atelier.toml",
        "archive/hosts/local/config.toml",
        "archive/repositories/site/config.toml",
        "archive/repositories/site/brief.md",
    ] {
        sandbox.write(path, "");
        let error = sandbox.fail(&["commit", path]);
        assert!(error.contains("nor a file of settings"), "{error}");
    }
}

#[test]
fn edits_to_an_archived_workstream_are_committed() {
    let sandbox = Sandbox::studio();
    let workstream = sandbox.add_workstream("Goal");
    let ticket = sandbox.add("Dropped");
    sandbox.succeed(&["ticket", "move", &ticket.id, &workstream.id]);
    let spec = format!("{}/specs/design.md", workstream.folder());
    sandbox.write(&spec, "# Design\n");
    sandbox.succeed(&["commit", &spec]);
    sandbox.succeed(&["ticket", "scrap", &ticket.id]);
    sandbox.succeed(&["workstream", "done", &workstream.id]);

    let ticket = sandbox.show(&ticket.id)["path"]
        .as_str()
        .unwrap()
        .to_owned();
    let workstream = format!("archive/{}", workstream.path);
    let spec = format!("archive/{spec}");
    for path in [&ticket, &workstream, &spec] {
        assert!(path.starts_with("archive/workstreams/"), "{path}");
        sandbox.write(path, &(sandbox.read(path) + "More text.\n"));
        sandbox.succeed(&["commit", path]);
        assert_eq!(sandbox.files_in_last_commit(), [path.as_str()]);
    }
}

#[test]
fn a_refused_commit_keeps_the_edits_uncommitted() {
    let sandbox = Sandbox::studio();
    let workstream = sandbox.add_workstream("Specs");
    let spec = format!("{}/specs/new.md", workstream.folder());
    sandbox.write(&spec, "# New\n");
    sandbox.refuse_commits();
    let error = sandbox.fail(&["commit", &spec]);
    assert!(error.contains("refused by the hook"), "{error}");
    assert_eq!(sandbox.read(&spec), "# New\n");
    let status = sandbox.git(&["status", "--porcelain", "--untracked-files=all"]);
    assert_eq!(status, format!("?? {spec}\n"));
}
