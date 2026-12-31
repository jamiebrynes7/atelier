use std::fs::{self, File};

use serde_json::json;

use crate::dispatcher::{Dispatcher, sandbox};
use crate::support::{Sandbox, stdout_of};
use crate::worker::Worker;

const CHANGE: &str = "instructions/change.md";
const CONTINUE: &str = "instructions/continue.md";
const PROBE: &str = "instructions/probe.md";
const ASKING: &str = "instructions/asking-the-user.md";
const FILES: [(&str, &str); 4] = [
    ("change", CHANGE),
    ("continue", CONTINUE),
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
    sandbox.write(CONTINUE, "Go on at level {{ review_level }}.\n");
    let first = Worker::start(&dispatcher);
    sandbox.paseo.end_turn(&first.agent);
    first.continued("gone", &[]).abandon();
    let probing = dispatcher.another_of("probe");
    probing.start(&[]);

    let ticket = &dispatcher.ticket;
    for (brief, work) in [
        (
            dispatcher.brief("01"),
            format!("Take {ticket} at level\nfull.\n"),
        ),
        (dispatcher.brief("02"), "Go on at level full.\n".to_owned()),
        (probing.brief("01"), "Probe site.\n".to_owned()),
    ] {
        assert_eq!(section(&brief, "How to work"), work);
        let asking = section(&brief, "Asking the user");
        assert!(
            asking.starts_with("Ask Show stale PRs by post.\n\nA question stands on its own."),
            "{asking}"
        );
        for tool in ["`AskUserQuestion`", "`atelier_request`"] {
            assert!(asking.contains(tool), "{tool} is not in: {asking}");
        }
        assert!(section(&brief, "Report").contains("`atelier_report`"));
    }
}

#[test]
fn the_built_in_text_saved_unchanged_gives_the_same_brief() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let brief_of_each = || {
        let probing = dispatcher.another_of("probe");
        let dispatcher = dispatcher.another();
        let first = Worker::start(&dispatcher);
        sandbox.paseo.end_turn(&first.agent);
        first.continued("gone", &[]).abandon();
        Worker::start(&probing).abandon();
        [(&dispatcher, "01"), (&dispatcher, "02"), (&probing, "01")].map(|(of, number)| {
            let brief = of.brief(number);
            brief.replace(&of.ticket, "t-0000")
        })
    };
    let before = brief_of_each();
    let mut saved = Vec::new();
    for (name, path) in FILES {
        fs::create_dir_all(sandbox.path("instructions")).unwrap();
        let mut print = sandbox.atelier(&["studio", "instructions", name]);
        print.stdout(File::create(sandbox.path(path)).unwrap());
        stdout_of(print.output().unwrap());
        saved.push(path);
    }
    sandbox.succeed(&[&["commit"][..], &saved].concat());
    assert_eq!(brief_of_each(), before);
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
    let probing = dispatcher.another_of("probe");
    let commits = sandbox.commits();
    for (path, dispatcher) in [
        (CHANGE, &dispatcher),
        (PROBE, &probing),
        (ASKING, &dispatcher),
        (ASKING, &probing),
    ] {
        for (content, reason) in [
            ("", "is empty"),
            ("a\n{% if run %}\n", "line 2"),
            ("a\n{% if not run %}\n{{ rum }}\n{% endif %}", "line 3"),
        ] {
            sandbox.write(path, content);
            for error in [sandbox.fail(&["commit", path]), dispatcher.refused(&[])] {
                assert!(error.contains(path) && error.contains(reason), "{error}");
            }
        }
        assert_eq!(dispatcher.branches(), "main\n");
        assert_eq!(sandbox.commits(), commits);
        fs::remove_file(sandbox.path(path)).unwrap();
    }
    sandbox.write(PROBE, "{{ rum }}");
    dispatcher.start(&[]);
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
    let error = dispatcher.refused(&[]);
    assert!(
        error.contains(CHANGE) && error.contains("empty for this run"),
        "{error}"
    );
    dispatcher.assert_nothing_left();
}
