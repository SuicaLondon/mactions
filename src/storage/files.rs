//! Temporary files and local runner diagnostics eligible for manual review.
use super::{stopped, Scan, Selection};
use crate::{
    core::Manager,
    local_files::{open_at, open_directory, unlink_at},
};
use anyhow::Result;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const LIMIT: usize = 500;

#[derive(Serialize)]
pub(super) struct Item {
    id: String,
    name: String,
    kind: &'static str,
    bytes: u64,
    modified: i64,
}

fn item(runner_id: u64, relative: &Path, meta: &fs::Metadata) -> Option<Item> {
    if !meta.is_file() || meta.nlink() != 1 {
        return None;
    }
    let name = relative.to_str()?;
    let kind = if name.starts_with("_work/_temp/") {
        "temporary"
    } else if crate::logs::allowed(name) {
        "log"
    } else {
        return None;
    };
    let signature = format!(
        "{}:{}:{}:{}:{}:{}:{}:{}:{}",
        runner_id,
        name,
        meta.dev(),
        meta.ino(),
        meta.ctime(),
        meta.ctime_nsec(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.len()
    );
    Some(Item {
        id: format!("{runner_id}:{:x}", Sha256::digest(signature)),
        name: name.to_owned(),
        kind,
        bytes: meta.len(),
        modified: meta.mtime() * 1000 + meta.mtime_nsec() / 1_000_000,
    })
}

#[derive(Default)]
pub(super) struct Inventory {
    pub items: Vec<Item>,
    pub truncated: bool,
}

impl Inventory {
    pub fn record(&mut self, runner_id: u64, relative: &Path, meta: &fs::Metadata) {
        if self.truncated {
            return;
        }
        if let Some(file) = item(runner_id, relative, meta) {
            if self.items.len() == LIMIT {
                self.truncated = true;
            } else {
                self.items.push(file);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Batch {
    checked: HashSet<u64>,
    paths: HashMap<String, PathBuf>,
}

impl Batch {
    // Resolve a runner's selected IDs once under the same operation guard as installation.
    fn locate(&mut self, manager: &Manager, runner_id: u64, selection: &[Selection]) -> Result<()> {
        let Ok(runner) = manager.get(runner_id) else {
            return Ok(());
        };
        let wanted: HashSet<_> = selection.iter().map(|entry| entry.id.as_str()).collect();
        let mut scan = Scan {
            device: manager.root.metadata()?.dev(),
            linked: HashSet::new(),
        };
        let mut found = HashMap::new();
        for prefix in ["_work/_temp", "_diag", "logs"] {
            let mut dir = runner.path.clone();
            if !prefix.split('/').all(|component| {
                dir.push(component);
                dir.symlink_metadata()
                    .is_ok_and(|meta| meta.is_dir() && meta.dev() == scan.device)
            }) {
                continue;
            }
            scan.walk(&dir, 0, &mut |path, meta| {
                let Ok(relative) = path.strip_prefix(&runner.path) else {
                    return;
                };
                if let Some(candidate) = item(runner_id, relative, meta) {
                    if wanted.contains(candidate.id.as_str()) {
                        found.insert(candidate.id, relative.to_owned());
                    }
                }
            });
        }
        if stopped(manager, &runner) {
            self.paths.extend(found);
        }
        Ok(())
    }

    pub fn remove(
        &mut self,
        manager: &Manager,
        selected: &Selection,
        selection: &[Selection],
    ) -> Result<bool> {
        let Some(runner_id) = selected
            .id
            .split_once(':')
            .and_then(|(id, _)| id.parse::<u64>().ok())
        else {
            return Ok(false);
        };
        if self.checked.insert(runner_id) {
            self.locate(manager, runner_id, selection)?;
        }
        let Some(path) = self.paths.remove(&selected.id) else {
            return Ok(false);
        };
        let runner = manager.get(runner_id)?;
        let mut parent = open_directory(&runner.path)?;
        let mut parts = path.iter();
        let Some(name) = parts.next_back().and_then(|part| part.to_str()) else {
            return Ok(false);
        };
        for part in parts {
            let Some(part) = part.to_str() else {
                return Ok(false);
            };
            parent = open_at(&parent, part, true)?;
        }
        // Re-identify the exact file through pinned directories immediately before unlink.
        let file = open_at(&parent, name, false)?;
        let Some(current) = item(runner_id, &path, &file.metadata()?) else {
            return Ok(false);
        };
        if current.id != selected.id || current.kind != selected.kind {
            return Ok(false);
        }
        unlink_at(&parent, name, false)?;
        Ok(true)
    }
}
