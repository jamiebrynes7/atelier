use std::collections::BTreeSet;
use std::env;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use jiff::Timestamp;
use serde_json::Map;
use tempfile::TempDir;

use super::*;
use crate::domain::history;
use crate::domain::ticket;
use crate::studio::tickets::StoredTicket;

const WRITERS: usize = 8;
const EVENTS_EACH: usize = 5;
const STUDIO: &str = "ATELIER_TEST_STUDIO";
const TICKET: &str = "ATELIER_TEST_TICKET";
const WRITER: &str = "ATELIER_TEST_WRITER";

struct Fixture {
    studio: Studio,
    ticket: StoredTicket,
    _directory: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        for args in [
            &["init", "--quiet"][..],
            &["config", "user.name", "Test"],
            &["config", "user.email", "test@example.com"],
            &["config", "commit.gpgsign", "false"],
        ] {
            let mut git = Command::new("git");
            let status = git.current_dir(&directory).args(args).status().unwrap();
            assert!(status.success());
        }
        let (studio, _) = Studio::init(directory.path()).unwrap();
        let ticket = studio
            .add_ticket(ticket::CreateArgs {
                title: "Contended".parse().unwrap(),
                priority: ticket::Priority::Normal,
                labels: BTreeSet::new(),
                repositories: BTreeSet::new(),
                body: String::new(),
            })
            .unwrap();
        Self {
            studio,
            ticket,
            _directory: directory,
        }
    }

    fn id(&self) -> &ticket::Id {
        &self.ticket.ticket.fields.id
    }

    fn history_file(&self) -> PathBuf {
        let path = self.studio.history(self.id()).unwrap().path;
        self.studio.root.join(path)
    }

    fn kinds(&self) -> Vec<String> {
        let stored = self.studio.history(self.id()).unwrap();
        assert!(stored.history.unreadable.is_empty());
        stored
            .history
            .events
            .iter()
            .map(|event| event.kind.to_string())
            .collect()
    }

    fn commit_all(&self) {
        let mut git = Command::new("git");
        git.current_dir(&self.studio.root)
            .args(["commit", "--quiet", "--all", "-m", "by hand"]);
        assert!(git.status().unwrap().success());
    }
}

fn record(studio: &Studio, id: &ticket::Id, kind: &str) -> Result<(), StudioError> {
    let lock = studio.lock()?;
    let stored = studio.ticket(id)?;
    let event = history::Event {
        time: Timestamp::now(),
        kind: history::Kind::Unknown {
            name: kind.to_owned(),
            details: Map::new(),
        },
    };
    studio.commit_ticket(&lock, &stored, Some(event), kind)
}

#[test]
fn appending_keeps_earlier_lines_byte_for_byte() {
    let fixture = Fixture::new();
    let file = fixture.history_file();
    let newer = r#"{ "kind":"teleported",  "time":"2020-01-01T00:00:00Z", "to":"moon" }"#;
    let before = fs::read_to_string(&file).unwrap() + newer + "\n";
    fs::write(&file, &before).unwrap();
    fixture.commit_all();

    record(&fixture.studio, fixture.id(), "later").unwrap();

    assert!(fs::read_to_string(&file).unwrap().starts_with(&before));
    assert_eq!(fixture.kinds(), ["teleported", "created", "later"]);
}

#[test]
fn appending_starts_a_new_line_even_after_a_missing_line_break() {
    let fixture = Fixture::new();
    let file = fixture.history_file();
    let content = fs::read_to_string(&file).unwrap();
    fs::write(&file, content.trim_end()).unwrap();
    fixture.commit_all();

    record(&fixture.studio, fixture.id(), "later").unwrap();

    assert_eq!(fixture.kinds(), ["created", "later"]);
}

#[test]
fn an_unreadable_history_is_named_and_not_appended_to() {
    let fixture = Fixture::new();
    let file = fixture.history_file();
    let broken = fs::read_to_string(&file).unwrap() + "{\n";
    fs::write(&file, &broken).unwrap();
    fixture.commit_all();

    let error = record(&fixture.studio, fixture.id(), "later").unwrap_err();

    let message = error.to_string();
    assert!(message.contains("history.jsonl: line 2"), "{message}");
    assert_eq!(fs::read_to_string(&file).unwrap(), broken);
}

#[test]
fn uncommitted_changes_to_the_history_are_not_swept_in() {
    let fixture = Fixture::new();
    let file = fixture.history_file();
    let edited = fs::read_to_string(&file)
        .unwrap()
        .replace("created", "made");
    fs::write(&file, &edited).unwrap();

    let error = record(&fixture.studio, fixture.id(), "later").unwrap_err();

    assert!(matches!(error, StudioError::UncommittedChanges(_)));
    assert_eq!(fs::read_to_string(&file).unwrap(), edited);
}

#[test]
fn a_refused_commit_leaves_neither_the_change_nor_its_event() {
    let fixture = Fixture::new();
    let Fixture { studio, ticket, .. } = &fixture;
    let ticket_file = studio.root.join(&ticket.path);
    let before = fs::read(&ticket_file).unwrap();
    let hook = studio.root.join(".git/hooks/pre-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();

    let mut changed = studio.ticket(fixture.id()).unwrap();
    changed.ticket.fields.priority = ticket::Priority::High;
    let event = history::Event {
        time: Timestamp::now(),
        kind: history::Kind::Created,
    };
    let lock = studio.lock().unwrap();
    let refused = studio.commit_ticket(&lock, &changed, Some(event), "refused");

    assert!(matches!(refused, Err(StudioError::Git(_))), "{refused:?}");
    assert_eq!(fs::read(&ticket_file).unwrap(), before);
    assert_eq!(fixture.kinds(), ["created"]);
}

#[test]
fn processes_changing_one_ticket_at_once_lose_and_duplicate_no_events() {
    let fixture = Fixture::new();
    let writers: Vec<_> = (0..WRITERS)
        .map(|writer| {
            Command::new(env::current_exe().unwrap())
                .args(["--ignored", "--exact"])
                .arg("studio::history::tests::write_events_as_a_child_process")
                .env(STUDIO, &fixture.studio.root)
                .env(TICKET, fixture.id().to_string())
                .env(WRITER, writer.to_string())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut writer in writers {
        assert!(writer.wait().unwrap().success());
    }

    let mut kinds = fixture.kinds();
    kinds.sort();
    let mut expected: Vec<_> = (0..WRITERS)
        .flat_map(|writer| (0..EVENTS_EACH).map(move |event| format!("{writer}-{event}")))
        .chain(["created".to_owned()])
        .collect();
    expected.sort();
    assert_eq!(kinds, expected);
}

#[test]
#[ignore = "started by the test of concurrent processes"]
fn write_events_as_a_child_process() {
    let studio = Studio::open(Path::new(&env::var(STUDIO).unwrap())).unwrap();
    let id = env::var(TICKET).unwrap().parse().unwrap();
    let writer = env::var(WRITER).unwrap();
    for event in 0..EVENTS_EACH {
        record(&studio, &id, &format!("{writer}-{event}")).unwrap();
    }
}
