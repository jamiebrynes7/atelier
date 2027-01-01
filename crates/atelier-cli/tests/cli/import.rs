use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use crate::support::{CHECKOUT_ROOT, Checkout, HOST, Sandbox, checkout_address};

const PREVIEW: [&str; 4] = ["repository", "import", "site", "--preview"];
const IMPORT: [&str; 3] = ["repository", "import", "site"];

fn add_bean(checkout: &Checkout, id: &str, fields: &str, body: &str) {
    let archive = match fields.contains("scrapped") {
        true => "archive/",
        false => "",
    };
    let created = "created_at: 2026-11-30T12:45:31Z\nupdated_at: 2026-12-08T21:22:15Z";
    checkout.write(
        &format!(".beans/{archive}{id}--slug.md"),
        &format!("---\n# {id}\ntitle: 'Bean: {id}'\n{fields}\n{created}\n---\n\n{body}"),
    );
}

fn site(sandbox: &Sandbox) -> Checkout<'_> {
    let site = sandbox.add_repository("site");
    for (id, fields) in [
        (
            "site-open",
            "status: todo\ntype: epic\nblocked_by:\n    - site-task",
        ),
        ("site-shut", "status: completed\ntype: epic"),
        (
            "site-task",
            "status: in-progress\ntype: task\npriority: critical\nparent: site-open\nblocking:\n    - site-deep\ntags:\n    - manual",
        ),
        (
            "site-deep",
            "status: draft\ntype: bug\npriority: deferred\nparent: site-feat\nblocked_by:\n    - site-feat\n    - site-shut\n    - site-gone",
        ),
        (
            "site-feat",
            "status: completed\ntype: feature\nparent: site-open",
        ),
        ("site-late", "status: todo\ntype: task\nparent: site-shut"),
        (
            "site-past",
            "status: completed\ntype: task\nparent: site-shut",
        ),
        ("site-junk", "status: scrapped\ntype: task\npriority: low"),
    ] {
        let body =
            "Text.\n\n## Acceptance criteria\n\n- [ ] One.\n- [ ] Two.\n\n## Notes\n\nMore.\n";
        add_bean(&site, id, fields, body);
    }
    site
}

#[test]
fn beans_become_workstreams_and_tickets() {
    let sandbox = Sandbox::studio();
    let site = site(&sandbox);
    let before = site.state();
    sandbox.succeed(&IMPORT);
    assert_eq!(site.state(), before);
    assert!(sandbox.is_clean());

    let workstream = |id: &str| sandbox.json(&["workstream", "show", id]);
    let open = workstream("site-open");
    assert_eq!(open["status"], "open");
    assert_eq!(open["title"], "Bean: site-open");
    assert_eq!(open["created_at"], "2026-11-30T12:45:31Z");
    let body = open["body"].as_str().unwrap();
    assert!(body.starts_with("Text.\n") && body.contains("- [ ] One."));
    assert!(body.ends_with("## From beans\n\n- Blocked by: site-task\n"));
    assert_eq!(workstream("site-shut")["status"], "done");

    for (id, kind, status, home, priority, labels, blockers) in [
        (
            "site-task",
            json!("idea"),
            "draft",
            Some("site-open"),
            "high",
            json!(["manual", "task"]),
            json!([]),
        ),
        (
            "site-deep",
            json!("bug"),
            "draft",
            Some("site-open"),
            "low",
            json!(["bug"]),
            json!(["site-feat", "site-task"]),
        ),
        (
            "site-feat",
            json!("feature"),
            "done",
            Some("site-open"),
            "normal",
            json!(["feature"]),
            json!([]),
        ),
        (
            "site-late",
            json!("idea"),
            "draft",
            None,
            "normal",
            json!(["task"]),
            json!([]),
        ),
        (
            "site-past",
            Value::Null,
            "done",
            Some("site-shut"),
            "normal",
            json!(["task"]),
            json!([]),
        ),
        (
            "site-junk",
            Value::Null,
            "scrapped",
            None,
            "low",
            json!(["task"]),
            json!([]),
        ),
    ] {
        let ticket = sandbox.show(id);
        assert_eq!(ticket["kind"], kind, "{id}");
        assert_eq!(ticket["status"], status, "{id}");
        assert_eq!(ticket["workstream"], json!(home), "{id}");
        assert_eq!(ticket["priority"], priority, "{id}");
        assert_eq!(ticket["labels"], labels, "{id}");
        assert_eq!(ticket["blockers"], blockers, "{id}");
        assert_eq!(ticket["repositories"], json!(["site"]), "{id}");
        assert_eq!(ticket["created_at"], "2026-11-30T12:45:31Z");
        let is_archived = ticket["path"].as_str().unwrap().starts_with("archive/");
        assert_eq!(is_archived, status != "draft", "{id}");
        let history = sandbox.json(&["ticket", "history", id]);
        assert_eq!(history["events"][0]["kind"], "imported", "{id}");
        assert_eq!(history["events"][0]["repository"], "site", "{id}");
    }
}

#[test]
fn criteria_of_open_beans_move_to_fields_and_lost_links_to_the_body() {
    let sandbox = Sandbox::studio();
    let site = site(&sandbox);
    add_bean(
        &site,
        "site-part",
        "status: todo\ntype: task",
        "## Acceptance criteria\n\n- [x] Met.\n- [ ] Not met.\n",
    );
    let summary = sandbox.json(&IMPORT);
    assert_eq!(summary["criteria_moved"], 3);
    assert_eq!(summary["criteria_left"], json!(["site-part"]));

    let deep = sandbox.show("site-deep");
    assert_eq!(
        deep["criteria"]["items"],
        json!([{"id": "c1", "text": "One."}, {"id": "c2", "text": "Two."}])
    );
    assert_eq!(
        deep["body"],
        "Text.\n\n## Notes\n\nMore.\n\n## From beans\n\n- Parent: site-feat (feature)\n- Blocked by: site-gone (no such bean)\n- Blocked by: site-shut (epic)\n"
    );
    let late = sandbox.show("site-late")["body"].clone();
    assert!(
        late.as_str()
            .unwrap()
            .contains("- Parent: site-shut (epic)")
    );
    let past = sandbox.show("site-past");
    assert_eq!(past["criteria"]["items"], json!([]));
    assert!(
        past["body"]
            .as_str()
            .unwrap()
            .ends_with("- [ ] Two.\n\n## Notes\n\nMore.\n")
    );
    let part = sandbox.show("site-part");
    assert_eq!(part["criteria"]["items"], json!([]));
    assert!(part["body"].as_str().unwrap().contains("- [x] Met."));
}

#[test]
fn an_import_needs_the_checkout_at_its_place() {
    let sandbox = Sandbox::studio();
    let mut site = site(&sandbox);
    let commits = sandbox.commits();
    let place = sandbox.place("site");
    let place = place.to_str().unwrap();
    let refused = |parts: [&str; 2]| {
        for args in [&PREVIEW[..], &IMPORT] {
            let error = sandbox.fail(args);
            assert!(parts.iter().all(|part| error.contains(part)), "{error}");
        }
    };

    sandbox.write(HOST, "");
    refused([HOST, "`checkout_root`"]);
    sandbox.write(HOST, CHECKOUT_ROOT);
    site.git(&["remote", "set-url", "origin", &checkout_address("other")]);
    refused([place, "another project"]);
    site.move_to(&sandbox.place("elsewhere"));
    refused([place, "does not exist"]);
    assert_eq!(sandbox.commits(), commits);
}

#[test]
fn a_preview_prints_the_same_summary_and_writes_nothing() {
    let sandbox = Sandbox::studio();
    site(&sandbox);
    let commits = sandbox.commits();
    let preview = sandbox.json(&PREVIEW);
    let text = sandbox.succeed(&PREVIEW);
    assert_eq!(sandbox.commits(), commits);
    assert!(sandbox.is_clean());
    assert!(sandbox.listed(&["--archived"]).is_empty());
    assert_eq!(sandbox.json(&IMPORT), preview);
    assert_eq!(sandbox.commits(), commits + 1);

    assert_eq!(
        preview["workstreams"],
        json!([
            {"from": "todo", "to": "open", "count": 1},
            {"from": "completed", "to": "done", "count": 1},
        ])
    );
    assert_eq!(
        preview["priorities"][0],
        json!({"from": "critical", "to": "high", "count": 1})
    );
    assert_eq!(
        (&preview["in_workstreams"], &preview["in_inbox"]),
        (&json!(4), &json!(2))
    );
    for line in [
        "  completed to done: 2",
        "  deferred to low: 1",
        "  site-late: Parent: site-shut (epic)",
    ] {
        assert!(
            text.lines().any(|found| found == line),
            "{line} is missing from {text}"
        );
    }
}

#[test]
fn importing_again_adds_only_new_beans() {
    let sandbox = Sandbox::studio();
    let site = site(&sandbox);
    sandbox.succeed(&IMPORT);
    let commits = sandbox.commits();
    sandbox.succeed(&[
        "ticket",
        "edit",
        "site-task",
        "--title",
        "Renamed",
        "--remove-repo",
        "site",
    ]);
    let again = sandbox.json(&IMPORT);
    assert_eq!(again["already_imported"], 8);
    assert_eq!(again["tickets"], json!([]));
    assert_eq!(sandbox.commits(), commits + 1);

    add_bean(
        &site,
        "site-more",
        "status: todo\ntype: task\nparent: site-open",
        "",
    );
    sandbox.succeed(&["ticket", "scrap", "site-deep"]);
    sandbox.succeed(&["ticket", "scrap", "site-task"]);
    sandbox.succeed(&["workstream", "scrap", "site-open"]);
    sandbox.succeed(&IMPORT);
    assert_eq!(sandbox.show("site-task")["title"], "Renamed");
    assert_eq!(sandbox.show("site-task")["status"], "scrapped");
    assert_eq!(sandbox.show("site-more")["workstream"], Value::Null);
}

#[test]
fn an_id_of_something_else_stops_the_import() {
    let sandbox = Sandbox::studio();
    let site = site(&sandbox);
    let own = sandbox.add("Own").id;
    let workstream = sandbox.add_workstream("Own").id;
    let other = sandbox.add_repository("other");
    add_bean(&other, "site-task", "status: todo\ntype: task", "");
    sandbox.succeed(&["repository", "import", "other"]);
    add_bean(&site, &own, "status: todo\ntype: task", "");
    add_bean(&site, &workstream, "status: todo\ntype: epic", "");
    let commits = sandbox.commits();
    for args in [&IMPORT[..], &PREVIEW] {
        let error = sandbox.fail(args);
        for id in [&own, &workstream, "site-task"] {
            assert!(error.contains(id), "{error}");
        }
        assert!(!error.contains("site-deep"), "{error}");
    }
    assert_eq!(sandbox.commits(), commits);
    assert!(sandbox.is_clean());
}

#[test]
fn beans_that_cannot_be_imported_stop_it_by_name() {
    for (broken, reason) in [
        ("status: later\ntype: task", "later"),
        ("status: todo\ntype: task\ncolour: red", "colour"),
        ("status: todo\ntype: epic\nparent: site-feat", "do not nest"),
        (
            "status: todo\ntype: task\nblocked_by:\n    - site-more",
            "wait for each other",
        ),
        (
            "status: todo\ntype: task\nparent: site-more",
            "its own ancestor",
        ),
    ] {
        let sandbox = Sandbox::studio();
        let site = site(&sandbox);
        add_bean(&site, "site-more", broken, "");
        let commits = sandbox.commits();
        let error = sandbox.fail(&IMPORT);
        assert!(
            error.contains("site-more") && error.contains(reason),
            "{error}"
        );
        assert_eq!(sandbox.commits(), commits);
        assert!(sandbox.is_clean());
    }
}

#[test]
fn a_project_without_beans_has_nothing_to_import() {
    let sandbox = Sandbox::studio();
    sandbox.add_repository("site");
    let error = sandbox.fail(&IMPORT);
    assert!(error.contains("no .beans directory"), "{error}");
}

#[test]
#[ignore = "needs ATELIER_BEANS_PROJECTS, the paths of projects with beans, separated by colons"]
fn copies_of_real_beans_are_imported_in_full() {
    let projects = std::env::var("ATELIER_BEANS_PROJECTS").unwrap();
    for project in projects.split(':') {
        let sandbox = Sandbox::studio();
        let site = sandbox.add_repository("site");
        let mut source: BTreeMap<(bool, String), u64> = BTreeMap::new();
        copy_beans(
            &Path::new(project).join(".beans"),
            &site,
            ".beans",
            &mut source,
        );
        let summary = sandbox.json(&IMPORT);
        let mut imported = BTreeMap::new();
        for (key, is_epic) in [("workstreams", true), ("tickets", false)] {
            for row in summary[key].as_array().unwrap() {
                let from = row["from"].as_str().unwrap().to_owned();
                imported.insert((is_epic, from), row["count"].as_u64().unwrap());
            }
        }
        assert_eq!(imported, source, "{project}");

        let all = sandbox.json(&["ticket", "list", "--archived"]);
        let tickets = all["tickets"].as_array().unwrap().len() as u64;
        let beans = source.iter().filter(|((is_epic, _), _)| !is_epic);
        assert_eq!(tickets, beans.map(|(_, count)| count).sum::<u64>());
        assert_eq!(all["unreadable"], json!([]));
        assert!(sandbox.is_clean());
        let again = sandbox.json(&IMPORT);
        assert_eq!(
            again["already_imported"].as_u64(),
            Some(source.values().sum())
        );
    }
}

fn copy_beans(from: &Path, site: &Checkout, to: &str, counts: &mut BTreeMap<(bool, String), u64>) {
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        let to = format!("{to}/{name}");
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            copy_beans(&path, site, &to, counts);
            continue;
        }
        let content = fs::read_to_string(&path).unwrap();
        site.write(&to, &content);
        let field = |name: &str| {
            let line = content.lines().find_map(|line| line.strip_prefix(name));
            line.unwrap().trim().to_owned()
        };
        *counts
            .entry((field("type:") == "epic", field("status:")))
            .or_default() += 1;
    }
}
