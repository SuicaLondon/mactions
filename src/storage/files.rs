//! Temporary files and local runner diagnostics eligible for manual review.
use super::{stopped, Scan, Selection};
use crate::{
    core::{Manager, Runner},
    local_files::{open_at, open_directory, unlink_at},
};
use anyhow::Result;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BinaryHeap, HashMap, HashSet},
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const LIMIT: usize = 500;

// The heap orders by modification time first and path second for stable ties.
#[derive(Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Item {
    modified: i64,
    name: String,
    id: String,
    kind: &'static str,
    bytes: u64,
}

fn modified(meta: &fs::Metadata) -> i64 {
    meta.mtime() * 1000 + meta.mtime_nsec() / 1_000_000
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
        modified: modified(meta),
    })
}

#[derive(Default)]
pub(super) struct Inventory {
    pub items: BinaryHeap<Item>,
    pub truncated: bool,
}

impl Inventory {
    pub fn record(&mut self, runner_id: u64, relative: &Path, meta: &fs::Metadata) {
        // Every "older than" filter selects a prefix of the oldest-first list.
        // After the first omission, skip hashing files too new to enter that list.
        if self.truncated
            && self
                .items
                .peek()
                .is_some_and(|newest| modified(meta) > newest.modified)
        {
            return;
        }
        if let Some(file) = item(runner_id, relative, meta) {
            self.items.push(file);
            if self.items.len() > LIMIT {
                self.items.pop();
                self.truncated = true;
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Batch {
    checked: HashSet<u64>,
    incomplete: HashSet<u64>,
    paths: HashMap<String, PathBuf>,
}

fn open_selected(parent: &fs::File, name: &str, directory: bool) -> Result<Option<fs::File>> {
    match open_at(parent, name, directory) {
        Ok(file) => Ok(Some(file)),
        Err(error) => {
            let code = error
                .downcast_ref::<std::io::Error>()
                .and_then(std::io::Error::raw_os_error);
            // The entry disappeared, became a link or no longer has the expected parent.
            if matches!(code, Some(libc::ENOENT | libc::ELOOP | libc::ENOTDIR)) {
                return Ok(None);
            }
            Err(error.context("Could not verify the runner file. Check permissions and retry."))
        }
    }
}

impl Batch {
    // Resolve a runner's selected IDs once under the same operation guard as installation.
    fn locate(
        &mut self,
        manager: &Manager,
        runner: &Runner,
        selection: &[Selection],
    ) -> Result<()> {
        let runner_id = runner.id;
        let wanted: HashSet<_> = selection.iter().map(|entry| entry.id.as_str()).collect();
        let mut scan = Scan {
            device: manager.root.metadata()?.dev(),
            linked: HashSet::new(),
        };
        let mut complete = true;
        for prefix in ["_work/_temp", "_diag", "logs"] {
            let mut dir = runner.path.clone();
            if !prefix.split('/').all(|component| {
                dir.push(component);
                match dir.symlink_metadata() {
                    Ok(meta) => meta.is_dir() && meta.dev() == scan.device,
                    Err(error) => {
                        complete &= error.kind() == std::io::ErrorKind::NotFound;
                        false
                    }
                }
            }) {
                continue;
            }
            complete &= scan.walk(&dir, 0, &mut |path, meta| {
                let Ok(relative) = path.strip_prefix(&runner.path) else {
                    return;
                };
                if let Some(candidate) = item(runner_id, relative, meta) {
                    if wanted.contains(candidate.id.as_str()) {
                        self.paths.insert(candidate.id, relative.to_owned());
                    }
                }
            });
        }
        if !complete {
            self.incomplete.insert(runner_id);
        }
        Ok(())
    }

    pub fn remove(
        &mut self,
        manager: &Manager,
        selected: &Selection,
        selection: &[Selection],
    ) -> Result<bool> {
        let Some(runner) = super::selected_runner(manager, &selected.id)? else {
            return Ok(false);
        };
        if self.checked.insert(runner.id) {
            self.locate(manager, &runner, selection)?;
        }
        let Some(path) = self.paths.remove(&selected.id) else {
            anyhow::ensure!(
                !self.incomplete.contains(&runner.id),
                "Could not check all runner files. Check permissions and retry."
            );
            return Ok(false);
        };
        // Check the runner before resolving the current entry. The process scan can
        // take long enough for a different file to replace the selected one.
        if !stopped(manager, &runner) {
            return Ok(false);
        }
        let mut parent = open_directory(&runner.path)?;
        let mut parts = path.iter();
        let Some(name) = parts.next_back().and_then(|part| part.to_str()) else {
            return Ok(false);
        };
        for part in parts {
            let Some(part) = part.to_str() else {
                return Ok(false);
            };
            let Some(next) = open_selected(&parent, part, true)? else {
                return Ok(false);
            };
            parent = next;
        }
        // Re-identify the exact file through pinned directories immediately before unlink.
        let Some(file) = open_selected(&parent, name, false)? else {
            return Ok(false);
        };
        let Some(current) = item(runner.id, &path, &file.metadata()?) else {
            return Ok(false);
        };
        if current.id != selected.id || current.kind != selected.kind {
            return Ok(false);
        }
        unlink_at(&parent, name, false)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn an_old_diagnostic_log_survives_a_full_list_of_recent_temporary_files() {
        let mut inventory = Inventory::default();
        let file = tempfile::NamedTempFile::new().unwrap();
        let recent = file.as_file().metadata().unwrap();
        for index in 0..=LIMIT {
            inventory.record(1, Path::new(&format!("_work/_temp/{index}")), &recent);
        }
        file.as_file()
            .set_modified(UNIX_EPOCH + Duration::from_secs(1))
            .unwrap();
        inventory.record(
            1,
            Path::new("_diag/Runner_1.log"),
            &file.as_file().metadata().unwrap(),
        );

        let files = inventory.items.into_sorted_vec();
        assert!(inventory.truncated);
        assert_eq!(files.len(), LIMIT);
        assert_eq!(files[0].name, "_diag/Runner_1.log");
        assert_eq!(files[1].name, "_work/_temp/0");
    }
}
