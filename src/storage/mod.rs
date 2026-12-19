//! On-demand disk usage of this Mac's managed runners.
mod downloads;
mod files;
mod workspaces;

use crate::core::{Manager, Runner};
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashSet, fs, io, os::unix::fs::MetadataExt, path::Path};

#[derive(Default, Serialize)]
struct Usage {
    installation: u64,
    workspaces: u64,
    temporary: u64,
    logs: u64,
}

impl Usage {
    fn add(&mut self, relative: &Path, bytes: u64) {
        let category = if relative.starts_with("_work/_temp") {
            &mut self.temporary
        } else if relative.starts_with("_work") {
            &mut self.workspaces
        } else if relative.starts_with("_diag") || relative.starts_with("logs") {
            &mut self.logs
        } else {
            &mut self.installation
        };
        *category = category.saturating_add(bytes);
    }
}

struct Scan {
    device: u64,
    // Only multiply linked files need an identity retained across the scan.
    linked: HashSet<u64>,
}

impl Scan {
    fn count_once(&mut self, meta: &fs::Metadata) -> bool {
        meta.is_file() && (meta.nlink() == 1 || self.linked.insert(meta.ino()))
    }

    // Only the manager's own files and directories belong to this category.
    fn manager_bytes(&mut self, root: &Path, incomplete: &mut bool) -> u64 {
        let mut bytes = 0u64;
        for name in [
            "records",
            "manager-logs",
            "manager.lock",
            "manager.json",
            "update.lock",
            "update.json",
            "update.log",
            "storage-access",
        ] {
            let path = root.join(name);
            match path.symlink_metadata() {
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                Ok(meta) if meta.dev() == self.device => {
                    if meta.is_dir() && matches!(name, "records" | "manager-logs") {
                        *incomplete |= !self.walk(&path, 0, &mut |_, file| {
                            bytes = bytes.saturating_add(file.len())
                        });
                    } else if self.count_once(&meta) {
                        bytes = bytes.saturating_add(meta.len());
                    }
                }
                _ => *incomplete = true,
            }
        }
        bytes
    }

    // Keep walking siblings when files disappear or a directory can't be read.
    fn walk(
        &mut self,
        dir: &Path,
        depth: usize,
        visit: &mut impl FnMut(&Path, &fs::Metadata),
    ) -> bool {
        // Bound open directories and stack use even for a deeply nested workspace.
        if depth >= 128 {
            return false;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return false;
        };
        let mut complete = true;
        for entry in entries {
            let Ok((path, meta)) = entry.and_then(|e| Ok((e.path(), e.metadata()?))) else {
                complete = false;
                continue;
            };
            if meta.dev() != self.device {
                complete = false;
            } else if meta.is_dir() {
                complete &= self.walk(&path, depth + 1, visit);
            } else if self.count_once(&meta) {
                visit(&path, &meta);
            }
        }
        complete
    }
}

fn selected_runner(manager: &Manager, id: &str) -> Result<Option<Runner>> {
    let Some(runner_id) = id.split_once(':').and_then(|(id, _)| id.parse().ok()) else {
        return Ok(None);
    };
    match manager.get(runner_id) {
        Ok(runner) => Ok(Some(runner)),
        Err(error)
            if error
                .downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::NotFound) =>
        {
            Ok(None)
        }
        Err(_) => {
            anyhow::bail!("Could not read the runner record. Check the data directory and retry.")
        }
    }
}

fn stopped(manager: &Manager, runner: &Runner) -> bool {
    !runner.enabled
        && runner.phase == "stopped"
        && manager
            .backend
            .local_status(runner)
            .is_ok_and(|state| state == "stopped")
}

pub(crate) fn local(manager: &Manager) -> Result<Value> {
    let stats = fs2::statvfs(&manager.root)?;
    let mut scan = Scan {
        device: manager.root.metadata()?.dev(),
        linked: HashSet::new(),
    };
    let mut runners = Vec::new();
    let mut incomplete = false;
    for runner in manager.records()? {
        let mut usage = Usage::default();
        let mut files = files::Inventory::default();
        let projects = workspaces::inventory(&runner);
        let enumerated = projects.is_ok();
        let mut projects = projects.unwrap_or_default();
        let complete = scan.walk(&runner.path, 0, &mut |path, meta| {
            if let Ok(relative) = path.strip_prefix(&runner.path) {
                usage.add(relative, meta.len());
                workspaces::count(&mut projects, relative, meta.len());
                files.record(runner.id, relative, meta);
            }
        }) && enumerated;
        incomplete |= !complete;
        let mut row = serde_json::to_value(usage)?;
        row["id"] = json!(runner.id);
        row["name"] = json!(runner.name);
        let stopped = stopped(manager, &runner);
        row["stopped"] = json!(stopped);
        if !stopped || !complete {
            for project in projects.values_mut() {
                project.id = None;
            }
        }
        row["projects"] = json!(projects.into_values().collect::<Vec<_>>());
        row["files"] = json!(files.items.into_sorted_vec());
        row["files_truncated"] = json!(files.truncated);
        row["incomplete"] = json!(!complete);
        runners.push(row);
    }
    let cache = manager.root.join("downloads");
    let mut downloads = 0u64;
    let mut archives = Vec::new();
    let downloads_incomplete = match cache.symlink_metadata() {
        Ok(meta) if meta.is_dir() && meta.dev() == scan.device => {
            !scan.walk(&cache, 0, &mut |path, meta| {
                downloads = downloads.saturating_add(meta.len());
                if path.parent() == Some(cache.as_path()) {
                    if let Some(archive) = downloads::archive(path, meta) {
                        archives.push(archive);
                    }
                }
            })
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        _ => true,
    };
    let manager_bytes = scan.manager_bytes(&manager.root, &mut incomplete);
    Ok(json!({
        "manager": manager_bytes,
        "volume": {
            "total": stats.total_space(),
            "available": stats.available_space(),
            "used": stats.total_space().saturating_sub(stats.free_space()),
        },
        "runners": runners,
        "downloads": downloads,
        "archives": archives,
        "downloads_incomplete": downloads_incomplete,
        "incomplete": incomplete || downloads_incomplete,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    kind: String,
    id: String,
}

enum Removal {
    Deleted,
    Skipped,
    InterruptedWorkspace,
}

impl From<bool> for Removal {
    fn from(deleted: bool) -> Self {
        if deleted {
            Self::Deleted
        } else {
            Self::Skipped
        }
    }
}

pub(crate) fn cleanup(manager: &Manager, items: &Value) -> Result<Value> {
    let selection: Vec<Selection> = serde_json::from_value(items.clone())?;
    ensure!(!selection.is_empty(), "Select at least one item");
    let guard = crate::installation::operation_guard(&manager.root);
    let mut results = Vec::new();
    let mut files = files::Batch::default();
    for item in &selection {
        let result = match &guard {
            Err(error) => Err(anyhow::anyhow!(error.to_string())),
            Ok(_) => match item.kind.as_str() {
                "download" => downloads::remove(&manager.root, &item.id).map(Removal::from),
                "temporary" | "log" => files.remove(manager, item, &selection).map(Removal::from),
                "workspace" => workspaces::remove(manager, &item.id),
                _ => Ok(Removal::Skipped),
            },
        };
        let (status, message) = match result {
            Ok(Removal::Deleted) => ("deleted", String::new()),
            Ok(Removal::InterruptedWorkspace) => (
                "skipped",
                "Cleanup stopped. Some files may already be deleted. Check permissions and refresh. Select and review the remaining workspace again. If ownership is unclear, inspect it on this Mac.".to_owned(),
            ),
            Ok(Removal::Skipped) => (
                "skipped",
                "Item changed or is no longer eligible.".to_owned(),
            ),
            Err(error) => ("failed", error.to_string()),
        };
        results.push(json!({"id":item.id,"status":status,"message":message}));
    }
    Ok(json!({"results":results}))
}
