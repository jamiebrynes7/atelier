use std::process::{Child, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::paseo::Agent;
use crate::support::{CHECKOUT_ROOT, Checkout, HOST, Sandbox};

pub const ALICE: &str = "9a41f4ab-21ec-4eee-b0b1-63dd7261e336";
pub const BOB: &str = "335fb2cc-3f0b-4cc3-9901-7c250cb8cbaa";
pub const STUDIO: &str = "atelier.toml";
pub const CONTEXT: &str = "Stale means older than a week.\n\n> Spec: list them oldest first.\n";
pub const PATIENCE: Duration = Duration::from_secs(60);

pub struct Dispatcher<'a> {
    pub sandbox: &'a Sandbox,
    pub site: Checkout<'a>,
    pub ticket: String,
    pub folder: String,
}

pub fn sandbox() -> Sandbox {
    let sandbox = Sandbox::studio();
    for thread in [ALICE, BOB] {
        sandbox.paseo.set(thread, Agent::Running);
    }
    sandbox
}

impl<'a> Dispatcher<'a> {
    pub fn in_workstream(sandbox: &'a Sandbox) -> Self {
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

    pub fn ready(sandbox: &'a Sandbox) -> Self {
        let dispatcher = Self::in_workstream(sandbox);
        sandbox.succeed(&["ticket", "ready", &dispatcher.ticket]);
        dispatcher
    }

    pub fn args<'b>(&'b self, kind: &'b str, options: &[&'b str]) -> Vec<&'b str> {
        [self.args_in("site", kind), options.to_vec()].concat()
    }

    fn args_in<'b>(&'b self, repository: &'b str, kind: &'b str) -> Vec<&'b str> {
        let mut args = vec!["run", "start", &self.ticket, "--kind", kind];
        args.extend(["--repo", repository, "--context", "context.md"]);
        args
    }

    pub fn start_in(&self, repository: &str, kind: &str) -> Value {
        let args = [self.args_in(repository, kind), vec!["--json"]].concat();
        serde_json::from_str(&self.sandbox.succeed_as(ALICE, &args)).unwrap()
    }

    pub fn start(&self, kind: &str, options: &[&str]) -> Value {
        let args = [self.args(kind, options), vec!["--json"]].concat();
        serde_json::from_str(&self.sandbox.succeed_as(ALICE, &args)).unwrap()
    }

    pub fn refused(&self, kind: &str, options: &[&str]) -> String {
        let commits = self.sandbox.commits();
        let error = self.fail(kind, options);
        assert_eq!(self.sandbox.commits(), commits);
        assert!(!self.sandbox.paseo.was_asked_to("workspace create"));
        error
    }

    pub fn fail(&self, kind: &str, options: &[&str]) -> String {
        self.sandbox.fail_as(ALICE, &self.args(kind, options))
    }

    pub fn spawn(&self, kind: &str) -> Child {
        self.sandbox
            .atelier_as(ALICE, &self.args(kind, &[]))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    pub fn run_id(&self, number: &str) -> String {
        format!("{}-{number}", self.ticket)
    }

    pub fn branch(&self, number: &str) -> String {
        format!("{}-show-stale-prs", self.run_id(number))
    }

    pub fn recorded(&self, number: &str) -> Value {
        let path = format!("{}/runs/{number}/run.json", self.folder);
        serde_json::from_str(&self.sandbox.read(&path)).unwrap()
    }

    pub fn brief(&self, number: &str) -> String {
        let path = format!("{}/runs/{number}/brief.md", self.folder);
        self.sandbox.read(&path)
    }

    pub fn run_events(&self) -> Vec<Value> {
        let history = self.sandbox.json(&["ticket", "history", &self.ticket]);
        let events = history["events"].as_array().unwrap().iter();
        events
            .filter(|event| event["kind"].as_str().unwrap().starts_with("run_"))
            .cloned()
            .collect()
    }

    pub fn branches(&self) -> String {
        self.site
            .git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])
    }

    pub fn assert_nothing_left(&self) {
        assert_eq!(self.branches(), "main\n");
        let worktrees = self.site.git(&["worktree", "list"]);
        assert_eq!(worktrees.lines().count(), 1, "{worktrees}");
        assert_eq!(self.sandbox.paseo.workspaces(), 0);
        for agent in self.sandbox.paseo.agents_in_workspaces() {
            assert!(self.sandbox.paseo.is_archived(&agent));
        }
    }

    pub fn cap_workers_at(&self, cap: usize) {
        let settings = format!("worker_cap = {cap}\n{CHECKOUT_ROOT}");
        self.sandbox.write(HOST, &settings);
        self.sandbox.succeed(&["commit", HOST]);
    }
}

pub fn wait_until(condition: impl Fn() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < PATIENCE, "it did not happen");
        thread::sleep(Duration::from_millis(5));
    }
}
