use crate::support::Sandbox;

#[test]
fn version_names_the_command_and_its_version() {
    assert_eq!(
        Sandbox::empty().succeed(&["--version"]),
        format!("atelier {}\n", env!("CARGO_PKG_VERSION"))
    );
}
