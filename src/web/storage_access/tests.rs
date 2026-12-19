use super::*;
use crate::web::header;
use serde_json::json;
use tiny_http::TestRequest;

#[test]
fn only_a_confirmed_local_browser_with_the_current_key_can_clean_up() {
    let root = tempfile::tempdir().unwrap();
    let request = || {
        TestRequest::new()
            .with_header(header("Host", "127.0.0.1:8787"))
            .with_header(header("Origin", "http://127.0.0.1:8787"))
    };
    let key = issue(root.path()).unwrap();
    let payload = json!({"access": key, "confirm": true});
    let allowed = |request: TestRequest, data: &Value| {
        require_local(&request.into(), Some(&key), data).is_ok()
    };
    assert!(allowed(request(), &payload));
    assert!(!allowed(request(), &json!({"confirm":true})));
    assert!(!allowed(request(), &json!({"access":key})));
    for addr in ["192.168.1.20:5000", "100.80.1.3:5000"] {
        assert!(!allowed(
            request().with_remote_addr(addr.parse().unwrap()),
            &payload
        ));
    }
    for field in ["Forwarded", "X-Forwarded-For", "Tailscale-User-Login"] {
        assert!(!allowed(
            request().with_header(header(field, "proxy")),
            &payload
        ));
    }
    assert!(!allowed(TestRequest::new(), &payload));
    let rotated = issue(root.path()).unwrap();
    assert!(require_local(&request().into(), Some(&rotated), &payload).is_err());
    assert!(require_local(&request().into(), None, &payload).is_err());
}

#[test]
fn the_http_server_allows_only_confirmed_cleanup_from_the_launched_dashboard() {
    use crate::{core::Manager, github::Auth, native::Native, web::handle};
    use std::{fs, sync::Arc, thread, time::Duration};

    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let manager = Manager::new(
        root.into(),
        Arc::new(Native::new(root.into(), "/unused".into())),
    )
    .unwrap();
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", server.server_addr());
    let client = ureq::Agent::config_builder()
        .proxy(None)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .new_agent();
    let key = issue(root).unwrap();
    let url = launch_url(root);
    assert!(!url.contains(&key));
    let (_, ticket) = url.split_once("#storage-launch=").unwrap();
    let downloads = root.join("downloads");
    fs::create_dir(&downloads).unwrap();
    let archive = downloads.join("actions-runner-osx-arm64-2.328.0.tar.gz");
    fs::write(&archive, "fixture").unwrap();
    thread::scope(|scope| {
        scope.spawn(|| {
            let auth = Auth::default();
            // First serve without a key, even though a launch file is still on disk.
            for storage_key in [None, None].into_iter().chain([Some(key.as_str()); 8]) {
                let request = server
                    .recv_timeout(Duration::from_secs(6))
                    .unwrap()
                    .unwrap();
                handle(request, &manager, &auth, storage_key);
            }
        });
        let listing = client
            .get(format!("{origin}/api/storage/local"))
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        assert!(!listing.contains(&key));
        let inventory: Value = serde_json::from_str(&listing).unwrap();
        let id = inventory["archives"][0]["id"].as_str().unwrap();
        let cleanup = |proof: &str, confirm: bool, proxy: bool| {
            let mut request = client
                .post(format!("{origin}/api/storage/cleanup"))
                .header("Content-Type", "application/json")
                .header("Origin", &origin)
                .header("X-Mactions", "1");
            if proxy {
                request = request.header("X-Forwarded-For", "100.64.1.2");
            }
            request
                .send(
                    json!({"access":proof,"confirm":confirm,"items":[{"kind":"download","id":id}]})
                        .to_string(),
                )
                .unwrap()
                .status()
        };
        assert!(cleanup(&key, true, false).is_client_error());
        let redeem = |proxy: bool| {
            let mut request = client
                .post(format!("{origin}/api/storage/session"))
                .header("Content-Type", "application/json")
                .header("Origin", &origin)
                .header("X-Mactions", "1");
            if proxy {
                request = request.header("X-Forwarded-For", "100.64.1.2");
            }
            request.send(json!({"ticket":ticket}).to_string()).unwrap()
        };
        assert!(cleanup(ticket, true, false).is_client_error());
        assert!(redeem(true).status().is_client_error());
        let mut response = redeem(false);
        assert!(response.status().is_success());
        assert_eq!(response.headers()["cache-control"], "no-store");
        let session: Value =
            serde_json::from_str(&response.body_mut().read_to_string().unwrap()).unwrap();
        assert_eq!(session, json!({"access":key}));
        assert!(redeem(false).status().is_client_error());
        assert!(cleanup("", true, false).is_client_error());
        assert!(cleanup(&key, false, false).is_client_error());
        assert!(cleanup(&key, true, true).is_client_error());
        assert!(archive.exists());
        assert!(cleanup(&key, true, false).is_success());
        assert!(!archive.exists());
    });
}

#[test]
fn only_the_managed_listener_rotates_access_and_expires_pending_launches() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let listener = |addr: &str| for_listener(root, Some(addr.parse().unwrap()));
    let key = listener("127.0.0.1:8787").unwrap();
    let ticket = write_ticket(root).unwrap();
    for addr in ["127.0.0.1:9000", "192.168.1.5:8787", "[::1]:8787"] {
        assert!(listener(addr).is_none());
    }
    consume_ticket(root, &ticket).unwrap();
    let ticket = write_ticket(root).unwrap();
    assert_ne!(listener("0.0.0.0:8787").unwrap(), key);
    assert!(consume_ticket(root, &ticket).is_err());
}

#[test]
fn superseded_expired_and_concurrent_launches_cannot_reuse_a_ticket() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let old = write_ticket(root).unwrap();
    let expired = write_ticket(root).unwrap();
    assert!(consume_ticket(root, &old).is_err());
    File::open(root.join(TICKET))
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    assert!(consume_ticket(root, &expired).is_err());
    let ticket = write_ticket(root).unwrap();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| consume_ticket(root, &ticket).is_ok());
        let second = consume_ticket(root, &ticket).is_ok();
        assert_ne!(first.join().unwrap(), second);
    });
}

#[test]
fn an_exchange_cannot_consume_a_newer_concurrent_launch() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let first = write_ticket(root).unwrap();
    std::thread::scope(|scope| {
        let exchange = scope.spawn(|| consume_ticket(root, &first).is_ok());
        let second = write_ticket(root).unwrap();
        exchange.join().unwrap();
        consume_ticket(root, &second).unwrap();
    });
}
