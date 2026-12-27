use super::{
    commands::checked,
    test_api::{serve, Reply, Seen},
    Native,
};
use crate::core::{Backend, Runner};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::{
    fs,
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
};
use tempfile::TempDir;

fn fixture(script: &str) -> (TempDir, Native) {
    api_fixture(script, |_| Reply::status(500, "unexpected API request"))
}

fn api_fixture(
    script: &str,
    handler: impl Fn(&Seen) -> Reply + Send + 'static,
) -> (TempDir, Native) {
    let root = TempDir::new().unwrap();
    let gh = root.path().join("gh");
    fs::write(
        &gh,
        format!(
            "#!/bin/bash\nset -eu\ncd '{}'\nif [ \"$1\" = auth ]; then printf '%s\\n' \"$*\" >> token-reads; echo fixture-token; exit; fi\n{script}\n",
            root.path().display()
        ),
    )
    .unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    let native = Native::with_api_base(root.path().into(), gh, &serve(handler));
    (root, native)
}
#[test]
fn all_pages_are_used_for_name_and_identity_lookup() {
    let (root, native) = api_fixture("exit 1", |seen| {
        assert_eq!(seen.authorization, "token fixture-token");
        assert_eq!(seen.api_version, "2022-11-28");
        if seen.path.ends_with("page=1") {
            return Reply::json(
                json!({"runners":(0..100).map(|id|json!({"id":id})).collect::<Vec<_>>()}),
            );
        }
        Reply::json(json!({"runners":[{"id":101,"name":"last-page"}]}))
    });
    let result = native
        .api("GET", "/orgs/example/actions/runners?per_page=100", None)
        .unwrap();
    assert_eq!(result["runners"].as_array().unwrap().len(), 101);
    assert_eq!(result["runners"][100]["name"], "last-page");
    // Both pages reuse one token read from GitHub CLI.
    let reads = fs::read_to_string(root.path().join("token-reads")).unwrap();
    assert_eq!(reads, "auth token --hostname github.com\n");
}
#[test]
fn inaccessible_target_does_not_count_as_successful_deregistration() {
    let (_root, native) = api_fixture("exit 1", |_| {
        Reply::status(404, r#"{"message":"Not Found"}"#)
    });
    assert!(native
        .api("DELETE", "/repos/example/build/actions/runners/42", None)
        .unwrap_err()
        .to_string()
        .contains("permissions"));
}
#[test]
fn deletion_is_idempotent_only_after_an_authenticated_list() {
    let methods = Arc::new(Mutex::new(vec![]));
    let seen_methods = methods.clone();
    let (_root, native) = api_fixture("exit 1", move |seen| {
        seen_methods.lock().unwrap().push(seen.method.clone());
        Reply::json(json!({"runners":[]}))
    });
    native
        .api("DELETE", "/repos/example/build/actions/runners/42", None)
        .unwrap();
    assert_eq!(*methods.lock().unwrap(), ["GET"]);
}
#[test]
fn recovers_official_runner_identity_with_utf8_bom() {
    let (root, native) = fixture("exit 0");
    let path = root.path().join("actions-runner-1");
    fs::create_dir(&path).unwrap();
    let runner = Runner {
        id: 1,
        name: "fixture-1".into(),
        target: crate::core::Target::new("repo", "example/build").unwrap(),
        labels: vec![],
        path,
        version: None,
        github_id: None,
        enabled: false,
        phase: "registering".into(),
        error: None,
        deregistered: false,
        registration_attempted: true,
    };
    for prefix in ["\u{feff}", ""] {
        fs::write(runner.path.join(".runner"), format!("{}{}", prefix, r#"{"agentId":42,"agentName":"fixture-1","gitHubUrl":"https://github.com/example/build"}"#)).unwrap();
        assert_eq!(native.recover_registration(&runner).unwrap(), Some(42));
    }
}
#[test]
fn configuration_errors_redact_registration_tokens() {
    let (root, native) = api_fixture("exit 1", |seen| {
        assert_eq!(seen.method, "POST");
        assert!(seen.body.is_empty());
        Reply::json(json!({"token":"secret-fixture-token"}))
    });
    let path = root.path().join("actions-runner-1");
    fs::create_dir(&path).unwrap();
    fs::write(
        path.join("config.sh"),
        "#!/bin/bash\nprintf '%s' \"$ACTIONS_RUNNER_INPUT_TOKEN\"\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(path.join("config.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    let runner = Runner {
        id: 1,
        name: "fixture-1".into(),
        target: crate::core::Target::new("repo", "example/build").unwrap(),
        labels: vec![],
        path,
        version: None,
        github_id: None,
        enabled: false,
        phase: "registering".into(),
        error: None,
        deregistered: false,
        registration_attempted: true,
    };
    let error = native.configure(&runner).unwrap_err().to_string();
    assert!(error.contains("[redacted]"));
    assert!(!error.contains("secret-fixture-token"));
}
#[test]
fn the_runner_release_is_read_without_a_sign_in() {
    let (root, native) = api_fixture("exit 1", |seen| {
        assert_eq!(seen.path, "/repos/actions/runner/releases/latest");
        assert_eq!(seen.authorization, "");
        Reply::json(json!({"tag_name":"v2.999.0","assets":[]}))
    });
    fs::write(
        &native.gh,
        "#!/bin/sh\necho 'no oauth token found' >&2\nexit 1\n",
    )
    .unwrap();
    let runner = Runner {
        id: 1,
        name: "fixture-1".into(),
        target: crate::core::Target::new("repo", "example/build").unwrap(),
        labels: vec![],
        path: root.path().join("actions-runner-1"),
        version: None,
        github_id: None,
        enabled: false,
        phase: "downloading".into(),
        error: None,
        deregistered: false,
        registration_attempted: false,
    };
    // The fixture release lists no package, so this error means the release arrived.
    let error = native.prepare(&runner).unwrap_err().to_string();
    assert!(error.contains("unavailable for this Mac"));
}

/// A native adapter in the mode that `MACTIONS_TEST_GITHUB_PORT` selects. `gh` is the body of
/// its GitHub CLI, and the list holds the sign-in of each request the stand-in received.
fn stand_in_fixture(
    gh: &str,
    reply: impl Fn() -> Reply + Send + 'static,
) -> (TempDir, Native, Arc<Mutex<Vec<String>>>) {
    let root = TempDir::new().unwrap();
    let cli = root.path().join("gh");
    fs::write(&cli, format!("#!/bin/sh\n{gh}\n")).unwrap();
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
    let received = Arc::new(Mutex::new(vec![]));
    let record = received.clone();
    let base = serve(move |seen| {
        record.lock().unwrap().push(seen.authorization.clone());
        reply()
    });
    let mut native = Native::with_api_base(root.path().into(), cli, &base);
    native.api = super::api::Api::stand_in_on(base.rsplit(':').next().unwrap()).unwrap();
    (root, native, received)
}

/// A release that lists no package, so creation fails with "unavailable for this Mac" once
/// the release has arrived.
fn release_without_packages() -> Reply {
    Reply::json(json!({"tag_name":"v2.999.0","assets":[]}))
}

/// What `mactions create --registration-token` reports when creation fails.
fn token_creation_failure(root: &TempDir, native: Native) -> String {
    let manager = crate::core::Manager::new(root.path().into(), Arc::new(native)).unwrap();
    let request = crate::core::Create {
        kind: "repo".into(),
        target: "example/build".into(),
        prefix: "fixture".into(),
        labels: vec![],
        registration_token: Some("fixture-registration-token".into()),
    };
    manager.create(request).unwrap_err().to_string()
}

#[test]
fn a_stand_in_serves_the_runner_release_to_the_fixture_sign_in() {
    let (root, native, received) = stand_in_fixture("echo fixture-token", release_without_packages);
    let error = token_creation_failure(&root, native);
    assert!(error.contains("unavailable for this Mac"), "{error}");
    assert_eq!(*received.lock().unwrap(), ["token fixture-token"]);
}

#[test]
fn a_stand_in_serves_the_runner_release_to_a_signed_out_user() {
    let (root, native, received) = stand_in_fixture(
        "echo 'no oauth token found' >&2; exit 1",
        release_without_packages,
    );
    let error = token_creation_failure(&root, native);
    assert!(error.contains("unavailable for this Mac"), "{error}");
    assert_eq!(*received.lock().unwrap(), [""]);
}

#[test]
fn another_sign_in_stops_creation_before_any_request_to_a_stand_in() {
    let (root, native, received) =
        stand_in_fixture("echo another-sign-in", release_without_packages);
    let error = token_creation_failure(&root, native);
    // Not even the release lookup that needs no sign-in.
    assert_eq!(*received.lock().unwrap(), Vec::<String>::new());
    assert!(error.contains("MACTIONS_TEST_GITHUB_PORT"), "{error}");
    assert!(error.contains("Unset it to use GitHub"), "{error}");
}

#[test]
fn a_stand_in_sends_nothing_where_its_redirect_points() {
    let elsewhere = Arc::new(Mutex::new(vec![]));
    let record = elsewhere.clone();
    let target = serve(move |seen| {
        record.lock().unwrap().push(seen.path.clone());
        release_without_packages()
    });
    let (root, native, received) = stand_in_fixture("echo fixture-token", move || {
        Reply::status(302, "").header("Location", &format!("{target}/elsewhere"))
    });
    let error = token_creation_failure(&root, native);
    assert_eq!(*elsewhere.lock().unwrap(), Vec::<String>::new());
    assert!(error.contains("MACTIONS_TEST_GITHUB_PORT"), "{error}");
    assert!(error.contains("follows no redirect"), "{error}");
    // No lookup without a sign-in follows, so the stand-in was asked once.
    assert_eq!(*received.lock().unwrap(), ["token fixture-token"]);
}

#[test]
fn a_stand_in_is_asked_nothing_while_github_cli_takes_too_long() {
    let (root, mut native, received) = stand_in_fixture("exec sleep 30", release_without_packages);
    native.api.sign_in_wait = std::time::Duration::from_millis(200);
    let error = token_creation_failure(&root, native);
    assert_eq!(*received.lock().unwrap(), Vec::<String>::new());
    assert!(error.contains("MACTIONS_TEST_GITHUB_PORT"), "{error}");
    assert!(
        error.contains("did not say whether it is signed in"),
        "{error}"
    );
}

#[test]
fn a_stand_in_is_asked_nothing_when_github_cli_cannot_start() {
    let (root, native, received) = stand_in_fixture("echo fixture-token", release_without_packages);
    fs::remove_file(&native.gh).unwrap();
    let error = token_creation_failure(&root, native);
    assert_eq!(*received.lock().unwrap(), Vec::<String>::new());
    assert!(
        error.contains("did not say whether it is signed in"),
        "{error}"
    );
}

#[test]
fn a_stand_in_is_asked_nothing_when_github_cli_fails_unexpectedly() {
    // Another exit status, a signal, a success without a token, and output that is no token.
    for gh in ["exit 2", "kill -9 $$", "exit 0", "echo two words"] {
        let (root, native, received) = stand_in_fixture(gh, release_without_packages);
        let error = token_creation_failure(&root, native);
        assert_eq!(*received.lock().unwrap(), Vec::<String>::new(), "{gh}");
        assert!(
            error.contains("did not say whether it is signed in"),
            "{gh}: {error}"
        );
    }
}

#[test]
fn a_stand_in_that_fails_is_not_asked_again_without_a_sign_in() {
    // A 401 makes the transport reread the sign-in and ask once more with it.
    for (status, asked) in [(401, 2), (500, 1)] {
        let (root, native, received) =
            stand_in_fixture("echo fixture-token", move || Reply::status(status, "{}"));
        token_creation_failure(&root, native);
        assert_eq!(
            *received.lock().unwrap(),
            vec!["token fixture-token"; asked],
            "{status}"
        );
    }
}

#[test]
fn github_itself_serves_the_runner_release_after_any_sign_in_failure() {
    let (root, native) = api_fixture("exit 1", |seen| {
        assert_eq!(seen.authorization, "");
        release_without_packages()
    });
    fs::write(&native.gh, "#!/bin/sh\nexit 2\n").unwrap();
    let error = token_creation_failure(&root, native);
    assert!(error.contains("unavailable for this Mac"), "{error}");
}

/// The package that `prepare` looks for on this Mac, and a release that offers it with `digest`.
fn release_with_package(digest: &str) -> (String, serde_json::Value) {
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        _ => "x64",
    };
    let name = format!("actions-runner-osx-{arch}-2.999.0.tar.gz");
    let url = format!("https://github.com/actions/runner/releases/download/v2.999.0/{name}");
    let asset = json!({"name":name,"browser_download_url":url,"digest":format!("sha256:{digest}")});
    (name, json!({"tag_name":"v2.999.0","assets":[asset]}))
}

#[test]
fn a_stand_in_never_downloads_a_runner_package() {
    // First no package in the downloads folder, then one that the release's checksum rejects.
    for cached in [None, Some("another package")] {
        let (name, release) = release_with_package(&"0".repeat(64));
        let (root, native, received) =
            stand_in_fixture("echo fixture-token", move || Reply::json(&release));
        if let Some(contents) = cached {
            fs::create_dir(root.path().join("downloads")).unwrap();
            fs::write(root.path().join("downloads").join(&name), contents).unwrap();
        }
        let error = token_creation_failure(&root, native);
        assert!(error.contains("MACTIONS_TEST_GITHUB_PORT"), "{error}");
        assert!(error.contains("downloads no runner package"), "{error}");
        assert!(
            error.contains("unset the variable to use GitHub"),
            "{error}"
        );
        assert_eq!(*received.lock().unwrap(), ["token fixture-token"]);
    }
}

#[test]
fn a_stand_in_unpacks_a_cached_runner_package() {
    use sha2::{Digest, Sha256};
    let package = TempDir::new().unwrap();
    let config = package.path().join("config.sh");
    fs::write(
        &config,
        "#!/bin/sh\necho 'the cached package ran'\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(&config, fs::Permissions::from_mode(0o755)).unwrap();
    let archive = package.path().join("package.tar.gz");
    checked(
        Command::new("/usr/bin/tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(package.path())
            .arg("config.sh"),
        10,
    )
    .unwrap();
    let digest = format!("{:x}", Sha256::digest(fs::read(&archive).unwrap()));
    let (name, release) = release_with_package(&digest);
    let (root, native, _received) =
        stand_in_fixture("echo fixture-token", move || Reply::json(&release));
    fs::create_dir(root.path().join("downloads")).unwrap();
    fs::copy(&archive, root.path().join("downloads").join(&name)).unwrap();
    // The package's config.sh fails, so creation stops before it installs a service.
    let error = token_creation_failure(&root, native);
    assert!(error.contains("the cached package ran"), "{error}");
}

#[test]
fn a_redirect_from_github_is_followed() {
    let target = serve(|seen| {
        assert_eq!(seen.path, "/repositories/1");
        Reply::json(json!({"full_name":"example/renamed"}))
    });
    let (_root, native) = api_fixture("exit 1", move |_| {
        Reply::status(301, "").header("Location", &format!("{target}/repositories/1"))
    });
    let repository = native.api("GET", "/repos/example/build", None).unwrap();
    assert_eq!(repository["full_name"], "example/renamed");
}
#[test]
fn output_capture_is_bounded_without_blocking_the_child() {
    let result = checked(
        Command::new("/bin/sh").args(["-c", "yes fixture | head -c 3000000"]),
        10,
    )
    .unwrap();
    assert_eq!(result.len(), 2 * 1024 * 1024);
}

#[test]
fn job_log_downloads_exceed_management_cap_but_never_silently_truncate() {
    let (_root, native) = fixture("yes fixture | head -c 3000000");
    assert_eq!(
        native.job_logs("example/build", 70, None).unwrap().len(),
        3_000_000
    );
    let (_root, native) = fixture("yes fixture | head -c 17000000");
    let error = native
        .job_logs("example/build", 70, Some(1))
        .unwrap_err()
        .to_string();
    assert!(error.contains("16 MiB"));
    assert!(error.contains("complete log"));
    assert!(!error.contains("fixture"));
}

#[test]
fn log_download_failure_never_exposes_raw_cli_output() {
    let (_root, native) =
        fixture("echo 'private-output signed-download-url'; echo 'HTTP 403' >&2; exit 1");
    let error = native
        .job_logs("example/build", 70, None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Actions read permission"));
    assert!(!error.contains("private-output"));
    assert!(!error.contains("signed-download-url"));
}

#[test]
fn colored_job_logs_open_when_gh_requires_the_escape_sequence_flag() {
    let (_root, native) = fixture(
        r"case $* in
  *--allow-escape-sequences*) printf '\033[32mpassed\033[0m\n' ;;
  *) echo 'the response contains terminal escape sequences' >&2; exit 1 ;;
esac",
    );
    assert_eq!(
        native.job_logs("example/build", 70, None).unwrap(),
        "\u{1b}[32mpassed\u{1b}[0m\n"
    );
}

#[test]
fn colored_job_logs_open_when_gh_rejects_the_escape_sequence_flag() {
    let (_root, native) = fixture(
        r"case $* in
  *--allow-escape-sequences*) echo 'unknown flag: --allow-escape-sequences' >&2; exit 1 ;;
  *) printf '\033[32mpassed\033[0m\n' ;;
esac",
    );
    assert_eq!(
        native.job_logs("example/build", 70, None).unwrap(),
        "\u{1b}[32mpassed\u{1b}[0m\n"
    );
}

#[test]
fn missing_organization_scope_explains_how_to_authorize() {
    let (_root, native) = api_fixture("exit 1", |_| {
        Reply::status(
            403,
            r#"{"message":"Must have admin rights to Repository."}"#,
        )
        .header("X-Accepted-OAuth-Scopes", "admin:org")
        .header("X-OAuth-Scopes", "gist, repo")
    });
    let error = native
        .api("GET", "/orgs/example/actions/runners?per_page=100", None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("admin:org scope"));
    assert!(error.contains("gh auth refresh -h github.com -s admin:org"));
}

#[test]
fn step_fallback_isolates_and_removes_the_cli_archive_cache() {
    let (root, native) = fixture("printf '%s' \"$XDG_CACHE_HOME\" > cache-path\nprintf '%s' \"$*\" > arguments\nprintf 'archive' > \"$XDG_CACHE_HOME/private-log\"\nprintf 'Build\\tTests\\toutput\\n'");
    assert_eq!(
        native.step_log_fallback("example/build", 70, 2).unwrap(),
        "Build\tTests\toutput\n"
    );
    let cache = fs::read_to_string(root.path().join("cache-path")).unwrap();
    assert!(!Path::new(&cache).exists());
    let args = fs::read_to_string(root.path().join("arguments")).unwrap();
    assert!(args.contains("--attempt 2"));
}

#[test]
fn connection_reports_classic_oauth_scopes() {
    let (_root, native) = api_fixture("exit 1", |_| {
        Reply::json(json!({"login":"octo"})).header("X-OAuth-Scopes", "admin:org, gist, repo")
    });
    let (user, scopes) = native.user_with_scopes().unwrap();
    assert_eq!(user["login"], "octo");
    assert_eq!(scopes.unwrap(), ["admin:org", "gist", "repo"]);
}

#[test]
fn fine_grained_tokens_report_no_scope_list() {
    let (_root, native) = api_fixture("exit 1", |_| Reply::json(json!({"login":"octo"})));
    assert!(native.user_with_scopes().unwrap().1.is_none());
}

#[test]
fn rejected_cached_token_is_reread_once_before_reporting_sign_in() {
    let (root, native) = api_fixture("exit 1", |_| Reply::status(401, "{}"));
    let error = native
        .api("GET", "/user/orgs", None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("mactions auth login"));
    let reads = fs::read_to_string(root.path().join("token-reads")).unwrap();
    assert_eq!(reads.lines().count(), 2);
}

#[test]
fn missing_cli_sign_in_is_reported_without_a_request() {
    let (_root, native) = fixture("exit 1");
    fs::write(
        &native.gh,
        "#!/bin/sh\necho 'no oauth token found' >&2\nexit 1\n",
    )
    .unwrap();
    let error = native
        .api("GET", "/user/orgs", None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("mactions auth login"));
}
