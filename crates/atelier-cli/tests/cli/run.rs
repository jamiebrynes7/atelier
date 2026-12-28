use std::fs;
use std::process::{Child, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::paseo::{Agent, Fault};
use crate::support::{
    CHECKOUT_ROOT, Checkout, HOST, Sandbox, checkout_address, stderr_of_refused, stdout_of,
};

const ALICE: &str = "9a41f4ab-21ec-4eee-b0b1-63dd7261e336";
const BOB: &str = "335fb2cc-3f0b-4cc3-9901-7c250cb8cbaa";
const STUDIO: &str = "atelier.toml";
const SITE: &str = "repositories/site/config.toml";
const SITE_BRIEF: &str = "repositories/site/brief.md";
const CONTEXT: &str = "Stale means older than a week.\n\n> Spec: list them oldest first.\n";
const DEFAULT_CAP: usize = 3;
const AT_ONCE: usize = 6;
const PATIENCE: Duration = Duration::from_secs(60);

struct Dispatcher<'a> {
    sandbox: &'a Sandbox,
    site: Checkout<'a>,
    ticket: String,
    folder: String,
}

fn sandbox() -> Sandbox {
    let sandbox = Sandbox::studio();
    for thread in [ALICE, BOB] {
        sandbox.paseo.set(thread, Agent::Running);
    }
    sandbox
}

impl<'a> Dispatcher<'a> {
    fn in_workstream(sandbox: &'a Sandbox) -> Self {
        let site = sandbox.add_repository("site");
        sandbox.write(STUDIO, "[worker]\nprovider = \"claude\"\n");
        sandbox.succeed(&["commit", STUDIO]);
        let workstream = sandbox.add_workstream("Board");
        let ticket = sandbox.add("Show stale PRs").id;
        sandbox.succeed(&["ticket", "criterion", "add", &ticket, "They are listed"]);
        sandbox.succeed(&["ticket", "move", &ticket, &workstream.id]);
        sandbox.succeed_as(ALICE, &["ticket", "claim", &ticket]);
        sandbox.write("context.md", CONTEXT);
        Self {
            sandbox,
            site,
            folder: format!("{}/tickets/{ticket}", workstream.folder()),
            ticket,
        }
    }

    fn ready(sandbox: &'a Sandbox) -> Self {
        let dispatcher = Self::in_workstream(sandbox);
        sandbox.succeed(&["ticket", "ready", &dispatcher.ticket]);
        dispatcher
    }

    fn args<'b>(&'b self, kind: &'b str, options: &[&'b str]) -> Vec<&'b str> {
        let mut args = vec!["run", "start", &self.ticket, "--kind", kind];
        args.extend(["--repo", "site", "--context", "context.md"]);
        args.extend(options);
        args
    }

    fn start(&self, kind: &str, options: &[&str]) -> Value {
        let args = [self.args(kind, options), vec!["--json"]].concat();
        serde_json::from_str(&self.sandbox.succeed_as(ALICE, &args)).unwrap()
    }

    fn refused(&self, kind: &str, options: &[&str]) -> String {
        let commits = self.sandbox.commits();
        let error = self.fail(kind, options);
        assert_eq!(self.sandbox.commits(), commits);
        assert!(!self.sandbox.paseo.was_asked_to("workspace create"));
        error
    }

    fn fail(&self, kind: &str, options: &[&str]) -> String {
        self.sandbox.fail_as(ALICE, &self.args(kind, options))
    }

    fn spawn(&self, kind: &str) -> Child {
        self.sandbox
            .atelier_as(ALICE, &self.args(kind, &[]))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    fn run_id(&self, number: &str) -> String {
        format!("{}-{number}", self.ticket)
    }

    fn branch(&self, number: &str) -> String {
        format!("{}-show-stale-prs", self.run_id(number))
    }

    fn recorded(&self, number: &str) -> Value {
        let path = format!("{}/runs/{number}/run.json", self.folder);
        serde_json::from_str(&self.sandbox.read(&path)).unwrap()
    }

    fn brief(&self, number: &str) -> String {
        let path = format!("{}/runs/{number}/brief.md", self.folder);
        self.sandbox.read(&path)
    }

    fn run_events(&self) -> Vec<Value> {
        let history = self.sandbox.json(&["ticket", "history", &self.ticket]);
        let events = history["events"].as_array().unwrap().iter();
        events
            .filter(|event| event["kind"].as_str().unwrap().starts_with("run_"))
            .cloned()
            .collect()
    }

    fn branches(&self) -> String {
        self.site
            .git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])
    }

    fn assert_nothing_left(&self) {
        assert_eq!(self.branches(), "main\n");
        let worktrees = self.site.git(&["worktree", "list"]);
        assert_eq!(worktrees.lines().count(), 1, "{worktrees}");
        assert_eq!(self.sandbox.paseo.workspaces(), 0);
        for agent in self.sandbox.paseo.agents_in_workspaces() {
            assert!(self.sandbox.paseo.is_archived(&agent));
        }
    }

    fn cap_workers_at(&self, cap: usize) {
        let settings = format!("worker_cap = {cap}\n{CHECKOUT_ROOT}");
        self.sandbox.write(HOST, &settings);
        self.sandbox.succeed(&["commit", HOST]);
    }
}

#[test]
fn a_dispatch_records_the_run_and_starts_its_worker() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let commits = sandbox.commits();

    let started = dispatcher.start("change", &[]);

    let base = dispatcher.site.head();
    let recorded = dispatcher.recorded("01");
    let agent = recorded["worker"]["agent"].as_str().unwrap();
    let workspace = recorded["worker"]["workspace"].as_str().unwrap();
    assert_eq!(
        recorded,
        json!({
            "kind": "change",
            "repository": "site",
            "host": "local",
            "branch": dispatcher.branch("01"),
            "base_commit": base,
            "criteria": [{"id": "c1", "text": "They are listed"}],
            "dispatched_at": recorded["dispatched_at"],
            "worker": {"agent": agent, "workspace": workspace},
        })
    );
    assert_eq!(started["id"], dispatcher.run_id("01"));
    assert_eq!(started["worker"], recorded["worker"]);

    let asked = |command, option| sandbox.paseo.option_of(command, option).unwrap();
    let title = format!("{}: Show stale PRs", dispatcher.ticket);
    assert_eq!(asked("run", "--"), dispatcher.brief("01"));
    assert_eq!(asked("run", "--workspace"), workspace);
    assert_eq!(asked("run", "--provider"), "claude");
    assert_eq!(asked("run", "--title"), title);
    assert_eq!(asked("workspace create", "--title"), title);
    assert_eq!(
        asked("run", "--label"),
        r#"atelier-worker={"criteria":["c1"],"kind":"change"}"#
    );
    for option in ["--model", "--mode"] {
        assert_eq!(sandbox.paseo.option_of("run", option), None);
    }
    assert_eq!(sandbox.paseo.parent_of(agent), "");

    assert_eq!(sandbox.commits(), commits + 2);
    assert!(
        sandbox
            .git(&["status", "--porcelain"])
            .ends_with("context.md\n")
    );
}

#[test]
fn the_start_of_a_run_is_in_the_history_and_the_same_commit() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.start("change", &[]);

    let event = json!({
        "time": dispatcher.recorded("01")["dispatched_at"],
        "kind": "run_started",
        "run": dispatcher.run_id("01"),
        "run_kind": "change",
        "repository": "site",
        "host": "local",
    });
    assert_eq!(dispatcher.run_events(), [event]);
    let files = sandbox.git(&["show", "--format=", "--name-only", "HEAD~1"]);
    let folder = &dispatcher.folder;
    let expected = ["history.jsonl", "runs/01/brief.md", "runs/01/run.json"];
    let expected = expected.map(|file| format!("{folder}/{file}\n"));
    assert_eq!(files, expected.concat());
    let text = sandbox.succeed(&["ticket", "history", &dispatcher.ticket]);
    let line = format!("run {} started, a change in site", dispatcher.run_id("01"));
    assert!(text.contains(&line), "{text}");
}

#[test]
fn a_brief_holds_everything_the_worker_needs() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.write(SITE_BRIEF, "Use the review tool `peruse`.\n");
    let started = dispatcher.start("change", &[]);

    let brief = dispatcher.brief("01");
    for part in [
        "# Show stale PRs",
        CONTEXT.trim(),
        "- c1: They are listed",
        &format!(
            "git diff {}...HEAD",
            started["base_commit"].as_str().unwrap()
        ),
        &dispatcher.branch("01"),
        "Use the review tool `peruse`.",
        "`atelier_request`",
        "`atelier_report`",
        "`follow_ups`",
        "pull request against `main`",
    ] {
        assert!(brief.contains(part), "{part} is not in: {brief}");
    }
    let root = sandbox.path("");
    for absent in ["went wrong", root.to_str().unwrap(), "{{"] {
        assert!(!brief.contains(absent), "{absent} is in: {brief}");
    }

    dispatcher.start("probe", &[]);
    let brief = dispatcher.brief("02");
    assert!(brief.contains("`atelier_report`"), "{brief}");
    assert!(brief.contains("Don't open a pull request"), "{brief}");
}

#[test]
fn a_change_is_reviewed_as_the_repository_or_else_the_studio_says() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.cap_workers_at(4);
    let studio = sandbox.read(STUDIO) + "\n[[reviews]]\nskill = \"nitpick\"\n";
    sandbox.write(STUDIO, &studio);
    let site = sandbox.read(SITE);
    for (number, kind, own, expected) in [
        ("01", "change", "", Some("nitpick")),
        (
            "02",
            "change",
            "reviews = [{ skill = \"naming\" }]\n",
            Some("naming"),
        ),
        ("03", "change", "reviews = []\n", None),
        ("04", "probe", "", None),
    ] {
        sandbox.write(SITE, &format!("{own}{site}"));
        dispatcher.start(kind, &[]);
        let brief = dispatcher.brief(number);
        let stage = brief.split_once("## Reviews by subagents\n");
        assert_eq!(stage.is_some(), expected.is_some(), "{brief}");
        for skill in ["nitpick", "naming"] {
            let is_named = brief.contains(&format!("- `{skill}`\n"));
            assert_eq!(is_named, expected == Some(skill), "{skill}: {brief}");
        }
    }
}

#[test]
fn the_context_can_come_from_stdin_and_must_say_something() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let args: Vec<_> = dispatcher
        .args("change", &[])
        .into_iter()
        .map(|arg| if arg == "context.md" { "-" } else { arg })
        .collect();
    let mut start = sandbox.atelier_as(ALICE, &args);
    start.stdin(fs::File::open(sandbox.path("context.md")).unwrap());
    stdout_of(start.output().unwrap());
    assert!(dispatcher.brief("01").contains(CONTEXT.trim()));

    sandbox.write("context.md", " \n");
    let error = dispatcher.fail("change", &[]);
    assert!(error.contains("no text"), "{error}");
    fs::remove_file(sandbox.path("context.md")).unwrap();
    let error = dispatcher.fail("change", &[]);
    assert!(error.contains("could not read the context"), "{error}");
}

#[test]
fn the_base_is_the_latest_remote_commit_and_the_checkout_stays_behind() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let pushed = dispatcher.site.push_from_elsewhere();
    dispatcher.site.write("README.md", "being edited\n");
    let before = dispatcher.site.state();
    assert_ne!(dispatcher.site.head(), pushed);

    let started = dispatcher.start("change", &[]);

    assert_eq!(started["base_commit"], *pushed);
    let tip = dispatcher
        .site
        .git(&["rev-parse", started["branch"].as_str().unwrap()]);
    assert_eq!(tip.trim(), pushed);
    let tracking = dispatcher.site.git(&["rev-parse", "origin/main"]);
    assert_eq!(tracking.trim(), pushed);
    assert_eq!(dispatcher.site.state(), before);
}

#[test]
fn a_locked_tracking_branch_does_not_stop_a_dispatch() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let pushed = dispatcher.site.push_from_elsewhere();
    dispatcher
        .site
        .write(".git/refs/remotes/origin/main.lock", "");

    let started = dispatcher.start("change", &[]);

    assert_eq!(started["base_commit"], *pushed);
}

#[test]
fn a_change_needs_a_ready_ticket_and_a_probe_a_draft_in_a_workstream() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::in_workstream(&sandbox);
    let error = dispatcher.refused("change", &[]);
    assert!(
        error.contains("needs a ticket that is ready") && error.contains("is draft"),
        "{error}"
    );
    assert_eq!(dispatcher.start("probe", &[])["kind"], "probe");
}

#[test]
fn a_dispatch_without_the_lease_is_refused() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let args = dispatcher.args("change", &[]);
    let error = sandbox.fail_as(BOB, &args);
    let holder = format!("leased by thread {ALICE}");
    assert!(error.contains(&holder), "{error}");
    let error = sandbox.fail(&args);
    assert!(error.contains("PASEO_AGENT_ID is not set"), "{error}");

    sandbox.succeed_as(ALICE, &["ticket", "release", &dispatcher.ticket]);
    let error = dispatcher.refused("change", &[]);
    assert!(error.contains("claim it first"), "{error}");
}

#[test]
fn a_host_at_its_cap_refuses_and_names_the_runs_with_slots() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let kinds = ["change", "probe", "change"];
    assert_eq!(kinds.len(), DEFAULT_CAP);
    let agents = kinds.map(|kind| {
        let started = dispatcher.start(kind, &[]);
        started["worker"]["agent"].as_str().unwrap().to_owned()
    });

    let commits = sandbox.commits();
    let error = dispatcher.fail("probe", &[]);
    for (number, agent) in ["01", "02", "03"].iter().zip(&agents) {
        let occupant = format!("{} (agent {agent})", dispatcher.run_id(number));
        assert!(error.contains(&occupant), "{error}");
    }
    assert_eq!(sandbox.commits(), commits);

    dispatcher.cap_workers_at(DEFAULT_CAP + 1);
    dispatcher.start("probe", &[]);
    let error = dispatcher.fail("probe", &[]);
    assert!(error.contains("at its cap of 4"), "{error}");
}

#[test]
fn a_host_with_a_cap_of_zero_takes_no_workers() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.cap_workers_at(0);
    let error = dispatcher.refused("change", &[]);
    assert!(error.contains("it takes no workers"), "{error}");
}

#[test]
fn a_slot_is_free_only_once_its_worker_is_known_to_be_gone() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.cap_workers_at(1);
    for gone in [Agent::Archived, Agent::Deleted] {
        let started = dispatcher.start("probe", &[]);
        let agent = started["worker"]["agent"].as_str().unwrap();
        sandbox.paseo.set(agent, Agent::Closed);
        dispatcher.fail("probe", &[]);
        sandbox.paseo.set(agent, gone);
    }
    dispatcher.start("probe", &[]);

    let run = format!("{}/runs/03", dispatcher.folder);
    let content = sandbox.read(&format!("{run}/run.json"));
    sandbox.write(&format!("{run}/run.json"), "{");
    let error = dispatcher.fail("probe", &[]);
    assert!(error.contains("03 (unreadable"), "{error}");
    sandbox.write(&format!("{run}/run.json"), &content);
    sandbox.write(&format!("{run}/report.json"), "{}");
    dispatcher.start("probe", &[]);
}

#[test]
fn a_worker_of_a_closed_ticket_still_holds_its_slot() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.cap_workers_at(1);
    dispatcher.start("change", &[]);
    sandbox.succeed_as(ALICE, &["ticket", "scrap", &dispatcher.ticket]);

    let other = sandbox.add("Next").id;
    sandbox.succeed(&["ticket", "ready", &other]);
    sandbox.succeed_as(ALICE, &["ticket", "claim", &other]);
    let args = ["run", "start", &other, "--kind", "change", "--repo", "site"];
    let args = [&args[..], &["--context", "context.md"]].concat();
    let error = sandbox.fail_as(ALICE, &args);
    assert!(error.contains(&dispatcher.run_id("01")), "{error}");
}

#[test]
fn dispatches_at_the_same_time_do_not_exceed_the_cap() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let pushed = dispatcher.site.push_from_elsewhere();
    let starts: Vec<_> = (0..AT_ONCE).map(|_| dispatcher.spawn("probe")).collect();
    let (started, refused): (Vec<_>, Vec<_>) = starts
        .into_iter()
        .map(|start| start.wait_with_output().unwrap())
        .partition(|output| output.status.success());
    assert_eq!(started.len(), DEFAULT_CAP);
    for output in refused {
        let error = stderr_of_refused(output);
        assert!(error.contains("at its cap of 3"), "{error}");
    }
    assert_eq!(sandbox.paseo.workspaces(), DEFAULT_CAP);
    assert_eq!(dispatcher.recorded("01")["base_commit"], *pushed);
}

#[test]
fn a_model_can_be_chosen_from_those_the_provider_has() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = "\n[worker]\nmodel = \"large\"\npermission_mode = \"auto\"\n";
    sandbox.write(SITE, &(sandbox.read(SITE) + worker));
    sandbox.succeed(&["commit", SITE]);
    let error = dispatcher.refused("change", &["--model", "tiny"]);
    assert!(
        error.contains("no model tiny") && error.contains("large, small"),
        "{error}"
    );

    let asked = |option| sandbox.paseo.option_of("run", option).unwrap();
    dispatcher.start("change", &[]);
    assert_eq!(
        (asked("--model"), asked("--mode")),
        ("large".into(), "auto".into())
    );
    dispatcher.start("change", &["--model", "small", "--permission-mode", "plan"]);
    assert_eq!(
        (asked("--model"), asked("--mode")),
        ("small".into(), "plan".into())
    );
}

#[test]
fn a_looser_permission_mode_than_the_configured_one_is_refused() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let error = dispatcher.refused("change", &["--permission-mode", "bypassPermissions"]);
    assert!(error.contains("as strict as auto"), "{error}");

    for (provider, mode, requested) in [
        ("claude", "permission_mode = \"plan\"\n", "default"),
        ("codex", "", "read-only"),
    ] {
        let settings = format!("[worker]\nprovider = \"{provider}\"\n{mode}");
        sandbox.write(STUDIO, &settings);
        let error = dispatcher.refused("change", &["--permission-mode", requested]);
        assert!(error.contains("not known to be as strict"), "{error}");
    }
    dispatcher.start("change", &["--permission-mode", "auto-review"]);
}

#[test]
fn a_dispatch_needs_the_checkout_at_its_place() {
    let sandbox = sandbox();
    let mut dispatcher = Dispatcher::ready(&sandbox);
    let place = sandbox.place("site");
    let place = place.to_str().unwrap();

    sandbox.write(HOST, "");
    let error = dispatcher.refused("change", &[]);
    assert!(
        error.contains(HOST) && error.contains("`checkout_root`"),
        "{error}"
    );
    sandbox.write(HOST, CHECKOUT_ROOT);

    let other = checkout_address("other");
    dispatcher
        .site
        .git(&["remote", "set-url", "origin", &other]);
    let error = dispatcher.refused("change", &[]);
    assert!(
        error.contains(place) && error.contains("another project"),
        "{error}"
    );

    dispatcher.site.move_to(&sandbox.place("elsewhere"));
    let error = dispatcher.refused("change", &[]);
    assert!(
        error.contains(place) && error.contains("does not exist"),
        "{error}"
    );
}

#[test]
fn a_provider_must_be_set_and_known() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.write(STUDIO, "");
    let error = dispatcher.refused("change", &[]);
    assert!(
        error.contains("no provider is set") && error.contains("atelier.toml"),
        "{error}"
    );
    sandbox.write(STUDIO, "[worker]\nprovider = \"other\"\n");
    let error = dispatcher.refused("change", &[]);
    assert!(error.contains("Unknown provider: other"), "{error}");
}

#[test]
fn a_dispatch_is_refused_while_the_plugin_is_not_running() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let listed = |enabled, status, error| {
        let plugin = json!({"id": "atelier", "enabled": enabled, "status": status, "error": error});
        json!([plugin])
    };
    for (plugins, explanation) in [
        (json!([]), "not installed"),
        (listed(false, "disabled", json!(null)), "it is disabled"),
        (
            listed(true, "disabled", json!(null)),
            "plugins are turned off",
        ),
        (listed(true, "failed", json!("boom")), "not loaded (boom)"),
        (listed(true, "failed", json!(null)), "not loaded"),
    ] {
        sandbox.paseo.list_plugins(&plugins);
        for kind in ["change", "probe"] {
            let error = dispatcher.refused(kind, &[]);
            assert!(
                error.contains("plugin, which is not running") && error.contains(explanation),
                "{explanation}: {error}"
            );
        }
        dispatcher.assert_nothing_left();
    }
    sandbox.paseo.fail_with(Fault::Refusing("plugin ls"));
    let error = dispatcher.refused("change", &[]);
    assert!(
        error.contains("The fake refuses: plugin-ls") && !error.contains("not running"),
        "{error}"
    );
}

#[test]
fn a_failed_step_is_undone_and_recorded() {
    for (fault, step) in [
        (Fault::Refusing("workspace create"), "create_worktree"),
        (Fault::GarbledAfter("workspace create"), "create_worktree"),
        (Fault::MisplacingBranches, "create_worktree"),
        (Fault::Refusing("run"), "start_worker"),
        (Fault::GarbledAfter("run"), "start_worker"),
    ] {
        let sandbox = sandbox();
        let dispatcher = Dispatcher::ready(&sandbox);
        sandbox.paseo.fail_with(fault);

        let error = dispatcher.fail("change", &[]);

        assert!(error.contains("could not"), "{fault:?}: {error}");
        assert!(!error.contains("left behind"), "{fault:?}: {error}");
        dispatcher.assert_nothing_left();
        let recorded = dispatcher.recorded("01");
        let end = &recorded["end"];
        assert_eq!(end["outcome"], "failed");
        assert_eq!(end["failed_dispatch"]["step"], step, "{fault:?}");
        assert_eq!(recorded["worker"], json!(null));
        let ended = json!({
            "time": end["at"],
            "kind": "run_ended",
            "run": dispatcher.run_id("01"),
            "outcome": "failed",
        });
        assert_eq!(dispatcher.run_events()[1..], [ended]);
        let folder = &dispatcher.folder;
        assert_eq!(
            sandbox.files_in_last_commit(),
            [
                format!("{folder}/history.jsonl"),
                format!("{folder}/runs/01/run.json"),
            ]
        );
    }
}

#[test]
fn a_worker_that_cannot_be_recorded_is_removed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.paseo.pause("run");
    let start = dispatcher.spawn("change");
    wait_until(|| sandbox.paseo.was_asked_to("run"));
    sandbox.refuse_commits();
    sandbox.paseo.resume("run");

    let error = stderr_of_refused(start.wait_with_output().unwrap());

    assert!(
        error.contains("could not record the worker") && error.contains("recorded either"),
        "{error}"
    );
    assert_eq!(sandbox.paseo.agents_in_workspaces().len(), 1);
    dispatcher.assert_nothing_left();
}

#[test]
fn what_could_not_be_removed_is_named() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.paseo.fail_with(Fault::Refusing("run"));
    sandbox
        .paseo
        .fail_with(Fault::Refusing("workspace archive"));
    let error = dispatcher.fail("change", &[]);
    let branch = dispatcher.branch("01");
    assert!(
        error.contains("left behind: the workspace wks_") && error.contains(&branch),
        "{error}"
    );
    let end = &dispatcher.recorded("01")["end"];
    let left = &end["failed_dispatch"]["left_behind"][0];
    assert_eq!(left["what"], "workspace");
    assert_eq!(left["branch"], *branch);
    assert!(dispatcher.branches().contains(&branch));
}

#[test]
fn a_directory_that_paseo_kept_is_named() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    sandbox.paseo.fail_with(Fault::Refusing("run"));
    sandbox.paseo.fail_with(Fault::KeepingDirectories);
    let error = dispatcher.fail("change", &[]);
    assert!(error.contains("left behind: the directory"), "{error}");
    let left = &dispatcher.recorded("01")["end"]["failed_dispatch"]["left_behind"];
    assert_eq!(left[0]["what"], "directory");
    assert_eq!(left[0]["reason"], "busy");
}

#[test]
fn a_branch_from_before_is_refused_and_kept() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let branch = dispatcher.branch("01");
    dispatcher.site.git(&["branch", &branch]);
    let error = dispatcher.refused("change", &[]);
    assert!(error.contains(&branch), "{error}");
    assert!(dispatcher.branches().contains(&branch));

    dispatcher.site.git(&["push", "--quiet", "origin", &branch]);
    dispatcher.site.git(&["branch", "--quiet", "-D", &branch]);
    dispatcher
        .site
        .git(&["update-ref", "-d", &format!("refs/remotes/origin/{branch}")]);
    let error = dispatcher.refused("change", &[]);
    assert!(error.contains(&branch), "{error}");
}

#[test]
fn a_second_dispatch_is_a_new_run_told_what_went_wrong() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.start("change", &[]);
    let first = dispatcher.brief("01");
    sandbox.succeed(&["ticket", "edit", &dispatcher.ticket, "--title", "Hide PRs"]);

    let wrong = "- It listed drafts.\n- Leave them out.";
    let started = dispatcher.start("change", &["--previous", wrong]);

    assert_eq!(started["id"], dispatcher.run_id("02"));
    let branch = format!("{}-hide-prs", dispatcher.run_id("02"));
    assert_eq!(started["branch"], *branch);
    assert_eq!(
        dispatcher.recorded("01")["branch"],
        *dispatcher.branch("01")
    );
    let brief = dispatcher.brief("02");
    assert!(
        brief.contains("What went wrong before") && brief.contains(wrong),
        "{brief}"
    );
    assert_eq!(dispatcher.brief("01"), first);
}

#[test]
fn a_dispatch_blocks_no_other_writer_and_is_incomplete_when_killed() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.cap_workers_at(1);
    sandbox.paseo.pause("workspace create");
    let mut start = dispatcher.spawn("change");
    wait_until(|| sandbox.paseo.was_asked_to("workspace create"));

    sandbox.succeed(&["ticket", "add", "Meanwhile"]);
    assert_eq!(start.try_wait().unwrap(), None);
    start.kill().unwrap();
    start.wait().unwrap();
    sandbox.paseo.resume("workspace create");

    let recorded = dispatcher.recorded("01");
    assert_eq!(
        (&recorded["worker"], &recorded["end"]),
        (&json!(null), &json!(null))
    );
    let error = dispatcher.fail("change", &[]);
    assert!(
        error.contains("01 (its dispatch has not finished)"),
        "{error}"
    );
}

#[test]
fn the_files_of_a_run_are_not_edited_by_hand() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    dispatcher.start("change", &[]);
    for file in ["run.json", "brief.md"] {
        let path = format!("{}/runs/01/{file}", dispatcher.folder);
        sandbox.write(&path, &(sandbox.read(&path) + " "));
        let error = sandbox.fail(&["commit", &path]);
        assert!(error.contains("only atelier writes"), "{error}");
    }
}

#[test]
fn only_the_local_host_has_settings_and_they_are_checked() {
    let sandbox = sandbox();
    sandbox.write(HOST, "worker_cap = \"many\"\n");
    let error = sandbox.fail(&["commit", HOST]);
    assert!(error.contains("worker_cap"), "{error}");
    let other = HOST.replace("local", "remote");
    sandbox.write(&other, "worker_cap = 1\n");
    let error = sandbox.fail(&["commit", &other]);
    assert!(error.contains("nor a file of settings"), "{error}");
}

fn wait_until(condition: impl Fn() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < PATIENCE, "it did not happen");
        thread::sleep(Duration::from_millis(5));
    }
}
