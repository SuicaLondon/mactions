//! Per-repository Actions storage. Collect item details only for expanded repositories.
use crate::core::Manager;
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::collections::HashSet;

const MAX_PAGES: usize = 10;

enum Resource {
    Artifacts,
    Caches,
}

impl Resource {
    fn scan(
        &self,
        manager: &Manager,
        repo: &str,
        mut visit: impl FnMut(u64, u64, &Value) -> Result<()>,
    ) -> Result<()> {
        let (resource, field) = match self {
            Self::Artifacts => ("artifacts", "artifacts"),
            Self::Caches => ("caches", "actions_caches"),
        };
        let mut seen = HashSet::new();
        for page in 1..=MAX_PAGES {
            let path = format!("/repos/{repo}/actions/{resource}?per_page=100&page={page}");
            let response = manager.backend.api("GET", &path, None)?;
            let rows = response[field].as_array().context("Invalid item list")?;
            let total = response["total_count"]
                .as_u64()
                .context("Missing item count")?;
            for row in rows {
                let id = row["id"].as_u64().context("Missing item ID")?;
                if !seen.insert(id) {
                    continue;
                }
                if matches!(self, Self::Artifacts)
                    && row["expired"]
                        .as_bool()
                        .context("Missing expiration state")?
                {
                    continue;
                }
                let bytes = row["size_in_bytes"].as_u64().context("Missing item size")?;
                visit(id, bytes, row)?;
            }
            if seen.len() as u64 == total {
                return Ok(());
            }
            ensure!(
                rows.len() == 100,
                "The {resource} list changed during the scan. Refresh to retry."
            );
        }
        bail!(
            "Only the first {} {resource} were checked.",
            MAX_PAGES * 100
        )
    }

    fn details(&self, manager: &Manager, repo: &str) -> Value {
        let mut items = vec![];
        let result = self.scan(manager, repo, |id, bytes, row| {
            let (name, date) = match self {
                Self::Artifacts => ("name", "created_at"),
                Self::Caches => ("key", "last_accessed_at"),
            };
            let name = row[name].as_str().context("Missing item name")?;
            // GitHub IDs can exceed the range of exact integers in JavaScript.
            let mut item =
                json!({"id":id.to_string(), "name":name, "bytes":bytes, "date":row[date].as_str()});
            if let Self::Caches = self {
                item["ref"] = row["ref"].clone();
            }
            items.push(item);
            Ok(())
        });
        json!({"items":items, "error":result.err().map(|e| e.to_string())})
    }
}

pub(crate) fn items(manager: &Manager, repo: &str) -> Value {
    json!({
        "artifacts": Resource::Artifacts.details(manager, repo),
        "caches": Resource::Caches.details(manager, repo)
    })
}

fn cache_value(manager: &Manager, repo: &str, endpoint: &str, field: &str) -> Result<u64> {
    let path = format!("/repos/{repo}/actions/cache/{endpoint}");
    let data = manager.backend.api("GET", &path, None)?;
    data[field].as_u64().context("Invalid cache response")
}

pub(crate) fn usage(manager: &Manager, repo: &str) -> Value {
    let mut messages = vec![];
    let mut subtotal = None::<u64>;
    let result = Resource::Artifacts.scan(manager, repo, |_, bytes, _| {
        subtotal = Some(
            subtotal
                .unwrap_or_default()
                .checked_add(bytes)
                .context("Invalid artifact size")?,
        );
        Ok(())
    });
    if let Err(error) = result {
        messages.push(format!("Artifacts: {error}"));
    } else {
        subtotal.get_or_insert(0);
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
