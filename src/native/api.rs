//! GitHub REST transport over one keep-alive HTTPS pool, authenticated with the CLI's token.
use super::commands::run;
use crate::core::ApiResponseError;
use anyhow::{bail, ensure, Context, Result};
use std::{
    path::Path,
    process::Command,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};
use ureq::{
    config::RedirectAuthHeaders,
    http::{self, Response},
    tls::{RootCerts, TlsConfig, TlsProvider},
    Agent, Body, Proxy,
};

const API_VERSION: &str = "2022-11-28";
const RESPONSE_LIMIT: u64 = 2 * 1024 * 1024;
// Reread the token so sign-in changes made with `gh auth` apply without restarting the manager.
const TOKEN_TTL: Duration = Duration::from_secs(60);
// How long requests wait for one run of `gh auth token`.
const TOKEN_WAIT: Duration = Duration::from_secs(15);
// That command can also renew the sign-in, and killing it midway can lose the sign-in. The waits
// that gh 2.108.0 allows itself add up to 8 minutes, so only a stuck process reaches this.
const TOKEN_LIMIT: Duration = Duration::from_secs(600);
// A read that has not reported a minute after its limit never will, so another one may start.
const TOKEN_LOST: Duration = TOKEN_LIMIT.saturating_add(Duration::from_secs(60));
const AUTH_MISSING: &str =
    "GitHub authentication is missing or expired. Run `mactions auth login` on this Mac";

pub(super) struct Api {
    base: String,
    agent: Agent,
    /// The condition variable signals each finished read.
    token: Arc<(Mutex<Token>, Condvar)>,
    token_wait: Duration,
}

/// The reads of `gh auth token` that requests share. Only one runs at a time, because two could
/// renew the same sign-in twice.
#[derive(Default)]
struct Token {
    /// When the running read started.
    reading: Option<Instant>,
    last: Option<TokenRead>,
}

struct TokenRead {
    started: Instant,
    finished: Instant,
    result: Result<String, String>,
}

impl Token {
    /// Records a finished read, unless it was given up as lost.
    fn finish(&mut self, started: Instant, result: Result<String, String>) {
        if self.reading == Some(started) {
            self.reading = None;
            self.last = Some(TokenRead {
                started,
                finished: Instant::now(),
                result,
            });
        }
    }
}

pub(super) struct Reply {
    pub(super) body: String,
    /// Classic OAuth tokens list their scopes; fine-grained and app tokens omit the header.
    pub(super) scopes: Option<Vec<String>>,
}

struct Failure<'a> {
    endpoint: &'a str,
    status: u16,
    needed_scopes: &'a str,
    granted_scopes: &'a str,
    sso: bool,
    body: &'a str,
}

impl Api {
    pub(super) fn new(base: impl Into<String>) -> Self {
        Self::with_proxy(base, Proxy::try_from_env())
    }

    /// ureq never bypasses a proxy for loopback, so test servers are reached directly.
    #[cfg(test)]
    pub(super) fn without_proxy(base: impl Into<String>) -> Self {
        Self::with_proxy(base, None)
    }

    fn with_proxy(base: impl Into<String>, proxy: Option<Proxy>) -> Self {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let agent = Agent::config_builder()
            .http_status_as_error(false)
            .tls_config(tls)
            .proxy(proxy)
            .timeout_global(Some(Duration::from_secs(45)))
            // Keep a warm connection for each parallel activity reader. The pool-wide limit
            // defaults to 10 and would otherwise cap the per-host one.
            .max_idle_connections(16)
            .max_idle_connections_per_host(16)
            .max_idle_age(Duration::from_secs(60))
            .redirect_auth_headers(RedirectAuthHeaders::SameHost)
            .user_agent(concat!("mactions/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Self {
            base: base.into(),
            agent,
            token: Arc::default(),
            token_wait: TOKEN_WAIT,
        }
    }

    /// Sends one request, rereading the token once if GitHub rejects a cached one.
    pub(super) fn request(
        &self,
        gh: &Path,
        method: &str,
        endpoint: &str,
        body: Option<&[u8]>,
        fresh_token: bool,
    ) -> Result<Reply> {
        let mut response = self.send(&self.token(gh, fresh_token)?, method, endpoint, body)?;
        if response.status() == 401 && !fresh_token {
            response = self.send(&self.token(gh, true)?, method, endpoint, body)?;
        }
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned()
        };
        let status = response.status().as_u16();
        let granted_scopes = header("x-oauth-scopes");
        let needed_scopes = header("x-accepted-oauth-scopes");
        let scopes = response
            .headers()
            .contains_key("x-oauth-scopes")
            .then(|| scope_list(&granted_scopes));
        let sso = response.headers().contains_key("x-github-sso");
        let exhausted = header("x-ratelimit-remaining") == "0";
        let text = response
            .body_mut()
            .with_config()
            .limit(RESPONSE_LIMIT)
            .read_to_string();
        if !(200..300).contains(&status) {
            let body = text.unwrap_or_default();
            if status == 429
                || (status == 403
                    && (exhausted || body.to_ascii_lowercase().contains("rate limit")))
            {
                bail!("GitHub rate limit reached. Wait before refreshing.");
            }
            let message = failure_message(&Failure {
                endpoint,
                status,
                needed_scopes: &needed_scopes,
                granted_scopes: &granted_scopes,
                sso,
                body: &body,
            });
            // A gateway can fail after GitHub has already applied the deletion.
            if method == "DELETE" && response.status().is_server_error() {
                bail!(ApiResponseError(message));
            }
            bail!(message);
        }
        let body = text.context(ApiResponseError(
            "GitHub returned invalid or oversized JSON",
        ))?;
        Ok(Reply { body, scopes })
    }

    fn send(
        &self,
        token: &str,
        method: &str,
        endpoint: &str,
        body: Option<&[u8]>,
    ) -> Result<Response<Body>> {
        let request = http::Request::builder()
            .method(method)
            .uri(format!(
                "{}/{}",
                self.base,
                endpoint.trim_start_matches('/')
            ))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", API_VERSION)
            .header("Authorization", format!("token {token}"));
        let result = match body {
            Some(bytes) => self.agent.run(
                request
                    .header("Content-Type", "application/json")
                    .body(bytes)?,
            ),
            None if matches!(method, "GET" | "HEAD" | "DELETE") => {
                self.agent.run(request.body(())?)
            }
            // Send an explicit empty body; GitHub rejects bodyless POSTs without a length.
            None => self.agent.run(request.body(&[][..])?),
        };
        result.context(ApiResponseError(
            "GitHub request failed. Check connectivity, API rate limits, and authorization, then retry",
        ))
    }

    /// Reads the token from GitHub CLI, which owns sign-in and keychain storage.
    fn token(&self, gh: &Path, fresh: bool) -> Result<String> {
        let asked = Instant::now();
        let (token, read_finished) = &*self.token;
        let mut state = token.lock().unwrap();
        loop {
            if let Some(read) = &state.last {
                let usable = match read.result {
                    // The account can change once a read has started.
                    _ if fresh => read.started >= asked,
                    Ok(_) => read.started.elapsed() < TOKEN_TTL,
                    // Requests that waited for a failed read share its failure. Later ones retry.
                    Err(_) => read.finished >= asked,
                };
                if usable {
                    return read.result.clone().map_err(anyhow::Error::msg);
                }
            }
            let reading = state
                .reading
                .filter(|started| started.elapsed() < TOKEN_LOST);
            // A running read may already have used up the wait. Otherwise each batch of requests
            // would wait for the same slow read again.
            let waited = reading.unwrap_or(asked).min(asked).elapsed();
            let Some(left) = self.token_wait.checked_sub(waited) else {
                bail!("GitHub CLI is taking too long to return the sign-in. Check this Mac for a keychain prompt, then retry");
            };
            if reading.is_none() {
                state.reading = Some(read_token(gh, &self.token)?);
            }
            state = read_finished.wait_timeout(state, left).unwrap().0;
        }
    }
}

/// Runs `gh auth token` on its own thread, so that it finishes even when no request waits for it
/// any more. Returns when the read started.
fn read_token(gh: &Path, shared: &Arc<(Mutex<Token>, Condvar)>) -> Result<Instant> {
    let mut command = Command::new(gh);
    command
        .args(["auth", "token", "--hostname", "github.com"])
        .env("GH_PROMPT_DISABLED", "1");
    let shared = Arc::clone(shared);
    let started = Instant::now();
    let read = move || {
        let result = run(&mut command, None, TOKEN_LIMIT).and_then(|output| {
            let token = output.text.trim();
            let valid = output.ok && !token.is_empty() && !token.contains(char::is_whitespace);
            ensure!(valid, AUTH_MISSING);
            Ok(token.to_owned())
        });
        let (token, read_finished) = &*shared;
        let result = result.map_err(|error| format!("{error:#}"));
        token.lock().unwrap().finish(started, result);
        read_finished.notify_all();
    };
    // `thread::spawn` would panic on failure, and the caller holds the lock.
    thread::Builder::new()
        .spawn(read)
        .context("Could not start reading the GitHub sign-in")?;
    Ok(started)
}

fn failure_message(failure: &Failure) -> &'static str {
    if failure.status == 401 {
        return AUTH_MISSING;
    }
    if missing_scope(failure).as_deref() == Some("admin:org") {
        return "The GitHub CLI login lacks the admin:org scope required for organization runners. Authorize GitHub again with \"Request organization runner management access\" selected, or run `gh auth refresh -h github.com -s admin:org` on this Mac";
    }
    if failure.sso || failure.body.contains("SAML") || failure.body.contains("SSO") {
        return "GitHub requires SSO authorization. Sign in to your organization on GitHub, authorize GitHub CLI, then check again";
    }
    if failure.body.contains("OAuth App access restrictions")
        || failure.body.contains("organization approval")
    {
        return "Organization approval is required. Ask an organization owner to approve GitHub CLI, then check again";
    }
    if matches!(failure.status, 403 | 404) {
        if failure.endpoint.contains("/actions/artifacts/")
            || failure.endpoint.contains("/actions/caches/")
        {
            return "GitHub denied access or could not find this item. Check Actions write permissions and refresh.";
        }
        if failure.endpoint.contains("/actions/artifacts?")
            || failure.endpoint.contains("/actions/caches?")
            || failure.endpoint.ends_with("/actions/cache/usage")
        {
            return "GitHub denied access or could not find this repository. Check Actions read permissions.";
        }
        if failure.endpoint.ends_with("/actions/cache/storage-limit") {
            return "Check repository Administration read permissions.";
        }
        // A 404 can hide an inaccessible repository; it is never sufficient proof of deletion.
        return "GitHub denied access or could not find the target. Check the target and runner administration permissions (repository Administration or organization Self-hosted runners). SSO or organization approval may also be required";
    }
    "GitHub request failed. Check connectivity, API rate limits, and authorization, then retry"
}

/// Mirrors GitHub CLI's scope suggestion: a client error names a scope the token lacks.
fn missing_scope(failure: &Failure) -> Option<String> {
    if !(400..500).contains(&failure.status) || failure.status == 422 {
        return None;
    }
    if failure.granted_scopes.trim().is_empty() {
        return None;
    }
    let mut granted = vec![];
    for scope in scope_list(failure.granted_scopes) {
        // admin: implies write: and read:, and write: implies read:.
        if let Some(name) = scope.strip_prefix("admin:") {
            granted.extend([format!("write:{name}"), format!("read:{name}")]);
        } else if let Some(name) = scope.strip_prefix("write:") {
            granted.push(format!("read:{name}"));
        }
        granted.push(scope);
    }
    scope_list(failure.needed_scopes)
        .into_iter()
        .find(|scope| !granted.contains(scope))
}

fn scope_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{failure_message, Api, Failure, TOKEN_LOST, TOKEN_TTL};
    use crate::activity::parallel_reads;
    use std::{
        fs,
        io::Write,
        net::TcpListener,
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
        thread,
        time::{Duration, Instant},
    };
    use ureq::Proxy;

    /// Runs `first` for the first read. Every later read finds a second account, as if the account
    /// had been switched right after the first read started.
    fn fake_gh(root: &Path, first: &str) -> PathBuf {
        let gh = root.join("gh");
        let script = format!(
            r#"#!/bin/sh
cd "${{0%/*}}"
answer='echo second-token'
[ -e reads ] || answer='{first}'
echo started >> reads
eval "$answer"
status=$?
echo finished >> reads
exit $status
"#
        );
        fs::write(&gh, script).unwrap();
        fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
        gh
    }

    #[test]
    fn simultaneous_requests_share_one_slow_read_and_one_wait() {
        let root = tempfile::tempdir().unwrap();
        let gh = fake_gh(root.path(), "sleep 2; echo first-token");
        let mut api = Api::without_proxy("http://127.0.0.1:0");
        api.token_wait = Duration::from_millis(500);
        let asked = Instant::now();
        // Eight at a time, so there are three batches, as when a page covers many repositories.
        let answers = parallel_reads(&[(); 24], |_| api.token(&gh, false));
        let waited = asked.elapsed();
        assert!(waited < api.token_wait * 2, "waited {waited:?}");
        for answer in answers {
            let error = answer.unwrap_err().to_string();
            assert!(error.contains("taking too long"), "{error}");
        }
        // The read was left to finish, and later requests get its token as soon as it arrives.
        api.token_wait = Duration::from_secs(10);
        for answer in parallel_reads(&[(); 8], |_| api.token(&gh, false)) {
            assert_eq!(answer.unwrap(), "first-token");
        }
        assert!(asked.elapsed() < api.token_wait);
        let reads = fs::read_to_string(root.path().join("reads")).unwrap();
        assert_eq!(reads, "started\nfinished\n");
    }

    #[test]
    fn fresh_checks_never_accept_a_read_from_before_an_account_switch() {
        let root = tempfile::tempdir().unwrap();
        let gh = fake_gh(root.path(), "sleep 2; echo first-token");
        let mut api = Api::without_proxy("http://127.0.0.1:0");
        api.token_wait = Duration::from_millis(100);
        assert!(api.token(&gh, false).is_err());
        // The first account's read is still running.
        api.token_wait = Duration::from_secs(10);
        for answer in parallel_reads(&[(); 8], |_| api.token(&gh, true)) {
            assert_eq!(answer.unwrap(), "second-token");
        }
        assert_eq!(api.token(&gh, false).unwrap(), "second-token");
        // The checks shared one read, which waited for the first one to finish.
        let reads = fs::read_to_string(root.path().join("reads")).unwrap();
        assert_eq!(reads, "started\nfinished\nstarted\nfinished\n");
    }

    #[test]
    fn requests_waiting_for_a_failed_read_share_its_failure() {
        let root = tempfile::tempdir().unwrap();
        let gh = fake_gh(root.path(), "sleep 1; false");
        let api = Api::without_proxy("http://127.0.0.1:0");
        for answer in parallel_reads(&[(); 8], |_| api.token(&gh, false)) {
            let error = answer.unwrap_err().to_string();
            assert!(error.contains("mactions auth login"), "{error}");
        }
        let reads = fs::read_to_string(root.path().join("reads")).unwrap();
        assert_eq!(reads, "started\nfinished\n");
        // Signing in again works at once.
        assert_eq!(api.token(&gh, false).unwrap(), "second-token");
    }

    #[test]
    fn a_token_expires_a_minute_after_its_read_started() {
        let root = tempfile::tempdir().unwrap();
        let gh = fake_gh(root.path(), "echo first-token");
        let api = Api::without_proxy("http://127.0.0.1:0");
        assert_eq!(api.token(&gh, false).unwrap(), "first-token");
        assert_eq!(api.token(&gh, false).unwrap(), "first-token");
        api.token.0.lock().unwrap().last.as_mut().unwrap().started -= TOKEN_TTL;
        assert_eq!(api.token(&gh, false).unwrap(), "second-token");
    }

    #[test]
    fn a_lost_read_neither_blocks_nor_replaces_a_later_one() {
        let root = tempfile::tempdir().unwrap();
        let gh = fake_gh(root.path(), "echo first-token");
        let api = Api::without_proxy("http://127.0.0.1:0");
        let lost = Instant::now() - TOKEN_LOST;
        api.token.0.lock().unwrap().reading = Some(lost);
        assert_eq!(api.token(&gh, false).unwrap(), "first-token");
        let late = Ok("late-token".into());
        api.token.0.lock().unwrap().finish(lost, late);
        assert_eq!(api.token(&gh, false).unwrap(), "first-token");
    }

    #[test]
    fn an_unreachable_socks_proxy_fails_instead_of_connecting_directly() {
        // Without SOCKS support ureq only warns and connects to the target itself.
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        let target_port = target.local_addr().unwrap().port();
        target.set_nonblocking(true).unwrap();
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_port = closed.local_addr().unwrap().port();
        drop(closed);
        for scheme in ["socks5", "socks5h"] {
            let proxy = Proxy::new(&format!("{scheme}://127.0.0.1:{proxy_port}")).unwrap();
            let api = Api::with_proxy(format!("http://127.0.0.1:{target_port}"), Some(proxy));
            assert!(api.send("fixture-token", "GET", "/user", None).is_err());
            assert!(
                target.accept().is_err(),
                "{scheme} request bypassed the proxy"
            );
        }
    }

    #[test]
    fn https_uses_the_platform_tls_provider() {
        // A missing TLS feature panics in ureq; a non-TLS peer must instead fail the request.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.write_all(b"HTTP/1.1 400 Not TLS\r\n\r\n");
        });
        let api = Api::without_proxy(format!("https://127.0.0.1:{port}"));
        let error = api
            .send("fixture-token", "GET", "/user", None)
            .unwrap_err()
            .to_string();
        assert!(error.contains("GitHub request failed"));
    }

    fn message(status: u16, needed: &str, granted: &str, body: &str) -> &'static str {
        failure_message(&Failure {
            endpoint: "",
            status,
            needed_scopes: needed,
            granted_scopes: granted,
            sso: false,
            body,
        })
    }

    #[test]
    fn scope_hint_follows_github_cli_implications() {
        assert!(message(403, "admin:org", "repo, gist", "").contains("admin:org scope"));
        assert!(message(403, "admin:org", "repo, admin:org", "").contains("denied access"));
        assert!(message(404, "read:org", "admin:org", "").contains("denied access"));
        assert!(message(403, "admin:org", "", "").contains("denied access"));
        assert!(message(422, "admin:org", "repo", "").contains("request failed"));
    }

    #[test]
    fn organization_policies_are_named_before_generic_denials() {
        assert!(message(
            403,
            "",
            "repo",
            r#"{"message":"Resource protected by organization SAML enforcement."}"#
        )
        .contains("SSO"));
        assert!(message(
            403,
            "",
            "repo",
            r#"{"message":"the org has enabled OAuth App access restrictions"}"#
        )
        .contains("Organization approval"));
        assert!(message(401, "", "", "").contains("mactions auth login"));
        assert!(message(502, "", "", "").contains("request failed"));
    }
}
