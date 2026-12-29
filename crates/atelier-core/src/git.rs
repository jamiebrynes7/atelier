use std::collections::BTreeMap;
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

    pub(crate) fn first_uncommitted_of(
        &self,
        paths: &[&Path],
    ) -> Result<Option<PathBuf>, GitError> {
        if paths.is_empty() {
            return Ok(None);
        }
        let options = [
            "--porcelain",
            "-z",
            "--no-renames",
            "--ignored",
            "--untracked-files=all",
        ];
        let output = self.run("status", &options, paths)?;
        let first = output.split_terminator('\0').next();
        Ok(first.and_then(|entry| entry.get(3..)).map(PathBuf::from))
    }

    pub(crate) fn origin_url(&self) -> Result<Option<String>, GitError> {
        self.line_if_any("config", &["--default", "", "--get", "remote.origin.url"])
    }

    pub(crate) fn origin_head(&self) -> Result<Option<String>, GitError> {
        let format = ["--format=%(symref:lstrip=3)", "refs/remotes/origin/HEAD"];
        self.line_if_any("for-each-ref", &format)
    }

    pub(crate) fn current_branch(&self) -> Result<Option<String>, GitError> {
        self.line_if_any("branch", &["--show-current"])
    }

    pub(crate) fn is_dirty(&self) -> Result<bool, GitError> {
        self.has_unfinished_work_in(Path::new("."))
    }

    pub(crate) fn fetch_from_origin(&self, branch: &str) -> Result<(), GitError> {
        let refspec = format!("+refs/heads/{branch}:refs/remotes/origin/{branch}");
        self.run("fetch", &["--quiet", "origin", &refspec], &[])
            .map(drop)
    }

    pub(crate) fn branches_on_origin(
        &self,
        patterns: &[&str],
    ) -> Result<BTreeMap<String, String>, GitError> {
        const HEADS: &str = "refs/heads/";
        let patterns: Vec<_> = patterns
            .iter()
            .map(|pattern| format!("{HEADS}{pattern}"))
            .collect();
        let mut options = vec!["--quiet", "origin"];
        options.extend(patterns.iter().map(String::as_str));
        let output = self.run("ls-remote", &options, &[])?;
        Ok(output
            .lines()
            .filter_map(|line| {
                let (commit, reference) = line.split_once('\t')?;
                let name = reference.strip_prefix(HEADS)?;
                Some((name.to_owned(), commit.to_owned()))
            })
            .collect())
    }

    pub(crate) fn fetch_without_updating_refs<'a>(
        &self,
        branches: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), GitError> {
        let references: Vec<_> = branches
            .into_iter()
            .map(|branch| format!("refs/heads/{branch}"))
            .collect();
        let mut options = vec!["--quiet", "--no-write-fetch-head", "--refmap=", "origin"];
        options.extend(references.iter().map(String::as_str));
        self.run("fetch", &options, &[]).map(drop)
    }

    pub(crate) fn is_part_of_any<'a>(
        &self,
        commit: &'a str,
        tips: impl IntoIterator<Item = &'a str>,
    ) -> Result<bool, GitError> {
        let mut options = vec!["--max-count=1", "--ignore-missing", commit, "--not"];
        options.extend(tips);
        self.line_if_any("rev-list", &options)
            .map(|outside| outside.is_none())
    }

    pub(crate) fn move_tracking_branch(&self, branch: &str, commit: &str) -> Result<(), GitError> {
        let reference = format!("refs/remotes/origin/{branch}");
        self.run("update-ref", &[&reference, commit], &[]).map(drop)
    }

    pub(crate) fn has_branch(&self, name: &str) -> Result<bool, GitError> {
        let reference = format!("refs/heads/{name}");
        self.line_if_any("for-each-ref", &["--count=1", &reference])
            .map(|found| found.is_some())
    }

    pub(crate) fn delete_branch(&self, name: &str) -> Result<(), GitError> {
        self.run("branch", &["--quiet", "-D", name], &[]).map(drop)
    }

    pub(crate) fn switch_to(&self, branch: &str) -> Result<(), GitError> {
        self.run(
            "switch",
            &["--quiet", "--no-guess", "--no-overwrite-ignore", branch],
            &[],
        )
        .map(drop)
    }

    pub(crate) fn switch_to_new(&self, branch: &str, commit: &str) -> Result<(), GitError> {
        let options = [
            "--quiet",
            "--no-track",
            "--no-overwrite-ignore",
            "--create",
            branch,
            commit,
        ];
        self.run("switch", &options, &[]).map(drop)
    }

    pub(crate) fn merge_base(&self, one: &str, other: &str) -> Result<String, GitError> {
        self.run("merge-base", &[one, other], &[])
            .map(|output| output.trim_end().to_owned())
    }

    pub(crate) fn commit_of(&self, reference: &str) -> Result<String, GitError> {
        let commit = format!("{reference}^{{commit}}");
        self.run("rev-parse", &["--verify", "--quiet", &commit], &[])
            .map(|output| output.trim_end().to_owned())
    }

    pub(crate) fn has_commits_beyond(&self, reference: &str) -> Result<bool, GitError> {
        let range = format!("{reference}..HEAD");
        self.line_if_any("rev-list", &["--max-count=1", &range])
            .map(|commit| commit.is_some())
    }

    pub(crate) fn fast_forward_to(&self, commit: &str) -> Result<(), GitError> {
        self.run("merge", &["--ff-only", "--quiet", commit], &[])
            .map(drop)
    }

    fn line_if_any(&self, command: &str, options: &[&str]) -> Result<Option<String>, GitError> {
        let output = self.run(command, options, &[])?;
        let line = output.trim_end_matches('\n');
        Ok((!line.is_empty()).then(|| line.to_owned()))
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
            .env("GIT_TERMINAL_PROMPT", "0")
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
