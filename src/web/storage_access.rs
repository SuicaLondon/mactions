//! Host-only launch and session checks for Storage cleanup.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use fs2::FileExt;
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    net::{Ipv4Addr, SocketAddr},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::Duration,
};
use tiny_http::Request;

const TICKET: &str = "storage-access";
const LOCAL_REQUIRED: &str =
    "Cleanup requires local access. Run mactions open on the host Mac and try again.";

fn random_key() -> Result<String> {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

// Only the listener reached by the local launcher owns the pending ticket.
pub(super) fn for_listener(root: &Path, address: Option<SocketAddr>) -> Option<String> {
    let address = address?;
    if address.port() != 8787
        || !(address.ip() == Ipv4Addr::LOCALHOST || address.ip() == Ipv4Addr::UNSPECIFIED)
    {
        return None;
    }
    issue(root).ok()
}

// The ticket is replaced atomically each time the CLI opens a tab. Lock the
// stable directory so an older exchange cannot remove a newer ticket.
fn ticket_guard(root: &Path) -> Result<File> {
    let directory = File::open(root)?;
    directory.lock_exclusive()?;
    Ok(directory)
}

pub(super) fn issue(root: &Path) -> Result<String> {
    let _guard = ticket_guard(root)?;
    if let Err(error) = fs::remove_file(root.join(TICKET)) {
        if error.kind() != ErrorKind::NotFound {
            return Err(error.into());
        }
    }
    random_key()
}

fn write_ticket(root: &Path) -> Result<String> {
    let ticket = random_key()?;
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    file.write_all(ticket.as_bytes())?;
    let _guard = ticket_guard(root)?;
    file.persist(root.join(TICKET))?;
    Ok(ticket)
}

pub(crate) fn launch_url(root: &Path) -> String {
    let mut url = String::from("http://127.0.0.1:8787");
    if let Ok(ticket) = write_ticket(root) {
        url.push_str("/#storage-launch=");
        url.push_str(&ticket);
    }
    url
}

fn consume_ticket(root: &Path, ticket: &str) -> Result<()> {
    let _guard = ticket_guard(root)?;
    let path = root.join(TICKET);
    let mut file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file()
            && meta.nlink() == 1
            && meta.mode() & 0o077 == 0
            && meta.len() == 43
            && meta.modified()?.elapsed()? < Duration::from_secs(60),
        LOCAL_REQUIRED
    );
    let mut bytes = [0; 43];
    file.read_exact(&mut bytes)?;
    ensure!(
        ticket.as_bytes() == bytes && URL_SAFE_NO_PAD.decode(bytes)?.len() == 32,
        LOCAL_REQUIRED
    );
    fs::remove_file(path)?;
    Ok(())
}

pub(super) fn exchange(
    request: &Request,
    root: &Path,
    storage_key: Option<&str>,
    payload: &Value,
) -> Result<Value> {
    require_origin(request)?;
    let key = storage_key.context(LOCAL_REQUIRED)?;
    let ticket = payload["ticket"].as_str().context(LOCAL_REQUIRED)?;
    // Do not include file paths or credential details in an HTTP error.
    ensure!(consume_ticket(root, ticket).is_ok(), LOCAL_REQUIRED);
    Ok(json!({"access":key}))
}

pub(super) fn require_local(
    request: &Request,
    storage_key: Option<&str>,
    payload: &Value,
) -> Result<()> {
    ensure!(payload["confirm"] == true, "Deletion requires confirmation");
    require_origin(request)?;
    ensure!(
        payload["access"]
            .as_str()
            .is_some_and(|key| Some(key) == storage_key),
        LOCAL_REQUIRED
    );
    Ok(())
}

fn require_origin(request: &Request) -> Result<()> {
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
            && field("Origin").is_some_and(|origin| origin == format!("http://{host}")),
        LOCAL_REQUIRED
    );
    Ok(())
}

#[cfg(test)]
mod tests;
