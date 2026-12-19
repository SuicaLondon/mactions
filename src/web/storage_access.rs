//! Local launch proof for Storage writes. Read-only HTTP clients never receive the key.
use anyhow::{ensure, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
use tiny_http::Request;

const KEY_FILE: &str = "storage-access";

/// Rotate the owner-only key when the server starts. A local reverse proxy can
/// connect to loopback, but it cannot fetch the launch key over HTTP.
pub(crate) fn issue(root: &Path) -> Result<String> {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let key = URL_SAFE_NO_PAD.encode(bytes);
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    file.write_all(key.as_bytes())?;
    file.persist(root.join(KEY_FILE))?;
    Ok(key)
}

fn read_key(root: &Path) -> Result<String> {
    let mut file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(root.join(KEY_FILE))?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.mode() & 0o077 == 0 && meta.len() == 43,
        "Invalid storage key"
    );
    let mut bytes = [0; 43];
    file.read_exact(&mut bytes)?;
    ensure!(
        URL_SAFE_NO_PAD.decode(bytes)?.len() == 32,
        "Invalid storage key"
    );
    Ok(String::from_utf8(bytes.to_vec())?)
}

pub(crate) fn launch_url(root: &Path) -> String {
    let mut url = String::from("http://127.0.0.1:8787");
    if let Ok(key) = read_key(root) {
        url.push_str("/#storage-access=");
        url.push_str(&key);
    }
    url
}

pub(super) fn require_local(
    request: &Request,
    storage_key: Option<&str>,
    payload: &Value,
) -> Result<()> {
    ensure!(payload["confirm"] == true, "Deletion requires confirmation");
    let field = |name: &'static str| {
        request
            .headers()
            .iter()
            .find(|h| h.field.equiv(name))
            .map(|h| h.value.as_str())
    };
    let host = field("Host").unwrap_or_default();
    let local = host
        .split(':')
        .next()
        .is_some_and(|name| matches!(name, "127.0.0.1" | "localhost"));
    let forwarded = request.headers().iter().any(|h| {
        let name = h.field.as_str().as_str().to_ascii_lowercase();
        matches!(name.as_str(), "forwarded" | "x-real-ip")
            || name.starts_with("x-forwarded-")
            || name.starts_with("tailscale-")
    });
    ensure!(
        local
            && !forwarded
            && request
                .remote_addr()
                .is_some_and(|peer| peer.ip().is_loopback())
            && field("Origin").is_some_and(|origin| origin == format!("http://{host}"))
            && payload["access"]
                .as_str()
                .is_some_and(|key| Some(key) == storage_key),
        "Cleanup requires local access. Run mactions open on the host Mac and try again."
    );
    Ok(())
}

#[cfg(test)]
mod tests;
