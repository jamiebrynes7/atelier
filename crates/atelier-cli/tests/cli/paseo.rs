use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tempfile::TempDir;

use crate::support::make_executable;

pub const UPDATED_AT: &str = "2040-01-01T09:00:00Z";
pub const ARCHIVED_AT: &str = "2040-01-01T11:00:00Z";

const PROGRAM: &str = "paseo";
const SCRIPT: &str = include_str!("paseo.sh");

#[derive(Debug, Clone, Copy)]
pub enum Agent {
    Running,
    Failed,
    Idle,
    Closed,
    Archived,
    Deleted,
}

#[derive(Debug, Clone, Copy)]
pub enum Fault {
    Refusing(&'static str),
    GarbledAfter(&'static str),
    MisplacingBranches,
    KeepingDirectories,
    Vague,
    Unreachable,
    Garbled,
    Hanging,
    Missing,
}

pub struct Paseo {
    directory: TempDir,
}

impl Paseo {
    pub fn install() -> Self {
        let paseo = Self {
            directory: tempfile::tempdir().unwrap(),
        };
        for directory in [
            "agents",
            "bin",
            "chats",
            "labels",
            "messages",
            "names",
            "parents",
            "workspaces",
            "worktrees",
        ] {
            fs::create_dir(paseo.path(directory)).unwrap();
        }
        let git = search_directories()
            .map(|directory| directory.join("git"))
            .find(|git| git.is_file())
            .unwrap();
        symlink(git, paseo.path("bin/git")).unwrap();
        fs::write(paseo.program(), SCRIPT).unwrap();
        make_executable(&paseo.program());
        paseo.list_plugins(&json!([
            {"id": "beans", "enabled": false, "status": "disabled"},
            {"id": "atelier", "enabled": true, "status": "running"},
        ]));
        paseo
    }

    pub fn search_path(&self) -> OsString {
        let without_the_real_one =
            search_directories().filter(|directory| !directory.join(PROGRAM).exists());
        env::join_paths([self.path("bin")].into_iter().chain(without_the_real_one)).unwrap()
    }

    pub fn set(&self, id: &str, agent: Agent) {
        let path = self.path("agents").join(id);
        let status = match agent {
            Agent::Running => "running",
            Agent::Failed => "error",
            Agent::Idle => "idle",
            Agent::Closed | Agent::Archived => "closed",
            Agent::Deleted => return fs::remove_file(path).unwrap(),
        };
        let archived = matches!(agent, Agent::Archived);
        let inspected = json!({
            "Id": id,
            "Status": status,
            "Archived": archived,
            "ArchivedAt": archived.then_some(ARCHIVED_AT),
            "id": id,
            "status": status,
            "updatedAt": UPDATED_AT,
            "lastUserMessageAt": UPDATED_AT,
            "archivedAt": archived.then_some(ARCHIVED_AT),
            "workspaceId": null,
        });
        fs::write(path, inspected.to_string()).unwrap();
    }

    pub fn end_turn(&self, agent: &str) {
        self.change(agent, &json!({"Status": "idle", "status": "idle"}));
    }

    pub fn change(&self, agent: &str, changes: &Value) {
        let path = self.path("agents").join(agent);
        let mut known: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let changes = changes.as_object().unwrap().clone();
        known.as_object_mut().unwrap().extend(changes);
        fs::write(path, known.to_string()).unwrap();
    }

    pub fn log(&self, agent: &str, item: &Value) {
        self.append("chats", agent, item);
    }

    pub fn say(&self, agent: &str, author: &str, text: &str) {
        let item = json!({"type": format!("{author}_message"), "text": text});
        self.append("messages", agent, &item);
    }

    fn append(&self, chats: &str, agent: &str, item: &Value) {
        let path = self.path(chats).join(agent);
        let mut chat: Value = match fs::read(&path) {
            Ok(content) => serde_json::from_slice(&content).unwrap(),
            Err(_) => json!({"agentId": agent, "items": []}),
        };
        chat["items"].as_array_mut().unwrap().push(item.clone());
        fs::write(path, chat.to_string()).unwrap();
    }

    pub fn report_settings(&self, agent: &str, model: &str, mode: &str) {
        self.change(agent, &json!({"Model": model, "Mode": mode}));
    }

    pub fn list_plugins(&self, plugins: &Value) {
        fs::write(self.path("plugins"), plugins.to_string()).unwrap();
    }

    pub fn fail_with(&self, fault: Fault) {
        let marker = match fault {
            Fault::Refusing(command) => &marker("refusing", command),
            Fault::GarbledAfter(command) => &marker("garbled-after", command),
            Fault::MisplacingBranches => "misplacing",
            Fault::KeepingDirectories => "keeping",
            Fault::Vague => {
                let vague =
                    r#""Provider":"claude","Model":"-","Mode":"default","AvailableModes":null"#;
                return fs::write(self.path("vague"), vague).unwrap();
            }
            Fault::Unreachable => "unreachable",
            Fault::Garbled => "garbled",
            Fault::Hanging => "hanging",
            Fault::Missing => return fs::remove_file(self.program()).unwrap(),
        };
        fs::write(self.path(marker), "").unwrap();
    }

    pub fn recover_from(&self, fault: Fault) {
        let marker = match fault {
            Fault::Refusing(command) => marker("refusing", command),
            Fault::GarbledAfter(command) => marker("garbled-after", command),
            Fault::Unreachable => "unreachable".to_owned(),
            other => panic!("the fake does not recover from {other:?}"),
        };
        fs::remove_file(self.path(&marker)).unwrap();
    }

    pub fn pause(&self, command: &str) {
        fs::write(self.path(&marker("paused", command)), "").unwrap();
    }

    pub fn resume(&self, command: &str) {
        fs::remove_file(self.path(&marker("paused", command))).unwrap();
    }

    pub fn hold_next(&self, command: &str) {
        fs::write(self.path(&marker("hold", command)), "").unwrap();
    }

    pub fn is_holding(&self, command: &str) -> bool {
        self.path(&marker("held", command)).exists()
    }

    pub fn let_go(&self, command: &str) {
        fs::remove_file(self.path(&marker("held", command))).unwrap();
    }

    pub fn was_asked_to(&self, command: &str) -> bool {
        fs::read_to_string(self.path("calls"))
            .is_ok_and(|calls| calls.lines().any(|call| call.starts_with(command)))
    }

    pub fn option_of(&self, command: &str, option: &str) -> Option<String> {
        let arguments = self.path(&marker("arguments", command));
        let arguments = fs::read_to_string(arguments).unwrap();
        let mut arguments = arguments.split('\0');
        arguments.find(|argument| *argument == option)?;
        arguments.next().map(str::to_owned)
    }

    pub fn workspaces(&self) -> usize {
        fs::read_dir(self.path("workspaces")).unwrap().count()
    }

    pub fn add_workspace(&self, id: &str, directory: &Path) {
        let entry = json!({"workspaceId": id, "name": "Studio", "cwd": directory});
        let path = self.path("workspaces").join(id);
        fs::write(path, format!("{entry}\n")).unwrap();
    }

    pub fn workspace_of(&self, agent: &str) -> String {
        let inspected = fs::read(self.path("agents").join(agent)).unwrap();
        let inspected: Value = serde_json::from_slice(&inspected).unwrap();
        inspected["workspaceId"].as_str().unwrap().to_owned()
    }

    pub fn lose_workspace(&self, id: &str) {
        fs::remove_file(self.path("workspaces").join(id)).unwrap();
    }

    pub fn parent_of(&self, agent: &str) -> String {
        fs::read_to_string(self.path("parents").join(agent)).unwrap()
    }

    pub fn is_archived(&self, agent: &str) -> bool {
        let inspected = fs::read_to_string(self.path("agents").join(agent)).unwrap();
        inspected.contains(r#""Archived":true"#)
    }

    pub fn agents_in_workspaces(&self) -> Vec<String> {
        fs::read_dir(self.path("parents"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    pub fn inspections(&self) -> usize {
        let calls = fs::read_to_string(self.path("calls")).unwrap_or_default();
        let inspections = calls.lines().filter(|call| call.starts_with("inspect "));
        inspections.count()
    }

    pub fn labels_of(&self, agent: &str) -> BTreeMap<String, String> {
        let Ok(labels) = fs::read_dir(self.path("labels").join(agent)) else {
            return BTreeMap::new();
        };
        labels
            .map(|label| {
                let path = label.unwrap().path();
                let name = path.file_name().unwrap().to_str().unwrap().to_owned();
                (name, fs::read_to_string(path).unwrap())
            })
            .collect()
    }

    pub fn name_of(&self, agent: &str) -> Option<String> {
        fs::read_to_string(self.path("names").join(agent)).ok()
    }

    fn program(&self) -> PathBuf {
        self.path("bin").join(PROGRAM)
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.directory.path().join(relative)
    }
}

fn marker(kind: &str, command: &str) -> String {
    format!("{kind}-{}", command.replace(' ', "-"))
}

fn search_directories() -> impl Iterator<Item = PathBuf> {
    let path = env::var_os("PATH").unwrap();
    env::split_paths(&path).collect::<Vec<_>>().into_iter()
}
