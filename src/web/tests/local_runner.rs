use crate::core::{Backend, Manager, Runner};
use anyhow::Result;
use serde_json::Value;
use std::sync::{Arc, Mutex};

pub(super) struct Fake(Mutex<&'static str>);

pub(super) fn fixture() -> (tempfile::TempDir, Manager, Arc<Fake>) {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(Fake(Mutex::new("stopped")));
    let manager = Manager::new(dir.path().into(), fake.clone()).unwrap();
    (dir, manager, fake)
}
impl Fake {
    pub(super) fn set_state(&self, state: &'static str) {
        *self.0.lock().unwrap() = state;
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
        Ok(self.0.lock().unwrap().to_string())
    }
}
