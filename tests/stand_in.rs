//! `MACTIONS_TEST_GITHUB_PORT`, as the command line reads it.
use std::{fs, net::TcpListener, os::unix::fs::PermissionsExt, process::Command};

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

#[test]
fn github_cli_gets_a_placeholder_in_place_of_the_sign_in_that_it_stores() {
    let home = tempfile::tempdir().unwrap();
    // The binary prefers the GitHub CLI in `libexec` beside it. Like a real one, this one answers
    // with the token that its environment names. It also notes that token.
    let app = home.path().join("app");
    fs::create_dir_all(app.join("libexec")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_mactions"), app.join("mactions")).unwrap();
    let gh = app.join("libexec/gh");
    fs::write(
        &gh,
        "#!/bin/sh\necho \"$GH_TOKEN\" > \"$0.token\"\necho \"$GH_TOKEN\"\n",
    )
    .unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    let stand_in = TcpListener::bind("127.0.0.1:0").unwrap();
    stand_in.set_nonblocking(true).unwrap();
    let port = stand_in.local_addr().unwrap().port();
    let output = Command::new(app.join("mactions"))
        .arg("--data-dir")
        .arg(home.path().join("data"))
        .args(["create", "repo", "example/build", "--prefix", "fixture"])
        .args(["--registration-token", "fixture-registration-token"])
        .env("HOME", home.path())
        .env("GH_TOKEN", "the-token-of-the-caller")
        .env("MACTIONS_TEST_GITHUB_PORT", port.to_string())
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{error}");
    let token = fs::read_to_string(app.join("libexec/gh.token")).unwrap();
    assert_eq!(token, "stand-in-placeholder\n");
    // What GitHub CLI answered is refused like any other sign-in, and nothing reaches the stand-in.
    assert!(error.contains("never sends it a real sign-in"), "{error}");
    assert!(stand_in.accept().is_err(), "the stand-in was asked");
}
