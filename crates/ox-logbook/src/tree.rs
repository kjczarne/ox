//! What the gate and the queries know of a logbook's records, through the [`Records`] trait.
//! Ox's index implements it; so does [`Tree`], the records of a folder or a Git commit read into
//! memory, which `ox-gate` and the tests use.

use crate::hash;
use crate::record::{self, Parsed, Record, Ref};
use crate::rules::Problem;
use serde::Serialize;
use serde_json::{Map, Value};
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Who recorded it, as written: `{type: human, user}` or `{type: agent, agent, …}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorded_by: Option<Value>,
    pub refs: Vec<Ref>,
}

/// One result: one value of one measure for one subject, from an entry's `results` or its
/// result table.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ResultValue {
    pub entry: String,
    pub subject: String,
    pub measure: String,
    pub value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualifier: Option<String>,
    /// From the result table, rather than `results`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub table: bool,
}

impl ResultValue {
    /// A result from a mapping with `subject`, `measure` and `value` (and perhaps `unit` and
    /// `qualifier`), as `results` and the default result table hold them.
    pub fn from_map(entry: &str, m: &Map<String, Value>, table: bool) -> Option<ResultValue> {
        let s = |k: &str| m.get(k).and_then(Value::as_str).map(str::to_string);
        Some(ResultValue {
            entry: entry.to_string(),
            subject: s("subject")?,
            measure: s("measure")?,
            value: m.get("value")?.clone(),
            unit: s("unit"),
            qualifier: s("qualifier"),
            table,
        })
    }

    /// An entry's `results`.
    pub fn inline(r: &Record) -> Vec<ResultValue> {
        r.fm.get("results")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_object)
                    .filter_map(|m| ResultValue::from_map(&r.id, m, false))
                    .collect()
            })
            .unwrap_or_default()
    }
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
            tags: r
                .fm
                .get("tags")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            recorded_by: r.fm.get("recorded_by").filter(|v| v.is_object()).cloned(),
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
    /// An entry's results: `results`, then its result table's rows where the index has them.
    fn results(&self, entry: &str) -> Vec<ResultValue>;
    /// Every result about `subject`, from any entry.
    fn results_about(&self, subject: &str) -> Vec<ResultValue>;
    /// The records of the kinds named (any version), by ID.
    fn of_kinds(&self, names: &[String]) -> Vec<Row>;
    /// The results about the records of the kinds named, each with the entry it comes from,
    /// where that entry is sealed and no sealed entry supersedes it: what the matrix reads,
    /// asked once rather than once an entity and once an entry. Each subject's results come in
    /// `results_about`'s order; the entries' rows may come without their `refs`.
    fn sealed_results_about(&self, names: &[String]) -> Vec<(ResultValue, Row)> {
        let mut entries: HashMap<String, Option<Row>> = HashMap::new();
        let mut out = Vec::new();
        for entity in self.of_kinds(names) {
            for v in self.results_about(&entity.id) {
                let entry = entries
                    .entry(v.entry.clone())
                    .or_insert_with(|| {
                        self.get(&v.entry).filter(|e| {
                            e.is_sealed()
                                && !self
                                    .referring(&e.id, "supersedes")
                                    .iter()
                                    .any(Row::is_sealed)
                        })
                    })
                    .clone();
                if let Some(e) = entry {
                    out.push((v, e));
                }
            }
        }
        out
    }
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
    by_kind_name: HashMap<String, Vec<usize>>,
    results: HashMap<String, Vec<ResultValue>>,
    by_subject: HashMap<String, Vec<(String, usize)>>,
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

/// `a/b/../c` → `a/c`, and `a/../../c` → `../c`: a path that climbs above the logbook keeps
/// its `../`, as the paths of files above it are written.
fn normalize(p: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." if out.last().is_some_and(|l| *l != "..") => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out.join("/")
}

/// `f` over `items` on every core, in order. Small lists stay on this thread.
pub fn in_parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    if threads < 2 || items.len() < 256 {
        return items.iter().map(f).collect();
    }
    let size = items.len().div_ceil(threads);
    let f = &f;
    std::thread::scope(|s| {
        let parts: Vec<_> = items
            .chunks(size)
            .map(|c| s.spawn(move || c.iter().map(f).collect::<Vec<R>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|h| h.join().expect("a thread of in_parallel panicked"))
            .collect()
    })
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
        let files: Vec<(String, String)> = files.into_iter().collect();
        for (path, _) in &files {
            t.add_name(path);
        }
        // Reading the records is most of the time a large logbook takes: on every core, with
        // their rows.
        type Read = (Parsed, Option<(Row, Vec<ResultValue>)>);
        let parsed: BTreeMap<String, Read> = in_parallel(&files, |(path, text)| {
            let p = record::parse(path, text);
            let row = match &p {
                Parsed::Record(r) => Some((Row::from_record(r), ResultValue::inline(r))),
                _ => None,
            };
            (path.clone(), (p, row))
        })
        .into_iter()
        .collect();
        drop(files);
        for p in others {
            t.add_name(&p);
        }
        for (path, (p, row)) in parsed {
            match (p, row) {
                (Parsed::Record(r), Some((row, inline))) => t.push_row(*r, row, inline),
                (Parsed::Broken { id, problem }, _) => t.broken.push(Broken { path, id, problem }),
                _ => {}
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

    fn push_row(&mut self, r: Record, row: Row, inline: Vec<ResultValue>) {
        let i = self.rows.len();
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
        self.by_kind_name
            .entry(row.kind_name().to_string())
            .or_default()
            .push(i);
        if !inline.is_empty() {
            self.add_results(&row.id, inline);
        }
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

    /// Add results to an entry, such as its result table's rows.
    pub fn add_results(&mut self, entry: &str, values: Vec<ResultValue>) {
        let list = self.results.entry(entry.to_string()).or_default();
        for v in values {
            self.by_subject
                .entry(v.subject.clone())
                .or_default()
                .push((entry.to_string(), list.len()));
            list.push(v);
        }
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
    fn results(&self, entry: &str) -> Vec<ResultValue> {
        self.results.get(entry).cloned().unwrap_or_default()
    }

    fn results_about(&self, subject: &str) -> Vec<ResultValue> {
        self.by_subject
            .get(subject)
            .map(|v| v.iter().map(|(e, i)| self.results[e][*i].clone()).collect())
            .unwrap_or_default()
    }

    fn of_kinds(&self, names: &[String]) -> Vec<Row> {
        let mut out: Vec<Row> = names
            .iter()
            .flat_map(|n| self.by_kind_name.get(n).into_iter().flatten())
            .map(|i| self.rows[*i].clone())
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out.dedup_by(|a, b| a.id == b.id);
        out
    }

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
        // From the root, then from the linking file's folder, then as the end of a path. A
        // path that starts by climbing (`../`) is read from the linking file's folder only.
        if !t.starts_with("../") && lower_forms(t).iter().any(|f| self.paths.contains(f)) {
            return true;
        }
        let dir = from.rsplit_once('/').map_or("", |(d, _)| d);
        let rel = normalize(&format!("{dir}/{target}"));
        if lower_forms(&rel).iter().any(|f| self.paths.contains(f)) {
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
