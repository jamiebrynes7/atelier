use std::fs;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, Dispatcher, sandbox};
use crate::github::HEAD;
use crate::support::Sandbox;
use crate::worker::{PR, Worker, change, probe};

const CONFIG: &str = "kinds/rollout/config.toml";
const READY: &str = "kinds/rollout/ready.md";
const WORK: &str = "kinds/rollout/work.md";
const BUG_WORK: &str = "kinds/bug/work.md";
const CHANGES: &str = "description = \"A flag goes out in steps\"\ndelivers = \"pull-request\"\n";
const ANSWERS: &str = "description = \"A flag goes out in steps\"\ndelivers = \"answer\"\n";
const OTHER_KIND: &str = "atelier ticket edit <ticket> --kind <name>";

fn section(text: &str) -> String {
    format!("\n## This kind of work: rollout\n\n{text}\n\n## How to work\n")
}

fn kind_named(listing: &Value, name: &str) -> Option<Value> {
    let kinds = listing["kinds"].as_array().unwrap();
    kinds.iter().find(|kind| kind["name"] == name).cloned()
}

fn refused(sandbox: &Sandbox, file: &str) -> String {
    let commits = sandbox.commits();
    let error = sandbox.fail(&["commit", file]);
    assert_eq!(sandbox.commits(), commits);
    error
}

impl Dispatcher<'_> {
    fn cannot_go_on(&self, run: &str) -> [String; 2] {
        let commits = self.sandbox.commits();
        let errors = [
            self.sandbox.fail(&["ticket", "ready", &self.ticket]),
            self.sandbox.fail_as(ALICE, &self.continuing(run, "gone")),
        ];
        assert_eq!(self.sandbox.commits(), commits);
        errors
    }

    fn lands(&self, worker: &Worker<'_>) {
        worker.reports(1, &change("completed"));
        worker.collect();
        self.sandbox.github.open(PR, HEAD);
        let accept = ["ticket", "accept", &self.ticket, "--checked", HEAD];
        self.sandbox.succeed_as(ALICE, &accept);
        let merge = ["ticket", "merge", &self.ticket, "--approved"];
        self.sandbox.succeed_as(ALICE, &merge);
        assert_eq!(self.status(), "ready");
    }

    fn is_answered(&self, worker: &Worker<'_>) {
        worker.reports(1, &probe("answered"));
        worker.collect();
        self.sandbox.paseo.end_turn(&worker.agent);
        self.sandbox.write("found.md", "By age.\n");
        let accept = ["ticket", "accept", &self.ticket, "--outcome", "found.md"];
        self.sandbox.succeed_as(ALICE, &accept);
        assert_eq!(self.status(), "done");
    }
}

#[test]
fn a_kind_of_the_studio_that_delivers_a_change_works_to_the_merge() {
    let sandbox = sandbox();
    sandbox.write(CONFIG, CHANGES);
    sandbox.write(READY, "{{ the flag }} has an owner.\n");
    sandbox.write(WORK, "Roll {{ ticket }} out, {{ review_level }}.\n");
    sandbox.succeed(&["commit", CONFIG, READY, WORK]);
    assert_eq!(sandbox.files_in_last_commit(), [CONFIG, READY, WORK]);

    let added = sandbox.json(&["ticket", "add", "Flag", "--kind", "rollout"]);
    assert_eq!(added["kind"], "rollout");
    assert_eq!(
        sandbox.listed(&["--kind", "rollout"]),
        [added["id"].as_str().unwrap()]
    );

    let dispatcher = Dispatcher::ready(&sandbox).another_of("rollout");
    let first = Worker::start(&dispatcher);
    sandbox.paseo.end_turn(&first.agent);
    let second = first.continued("gone", &[]);
    let expected = section(&format!("Roll {} out, full.", dispatcher.ticket));
    for number in ["01", "02"] {
        let brief = dispatcher.brief(number);
        assert!(brief.contains(&expected), "{brief}");
        assert!(!brief.contains("has an owner"), "{brief}");
        assert_eq!(dispatcher.recorded(number)["ticket_kind"], "rollout");
        assert_eq!(dispatcher.recorded(number)["kind"], "change");
    }
    dispatcher.lands(&second);
}

#[test]
fn a_kind_of_the_studio_that_delivers_an_answer_works_to_the_outcome() {
    let sandbox = sandbox();
    sandbox.write(CONFIG, ANSWERS);
    sandbox.write(WORK, "Ask who uses {{ repository }}.\n");
    let dispatcher = Dispatcher::ready(&sandbox).another_of("rollout");
    assert_eq!(sandbox.show(&dispatcher.ticket)["review"], Value::Null);
    let worker = Worker::start(&dispatcher);
    let brief = dispatcher.brief("01");
    assert!(brief.contains(&section("Ask who uses site.")), "{brief}");
    assert_eq!(dispatcher.recorded("01")["kind"], "probe");
    dispatcher.is_answered(&worker);
}

#[test]
fn a_probe_can_get_a_work_text() {
    let sandbox = sandbox();
    sandbox.write("kinds/probe/work.md", "Read the logs.\n");
    sandbox.succeed(&["commit", "kinds/probe/work.md"]);
    let dispatcher = Dispatcher::ready_probe(&sandbox);
    dispatcher.start(&[]);
    let brief = dispatcher.brief("01");
    let expected = "\n## This kind of work: probe\n\nRead the logs.\n\n## How to work\n";
    assert!(brief.contains(expected), "{brief}");
}

#[test]
fn a_folder_named_like_a_built_in_kind_replaces_only_the_files_it_has() {
    let sandbox = Sandbox::studio();
    let show = || sandbox.json(&["kind", "show", "bug"]);
    let mut expected = show();
    assert_eq!(expected["origin"], "built-in");
    assert_eq!(expected["files"], json!([]));
    expected["origin"] = json!("overridden");
    for (file, content, key, value) in [
        (BUG_WORK, "Guess.\n", "work", "Guess.\n"),
        ("kinds/bug/ready.md", "Nothing.\n", "ready", "Nothing.\n"),
        (
            "kinds/bug/config.toml",
            "description = \"It broke\"\n",
            "description",
            "It broke",
        ),
    ] {
        sandbox.write(file, content);
        let mut replaced = expected.clone();
        replaced[key] = json!(value);
        replaced["files"] = json!([file]);
        assert_eq!(show(), replaced);
        let text = sandbox.succeed(&["kind", "show", "bug"]);
        for part in ["overridden", file, value.trim_end()] {
            assert!(text.contains(part), "{part}: {text}");
        }
        sandbox.succeed(&["commit", file]);
        fs::remove_file(sandbox.path(file)).unwrap();
    }
}

#[test]
fn the_list_says_where_each_kind_comes_from_and_names_the_broken_ones() {
    let sandbox = Sandbox::studio();
    sandbox.write("kinds/rollout/config.toml", CHANGES);
    sandbox.write("kinds/audit/config.toml", ANSWERS);
    sandbox.write("kinds/chore/ready.md", "Say when.\n");
    sandbox.write(BUG_WORK, "{{ rum }}\n");
    sandbox.write("kinds/Bad/ready.md", "a\n");
    sandbox.write("kinds/notes/README.md", "Not a kind.\n");
    sandbox.write("kinds/README.md", "Not a kind.\n");
    fs::create_dir_all(sandbox.path("kinds/idea")).unwrap();

    let listing = sandbox.json(&["kind", "list"]);
    let expected = [
        ("feature", "built-in"),
        ("refactor", "built-in"),
        ("chore", "overridden"),
        ("probe", "built-in"),
        ("idea", "built-in"),
        ("audit", "studio"),
        ("rollout", "studio"),
    ];
    let kinds = listing["kinds"].as_array().unwrap().iter();
    let found: Vec<_> = kinds
        .map(|kind| ["name", "origin"].map(|key| kind[key].as_str().unwrap()))
        .collect();
    assert_eq!(found, expected.map(|(name, origin)| [name, origin]));

    let output = sandbox.atelier(&["kind", "list"]).output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    for ((name, origin), line) in expected.into_iter().zip(text.lines()) {
        assert!(line.starts_with(name) && line.contains(origin), "{line}");
    }
    let error = String::from_utf8(output.stderr).unwrap();
    let broken = listing["unreadable"].as_array().unwrap();
    for (broken, (path, reason)) in broken.iter().zip([
        ("kinds/Bad/ready.md", "lowercase words"),
        (BUG_WORK, "unknown variable `rum`"),
    ]) {
        assert_eq!(broken["path"], path);
        assert!(broken["reason"].as_str().unwrap().contains(reason));
        assert!(error.contains(path) && error.contains(reason), "{error}");
    }
    assert_eq!((broken.len(), error.lines().count()), (2, 2), "{error}");

    let error = sandbox.fail(&["kind", "show", "epic"]);
    for part in [
        "no kind `epic`, and no kinds/epic/config.toml",
        "feature, refactor, chore, probe, idea, audit, rollout",
    ] {
        assert!(error.contains(part), "{error}");
    }
}

#[test]
fn an_invalid_kind_is_refused_by_commit_with_its_file_and_the_problem() {
    let sandbox = Sandbox::studio();
    let no_description = "delivers = \"answer\"\n";
    let description = "description = \"a\"\n";
    for (committed, files, named, reason) in [
        (WORK, &[(WORK, "a\n")][..], CONFIG, "is missing"),
        (
            CONFIG,
            &[(CONFIG, no_description)],
            CONFIG,
            "`description` is missing",
        ),
        (
            CONFIG,
            &[(CONFIG, description)],
            CONFIG,
            "`delivers` is missing",
        ),
        (
            CONFIG,
            &[(CONFIG, "delivers = \"fish\"\n")],
            CONFIG,
            "line 1",
        ),
        (
            CONFIG,
            &[(CONFIG, "colour = 1\n")],
            CONFIG,
            "unknown field `colour`",
        ),
        (
            CONFIG,
            &[(CONFIG, "description = \" \"\n")],
            CONFIG,
            "one line of text",
        ),
        (
            CONFIG,
            &[(CONFIG, CHANGES), (WORK, "a\n{{ rum }}\n")],
            WORK,
            "line 2",
        ),
        (
            WORK,
            &[(CONFIG, ANSWERS), (WORK, "{{ review_level }}\n")],
            WORK,
            "unknown variable `review_level`",
        ),
        (
            READY,
            &[(CONFIG, CHANGES), (READY, " \n")],
            READY,
            "is empty",
        ),
        (WORK, &[(CONFIG, CHANGES), (WORK, "")], WORK, "is empty"),
        (
            "kinds/bug/config.toml",
            &[("kinds/bug/config.toml", no_description)],
            "kinds/bug/config.toml",
            "can't change what it delivers",
        ),
        (
            "kinds/change/config.toml",
            &[("kinds/change/config.toml", CHANGES)],
            "kinds/change/config.toml",
            "named `change`",
        ),
        (
            "kinds/idea/ready.md",
            &[("kinds/idea/ready.md", "a\n")],
            "kinds/idea/ready.md",
            "can't be redefined",
        ),
        (
            "kinds/Roll_out/config.toml",
            &[("kinds/Roll_out/config.toml", CHANGES)],
            "kinds/Roll_out/config.toml",
            "lowercase words",
        ),
    ] {
        for (file, content) in files {
            sandbox.write(file, content);
        }
        let error = refused(&sandbox, committed);
        assert!(error.contains(named) && error.contains(reason), "{error}");
        assert_eq!(error.lines().count(), 1, "{error}");
        fs::remove_dir_all(sandbox.path("kinds")).unwrap();
    }
}

#[test]
fn a_look_that_can_not_be_used_is_refused_by_commit_and_stops_no_ticket() {
    let sandbox = Sandbox::studio();
    let look = || {
        let shown = sandbox.json(&["kind", "show", "rollout"]);
        ["icon", "color"].map(|key| shown[key].as_str().unwrap().to_owned())
    };
    for (own, reason) in [
        ("icon = \"Rocket\"", "`icon` is not written like"),
        ("icon = 1", "`icon` is not written like"),
        ("color = \"#3b9a57\"", "`color` is not one of gray, red"),
        ("color = [1]", "`color` is not one of gray, red"),
    ] {
        sandbox.write(CONFIG, &format!("{CHANGES}{own}\n"));
        let error = refused(&sandbox, CONFIG);
        assert!(error.contains(CONFIG) && error.contains(reason), "{error}");
        let id = sandbox.json(&["ticket", "add", "Roll out", "--kind", "rollout"])["id"].clone();
        sandbox.succeed(&["ticket", "ready", id.as_str().unwrap()]);
        assert_eq!(look(), ["tag", "gray"]);
        for args in [&["kind", "list"][..], &["kind", "show", "rollout"]] {
            let output = sandbox.atelier(args).output().unwrap();
            let warning = String::from_utf8(output.stderr).unwrap();
            assert!(
                output.status.success() && warning.contains(CONFIG),
                "{warning}"
            );
            assert!(warning.contains(reason), "{warning}");
        }
    }
    sandbox.write(
        CONFIG,
        &format!("{CHANGES}icon = \"rocket\"\ncolor = \"green\"\n"),
    );
    sandbox.succeed(&["commit", CONFIG]);
    assert_eq!(look(), ["rocket", "green"]);
    for args in [&["kind", "list"][..], &["kind", "show", "rollout"]] {
        let text = sandbox.succeed(args);
        assert!(text.contains("rocket") && text.contains("green"), "{text}");
    }
}

#[test]
fn only_the_three_files_of_a_kind_are_committed() {
    let sandbox = Sandbox::studio();
    sandbox.write(CONFIG, CHANGES);
    for path in [
        "kinds/README.md",
        "kinds/rollout/notes.md",
        "kinds/rollout/deeper/work.md",
        "archive/kinds/rollout/work.md",
    ] {
        sandbox.write(path, "a\n");
        let error = refused(&sandbox, path);
        assert!(error.contains("is not the text of"), "{error}");
    }
    sandbox.succeed(&["commit", CONFIG]);
}

#[test]
fn a_broken_kind_is_refused_wherever_it_is_used_and_nowhere_else() {
    let sandbox = Sandbox::studio();
    let id = sandbox.add("Board").id;
    sandbox.write(BUG_WORK, "{{ rum }}\n");
    sandbox.write(WORK, "a\n");
    let commits = sandbox.commits();
    for (kind, file) in [("bug", BUG_WORK), ("rollout", CONFIG)] {
        for args in [
            &["ticket", "add", "Board", "--kind", kind][..],
            &["ticket", "edit", &id, "--kind", kind],
            &["ticket", "list", "--kind", kind],
            &["kind", "show", kind],
        ] {
            let error = sandbox.fail(args);
            assert!(
                error.contains(&format!("kind `{kind}` is broken")),
                "{error}"
            );
            assert!(error.contains(file), "{error}");
        }
    }
    assert_eq!(sandbox.commits(), commits);
    sandbox.succeed(&["ticket", "edit", &id, "--kind", "chore"]);
    sandbox.succeed(&["ticket", "ready", &id]);
    assert!(kind_named(&sandbox.json(&["kind", "list"]), "bug").is_none());
}

#[test]
fn a_ticket_whose_kind_was_removed_or_broke_is_shown_and_its_open_run_lands() {
    let sandbox = sandbox();
    sandbox.write(CONFIG, CHANGES);
    let any = Dispatcher::ready(&sandbox);
    for (kind, file, breaking) in [
        ("rollout", CONFIG, Some("delivers = 1\n")),
        ("bug", BUG_WORK, Some("{{ rum }}\n")),
        ("rollout", CONFIG, None),
    ] {
        sandbox.write(CONFIG, CHANGES);
        let dispatcher = any.another_of(kind);
        let fresh = any.another_of(kind);
        let worker = Worker::start(&dispatcher);
        sandbox.paseo.end_turn(&worker.agent);
        match breaking {
            Some(content) => sandbox.write(file, content),
            None => fs::remove_file(sandbox.path(file)).unwrap(),
        }

        assert_eq!(sandbox.show(&dispatcher.ticket)["kind"], kind);
        assert!(sandbox.listed(&[]).contains(&dispatcher.ticket));
        let commits = sandbox.commits();
        let starting = fresh.fail(&[]);
        assert_eq!(sandbox.commits(), commits);
        let [ready, continuing] = dispatcher.cannot_go_on(&worker.id());
        for error in [&starting, &ready, &continuing] {
            assert!(error.contains(&format!("kind `{kind}`")), "{error}");
            assert!(error.contains(file), "{error}");
        }
        let way_on = match breaking {
            Some(_) => "; correct the kind, or set another kind with",
            None => "; set one with",
        };
        assert!(
            continuing.contains("; correct or restore the kind"),
            "{continuing}"
        );
        for error in [starting, ready] {
            assert!(error.contains(OTHER_KIND), "{error}");
            assert!(error.contains(way_on), "{error}");
        }
        dispatcher.lands(&worker);
        fs::remove_dir_all(sandbox.path("kinds")).unwrap();
    }
}

#[test]
fn an_answer_is_accepted_after_its_kind_was_removed_or_broke() {
    let sandbox = sandbox();
    let any = Dispatcher::ready(&sandbox);
    for breaking in [Some("delivers = 1\n"), None] {
        sandbox.write(CONFIG, ANSWERS);
        let dispatcher = any.another_of("rollout");
        let worker = Worker::start(&dispatcher);
        match breaking {
            Some(content) => sandbox.write(CONFIG, content),
            None => fs::remove_file(sandbox.path(CONFIG)).unwrap(),
        }
        dispatcher.is_answered(&worker);
    }
}

#[test]
fn a_ticket_with_runs_keeps_what_it_delivers_when_its_kind_changes_that() {
    let sandbox = sandbox();
    let any = Dispatcher::ready(&sandbox);
    sandbox.write(CONFIG, CHANGES);
    sandbox.write(WORK, "Roll it out.\n");
    let changing = any.another_of("rollout");
    let untouched = any.another_of("rollout");
    let first = Worker::start(&changing);
    sandbox.paseo.end_turn(&first.agent);

    sandbox.write(CONFIG, ANSWERS);
    sandbox.write(WORK, "Ask around.\n");
    let second = first.continued("gone", &[]);
    assert!(!changing.brief("02").contains("## This kind of work"));
    sandbox.paseo.end_turn(&second.agent);
    let elsewhere = changing.other_repository();
    let commits = sandbox.commits();
    let start = ["run", "start", &changing.ticket, "--repo", &elsewhere];
    let start = [&start[..], &["--context", "context.md"]].concat();
    for error in [
        sandbox.fail_as(ALICE, &start),
        sandbox.fail(&["ticket", "ready", &changing.ticket]),
    ] {
        for part in [&changing.ticket, "`rollout`", CONFIG, OTHER_KIND] {
            assert!(error.contains(part), "{part}: {error}");
        }
    }
    assert_eq!(sandbox.commits(), commits);
    changing.lands(&second);

    let answering = Worker::start(&untouched);
    assert_eq!(untouched.recorded("01")["kind"], "probe");
    sandbox.write(CONFIG, CHANGES);
    untouched.is_answered(&answering);
}

#[test]
fn a_work_text_that_is_empty_for_this_run_is_refused_with_its_file() {
    let sandbox = sandbox();
    sandbox.write(CONFIG, CHANGES);
    sandbox.write(WORK, "{% if review_level == \"light\" %}a{% endif %}\n");
    sandbox.succeed(&["commit", CONFIG, WORK]);
    let error = Dispatcher::ready(&sandbox)
        .another_of("rollout")
        .refused(&[]);
    assert!(
        error.contains(WORK) && error.contains("empty for this run"),
        "{error}"
    );
}
