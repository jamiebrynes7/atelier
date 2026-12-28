use std::fs::{self, File};

use serde_json::json;

use crate::dispatcher::{Dispatcher, sandbox};
use crate::support::{Sandbox, stdout_of};

const CHANGE: &str = "instructions/change.md";
const PROBE: &str = "instructions/probe.md";
const ASKING: &str = "instructions/asking-the-user.md";
const FILES: [(&str, &str); 3] = [
    ("change", CHANGE),
    ("probe", PROBE),
    ("asking-the-user", ASKING),
];

fn section<'a>(brief: &'a str, heading: &str) -> &'a str {
    let start = format!("\n## {heading}\n\n");
    let (_, rest) = brief.split_once(&start).unwrap();
    rest.split_once("\n## ")
        .map_or(rest, |(section, _)| section)
}

#[test]
fn a_brief_takes_two_sections_from_the_studio_and_no_other() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.write(
        CHANGE,
        "Take {{ ticket }} at level\n{% if review_level == \"full\" %}\nfull.\n{% endif %}\n",
    );
    sandbox.write(PROBE, "Probe {{ repository }}.\n");
    sandbox.write(ASKING, "Ask {{ title }} by post.\n");
    dispatcher.start("change", &[]);
    dispatcher.start("probe", &[]);

    let ticket = &dispatcher.ticket;
    for (number, work) in [
        ("01", format!("Take {ticket} at level\nfull.\n")),
        ("02", "Probe site.\n".to_owned()),
    ] {
        let brief = dispatcher.brief(number);
        assert_eq!(section(&brief, "How to work"), work);
        let asking = section(&brief, "Asking the user");
        assert!(
            asking.starts_with("Ask Show stale PRs by post.\n\nCall the tool `atelier_request`"),
            "{asking}"
        );
        assert!(section(&brief, "Report").contains("`atelier_report`"));
    }
}

#[test]
fn the_built_in_text_saved_unchanged_gives_the_same_brief() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.cap_workers_at(4);
    for kind in ["change", "probe"] {
        dispatcher.start(kind, &[]);
    }
    let mut saved = Vec::new();
    for (name, path) in FILES {
        fs::create_dir_all(sandbox.path("instructions")).unwrap();
        let mut print = sandbox.atelier(&["studio", "instructions", name]);
        print.stdout(File::create(sandbox.path(path)).unwrap());
        stdout_of(print.output().unwrap());
        saved.push(path);
    }
    sandbox.succeed(&[&["commit"][..], &saved].concat());
    for kind in ["change", "probe"] {
        dispatcher.start(kind, &[]);
    }
    for (before, after) in [("01", "03"), ("02", "04")] {
        let [before_id, after_id] = [before, after].map(|number| dispatcher.run_id(number));
        let after = dispatcher.brief(after).replace(&after_id, &before_id);
        assert_eq!(after, dispatcher.brief(before));
    }
}

#[test]
fn the_text_in_use_is_printed_as_it_is_with_its_origin_apart() {
    let sandbox = Sandbox::studio();
    for (name, path) in FILES {
        let args = ["studio", "instructions", name];
        let printed = |origin: &str| {
            let output = sandbox.atelier(&args).output().unwrap();
            let error = String::from_utf8(output.stderr.clone()).unwrap();
            assert!(error.contains(origin) && error.contains(path), "{error}");
            stdout_of(output)
        };
        let built_in = printed("built in");
        let expected = json!({"name": name, "path": null, "text": built_in});
        assert_eq!(sandbox.json(&args), expected);

        sandbox.write(path, "");
        assert_eq!(printed("is empty"), built_in);
        assert_eq!(sandbox.json(&args), expected);

        let broken = "\n{{ nothing }} {% if %}\n\n";
        sandbox.write(path, broken);
        assert_eq!(printed("from "), broken);
        let expected = json!({"name": name, "path": path, "text": broken});
        assert_eq!(sandbox.json(&args), expected);
    }
}

#[test]
fn a_new_file_is_committed_and_no_other_name() {
    let sandbox = Sandbox::studio();
    for (_, path) in FILES {
        sandbox.write(path, "Work in {{ repository }}.\n");
        sandbox.succeed(&["commit", path]);
        assert_eq!(sandbox.files_in_last_commit(), [path]);
    }
    for path in [
        "instructions/changes.md",
        "instructions/change",
        "instructions/change.txt",
        "instructions/deeper/change.md",
        "archive/instructions/change.md",
    ] {
        sandbox.write(path, "Work.\n");
        let error = sandbox.fail(&["commit", path]);
        assert!(error.contains("is not the text of"), "{error}");
    }
}

#[test]
fn a_broken_file_is_refused_by_commit_and_by_the_runs_that_use_it() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let commits = sandbox.commits();
    for (path, kind) in [
        (CHANGE, "change"),
        (PROBE, "probe"),
        (ASKING, "change"),
        (ASKING, "probe"),
    ] {
        for (content, reason) in [
            ("", "is empty"),
            ("a\n{% if run %}\n", "line 2"),
            ("a\n{% if not run %}\n{{ rum }}\n{% endif %}", "line 3"),
        ] {
            sandbox.write(path, content);
            for error in [
                sandbox.fail(&["commit", path]),
                dispatcher.refused(kind, &[]),
            ] {
                assert!(error.contains(path) && error.contains(reason), "{error}");
            }
        }
        assert_eq!(dispatcher.branches(), "main\n");
        assert_eq!(sandbox.commits(), commits);
        fs::remove_file(sandbox.path(path)).unwrap();
    }
    sandbox.write(PROBE, "{{ rum }}");
    dispatcher.start("change", &[]);
}

#[test]
fn a_text_that_is_empty_for_this_run_is_refused() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.write(
        CHANGE,
        "{% if review_level == \"light\" %}Work.{% endif %}\n",
    );
    sandbox.succeed(&["commit", CHANGE]);
    let error = dispatcher.refused("change", &[]);
    assert!(
        error.contains(CHANGE) && error.contains("empty for this run"),
        "{error}"
    );
    dispatcher.assert_nothing_left();
}
