use serde_json::{Value, json};

use crate::support::Sandbox;

const STUDIO: &str = "atelier.toml";

fn contract() -> Value {
    let contract = include_str!("../../../../plugin/contract.json");
    serde_json::from_str::<Value>(contract).unwrap()["capture"].take()
}

fn texts(list: &Value) -> Vec<&str> {
    let list = list.as_array().unwrap().iter();
    list.map(|text| text.as_str().unwrap()).collect()
}

#[test]
fn the_settings_of_a_studio_are_shown_with_the_fallbacks_for_capturing() {
    let sandbox = Sandbox::studio();
    for sample in contract()["settings"].as_array().unwrap() {
        sandbox.write(STUDIO, sample["file"].as_str().unwrap());
        let shown = sandbox.json(&["studio", "show"]);
        assert_eq!(shown, sample["printed"], "{}", sample["file"]);
    }
}

#[test]
fn the_settings_are_shown_as_text_by_table() {
    let sandbox = Sandbox::studio();
    let worker = "[worker]\nprovider = \"claude\"\nmodel = \"large\"\n";
    sandbox.write(STUDIO, &format!("{worker}\n[capture]\nmodel = \"small\"\n"));
    sandbox.succeed(&["commit", STUDIO]);
    assert!(sandbox.is_clean());
    assert_eq!(
        sandbox.succeed(&["studio", "show"]),
        "worker
  provider:        claude
  model:           large
  permission mode: not set
capture
  provider:        claude
  model:           small
"
    );
}

#[test]
fn an_unknown_setting_for_capturing_is_refused() {
    let sandbox = Sandbox::studio();
    sandbox.write(STUDIO, "[capture]\npermission_mode = \"auto\"\n");
    for args in [&["studio", "show"][..], &["commit", STUDIO]] {
        let error = sandbox.fail(args);
        assert!(
            error.contains(STUDIO) && error.contains("permission_mode"),
            "{error}"
        );
    }
}

#[test]
fn the_plugin_can_read_what_an_idea_is_filed_with_and_file_it() {
    let contract = contract();
    let sandbox = Sandbox::studio();
    for (path, content) in contract["kind_files"].as_object().unwrap() {
        sandbox.write(path, content.as_str().unwrap());
    }
    assert_eq!(sandbox.json(&["kind", "list"]), contract["kinds"]);

    let expected = contract["repositories"]["repositories"].as_array().unwrap();
    for repository in expected {
        sandbox.add_repository(repository["name"].as_str().unwrap());
    }
    let listed = sandbox.json(&["repository", "list"]);
    let names = |list: &Value| {
        let list = list.as_array().unwrap().iter();
        list.map(|item| item["name"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(&listed["repositories"]), names(&json!(expected)));

    let root = sandbox.path("");
    let args = texts(&contract["add"]);
    let args: Vec<_> = args
        .into_iter()
        .map(|arg| match arg {
            "/work/studio" => root.to_str().unwrap(),
            arg => arg,
        })
        .collect();
    let output = sandbox.atelier(&args).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let added: Value = serde_json::from_slice(&output.stdout).unwrap();
    for (field, value) in contract["added"].as_object().unwrap() {
        if field != "id" {
            assert_eq!(&added[field], value, "{field}");
        }
    }
    let shown = sandbox.show(added["id"].as_str().unwrap());
    assert_eq!(shown["body"], contract["added"]["body"]);
    assert_eq!(shown["workstream"], Value::Null);
}
