use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

use jiff::Timestamp;
use serde_json::Map;
use tempfile::TempDir;

use super::*;
use crate::domain::history::Kind;
use crate::domain::kind::BuiltIn;

const WRITERS: usize = 8;
const EVENTS_EACH: usize = 5;
const STUDIO: &str = "ATELIER_TEST_STUDIO";
const TICKET: &str = "ATELIER_TEST_TICKET";
const WRITER: &str = "ATELIER_TEST_WRITER";

struct Fixture {
    storage: Storage,
    id: ticket::Id,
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
        let (storage, _) = Storage::init(directory.path()).unwrap();
        let id: ticket::Id = "t-test".parse().unwrap();
        let args = ticket::CreateArgs {
            title: "Contended".parse().unwrap(),
            kind: BuiltIn::Bug.into(),
            priority: ticket::Priority::Normal,
            labels: BTreeSet::new(),
            repositories: BTreeSet::new(),
            body: String::new(),
        };
        let mut change = storage.begin().unwrap();
        change.save_ticket(Ticket::draft(id.clone(), Timestamp::now(), args));
        change.record(id.clone(), event(Kind::Created));
        change.commit("add").unwrap();
        drop(change);
        Self {
            storage,
            id,
            _directory: directory,
        }
    }

    fn history_file(&self) -> PathBuf {
        let path = self.storage.history(&self.id).unwrap().path;
        self.storage.root.join(path)
    }

    fn kinds(&self) -> Vec<String> {
        let stored = self.storage.history(&self.id).unwrap();
        assert!(stored.unreadable.is_empty());
        stored
            .events
            .iter()
            .map(|event| event.kind.to_string())
            .collect()
    }

    fn commit_all(&self) {
        let mut git = Command::new("git");
        git.current_dir(&self.storage.root)
            .args(["commit", "--quiet", "--all", "-m", "by hand"]);
        assert!(git.status().unwrap().success());
    }
}

fn event(kind: Kind) -> Event {
    Event {
        time: Timestamp::now(),
        kind,
    }
}

fn record(storage: &Storage, id: &ticket::Id, kind: &str) -> Result<(), Error> {
    let kind = Kind::Unknown {
        name: kind.to_owned(),
        details: Map::new(),
    };
    let mut change = storage.begin()?;
    change.record(id.clone(), event(kind));
    change.commit("record")
}

#[test]
fn appending_keeps_earlier_lines_byte_for_byte() {
    let fixture = Fixture::new();
    let file = fixture.history_file();
    let newer = r#"{ "kind":"teleported",  "time":"2020-01-01T00:00:00Z", "to":"moon" }"#;
    let before = fs::read_to_string(&file).unwrap() + newer + "\n";
    fs::write(&file, &before).unwrap();
    fixture.commit_all();

    record(&fixture.storage, &fixture.id, "later").unwrap();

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

    record(&fixture.storage, &fixture.id, "later").unwrap();

    assert_eq!(fixture.kinds(), ["created", "later"]);
}

#[test]
fn an_unreadable_history_is_named_and_not_appended_to() {
    let fixture = Fixture::new();
    let file = fixture.history_file();
    let broken = fs::read_to_string(&file).unwrap() + "{\n";
    fs::write(&file, &broken).unwrap();
    fixture.commit_all();

    let error = record(&fixture.storage, &fixture.id, "later").unwrap_err();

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

    let error = record(&fixture.storage, &fixture.id, "later").unwrap_err();

    assert!(matches!(error, Error::UncommittedChanges(_)));
    assert_eq!(fs::read_to_string(&file).unwrap(), edited);
}

#[test]
fn a_refused_commit_leaves_neither_the_change_nor_its_event() {
    let fixture = Fixture::new();
    let Fixture { storage, id, .. } = &fixture;
    let hook = storage.root.join(".git/hooks/pre-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();

    let mut change = storage.begin().unwrap();
    let mut stored = change.ticket(id).unwrap();
    let ticket_file = storage.root.join(&stored.path);
    let before = fs::read(&ticket_file).unwrap();
    stored.ticket.fields.priority = ticket::Priority::High;
    change.save_ticket(stored.ticket);
    change.record(id.clone(), event(Kind::Created));
    let refused = change.commit("refused");

    assert!(matches!(refused, Err(Error::Git(_))), "{refused:?}");
    assert_eq!(fs::read(&ticket_file).unwrap(), before);
    assert_eq!(fixture.kinds(), ["created"]);
}

#[test]
fn a_change_that_is_not_committed_writes_nothing() {
    let fixture = Fixture::new();
    let mut change = fixture.storage.begin().unwrap();
    let mut stored = change.ticket(&fixture.id).unwrap();
    stored.ticket.fields.status = ticket::Status::Scrapped;
    change.save_ticket(stored.ticket);
    change.record(fixture.id.clone(), event(Kind::Created));
    drop(change);

    let stored = fixture.storage.ticket(&fixture.id).unwrap();
    assert_eq!(stored.ticket.fields.status, ticket::Status::Draft);
    assert_eq!(fixture.kinds(), ["created"]);
}

#[test]
fn a_ticket_is_filed_by_its_status() {
    let fixture = Fixture::new();
    for (status, folder) in [
        (ticket::Status::Scrapped, "archive/inbox"),
        (ticket::Status::Draft, "inbox"),
    ] {
        let mut change = fixture.storage.begin().unwrap();
        let mut stored = change.ticket(&fixture.id).unwrap();
        stored.ticket.fields.status = status;
        change.save_ticket(stored.ticket);
        change.commit("file it").unwrap();
        drop(change);
        let stored = fixture.storage.ticket(&fixture.id).unwrap();
        assert!(stored.path.starts_with(folder), "{:?}", stored.path);
    }
}

#[test]
fn processes_changing_one_ticket_at_once_lose_and_duplicate_no_events() {
    let fixture = Fixture::new();
    let writers: Vec<_> = (0..WRITERS)
        .map(|writer| {
            Command::new(env::current_exe().unwrap())
                .args(["--ignored", "--exact"])
                .arg("storage::change::tests::write_events_as_a_child_process")
                .env(STUDIO, &fixture.storage.root)
                .env(TICKET, fixture.id.to_string())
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
    let storage = Storage::open(Path::new(&env::var(STUDIO).unwrap())).unwrap();
    let id = env::var(TICKET).unwrap().parse().unwrap();
    let writer = env::var(WRITER).unwrap();
    for event in 0..EVENTS_EACH {
        record(&storage, &id, &format!("{writer}-{event}")).unwrap();
    }
}
