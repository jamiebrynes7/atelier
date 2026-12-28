use std::fs;
use std::os::unix::fs::symlink;

use serde_json::json;

use crate::support::{HOST, Sandbox, checkout_address};

const SITE: &str = "repositories/site/config.toml";
const STUDIO: &str = "atelier.toml";

#[test]
fn adding_a_checkout_records_its_project() {
    let sandbox = Sandbox::studio();
    let checkout = sandbox.checkout("site");
    let added = sandbox.json(&["repository", "add", checkout.path()]);

    let expected = json!({
        "name": "site",
        "remote": checkout_address("site"),
        "path": sandbox.place("site"),
        "base_branch": "main",
        "merge_policy": "ask",
        "worker": {"provider": null, "model": null, "permission_mode": null},
        "reviews": [],
        "folder": "repositories/site",
    });
    assert_eq!(added, expected);
    assert_eq!(sandbox.json(&["repository", "show", "site"]), expected);
    assert_eq!(
        sandbox.files_in_last_commit(),
        ["repositories/site/brief.md", SITE]
    );
    assert!(sandbox.is_clean());
    let listing = sandbox.json(&["repository", "list"]);
    assert_eq!(listing["repositories"][0]["name"], "site");
}

#[test]
fn the_name_branch_and_policy_can_be_chosen() {
    let sandbox = Sandbox::studio();
    let checkout = sandbox.checkout("site");
    checkout.git(&["remote", "set-head", "origin", "--delete"]);
    let error = sandbox.fail(&["repository", "add", checkout.path()]);
    assert!(error.contains("--base"), "{error}");

    let added = sandbox.json(&[
        "repository",
        "add",
        checkout.path(),
        "--name",
        "home",
        "--base",
        "release/1",
        "--merge",
        "auto",
    ]);
    assert_eq!(added["name"], "home");
    assert_eq!(added["base_branch"], "release/1");
    assert_eq!(added["merge_policy"], "auto");
}

#[test]
fn a_checkout_without_a_github_remote_is_refused() {
    let sandbox = Sandbox::studio();
    let commits = sandbox.commits();
    let checkout = sandbox.checkout("site");
    checkout.git(&["remote", "set-url", "origin", "git@gitlab.com:me/site.git"]);
    let error = sandbox.fail(&["repository", "add", checkout.path()]);
    assert!(error.contains("not a GitHub repository"), "{error}");
    checkout.git(&["remote", "remove", "origin"]);
    let error = sandbox.fail(&["repository", "add", checkout.path()]);
    for part in ["no remote named `origin`", "create a private", "push"] {
        assert!(error.contains(part), "{error}");
    }
    assert_eq!(sandbox.commits(), commits);
    assert!(sandbox.is_clean());
}

#[test]
fn the_settings_of_a_repository_hold_no_path() {
    let sandbox = Sandbox::studio();
    sandbox.add_repository("site");
    let site = sandbox.read(SITE);
    assert!(!site.contains("path"), "{site}");
    sandbox.write(SITE, &format!("path = \"/code/site\"\n{site}"));
    let error = sandbox.fail(&["repository", "show", "site"]);
    assert!(
        error.contains(SITE) && error.contains("unknown field `path`"),
        "{error}"
    );
}

#[test]
fn a_checkout_elsewhere_is_refused_with_the_right_place() {
    let sandbox = Sandbox::studio();
    let commits = sandbox.commits();
    let mut checkout = sandbox.checkout("site");
    let place = sandbox.place("site");
    let place = place.to_str().unwrap();
    checkout.move_to(&sandbox.place("elsewhere"));
    let args = ["repository", "add", checkout.path(), "--name", "elsewhere"];
    let error = sandbox.fail(&args);
    assert!(
        error.contains(checkout.path()) && error.contains(&format!("belongs at {place}\n")),
        "{error}"
    );
    assert_eq!(sandbox.commits(), commits);

    symlink(checkout.path(), place).unwrap();
    let added = sandbox.json(&args);
    assert_eq!(added["path"], place);
    sandbox.succeed(&["repository", "refresh"]);
}

#[test]
fn an_absolute_root_may_be_a_link() {
    let sandbox = Sandbox::studio();
    let checkout = sandbox.checkout("site");
    let root = sandbox.place("site");
    let root = root.ancestors().nth(3).unwrap();
    let link = root.with_file_name("link");
    symlink(root, &link).unwrap();
    sandbox.write(HOST, &format!("checkout_root = {link:?}\n"));
    let added = sandbox.json(&["repository", "add", checkout.path()]);
    let place = link.join("github.com/me/site");
    assert_eq!(added["path"], place.to_str().unwrap());
}

#[test]
fn without_a_root_only_commands_that_need_one_refuse() {
    let sandbox = Sandbox::studio();
    let site = sandbox.add_repository("site");
    let place = sandbox.place("site");
    let place = place.to_str().unwrap();
    let show = ["repository", "show", "site"];
    let list = ["repository", "list"];
    for args in [&show[..], &list] {
        let text = sandbox.succeed(args);
        assert!(text.contains(place), "{text}");
    }
    assert_eq!(sandbox.json(&list)["repositories"][0]["path"], place);

    fs::remove_file(sandbox.path(HOST)).unwrap();
    for args in [
        &["repository", "add", site.path()][..],
        &["repository", "refresh"],
    ] {
        let error = sandbox.fail(args);
        assert!(
            error.contains(HOST) && error.contains("`checkout_root`"),
            "{error}"
        );
    }
    for args in [&show[..], &list] {
        let text = sandbox.succeed(args);
        assert!(text.contains("site") && !text.contains(place), "{text}");
    }
    assert_eq!(sandbox.json(&show)["path"], json!(null));
    assert_eq!(sandbox.json(&list)["repositories"][0]["path"], json!(null));
}

#[test]
fn an_invalid_root_is_refused_by_file_and_line() {
    let sandbox = Sandbox::studio();
    sandbox.add_repository("site");
    sandbox.write(HOST, "worker_cap = 1\ncheckout_root = \"code\"\n");
    for args in [
        &["commit", HOST][..],
        &["repository", "show", "site"],
        &["repository", "list"],
        &["repository", "refresh"],
    ] {
        let error = sandbox.fail(args);
        for part in [HOST, "line 2, `checkout_root", "absolute path"] {
            assert!(error.contains(part), "{error}");
        }
    }
}

#[test]
fn a_refresh_names_the_place_of_a_missing_checkout_and_goes_on() {
    let sandbox = Sandbox::studio();
    let mut gone = sandbox.add_repository("gone");
    let mut nested = sandbox.add_repository("nested");
    let site = sandbox.add_repository("site");
    let pushed = site.push_from_elsewhere();
    gone.move_to(&sandbox.place("gone-elsewhere"));
    nested.move_to(&sandbox.place("nested-elsewhere"));
    let around = sandbox.place("nested");
    fs::create_dir_all(&around).unwrap();
    let mut init = sandbox.command("git");
    init.args(["init", "--quiet"]).arg(around.parent().unwrap());
    assert!(init.status().unwrap().success());

    let mut refresh = sandbox.atelier(&["repository", "refresh", "--json"]);
    let output = refresh.output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    for (index, (name, reason)) in [
        ("gone", "does not exist"),
        ("nested", "not a checkout itself"),
    ]
    .into_iter()
    .enumerate()
    {
        let found = report["repositories"][index]["reason"].as_str().unwrap();
        let place = sandbox.place(name);
        assert!(
            found.contains(place.to_str().unwrap()) && found.contains(reason),
            "{found}"
        );
    }
    assert_eq!(site.head(), pushed);
}

#[test]
fn a_project_is_registered_once() {
    let sandbox = Sandbox::studio();
    let site = sandbox.add_repository("site");
    let other = sandbox.checkout("other");
    for args in [
        ["repository", "add", site.path(), "--name", "again"],
        ["repository", "add", other.path(), "--name", "site"],
    ] {
        let error = sandbox.fail(&args);
        assert!(error.contains("already registered, as site"), "{error}");
    }
}

#[test]
fn refreshing_fast_forwards_clean_checkouts() {
    let sandbox = Sandbox::studio();
    let behind = sandbox.add_repository("behind");
    let current = sandbox.add_repository("current");
    let pushed = behind.push_from_elsewhere();
    let before = current.state();

    let report = sandbox.json(&["repository", "refresh"]);

    assert_eq!(
        report["repositories"],
        json!([
            {"name": "behind", "outcome": "updated", "reason": null},
            {"name": "current", "outcome": "current", "reason": null},
        ])
    );
    assert_eq!(behind.head(), pushed);
    assert_eq!(behind.git(&["status", "--porcelain"]), "");
    assert_eq!(current.state(), before);
}

#[test]
fn a_checkout_with_other_work_is_left_alone() {
    let sandbox = Sandbox::studio();
    let edited = sandbox.add_repository("edited");
    let untracked = sandbox.add_repository("untracked");
    let branched = sandbox.add_repository("branched");
    let detached = sandbox.add_repository("detached");
    let diverged = sandbox.add_repository("diverged");
    let moved = sandbox.add_repository("moved");
    let clean = sandbox.add_repository("clean");
    let checkouts = [&edited, &untracked, &branched, &detached, &diverged, &moved];
    for checkout in checkouts {
        checkout.push_from_elsewhere();
    }
    let pushed = clean.push_from_elsewhere();
    edited.write("README.md", "edited\n");
    untracked.write("notes.md", "notes\n");
    branched.git(&["switch", "--quiet", "-c", "feature"]);
    detached.git(&["checkout", "--quiet", "--detach"]);
    diverged.commit("own.md", "own\n");
    moved.git(&["remote", "set-url", "origin", &checkout_address("clean")]);
    let before = checkouts.map(|checkout| checkout.state());

    let args = ["repository", "refresh", "--json"];
    let output = sandbox.atelier(&args).output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let refreshes = report["repositories"].as_array().unwrap();
    assert_eq!(refreshes.len(), 7);
    for (name, reason) in [
        ("edited", "uncommitted changes"),
        ("untracked", "uncommitted changes"),
        ("branched", "on feature, not main"),
        ("detached", "on no branch, not main"),
        ("diverged", "not on origin/main"),
        ("moved", "another project"),
    ] {
        let refresh = refreshes.iter().find(|one| one["name"] == name).unwrap();
        assert_eq!(refresh["outcome"], "refused");
        let found = refresh["reason"].as_str().unwrap();
        assert!(found.contains(reason), "{name}: {found}");
        let mut refresh = sandbox.atelier(&["repository", "refresh", name]);
        let text = refresh.output().unwrap();
        assert_eq!(text.status.code(), Some(1));
        let text = String::from_utf8(text.stdout).unwrap();
        assert!(text.contains(name) && text.contains(reason), "{text}");
    }
    assert_eq!(checkouts.map(|checkout| checkout.state()), before);
    assert_eq!(clean.head(), pushed);
}

#[test]
fn a_repository_overrides_the_studio_worker() {
    let sandbox = Sandbox::studio();
    sandbox.add_repository("site");
    let defaults = "[worker]\nprovider = \"claude\"\nmodel = \"large\"\n";
    sandbox.write(STUDIO, defaults);
    let overrides = "\n[worker]\nmodel = \"small\"\npermission_mode = \"plan\"\n";
    sandbox.write(SITE, &(sandbox.read(SITE) + overrides));
    sandbox.succeed(&["commit", STUDIO, SITE]);
    assert!(sandbox.is_clean());

    let shown = sandbox.json(&["repository", "show", "site"]);
    assert_eq!(
        shown["worker"],
        json!({"provider": "claude", "model": "small", "permission_mode": "plan"})
    );
    let text = sandbox.succeed(&["repository", "show", "site"]);
    for value in ["claude", "small", "plan"] {
        assert!(text.contains(value), "{text}");
    }
}

#[test]
fn the_reviews_of_a_repository_replace_those_of_the_studio() {
    let sandbox = Sandbox::studio();
    sandbox.add_repository("site");
    let site = sandbox.read(SITE);
    sandbox.write(STUDIO, "[[reviews]]\nskill = \"nitpick\"\n");
    for (own, expected, text) in [
        ("", json!([{"skill": "nitpick"}]), "nitpick"),
        ("reviews = []\n", json!([]), "none"),
        (
            "reviews = [{ skill = \"a11y\" }, { skill = \"naming\" }]\n",
            json!([{"skill": "a11y"}, {"skill": "naming"}]),
            "a11y, naming",
        ),
    ] {
        sandbox.write(SITE, &format!("{own}{site}"));
        sandbox.succeed(&["commit", STUDIO, SITE]);
        let shown = sandbox.json(&["repository", "show", "site"]);
        assert_eq!(shown["reviews"], expected);
        let shown = sandbox.succeed(&["repository", "show", "site"]);
        let line = format!("reviews:         {text}\n");
        assert!(shown.contains(&line), "{shown}");
    }
}

#[test]
fn an_invalid_setting_is_refused_by_file_and_name() {
    let sandbox = Sandbox::studio();
    sandbox.add_repository("site");
    let commits = sandbox.commits();
    let studio = sandbox.read(STUDIO);
    let site = sandbox.read(SITE);
    for (path, content, setting) in [
        (STUDIO, "[worker]\nmodle = \"large\"\n".to_owned(), "modle"),
        (STUDIO, "[worker]\nmodel = 3\n".to_owned(), "model"),
        (
            STUDIO,
            "[[reviews]]\nskill = \"\"\n".to_owned(),
            "line 2, `skill",
        ),
        (SITE, format!("{site}\n[[reviews]]\ndepth = 3\n"), "`depth"),
        (SITE, format!("colour = \"red\"\n{site}"), "colour"),
        (SITE, site.replace("\"ask\"", "\"watch\""), "merge_policy"),
    ] {
        sandbox.write(path, &content);
        for args in [&["commit", path][..], &["repository", "show", "site"]] {
            let error = sandbox.fail(args);
            assert!(error.contains(path) && error.contains(setting), "{error}");
        }
        sandbox.write(STUDIO, &studio);
        sandbox.write(SITE, &site);
    }
    assert_eq!(sandbox.commits(), commits);
}

#[test]
fn unreadable_settings_make_a_refresh_incomplete() {
    let sandbox = Sandbox::studio();
    let site = sandbox.add_repository("site");
    let pushed = site.push_from_elsewhere();
    sandbox.add_repository("broken");
    let broken = "repositories/broken/config.toml";
    sandbox.write(broken, "colour = \"red\"\n");
    let error = sandbox.fail(&["repository", "refresh"]);
    assert!(error.contains(broken), "{error}");
    assert_eq!(site.head(), pushed);
}

#[test]
fn a_brief_is_edited_as_a_file() {
    let sandbox = Sandbox::studio();
    sandbox.add_repository("site");
    let brief = "repositories/site/brief.md";
    sandbox.write(brief, "Run the tests.\n");
    sandbox.succeed(&["commit", brief]);
    assert_eq!(sandbox.files_in_last_commit(), [brief]);
    let by_hand = "repositories/hand/config.toml";
    sandbox.write(by_hand, &sandbox.read(SITE));
    let error = sandbox.fail(&["commit", by_hand]);
    assert!(error.contains("was not created by atelier"), "{error}");
}

#[test]
fn a_ticket_names_only_registered_repositories() {
    let sandbox = Sandbox::studio();
    let id = sandbox.add("Existing").id;
    let commits = sandbox.commits();
    for args in [
        ["ticket", "add", "New", "--repo", "site"],
        ["ticket", "edit", &id, "--add-repo", "site"],
    ] {
        let error = sandbox.fail(&args);
        assert!(
            error.contains("no repository is registered as site"),
            "{error}"
        );
    }
    assert_eq!(sandbox.commits(), commits);
    sandbox.add_repository("site");
    sandbox.succeed(&["ticket", "edit", &id, "--add-repo", "site"]);
    assert_eq!(sandbox.show(&id)["repositories"], json!(["site"]));
}
