use crate::support::atelier;

#[test]
fn version_names_the_command_and_its_version() {
    let output = atelier(&["--version"]);

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("atelier {}\n", env!("CARGO_PKG_VERSION"))
    );
}
