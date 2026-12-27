use super::{
    commands::checked,
    masking::{generic, Identity, HOOK_VARIABLE},
    test_api::{serve, Reply, Seen},
    Native,
};
use crate::core::{Backend, Runner};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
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
    let mut environment = plist::Dictionary::new();
    environment.insert("ACTIONS_RUNNER_SVC".into(), "1".into());
    native.set_job_hook(&mut environment);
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
    native.set_job_hook(&mut environment);
    assert_eq!(hook_variable(&environment), hook.to_str());
    assert_eq!(fs::read_dir(hook_folder(&root)).unwrap().count(), 1);
}

#[test]
fn masking_hook_registers_the_home_folder_and_distinctive_names() {
    let (root, native) = masking_fixture(
        "fixture-account",
        "Fixtures-MacBook-Pro",
        &["Fixtures-MacBook-Pro", "Fixture's Mac 100%"],
    );
    native.set_job_hook(&mut plist::Dictionary::new());
    let hook = hook_folder(&root).join("mask-job-logs.sh");
    // The runner starts a hook with `bash -e`, or `sh -e` when bash is missing.
    for shell in ["/bin/bash", "/bin/sh"] {
        let output = checked(Command::new(shell).arg("-e").arg(&hook), 10).unwrap();
        let lines: Vec<_> = output.lines().collect();
        assert!(!lines[0].starts_with("::"), "{}", lines[0]);
        assert_eq!(
            lines[1..],
            [
                "::add-mask::/Users/fixture-account",
                "::add-mask::fixture-account",
                "::add-mask::Fixtures-MacBook-Pro",
                // The runner decodes %25 back to a percent sign.
                "::add-mask::Fixture's Mac 100%25",
            ]
        );
    }
}

#[test]
fn masking_hook_reads_the_real_account_from_the_user_database() {
    let (root, mut native) = masking_fixture("unused", "unused", &[]);
    native.identity = None;
    native.set_job_hook(&mut plist::Dictionary::new());
    let hook = fs::read_to_string(hook_folder(&root).join("mask-job-logs.sh")).unwrap();
    // Whatever this account is called, its home folder is an absolute path. A failure must not
    // print the hook, which names the account that runs the tests.
    assert!(hook.contains("'::add-mask::/"));
}

#[test]
fn short_or_generic_names_are_masked_only_inside_the_home_folder_path() {
    for account in ["admin", "runner", "user", "abcd"] {
        let (root, native) = masking_fixture(account, "Mac-mini-2", &["Mac mini"]);
        native.set_job_hook(&mut plist::Dictionary::new());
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
        native.set_job_hook(&mut environment);
        assert!(environment.is_empty());
        assert!(!earlier.exists());
        assert!(!root.path().join("elsewhere/mask-job-logs.sh").exists());
        let warnings = native.hook_warnings(&runner, None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("cannot mask"), "{warnings:?}");
        assert!(warnings[0].contains("/shared"), "{warnings:?}");
    }
}

#[test]
fn an_administrators_own_hook_is_never_replaced() {
    let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
    let runner = installed_runner(&root);
    let mut environment = plist::Dictionary::new();
    environment.insert(HOOK_VARIABLE.into(), "/opt/ci/job-started.sh".into());
    native.set_job_hook(&mut environment);
    assert_eq!(hook_variable(&environment), Some("/opt/ci/job-started.sh"));
    assert!(!hook_folder(&root).exists());
    let warnings = native.hook_warnings(&runner, hook_variable(&environment));
    assert!(warnings[0].contains("own configuration sets ACTIONS_RUNNER_HOOK_JOB_STARTED"));

    // The runner loads `.env` over the service environment, so a hook named there wins too.
    let dot_env = format!("LANG=en_US.UTF-8\n{HOOK_VARIABLE}=/opt/ci/job-started.sh\n");
    fs::write(runner.path.join(".env"), &dot_env).unwrap();
    let mut environment = plist::Dictionary::new();
    native.set_job_hook(&mut environment);
    assert_eq!(
        fs::read_to_string(runner.path.join(".env")).unwrap(),
        dot_env
    );
    let warnings = native.hook_warnings(&runner, hook_variable(&environment));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("own configuration sets ACTIONS_RUNNER_HOOK_JOB_STARTED"));
}

#[test]
fn warnings_say_how_to_mask_the_account_and_rename_the_mac() {
    let (root, native) = masking_fixture("fixture-account", "Fixtures-MacBook-Pro", &[]);
    let runner = installed_runner(&root);
    // A service written before masking existed has no hook until the runner is restarted.
    let warnings = native.hook_warnings(&runner, None);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].contains("Restart it to mask the name"));
    // A stopped runner publishes nothing, and its next start adds the hook.
    let stopped = Runner {
        enabled: false,
        ..runner.clone()
    };
    assert_eq!(native.hook_warnings(&stopped, None).len(), 1);
    // The runner prints the machine name before any hook runs, so only renaming hides it.
    assert!(warnings[1].contains("Fixtures-MacBook-Pro"));
    assert!(warnings[1].ends_with("sudo scutil --set HostName NAME"));

    let mut environment = plist::Dictionary::new();
    native.set_job_hook(&mut environment);
    let warnings = native.hook_warnings(&runner, hook_variable(&environment));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("Fixtures-MacBook-Pro"));

    fs::remove_file(hook_folder(&root).join("mask-job-logs.sh")).unwrap();
    let warnings = native.hook_warnings(&runner, hook_variable(&environment));
    assert!(warnings[0].contains("fail at \"Set up runner\""));
    assert!(warnings[0].contains("Restart this runner to restore it"));

    let (root, native) = masking_fixture("fixture-account", "Mac-mini", &[]);
    let runner = installed_runner(&root);
    let mut environment = plist::Dictionary::new();
    native.set_job_hook(&mut environment);
    assert!(native
        .hook_warnings(&runner, hook_variable(&environment))
        .is_empty());
}
