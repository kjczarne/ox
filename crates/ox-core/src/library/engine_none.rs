//! The reference library in builds without the `citations` feature: no library is read, so
//! citations stay as they are written, and nothing is formatted.

use super::*;
use crate::cite;

const NONE: &str = "this build of Ox was made without the Citations plugin";

pub(super) struct Items;

pub(super) fn csl(_: &Items, _: usize) -> Option<Value> {
    None
}

pub(super) fn sort_csl(_: &mut Items) {}

pub(super) fn load_file(_: &Path) -> Result<Library, String> {
    Err(NONE.into())
}

pub(super) fn from_csl(
    source: String,
    _: Vec<Value>,
    warnings: Vec<String>,
    stamps: Vec<(PathBuf, Option<SystemTime>)>,
) -> Library {
    Library::build(source, vec![], Items, warnings, stamps)
}

pub struct CiteStyle {
    pub name: String,
}

impl CiteStyle {
    pub fn load(_: &Path, _: &str, _: &str) -> Result<CiteStyle, String> {
        Err(NONE.into())
    }
}

impl Library {
    pub fn render(&self, _: &CiteStyle, groups: &[Vec<cite::Item>]) -> RenderOut {
        RenderOut {
            citations: vec![None; groups.len()],
            bibliography: vec![],
        }
    }

    pub fn entry_html(&self, _: &CiteStyle, _: &str) -> Option<String> {
        None
    }
}
