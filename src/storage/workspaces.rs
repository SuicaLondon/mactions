//! Match project directories to the runner's pipeline records, independently of registration.
use super::Removal;
use crate::{
    core::{Manager, Runner, Target},
    local_files::{open_at, open_directory, unlink_at},
};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::os::unix::fs::MetadataExt;
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::Read,
    path::Path,
};

const LIMIT: usize = 1000;
const MAPPING: &str = "_PipelineMapping";

#[derive(Serialize)]
pub(super) struct Project {
    pub(super) id: Option<String>,
    directory: String,
    repository: Option<String>,
    bytes: u64,
}

fn mapping(owner: &File, repo: &str) -> Option<Value> {
    let dir = open_at(owner, repo, true).ok()?;
    let file = open_at(&dir, "PipelineFolder.json", false).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > 65536 {
        return None;
    }
    let mut data = Vec::new();
    file.take(65536).read_to_end(&mut data).ok()?;
    serde_json::from_slice(data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&data)).ok()
}

fn repository(work: &File, user: &str, repo: &str, record: &Value) -> Option<String> {
    let full = format!("{user}/{repo}");
    Target::new("repo", &full).ok()?;
    if !record["repositoryName"]
        .as_str()?
        .eq_ignore_ascii_case(&full)
        || record["pipelineDirectory"] != repo
    {
        return None;
    }
    let workspace = record["workspaceDirectory"].as_str()?;
    let mut primary = false;
    for (name, checkout) in record["repositories"].as_object()? {
        let path = checkout["repositoryPath"].as_str()?;
        let mut parts = path.split('/');
        if parts.next()? != repo {
            return None;
        }
        let mut folder = open_at(work, repo, true).ok()?;
        for part in parts {
            folder = open_at(&folder, part, true).ok()?;
        }
        if name.eq_ignore_ascii_case(&full) {
            if primary || path != workspace {
                return None;
            }
            primary = true;
        }
    }
    primary.then_some(full)
}

fn claims(work: &Path, parent: &File) -> anyhow::Result<HashMap<String, Option<String>>> {
    let mut owners = HashMap::new();
    let path = work.join(MAPPING);
    if !path.try_exists()? {
        return Ok(owners);
    }
    let mappings = open_at(parent, MAPPING, true)?;
    let mut total = 0;
    for (count, entry) in fs::read_dir(&path)?.enumerate() {
        anyhow::ensure!(count < LIMIT, "Too many mapping owners");
        let entry = entry?;
        if entry.file_type()?.is_file() {
            continue;
        }
        let user = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("Invalid owner"))?;
        let owner = open_at(&mappings, &user, true)?;
        for child in fs::read_dir(entry.path())? {
            total += 1;
            anyhow::ensure!(total <= LIMIT, "Too many repository mappings");
            let repo = child?
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("Invalid repository"))?;
            let record = mapping(&owner, &repo).unwrap_or_default();
            // Every referenced checkout must stay inside its own pipeline. A malformed
            // record also disqualifies any other workspace it points at.
            let mut protect = |path: &Value| {
                if let Some(root) = path.as_str().and_then(|s| s.split('/').next()) {
                    if !root.eq_ignore_ascii_case(&repo) {
                        owners.insert(root.to_ascii_lowercase(), None);
                    }
                }
            };
            protect(&record["pipelineDirectory"]);
            protect(&record["workspaceDirectory"]);
            if let Some(repositories) = record["repositories"].as_object() {
                for checkout in repositories.values() {
                    protect(&checkout["repositoryPath"]);
                }
            }
            // Repositories from different owners can share a pipeline directory.
            owners
                .entry(repo.to_ascii_lowercase())
                .and_modify(|owner| *owner = None)
                .or_insert_with(|| repository(parent, &user, &repo, &record));
        }
    }
    Ok(owners)
}

pub(super) fn inventory(runner: &Runner) -> anyhow::Result<BTreeMap<String, Project>> {
    let root = &runner.path;
    let path = root.join("_work");
    let mut projects = BTreeMap::new();
    if !path.try_exists()? {
        return Ok(projects);
    }
    let work = open_at(&open_directory(root)?, "_work", true)?;
    let owners = claims(&path, &work)?;
    for entry in fs::read_dir(&path)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("Invalid workspace"))?;
        if !entry.file_type()?.is_dir()
            || ["_temp", "_actions", "_tool", "_update", MAPPING]
                .iter()
                .any(|key| name.eq_ignore_ascii_case(key))
        {
            continue;
        }
        anyhow::ensure!(projects.len() < LIMIT, "Too many workspaces");
        let repository = owners
            .get(&name.to_ascii_lowercase())
            .cloned()
            .flatten()
            .filter(|full| full.rsplit('/').next() == Some(name.as_str()));
        let meta = entry.metadata()?;
        let id = repository
            .as_ref()
            .map(|repo| identity(runner, repo, &meta));
        projects.insert(
            name.clone(),
            Project {
                id,
                directory: name,
                repository,
                bytes: 0,
            },
        );
    }
    Ok(projects)
}

pub(super) fn count(projects: &mut BTreeMap<String, Project>, relative: &Path, bytes: u64) {
    let Some(name) = relative
        .strip_prefix("_work")
        .ok()
        .and_then(|path| path.iter().next()?.to_str())
    else {
        return;
    };
    if let Some(project) = projects.get_mut(name) {
        project.bytes = project.bytes.saturating_add(bytes);
    }
}

fn identity(runner: &Runner, repository: &str, meta: &fs::Metadata) -> String {
    let signature = format!(
        "{}:{repository}:{}:{}:{}:{}",
        runner.id,
        meta.dev(),
        meta.ino(),
        meta.ctime(),
        meta.ctime_nsec()
    );
    format!("{}:{:x}", runner.id, Sha256::digest(signature))
}

pub(super) fn remove(manager: &Manager, id: &str) -> anyhow::Result<Removal> {
    let Some(runner) = super::selected_runner(manager, id)? else {
        return Ok(Removal::Skipped);
    };
    if !super::stopped(manager, &runner) {
        return Ok(Removal::Skipped);
    }
    let Some(project) = inventory(&runner)?
        .into_values()
        .find(|item| item.id.as_deref() == Some(id))
    else {
        return Ok(Removal::Skipped);
    };
    let Some(repository) = project.repository else {
        return Ok(Removal::Skipped);
    };
    let work = open_at(&open_directory(&runner.path)?, "_work", true)?;
    let root = open_at(&work, &project.directory, true)?;
    let meta = root.metadata()?;
    if identity(&runner, &repository, &meta) != id || meta.dev() != manager.root.metadata()?.dev() {
        return Ok(Removal::Skipped);
    }
    let path = runner.path.join("_work").join(&project.directory);
    // Keep every mapped checkout in place until all files have been removed.
    // A blocked file must not orphan a sibling checkout before the next inventory.
    let result = remove_contents(&root, &path, meta.dev(), 0, false)
        .and_then(|()| remove_contents(&root, &path, meta.dev(), 0, true))
        .and_then(|()| unlink_directory(&work, &project.directory, &meta));
    if result.is_err() {
        // Removing a top-level entry changes the identity used for confirmation.
        // Only offer a direct retry if the same reviewed workspace still qualifies.
        if inventory(&runner).is_ok_and(|projects| {
            projects
                .get(&project.directory)
                .and_then(|p| p.id.as_deref())
                == Some(id)
        }) {
            anyhow::bail!("Workspace cleanup stopped. Some files may already be deleted. Check permissions and retry.");
        }
        return Ok(Removal::InterruptedWorkspace);
    }
    Ok(Removal::Deleted)
}

fn unlink_directory(parent: &File, name: &str, expected: &fs::Metadata) -> anyhow::Result<()> {
    let current = open_at(parent, name, true)?.metadata()?;
    anyhow::ensure!(
        current.dev() == expected.dev() && current.ino() == expected.ino(),
        "Workspace directory changed"
    );
    unlink_at(parent, name, true)
}

// Only use paths to discover names. All writes are relative to pinned directories,
// and a symlink within a checkout is unlinked without opening its target.
fn remove_contents(
    parent: &File,
    path: &Path,
    device: u64,
    depth: usize,
    directories: bool,
) -> anyhow::Result<()> {
    anyhow::ensure!(depth < 128, "Workspace nesting exceeds the scan limit");
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("Invalid workspace entry"))?;
        let directory = entry.file_type()?.is_dir();
        if directory {
            let child = open_at(parent, &name, true)?;
            let meta = child.metadata()?;
            anyhow::ensure!(meta.dev() == device, "Workspace contains another volume");
            remove_contents(&child, &entry.path(), device, depth + 1, directories)?;
            if directories {
                unlink_directory(parent, &name, &meta)?;
            }
        } else if !directories {
            unlink_at(parent, &name, false)?;
        }
    }
    Ok(())
}
