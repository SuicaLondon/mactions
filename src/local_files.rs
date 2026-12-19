//! Open and remove files relative to managed directories without following links.
use anyhow::{ensure, Result};
use std::{
    ffi::CString,
    fs::{File, OpenOptions},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::OpenOptionsExt,
    },
    path::Path,
};

pub(crate) fn open_directory(path: &Path) -> Result<File> {
    Ok(OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(path)?)
}

fn component(name: &str) -> Result<CString> {
    ensure!(
        !name.is_empty() && !name.contains('/') && name != "." && name != "..",
        "Invalid file name"
    );
    Ok(CString::new(name)?)
}

pub(crate) fn open_at(parent: &File, name: &str, directory: bool) -> Result<File> {
    let name = component(name)?;
    let flags = libc::O_RDONLY
        | libc::O_NOFOLLOW
        | libc::O_NONBLOCK
        | libc::O_CLOEXEC
        | if directory { libc::O_DIRECTORY } else { 0 };
    // SAFETY: parent stays open and name is a single null-terminated component.
    let fd = unsafe { libc::openat(parent.as_raw_fd(), name.as_ptr(), flags) };
    if fd < 0 {
        return Err(anyhow::Error::from(std::io::Error::last_os_error())
            .context("File is unavailable or is not a regular local file"));
    }
    // SAFETY: openat returned a fresh descriptor that we now own.
    Ok(unsafe { File::from_raw_fd(fd) })
}

pub(crate) fn unlink_at(parent: &File, name: &str, directory: bool) -> Result<()> {
    let name = component(name)?;
    let flags = if directory { libc::AT_REMOVEDIR } else { 0 };
    // SAFETY: parent is live and name is one null-terminated directory entry.
    if unsafe { libc::unlinkat(parent.as_raw_fd(), name.as_ptr(), flags) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
