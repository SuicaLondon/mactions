use super::{local_runner, local_storage, storage_runner};
use std::{
    fs,
    os::unix::fs::symlink,
    time::{Duration, UNIX_EPOCH},
};

#[test]
fn runner_files_only_list_temporary_files_and_recognized_local_logs() {
    let (_temp, manager, backend) = local_runner::fixture();
    let root = storage_runner(&manager, 1, false);
    for dir in ["_work/_temp/job", "_diag", "logs", "_work/project"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    for name in [
        "_diag/Runner_1.log",
        "_diag/Worker_2.log",
        "logs/stderr.log",
        "logs/stdout.log",
        "_work/_temp/job/data",
        "_work/project/out",
        "_diag/private.log",
        "logs/secret",
        ".credentials",
    ] {
        let file = fs::File::create(root.join(name)).unwrap();
        file.set_len(18).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_millis(1_777_777_555_222))
            .unwrap();
    }
    symlink(root.join(".credentials"), root.join("_work/_temp/link")).unwrap();
    fs::hard_link(
        root.join(".credentials"),
        root.join("_work/_temp/hard-link"),
    )
    .unwrap();
    let inventory = local_storage(&manager);
    let runner = &inventory["runners"][0];
    assert_eq!(runner["stopped"], true);
    let files = runner["files"].as_array().unwrap();
    assert_eq!(files.len(), 5);
    for name in [
        "_diag/Runner_1.log",
        "_diag/Worker_2.log",
        "logs/stderr.log",
        "logs/stdout.log",
        "_work/_temp/job/data",
    ] {
        let item = files.iter().find(|file| file["name"] == name).unwrap();
        assert_eq!(item["modified"], 1_777_777_555_222u64);
        assert_eq!(item["bytes"], 18);
        assert_eq!(
            item["kind"],
            if name.starts_with("_work") {
                "temporary"
            } else {
                "log"
            }
        );
        assert!(!item["id"].as_str().unwrap().contains('/'));
    }
    backend.set_state("running");
    let busy = local_storage(&manager);
    assert_eq!(busy["runners"][0]["stopped"], false);
    assert_eq!(busy["runners"][0]["files"].as_array().unwrap().len(), 5);
}

fn select(runner: &serde_json::Value, name: &str) -> serde_json::Value {
    let file = runner["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == name)
        .unwrap();
    serde_json::json!({"kind":file["kind"],"id":file["id"]})
}

#[test]
fn cleanup_skips_an_incomplete_status_check_and_a_file_replaced_during_the_check() {
    let (_temp, manager, backend) = local_runner::fixture();
    let root = storage_runner(&manager, 1, false);
    fs::create_dir_all(root.join("_diag")).unwrap();
    let log = root.join("_diag/Runner_1.log");
    fs::write(&log, "original").unwrap();
    let inventory = local_storage(&manager);
    let items = serde_json::json!([select(&inventory["runners"][0], "_diag/Runner_1.log")]);
    backend.on_next_status(|| anyhow::bail!("Incomplete process list"));
    let result = super::local_cleanup(&manager, items.clone());
    assert_eq!(result["results"][0]["status"], "skipped");
    assert_eq!(fs::read_to_string(&log).unwrap(), "original");

    let path = log.clone();
    backend.on_next_status(move || {
        fs::rename(&path, root.join("saved.log"))?;
        fs::write(path, "replacement")?;
        Ok(())
    });
    let result = super::local_cleanup(&manager, items);
    assert_eq!(result["results"][0]["status"], "skipped");
    assert_eq!(fs::read_to_string(log).unwrap(), "replacement");
}

#[test]
fn cleanup_reports_an_unreadable_file_as_failed_but_skips_a_missing_file() {
    use std::os::unix::fs::PermissionsExt;
    let (_temp, manager, backend) = local_runner::fixture();
    let root = storage_runner(&manager, 1, false);
    fs::create_dir_all(root.join("_diag")).unwrap();
    let log = root.join("_diag/Runner_1.log");
    fs::write(&log, "original").unwrap();
    fs::set_permissions(&log, fs::Permissions::from_mode(0o000)).unwrap();
    let inventory = local_storage(&manager);
    let items = serde_json::json!([select(&inventory["runners"][0], "_diag/Runner_1.log")]);
    let result = super::local_cleanup(&manager, items);
    fs::set_permissions(&log, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(result["results"][0]["status"], "failed");
    assert!(result["results"][0]["message"]
        .as_str()
        .unwrap()
        .contains("permissions"));
    assert_eq!(fs::read_to_string(&log).unwrap(), "original");

    // Changing file permissions changes the identity. Review it again.
    let inventory = local_storage(&manager);
    let items = serde_json::json!([select(&inventory["runners"][0], "_diag/Runner_1.log")]);
    backend.on_next_status(move || {
        fs::remove_file(log)?;
        Ok(())
    });
    let result = super::local_cleanup(&manager, items);
    assert_eq!(result["results"][0]["status"], "skipped");
}

#[test]
fn runner_files_cleanup_rechecks_files_and_stopped_state_and_preserves_other_data() {
    let (_temp, manager, backend) = local_runner::fixture();
    let first = storage_runner(&manager, 1, false);
    let second = storage_runner(&manager, 2, false);
    for root in [&first, &second] {
        for dir in ["_work/_temp/job", "_diag", "logs"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in [
            "_work/_temp/job/report",
            "_diag/Runner_1.log",
            "_diag/Worker_2.log",
            "logs/stderr.log",
            "config.sh",
            ".credentials",
        ] {
            fs::write(root.join(file), "private files").unwrap();
        }
    }
    let inventory = local_storage(&manager);
    let a = &inventory["runners"][0];
    let b = &inventory["runners"][1];
    let items = serde_json::json!([
        select(a, "_work/_temp/job/report"),
        select(a, "_diag/Runner_1.log"),
        select(b, "logs/stderr.log"),
        select(b, "_diag/Worker_2.log")
    ]);
    backend.set_state("running");
    let skipped = super::local_cleanup(&manager, items.clone());
    assert!(skipped["results"]
        .as_array()
        .unwrap()
        .iter()
        .all(|result| result["status"] == "skipped"));
    assert_eq!(
        fs::read_to_string(first.join("_work/_temp/job/report")).unwrap(),
        "private files"
    );
    backend.set_state("stopped");
    fs::write(first.join("_diag/Runner_1.log"), "updated after preview").unwrap();
    let elsewhere = manager.root.join("other");
    fs::rename(second.join("_diag"), &elsewhere).unwrap();
    symlink(&elsewhere, second.join("_diag")).unwrap();
    let cleanup = super::local_cleanup(&manager, items);
    for (i, status) in ["deleted", "skipped", "deleted", "skipped"]
        .iter()
        .enumerate()
    {
        assert_eq!(cleanup["results"][i]["status"], *status);
    }
    assert!(!first.join("_work/_temp/job/report").exists());
    assert!(!second.join("logs/stderr.log").exists());
    assert!(elsewhere.join("Worker_2.log").exists());
    assert!(second.join("_work/_temp/job/report").exists());
    assert!(first.join("_diag/Runner_1.log").exists());
    for root in [&first, &second] {
        assert!(root.join("config.sh").exists());
        assert!(root.join(".credentials").exists());
    }
}

#[test]
fn runner_files_bound_the_list_keep_full_usage_and_skip_reenabled_runners() {
    let (_temp, manager, _backend) = local_runner::fixture();
    let root = storage_runner(&manager, 1, false);
    let temp = root.join("_work/_temp");
    fs::create_dir_all(&temp).unwrap();
    for index in 0..501 {
        fs::write(temp.join(index.to_string()), "x").unwrap();
    }
    let inventory = local_storage(&manager);
    let row = &inventory["runners"][0];
    assert_eq!(row["files_truncated"], true);
    assert_eq!(row["files"].as_array().unwrap().len(), 500);
    assert_eq!(row["temporary"], 501);
    let chosen = &row["files"][0];
    let mut runner = manager.get(1).unwrap();
    runner.enabled = true;
    runner.phase = "ready".into();
    manager.save(&runner).unwrap();
    let items = serde_json::json!([{"kind":"temporary","id":chosen["id"]}]);
    let denied = super::local_cleanup(&manager, items);
    assert_eq!(denied["results"][0]["status"], "skipped");
    assert_eq!(fs::read_dir(temp).unwrap().count(), 501);
}

#[test]
fn an_unmanaged_start_between_removals_protects_the_remaining_files() {
    let (_temp, manager, backend) = local_runner::fixture();
    let root = storage_runner(&manager, 1, false);
    fs::create_dir_all(root.join("_diag")).unwrap();
    let first = root.join("_diag/Runner_1.log");
    let second = root.join("_diag/Runner_2.log");
    fs::write(&first, "first").unwrap();
    fs::write(&second, "second").unwrap();
    let inventory = local_storage(&manager);
    let row = &inventory["runners"][0];
    backend.start_after_removal(first.clone());
    let result = super::local_cleanup(
        &manager,
        serde_json::json!([
            select(row, "_diag/Runner_1.log"),
            select(row, "_diag/Runner_2.log")
        ]),
    );
    assert_eq!(result["results"][0]["status"], "deleted");
    assert!(!first.exists());
    assert_eq!(result["results"][1]["status"], "skipped");
    assert!(second.exists());
}

#[test]
fn unreadable_records_are_retryable_while_missing_ones_are_skipped() {
    let (_temp, manager, _) = local_runner::fixture();
    let root = storage_runner(&manager, 1, false);
    fs::create_dir_all(root.join("_diag")).unwrap();
    fs::write(root.join("_diag/Runner_1.log"), "first").unwrap();
    let inventory = local_storage(&manager);
    let items = serde_json::json!([select(&inventory["runners"][0], "_diag/Runner_1.log")]);
    let record = manager.root.join("records/1.json");
    fs::write(&record, "corrupt").unwrap();
    let failed = super::local_cleanup(&manager, items.clone());
    assert_eq!(failed["results"][0]["status"], "failed");
    fs::remove_file(record).unwrap();
    let missing = super::local_cleanup(&manager, items);
    assert_eq!(missing["results"][0]["status"], "skipped");
    assert!(root.join("_diag/Runner_1.log").exists());
}
