use super::*;
use crate::native::test_api::{serve, Reply, Seen};
use serde_json::{json, Value};
use std::{fs, os::unix::fs::PermissionsExt};

fn github(handler: impl Fn(&Seen) -> Reply + Send + 'static) -> (tempfile::TempDir, Manager) {
    github_at(&serve(handler))
}

fn github_at(base: &str) -> (tempfile::TempDir, Manager) {
    let temp = tempfile::tempdir().unwrap();
    let gh = temp.path().join("gh");
    fs::write(&gh, "#!/bin/sh\necho fake-token\n").unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    let native = Native::with_api_base(temp.path().into(), gh, base);
    let manager = Manager::new(temp.path().into(), Arc::new(native)).unwrap();
    (temp, manager)
}

fn get(manager: &Manager, path: &str) -> Value {
    let mut request = TestRequest::new()
        .with_method(Method::Get)
        .with_path(path)
        .into();
    let (status, _, body) = route(&mut request, manager, &Auth::default(), None).unwrap();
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

fn cleanup_request(payload: Value) -> TestRequest {
    TestRequest::new()
        .with_method(Method::Post)
        .with_path("/api/storage/github/cleanup")
        .with_header(header("Content-Type", "application/json"))
        .with_header(header("X-Mactions", "1"))
        .with_header(header("Host", "127.0.0.1:8787"))
        .with_header(header("Origin", "http://127.0.0.1:8787"))
        .with_body(payload.to_string().leak())
}

fn cleanup(manager: &Manager, items: Value) -> Value {
    let access = storage_access::issue(&manager.root).unwrap();
    let mut request = cleanup_request(json!({"access":access,"confirm":true,"items":items})).into();
    let (_, _, body) = route(&mut request, manager, &Auth::default(), Some(&access)).unwrap();
    serde_json::from_str(&body).unwrap()
}

#[test]
fn deletes_only_reviewed_github_items_by_exact_id_in_each_repository() {
    let (send, received) = std::sync::mpsc::channel();
    let (_root, manager) = github(move |seen| {
        send.send(format!("{} {}", seen.method, seen.path)).unwrap();
        Reply::status(204, "")
    });
    let result = cleanup(
        &manager,
        json!([
            {"kind":"artifact","id":"9007199254740993","repository":"org/a"},
            {"kind":"cache","id":"93","repository":"org/b"}
        ]),
    );
    assert_eq!(
        received.try_iter().collect::<Vec<_>>(),
        [
            "DELETE /repos/org/a/actions/artifacts/9007199254740993",
            "DELETE /repos/org/b/actions/caches/93",
        ]
    );
    assert_eq!(
        result["results"],
        json!([
            {"kind":"artifact","id":"9007199254740993","repository":"org/a","status":"deleted","message":""},
            {"kind":"cache","id":"93","repository":"org/b","status":"deleted","message":""}
        ])
    );
}

#[test]
fn losing_the_github_response_after_a_delete_leaves_the_outcome_unknown() {
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        thread,
    };

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (_root, manager) = github_at(&format!("http://{}", listener.local_addr().unwrap()));
    let server = thread::spawn(move || {
        let (connection, _) = listener.accept().unwrap();
        let mut lines = BufReader::new(connection).lines();
        assert_eq!(
            lines.next().unwrap().unwrap(),
            "DELETE /repos/org/a/actions/artifacts/7 HTTP/1.1"
        );
        // Read the entire request, then close the connection without a response.
        assert!(lines.any(|line| line.unwrap().is_empty()));
    });
    let response = cleanup(
        &manager,
        json!([{"kind":"artifact","id":"7","repository":"org/a"}]),
    );
    let result = &response["results"][0];
    assert_eq!(result["status"], "unknown");
    assert!(result["message"].as_str().unwrap().contains("Refresh"));
    server.join().unwrap();
}

#[test]
fn an_unreadable_delete_response_does_not_make_the_item_retryable() {
    let (_root, manager) = github(|_| Reply::status(200, "{"));
    let response = cleanup(
        &manager,
        json!([{"kind":"cache","id":"7","repository":"org/a"}]),
    );
    assert_eq!(response["results"][0]["status"], "unknown");
}

#[test]
fn cleanup_distinguishes_permission_failures_and_missing_targets_from_gateway_timeouts() {
    let (_root, manager) = github(|seen| match seen.path.as_str() {
        "/repos/org/a/actions/artifacts/7" => Reply::status(403, "Forbidden"),
        "/repos/org/a/actions/caches/7" => Reply::status(204, ""),
        "/repos/org/b/actions/caches/7" => Reply::status(404, "Not Found"),
        "/repos/org/b/actions/artifacts/7" => Reply::status(504, "Gateway Timeout"),
        _ => Reply::status(400, "unexpected request"),
    });
    let results = &cleanup(
        &manager,
        json!([
            {"kind":"artifact","id":"7","repository":"org/a"},
            {"kind":"cache","id":"7","repository":"org/a"},
            {"kind":"cache","id":"7","repository":"org/b"},
            {"kind":"artifact","id":"7","repository":"org/b"}
        ]),
    )["results"];
    for index in [0, 2] {
        assert_eq!(results[index]["status"], "failed");
        assert!(results[index]["message"]
            .as_str()
            .unwrap()
            .contains("Actions write"));
    }
    assert_eq!(results[1]["status"], "deleted");
    assert_eq!(results[3]["status"], "unknown");
    assert!(results[3]["message"].as_str().unwrap().contains("Refresh"));
}

#[test]
fn github_cleanup_requires_a_confirmed_host_request_even_when_github_allows_writes() {
    let (send, received) = std::sync::mpsc::channel();
    let (_root, manager) = github(move |_| {
        send.send(()).unwrap();
        Reply::status(204, "")
    });
    let access = storage_access::issue(&manager.root).unwrap();
    let items = json!([{"kind":"artifact","repository":"org/project","id":"7"}]);
    let confirmed = || cleanup_request(json!({"confirm":true,"access":access,"items":items}));
    for request in [
        cleanup_request(json!({"access":access,"items":items})),
        cleanup_request(json!({"confirm":true,"items":items})),
        confirmed().with_remote_addr("192.168.1.20:5131".parse().unwrap()),
        confirmed().with_remote_addr("100.80.1.3:5131".parse().unwrap()),
        confirmed().with_header(header("X-Forwarded-For", "100.80.1.3")),
    ] {
        assert!(route(
            &mut request.into(),
            &manager,
            &Auth::default(),
            Some(&access)
        )
        .is_err());
    }
    assert!(received.try_recv().is_err());
}

#[test]
fn cleanup_skips_invalid_or_repeated_github_targets_without_falling_back_to_keys() {
    let (send, received) = std::sync::mpsc::channel();
    let (_root, manager) = github(move |seen| {
        send.send(seen.path.clone()).unwrap();
        Reply::status(204, "")
    });
    let results = &cleanup(
        &manager,
        json!([
            {"repository":"org/r","kind":"cache","id":"42"},
            {"repository":"org/r","kind":"cache","id":"42"},
            {"repository":"org/r","kind":"cache","id":"?key=build"},
            {"repository":"org/r","kind":"cache","id":"0"},
            {"repository":"org/r","kind":"run","id":"42"},
            {"repository":"org/../other","kind":"artifact","id":"42"},
        ]),
    )["results"];
    assert_eq!(
        received.try_iter().collect::<Vec<_>>(),
        ["/repos/org/r/actions/caches/42"]
    );
    assert_eq!(results[0]["status"], "deleted");
    for item in &results.as_array().unwrap()[1..] {
        assert_eq!(item["status"], "skipped");
    }
}
