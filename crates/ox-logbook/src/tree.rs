//! What the gate and the queries know of a logbook's records, through the [`Records`] trait.
//! Ox's index implements it; so does [`Tree`], the records of a folder or a Git commit read into
//! memory, which `ox-gate` and the tests use.

use crate::hash;
use crate::record::{self, Parsed, Record, Ref};
use crate::rules::Problem;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// One record, as an index keeps it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    /// Relative to the logbook's root.
    pub path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// An entity's identity hash, computed from its identity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity_hash: Option<String>,
    /// The SHA-256 of the file's bytes.
    pub hash: String,
    pub refs: Vec<Ref>,
}

impl Row {
    pub fn from_record(r: &Record) -> Row {
        Row {
            id: r.id.clone(),
            path: r.path.clone(),
            kind: r.kind.clone(),
            status: r.status().map(str::to_string),
            date: r.date().map(str::to_string),
            label: r.label().map(str::to_string),
            identity_hash: r
                .fm
                .get("identity")
                .filter(|v| v.is_object())
                .map(hash::identity_hash),
            hash: r.hash.clone(),
            refs: r.refs(),
        }
    }

    pub fn kind_name(&self) -> &str {
        self.kind.split('@').next().unwrap_or(&self.kind)
    }

    pub fn is_sealed(&self) -> bool {
        self.status.as_deref() == Some("sealed")
    }

    /// The IDs it refers to under `key`.
    pub fn refs_under<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.refs
            .iter()
            .filter(move |r| r.key == key)
            .map(|r| r.id.as_str())
    }
}

/// What the gate and the queries ask of a logbook's records.
pub trait Records {
    /// The record with `id` (with duplicates, the first by path).
    fn get(&self, id: &str) -> Option<Row>;
    /// The paths of every record with `id`, sorted.
    fn paths(&self, id: &str) -> Vec<String>;
    /// The records that refer to `id` under `key` (`subjects`, `derived_from`…), by ID.
    fn referring(&self, id: &str, key: &str) -> Vec<Row>;
    /// The entities of the kind `name` (any version) whose identity hashes to `hash`.
    fn with_identity(&self, name: &str, hash: &str) -> Vec<Row>;
    /// A record of the kind `kind` (`name@N`), if any uses it.
    fn using_kind(&self, kind: &str) -> Option<Row>;
    /// Whether a link's target names a file, for a link in the file at `from` (both relative to
    /// the logbook's root): by path, relative to `from`, or by name, as Ox resolves links.
    fn resolves(&self, target: &str, from: &str) -> bool;
}

/// A record that could not be read.
#[derive(Clone, Debug, PartialEq)]
pub struct Broken {
    pub path: String,
    pub id: Option<String>,
    pub problem: Problem,
}

/// The records of a logbook, in memory.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    /// By path.
    pub records: Vec<Record>,
    pub broken: Vec<Broken>,
    rows: Vec<Row>,
    by_id: HashMap<String, Vec<usize>>,
    by_ref: HashMap<(String, String), Vec<usize>>,
    by_identity: HashMap<(String, String), Vec<usize>>,
    by_kind: HashMap<String, usize>,
    /// Every file's path, lower-cased, relative to the logbook's root (`../` for files above
    /// it), with and without `.md`.
    paths: HashSet<String>,
    /// Every file's name, lower-cased, with and without `.md`.
    names: HashSet<String>,
}

fn lower_forms(p: &str) -> [String; 2] {
    let l = p.to_lowercase();
    let bare = l.strip_suffix(".md").unwrap_or(&l).to_string();
    [l, bare]
}

/// `a/b/../c` → `a/c`; `None` when it climbs above the root.
fn normalize(p: &str) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            c => out.push(c),
        }
    }
    Some(out.join("/"))
}

impl Tree {
    /// Read a logbook's files: `(path, text)` for every Markdown file under it outside hidden
    /// folders, and the paths of every other file a link may name (with `../` for files above
    /// the logbook, in a vault larger than it).
    pub fn build(
        files: impl IntoIterator<Item = (String, String)>,
        others: impl IntoIterator<Item = String>,
    ) -> Tree {
        let mut t = Tree::default();
        let mut parsed: BTreeMap<String, Parsed> = BTreeMap::new();
        for (path, text) in files {
            t.add_name(&path);
            parsed.insert(path.clone(), record::parse(&path, &text));
        }
        for p in others {
            t.add_name(&p);
        }
        for (path, p) in parsed {
            match p {
                Parsed::Record(r) => t.push(*r),
                Parsed::Broken { id, problem } => t.broken.push(Broken { path, id, problem }),
                Parsed::NotRecord => {}
            }
        }
        t
    }

    fn add_name(&mut self, path: &str) {
        for f in lower_forms(path) {
            self.paths.insert(f);
        }
        let name = path.rsplit('/').next().unwrap_or(path);
        for f in lower_forms(name) {
            self.names.insert(f);
        }
    }

    fn push(&mut self, r: Record) {
        let i = self.rows.len();
        let row = Row::from_record(&r);
        self.by_id.entry(row.id.clone()).or_default().push(i);
        for rf in &row.refs {
            let e = self
                .by_ref
                .entry((rf.id.clone(), rf.key.to_string()))
                .or_default();
            if e.last() != Some(&i) {
                e.push(i);
            }
        }
        if let Some(h) = &row.identity_hash {
            self.by_identity
                .entry((row.kind_name().to_string(), h.clone()))
                .or_default()
                .push(i);
        }
        self.by_kind.entry(row.kind.clone()).or_insert(i);
        self.rows.push(row);
        self.records.push(r);
    }

    /// The record with `id`, read.
    pub fn record(&self, id: &str) -> Option<&Record> {
        self.by_id.get(id).map(|v| &self.records[v[0]])
    }

    /// Every record's row.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// An empty tree that resolves the given file paths, for tests and single files.
    pub fn with_files<'a>(paths: impl IntoIterator<Item = &'a str>) -> Tree {
        let mut t = Tree::default();
        for p in paths {
            t.add_name(p);
        }
        t
    }
}

impl Records for Tree {
    fn get(&self, id: &str) -> Option<Row> {
        self.by_id.get(id).map(|v| self.rows[v[0]].clone())
    }

    fn paths(&self, id: &str) -> Vec<String> {
        let mut out: Vec<String> = self
            .by_id
            .get(id)
            .map(|v| v.iter().map(|i| self.rows[*i].path.clone()).collect())
            .unwrap_or_default();
        out.sort();
        out
    }

    fn referring(&self, id: &str, key: &str) -> Vec<Row> {
        self.by_ref
            .get(&(id.to_string(), key.to_string()))
            .map(|v| v.iter().map(|i| self.rows[*i].clone()).collect())
            .unwrap_or_default()
    }

    fn with_identity(&self, name: &str, hash: &str) -> Vec<Row> {
        self.by_identity
            .get(&(name.to_string(), hash.to_string()))
            .map(|v| v.iter().map(|i| self.rows[*i].clone()).collect())
            .unwrap_or_default()
    }

    fn using_kind(&self, kind: &str) -> Option<Row> {
        self.by_kind.get(kind).map(|i| self.rows[*i].clone())
    }

    fn resolves(&self, target: &str, from: &str) -> bool {
        let t = target.trim_start_matches('/');
        if !t.contains('/') {
            return lower_forms(t).iter().any(|f| self.names.contains(f));
        }
        // From the root, then from the linking file's folder, then as the end of a path.
        if lower_forms(t).iter().any(|f| self.paths.contains(f)) {
            return true;
        }
        let dir = from.rsplit_once('/').map_or("", |(d, _)| d);
        if let Some(rel) = normalize(&format!("{dir}/{target}"))
            && lower_forms(&rel).iter().any(|f| self.paths.contains(f))
        {
            return true;
        }
        let tail = lower_forms(t);
        self.paths
            .iter()
            .any(|p| tail.iter().any(|f| p.ends_with(&format!("/{f}"))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Tree {
        Tree::build(
            [
                (
                    "lots/a.md".to_string(),
                    "---\nid: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC\nkind: lot@1\nidentity:\n  batch: B1\nderived_from:\n  - {id: VHH-01JDAX3K9Q7M2V8T4N6R0P5W1C, relation: expressed_from}\n---\n".to_string(),
                ),
                (
                    "exp/e.md".to_string(),
                    "---\nid: EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC\nkind: note@1\nstatus: sealed\nsubjects:\n  - {ref: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC, role: sample}\n---\n".to_string(),
                ),
                ("notes/Plate reader protocol.md".to_string(), "# Protocol\n".to_string()),
                ("bad.md".to_string(), "---\nid: X\nkind: lot@1\nwhen: 2026-01-01\n---\n".to_string()),
            ],
            ["attachments/gel.png".to_string(), "../daily/2026-11-20.md".to_string()],
        )
    }

    #[test]
    fn ox_145_a_tree_indexes_its_records() {
        let t = tree();
        assert_eq!(t.records.len(), 2);
        assert_eq!(t.broken.len(), 1);
        assert_eq!(t.broken[0].path, "bad.md");
        let lot = t.get("LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC").unwrap();
        assert_eq!(lot.path, "lots/a.md");
        assert_eq!(
            lot.identity_hash.as_deref(),
            Some(hash::identity_hash(&serde_json::json!({"batch": "B1"})).as_str())
        );
        let r = t.referring("LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC", "subjects");
        assert_eq!(r[0].id, "EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC");
        assert!(r[0].is_sealed());
        assert_eq!(
            t.referring("VHH-01JDAX3K9Q7M2V8T4N6R0P5W1C", "derived_from")[0].id,
            lot.id
        );
        assert_eq!(
            t.with_identity("lot", lot.identity_hash.as_ref().unwrap())
                .len(),
            1
        );
        assert_eq!(t.using_kind("note@1").unwrap().path, "exp/e.md");
        assert!(t.using_kind("note@2").is_none());
        assert_eq!(t.paths("LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC"), ["lots/a.md"]);
    }

    #[test]
    fn ox_145_links_resolve_as_ox_resolves_them() {
        let t = tree();
        assert!(t.resolves("Plate reader protocol", "exp/e.md"));
        assert!(t.resolves("plate reader protocol.md", "exp/e.md"));
        assert!(t.resolves("gel.png", "exp/e.md"));
        assert!(t.resolves("notes/Plate reader protocol", "exp/e.md"));
        assert!(t.resolves("../notes/Plate reader protocol.md", "exp/e.md"));
        assert!(!t.resolves("reader protocol", "x.md"));
        assert!(
            t.resolves("2026-11-20", "exp/e.md"),
            "a file above the logbook"
        );
        assert!(!t.resolves("Missing note", "exp/e.md"));
        assert!(!t.resolves("../../far/away.md", "exp/e.md"));
    }
}
