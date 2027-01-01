use serde_json::{Value, json};

use crate::dispatcher::{ALICE, Dispatcher, sandbox};
use crate::github::HEAD;
use crate::support::Sandbox;
use crate::worker::{PR, Worker, change, probe};

const DELIVERING: [&str; 4] = ["feature", "bug", "refactor", "chore"];
const KINDS: [&str; 6] = ["feature", "bug", "refactor", "chore", "probe", "idea"];
const KNOWN: &str = "the kinds are feature, bug, refactor, chore, probe, idea";
const SECTION: &str = "## This kind of work:";
const SET_ONE: &str = "atelier ticket edit <ticket> --kind <name>";

fn stderr(sandbox: &Sandbox, args: &[&str]) -> String {
    let output = sandbox.atelier(args).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
}

fn added(sandbox: &Sandbox, kind: &str) -> String {
    let ticket = sandbox.json(&["ticket", "add", "Board", "--kind", kind]);
    ticket["id"].as_str().unwrap().to_owned()
}

impl Dispatcher<'_> {
    fn set_kind(&self, kind: &str) {
        let args = ["ticket", "edit", &self.ticket, "--kind", kind];
        self.sandbox.succeed(&args);
    }

    fn keeps_kind(&self, kind: &str) -> String {
        let commits = self.sandbox.commits();
        let args = ["ticket", "edit", &self.ticket, "--kind", kind];
        let error = self.sandbox.fail(&args);
        assert_eq!(self.sandbox.commits(), commits);
        error
    }

    fn state(&self) -> [Value; 3] {
        let shown = self.sandbox.show(&self.ticket);
        ["kind", "status", "review"].map(|field| shown[field].clone())
    }

    fn accept_and_merge(&self) {
        self.sandbox.github.open(PR, HEAD);
        let ticket = &self.ticket;
        for args in [
            ["ticket", "accept", ticket, "--checked", HEAD],
            ["ticket", "merge", ticket, "--approved", "--json"],
        ] {
            self.sandbox.succeed_as(ALICE, &args);
        }
        assert_eq!(self.status(), "ready");
    }
}

#[test]
fn a_ticket_takes_each_kind_and_names_the_command_that_shows_it() {
    let sandbox = Sandbox::studio();
    let plain = sandbox.json(&["ticket", "add", "Board"]);
    assert_eq!(plain["kind"], "idea");
    let edited = plain["id"].as_str().unwrap();
    for kind in KINDS {
        let show = format!("`atelier kind show {kind}`");
        for args in [
            &["ticket", "add", "Board", "--kind", kind][..],
            &["ticket", "edit", edited, "--kind", kind],
            &["ticket", "edit", edited, "--kind", kind, "--json"],
        ] {
            let said = stderr(&sandbox, args);
            assert!(said.contains(&show), "{said}");
        }
        assert_eq!(sandbox.show(edited)["kind"], kind);
        assert_eq!(sandbox.show(&added(&sandbox, kind))["kind"], kind);
    }
    let said = stderr(&sandbox, &["ticket", "edit", edited, "--title", "New"]);
    assert_eq!(said, "");
}

#[test]
fn an_unknown_kind_is_refused_with_the_known_ones() {
    let sandbox = Sandbox::studio();
    let id = sandbox.add("Board").id;
    let commits = sandbox.commits();
    for kind in ["change", "epic"] {
        for args in [
            &["ticket", "add", "Board", "--kind", kind][..],
            &["ticket", "edit", &id, "--kind", kind],
            &["ticket", "list", "--kind", kind],
            &["kind", "show", kind],
        ] {
            let error = sandbox.fail(args);
            assert!(error.contains(KNOWN), "{error}");
            assert!(error.contains(&format!("no kind `{kind}`")), "{error}");
        }
    }
    let args = ["ticket", "add", "Board", "--kind", "A bug"];
    let output = sandbox.atelier(&args).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(sandbox.commits(), commits);
}

#[test]
fn only_a_ticket_of_a_kind_that_delivers_becomes_ready() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::in_workstream(&sandbox);
    let ticket = &dispatcher.ticket;
    for (kind, reason) in [
        (Some("idea"), "`idea`, which delivers nothing"),
        (None, "has no kind"),
        (Some("epic"), KNOWN),
    ] {
        dispatcher.write_kind(kind);
        let error = sandbox.fail(&["ticket", "ready", ticket]);
        assert!(error.contains(reason), "{error}");
        assert!(error.contains(SET_ONE), "{error}");
        assert_eq!(dispatcher.status(), "draft");
    }
    for kind in DELIVERING {
        let id = added(&sandbox, kind);
        let ready = sandbox.json(&["ticket", "ready", &id]);
        assert_eq!(ready["review"], "full");
    }
    let id = added(&sandbox, "probe");
    let ready = sandbox.json(&["ticket", "ready", &id]);
    assert_eq!(ready["review"], Value::Null);
}

#[test]
fn the_kinds_are_listed_and_shown_with_their_texts() {
    let sandbox = Sandbox::studio();
    let listed = sandbox.json(&["kind", "list"])["kinds"].take();
    let listed = listed.as_array().unwrap();
    let names: Vec<_> = listed.iter().map(|kind| &kind["name"]).collect();
    assert_eq!(names, KINDS);
    let text = sandbox.succeed(&["kind", "list"]);
    assert_eq!(text.lines().count(), KINDS.len(), "{text}");
    for (kind, line) in listed.iter().zip(text.lines()) {
        let name = kind["name"].as_str().unwrap();
        let (delivers, has_work) = match name {
            "probe" => (json!("answer"), false),
            "idea" => (Value::Null, false),
            _ => (json!("pull-request"), true),
        };
        assert_eq!(kind["delivers"], delivers);
        let description = kind["description"].as_str().unwrap();
        for part in [name, description, delivers.as_str().unwrap_or("nothing")] {
            assert!(line.contains(part), "{part}: {line}");
        }

        let mut shown = sandbox.json(&["kind", "show", name]);
        let [ready, work] = ["ready", "work"].map(|text| shown[text].take());
        assert!(ready.is_string(), "{name}");
        assert_eq!(work.is_string(), has_work, "{name}");
        let text = sandbox.succeed(&["kind", "show", name]);
        for part in [&ready, &work].into_iter().filter_map(Value::as_str) {
            assert!(text.contains(part.trim_end()), "{text}");
        }
        for part in [description, delivers.as_str().unwrap_or("nothing")] {
            assert!(text.contains(part), "{part}: {text}");
        }
    }
}

#[test]
fn a_list_shows_the_kind_of_each_ticket_or_only_those_of_one() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::in_workstream(&sandbox);
    let ids = ["bug", "probe"].map(|kind| added(&sandbox, kind));
    dispatcher.write_kind(None);
    let text = sandbox.succeed(&["ticket", "list"]);
    for (id, kind) in [
        (&ids[0], "bug"),
        (&ids[1], "probe"),
        (&dispatcher.ticket, "no kind"),
    ] {
        let line = text.lines().find(|line| line.contains(id.as_str()));
        let line = line.unwrap();
        assert!(line.contains(&format!("  {kind} ")), "{line}");
    }
    for (id, kind) in ids.iter().zip(["bug", "probe"]) {
        assert_eq!(sandbox.listed(&["--kind", kind]), [id.as_str()]);
    }
    assert!(sandbox.listed(&["--kind", "chore"]).is_empty());
}

#[test]
fn a_brief_says_how_to_go_about_the_kind_of_its_ticket() {
    let sandbox = sandbox();
    let first = Dispatcher::ready(&sandbox);
    for kind in DELIVERING {
        let dispatcher = first.another_of(kind);
        let worker = Worker::start(&dispatcher);
        sandbox.paseo.end_turn(&worker.agent);
        worker.continued("gone", &[]).abandon();

        let shown = sandbox.json(&["kind", "show", kind]);
        let [ready, work] = ["ready", "work"].map(|text| shown[text].as_str().unwrap().trim_end());
        let section = format!("\n{SECTION} {kind}\n\n{work}\n\n## How to work\n");
        for number in ["01", "02"] {
            let brief = dispatcher.brief(number);
            assert!(brief.contains(&section), "{section} is not in: {brief}");
            for line in ready.lines() {
                assert!(!brief.contains(line), "{line} is in: {brief}");
            }
            let recorded = dispatcher.recorded(number);
            assert_eq!(recorded["ticket_kind"], kind);
            assert_eq!(recorded["kind"], "change");
        }
    }
    let dispatcher = first.another_of("probe");
    dispatcher.start(&[]);
    assert!(!dispatcher.brief("01").contains(SECTION));
    let recorded = dispatcher.recorded("01");
    assert_eq!(recorded["ticket_kind"], "probe");
    assert_eq!(recorded["kind"], "probe");
}

#[test]
fn a_bug_is_reproduced_and_explained_before_it_is_fixed() {
    let sandbox = Sandbox::studio();
    let work = sandbox.json(&["kind", "show", "bug"])["work"].take();
    let mut rest = work.as_str().unwrap();
    for step in [
        "Reproduce it before you change anything",
        "Find the cause",
        "Fix the cause",
        "fails before the fix and passes after it",
        "If you can't reproduce it, don't guess at a fix. Ask the user",
        "measurement",
    ] {
        rest = rest.split_once(step).unwrap_or_else(|| panic!("{step}")).1;
    }
}

#[test]
fn a_kind_that_delivers_the_same_keeps_the_status_and_the_review_level() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let ticket = &dispatcher.ticket;
    sandbox.succeed(&["ticket", "ready", ticket, "--review", "light"]);
    let worker = Worker::start(&dispatcher);
    for kind in ["bug", "probe", "idea"] {
        let error = dispatcher.keeps_kind(kind);
        assert!(error.contains(&worker.id()), "{error}");
    }
    dispatcher.set_kind("feature");
    worker.abandon();

    for kind in DELIVERING.into_iter().rev() {
        dispatcher.set_kind(kind);
        assert_eq!(dispatcher.state(), [kind, "ready", "light"]);
    }
    for kind in ["probe", "idea"] {
        let error = dispatcher.keeps_kind(kind);
        assert!(error.contains("doesn't deliver the same"), "{error}");
    }
    assert_eq!(dispatcher.recorded("01")["ticket_kind"], "feature");
}

#[test]
fn a_run_in_any_repository_keeps_the_kind_while_it_is_open() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    Worker::start(&dispatcher).abandon();
    let elsewhere = Worker::start_elsewhere(&dispatcher);
    let error = dispatcher.keeps_kind("bug");
    assert!(error.contains(&elsewhere.id()), "{error}");
    elsewhere.abandon();
    dispatcher.set_kind("bug");
}

#[test]
fn only_a_draft_that_never_had_a_run_comes_to_deliver_something_else() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::in_workstream(&sandbox);
    for kind in KINDS.into_iter().chain(["feature"]) {
        dispatcher.set_kind(kind);
        assert_eq!(dispatcher.state()[0], kind);
    }
    sandbox.succeed(&["ticket", "ready", &dispatcher.ticket]);
    dispatcher.keeps_kind("probe");
    let worker = Worker::start(&dispatcher);
    worker.reports(1, &change("rejected"));
    worker.collect();
    assert_eq!(dispatcher.status(), "draft");
    for kind in ["probe", "idea"] {
        dispatcher.keeps_kind(kind);
    }
    dispatcher.set_kind("refactor");

    let probing = dispatcher.another_of("probe");
    for kind in ["bug", "idea"] {
        probing.keeps_kind(kind);
    }
}

#[test]
fn a_closed_ticket_keeps_the_kind_it_has() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.succeed_as(ALICE, &["ticket", "scrap", &dispatcher.ticket]);
    let error = dispatcher.keeps_kind("bug");
    assert!(error.contains("reopen it first"), "{error}");
}

#[test]
fn a_ticket_without_a_kind_starts_work_only_once_it_has_one() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let ticket = &dispatcher.ticket;
    let path = format!("{}/ticket.md", dispatcher.folder);
    for written in [None, Some("change")] {
        dispatcher.write_kind(written);
        assert_eq!(dispatcher.state()[0], Value::Null);
        let text = sandbox.succeed(&["ticket", "show", ticket]);
        assert!(text.contains("kind:         no kind"), "{text}");
        for error in [
            dispatcher.refused(&[]),
            sandbox.fail(&["ticket", "ready", ticket, "--review", "light"]),
        ] {
            assert!(error.contains("has no kind"), "{error}");
            assert!(error.contains(SET_ONE), "{error}");
        }
        sandbox.succeed(&["ticket", "edit", ticket, "--add-label", "ui"]);
        sandbox.succeed(&["ticket", "edit", ticket, "--remove-label", "ui"]);
        assert!(!sandbox.read(&path).contains("kind"));
    }
    dispatcher.keeps_kind("probe");
    dispatcher.set_kind("bug");
    assert_eq!(dispatcher.state(), ["bug", "ready", "full"]);
    dispatcher.start(&[]);
}

#[test]
fn an_open_run_of_a_ticket_without_a_kind_goes_on_and_lands() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let first = Worker::start(&dispatcher);
    dispatcher.write_kind(None);
    sandbox.paseo.end_turn(&first.agent);
    let second = first.continued("gone", &[]);
    assert!(!dispatcher.brief("02").contains(SECTION));
    let recorded = dispatcher.recorded("02");
    assert_eq!(recorded.get("ticket_kind"), None);
    assert_eq!(recorded["kind"], "change");
    second.reports(1, &change("completed"));
    second.collect();
    dispatcher.accept_and_merge();
    assert_eq!(dispatcher.state()[0], Value::Null);
}

#[test]
fn a_ticket_of_an_unknown_kind_is_shown_and_its_open_run_lands() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    dispatcher.write_kind(Some("security-fix"));
    assert_eq!(dispatcher.state()[0], "security-fix");
    let text = sandbox.succeed(&["ticket", "list"]);
    assert!(text.contains("  security-fix  "), "{text}");

    sandbox.paseo.end_turn(&worker.agent);
    let id = worker.id();
    let commits = sandbox.commits();
    let continuing = sandbox.fail_as(ALICE, &dispatcher.continuing(&id, "gone"));
    assert!(continuing.contains("end it and then give"), "{continuing}");
    assert!(!continuing.contains(SET_ONE), "{continuing}");
    let ready = sandbox.fail(&["ticket", "ready", &dispatcher.ticket]);
    assert!(ready.contains(SET_ONE), "{ready}");
    for error in [continuing, ready] {
        assert!(error.contains("no kind `security-fix`"), "{error}");
    }
    assert_eq!(sandbox.commits(), commits);
    worker.reports(1, &change("completed"));
    worker.collect();
    dispatcher.accept_and_merge();
}

#[test]
fn a_ticket_of_an_unknown_kind_goes_on_with_another_once_its_run_has_ended() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    dispatcher.write_kind(Some("security-fix"));
    dispatcher.keeps_kind("bug");
    worker.abandon();
    dispatcher.keeps_kind("probe");
    dispatcher.set_kind("bug");
    assert_eq!(dispatcher.state(), ["bug", "ready", "full"]);
    dispatcher.start(&[]);
    assert_eq!(dispatcher.recorded("02")["ticket_kind"], "bug");
}

#[test]
fn a_ticket_of_an_unknown_kind_delivers_what_its_runs_or_its_approval_say() {
    let sandbox = sandbox();
    let answering = Dispatcher::ready_probe(&sandbox);
    let waiting = answering.another();
    let block = ["--on", &answering.ticket];
    sandbox.succeed(&[&["ticket", "block", &waiting.ticket][..], &block].concat());
    for (approved, same, other) in [
        (answering.another(), "bug", "probe"),
        (answering.another_of("probe"), "probe", "bug"),
    ] {
        approved.write_kind(Some("security-fix"));
        let error = approved.refused(&[]);
        assert!(error.contains("no kind `security-fix`"), "{error}");
        approved.keeps_kind(other);
        approved.set_kind(same);
    }

    let worker = Worker::start(&answering);
    answering.write_kind(Some("security-check"));
    worker.reports(1, &probe("answered"));
    worker.collect();
    sandbox.paseo.end_turn(&worker.agent);
    sandbox.write("found.md", "By age.\n");
    let accept = ["ticket", "accept", &answering.ticket];
    sandbox.fail_as(ALICE, &accept);
    let outcome = ["--outcome", "found.md"];
    let accepted = sandbox.succeed_as(ALICE, &[&accept[..], &outcome].concat());
    assert!(accepted.contains("saved its outcome"), "{accepted}");
    waiting.start(&[]);
    assert!(waiting.brief("01").contains("By age."));
}
