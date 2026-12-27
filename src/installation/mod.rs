//! Installation, dashboard services, and host-level settings.
pub mod config;
pub mod service;
pub mod uninstall;
pub mod update;

use crate::file_lock::FileLock;
use anyhow::{Context, Result};
use std::{fs::OpenOptions, path::Path};

pub fn operation_guard(root: &Path) -> Result<FileLock> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("manager.lock"))?;
    FileLock::try_exclusive(file)
        .context("Another management operation is running. Wait for it to finish and retry")
}
