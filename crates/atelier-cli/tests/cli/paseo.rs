use std::env;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use serde_json::json;
use tempfile::TempDir;

use crate::support::make_executable;

const PROGRAM: &str = "paseo";
const SCRIPT: &str = r#"#!/bin/sh
cd "$(dirname "$0")/.." || exit 70
echo "$*" >> calls
refuse() {
    echo "{\"error\":{\"code\":\"$1\",\"message\":\"$2\"}}" >&2
    exit 1
}
[ -f hanging ] && exec sleep 600
[ -f garbled ] && echo "what?" && exit 0
[ -f unreachable ] && refuse DAEMON_UNREACHABLE "Cannot reach the daemon"
[ "$1 $3" = "inspect --json" ] || refuse UNKNOWN_COMMAND "The fake does not know: $*"
[ -f "agents/$2" ] || refuse AGENT_NOT_FOUND "Agent not found: $2"
cat "agents/$2"
"#;

#[derive(Debug, Clone, Copy)]
pub enum Agent {
    Running,
    Idle,
    Closed,
    Archived,
    Deleted,
}

#[derive(Debug, Clone, Copy)]
pub enum Fault {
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
        fs::create_dir(paseo.path("agents")).unwrap();
        fs::create_dir(paseo.path("bin")).unwrap();
        let git = search_directories()
            .map(|directory| directory.join("git"))
            .find(|git| git.is_file())
            .unwrap();
        symlink(git, paseo.path("bin/git")).unwrap();
        fs::write(paseo.program(), SCRIPT).unwrap();
        make_executable(&paseo.program());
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
            Agent::Idle => "idle",
            Agent::Closed | Agent::Archived => "closed",
            Agent::Deleted => return fs::remove_file(path).unwrap(),
        };
        let archived = matches!(agent, Agent::Archived);
        let inspected = json!({
            "Id": id,
            "Status": status,
            "Archived": archived,
            "ArchivedAt": archived.then_some("2026-12-28T10:00:00.000Z"),
        });
        fs::write(path, inspected.to_string()).unwrap();
    }

    pub fn fail_with(&self, fault: Fault) {
        let marker = match fault {
            Fault::Unreachable => "unreachable",
            Fault::Garbled => "garbled",
            Fault::Hanging => "hanging",
            Fault::Missing => return fs::remove_file(self.program()).unwrap(),
        };
        fs::write(self.path(marker), "").unwrap();
    }

    pub fn calls(&self) -> usize {
        fs::read_to_string(self.path("calls")).map_or(0, |calls| calls.lines().count())
    }

    fn program(&self) -> PathBuf {
        self.path("bin").join(PROGRAM)
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.directory.path().join(relative)
    }
}

fn search_directories() -> impl Iterator<Item = PathBuf> {
    let path = env::var_os("PATH").unwrap();
    env::split_paths(&path).collect::<Vec<_>>().into_iter()
}
