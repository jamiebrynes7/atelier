use std::fs;

use serde_json::{Value, json};

use crate::dispatcher::{ALICE, Dispatcher};
use crate::support::Sandbox;

pub const PR: &str = "https://github.com/me/site/pull/41";

pub struct Worker<'a> {
    pub dispatcher: &'a Dispatcher<'a>,
    pub number: String,
    pub agent: String,
}

impl<'a> Worker<'a> {
    pub fn start(dispatcher: &'a Dispatcher<'a>, kind: &str) -> Self {
        Self::start_in(dispatcher, "site", kind)
    }

    pub fn start_in(dispatcher: &'a Dispatcher<'a>, repository: &str, kind: &str) -> Self {
        Self::of(dispatcher, &dispatcher.start_in(repository, kind))
    }

    pub fn start_elsewhere(dispatcher: &'a Dispatcher<'a>, kind: &str) -> Self {
        Self::start_in(dispatcher, &dispatcher.other_repository(), kind)
    }

    pub fn of(dispatcher: &'a Dispatcher<'a>, started: &Value) -> Self {
        let id = started["id"].as_str().unwrap();
        Self {
            dispatcher,
            number: id.rsplit_once('-').unwrap().1.to_owned(),
            agent: started["worker"]["agent"].as_str().unwrap().to_owned(),
        }
    }

    fn sandbox(&self) -> &Sandbox {
        self.dispatcher.sandbox
    }

    pub fn id(&self) -> String {
        self.dispatcher.run_id(&self.number)
    }

    pub fn branch(&self) -> String {
        self.dispatcher.branch(&self.number)
    }

    pub fn workspace(&self) -> String {
        let run = self.show();
        run["worker"]["workspace"].as_str().unwrap().to_owned()
    }

    pub fn calls(&self, minute: u8, tool: &str, input: &Value) {
        let output = format!("Accepted at {}", time(minute));
        self.sandbox()
            .paseo
            .log(&self.agent, &call(tool, input, &output, "completed"));
    }

    pub fn reports(&self, minute: u8, report: &Value) {
        self.calls(minute, "atelier_report", report);
    }

    pub fn asks(&self, minute: u8, kind: &str, ask: &str, link: Option<&str>) {
        let mut input = json!({"kind": kind, "ask": ask});
        if let Some(link) = link {
            input["link"] = json!(link);
        }
        self.calls(minute, "atelier_request", &input);
    }

    pub fn abandon(&self) {
        self.sandbox().paseo.end_turn(&self.agent);
        self.dispatcher.end(&self.number, "abandoned");
    }

    pub fn continued(&self, because: &str, options: &[&str]) -> Self {
        let id = self.id();
        let args = [self.dispatcher.continuing(&id, because), options.to_vec()].concat();
        let args = [&args[..], &["--json"]].concat();
        let started = self.sandbox().succeed_as(ALICE, &args);
        Self::of(self.dispatcher, &serde_json::from_str(&started).unwrap())
    }

    pub fn worktree(&self) -> String {
        let listed = self.dispatcher.site.git(&["worktree", "list"]);
        let ticket = &self.dispatcher.ticket;
        let line = listed.lines().find(|line| line.contains(ticket.as_str()));
        line.unwrap().split_whitespace().next().unwrap().to_owned()
    }

    pub fn git(&self, args: &[&str]) -> String {
        let worktree = self.worktree();
        self.sandbox().git(&[&["-C", &worktree], args].concat())
    }

    pub fn commit(&self) -> String {
        self.git(&["commit", "--quiet", "--allow-empty", "-m", "work"]);
        self.git(&["rev-parse", "HEAD"]).trim().to_owned()
    }

    pub fn collect(&self) -> Value {
        self.sandbox().json(&["run", "collect", &self.id()])
    }

    pub fn show(&self) -> Value {
        self.sandbox().json(&["run", "show", &self.id()])
    }

    pub fn refused(&self) -> String {
        let commits = self.sandbox().commits();
        let error = self.sandbox().fail(&["run", "collect", &self.id()]);
        assert_eq!(self.sandbox().commits(), commits);
        error
    }

    pub fn path(&self, file: &str) -> String {
        format!("{}/runs/{}/{file}", self.dispatcher.folder, self.number)
    }

    pub fn saved(&self) -> Option<Value> {
        let path = self.sandbox().path(&self.path("report.json"));
        let content = fs::read(path).ok()?;
        Some(serde_json::from_slice(&content).unwrap())
    }

    pub fn events(&self) -> Vec<Value> {
        let ticket = &self.dispatcher.ticket;
        let mut events = self.sandbox().recorded_events(ticket);
        events.retain(|event| event["run"] == *self.id() && event["kind"] != "run_started");
        events
    }
}

pub fn time(minute: u8) -> String {
    format!("2040-01-01T10:{minute:02}:00.898Z")
}

pub fn call(tool: &str, input: &Value, output: &str, status: &str) -> Value {
    json!({
        "type": "tool_call",
        "callId": "toolu_1",
        "name": format!("mcp__paseo__{tool}"),
        "mcp": {"server": "paseo", "tool": tool},
        "detail": {"type": "unknown", "input": input, "output": {"output": output}},
        "status": status,
        "error": null,
    })
}

pub fn change(outcome: &str) -> Value {
    json!({
        "outcome": outcome,
        "pr": PR,
        "summary": "They are on the board",
        "criteria": [{"id": "c1", "met": true, "evidence": "The test `stale`"}],
        "decisions": ["Kept it small"],
        "follow_ups": [{"title": "Icons", "why_not_now": "They need a designer"}],
    })
}

pub fn probe(outcome: &str) -> Value {
    json!({
        "outcome": outcome,
        "answer": "Yes",
        "evidence": "I ran it",
        "recommendation": "Build it",
    })
}

pub fn at(minute: u8, mut report: Value) -> Value {
    report["reported_at"] = json!(time(minute));
    report
}
