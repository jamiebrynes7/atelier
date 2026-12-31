use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::PathBuf;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::domain::history::Key;
use crate::domain::prompt::Wants;
use crate::domain::repository::Commit;
use crate::domain::{agent, run};
use crate::storage::Storage;
use crate::storage::error::{AtPath, Error};
use crate::storage::lock::Lock;

const FOLDER: &str = "atelier-waits";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "of", rename_all = "snake_case")]
pub(crate) enum Mark {
    Event(Key),
    ReportRefused {
        run: run::Id,
        time: Timestamp,
    },
    WorkerGone {
        run: run::Id,
    },
    #[serde(rename = "permission")]
    Prompt {
        run: run::Id,
        id: String,
    },
    PromptClosed {
        run: run::Id,
        id: String,
    },
    Conflict {
        run: run::Id,
        commit: Commit,
    },
}

impl Mark {
    pub(crate) fn prompt(run: &run::Id, id: &str) -> Self {
        Self::Prompt {
            run: run.clone(),
            id: id.to_owned(),
        }
    }

    pub(crate) fn prompt_closed(run: &run::Id, id: &str) -> Self {
        Self::PromptClosed {
            run: run.clone(),
            id: id.to_owned(),
        }
    }

    pub(crate) fn run(&self) -> Option<&run::Id> {
        match self {
            Self::Event(key) => key.run.as_ref(),
            Self::ReportRefused { run, .. }
            | Self::WorkerGone { run }
            | Self::Prompt { run, .. }
            | Self::PromptClosed { run, .. }
            | Self::Conflict { run, .. } => Some(run),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Notes {
    pub(crate) returned: BTreeSet<Mark>,
    #[serde(default)]
    pub(crate) seen_working: BTreeMap<run::Id, Timestamp>,
    #[serde(default)]
    pub(crate) seen_requests: BTreeSet<Key>,
    #[serde(default)]
    pub(crate) seen_prompts: BTreeMap<run::Id, Vec<SeenPrompt>>,
}

impl Notes {
    pub(crate) fn mark_returned(&mut self, mark: Mark) {
        match mark {
            Mark::PromptClosed { run, id } => {
                self.returned.remove(&Mark::prompt(&run, &id));
                if let Some(seen) = self.seen_prompts.get_mut(&run) {
                    seen.retain(|prompt| prompt.id != id);
                }
            }
            mark => {
                self.returned.insert(mark);
            }
        }
    }

    pub(crate) fn has_told_as_open(&self, request: &Key) -> bool {
        self.seen_requests.contains(request)
            && self.returned.contains(&Mark::Event(request.clone()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SeenPrompt {
    pub(crate) id: String,
    pub(crate) wants: Wants,
    pub(crate) reported_before: Option<Timestamp>,
}

#[derive(Debug)]
pub(crate) struct WaitFile {
    path: PathBuf,
    _lock: Lock,
}

impl Storage {
    pub(crate) fn wait_file(&self, thread: &agent::Id) -> Result<Option<WaitFile>, Error> {
        let folder = self.git.common_directory()?.join(FOLDER);
        let lock = Lock::try_take(&folder.join(format!("{thread}.lock")))?;
        Ok(lock.map(|lock| WaitFile {
            path: folder.join(format!("{thread}.json")),
            _lock: lock,
        }))
    }
}

impl WaitFile {
    pub(crate) fn read(&self) -> Result<Notes, Error> {
        match fs::read(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Notes::default()),
            content => {
                Ok(serde_json::from_slice(&content.at_path(&self.path)?).unwrap_or_default())
            }
        }
    }

    pub(crate) fn save(&self, notes: &Notes) -> Result<(), Error> {
        let draft = self.path.with_extension("tmp");
        let content = serde_json::to_vec_pretty(notes)?;
        fs::write(&draft, content).at_path(&draft)?;
        fs::rename(&draft, &self.path).at_path(&self.path)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_mark_that_was_stored_for_a_permission_is_read_as_one_for_a_prompt() {
        let run: run::Id = "t-8fd8-01".parse().unwrap();
        let stored = json!({"of": "permission", "run": run, "id": "one"});
        let mark: Mark = serde_json::from_value(stored.clone()).unwrap();
        let expected = Mark::Prompt {
            run,
            id: "one".to_owned(),
        };
        assert_eq!(mark, expected);
        assert_eq!(serde_json::to_value(mark).unwrap(), stored);
    }

    #[test]
    fn notes_from_before_closings_were_told_keep_their_marks() {
        let mark = json!({"of": "permission", "run": "t-8fd8-01", "id": "one"});
        let stored = json!({"returned": [mark], "seen_working": {}});
        let notes: Notes = serde_json::from_value(stored).unwrap();
        assert_eq!(notes.returned.len(), 1);
        assert!(notes.seen_requests.is_empty() && notes.seen_prompts.is_empty());
    }

    #[test]
    fn what_was_seen_open_is_read_as_it_was_stored() {
        let time = "2026-12-28T17:13:58.898Z";
        let question = json!({"answer": {"first": "Red?", "more": 1}});
        let stored = json!({
            "returned": [{"of": "permission", "run": "t-8fd8-01", "id": "one"}],
            "seen_working": {},
            "seen_requests": [{"kind": "request_opened", "run": "t-8fd8-01", "time": time}],
            "seen_prompts": {"t-8fd8-01": [
                {"id": "one", "wants": {"permission": {"tool": "Bash"}}, "reported_before": null},
                {"id": "two", "wants": question, "reported_before": time},
                {"id": "three", "wants": {"answer": null}, "reported_before": null},
            ]},
        });
        let notes: Notes = serde_json::from_value(stored.clone()).unwrap();
        assert_eq!(serde_json::to_value(notes).unwrap(), stored);
    }
}
