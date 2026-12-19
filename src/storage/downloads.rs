use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{fs, os::unix::fs::MetadataExt, path::Path};

#[derive(Serialize)]
pub(super) struct Archive {
    kind: &'static str,
    id: String,
    name: String,
    bytes: u64,
}

fn archive_name(name: &str) -> bool {
    let Some(version) = name
        .strip_prefix("actions-runner-osx-arm64-")
        .or_else(|| name.strip_prefix("actions-runner-osx-x64-"))
        .and_then(|stem| stem.strip_suffix(".tar.gz"))
    else {
        return false;
    };
    let mut parts = version.split('.');
    (0..3).all(|_| {
        parts
            .next()
            .is_some_and(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
    }) && parts.next().is_none()
}

pub(super) fn archive(path: &Path, meta: &fs::Metadata) -> Option<Archive> {
    let name = path.file_name()?.to_str()?;
    if !archive_name(name) || meta.nlink() != 1 || !meta.is_file() {
        return None;
    }
    // Bind the selection to the exact file seen in the scan, even if its name is reused.
    let signature = format!(
        "{}:{}:{}:{}:{}:{}",
        name,
        meta.dev(),
        meta.ino(),
        meta.ctime(),
        meta.ctime_nsec(),
        meta.len()
    );
    Some(Archive {
        kind: "download",
        id: format!("{:x}", Sha256::digest(signature)),
        name: name.to_owned(),
        bytes: meta.len(),
    })
}

pub(super) fn remove(root: &Path, id: &str) -> anyhow::Result<bool> {
    use std::{ffi::CString, io, os::fd::AsRawFd};
    let cache = root.join("downloads");
    let device = root.metadata()?.dev();
    match cache.symlink_metadata() {
        Ok(meta) if meta.is_dir() && meta.dev() == device => {}
        Ok(_) => return Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    }
    let directory = crate::local_files::open_directory(&cache)?;
    for entry in fs::read_dir(cache)? {
        let entry = entry?;
        let Some(candidate) = archive(&entry.path(), &entry.metadata()?) else {
            continue;
        };
        if candidate.id != id {
            continue;
        }
        // Recheck through the pinned cache directory. Never take a path from the request.
        let file = crate::local_files::open_at(&directory, &candidate.name, false)?;
        if archive(&entry.path(), &file.metadata()?).is_none_or(|file| file.id != id) {
            return Ok(false);
        }
        let name = CString::new(candidate.name)?;
        // SAFETY: directory and the single, null-terminated filename live throughout unlinkat.
        if unsafe { libc::unlinkat(directory.as_raw_fd(), name.as_ptr(), 0) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
        return Ok(true);
    }
    Ok(false)
}
