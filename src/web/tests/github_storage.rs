use super::*;
use crate::native::test_api::{serve, Reply, Seen};
use serde_json::{json, Value};
use std::{fs, os::unix::fs::PermissionsExt};

fn github(handler: impl Fn(&Seen) -> Reply + Send + 'static) -> (tempfile::TempDir, Manager) {
    let temp = tempfile::tempdir().unwrap();
    let gh = temp.path().join("gh");
    fs::write(&gh, "#!/bin/sh\necho fake-token\n").unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    let native = Native::with_api_base(temp.path().into(), gh, &serve(handler));
    let manager = Manager::new(temp.path().into(), Arc::new(native)).unwrap();
    (temp, manager)
}

fn get(manager: &Manager, path: &str) -> Value {
    let mut request = TestRequest::new()
        .with_method(Method::Get)
        .with_path(path)
        .into();
    let (status, _, body) = route(&mut request, manager, &Auth::default()).unwrap();
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).unwrap()
}

#[test]
fn discovers_scoped_repositories_across_pages_once_per_registration() {
    let (_root, manager) = github(|seen| {
        assert_eq!(seen.method, "GET");
        match seen.path.as_str() {
            "/orgs/org/repos?per_page=100&type=all&sort=updated&page=1" => {
                Reply::json(json!(vec![json!({"full_name":"org/a"}); 100]))
            }
            "/orgs/org/repos?per_page=100&type=all&sort=updated&page=2" => {
                Reply::json(json!([{"full_name":"Org/A"},{"full_name":"org/b"}]))
            }
            _ => Reply::status(500, "unexpected request"),
        }
    });
    assert_eq!(
        get(&manager, "/api/storage/github/repositories")["repositories"],
        json!([])
    );
    assert_eq!(
        get(
            &manager,
            "/api/storage/github/repositories?organization=org"
        ),
        json!({"repositories":["org/a","org/b"],"messages":[]})
    );
    assert_eq!(
        get(
            &manager,
            "/api/storage/github/repositories?repository=org%2Fb"
        )["repositories"],
        json!(["org/b"])
    );
}

#[test]
fn measures_distinct_live_artifacts_and_reported_cache_capacity() {
    let (_root, manager) = github(|seen| {
        assert_eq!(seen.method, "GET");
        match seen.path.as_str() {
            "/repos/org/a/actions/artifacts?per_page=100&page=1" => Reply::json(
                json!({"artifacts":(0..100).map(|id| json!({"id":id,"size_in_bytes":10,"expired":id==0})).collect::<Vec<_>>(), "total_count":101}),
            ),
            "/repos/org/a/actions/artifacts?per_page=100&page=2" => Reply::json(
                json!({"artifacts":[{"id":99,"size_in_bytes":10,"expired":false},{"id":100,"size_in_bytes":11,"expired":false}], "total_count":101}),
            ),
            "/repos/org/a/actions/cache/usage" => {
                Reply::json(json!({"active_caches_size_in_bytes":123}))
            }
            "/repos/org/a/actions/cache/storage-limit" => {
                Reply::json(json!({"max_cache_size_gb":3}))
            }
            _ => Reply::status(500, "unexpected request"),
        }
    });
    let value = get(&manager, "/api/storage/github/usage?repository=org%2Fa");
    assert_eq!(
        value,
        json!({"artifacts":1001,"caches":123,"cache_limit":3_221_225_472u64,"messages":[]})
    );
}

#[test]
fn retains_partial_results_on_rate_limits_and_missing_permissions() {
    let (_root, manager) = github(|seen| match seen.path.as_str() {
        "/repos/org/a/actions/artifacts?per_page=100&page=1" => Reply::json(
            json!({"artifacts":(0..100).map(|id| json!({"id":id,"size_in_bytes":10,"expired":false})).collect::<Vec<_>>(), "total_count":101}),
        ),
        "/repos/org/a/actions/artifacts?per_page=100&page=2" => {
            Reply::status(403, r#"{"message":"API rate limit exceeded"}"#)
        }
        "/repos/org/a/actions/cache/usage" => Reply::status(403, "Forbidden"),
        "/repos/org/a/actions/cache/storage-limit" => Reply::status(404, "Not found"),
        _ => Reply::status(500, "unexpected request"),
    });
    let value = get(&manager, "/api/storage/github/usage?repository=org%2Fa");
    assert_eq!(value["artifacts"], 1000);
    assert_eq!(value["caches"], Value::Null);
    assert_eq!(value["cache_limit"], Value::Null);
    let messages = value["messages"].to_string();
    assert!(messages.contains("rate limit"), "{messages}");
    assert!(messages.contains("Actions read"), "{messages}");
}

#[test]
fn managed_scope_keeps_registered_repositories_when_organization_discovery_is_limited() {
    let (_root, manager) = github(|seen| {
        assert!(seen.path.starts_with("/orgs/test/repos?"));
        Reply::status(429, "Try later")
    });
    storage_runner(&manager, 1, true);
    storage_runner(&manager, 2, false);
    let mut repo = manager.get(2).unwrap();
    repo.target = crate::core::Target::new("repo", "test/registered").unwrap();
    manager.save(&repo).unwrap();
    let data = get(&manager, "/api/storage/github/repositories");
    assert_eq!(data["repositories"], json!(["test/registered"]));
    let warnings = data["messages"].as_array().unwrap();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].to_string().contains("rate limit"));
}

#[test]
fn marks_the_scan_cap_and_never_assumes_a_default_cache_limit() {
    let (_root, manager) = github(|seen| {
        if let Some(page) = seen
            .path
            .strip_prefix("/repos/org/a/actions/artifacts?per_page=100&page=")
        {
            let page = page.parse::<usize>().unwrap();
            assert!((1..=10).contains(&page));
            let entries = (0..100)
                .map(|n| json!({"id":page*100+n, "expired":false, "size_in_bytes":2}))
                .collect::<Vec<_>>();
            return Reply::json(json!({"artifacts":entries, "total_count":1001}));
        }
        if seen.path.ends_with("/cache/usage") {
            return Reply::json(json!({"active_caches_size_in_bytes":0}));
        }
        Reply::json(json!({}))
    });
    let data = get(&manager, "/api/storage/github/usage?repository=org%2Fa");
    assert_eq!(data["artifacts"], 2000);
    assert_eq!(data["caches"], 0);
    assert_eq!(data["cache_limit"], Value::Null);
    assert!(data["messages"][0]
        .to_string()
        .contains("first 1000 artifacts"));
}

#[test]
fn details_keep_exact_ids_and_use_creation_for_artifacts_and_last_access_for_caches() {
    let (_root, manager) = github(|seen| {
        assert_eq!(seen.method, "GET");
        match seen.path.as_str() {
            "/repos/org/a/actions/artifacts?per_page=100&page=1" => Reply::json(json!({
                "total_count": 2,
                "artifacts": [
                    {"id":9007199254740993u64, "name":"build", "size_in_bytes":120, "expired":false,
                        "created_at":"2026-01-01T00:00:00Z", "updated_at":"2026-04-01T00:00:00Z"},
                    {"id":2, "name":"old", "expired":true}
                ]
            })),
            "/repos/org/a/actions/caches?per_page=100&page=1" => Reply::json(json!({
                "total_count": 1,
                "actions_caches": [
                    {"id":3,"key":"build","size_in_bytes":1024,"ref":"refs/heads/main",
                        "created_at":"2026-01-01T00:00:00Z","last_accessed_at":"2026-02-01T00:00:00Z"}
                ]
            })),
            _ => Reply::status(500, "Unexpected request"),
        }
    });
    let data = get(&manager, "/api/storage/github/items?repository=org%2Fa");
    assert_eq!(
        data,
        json!({
            "artifacts": {"items": [{"id":"9007199254740993","name":"build","bytes":120,"date":"2026-01-01T00:00:00Z"}], "error":null},
            "caches": {"items": [{"id":"3","name":"build","bytes":1024,"date":"2026-02-01T00:00:00Z","ref":"refs/heads/main"}], "error":null}
        })
    );
}

#[test]
fn detail_reports_unavailable_cache_pages_and_retains_partial_same_name_artifacts() {
    let (_root, manager) = github(|seen| match seen.path.as_str() {
        "/repos/org/a/actions/artifacts?per_page=100&page=1" => Reply::json(json!({
            "total_count":101,
            "artifacts":(1..=100).map(|id| json!({"id":id, "name":"release", "size_in_bytes":id, "expired":false, "created_at":"2026-01-01T00:00:00Z"})).collect::<Vec<_>>(),
        })),
        "/repos/org/a/actions/artifacts?per_page=100&page=2" => Reply::status(429, "Slow down"),
        "/repos/org/a/actions/caches?per_page=100&page=1" => Reply::status(403, "Forbidden"),
        _ => Reply::status(500, "Unexpected request"),
    });
    let data = get(&manager, "/api/storage/github/items?repository=org%2Fa");
    let artifacts = &data["artifacts"];
    assert_eq!(artifacts["items"].as_array().unwrap().len(), 100);
    assert_eq!(artifacts["items"][99]["id"], "100");
    assert!(artifacts["error"].to_string().contains("rate limit"));
    assert_eq!(data["caches"]["items"], json!([]));
    let error = data["caches"]["error"].to_string();
    assert!(error.contains("Actions read"), "{error}");
}
