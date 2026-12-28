use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use thiserror::Error;

const REPOSITORY_OVERRIDES: [&str; 5] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_PREFIX",
];

#[derive(Debug, Error)]
pub enum GitError {
    #[error("could not run git: {0}")]
    Start(#[from] io::Error),
    #[error("git {command} failed: {message}")]
    Failed { command: String, message: String },
}

#[derive(Debug)]
pub(crate) struct Git {
    directory: PathBuf,
}

impl Git {
    pub(crate) fn in_directory(directory: &Path) -> Self {
        Self {
            directory: directory.to_path_buf(),
        }
    }

    pub(crate) fn init(&self) -> Result<(), GitError> {
        self.run("init", &["--quiet"], &[]).map(drop)
    }

    pub(crate) fn top_level(&self) -> Result<PathBuf, GitError> {
        self.run("rev-parse", &["--show-toplevel"], &[])
            .map(|output| PathBuf::from(output.trim_end_matches('\n')))
    }

    pub(crate) fn common_directory(&self) -> Result<PathBuf, GitError> {
        self.run(
            "rev-parse",
            &["--path-format=absolute", "--git-common-dir"],
            &[],
        )
        .map(|output| PathBuf::from(output.trim_end_matches('\n')))
    }

    pub(crate) fn has_uncommitted_changes(&self, path: &Path) -> Result<bool, GitError> {
        self.run(
            "status",
            &["--porcelain", "--ignored", "--untracked-files=all"],
            &[path],
        )
        .map(|output| !output.is_empty())
    }

    pub(crate) fn has_unfinished_work_in(&self, folder: &Path) -> Result<bool, GitError> {
        self.run(
            "status",
            &["--porcelain", "--untracked-files=all"],
            &[folder],
        )
        .map(|output| !output.is_empty())
    }

    pub(crate) fn tracked_files(&self, folder: &Path) -> Result<Vec<PathBuf>, GitError> {
        self.run("ls-files", &["-z"], &[folder])
            .map(|output| output.split_terminator('\0').map(PathBuf::from).collect())
    }

    pub(crate) fn is_tracked(&self, path: &Path) -> Result<bool, GitError> {
        self.tracked_files(path).map(|files| !files.is_empty())
    }

    pub(crate) fn committed_content(&self, path: &Path) -> Result<String, GitError> {
        self.run("show", &[&format!("HEAD:{}", path.display())], &[])
    }

    pub(crate) fn commit_only(&self, paths: &[&Path], message: &str) -> Result<(), GitError> {
        let present: Vec<&Path> = paths
            .iter()
            .copied()
            .filter(|path| self.directory.join(path).exists())
            .collect();
        if !present.is_empty() {
            self.run("add", &["--intent-to-add"], &present)?;
        }
        self.run(
            "commit",
            &["--quiet", "--only", "--message", message],
            paths,
        )
        .map(drop)
    }

    pub(crate) fn forget(&self, paths: &[&Path]) -> Result<(), GitError> {
        self.run(
            "rm",
            &["--quiet", "--cached", "--force", "--ignore-unmatch"],
            paths,
        )
        .map(drop)
    }

    fn run(&self, command: &str, options: &[&str], paths: &[&Path]) -> Result<String, GitError> {
        let mut git = Command::new("git");
        for name in REPOSITORY_OVERRIDES {
            git.env_remove(name);
        }
        git.arg("-C")
            .arg(&self.directory)
            .arg("--literal-pathspecs")
            .arg(command)
            .args(options)
            .stdin(Stdio::null());
        if !paths.is_empty() {
            git.arg("--").args(paths);
        }
        let output = git.output()?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = match stderr.trim() {
            "" => output.status.to_string(),
            reported => reported.to_owned(),
        };
        Err(GitError::Failed {
            command: command.to_owned(),
            message,
        })
    }
}
