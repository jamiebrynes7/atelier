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
        Self::draft(sandbox, "feature")
    }

    fn draft(sandbox: &'a Sandbox, kind: &str) -> Self {
        let site = sandbox.add_repository("site");
        sandbox.write(STUDIO, "[worker]\nprovider = \"claude\"\n");
        sandbox.succeed(&["commit", STUDIO]);
        let workstream = sandbox.add_workstream("Board");
        let ticket = sandbox.add("Show stale PRs").id;
        sandbox.succeed(&["ticket", "criterion", "add", &ticket, "They are listed"]);
        sandbox.succeed(&["ticket", "edit", &ticket, "--kind", kind]);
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
        Self::in_workstream(sandbox).approved()
    }

    pub fn ready_probe(sandbox: &'a Sandbox) -> Self {
        Self::draft(sandbox, "probe").approved()
    }

    fn approved(self) -> Self {
        self.sandbox.succeed(&["ticket", "ready", &self.ticket]);
        self
    }

    pub fn another(&self) -> Self {
        self.another_of("feature")
    }

    pub fn another_of(&self, kind: &str) -> Self {
        let sandbox = self.sandbox;
        let ticket = sandbox.add("Show stale PRs").id;
        sandbox.succeed(&["ticket", "criterion", "add", &ticket, "They are listed"]);
        sandbox.succeed(&["ticket", "edit", &ticket, "--kind", kind]);
        sandbox.succeed(&["ticket", "ready", &ticket]);
        sandbox.succeed_as(ALICE, &["ticket", "claim", &ticket]);
        Self {
            sandbox,
            site: self.site.clone(),
            folder: format!("inbox/{ticket}"),
            ticket,
        }
    }

    pub fn write_kind(&self, kind: Option<&str>) {
        let path = format!("{}/ticket.md", self.folder);
        let content = self.sandbox.read(&path);
        let others = content.lines().filter(|line| !line.starts_with("kind: "));
        let mut lines: Vec<_> = others.map(str::to_owned).collect();
        lines.splice(1..1, kind.map(|kind| format!("kind: {kind}")));
        self.sandbox.write(&path, &(lines.join("\n") + "\n"));
        let commit = ["commit", "--quiet", "--all", "-m", "by hand"];
        self.sandbox.git(&commit);
    }

    pub fn other_repository(&self) -> String {
        let mut names = (1..).map(|number| format!("other-{number}"));
        let name = names
            .find(|name| !self.sandbox.place(name).exists())
            .unwrap();
        self.sandbox.add_repository(&name);
        name
    }

    pub fn args<'b>(&'b self, options: &[&'b str]) -> Vec<&'b str> {
        [self.args_in("site"), options.to_vec()].concat()
    }

    fn args_in<'b>(&'b self, repository: &'b str) -> Vec<&'b str> {
        let mut args = vec!["run", "start", &self.ticket];
        args.extend(["--repo", repository, "--context", "context.md"]);
        args
    }

    pub fn start_in(&self, repository: &str) -> Value {
        let args = [self.args_in(repository), vec!["--json"]].concat();
        serde_json::from_str(&self.sandbox.succeed_as(ALICE, &args)).unwrap()
    }

    pub fn start(&self, options: &[&str]) -> Value {
        let args = [self.args(options), vec!["--json"]].concat();
        serde_json::from_str(&self.sandbox.succeed_as(ALICE, &args)).unwrap()
    }

    pub fn refused(&self, options: &[&str]) -> String {
        let commits = self.sandbox.commits();
        let error = self.fail(options);
        assert_eq!(self.sandbox.commits(), commits);
        assert!(!self.sandbox.paseo.was_asked_to("workspace create"));
        error
    }

    pub fn fail(&self, options: &[&str]) -> String {
        self.sandbox.fail_as(ALICE, &self.args(options))
    }

    pub fn continuing<'b>(&self, run: &'b str, because: &'b str) -> Vec<&'b str> {
        let mut args = vec!["run", "continue", run, "--because", because];
        args.extend(["--context", "context.md"]);
        args
    }

    pub fn end(&self, number: &str, verdict: &str) -> Value {
        let run = self.run_id(number);
        let args = ["run", "end", &run, "--as", verdict, "--reason", "Enough"];
        let ended = self
            .sandbox
            .succeed_as(ALICE, &[&args[..], &["--json"]].concat());
        serde_json::from_str(&ended).unwrap()
    }

    pub fn status(&self) -> String {
        let shown = self.sandbox.show(&self.ticket);
        shown["status"].as_str().unwrap().to_owned()
    }

    pub fn spawn(&self) -> Child {
        self.sandbox
            .atelier_as(ALICE, &self.args(&[]))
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
        let mut events = self.sandbox.recorded_events(&self.ticket);
        events.retain(|event| event["kind"].as_str().unwrap().starts_with("run_"));
        events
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
