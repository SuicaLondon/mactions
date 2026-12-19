//! Per-repository Actions storage. Keep only IDs and byte counts while walking artifact pages.
use crate::core::Manager;
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::collections::HashSet;

const ARTIFACT_PAGES: usize = 10;

fn artifacts(manager: &Manager, repo: &str, subtotal: &mut Option<u64>) -> Result<()> {
    let mut seen = HashSet::new();
    for page in 1..=ARTIFACT_PAGES {
        let path = format!("/repos/{repo}/actions/artifacts?per_page=100&page={page}");
        let response = manager.backend.api("GET", &path, None)?;
        let rows = response["artifacts"]
            .as_array()
            .context("Invalid artifact list")?;
        let total = response["total_count"]
            .as_u64()
            .context("Missing artifact count")?;
        let mut bytes = subtotal.unwrap_or_default();
        for row in rows {
            let id = row["id"].as_u64().context("Missing artifact ID")?;
            if !seen.insert(id)
                || row["expired"]
                    .as_bool()
                    .context("Missing expiration state")?
            {
                continue;
            }
            let size = row["size_in_bytes"]
                .as_u64()
                .context("Missing artifact size")?;
            bytes = bytes.checked_add(size).context("Invalid artifact size")?;
        }
        *subtotal = Some(bytes);
        if seen.len() as u64 == total {
            return Ok(());
        }
        ensure!(
            rows.len() == 100,
            "The artifact list changed during the scan. Refresh to retry."
        );
    }
    bail!(
        "Only the first {} artifacts were checked.",
        ARTIFACT_PAGES * 100
    )
}

fn cache_value(manager: &Manager, repo: &str, endpoint: &str, field: &str) -> Result<u64> {
    let path = format!("/repos/{repo}/actions/cache/{endpoint}");
    let data = manager.backend.api("GET", &path, None)?;
    data[field].as_u64().context("Invalid cache response")
}

pub(crate) fn usage(manager: &Manager, repo: &str) -> Value {
    let mut messages = vec![];
    let mut subtotal = None;
    if let Err(error) = artifacts(manager, repo, &mut subtotal) {
        messages.push(format!("Artifacts: {error}"));
    }
    let caches = cache_value(manager, repo, "usage", "active_caches_size_in_bytes");
    if let Err(error) = &caches {
        messages.push(format!("Caches: {error}"));
    }
    let limit = cache_value(manager, repo, "storage-limit", "max_cache_size_gb").and_then(|gb| {
        gb.checked_mul(1 << 30)
            .filter(|bytes| *bytes > 0)
            .context("Invalid cache limit")
    });
    let mut result = json!({"artifacts":subtotal,"caches":caches.ok(),"cache_limit":limit.as_ref().ok(),"messages":messages});
    if let Err(error) = limit {
        result["limit_error"] = json!(error.to_string());
    }
    result
}
