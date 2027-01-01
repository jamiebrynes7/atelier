use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};
use tempfile::TempDir;

use crate::github::GitHub;
use crate::paseo::Paseo;

pub const HOST: &str = "hosts/local/config.toml";
pub const CHECKOUT_ROOT: &str = "checkout_root = \"~/checkouts\"\n";

pub struct Sandbox {
    directory: TempDir,
    outside: TempDir,
    pub paseo: Paseo,
    pub github: GitHub,
}

impl Sandbox {
    pub fn empty() -> Self {
        Self {
            directory: tempfile::tempdir().unwrap(),
            outside: tempfile::tempdir().unwrap(),
            paseo: Paseo::install(),
            github: GitHub::install(),
        }
    }

    pub fn studio() -> Self {
        let sandbox = Self::empty();
        sandbox.succeed(&["studio", "init"]);
        sandbox.write(HOST, CHECKOUT_ROOT);
        sandbox.succeed(&["commit", HOST]);
        sandbox
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.directory.path().join(relative)
    }

    pub fn write(&self, relative: &str, content: &str) {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    pub fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.path(relative)).unwrap()
    }

    pub fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(self.directory.path())
            .stdin(Stdio::null())
            .env_remove("ATELIER_STUDIO")
            .env_remove("PASEO_AGENT_ID")
            .env_remove("DYLD_LIBRARY_PATH")
            .env("PATH", self.search_path())
            .env("HOME", self.outside.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CEILING_DIRECTORIES", env::temp_dir())
            .env("GIT_CONFIG_COUNT", "1")
            .env(
                "GIT_CONFIG_KEY_0",
                format!("url.{}/remotes/.insteadOf", self.outside.path().display()),
            )
            .env("GIT_CONFIG_VALUE_0", "git@github.com:")
            .envs([
                ("GIT_AUTHOR_NAME", "Test"),
                ("GIT_AUTHOR_EMAIL", "test@example.com"),
                ("GIT_COMMITTER_NAME", "Test"),
                ("GIT_COMMITTER_EMAIL", "test@example.com"),
            ]);
        command
    }

    fn search_path(&self) -> OsString {
        let paseo = self.paseo.search_path();
        env::join_paths(
            [self.github.programs()]
                .into_iter()
                .chain(env::split_paths(&paseo)),
        )
        .unwrap()
    }

    pub fn atelier(&self, args: &[&str]) -> Command {
        let mut command = self.command(env!("CARGO_BIN_EXE_atelier"));
        command.args(args);
        command
    }

    pub fn atelier_as(&self, thread: &str, args: &[&str]) -> Command {
        let mut command = self.atelier(args);
        command.env("PASEO_AGENT_ID", thread);
        command
    }

    pub fn succeed_as(&self, thread: &str, args: &[&str]) -> String {
        stdout_of(self.atelier_as(thread, args).output().unwrap())
    }

    pub fn fail_as(&self, thread: &str, args: &[&str]) -> String {
        stderr_of_refused(self.atelier_as(thread, args).output().unwrap())
    }

    pub fn succeed(&self, args: &[&str]) -> String {
        stdout_of(self.atelier(args).output().unwrap())
    }

    pub fn fail(&self, args: &[&str]) -> String {
        stderr_of_refused(self.atelier(args).output().unwrap())
    }

    pub fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.succeed(&[args, &["--json"]].concat())).unwrap()
    }

    pub fn add(&self, title: &str) -> AddedTicket {
        let ticket = self.json(&["ticket", "add", title, "--kind", "feature"]);
        AddedTicket {
            id: ticket["id"].as_str().unwrap().to_owned(),
            path: ticket["path"].as_str().unwrap().to_owned(),
        }
    }

    pub fn add_workstream(&self, title: &str) -> AddedWorkstream {
        let workstream = self.json(&["workstream", "add", title]);
        AddedWorkstream {
            id: workstream["id"].as_str().unwrap().to_owned(),
            path: workstream["path"].as_str().unwrap().to_owned(),
        }
    }

    pub fn show(&self, id: &str) -> Value {
        self.json(&["ticket", "show", id])
    }

    pub fn listed(&self, options: &[&str]) -> Vec<String> {
        let listing = self.json(&[&["ticket", "list"], options].concat());
        let tickets = listing["tickets"].as_array().unwrap();
        tickets
            .iter()
            .map(|ticket| ticket["id"].as_str().unwrap().to_owned())
            .collect()
    }

    pub fn recorded_events(&self, id: &str) -> Vec<Value> {
        let path = self.show(id)["path"].as_str().unwrap().to_owned();
        let history = self.read(&path.replace("ticket.md", "history.jsonl"));
        let mut events: Vec<Value> = history
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        events.sort_by_key(|event| event["time"].as_str().unwrap().to_owned());
        events
    }

    pub fn status_changes(&self, id: &str) -> Vec<(String, String)> {
        let history = self.json(&["ticket", "history", id]);
        let events = history["events"].as_array().unwrap();
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        events
            .iter()
            .filter(|event| event["kind"] == "status_changed")
            .map(|event| (text(&event["from"]), text(&event["to"])))
            .collect()
    }

    pub fn is_clean(&self) -> bool {
        self.git(&["status", "--porcelain"]).is_empty()
    }

    pub fn git(&self, args: &[&str]) -> String {
        stdout_of(self.command("git").args(args).output().unwrap())
    }

    pub fn place(&self, name: &str) -> PathBuf {
        let root = self.outside.path().join("checkouts");
        root.join("github.com/me").join(name)
    }

    pub fn checkout(&self, name: &str) -> Checkout<'_> {
        let remote = self.outside.path().join(format!("remotes/me/{name}.git"));
        let path = self.place(name);
        for (directory, options) in [(&remote, &["--bare"][..]), (&path, &[])] {
            let mut init = self.command("git");
            init.args(["init", "--quiet", "--initial-branch=main"])
                .args(options)
                .arg(directory);
            stdout_of(init.output().unwrap());
        }
        let checkout = Checkout {
            sandbox: self,
            path: path.canonicalize().unwrap(),
        };
        checkout.git(&["remote", "add", "origin", &checkout_address(name)]);
        checkout.commit("README.md", "first\n");
        checkout.git(&["push", "--quiet", "origin", "main"]);
        checkout.git(&["remote", "set-head", "origin", "main"]);
        checkout
    }

    pub fn add_repository(&self, name: &str) -> Checkout<'_> {
        let checkout = self.checkout(name);
        self.succeed(&["repository", "add", checkout.path()]);
        checkout
    }

    pub fn commits(&self) -> usize {
        self.git(&["rev-list", "--count", "HEAD"])
            .trim()
            .parse()
            .unwrap()
    }

    pub fn files_in_last_commit(&self) -> Vec<String> {
        self.git(&["show", "--format=", "--name-only", "HEAD"])
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub fn refuse_commits(&self) {
        let hook = self.path(".git/hooks/pre-commit");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(&hook, "#!/bin/sh\necho refused by the hook >&2\nexit 1\n").unwrap();
        make_executable(&hook);
    }
}

#[derive(Clone)]
pub struct Checkout<'a> {
    sandbox: &'a Sandbox,
    path: PathBuf,
}

impl Checkout<'_> {
    pub fn path(&self) -> &str {
        self.path.to_str().unwrap()
    }

    pub fn move_to(&mut self, place: &Path) {
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::rename(&self.path, place).unwrap();
        self.path = place.canonicalize().unwrap();
    }

    pub fn git(&self, args: &[&str]) -> String {
        let mut command = self.sandbox.command("git");
        stdout_of(command.current_dir(&self.path).args(args).output().unwrap())
    }

    pub fn write(&self, file: &str, content: &str) {
        let path = self.path.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    pub fn commit(&self, file: &str, content: &str) {
        self.write(file, content);
        self.git(&["add", file]);
        self.git(&["commit", "--quiet", "-m", "change"]);
    }

    pub fn push_from_elsewhere(&self) -> String {
        self.commit("pushed.md", "pushed\n");
        self.git(&["push", "--quiet", "origin", "HEAD:main"]);
        let pushed = self.head();
        self.git(&["reset", "--quiet", "--hard", "HEAD~1"]);
        self.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        pushed
    }

    pub fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).trim().to_owned()
    }

    pub fn state(&self) -> [String; 3] {
        [
            self.git(&["rev-parse", "--symbolic-full-name", "HEAD"]),
            self.head(),
            self.git(&["status", "--porcelain"]),
        ]
    }
}

pub fn checkout_address(name: &str) -> String {
    format!("git@github.com:me/{name}.git")
}

pub struct AddedTicket {
    pub id: String,
    pub path: String,
}

pub struct AddedWorkstream {
    pub id: String,
    pub path: String,
}

impl AddedWorkstream {
    pub fn folder(&self) -> &str {
        self.path.strip_suffix("/workstream.md").unwrap()
    }
}

impl AddedTicket {
    pub fn history_path(&self) -> String {
        self.path.replace("ticket.md", "history.jsonl")
    }
}

pub fn stdout_of(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

pub fn stderr_of_refused(output: Output) -> String {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
}

pub fn shape_of(value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            let shapes = fields.iter().map(|(key, value)| (key, shape_of(value)));
            json!(shapes.collect::<BTreeMap<_, _>>())
        }
        Value::Array(items) => json!(items.iter().map(shape_of).collect::<Vec<_>>()),
        Value::Null => json!("null"),
        Value::Bool(_) => json!("boolean"),
        Value::Number(_) => json!("number"),
        Value::String(_) => json!("string"),
    }
}

pub fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}
