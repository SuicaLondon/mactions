//! macOS adapter for GitHub CLI, runner installation, and launchd services.
mod api;
mod backend;
mod commands;
mod github;
mod masking;
mod paths;
mod service;

pub use paths::{default_root, find_gh};
use std::path::PathBuf;

pub struct Native {
    pub root: PathBuf,
    pub gh: PathBuf,
    api: api::Api,
    /// A folder outside every home folder, where the job-log masking hook lives.
    shared: PathBuf,
    /// Fixed names for tests. `None` reads this account and Mac whenever a runner starts.
    identity: Option<masking::Identity>,
}

impl Native {
    pub fn new(root: PathBuf, gh: PathBuf) -> Self {
        Self {
            root,
            gh,
            api: api::Api::new("https://api.github.com"),
            shared: masking::SHARED_FOLDER.into(),
            identity: None,
        }
    }

    /// Uses GitHub, unless `MACTIONS_TEST_GITHUB_PORT` names the server that stands in for it
    /// in the native integration test. With a stand-in this sets `GH_TOKEN` for the process, so
    /// call it before any thread starts.
    pub fn from_env(root: PathBuf, gh: PathBuf) -> anyhow::Result<Self> {
        let mut native = Self::new(root, gh);
        if let Some(api) = api::Api::stand_in_from_env()? {
            native.api = api;
        }
        Ok(native)
    }

    /// Sends REST requests to a loopback test server instead of GitHub.
    #[cfg(test)]
    pub(crate) fn with_api_base(root: PathBuf, gh: PathBuf, base: &str) -> Self {
        Self {
            // Tests never write the masking hook outside their own temporary folder.
            shared: root.join("shared"),
            identity: None,
            root,
            gh,
            api: api::Api::without_proxy(base),
        }
    }
}

#[cfg(test)]
pub(crate) mod test_api;
#[cfg(test)]
mod tests;
