use serde_json::Value;

use crate::dispatcher::{Dispatcher, sandbox};
use crate::github::HEAD;
use crate::worker::{PR, Worker, change};

fn contract() -> Value {
    let contract: Value =
        serde_json::from_str(include_str!("../../../../plugin/contract.json")).unwrap();
    contract["backlog"].clone()
}

#[test]
fn the_plugin_can_read_the_backlog_of_a_studio() {
    let expected = contract();
    let sandbox = sandbox();
    for (path, content) in expected["files"].as_object().unwrap() {
        sandbox.write(path, content.as_str().unwrap());
    }
    let show = |kind: &str| {
        let id = expected[kind]["id"].as_str().unwrap();
        sandbox.json(&[kind, "show", id])
    };
    assert_eq!(sandbox.json(&["ticket", "list"]), expected["tickets"]);
    assert_eq!(
        sandbox.json(&["workstream", "list"]),
        expected["workstreams"]
    );
    assert_eq!(show("ticket"), expected["ticket"]);
    let mut workstream = show("workstream");
    workstream.as_object_mut().unwrap().remove("tickets");
    assert_eq!(workstream, expected["workstream"]);
}

#[test]
fn a_kind_can_have_every_color_that_the_plugin_draws() {
    let sandbox = sandbox();
    let file = "kinds/rollout/config.toml";
    let help = sandbox.succeed(&["kind", "list", "--help"]);
    for color in contract()["colors"].as_array().unwrap() {
        assert!(help.contains(color.as_str().unwrap()), "{color}: {help}");
        let config = format!("description = \"a\"\ndelivers = \"answer\"\ncolor = {color}\n");
        sandbox.write(file, &config);
        sandbox.succeed(&["commit", file]);
        assert_eq!(&sandbox.json(&["kind", "show", "rollout"])["color"], color);
    }
    sandbox.write(
        file,
        "description = \"a\"\ndelivers = \"answer\"\ncolor = \"mauve\"\n",
    );
    let error = sandbox.fail(&["commit", file]);
    let colors = contract()["colors"].clone();
    let colors: Vec<String> = serde_json::from_value(colors).unwrap();
    assert!(error.contains(&colors.join(", ")), "{error}");
}

#[test]
fn reading_the_backlog_asks_nothing_of_github() {
    let sandbox = sandbox();
    let dispatcher = Dispatcher::ready(&sandbox);
    let worker = Worker::start(&dispatcher);
    sandbox.github.open(PR, HEAD);
    worker.reports(1, &change("completed"));
    worker.collect();
    let workstream = sandbox.show(&dispatcher.ticket)["workstream"].clone();
    let before = sandbox.github.calls();

    sandbox.succeed(&["ticket", "list"]);
    sandbox.succeed(&["workstream", "list"]);
    sandbox.succeed(&["kind", "list"]);
    sandbox.succeed(&["overview"]);
    sandbox.succeed(&["ticket", "show", &dispatcher.ticket]);
    sandbox.succeed(&["workstream", "show", workstream.as_str().unwrap()]);
    assert_eq!(sandbox.github.calls(), before);

    sandbox.succeed(&["ticket", "history", &dispatcher.ticket]);
    assert_ne!(sandbox.github.calls(), before);
}
