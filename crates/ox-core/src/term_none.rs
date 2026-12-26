//! Terminal sessions where there are none (Android, and builds without
//! the `terminal` feature): the same interface as `term.rs`, saying no terminal can open here.

use crate::vault::Event;
use serde::Serialize;
use std::path::Path;
use std::sync::Arc;

pub type Emit = Arc<dyn Fn(Event) + Send + Sync>;

const NONE: &str = "there is no terminal on this platform, or it was left out of this build of Ox";

#[derive(Default)]
pub struct Terminals {
    _none: (),
}

#[derive(Serialize, Debug)]
pub struct SessionInfo {
    pub id: u64,
    pub alive: bool,
    pub title: String,
}

pub fn default_shell() -> String {
    String::new()
}

impl Terminals {
    pub fn set_emitter(&self, _emit: Emit) {}

    pub fn open(
        &self,
        _cwd: &Path,
        _cols: u16,
        _rows: u16,
        _shell: Option<&str>,
        _run: Option<&str>,
        _title: &str,
    ) -> Result<u64, String> {
        Err(NONE.into())
    }

    pub fn write(&self, _id: u64, _data: &[u8]) -> Result<(), String> {
        Err(NONE.into())
    }

    pub fn resize(&self, _id: u64, _cols: u16, _rows: u16) -> Result<(), String> {
        Err(NONE.into())
    }

    pub fn attach(&self, _id: u64) -> Result<(String, bool), String> {
        Err(NONE.into())
    }

    pub fn close(&self, _id: u64) -> bool {
        false
    }

    pub fn list(&self) -> Vec<SessionInfo> {
        vec![]
    }
}
