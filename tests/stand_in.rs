//! `MACTIONS_TEST_GITHUB_PORT`, as the command line reads it.
use std::process::Command;

#[test]
fn a_value_that_is_not_a_port_stops_the_command() {
    let home = tempfile::tempdir().unwrap();
    for value in ["", "0", "65536", "example.com", "127.0.0.1:8080"] {
        let output = Command::new(env!("CARGO_BIN_EXE_mactions"))
            .arg("--data-dir")
            .arg(home.path().join("data"))
            .args(["list", "--local"])
            .env("HOME", home.path())
            .env("MACTIONS_TEST_GITHUB_PORT", value)
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        // Falling back to GitHub would print the runner list instead.
        assert_eq!(output.status.code(), Some(1), "{value:?}: {error}");
        assert!(output.stdout.is_empty(), "{value:?} listed runners");
        assert!(
            error.contains("MACTIONS_TEST_GITHUB_PORT must be a port number on this Mac"),
            "{value:?}: {error}"
        );
        assert!(
            error.contains("Unset it to use GitHub"),
            "{value:?}: {error}"
        );
    }
}
