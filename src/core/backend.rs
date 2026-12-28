use super::{Runner, Target};
use anyhow::{bail, Result};
use serde_json::Value;
use std::{fmt, path::PathBuf};

/// No usable API response was received. A write may already have succeeded.
#[derive(Debug)]
pub(crate) struct ApiResponseError(pub &'static str);

impl fmt::Display for ApiResponseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

pub trait Backend: Send + Sync {
    fn api(&self, method: &str, endpoint: &str, body: Option<Value>) -> Result<Value>;
    /// Returns the signed-in user and its classic OAuth scopes when GitHub reports them.
    fn user_with_scopes(&self) -> Result<(Value, Option<Vec<String>>)> {
        Ok((self.api("GET", "/user", None)?, None))
    }
    fn job_logs(
        &self,
        _repository: &str,
        _job_id: u64,
        _step_number: Option<u64>,
    ) -> Result<String> {
        bail!("GitHub job log downloads are unavailable")
    }
    fn step_log_fallback(
        &self,
        _repository: &str,
        _job_id: u64,
        _run_attempt: u64,
    ) -> Result<String> {
        bail!("GitHub step log fallback is unavailable")
    }
    fn prepare(&self, runner: &Runner) -> Result<String>;
    fn configure(&self, runner: &Runner) -> Result<u64>;
    fn registration_token(&self, _target: &Target) -> Result<Option<String>> {
        Ok(None)
    }
    fn configure_with_token(&self, _runner: &Runner, _token: &str) -> Result<u64> {
        bail!("Registration token configuration is unavailable")
    }
    fn github_cli(&self) -> Option<PathBuf> {
        None
    }
    fn recover_registration(&self, runner: &Runner) -> Result<Option<u64>>;
    fn install_service(&self, runner: &Runner) -> Result<()>;
    fn start(&self, runner: &Runner) -> Result<()>;
    fn stop(&self, runner: &Runner) -> Result<()>;
    fn remove_service(&self, runner: &Runner) -> Result<()>;
    fn local_status(&self, runner: &Runner) -> Result<String>;
    /// What this runner's job logs on GitHub still reveal about the Mac, each with its fix.
    fn privacy_warnings(&self, _runner: &Runner) -> Vec<String> {
        vec![]
    }
}
