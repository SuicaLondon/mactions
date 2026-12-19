use crate::core::{Backend, Manager, Runner};
use anyhow::Result;
use serde_json::Value;
use std::sync::{Arc, Mutex};

pub(super) struct Fake {
    state: Mutex<&'static str>,
    watch: Mutex<Option<std::path::PathBuf>>,
}

pub(super) fn fixture() -> (tempfile::TempDir, Manager, Arc<Fake>) {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(Fake {
        state: Mutex::new("stopped"),
        watch: Mutex::new(None),
    });
    let manager = Manager::new(dir.path().into(), fake.clone()).unwrap();
    (dir, manager, fake)
}
impl Fake {
    pub(super) fn start_after_removal(&self, path: std::path::PathBuf) {
        *self.watch.lock().unwrap() = Some(path);
    }
    pub(super) fn set_state(&self, state: &'static str) {
        *self.state.lock().unwrap() = state;
    }
}
impl Backend for Fake {
    fn api(&self, _: &str, _: &str, _: Option<Value>) -> Result<Value> {
        unreachable!()
    }
    fn prepare(&self, _: &Runner) -> Result<String> {
        unreachable!()
    }
    fn configure(&self, _: &Runner) -> Result<u64> {
        unreachable!()
    }
    fn recover_registration(&self, _: &Runner) -> Result<Option<u64>> {
        unreachable!()
    }
    fn install_service(&self, _: &Runner) -> Result<()> {
        unreachable!()
    }
    fn start(&self, _: &Runner) -> Result<()> {
        unreachable!()
    }
    fn stop(&self, _: &Runner) -> Result<()> {
        unreachable!()
    }
    fn remove_service(&self, _: &Runner) -> Result<()> {
        unreachable!()
    }
    fn local_status(&self, _: &Runner) -> Result<String> {
        if self
            .watch
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|path| !path.exists())
        {
            return Ok("unmanaged_process".into());
        }
        Ok(self.state.lock().unwrap().to_string())
    }
}
