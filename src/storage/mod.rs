//! On-demand disk usage of this Mac's managed runners.
use crate::core::Manager;
use anyhow::Result;
use serde::Serialize;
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
    // Keep walking siblings when files disappear or a directory can't be read.
    fn walk(&mut self, dir: &Path, depth: usize, visit: &mut impl FnMut(&Path, u64)) -> bool {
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
            } else if meta.is_file() && (meta.nlink() == 1 || self.linked.insert(meta.ino())) {
                visit(&path, meta.len());
            }
        }
        complete
    }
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
        let complete = scan.walk(&runner.path, 0, &mut |path, bytes| {
            if let Ok(relative) = path.strip_prefix(&runner.path) {
                usage.add(relative, bytes);
            }
        });
        incomplete |= !complete;
        let mut row = serde_json::to_value(usage)?;
        row["id"] = json!(runner.id);
        row["name"] = json!(runner.name);
        row["incomplete"] = json!(!complete);
        runners.push(row);
    }
    let cache = manager.root.join("downloads");
    let mut downloads = 0u64;
    let downloads_incomplete = match cache.symlink_metadata() {
        Ok(meta) if meta.is_dir() && meta.dev() == scan.device => {
            !scan.walk(&cache, 0, &mut |_, bytes| {
                downloads = downloads.saturating_add(bytes)
            })
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        _ => true,
    };
    Ok(json!({
        "volume": {
            "total": stats.total_space(),
            "available": stats.available_space(),
            "used": stats.total_space().saturating_sub(stats.free_space()),
        },
        "runners": runners,
        "downloads": downloads,
        "downloads_incomplete": downloads_incomplete,
        "incomplete": incomplete || downloads_incomplete,
    }))
}
