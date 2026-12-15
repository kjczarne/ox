//! The Logbook's rules (Ox proposal 15): the record format, strict YAML and the canonical
//! writer, kinds, the gate and the queries. A logbook is a folder of auditable records, entities
//! and the entries about them, as Markdown notes with YAML frontmatter in a Git repository.
//!
//! This crate depends on nothing else in Ox. Ox links it in-process, so the rules that check a
//! save are the ones that check a push; `ox-gate` builds it alone for Git hooks and CI.
//! `README.md` lists the invariants no change may break, `docs/format-spec.md` the format, and
//! `docs/architecture.md` the modules and the rules' codes.

// A `Problem` is the error of most functions here: it is reported, not passed up through many
// frames, so boxing it would only add noise.
#![allow(clippy::result_large_err)]

pub mod agents;
pub mod blobs;
pub mod canon;
pub mod config;
pub mod date;
pub mod describe;
pub mod frontmatter;
pub mod gate;
pub mod hash;
pub mod hooks;
pub mod id;
pub mod import;
pub mod kinds;
pub mod links;
pub mod make;
pub mod packs;
pub mod pattern;
pub mod query;
pub mod record;
pub mod rules;
pub mod source;
/// The invented logbook the tests use, for Ox's tests too (the `testing` feature).
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod timestamps;
pub mod tree;
pub mod yaml;

pub use config::Config;
pub use kinds::{Kind, Kinds, RecordType};
pub use record::{Parsed, Record, Ref};
pub use rules::{Problem, Rule, Severity};

use std::path::{Path, PathBuf};

/// A logbook: its folder, its settings and its kinds.
#[derive(Clone, Debug)]
pub struct Logbook {
    pub root: PathBuf,
    pub config: Config,
    pub kinds: Kinds,
    /// Problems with `.logbook/config.toml` and the kind files. A config with problems is
    /// replaced by the defaults; a kind file with problems is left out.
    pub problems: Vec<Problem>,
}

impl Logbook {
    /// Whether `dir` is a logbook's folder: it has `.logbook/config.toml`.
    pub fn is_root(dir: &Path) -> bool {
        dir.join(config::FILE).is_file()
    }

    /// The logbook `path` belongs to: the nearest folder at or above it that is a logbook, as
    /// a file belongs to the nearest Git repository. The search stops at `top` (a vault's root,
    /// say), and a path outside `top` belongs to none.
    pub fn find_root(path: &Path, top: &Path) -> Option<PathBuf> {
        if !path.starts_with(top) {
            return None;
        }
        let mut dir = if path.is_dir() { path } else { path.parent()? };
        loop {
            if Logbook::is_root(dir) {
                return Some(dir.to_path_buf());
            }
            if dir == top {
                return None;
            }
            dir = dir.parent()?;
        }
    }

    /// Open the logbook in `root`, or say why it isn't one.
    pub fn open(root: &Path) -> Result<Logbook, String> {
        let text = std::fs::read_to_string(root.join(config::FILE))
            .map_err(|e| format!("{}: {e}", root.join(config::FILE).display()))?;
        let (config, mut problems) = read_config(&text);
        let (kinds, more) = Kinds::load(root, &config);
        problems.extend(more);
        Ok(Logbook {
            root: root.to_path_buf(),
            config,
            kinds,
            problems,
        })
    }

    /// A logbook from its files' texts, as a Git tree gives them: the config, and the kind files
    /// by path under the logbook's root.
    pub fn from_files<'a>(
        root: PathBuf,
        config: &str,
        kind_files: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Logbook {
        let (config, mut problems) = read_config(config);
        let (kinds, more) = Kinds::from_files(kind_files, &config);
        problems.extend(more);
        Logbook {
            root,
            config,
            kinds,
            problems,
        }
    }

    /// Where a new record of `kind` goes, relative to the logbook's root. `date` is
    /// `YYYY-MM-DD`.
    pub fn new_path(&self, kind: &Kind, id: &str, label: Option<&str>, date: &str) -> String {
        let t = self
            .config
            .paths
            .template(&kind.name, kind.record_type == RecordType::Entity);
        config::expand(
            t,
            &config::PathVars {
                kind: &kind.name,
                id,
                label,
                date,
            },
        )
    }
}

fn read_config(text: &str) -> (Config, Vec<Problem>) {
    match Config::parse(text) {
        Ok(c) => (c, Vec::new()),
        Err(e) => (
            Config::default(),
            vec![Problem::new(Rule::ConfigInvalid, config::FILE, e)],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, files: &[(String, String)]) {
        for (p, t) in files {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
    }

    #[test]
    fn ox_145_a_file_belongs_to_the_nearest_logbook_above_it() {
        let d = tempfile::tempdir().unwrap();
        let vault = d.path();
        write(vault, &packs::init_files(&[]).unwrap());
        let lab = vault.join("lab");
        write(&lab, &packs::init_files(&["biologics"]).unwrap());
        std::fs::create_dir_all(lab.join("lots/2026")).unwrap();
        std::fs::create_dir_all(vault.join("daily")).unwrap();
        let note = lab.join("lots/2026/x.md");
        std::fs::write(&note, "").unwrap();
        assert_eq!(Logbook::find_root(&note, vault), Some(lab.clone()));
        assert_eq!(
            Logbook::find_root(&vault.join("daily"), vault),
            Some(vault.to_path_buf())
        );
        assert_eq!(
            Logbook::find_root(&lab.join("lots"), &lab),
            Some(lab.clone())
        );
        assert_eq!(
            Logbook::find_root(Path::new("/elsewhere/x.md"), vault),
            None
        );
        let top_only = tempfile::tempdir().unwrap();
        assert_eq!(Logbook::find_root(top_only.path(), top_only.path()), None);
    }

    #[test]
    fn ox_145_opens_a_logbook_with_its_config_and_kinds() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), &packs::init_files(&["ml"]).unwrap());
        let lb = Logbook::open(d.path()).unwrap();
        assert!(lb.problems.is_empty(), "{:?}", lb.problems);
        let model = lb.kinds.get("ml_model@1").unwrap();
        assert_eq!(
            lb.new_path(model, "MDL-01JDAX3K9Q7M2V8T4N6R0P5W1C", None, "2026-11-20"),
            "ml_model/MDL-01JDAX3K9Q7M2V8T4N6R0P5W1C.md"
        );
        assert!(Logbook::open(&d.path().join("nothing")).is_err());
        // A broken config is reported, and the defaults apply.
        let lb = Logbook::from_files(d.path().into(), "[ids]\nentry_prefix = 1\n", []);
        assert_eq!(lb.problems[0].rule, Rule::ConfigInvalid);
        assert_eq!(lb.config, Config::default());
    }
}
