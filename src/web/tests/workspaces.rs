use super::*;
use std::{fs, path::Path};

fn workspace(work: &Path, repository: &str, content: &str) {
    let (_, folder) = repository.split_once('/').unwrap();
    let checkout = format!("{folder}/{folder}");
    let evidence = work.join("_PipelineMapping").join(repository);
    fs::create_dir_all(&evidence).unwrap();
    fs::create_dir_all(work.join(&checkout)).unwrap();
    fs::write(work.join(&checkout).join("source"), content).unwrap();
    let mapping = json!({
        "repositoryName":repository,
        "pipelineDirectory":folder,
        "workspaceDirectory":checkout,
        "repositories":{(repository):{"repositoryPath":checkout}}
    });
    fs::write(
        evidence.join("PipelineFolder.json"),
        format!("\u{feff}{mapping}"),
    )
    .unwrap();
}

#[test]
fn lists_workspace_sizes_by_evidenced_repository_for_organization_runners() {
    let (_temp, manager, _backend) = local_runner::fixture();
    let work = storage_runner(&manager, 1, false).join("_work");
    workspace(&work, "test/api", "code");
    workspace(&work, "test/web", "ui");
    fs::create_dir(work.join("unknown")).unwrap();
    fs::write(work.join("unknown/data"), "other").unwrap();
    let inventory = local_storage(&manager);
    let runner = &inventory["runners"][0];
    let projects = runner["projects"].as_array().unwrap();
    assert_eq!(projects.len(), 3);
    assert_eq!(projects[0]["repository"], "test/api");
    assert_eq!(projects[0]["bytes"], 4);
    assert_eq!(projects[1]["directory"], "unknown");
    assert_eq!(projects[1]["bytes"], 5);
    assert!(projects[1]["id"].is_null());
    assert_eq!(projects[2]["repository"], "test/web");
    assert_eq!(projects[2]["bytes"], 2);
}
fn selection(inventory: &serde_json::Value, runner: usize, repository: &str) -> serde_json::Value {
    let project = inventory["runners"][runner]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["repository"] == repository)
        .unwrap();
    assert!(project["id"].is_string());
    json!({"kind":"workspace","id":project["id"]})
}

#[test]
fn removes_only_selected_projects_across_stopped_runners() {
    use std::os::unix::fs::symlink;
    let (_temp, manager, _) = local_runner::fixture();
    let first = storage_runner(&manager, 1, false);
    let second = storage_runner(&manager, 2, false);
    let work = first.join("_work");
    workspace(&work, "test/api", "api");
    workspace(&work, "test/other", "other");
    workspace(&second.join("_work"), "test/api", "api");
    fs::write(first.join(".credentials"), "private").unwrap();
    symlink(work.join("other"), work.join("api/dependency")).unwrap();
    let inventory = local_storage(&manager);
    let result = local_cleanup(
        &manager,
        json!([
            selection(&inventory, 0, "test/api"),
            selection(&inventory, 1, "test/api")
        ]),
    );
    assert_eq!(result["results"][0]["status"], "deleted");
    assert_eq!(result["results"][1]["status"], "deleted");
    assert!(!work.join("api").exists());
    assert!(!second.join("_work/api").exists());
    assert_eq!(
        fs::read_to_string(work.join("other/other/source")).unwrap(),
        "other"
    );
    assert!(work
        .join("_PipelineMapping/test/api/PipelineFolder.json")
        .exists());
    assert_eq!(
        fs::read_to_string(first.join(".credentials")).unwrap(),
        "private"
    );
}

#[test]
fn protects_running_transitioning_or_unverified_runners_even_after_review() {
    let (_temp, manager, backend) = local_runner::fixture();
    let work = storage_runner(&manager, 1, false).join("_work");
    workspace(&work, "test/api", "api");
    let selected = selection(&local_storage(&manager), 0, "test/api");
    for state in [
        "running",
        "loaded_without_process",
        "unmanaged_process",
        "unknown",
    ] {
        backend.set_state(state);
        let response = local_cleanup(&manager, json!([selected]));
        assert_eq!(response["results"][0]["status"], "skipped");
        let row = &local_storage(&manager)["runners"][0];
        assert_eq!(row["stopped"], false);
        assert!(row["projects"][0]["id"].is_null());
    }
    backend.set_state("stopped");
    for (enabled, phase) in [(true, "ready"), (false, "stopping"), (false, "failed")] {
        let mut runner = manager.get(1).unwrap();
        runner.enabled = enabled;
        runner.phase = phase.into();
        manager.save(&runner).unwrap();
        let response = local_cleanup(&manager, json!([selected]));
        assert_eq!(response["results"][0]["status"], "skipped");
        assert_eq!(manager.get(1).unwrap().phase, phase);
    }
    assert!(work.join("api/api/source").exists());
}

#[test]
fn skips_collisions_contradictory_checkout_paths_and_linked_checkouts() {
    use std::os::unix::fs::symlink;
    let (_temp, manager, _) = local_runner::fixture();
    let work = storage_runner(&manager, 1, false).join("_work");
    workspace(&work, "test/api", "api");
    let selected = selection(&local_storage(&manager), 0, "test/api");
    let path = work.join("_PipelineMapping/test/api/PipelineFolder.json");
    let record = fs::read_to_string(&path).unwrap();
    let mapping: serde_json::Value =
        serde_json::from_str(record.trim_start_matches('\u{feff}')).unwrap();
    let protected = || {
        let inventory = local_storage(&manager);
        assert_eq!(inventory["runners"][0]["projects"][0]["directory"], "api");
        assert!(inventory["runners"][0]["projects"][0]["id"].is_null());
        let result = local_cleanup(&manager, json!([selected]));
        assert_eq!(result["results"][0]["status"], "skipped");
        assert!(work.join("api/api/source").exists());
    };
    for checkout in ["../api", "api/../sibling", "/tmp/absolute", "api/linked"] {
        let mut changed = mapping.clone();
        changed["workspaceDirectory"] = json!(checkout);
        changed["repositories"]["test/api"]["repositoryPath"] = json!(checkout);
        if checkout == "api/linked" {
            symlink(&manager.root, work.join(checkout)).unwrap();
        }
        fs::write(&path, changed.to_string()).unwrap();
        protected();
    }
    let mut changed = mapping.clone();
    changed["repositories"]["test/other"] = json!({"repositoryPath":"other/other"});
    fs::write(&path, changed.to_string()).unwrap();
    protected();
    fs::write(&path, record).unwrap();
    workspace(&work, "other/api", "api");
    protected();
}

#[test]
fn unrelated_mapping_files_do_not_hide_known_or_unknown_workspaces() {
    let (_temp, manager, _backend) = local_runner::fixture();
    let work = storage_runner(&manager, 1, false).join("_work");
    workspace(&work, "test/api", "api");
    fs::create_dir(work.join("empty")).unwrap();
    fs::write(work.join("_PipelineMapping/.DS_Store"), "metadata").unwrap();
    let inventory = local_storage(&manager);
    assert_eq!(
        inventory["runners"][0]["projects"][0]["repository"],
        "test/api"
    );
    assert_eq!(inventory["runners"][0]["projects"][1]["directory"], "empty");
}

#[test]
fn conflicting_pipeline_paths_invalidate_old_selections() {
    let (_temp, manager, _) = local_runner::fixture();
    let work = storage_runner(&manager, 1, false).join("_work");
    workspace(&work, "test/api", "api");
    let selected = selection(&local_storage(&manager), 0, "test/api");
    let other = work.join("_PipelineMapping/test/other");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("PipelineFolder.json"),json!({
        "repositoryName":"test/other", "pipelineDirectory":"api",
        "workspaceDirectory":"api/api","repositories":{"test/other":{"repositoryPath":"api/api"}}
    }).to_string()).unwrap();
    let result = local_cleanup(&manager, json!([selected]));
    assert_eq!(result["results"][0]["status"], "skipped");
    assert!(work.join("api/api/source").exists());
}

#[test]
fn conflicting_workspace_or_checkout_claims_protect_reviewed_directories() {
    for field in ["workspaceDirectory", "repositoryPath"] {
        let (_temp, manager, _) = local_runner::fixture();
        let work = storage_runner(&manager, 1, false).join("_work");
        workspace(&work, "test/api", "api");
        let selected = selection(&local_storage(&manager), 0, "test/api");
        let other = work.join("_PipelineMapping/test/other");
        fs::create_dir_all(&other).unwrap();
        let mut record = json!({
            "repositoryName":"test/other", "pipelineDirectory":"other",
            "workspaceDirectory":"other/other", "repositories":{"test/other":{"repositoryPath":"other/other"}}
        });
        if field == "workspaceDirectory" {
            record[field] = json!("API/api");
        } else {
            record["repositories"]["test/extra"] = json!({"repositoryPath":"api/shared"});
        }
        fs::write(other.join("PipelineFolder.json"), record.to_string()).unwrap();
        let result = local_cleanup(&manager, json!([selected]));
        assert_eq!(result["results"][0]["status"], "skipped");
        assert!(work.join("api/api/source").exists());
    }
}

fn add_checkout(work: &Path, path: &str) {
    let mapping = work.join("_PipelineMapping/test/api/PipelineFolder.json");
    let text = fs::read_to_string(&mapping).unwrap();
    let mut record: serde_json::Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
    record["repositories"]["test/lib"] = json!({"repositoryPath":path});
    fs::write(mapping, record.to_string()).unwrap();
    fs::create_dir_all(work.join(path)).unwrap();
}

#[test]
fn interrupted_cleanup_preserves_checkout_evidence_and_requires_fresh_review() {
    use std::os::unix::fs::PermissionsExt;
    let (_temp, manager, _) = local_runner::fixture();
    let work = storage_runner(&manager, 1, false).join("_work");
    workspace(&work, "test/api", "api");
    add_checkout(&work, "api/api/deps/lib");
    let deps = work.join("api/api/deps");
    fs::write(work.join("api/output"), "build").unwrap();
    // Allow files to be removed, then block removal of the nested checkout.
    fs::set_permissions(&deps, fs::Permissions::from_mode(0o500)).unwrap();
    let original = selection(&local_storage(&manager), 0, "test/api");
    let result = local_cleanup(&manager, json!([original]));
    fs::set_permissions(&deps, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(result["results"][0]["status"], "skipped");
    let warning = result["results"][0]["message"].as_str().unwrap();
    assert!(warning.contains("already be deleted"));
    assert!(warning.contains("review"));
    assert!(!work.join("api/output").exists());
    assert!(deps.join("lib").is_dir());

    let remainder = selection(&local_storage(&manager), 0, "test/api");
    assert_ne!(original, remainder);
    let stale = local_cleanup(&manager, json!([original]));
    assert_eq!(stale["results"][0]["status"], "skipped");
    assert!(deps.join("lib").is_dir());
    let reviewed = local_cleanup(&manager, json!([remainder]));
    assert_eq!(reviewed["results"][0]["status"], "deleted");
    assert!(!work.join("api").exists());
}

#[test]
fn unchanged_workspace_can_retry_after_permissions_are_fixed() {
    use std::os::unix::fs::PermissionsExt;
    let (_temp, manager, _) = local_runner::fixture();
    let work = storage_runner(&manager, 1, false).join("_work");
    workspace(&work, "test/api", "api");
    add_checkout(&work, "api/lib");
    let checkout = work.join("api/lib");
    fs::write(checkout.join("source"), "locked file").unwrap();
    fs::set_permissions(&checkout, fs::Permissions::from_mode(0o500)).unwrap();
    let selected = selection(&local_storage(&manager), 0, "test/api");
    let result = local_cleanup(&manager, json!([selected]));
    fs::set_permissions(&checkout, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(result["results"][0]["status"], "failed");
    assert!(checkout.join("source").exists());
    assert!(work.join("api/api").is_dir());
    let retry = local_cleanup(&manager, json!([selected]));
    assert_eq!(retry["results"][0]["status"], "deleted");
    assert!(!work.join("api").exists());
}

#[test]
fn workspace_replaced_during_status_check_is_never_removed() {
    let (_temp, manager, backend) = local_runner::fixture();
    let work = storage_runner(&manager, 1, false).join("_work");
    workspace(&work, "test/api", "original");
    let selected = selection(&local_storage(&manager), 0, "test/api");
    let path = work.clone();
    backend.on_next_status(move || {
        fs::rename(path.join("api"), path.join("saved"))?;
        workspace(&path, "test/api", "replacement");
        Ok(())
    });
    let result = local_cleanup(&manager, json!([selected]));
    assert_eq!(result["results"][0]["status"], "skipped");
    assert_eq!(
        fs::read_to_string(work.join("api/api/source")).unwrap(),
        "replacement"
    );
    assert_eq!(
        fs::read_to_string(work.join("saved/api/source")).unwrap(),
        "original"
    );
}
