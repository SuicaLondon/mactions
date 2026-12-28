mod files;
mod github_storage;
mod local_runner;
mod workspaces;

use super::*;
use crate::native::Native;
use tiny_http::TestRequest;
fn manager() -> (tempfile::TempDir, Manager) {
    let temp = tempfile::tempdir().unwrap();
    let native = Native::new(temp.path().into(), "/does-not-exist".into());
    let manager = Manager::new(temp.path().into(), Arc::new(native)).unwrap();
    (temp, manager)
}

#[test]
fn embedded_stylesheets_load_only_embedded_assets() {
    // The Content-Security-Policy allows same-origin files only, so the browser blocks any other
    // stylesheet URL, such as a data: image.
    let stylesheets: Vec<_> = ASSETS
        .iter()
        .filter(|asset| asset.1.starts_with("text/css"))
        .collect();
    assert!(!stylesheets.is_empty());
    for (name, _, bytes) in stylesheets {
        let css = std::str::from_utf8(bytes).unwrap();
        for reference in css.split("url(").skip(1) {
            let url = reference
                .split(')')
                .next()
                .unwrap()
                .trim_matches(['"', '\'']);
            assert!(
                ASSETS.iter().any(|asset| asset.0 == url),
                "{name} loads {url}, which is not an embedded asset"
            );
        }
    }
}

#[test]
fn manager_health_identifies_the_exact_version_and_data_directory() {
    let (_temp, manager) = manager();
    let mut request = TestRequest::new()
        .with_method(Method::Get)
        .with_path("/api/manager/health")
        .into();
    let (status, _, body) = route(&mut request, &manager, &Auth::default(), None).unwrap();
    let value: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(status, 200);
    assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(value["data_dir"], manager.root.to_str().unwrap());
}

#[test]
fn manager_settings_save_on_the_host_without_touching_runner_records() {
    let (_temp, manager) = manager();
    let mut request = TestRequest::new()
        .with_method(Method::Post)
        .with_path("/api/manager/settings")
        .with_body("{\"lan_access\":true}")
        .with_header(header("Content-Type", "application/json"))
        .with_header(header("X-Mactions", "1"))
        .into();
    let (_, _, body) = route(&mut request, &manager, &Auth::default(), None).unwrap();
    let value: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(value["lan_access"], true);
    assert_eq!(value["managed"], false);
    assert_eq!(
        crate::installation::config::address(&manager.root).unwrap(),
        "0.0.0.0:8787"
    );
    assert!(manager.records().unwrap().is_empty());
    assert!(!manager.root.join("update.json").exists());
}

#[test]
fn manager_update_and_settings_enforce_mutation_validation() {
    let (_temp, manager) = manager();
    for endpoint in ["settings", "update"] {
        let mut request = TestRequest::new()
            .with_method(Method::Post)
            .with_path(&format!("/api/manager/{endpoint}"))
            .with_body("{\"lan_access\":true}")
            .with_header(header("Content-Type", "application/json"))
            .with_header(header("X-Mactions", "1"))
            .with_header(header("Host", "localhost:8787"))
            .with_header(header("Origin", "https://unrelated.example"))
            .into();
        assert!(route(&mut request, &manager, &Auth::default(), None)
            .unwrap_err()
            .to_string()
            .contains("Cross-origin"));
    }
    assert!(!manager.root.join("manager.json").exists());
    assert!(!manager.root.join("update.json").exists());
    let mut request = TestRequest::new()
        .with_method(Method::Post)
        .with_path("/api/manager/settings")
        .with_body("{}")
        .with_header(header("Content-Type", "application/json"))
        .with_header(header("X-Mactions", "1"))
        .into();
    assert!(route(&mut request, &manager, &Auth::default(), None)
        .unwrap_err()
        .to_string()
        .contains("lan_access boolean"));
}

#[test]
fn unmanaged_browser_updates_fail_before_creating_an_update_process() {
    let (_temp, manager) = manager();
    let mut request = TestRequest::new()
        .with_method(Method::Post)
        .with_path("/api/manager/update")
        .with_body("{}")
        .with_header(header("Content-Type", "application/json"))
        .with_header(header("X-Mactions", "1"))
        .into();
    assert!(route(&mut request, &manager, &Auth::default(), None)
        .unwrap_err()
        .to_string()
        .contains("installation script or Homebrew"));
    assert!(!manager.root.join("update.json").exists());
}
#[test]
fn rejects_cross_origin_mutations_before_touching_runner_state() {
    let (_temp, manager) = manager();
    let mut request = TestRequest::new()
        .with_method(Method::Post)
        .with_path("/api/runners/1/delete")
        .with_body("{\"confirm\":true}")
        .with_header(header("Content-Type", "application/json"))
        .with_header(header("X-Mactions", "1"))
        .with_header(header("Host", "localhost:8787"))
        .with_header(header("Origin", "https://unrelated.example"))
        .into();
    assert!(route(&mut request, &manager, &Auth::default(), None)
        .unwrap_err()
        .to_string()
        .contains("Cross-origin"));
}
#[test]
fn rejects_form_posts_and_unconfirmed_deletions() {
    let (_temp, manager) = manager();
    let mut form = TestRequest::new()
        .with_method(Method::Post)
        .with_path("/api/runners")
        .with_body("{}")
        .into();
    assert!(route(&mut form, &manager, &Auth::default(), None)
        .unwrap_err()
        .to_string()
        .contains("X-Mactions"));
    let mut deletion = TestRequest::new()
        .with_method(Method::Post)
        .with_path("/api/runners/1/delete")
        .with_body("{}")
        .with_header(header("Content-Type", "application/json"))
        .with_header(header("X-Mactions", "1"))
        .into();
    assert!(route(&mut deletion, &manager, &Auth::default(), None)
        .unwrap_err()
        .to_string()
        .contains("confirmation"));
}

#[test]
fn activity_scope_rejects_repository_outside_the_selected_organization() {
    let (_temp, manager) = manager();
    for endpoint in [
        "runners",
        "runs",
        "work",
        "repositories",
        "run",
        "run-graph",
        "job",
        "job-history",
        "job-logs",
    ] {
        let mut request = TestRequest::new().with_method(Method::Get)
                .with_path(&format!("/api/activity/{endpoint}?organization=example&repository=other%2Frepo&run_id=1&job_id=1&workflow_id=1&job_name=Build")).into();
        assert!(route(&mut request, &manager, &Auth::default(), None)
            .unwrap_err()
            .to_string()
            .contains("selected organization"));
    }
}

fn local_storage(manager: &Manager) -> serde_json::Value {
    let mut request = TestRequest::new()
        .with_method(Method::Get)
        .with_path("/api/storage/local")
        .into();
    let (status, _, body) = route(&mut request, manager, &Auth::default(), None).unwrap();
    assert_eq!(status, 200);
    serde_json::from_str(&body).unwrap()
}

#[test]
fn local_storage_measures_the_volume_without_runners_or_github() {
    let (_temp, manager) = manager();
    let value = local_storage(&manager);
    let volume = &value["volume"];
    assert_eq!(volume["total"], fs2::total_space(&manager.root).unwrap());
    assert!(volume["available"].as_u64().unwrap() > 0);
    assert!(volume["used"].as_u64().unwrap() > 0);
    assert_eq!(value["runners"], json!([]));
    assert_eq!(value["downloads"], 0);
    assert_eq!(value["incomplete"], false);
}

fn storage_runner(manager: &Manager, id: u64, enabled: bool) -> std::path::PathBuf {
    let path = manager.root.join(format!("actions-runner-{id}"));
    manager
        .save(&crate::core::Runner {
            id,
            name: format!("Runner {id}"),
            target: crate::core::Target::new("org", "test").unwrap(),
            labels: vec![],
            path: path.clone(),
            version: None,
            github_id: None,
            enabled,
            phase: if enabled { "ready" } else { "stopped" }.into(),
            error: None,
            deregistered: false,
            registration_attempted: false,
        })
        .unwrap();
    path
}

#[test]
fn local_storage_counts_each_managed_file_once_and_refreshes_on_request() {
    use std::fs;
    let (_temp, manager) = manager();
    let first = storage_runner(&manager, 1, true);
    let second = storage_runner(&manager, 2, false);
    for dir in ["_work/repo/src", "_work/_temp", "_diag", "logs", "bin"] {
        fs::create_dir_all(first.join(dir)).unwrap();
    }
    fs::create_dir(&second).unwrap();
    let downloads = manager.root.join("downloads");
    fs::create_dir(&downloads).unwrap();
    fs::write(downloads.join("runner.tar.gz"), "archive").unwrap();
    fs::write(first.join("bin/Runner.Worker"), "binary").unwrap();
    fs::write(first.join("_work/_temp/cache"), "temp").unwrap();
    fs::write(first.join("_work/repo/src/index"), "source").unwrap();
    fs::hard_link(
        first.join("_work/repo/src/index"),
        first.join("_work/repo/linked"),
    )
    .unwrap();
    fs::write(first.join("_diag/Runner.log"), "log").unwrap();
    fs::write(first.join("logs/stdout.log"), "stdout").unwrap();
    fs::write(manager.root.join("unmanaged"), "ignore").unwrap();
    let usage = local_storage(&manager);
    assert_eq!(usage["runners"].as_array().unwrap().len(), 2);
    let row = &usage["runners"][0];
    assert_eq!(row["name"], "Runner 1");
    assert_eq!(row["installation"], 6);
    assert_eq!(row["workspaces"], 6);
    assert_eq!(row["temporary"], 4);
    assert_eq!(row["logs"], 9);
    assert_eq!(usage["downloads"], 7);
    assert_eq!(usage["incomplete"], false);
    fs::write(second.join("config.sh"), "script").unwrap();
    assert_eq!(local_storage(&manager)["runners"][1]["installation"], 6);
    assert_eq!(
        fs::read_to_string(first.join("_work/repo/src/index")).unwrap(),
        "source"
    );
}

#[test]
fn local_storage_reports_partial_results_and_ignores_linked_directories() {
    let (_temp, manager) = manager();
    let first = storage_runner(&manager, 1, true);
    storage_runner(&manager, 2, false);
    std::fs::create_dir(&first).unwrap();
    std::fs::write(first.join(".credentials"), "private").unwrap();
    std::os::unix::fs::symlink(&manager.root, first.join("_work")).unwrap();
    std::os::unix::fs::symlink(&first, manager.root.join("downloads")).unwrap();
    let usage = local_storage(&manager);
    assert_eq!(usage["incomplete"], true);
    assert_eq!(usage["runners"][0]["installation"], 7);
    assert_eq!(usage["runners"][0]["workspaces"], 0);
    assert_eq!(usage["runners"][1]["incomplete"], true);
    assert_eq!(usage["downloads"], 0);
    assert_eq!(usage["downloads_incomplete"], true);
    assert!(!usage.to_string().contains("private"));
}

#[test]
fn local_storage_only_offers_completed_runner_archives_for_cleanup() {
    use std::fs;
    let (_temp, manager) = manager();
    let dir = manager.root.join("downloads");
    fs::create_dir(&dir).unwrap();
    let archive = "actions-runner-osx-arm64-2.329.1.tar.gz";
    fs::write(dir.join(archive), "download").unwrap();
    fs::write(
        dir.join("actions-runner-osx-arm64-2.330.0.tar.partial"),
        "partial",
    )
    .unwrap();
    fs::write(dir.join("personal.tar.gz"), "other").unwrap();
    std::os::unix::fs::symlink(
        dir.join(archive),
        dir.join("actions-runner-osx-arm64-2.338.0.tar.gz"),
    )
    .unwrap();
    let response = local_storage(&manager);
    let archives = response["archives"].as_array().unwrap();
    assert_eq!(archives.len(), 1);
    assert_eq!(archives[0]["kind"], "download");
    assert_eq!(archives[0]["name"], archive);
    assert_eq!(archives[0]["bytes"], 8);
    assert!(archives[0]["id"].is_string());
    assert_eq!(response["downloads"], 20);
}

fn local_cleanup(manager: &Manager, items: serde_json::Value) -> serde_json::Value {
    let access = super::storage_access::issue(&manager.root).unwrap();
    let payload = json!({"access":access,"confirm":true,"items":items});
    let mut request = TestRequest::new()
        .with_method(Method::Post)
        .with_path("/api/storage/cleanup")
        .with_header(header("Content-Type", "application/json"))
        .with_header(header("X-Mactions", "1"))
        .with_header(header("Host", "127.0.0.1:8787"))
        .with_header(header("Origin", "http://127.0.0.1:8787"))
        .with_body(payload.to_string().leak())
        .into();
    let (_, _, body) = route(&mut request, manager, &Auth::default(), Some(&access)).unwrap();
    serde_json::from_str(&body).unwrap()
}

#[test]
fn cleanup_rechecks_archive_identity_after_preview_and_skips_unrelated_files() {
    use std::fs;
    let (_temp, manager) = manager();
    let dir = manager.root.join("downloads");
    fs::create_dir(&dir).unwrap();
    let a = "actions-runner-osx-arm64-2.329.0.tar.gz";
    let b = "actions-runner-osx-arm64-2.330.0.tar.gz";
    let c = "actions-runner-osx-x64-2.228.0.tar.gz";
    for name in [a, b, c, "build.tar.gz", "installer.partial"] {
        fs::write(dir.join(name), "test").unwrap();
    }
    let preview = local_storage(&manager);
    let item = |name: &str| {
        let archive = preview["archives"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == name)
            .unwrap();
        json!({"kind":"download","id":archive["id"]})
    };
    fs::write(dir.join(a), "changed after preview").unwrap();
    let output = local_cleanup(
        &manager,
        json!([item(a),item(b),{"kind":"download","id":"../manager.json"}]),
    );
    assert_eq!(output["results"][0]["status"], "skipped");
    assert_eq!(output["results"][1]["status"], "deleted");
    assert_eq!(output["results"][2]["status"], "skipped");
    assert!(!dir.join(b).exists());
    for name in [a, c, "build.tar.gz", "installer.partial"] {
        assert!(dir.join(name).exists());
    }
}

#[test]
fn cleanup_protects_a_download_started_after_preview_and_allows_retry() {
    let (_temp, manager) = manager();
    let cache = manager.root.join("downloads");
    std::fs::create_dir(&cache).unwrap();
    let file = cache.join("actions-runner-osx-x64-2.328.0.tar.gz");
    std::fs::write(&file, "download").unwrap();
    let id = &local_storage(&manager)["archives"][0]["id"];
    let items = json!([{"kind":"download","id":id}]);
    let guard = crate::installation::operation_guard(&manager.root).unwrap();
    let blocked = local_cleanup(&manager, items.clone());
    assert_eq!(blocked["results"][0]["status"], "failed");
    assert!(file.exists());
    drop(guard);
    assert_eq!(
        local_cleanup(&manager, items)["results"][0]["status"],
        "deleted"
    );
    assert!(!file.exists());
}

#[test]
fn cleanup_skips_a_cache_replaced_by_a_link_after_preview() {
    let (_temp, manager) = manager();
    let cache = manager.root.join("downloads");
    let other = manager.root.join("unrelated");
    std::fs::create_dir(&cache).unwrap();
    let name = "actions-runner-osx-x64-2.330.1.tar.gz";
    std::fs::write(cache.join(name), "download").unwrap();
    let id = &local_storage(&manager)["archives"][0]["id"];
    std::fs::rename(&cache, &other).unwrap();
    std::os::unix::fs::symlink(&other, &cache).unwrap();
    let result = local_cleanup(&manager, json!([{"kind":"download","id":id}]));
    assert_eq!(result["results"][0]["status"], "skipped");
    assert!(other.join(name).exists());
}

#[test]
fn local_storage_counts_manager_files_once_and_excludes_unrelated_data() {
    use std::{fs, os::unix::fs::symlink};
    let (_temp, manager) = manager();
    let root = &manager.root;
    fs::create_dir(root.join("manager-logs")).unwrap();
    fs::write(root.join("manager-logs/stdout.log"), "manager").unwrap();
    fs::write(root.join("update.log"), "update").unwrap();
    fs::hard_link(
        root.join("update.log"),
        root.join("manager-logs/stderr.log"),
    )
    .unwrap();
    fs::write(root.join("unrelated"), "private").unwrap();
    symlink(root.join("unrelated"), root.join("manager.json")).unwrap();
    let runner = storage_runner(&manager, 1, false);
    fs::create_dir(&runner).unwrap();
    let record_bytes = root.join("records/1.json").metadata().unwrap().len();
    assert_eq!(local_storage(&manager)["manager"], record_bytes + 13);
}
