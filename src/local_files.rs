//! Open files relative to managed directories without following links.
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
pub(crate) fn open_at(parent: &File, name: &str, directory: bool) -> Result<File> {
    ensure!(
        !name.contains('/') && name != "." && name != "..",
        "Invalid file name"
    );
    let name = CString::new(name)?;
    let flags = libc::O_RDONLY
        | libc::O_NOFOLLOW
        | libc::O_NONBLOCK
        | libc::O_CLOEXEC
        | if directory { libc::O_DIRECTORY } else { 0 };
    // SAFETY: parent stays open and name is a single null-terminated component.
    let fd = unsafe { libc::openat(parent.as_raw_fd(), name.as_ptr(), flags) };
    ensure!(
        fd >= 0,
        "File is unavailable or is not a regular local file"
    );
    // SAFETY: openat returned a fresh descriptor that we now own.
    Ok(unsafe { File::from_raw_fd(fd) })
}
