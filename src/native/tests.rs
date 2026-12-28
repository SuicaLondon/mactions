use super::{
    commands::checked,
    masking::{generic, Identity, HOOK_VARIABLE},
    test_api::{serve, Reply, Seen},
    Native,
};
use crate::core::{Backend, Runner};
use serde_json::json;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::{
    fs,
    path::{Path, PathBuf},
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

/// Writes the GitHub CLI of a stand-in fixture. Each run adds a line to `gh.reads`.
fn github_cli(root: &TempDir, body: &str) {
    let gh = root.path().join("gh");
    fs::write(&gh, format!("#!/bin/sh\necho >> \"$0.reads\"\n{body}\n")).unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A manager in the mode that `MACTIONS_TEST_GITHUB_PORT` selects. `gh` is the body of its GitHub
/// CLI, and the list holds the sign-in of each request the stand-in received.
fn stand_in_fixture(
    gh: &str,
    reply: impl Fn() -> Reply + Send + 'static,
) -> (TempDir, crate::core::Manager, Arc<Mutex<Vec<String>>>) {
    let root = TempDir::new().unwrap();
    github_cli(&root, gh);
    let received = Arc::new(Mutex::new(vec![]));
    let record = received.clone();
    let base = serve(move |seen| {
        record.lock().unwrap().push(seen.authorization.clone());
        reply()
    });
    let mut native = Native::with_api_base(root.path().into(), root.path().join("gh"), &base);
    native.api = super::api::Api::stand_in_on(base.rsplit(':').next().unwrap()).unwrap();
    let manager = crate::core::Manager::new(root.path().into(), Arc::new(native)).unwrap();
    (root, manager, received)
}

/// A release that lists no package, so creation fails with "unavailable for this Mac" once
/// the release has arrived.
fn release_without_packages() -> Reply {
    Reply::json(json!({"tag_name":"v2.999.0","assets":[]}))
}

/// What `mactions create --registration-token` reports when creation fails.
fn creation_failure(manager: &crate::core::Manager) -> String {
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
    let (_root, manager, received) =
        stand_in_fixture("echo fixture-token", release_without_packages);
    let error = creation_failure(&manager);
    assert!(error.contains("unavailable for this Mac"), "{error}");
    assert_eq!(*received.lock().unwrap(), ["token fixture-token"]);
}

#[test]
fn a_stand_in_serves_the_runner_release_to_a_signed_out_fixture() {
    let (_root, manager, received) =
        stand_in_fixture("echo fixture-signed-out", release_without_packages);
    let error = creation_failure(&manager);
    assert!(error.contains("unavailable for this Mac"), "{error}");
    assert_eq!(*received.lock().unwrap(), [""]);
}

#[test]
fn a_signed_out_fixture_asks_a_stand_in_for_nothing_that_needs_a_sign_in() {
    let (_root, manager, received) =
        stand_in_fixture("echo fixture-signed-out", release_without_packages);
    let connection = crate::github::connection(&manager);
    assert_eq!(connection["state"], "disconnected", "{connection}");
    assert_eq!(*received.lock().unwrap(), Vec::<String>::new());
}

#[test]
fn another_sign_in_stops_creation_before_any_request_to_a_stand_in() {
    let (_root, manager, received) =
        stand_in_fixture("echo another-sign-in", release_without_packages);
    let error = creation_failure(&manager);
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
    let (_root, manager, received) = stand_in_fixture("echo fixture-token", move || {
        Reply::status(302, "").header("Location", &format!("{target}/elsewhere"))
    });
    let error = creation_failure(&manager);
    assert_eq!(*elsewhere.lock().unwrap(), Vec::<String>::new());
    assert!(error.contains("MACTIONS_TEST_GITHUB_PORT"), "{error}");
    assert!(error.contains("follows no redirect"), "{error}");
    // No lookup without a sign-in follows, so the stand-in was asked once.
    assert_eq!(*received.lock().unwrap(), ["token fixture-token"]);
}

#[test]
fn a_stand_in_is_asked_nothing_when_github_cli_fails() {
    let failures = [
        // A real GitHub CLI without a sign-in. It exits with status 1 after any other failure
        // too, such as a configuration that it cannot read or a sign-in that it cannot renew.
        "echo 'no oauth token found for github.com' >&2; exit 1",
        "echo 'the configuration cannot be read' >&2; exit 1",
        "echo 'the sign-in could not be renewed' >&2; exit 1",
        // The signed-out answer counts only from a GitHub CLI that succeeds.
        "echo fixture-signed-out; exit 1",
        "exit 2",
        "exit 4",
        "kill -9 $$",
        // A success without a token, and output that is no token.
        "exit 0",
        "echo two words",
        "echo fixture-token; echo fixture-signed-out",
    ];
    for gh in failures {
        let (_root, manager, received) = stand_in_fixture(gh, release_without_packages);
        let error = creation_failure(&manager);
        assert_eq!(*received.lock().unwrap(), Vec::<String>::new(), "{gh}");
        assert!(error.contains("MACTIONS_TEST_GITHUB_PORT"), "{gh}: {error}");
        assert!(error.contains("did not return a sign-in"), "{gh}: {error}");
    }
}

#[test]
fn a_stand_in_is_asked_nothing_when_github_cli_cannot_start() {
    let (root, manager, received) =
        stand_in_fixture("echo fixture-token", release_without_packages);
    fs::remove_file(root.path().join("gh")).unwrap();
    let error = creation_failure(&manager);
    assert_eq!(*received.lock().unwrap(), Vec::<String>::new());
    assert!(error.contains("MACTIONS_TEST_GITHUB_PORT"), "{error}");
}

#[test]
fn a_stand_in_is_asked_nothing_while_github_cli_takes_too_long() {
    // The wait for GitHub CLI is 15 seconds, so this test takes that long. Its two cases wait
    // side by side: nothing cached, and the fixture sign-in cached by
    // an earlier request.
    std::thread::scope(|scope| {
        for cached in [false, true] {
            scope.spawn(move || {
                let (root, manager, received) =
                    stand_in_fixture("echo fixture-token", release_without_packages);
                if cached {
                    manager.backend.api("GET", "/user", None).unwrap();
                }
                github_cli(&root, "exec sleep 20");
                let error = creation_failure(&manager);
                let asked = vec!["token fixture-token"; usize::from(cached)];
                assert_eq!(*received.lock().unwrap(), asked, "cached: {cached}");
                assert!(error.contains("MACTIONS_TEST_GITHUB_PORT"), "{error}");
            });
        }
    });
}

#[test]
fn a_stand_in_that_fails_is_asked_once() {
    // Not again with a sign-in read anew, as GitHub is after a 401, and not without one.
    let sign_ins = [
        ("echo fixture-token", "token fixture-token"),
        ("echo fixture-signed-out", ""),
    ];
    for (gh, sign_in) in sign_ins {
        for status in [401, 500] {
            let (_root, manager, received) =
                stand_in_fixture(gh, move || Reply::status(status, "{}"));
            creation_failure(&manager);
            assert_eq!(*received.lock().unwrap(), [sign_in], "{gh}: {status}");
        }
    }
}

#[test]
fn a_cached_sign_in_never_decides_what_a_stand_in_is_asked() {
    // What GitHub CLI answers once an earlier request has cached the fixture sign-in, and the
    // sign-in of each request that creation then sends.
    let later: [(&str, &[&str]); 5] = [
        ("echo another-sign-in", &[]),
        ("echo fixture-signed-out", &[""]),
        (
            "echo 'no oauth token found for github.com' >&2; exit 1",
            &[],
        ),
        ("echo 'the sign-in could not be renewed' >&2; exit 1", &[]),
        ("echo fixture-token", &["token fixture-token"]),
    ];
    for (gh, asked) in later {
        let (root, manager, received) =
            stand_in_fixture("echo fixture-token", release_without_packages);
        manager.backend.api("GET", "/user", None).unwrap();
        github_cli(&root, gh);
        creation_failure(&manager);
        let expected = [&["token fixture-token"], asked].concat();
        assert_eq!(*received.lock().unwrap(), expected, "{gh}");
    }
}

#[test]
fn each_creation_reads_the_sign_in_once_and_asks_a_stand_in_once() {
    let (root, manager, received) =
        stand_in_fixture("echo fixture-token", release_without_packages);
    for n in 0..3 {
        // One adapter and one cache, but a data folder for each creation. On a shared folder
        // the lock of one creation can outlast it for a moment while another test starts a
        // process, and the next creation would then stop before it asks anything.
        let data = root.path().join(format!("data-{n}"));
        let manager = crate::core::Manager::new(data, manager.backend.clone()).unwrap();
        creation_failure(&manager);
    }
    assert_eq!(*received.lock().unwrap(), ["token fixture-token"; 3]);
    let reads = fs::read_to_string(root.path().join("gh.reads")).unwrap();
    assert_eq!(reads.lines().count(), 3);
}

#[test]
fn github_itself_serves_the_runner_release_after_any_sign_in_failure() {
    let (root, native) = api_fixture("exit 1", |seen| {
        assert_eq!(seen.authorization, "");
        release_without_packages()
    });
    fs::write(&native.gh, "#!/bin/sh\nexit 2\n").unwrap();
    let manager = crate::core::Manager::new(root.path().into(), Arc::new(native)).unwrap();
    let error = creation_failure(&manager);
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
        let (root, manager, received) =
            stand_in_fixture("echo fixture-token", move || Reply::json(&release));
        if let Some(contents) = cached {
            fs::create_dir(root.path().join("downloads")).unwrap();
            fs::write(root.path().join("downloads").join(&name), contents).unwrap();
        }
        let error = creation_failure(&manager);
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
    let (root, manager, _received) =
        stand_in_fixture("echo fixture-token", move || Reply::json(&release));
    fs::create_dir(root.path().join("downloads")).unwrap();
    fs::copy(&archive, root.path().join("downloads").join(&name)).unwrap();
    // The package's config.sh fails, so creation stops before it installs a service.
    let error = creation_failure(&manager);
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

/// A native adapter whose masking hook lives under the temporary root, with fixed names.
fn masking_fixture(account: &str, hostname: &str, device_names: &[&str]) -> (TempDir, Native) {
    let (root, mut native) = fixture("exit 1");
    let shared = root.path().join("shared");
    fs::create_dir(&shared).unwrap();
    // Whatever umask the tests run under, only this account can write to the shared folder.
    fs::set_permissions(shared, fs::Permissions::from_mode(0o755)).unwrap();
    native.identity = Some(Identity {
        account: account.into(),
        home: format!("/Users/{account}"),
        hostname: hostname.into(),
        device_names: device_names.iter().map(|name| name.to_string()).collect(),
    });
    (root, native)
}

fn hook_folder(root: &TempDir) -> PathBuf {
    // SAFETY: geteuid has no preconditions and cannot fail.
    let uid = unsafe { libc::geteuid() };
    root.path().join(format!("shared/mactions-{uid}"))
}

fn hook_variable(environment: &plist::Dictionary) -> Option<&str> {
    environment
        .get(HOOK_VARIABLE)
        .and_then(plist::Value::as_string)
}

fn installed_runner(root: &TempDir) -> Runner {
    let path = root.path().join("actions-runner-1");
    fs::create_dir(&path).unwrap();
    Runner {
        id: 1,
        name: "fixture-1".into(),
        target: crate::core::Target::new("repo", "example/build").unwrap(),
        labels: vec![],
        path,
        version: None,
        github_id: Some(42),
        enabled: true,
        phase: "ready".into(),
        error: None,
        deregistered: false,
        registration_attempted: true,
    }
}

#[test]
fn service_environment_names_a_masking_hook_outside_the_home_folder() {
    let (root, native) = masking_fixture("fixture-account", "Fixtures-MacBook-Pro", &[]);
    let runner = installed_runner(&root);
    let mut environment = plist::Dictionary::new();
    environment.insert("ACTIONS_RUNNER_SVC".into(), "1".into());
    native.set_job_hook(&runner, &mut environment);
    let hook = hook_folder(&root).join("mask-job-logs.sh");
    assert_eq!(hook_variable(&environment), hook.to_str());
    for private in [hook_folder(&root), hook.clone()] {
        let mode = fs::metadata(&private).unwrap().permissions().mode();
        assert_eq!(
            mode & 0o077,
            0,
            "{} is open to other accounts",
            private.display()
        );
    }
    assert_eq!(environment.len(), 2);
    // A later start rewrites the same hook rather than adding another.
    native.set_job_hook(&runner, &mut environment);
    assert_eq!(hook_variable(&environment), hook.to_str());
    assert_eq!(fs::read_dir(hook_folder(&root)).unwrap().count(), 1);
}

/// What the hook prints when the runner starts it for a job of `repository`.
fn hook_output(root: &TempDir, shell: &str, repository: &str, debug: bool) -> Vec<String> {
    let mut command = Command::new(shell);
    // The runner starts a hook with `bash -e`, or `sh -e` when bash is missing.
    command
        .arg("-e")
        .arg(hook_folder(root).join("mask-job-logs.sh"))
        .env("GITHUB_REPOSITORY", repository)
        .env_remove("RUNNER_DEBUG");
    if debug {
        command.env("RUNNER_DEBUG", "1");
    }
    let output = checked(&mut command, 10).unwrap();
    output.lines().map(str::to_owned).collect()
}

#[test]
fn masking_hook_registers_the_home_folder_and_distinctive_names() {
    let (root, native) = masking_fixture(
        "fixture-account",
        "Fixtures-MacBook-Pro",
        &["Fixtures-MacBook-Pro", "Fixture's Mac 100%"],
    );
    native.set_job_hook(&installed_runner(&root), &mut plist::Dictionary::new());
    for shell in ["/bin/bash", "/bin/sh"] {
        // A quoting slip would leave a script that runs and registers the wrong masks.
        let hook = hook_folder(&root).join("mask-job-logs.sh");
        checked(Command::new(shell).arg("-n").arg(hook), 10).unwrap();
        let lines = hook_output(&root, shell, "example/build", false);
        assert!(!lines[0].starts_with("::"), "{}", lines[0]);
        assert_eq!(
            lines[1..],
            [
                "::add-mask::/Users/fixture-account",
                "::add-mask::fixture-account",
                // The runner decodes %25 back to a percent sign.
                "::add-mask::Fixture's Mac 100%25",
            ]
        );
    }
}

#[test]
fn masking_hook_leaves_the_machine_name_the_runner_already_printed() {
    let (root, native) = masking_fixture(
        "fixture-account",
        "Fixtures-MacBook-Pro",
        &["fixtures-macbook-pro", "Fixture Studio"],
    );
    native.set_job_hook(&installed_runner(&root), &mut plist::Dictionary::new());
    // "Set up job" prints the machine name before the hook runs. A mask for it would hide
    // nothing, and the runner drops job outputs and environment URLs that contain a mask.
    let lines = hook_output(&root, "/bin/sh", "example/build", false);
    assert_eq!(
        lines[1..],
        [
            "::add-mask::/Users/fixture-account",
            "::add-mask::fixture-account",
            "::add-mask::Fixture Studio",
        ]
    );
}

#[test]
fn masking_hook_skips_a_name_the_repository_already_shows() {
    let (root, native) = masking_fixture("fixture-account", "Mac-mini", &["Fixture Studio"]);
    native.set_job_hook(&installed_runner(&root), &mut plist::Dictionary::new());
    for shell in ["/bin/bash", "/bin/sh"] {
        // An account named like the repository's owner is public on GitHub already, and values
        // such as `ghcr.io/OWNER/app` must survive. The home folder path stays masked.
        let lines = hook_output(&root, shell, "Fixture-Account/site", false);
        assert_eq!(
            lines[1..],
            [
                "::add-mask::/Users/fixture-account",
                "::add-mask::Fixture Studio",
            ]
        );
    }
}

#[test]
fn masking_hook_says_when_step_debug_logging_ran_ahead_of_it() {
    let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
    native.set_job_hook(&installed_runner(&root), &mut plist::Dictionary::new());
    for shell in ["/bin/bash", "/bin/sh"] {
        // With step debug logging on, the runner prints its folder paths before any hook runs.
        let lines = hook_output(&root, shell, "example/build", true);
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(lines[1].contains("step debug logging is on"), "{lines:?}");
        assert_eq!(hook_output(&root, shell, "example/build", false).len(), 3);
    }
}

#[test]
fn masking_hook_reads_the_real_account_from_the_user_database() {
    let (root, mut native) = masking_fixture("unused", "unused", &[]);
    native.identity = None;
    native.set_job_hook(&installed_runner(&root), &mut plist::Dictionary::new());
    let hook = fs::read_to_string(hook_folder(&root).join("mask-job-logs.sh")).unwrap();
    // Whatever this account is called, its home folder is an absolute path. A failure must not
    // print the hook, which names the account that runs the tests.
    assert!(hook.contains("'::add-mask::/"));
}

#[test]
fn short_or_generic_names_are_masked_only_inside_the_home_folder_path() {
    for account in ["admin", "runner", "user", "abcd"] {
        let (root, native) = masking_fixture(account, "Mac-mini-2", &["Mac mini"]);
        native.set_job_hook(&installed_runner(&root), &mut plist::Dictionary::new());
        let hook = fs::read_to_string(hook_folder(&root).join("mask-job-logs.sh")).unwrap();
        let masks: Vec<_> = hook
            .lines()
            .filter(|l| l.contains("::add-mask::"))
            .collect();
        assert_eq!(
            masks,
            [format!("printf '%s\\n' '::add-mask::/Users/{account}'")]
        );
    }
    for name in ["MacBook-Pro", "macbookpro", "ci-runner-07", "localhost", ""] {
        assert!(generic(name), "{name}");
    }
    for name in ["Fixtures-MacBook-Pro", "studio-of-fixture", "zeus"] {
        assert!(!generic(name), "{name}");
    }
}

#[test]
fn unsafe_hook_folder_leaves_masking_off_and_says_why() {
    let unsafe_folders: [fn(&TempDir); 4] = [
        // Another account could have placed a link that leads anywhere.
        |root| {
            let target = root.path().join("elsewhere");
            fs::create_dir(&target).unwrap();
            std::os::unix::fs::symlink(target, hook_folder(root)).unwrap();
        },
        |root| {
            fs::create_dir(hook_folder(root)).unwrap();
            fs::set_permissions(hook_folder(root), fs::Permissions::from_mode(0o777)).unwrap();
        },
        |root| fs::remove_dir(root.path().join("shared")).unwrap(),
        // A shared folder this account cannot write to has no place for the hook.
        |root| {
            let shared = root.path().join("shared");
            fs::set_permissions(shared, fs::Permissions::from_mode(0o555)).unwrap();
        },
    ];
    for make_unsafe in unsafe_folders {
        let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
        let runner = installed_runner(&root);
        make_unsafe(&root);
        // A pointer left by an earlier start must go too: a missing hook fails every job.
        let mut environment = plist::Dictionary::new();
        let earlier = hook_folder(&root).join("mask-job-logs.sh");
        environment.insert(HOOK_VARIABLE.into(), earlier.to_str().unwrap().into());
        native.set_job_hook(&runner, &mut environment);
        assert!(environment.is_empty());
        assert!(!earlier.exists());
        assert!(!root.path().join("elsewhere/mask-job-logs.sh").exists());
        let note = fs::read_to_string(runner.path.join(".masking-error")).unwrap();
        assert_eq!(note, "folder");
        let warnings = native.hook_warnings(&runner, None, None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("cannot mask"), "{warnings:?}");
        assert!(warnings[0].contains("/shared"), "{warnings:?}");
    }
}

/// The hook folder as a start leaves it, whatever umask the tests run under.
fn private_hook_folder(root: &TempDir) -> PathBuf {
    let folder = hook_folder(root);
    fs::create_dir(&folder).unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
    folder
}

/// Starts a runner whose hook `block` keeps from being written, then starts it again once
/// `unblock` has run. The start must note `code` and nothing else, and the warning in between
/// must give `advice`.
fn reports_a_blocked_hook(block: fn(&TempDir), unblock: fn(&TempDir), code: &str, advice: &str) {
    let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
    let runner = installed_runner(&root);
    block(&root);
    let mut environment = plist::Dictionary::new();
    environment.insert("ACTIONS_RUNNER_SVC".into(), "1".into());
    native.set_job_hook(&runner, &mut environment);
    // The dashboard is another process, so it has only what the start left on disk.
    let (_, dashboard) = masking_fixture("fixture-account", "Mac-mini", &[]);
    let dashboard = Native {
        shared: root.path().join("shared"),
        ..dashboard
    };
    let warnings = dashboard.hook_warnings(&runner, None, None);
    // Lifted before any check can fail, so that a lock never outlives the test.
    unblock(&root);
    // The runner still starts, with its other settings and without a hook it would fail on.
    assert_eq!(hook_variable(&environment), None);
    assert_eq!(environment.len(), 1);
    // The note is a word that mactions chose, with nothing the system said about the failure.
    let note = fs::read_to_string(runner.path.join(".masking-error")).unwrap();
    assert_eq!(note, code);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains(advice), "{warnings:?}");
    assert!(warnings[0].contains("/shared/mactions-"), "{warnings:?}");
    assert!(!warnings[0].contains("os error"), "{warnings:?}");
    // Restarting cannot help until the cause is gone, so the fix comes first.
    assert!(
        warnings[0].ends_with("then restart this runner."),
        "{warnings:?}"
    );

    native.set_job_hook(&runner, &mut environment);
    let hook = hook_folder(&root).join("mask-job-logs.sh");
    assert_eq!(hook_variable(&environment), hook.to_str());
    assert!(hook.is_file());
    assert!(!runner.path.join(".masking-error").exists());
    let warnings = dashboard.hook_warnings(&runner, hook_variable(&environment), None);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_read_only_hook_folder_is_reported_instead_of_another_restart() {
    // A folder this account owns but cannot write to is safe to run from and no use to a start.
    reports_a_blocked_hook(
        |root| {
            let folder = private_hook_folder(root);
            fs::set_permissions(folder, fs::Permissions::from_mode(0o500)).unwrap();
        },
        |root| fs::set_permissions(hook_folder(root), fs::Permissions::from_mode(0o700)).unwrap(),
        "read-only",
        "takes no new files from this account. Make it writable",
    );
}

#[test]
fn a_read_only_hook_folder_keeps_the_script_it_already_holds() {
    let (root, mut native) = masking_fixture("fixture-account", "Mac-mini", &["Fixture Studio"]);
    let runner = installed_runner(&root);
    let mut environment = plist::Dictionary::new();
    native.set_job_hook(&runner, &mut environment);
    let hook = hook_folder(&root).join("mask-job-logs.sh");
    let script = fs::read_to_string(&hook).unwrap();
    fs::set_permissions(hook_folder(&root), fs::Permissions::from_mode(0o500)).unwrap();

    // The next start has nothing new to write, so it keeps the hook and masking stays on.
    native.set_job_hook(&runner, &mut environment);
    assert_eq!(hook_variable(&environment), hook.to_str());
    let warnings = native.hook_warnings(&runner, hook_variable(&environment), None);
    assert!(warnings.is_empty(), "{warnings:?}");

    // After the Mac is renamed the script would say something else, and an old one does not
    // stand in for it.
    native.identity.as_mut().unwrap().device_names = vec!["Renamed Studio".into()];
    native.set_job_hook(&runner, &mut environment);
    assert_eq!(hook_variable(&environment), None);
    assert_eq!(fs::read_to_string(&hook).unwrap(), script);
    let warnings = native.hook_warnings(&runner, None, None);
    fs::set_permissions(hook_folder(&root), fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        warnings[0].contains("takes no new files from this account"),
        "{warnings:?}"
    );
}

#[test]
fn a_hook_that_cannot_be_replaced_is_reported_without_what_the_system_said() {
    // The folder is fine, and something that a rename cannot replace sits where the hook goes.
    reports_a_blocked_hook(
        |root| fs::create_dir_all(private_hook_folder(root).join("mask-job-logs.sh/kept")).unwrap(),
        |root| fs::remove_dir_all(hook_folder(root).join("mask-job-logs.sh")).unwrap(),
        "other",
        "Check that this account can create and replace files in",
    );
}

#[test]
fn a_locked_hook_is_reported_as_a_change_that_macos_refused() {
    // The Locked box in Finder sets this flag. The folder takes new files, and the script in
    // it cannot be replaced.
    reports_a_blocked_hook(
        |root| {
            let hook = private_hook_folder(root).join("mask-job-logs.sh");
            fs::write(&hook, "#!/bin/sh\n").unwrap();
            checked(Command::new("/usr/bin/chflags").arg("uchg").arg(hook), 10).unwrap();
        },
        |root| {
            let hook = hook_folder(root).join("mask-job-logs.sh");
            checked(Command::new("/usr/bin/chflags").arg("nouchg").arg(hook), 10).unwrap();
        },
        "denied",
        "Check the permissions and locks on that folder and on the script in it",
    );
}

#[test]
fn a_start_that_found_no_safe_hook_folder_leaves_advice_for_when_it_is_gone() {
    let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
    let runner = installed_runner(&root);
    // A file has the hook folder's name when the runner starts.
    fs::write(hook_folder(&root), "").unwrap();
    native.set_job_hook(&runner, &mut plist::Dictionary::new());
    let note = fs::read_to_string(runner.path.join(".masking-error")).unwrap();
    assert_eq!(note, "folder");
    // While the file is there, the dashboard sees for itself what is wrong.
    let warnings = native.hook_warnings(&runner, None, None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("is not a folder that only this account can change"),
        "{warnings:?}"
    );
    // Once it is gone, only the note says that the last start wrote no script.
    fs::remove_file(hook_folder(&root)).unwrap();
    let warnings = native.hook_warnings(&runner, None, None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("could not write its masking script when the runner started. Make "),
        "{warnings:?}"
    );
    assert!(
        warnings[0]
            .ends_with("a folder that only this account can change, then restart this runner."),
        "{warnings:?}"
    );

    let mut environment = plist::Dictionary::new();
    native.set_job_hook(&runner, &mut environment);
    assert!(!runner.path.join(".masking-error").exists());
    let warnings = native.hook_warnings(&runner, hook_variable(&environment), None);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn an_administrators_own_hook_is_never_replaced() {
    let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
    let runner = installed_runner(&root);
    let mut environment = plist::Dictionary::new();
    environment.insert(HOOK_VARIABLE.into(), "/opt/ci/job-started.sh".into());
    native.set_job_hook(&runner, &mut environment);
    assert_eq!(hook_variable(&environment), Some("/opt/ci/job-started.sh"));
    assert!(!hook_folder(&root).exists());
    let warnings = native.hook_warnings(&runner, hook_variable(&environment), None);
    assert!(warnings[0].contains("own configuration sets ACTIONS_RUNNER_HOOK_JOB_STARTED"));

    // The runner loads `.env` over the service environment, so a hook named there wins too.
    let dot_env = format!("LANG=en_US.UTF-8\n{HOOK_VARIABLE}=/opt/ci/job-started.sh\n");
    fs::write(runner.path.join(".env"), &dot_env).unwrap();
    let mut environment = plist::Dictionary::new();
    native.set_job_hook(&runner, &mut environment);
    assert_eq!(
        fs::read_to_string(runner.path.join(".env")).unwrap(),
        dot_env
    );
    let warnings = native.hook_warnings(&runner, hook_variable(&environment), None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("own configuration sets ACTIONS_RUNNER_HOOK_JOB_STARTED"));

    // A line that gives the hook no value turns masking off, which is the owner's choice too.
    // The runner also ends a line at a carriage return and reads bytes that are not UTF-8.
    let dot_envs = [
        format!("{HOOK_VARIABLE}=\n").into_bytes(),
        format!("LANG=en_US.UTF-8\r{HOOK_VARIABLE}=/opt/ci/job-started.sh\r").into_bytes(),
        [b"NOTE=caf\xe9\n".as_slice(), dot_env.as_bytes()].concat(),
    ];
    let reported = dot_envs.map(|dot_env| {
        fs::write(runner.path.join(".env"), &dot_env).unwrap();
        let mut environment = plist::Dictionary::new();
        native.set_job_hook(&runner, &mut environment);
        assert_eq!(fs::read(runner.path.join(".env")).unwrap(), dot_env);
        let warnings = native.hook_warnings(&runner, hook_variable(&environment), None);
        warnings.len() == 1 && warnings[0].contains("own configuration sets")
    });
    assert_eq!(reported, [true, true, true]);
}

/// What `launchctl print` says about a loaded runner service, with fixture values.
fn launchd_report(hook: Option<&str>, pid: u32) -> String {
    let hook = hook
        .map(|path| format!("\t\t{HOOK_VARIABLE} => {path}\n"))
        .unwrap_or_default();
    format!(
        "gui/1000/actions.runner.example-build.fixture-1 = {{\n\
         \tstate = running\n\
         \tenvironment = {{\n\
         \t\tPATH => /usr/bin:/bin\n\
         {hook}\t}}\n\
         \tpid = {pid}\n\
         }}\n"
    )
}

/// A runner service's plist, which names `hook` when there is one.
fn service_file(root: &TempDir, hook: Option<&str>) -> PathBuf {
    let mut environment = plist::Dictionary::new();
    environment.insert("PATH".into(), "/usr/bin:/bin".into());
    if let Some(hook) = hook {
        environment.insert(HOOK_VARIABLE.into(), hook.into());
    }
    let mut service = plist::Dictionary::new();
    service.insert(
        "EnvironmentVariables".into(),
        plist::Value::Dictionary(environment),
    );
    let path = root.path().join("service.plist");
    plist::Value::Dictionary(service)
        .to_file_xml(&path)
        .unwrap();
    path
}

#[test]
fn warnings_follow_what_launchd_loaded_rather_than_the_plist() {
    let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
    let runner = installed_runner(&root);
    let mut environment = plist::Dictionary::new();
    native.set_job_hook(&runner, &mut environment);
    let hook = hook_variable(&environment).unwrap().to_owned();
    // Stands in for the runner: a process that began after its folder last changed.
    let mut process = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    let loaded = |hook| Ok(Some(launchd_report(hook, process.id())));
    let report = |in_the_plist, launchd: anyhow::Result<Option<String>>| {
        let plist = service_file(&root, in_the_plist);
        let warnings = native.service_warnings(&runner, &plist, launchd);
        match warnings.as_slice() {
            [] => "masked".to_owned(),
            [only] if only.ends_with("Restart it to mask the name.") => "not masked".to_owned(),
            [only] if only.contains("cannot tell") && only.contains(".env file changed") => {
                "cannot tell until a restart".to_owned()
            }
            [only] if only.contains("cannot tell") && only.contains("could not inspect") => {
                "cannot tell".to_owned()
            }
            other => format!("{other:?}"),
        }
    };
    let reported = [
        // The plist was edited while the runner runs. launchd keeps what it loaded.
        report(None, loaded(Some(&hook))),
        report(Some(&hook), loaded(None)),
        // Nothing is loaded, and the next start begins from the plist.
        report(Some(&hook), Ok(None)),
        report(None, Ok(None)),
        // launchd gave no answer, and saying nothing would read as masked.
        report(Some(&hook), Err(anyhow::anyhow!("no answer"))),
        // `.env` changes after that process began, so it no longer says what the runner read.
        {
            fs::write(runner.path.join(".env"), "LANG=en_US.UTF-8\n").unwrap();
            report(Some(&hook), loaded(Some(&hook)))
        },
    ];
    process.kill().unwrap();
    process.wait().unwrap();
    assert_eq!(
        reported,
        [
            "masked",
            "not masked",
            "masked",
            "not masked",
            "cannot tell",
            "cannot tell until a restart"
        ]
    );
}

#[test]
fn warnings_follow_what_the_running_runner_loaded_from_dot_env() {
    const PLAIN: &str = "LANG=en_US.UTF-8\n";
    const OWN_HOOK: &str = "LANG=en_US.UTF-8\nACTIONS_RUNNER_HOOK_JOB_STARTED=/opt/ci/hook.sh\n";
    /// What is done, the `.env` the runner started with, and how to do it.
    type Change = (&'static str, &'static str, fn(&Path));
    // Each change is made while the runner runs. The runner read `.env` once, as it started,
    // so it keeps the hook it had: an administrator's in every case but the second.
    let changes: [Change; 6] = [
        ("hook line removed", OWN_HOOK, |dot_env| {
            fs::write(dot_env, PLAIN).unwrap()
        }),
        ("hook line added", PLAIN, |dot_env| {
            fs::write(dot_env, OWN_HOOK).unwrap()
        }),
        // A replacement keeps the modification time it arrived with.
        ("file replaced by an older one", OWN_HOOK, |dot_env| {
            let older = dot_env.with_extension("older");
            fs::write(&older, PLAIN).unwrap();
            let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
            let file = fs::File::options().write(true).open(&older).unwrap();
            file.set_modified(long_ago).unwrap();
            fs::rename(&older, dot_env).unwrap();
            assert_eq!(fs::metadata(dot_env).unwrap().mtime(), 1_600_000_000);
        }),
        ("file removed", OWN_HOOK, |dot_env| {
            fs::remove_file(dot_env).unwrap()
        }),
        // No account can read the file now, and a runner that starts cannot either.
        ("made unreadable", OWN_HOOK, |dot_env| {
            fs::set_permissions(dot_env, fs::Permissions::from_mode(0o000)).unwrap()
        }),
        ("made unreadable and readable again", OWN_HOOK, |dot_env| {
            fs::set_permissions(dot_env, fs::Permissions::from_mode(0o000)).unwrap();
            fs::set_permissions(dot_env, fs::Permissions::from_mode(0o644)).unwrap();
        }),
    ];
    let reported = changes.map(|(change, at_start, apply)| {
        let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
        let runner = installed_runner(&root);
        let mut environment = plist::Dictionary::new();
        native.set_job_hook(&runner, &mut environment);
        let dot_env = runner.path.join(".env");
        fs::write(&dot_env, at_start).unwrap();
        apply(&dot_env);
        // Only the folder records that a file was removed from it.
        let found = fs::metadata(&dot_env)
            .or_else(|_| fs::metadata(&runner.path))
            .unwrap();
        let changed = (found.ctime(), found.ctime_nsec());
        let report = |started| {
            let warnings = native.hook_warnings(&runner, hook_variable(&environment), started);
            match warnings.as_slice() {
                [] => "masked".to_owned(),
                [only] if only.contains("cannot read the runner's .env file") => {
                    "cannot tell until the file can be read".to_owned()
                }
                [only] if only.contains("cannot tell") && only.contains(".env file changed") => {
                    "cannot tell until a restart".to_owned()
                }
                [only] if only.contains("cannot tell") && only.contains("Put an empty .env") => {
                    "cannot tell until the file is back".to_owned()
                }
                [only] if only.contains("own configuration sets") => "own hook".to_owned(),
                other => format!("{other:?}"),
            }
        };
        // First while the runner that started before the change still runs, then after the
        // restart that loads the file.
        let restarted = (changed.0, changed.1 + 1);
        (change, report(Some(changed)), report(Some(restarted)))
    });
    let cannot_tell = || "cannot tell until a restart".to_owned();
    assert_eq!(
        reported,
        [
            ("hook line removed", cannot_tell(), "masked".to_owned()),
            ("hook line added", cannot_tell(), "own hook".to_owned()),
            (
                "file replaced by an older one",
                cannot_tell(),
                "masked".to_owned()
            ),
            // A restart alone would settle this only until the runner next changes its folder.
            (
                "file removed",
                "cannot tell until the file is back".to_owned(),
                "masked".to_owned()
            ),
            // A restart alone settles nothing here, so the file comes first.
            (
                "made unreadable",
                "cannot tell until the file can be read".to_owned(),
                "cannot tell until the file can be read".to_owned()
            ),
            (
                "made unreadable and readable again",
                cannot_tell(),
                "own hook".to_owned()
            ),
        ]
    );
}

#[test]
fn a_dot_env_that_cannot_be_read_never_passes_for_one_without_a_hook() {
    const PLAIN: &str = "LANG=en_US.UTF-8\n";
    const OWN_HOOK: &str = "LANG=en_US.UTF-8\nACTIONS_RUNNER_HOOK_JOB_STARTED=/opt/ci/hook.sh\n";
    const OWN_HOOK_WARNING: &str = "mactions does not mask this Mac's account name in this runner's job logs on GitHub, because the runner's own configuration sets ACTIONS_RUNNER_HOOK_JOB_STARTED.";
    const CANNOT_READ_WARNING: &str = "mactions cannot tell whether this runner masks its job logs, because it cannot read the runner's .env file. Make .env a plain UTF-8 text file of at most 1 MB that this account can read, then restart this runner.";
    /// The most that mactions reads of a `.env`, in bytes.
    const LIMIT: usize = 1024 * 1024;
    /// Settings of `length` bytes whose last line is an administrator's hook.
    fn hook_at_the_end(length: usize) -> String {
        format!("{}\n{OWN_HOOK}", "#".repeat(length - OWN_HOOK.len() - 1))
    }
    /// What has the name `.env` in a runner's folder, and how it got there. A job can put
    /// anything into its runner's folder.
    type InDotEnvsPlace = (&'static str, fn(&Path));
    let kinds: [InDotEnvsPlace; 17] = [
        ("no file", |_| {}),
        ("plain settings", |dot_env| {
            fs::write(dot_env, PLAIN).unwrap()
        }),
        ("administrator's hook", |dot_env| {
            fs::write(dot_env, OWN_HOOK).unwrap()
        }),
        ("masking turned off", |dot_env| {
            fs::write(dot_env, format!("{HOOK_VARIABLE}=\n")).unwrap()
        }),
        // A link is ordinary configuration, and the runner follows it.
        ("link to plain settings", |dot_env| {
            std::os::unix::fs::symlink(other_file(dot_env, PLAIN), dot_env).unwrap()
        }),
        ("link to an administrator's hook", |dot_env| {
            std::os::unix::fs::symlink(other_file(dot_env, OWN_HOOK), dot_env).unwrap()
        }),
        // The runner does not start on a link to nothing, so that is not the same as no file.
        ("link to nothing", |dot_env| {
            std::os::unix::fs::symlink(dot_env.with_extension("missing"), dot_env).unwrap()
        }),
        // The runner reads a file that begins with one of these marks in that encoding.
        ("hook in UTF-16 text", |dot_env| {
            let text = OWN_HOOK.encode_utf16().flat_map(u16::to_le_bytes);
            fs::write(
                dot_env,
                [0xff, 0xfe].into_iter().chain(text).collect::<Vec<_>>(),
            )
            .unwrap()
        }),
        ("hook in big-endian UTF-16 text", |dot_env| {
            let text = OWN_HOOK.encode_utf16().flat_map(u16::to_be_bytes);
            fs::write(
                dot_env,
                [0xfe, 0xff].into_iter().chain(text).collect::<Vec<_>>(),
            )
            .unwrap()
        }),
        ("hook in big-endian UTF-32 text", |dot_env| {
            let text = OWN_HOOK.chars().flat_map(|c| u32::from(c).to_be_bytes());
            fs::write(
                dot_env,
                [0, 0, 0xfe, 0xff]
                    .into_iter()
                    .chain(text)
                    .collect::<Vec<_>>(),
            )
            .unwrap()
        }),
        ("hook at the end of the largest file read", |dot_env| {
            fs::write(dot_env, hook_at_the_end(LIMIT)).unwrap()
        }),
        ("hook at the end of a larger file", |dot_env| {
            fs::write(dot_env, hook_at_the_end(LIMIT + 1)).unwrap()
        }),
        ("link to a larger file", |dot_env| {
            let larger = other_file(dot_env, &hook_at_the_end(LIMIT + 1));
            std::os::unix::fs::symlink(larger, dot_env).unwrap()
        }),
        ("unreadable file with a hook", |dot_env| {
            fs::write(dot_env, OWN_HOOK).unwrap();
            fs::set_permissions(dot_env, fs::Permissions::from_mode(0o000)).unwrap();
        }),
        ("named pipe", |dot_env| {
            checked(Command::new("/usr/bin/mkfifo").arg(dot_env), 10).unwrap();
        }),
        ("link to a named pipe", |dot_env| {
            let pipe = dot_env.with_extension("pipe");
            checked(Command::new("/usr/bin/mkfifo").arg(&pipe), 10).unwrap();
            std::os::unix::fs::symlink(pipe, dot_env).unwrap()
        }),
        ("folder", |dot_env| fs::create_dir(dot_env).unwrap()),
    ];
    let reported = kinds.map(|(kind, put)| {
        let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
        let runner = installed_runner(&root);
        let mut environment = plist::Dictionary::new();
        native.set_job_hook(&runner, &mut environment);
        let hook = hook_variable(&environment).map(str::to_owned);
        let dot_env = runner.path.join(".env");
        put(&dot_env);
        // mactions only reads here, so whatever has the name stays as it is.
        let state = |path: &Path| {
            let found = fs::symlink_metadata(path).ok()?;
            Some((found.ino(), found.mode(), found.ctime(), found.ctime_nsec()))
        };
        let before = state(&dot_env);
        // Nothing is loaded, so the service's own hook is all that a start would add.
        let warnings = unless_stuck(move || native.hook_warnings(&runner, hook.as_deref(), None));
        let report = match warnings.as_deref() {
            None => "no answer".to_owned(),
            Some(_) if state(&dot_env) != before => "changed what was there".to_owned(),
            Some([]) => "masked".to_owned(),
            // Each warning is compared whole, so that nothing from the file can ride along.
            Some([only]) if only == OWN_HOOK_WARNING => "own hook".to_owned(),
            Some([only]) if only == CANNOT_READ_WARNING => "cannot read".to_owned(),
            Some(other) => format!("{other:?}"),
        };
        (kind, report)
    });
    let expected = kinds.map(|(kind, _)| {
        let report = match kind {
            "no file" | "plain settings" | "link to plain settings" => "masked",
            "administrator's hook"
            | "masking turned off"
            | "link to an administrator's hook"
            | "hook at the end of the largest file read" => "own hook",
            _ => "cannot read",
        };
        (kind, report.to_owned())
    });
    assert_eq!(reported, expected);
}

#[test]
fn warnings_say_how_to_mask_the_account_and_rename_the_mac() {
    let (root, native) = masking_fixture("fixture-account", "Fixtures-MacBook-Pro", &[]);
    let runner = installed_runner(&root);
    // A service written before masking existed has no hook until the runner is restarted.
    let warnings = native.hook_warnings(&runner, None, None);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].contains("Restart it to mask the name"));
    // A stopped runner publishes nothing, and its next start adds the hook.
    let stopped = Runner {
        enabled: false,
        ..runner.clone()
    };
    assert_eq!(native.hook_warnings(&stopped, None, None).len(), 1);
    // The runner prints the machine name before any hook runs, so only renaming hides it.
    assert!(warnings[1].contains("Fixtures-MacBook-Pro"));
    assert!(warnings[1].ends_with("sudo scutil --set HostName NAME"));

    let mut environment = plist::Dictionary::new();
    native.set_job_hook(&runner, &mut environment);
    let warnings = native.hook_warnings(&runner, hook_variable(&environment), None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("Fixtures-MacBook-Pro"));

    fs::remove_file(hook_folder(&root).join("mask-job-logs.sh")).unwrap();
    let warnings = native.hook_warnings(&runner, hook_variable(&environment), None);
    assert!(warnings[0].contains("fail at \"Set up runner\""));
    assert!(warnings[0].contains("Restart this runner to restore it"));

    let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
    let runner = installed_runner(&root);
    let mut environment = plist::Dictionary::new();
    native.set_job_hook(&runner, &mut environment);
    assert!(native
        .hook_warnings(&runner, hook_variable(&environment), None)
        .is_empty());
}

#[test]
fn a_changed_host_name_keeps_a_warning_until_a_restart_masks_the_old_name() {
    // The host name and the Bonjour name start out the same. The runner prints that name as
    // "Machine name" before the script runs, so the script leaves it alone.
    let (root, mut native) = masking_fixture(
        "fixture-account",
        "SampleFamily-MacBook",
        &["SampleFamily-MacBook"],
    );
    let runner = installed_runner(&root);
    let mut environment = plist::Dictionary::new();
    native.set_job_hook(&runner, &mut environment);
    let masks_the_name = |root: &TempDir| {
        hook_output(root, "/bin/sh", "example/build", false)
            .contains(&"::add-mask::SampleFamily-MacBook".to_owned())
    };
    assert!(!masks_the_name(&root));
    let warnings = native.hook_warnings(&runner, hook_variable(&environment), None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].ends_with("sudo scutil --set HostName NAME"));

    // The owner follows that advice. The Bonjour name stays, and tools such as Xcode print it.
    native.identity.as_mut().unwrap().hostname = "mac-runner".into();
    // Before a restart the script is still the old one, so the dashboard must not go quiet.
    assert!(!masks_the_name(&root));
    let warnings = native.hook_warnings(&runner, hook_variable(&environment), None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("does not cover every name"),
        "{warnings:?}"
    );
    assert!(warnings[0].ends_with("Restart this runner to write the script again."));
    // A stopped runner publishes nothing, and its next start writes the script.
    let stopped = Runner {
        enabled: false,
        ..runner.clone()
    };
    let warnings = native.hook_warnings(&stopped, hook_variable(&environment), None);
    assert!(warnings.is_empty(), "{warnings:?}");

    // The restart writes the script again, with the name the runner no longer prints.
    native.set_job_hook(&runner, &mut environment);
    assert!(masks_the_name(&root));
    let warnings = native.hook_warnings(&runner, hook_variable(&environment), None);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_script_that_lacks_a_current_name_is_reported_until_a_restart() {
    let (root, mut native) = masking_fixture("fixture-account", "Mac-mini", &["Fixture Studio"]);
    let runner = installed_runner(&root);
    let mut environment = plist::Dictionary::new();
    native.set_job_hook(&runner, &mut environment);
    let hook = hook_folder(&root).join("mask-job-logs.sh");
    let stale = |native: &Native| {
        let warnings = native.hook_warnings(&runner, hook.to_str(), None);
        match warnings.as_slice() {
            [] => false,
            [only] if only.contains("does not cover every name") => true,
            other => panic!("{other:?}"),
        }
    };
    assert!(!stale(&native));

    // The Mac is renamed in System Settings while its runners keep running.
    native.identity.as_mut().unwrap().device_names = vec!["Renamed Studio".into()];
    assert!(stale(&native));
    native.set_job_hook(&runner, &mut environment);
    assert!(!stale(&native));
    assert!(hook_output(&root, "/bin/sh", "example/build", false)
        .contains(&"::add-mask::Renamed Studio".to_owned()));

    // A link in the script's place is not this account's own file, whatever it leads to.
    let copy = hook.with_extension("copy");
    fs::rename(&hook, &copy).unwrap();
    std::os::unix::fs::symlink(&copy, &hook).unwrap();
    assert!(stale(&native));
    native.set_job_hook(&runner, &mut environment);
    assert!(fs::symlink_metadata(&hook).unwrap().is_file());
    assert!(!stale(&native));
}

/// What `work` returns, or `None` when it does not return in time. A read or a write that
/// waits on a pipe never returns.
fn unless_stuck<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || sender.send(work()));
    receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .ok()
}

/// What sits where a runner's failure note goes, and how it got there. A job can put anything
/// into its runner's folder.
type InTheNotesPlace = (&'static str, fn(&Path));

/// Another file in the runner's folder, which a link or a second name can lead to.
fn other_file(note: &Path, text: &str) -> PathBuf {
    let other = note.with_extension("other");
    fs::write(&other, text).unwrap();
    other
}

/// A file as a start writes its note: this account's own, and closed to every other account.
fn private_file(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

#[test]
fn every_failure_code_picks_its_own_fixed_advice() {
    // The words a start writes into the note, and what marks the advice for each.
    let codes = [
        ("account", "Check the account in System Settings"),
        ("folder", "a folder that only this account can change"),
        ("read-only", "Make it writable"),
        ("denied", "Check the permissions and locks"),
        ("full", "Free some space"),
        (
            "other",
            "Check that this account can create and replace files",
        ),
    ];
    let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
    let runner = installed_runner(&root);
    let mut seen = vec![];
    for (code, advice) in codes {
        private_file(&runner.path.join(".masking-error"), code);
        // The service names no hook, as after a start that could not write one.
        let warnings = native.hook_warnings(&runner, None, None);
        assert_eq!(warnings.len(), 1, "{code}: {warnings:?}");
        let warning = warnings[0].clone();
        assert!(
            warning.starts_with("This runner's job logs on GitHub show this Mac's account name, because mactions could not write its masking script when the runner started. "),
            "{code}: {warning}"
        );
        assert!(warning.contains(advice), "{code}: {warning}");
        assert!(
            warning.ends_with("then restart this runner."),
            "{code}: {warning}"
        );
        assert!(!seen.contains(&warning), "{code}: {warning}");
        seen.push(warning);
    }
}

#[test]
fn a_failure_note_counts_only_when_a_start_could_have_written_it() {
    const SECRET: &str = "fixture-secret";
    // A code that a start writes. A link or a second name must not lend one to the note.
    const CODE: &str = "full";
    const NO_NOTE_WARNING: &str = "This runner's job logs on GitHub show this Mac's account name. Restart it to mask the name.";
    let notes: [InTheNotesPlace; 14] = [
        ("code", |note| private_file(note, CODE)),
        ("unrelated text", |note| private_file(note, SECRET)),
        ("unknown code", |note| private_file(note, "unknown")),
        ("code and a line break", |note| {
            private_file(note, &format!("{CODE}\n"))
        }),
        ("several lines", |note| {
            private_file(note, &format!("{SECRET}\nsecond line"))
        }),
        ("terminal control codes", |note| {
            private_file(note, &format!("\u{1b}[2J{SECRET}"))
        }),
        ("bytes that are not text", |note| {
            fs::write(note, [b'a', 0xff, b'b']).unwrap()
        }),
        ("oversized file", |note| {
            private_file(note, &SECRET.repeat(100))
        }),
        ("link to a file with a code", |note| {
            std::os::unix::fs::symlink(other_file(note, CODE), note).unwrap()
        }),
        ("link to a device", |note| {
            std::os::unix::fs::symlink("/dev/null", note).unwrap()
        }),
        ("second name of a file with a code", |note| {
            fs::hard_link(other_file(note, CODE), note).unwrap()
        }),
        ("code in a file that others can write", |note| {
            fs::write(note, CODE).unwrap();
            fs::set_permissions(note, fs::Permissions::from_mode(0o666)).unwrap();
        }),
        ("named pipe", |note| {
            checked(Command::new("/usr/bin/mkfifo").arg(note), 10).unwrap();
        }),
        ("folder", |note| fs::create_dir(note).unwrap()),
    ];
    let shown = notes.map(|(kind, put)| {
        let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
        let runner = installed_runner(&root);
        put(&runner.path.join(".masking-error"));
        let advice = format!(
            "This runner's job logs on GitHub show this Mac's account name, because mactions could not write its masking script when the runner started. The disk that holds {} is full, or this account is over its quota there. Free some space, then restart this runner.",
            hook_folder(&root).display()
        );
        // The service names no hook, as after a start that could not write one.
        let warnings = unless_stuck(move || native.hook_warnings(&runner, None, None));
        let shown = match warnings.as_deref() {
            None => "no answer".to_owned(),
            Some(warnings) if warnings.iter().any(|warning| warning.contains(SECRET)) => {
                "the note's text".to_owned()
            }
            // Each warning is compared whole, so that nothing from the note can ride along.
            Some([only]) if only == NO_NOTE_WARNING => "nothing".to_owned(),
            Some([only]) if *only == advice => "the advice for the code".to_owned(),
            Some(other) => format!("{other:?}"),
        };
        (kind, shown)
    });
    let expected = notes.map(|(kind, _)| match kind {
        "code" => (kind, "the advice for the code".to_owned()),
        _ => (kind, "nothing".to_owned()),
    });
    assert_eq!(shown, expected);
}

#[test]
fn a_failure_note_replaces_what_has_its_name_and_writes_through_nothing() {
    let in_the_way: [InTheNotesPlace; 3] = [
        ("link to a file", |note| {
            std::os::unix::fs::symlink(other_file(note, "kept"), note).unwrap()
        }),
        ("second name of a file", |note| {
            fs::hard_link(other_file(note, "kept"), note).unwrap()
        }),
        ("named pipe", |note| {
            checked(Command::new("/usr/bin/mkfifo").arg(note), 10).unwrap();
        }),
    ];
    let outcomes = in_the_way.map(|(kind, put)| {
        let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
        let runner = installed_runner(&root);
        let note = runner.path.join(".masking-error");
        put(&note);
        // A hook folder that refuses the script gives the start a failure to note.
        let folder = private_hook_folder(&root);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();
        let start = {
            let runner = runner.clone();
            move || {
                native.set_job_hook(&runner, &mut plist::Dictionary::new());
                native
            }
        };
        let Some(native) = unless_stuck(start) else {
            return (kind, "the start never finished".to_owned());
        };
        let other = fs::read_to_string(note.with_extension("other")).ok();
        let found = fs::symlink_metadata(&note).unwrap();
        let warnings = native.hook_warnings(&runner, None, None);
        let outcome = if other.is_some_and(|text| text != "kept") {
            "wrote through to the other file".to_owned()
        } else if !found.is_file() || found.nlink() != 1 {
            "left it in place".to_owned()
        } else if fs::read_to_string(&note).unwrap() == "read-only"
            && warnings.len() == 1
            && warnings[0].contains("Make it writable")
        {
            "replaced by the code".to_owned()
        } else {
            format!("{warnings:?}")
        };
        (kind, outcome)
    });
    let expected = in_the_way.map(|(kind, _)| (kind, "replaced by the code".to_owned()));
    assert_eq!(outcomes, expected);
}
