use std::fs;

use crate::support::Sandbox;

#[test]
fn init_in_an_empty_directory_creates_a_repository_with_the_layout() {
    let sandbox = Sandbox::empty();
    sandbox.succeed(&["studio", "init"]);

    assert_eq!(sandbox.commits(), 1);
    assert_eq!(sandbox.git(&["status", "--porcelain"]), "");
    for path in ["atelier.toml", "inbox", "workstreams", "archive"] {
        assert!(sandbox.path(path).exists(), "{path}");
    }
    assert!(!sandbox.path(".atelier").exists());
}

#[test]
fn init_takes_a_directory_that_does_not_exist_yet() {
    let sandbox = Sandbox::empty();
    sandbox.succeed(&["studio", "init", "new/studio"]);
    assert!(sandbox.path("new/studio/atelier.toml").exists());
}

#[test]
fn init_in_an_existing_repository_leaves_other_work_alone() {
    let sandbox = Sandbox::empty();
    sandbox.git(&["init", "--quiet"]);
    sandbox.write("notes.md", "first\n");
    sandbox.git(&["add", "."]);
    sandbox.git(&["commit", "--quiet", "-m", "notes"]);
    let earlier = sandbox.git(&["rev-parse", "HEAD"]);
    sandbox.write("notes.md", "second\n");
    sandbox.write("staged.md", "staged\n");
    sandbox.git(&["add", "staged.md"]);
    sandbox.write("untracked.md", "untracked\n");
    let status = sandbox.git(&["status", "--porcelain"]);

    sandbox.succeed(&["studio", "init"]);

    assert_eq!(sandbox.commits(), 2);
    assert_eq!(sandbox.git(&["rev-parse", "HEAD^"]), earlier);
    assert_eq!(sandbox.git(&["status", "--porcelain"]), status);
    assert_eq!(sandbox.read("notes.md"), "second\n");
    assert!(
        sandbox
            .files_in_last_commit()
            .iter()
            .all(|file| !file.ends_with(".md"))
    );
}

#[test]
fn init_with_staged_work_and_no_commits_leaves_it_staged() {
    let sandbox = Sandbox::empty();
    sandbox.git(&["init", "--quiet"]);
    sandbox.write("staged.md", "staged\n");
    sandbox.git(&["add", "staged.md"]);

    sandbox.succeed(&["studio", "init"]);

    assert_eq!(sandbox.git(&["status", "--porcelain"]), "A  staged.md\n");
}

#[test]
fn init_again_changes_nothing_and_says_so() {
    let sandbox = Sandbox::studio();
    let commits = sandbox.commits();
    let output = sandbox.succeed(&["studio", "init"]);
    assert!(output.contains("already a studio"), "{output}");
    assert_eq!(sandbox.commits(), commits);
}

#[test]
fn init_below_the_top_of_a_repository_is_refused() {
    let sandbox = Sandbox::empty();
    sandbox.git(&["init", "--quiet"]);
    let error = sandbox.fail(&["studio", "init", "below"]);
    assert!(error.contains("must be at its top"), "{error}");
}

#[test]
fn a_refused_init_can_be_repeated() {
    let sandbox = Sandbox::empty();
    sandbox.git(&["init", "--quiet"]);
    sandbox.refuse_commits();
    let error = sandbox.fail(&["studio", "init"]);
    assert!(error.contains("refused by the hook"), "{error}");
    assert_eq!(sandbox.git(&["status", "--porcelain"]), "");
    assert!(!sandbox.path("atelier.toml").exists());

    fs::remove_file(sandbox.path(".git/hooks/pre-commit")).unwrap();
    sandbox.succeed(&["studio", "init"]);
    assert_eq!(sandbox.commits(), 1);
}

#[test]
fn the_studio_is_found_from_a_flag_the_environment_or_a_parent_directory() {
    let sandbox = Sandbox::studio();
    let id = sandbox.add("Findable").id;
    sandbox.add_repository("site");
    fs::create_dir_all(sandbox.path("inbox/deeper")).unwrap();
    let elsewhere = Sandbox::empty();
    let root = sandbox.path("");
    let root = root.to_str().unwrap();

    let [below, beside_settings] = ["inbox/deeper", "repositories/site"].map(|directory| {
        sandbox
            .atelier(&["ticket", "list"])
            .current_dir(sandbox.path(directory))
            .output()
            .unwrap()
    });
    let environment = elsewhere
        .atelier(&["ticket", "list"])
        .env("ATELIER_STUDIO", root)
        .output()
        .unwrap();
    let flag = elsewhere
        .atelier(&["ticket", "list", "--studio", root])
        .env("ATELIER_STUDIO", "/nowhere")
        .output()
        .unwrap();
    for output in [below, beside_settings, environment, flag] {
        assert!(
            String::from_utf8_lossy(&output.stdout).contains(&id),
            "{output:?}"
        );
    }

    let error = elsewhere.fail(&["ticket", "list"]);
    assert!(error.contains("--studio or ATELIER_STUDIO"), "{error}");
    let error = elsewhere.fail(&["ticket", "list", "--studio", "."]);
    assert!(error.contains("atelier studio init"), "{error}");
}
