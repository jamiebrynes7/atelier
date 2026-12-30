use crate::dispatcher::{ALICE, sandbox};
use crate::paseo::Fault;

const REMINDER: &str = "atelier thread name";

#[test]
fn a_thread_names_itself_in_paseo() {
    let sandbox = sandbox();
    let longest = "é".repeat(40);
    for (given, name) in [
        ("  Import, then sort ", "Import, then sort"),
        (&longest, &longest),
    ] {
        let text = sandbox.succeed_as(ALICE, &["thread", "name", given]);
        assert!(text.contains(name), "{text}");
        assert_eq!(sandbox.paseo.name_of(ALICE).as_deref(), Some(name));
    }
    let json = sandbox.succeed_as(ALICE, &["thread", "name", "Board", "--json"]);
    let named: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(named, serde_json::json!({"thread": ALICE, "name": "Board"}));
}

#[test]
fn a_name_that_is_not_one_line_of_1_to_40_characters_is_refused() {
    let sandbox = sandbox();
    let too_long = "x".repeat(41);
    for name in ["", "   ", "two\nlines", "a\ttab", &too_long] {
        let output = sandbox.atelier_as(ALICE, &["thread", "name", name]);
        let output = { output }.output().unwrap();
        assert!(!output.status.success(), "{name:?}");
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("1 to 40 characters"), "{error}");
    }
    assert_eq!(sandbox.paseo.name_of(ALICE), None);
}

#[test]
fn a_name_needs_a_paseo_agent_and_a_paseo_that_answers() {
    let sandbox = sandbox();
    let args = ["thread", "name", "Board"];
    let error = sandbox.fail(&args);
    assert!(error.contains("PASEO_AGENT_ID is not set"), "{error}");
    sandbox.paseo.fail_with(Fault::Unreachable);
    let error = sandbox.fail_as(ALICE, &args);
    assert!(error.contains("Cannot reach the daemon"), "{error}");
}

#[test]
fn only_the_first_lease_of_a_thread_reminds_it_to_name_itself() {
    let sandbox = sandbox();
    let tickets = ["a", "b"].map(|title| {
        let id = sandbox.add(title).id;
        sandbox.succeed(&["ticket", "ready", &id]);
        id
    });
    let claim = |id: &str| {
        let args = ["ticket", "claim", id, "--json"];
        let output = sandbox.atelier_as(ALICE, &args).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap();
        String::from_utf8(output.stderr).unwrap()
    };
    let first = claim(&tickets[0]);
    assert!(first.contains(REMINDER) && first.contains("40"), "{first}");
    assert!(first.contains("leave it alone"), "{first}");
    assert_eq!(claim(&tickets[0]), "");
    sandbox.succeed_as(ALICE, &["ticket", "release", &tickets[0]]);
    assert_eq!(claim(&tickets[1]), "");
}
