//! The blob store (OX-162, Hydrox's CR-6 and FR-26) and result tables (OX-153, FR-12).
//!
//! A blob is a file kept by the SHA-256 of its bytes, at `<dir>/sha256/<aa>/<bb>/<hex>`, and
//! named in records as `sha256:<hex>`. It is written once and never overwritten. The store is
//! outside Git, and travels by a synced folder (`[blobs] dir`, anywhere) or by Git LFS (OX-164):
//! then the store is in Git, and Git keeps pointers, `oid sha256:<hex>`, the blob's own name.
//! A pointer in the store, where Git LFS has not fetched the blob, counts as no blob.

use crate::Logbook;
use crate::gate;
use crate::hash;
use crate::kinds::Kind;
use crate::record::Record;
use crate::rules::{Problem, Rule, Severity};
use crate::tree::{ResultValue, Tree};
use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// A logbook's blob store.
#[derive(Clone, Debug)]
pub struct Store {
    pub dir: PathBuf,
}

fn tmp_name() -> String {
    let mut r = [0u8; 8];
    let _ = getrandom::fill(&mut r);
    format!(".tmp-{}", hash::hex(&r))
}

impl Store {
    /// The store `[blobs] dir` names: relative to the logbook, or absolute.
    pub fn of(lb: &Logbook) -> Store {
        let d = Path::new(&lb.config.blobs.dir);
        Store {
            dir: if d.is_absolute() {
                d.to_path_buf()
            } else {
                lb.root.join(d)
            },
        }
    }

    /// Whether the store's folder exists (a clone may not have it).
    pub fn exists(&self) -> bool {
        self.dir.is_dir()
    }

    /// Where the blob `sha256:<hex>` is kept.
    pub fn path(&self, addr: &str) -> Option<PathBuf> {
        if !hash::is_sha256(addr) {
            return None;
        }
        let h = &addr["sha256:".len()..];
        Some(self.dir.join("sha256").join(&h[..2]).join(&h[2..4]).join(h))
    }

    /// Whether the blob is here: its bytes, not a Git LFS pointer to them.
    pub fn has(&self, addr: &str) -> bool {
        self.path(addr)
            .is_some_and(|p| p.is_file() && !is_pointer_file(&p))
    }

    /// Whether only the blob's Git LFS pointer is here: Git LFS has not fetched it.
    pub fn is_pointer(&self, addr: &str) -> bool {
        self.path(addr).is_some_and(|p| is_pointer_file(&p))
    }

    pub fn get(&self, addr: &str) -> io::Result<Vec<u8>> {
        let p = self.path(addr).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("`{addr}` is not a blob's name"),
            )
        })?;
        if is_pointer_file(&p) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("only {addr}'s Git LFS pointer is here: fetch the blob (git lfs pull)"),
            ));
        }
        std::fs::read(p)
    }

    /// Store `bytes`, and give their name. Storing what is already there changes nothing.
    pub fn put(&self, bytes: &[u8]) -> io::Result<String> {
        let addr = hash::sha256(bytes);
        self.settle(&addr, |f| f.write_all(bytes))?;
        Ok(addr)
    }

    /// Store a file's bytes, read as they are copied, and give their name.
    pub fn put_file(&self, src: &Path) -> io::Result<String> {
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(tmp_name());
        let mut h = Sha256::new();
        {
            let mut from = std::fs::File::open(src)?;
            let mut to = std::fs::File::create(&tmp)?;
            let mut buf = vec![0u8; 1 << 16];
            loop {
                let n = from.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                to.write_all(&buf[..n])?;
            }
            to.sync_all()?;
        }
        let addr = format!("sha256:{}", hash::hex(&h.finalize()));
        let r = self.place(&tmp, &addr);
        let _ = std::fs::remove_file(&tmp);
        r.map(|_| addr)
    }

    fn settle(
        &self,
        addr: &str,
        write: impl FnOnce(&mut std::fs::File) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.has(addr) {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(tmp_name());
        let r = (|| {
            let mut f = std::fs::File::create(&tmp)?;
            write(&mut f)?;
            f.sync_all()?;
            self.place(&tmp, addr)
        })();
        let _ = std::fs::remove_file(&tmp);
        r
    }

    /// Put a finished temporary file in its place, without ever replacing a file there (but a
    /// Git LFS pointer to these bytes, which they replace).
    fn place(&self, tmp: &Path, addr: &str) -> io::Result<()> {
        let dest = self.path(addr).expect("a sha256 name");
        if dest.is_file() {
            if !is_pointer_file(&dest) {
                return Ok(());
            }
            std::fs::remove_file(&dest)?;
        }
        std::fs::create_dir_all(dest.parent().expect("in a folder"))?;
        match std::fs::hard_link(tmp, &dest) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
            Err(_) => {
                // No hard links here (some file systems): create the file only if it is new.
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&dest)
                {
                    Ok(mut f) => {
                        f.write_all(&std::fs::read(tmp)?)?;
                        f.sync_all()?;
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
                    Err(e) => return Err(e),
                }
            }
        }
        let mut perm = std::fs::metadata(&dest)?.permissions();
        perm.set_readonly(true);
        let _ = std::fs::set_permissions(&dest, perm);
        Ok(())
    }

    /// Whether a stored blob's bytes still hash to its name.
    pub fn verify(&self, addr: &str) -> io::Result<bool> {
        let mut f = std::fs::File::open(self.path(addr).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("`{addr}` is not a blob's name"),
            )
        })?)?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Ok(format!("sha256:{}", hash::hex(&h.finalize())) == addr)
    }
}

/// A result table, read: its columns, and each row (with its line in the file) as a mapping of
/// the cells that are not empty.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<(usize, Map<String, Value>)>,
}

/// The JSON types a row schema gives each column.
pub(crate) fn column_types(kind: &Kind) -> HashMap<String, Vec<String>> {
    let mut out = HashMap::new();
    let Some(row) = &kind.results_row else {
        return out;
    };
    let props = row.get("properties").and_then(Value::as_object);
    for (col, s) in props.into_iter().flatten() {
        let s = match s
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|r| r.strip_prefix("#/$defs/"))
        {
            Some(name) => kind.defs.get(name).unwrap_or(s),
            None => s,
        };
        let types = match s.get("type") {
            Some(Value::String(t)) => vec![t.clone()],
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        };
        out.insert(col.clone(), types);
    }
    out
}

/// A cell as the column's type reads it: numbers and booleans where the column allows them.
pub(crate) fn cell(text: &str, types: Option<&Vec<String>>) -> Value {
    let any = types.is_none_or(|t| t.is_empty());
    let has = |t: &str| types.is_some_and(|ts| ts.iter().any(|x| x == t));
    if any || has("number") || has("integer") {
        if let Ok(i) = text.parse::<i64>() {
            return Value::Number(i.into());
        }
        // `inf` and `NaN` parse, but are no JSON number.
        if let Ok(f) = text.parse::<f64>()
            && let Some(n) = Number::from_f64(f)
        {
            return Value::Number(n);
        }
    }
    if has("boolean") {
        match text {
            "true" => return Value::Bool(true),
            "false" => return Value::Bool(false),
            _ => {}
        }
    }
    Value::String(text.to_string())
}

/// Read a result table: UTF-8 CSV with a header row (RFC 4180).
pub fn read_table(kind: &Kind, bytes: &[u8]) -> Result<Table, String> {
    let types = column_types(kind);
    let mut r = csv::ReaderBuilder::new()
        .has_headers(true)
        .from_reader(bytes);
    let columns: Vec<String> = r
        .headers()
        .map_err(|e| format!("the header: {e}"))?
        .iter()
        .map(|c| c.trim().to_string())
        .collect();
    let mut rows = Vec::new();
    for rec in r.records() {
        let rec = rec.map_err(|e| e.to_string())?;
        let line = rec.position().map_or(0, |p| p.line() as usize);
        let mut m = Map::new();
        for (c, v) in columns.iter().zip(rec.iter()) {
            let v = v.trim();
            if !v.is_empty() {
                m.insert(c.clone(), cell(v, types.get(c)));
            }
        }
        rows.push((line, m));
    }
    Ok(Table { columns, rows })
}

/// The rows of a table that are results (with `subject`, `measure` and `value`).
pub fn table_values(entry: &str, t: &Table) -> Vec<ResultValue> {
    t.rows
        .iter()
        .filter_map(|(_, m)| ResultValue::from_map(entry, m, true))
        .collect()
}

/// At most this many problems are reported from one table, and then a count of the rest.
const MAX_ROW_PROBLEMS: usize = 20;

/// A result table's problems (LB408): its columns against the kind's row schema, and each row
/// against the schema, the entry's subjects and the kind's measures.
pub fn check_table(kind: &Kind, rec: &Record, t: &Table) -> Vec<Problem> {
    let line = rec.line_of("/results_table").unwrap_or(0);
    let p = |msg: String| {
        Problem::new(
            Rule::ResultsTable,
            &rec.path,
            format!("result table: {msg}"),
        )
        .at(line, 0)
        .pointer("/results_table")
    };
    let Some((cols, required)) = kind.row_columns() else {
        return vec![p(format!(
            "`{}` entries have no result table",
            kind.kind_ref()
        ))];
    };
    let mut out = Vec::new();
    for r in &required {
        if !t.columns.contains(r) {
            out.push(p(format!("no `{r}` column")));
        }
    }
    let closed = kind
        .results_row
        .as_ref()
        .and_then(|r| r.get("additionalProperties"))
        == Some(&Value::Bool(false));
    let known: HashSet<&String> = cols.iter().collect();
    if closed {
        for c in &t.columns {
            if !known.contains(c) {
                out.push(p(format!("`{c}` is not a column of `{}`", kind.kind_ref())));
            }
        }
    }
    let subjects: HashSet<String> = rec
        .refs()
        .into_iter()
        .filter(|r| r.key == "subjects")
        .map(|r| r.id)
        .collect();
    let mut row_problems = Vec::new();
    for (n, row) in &t.rows {
        let mut row = row.clone();
        if closed {
            row.retain(|k, _| known.contains(k));
        }
        for v in kind.validate_row(&Value::Object(row.clone())) {
            row_problems.push(p(format!("line {n}: {}", v.message)));
        }
        for (_, msg) in gate::result_problems(kind, &subjects, &row) {
            row_problems.push(p(format!("line {n}: {msg}")));
        }
    }
    let more = row_problems.len().saturating_sub(MAX_ROW_PROBLEMS);
    out.extend(row_problems.into_iter().take(MAX_ROW_PROBLEMS));
    if more > 0 {
        out.push(p(format!("and {more} more problems")));
    }
    out
}

/// The blob of an entry's result table.
pub fn table_blob(rec: &Record) -> Option<&str> {
    rec.fm.get("results_table")?.get("blob")?.as_str()
}

/// The blobs an entry names: (pointer, address).
pub fn blobs_of(rec: &Record) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(a) = rec.fm.get("attachments").and_then(Value::as_array) {
        for (i, x) in a.iter().enumerate() {
            if let Some(b) = x.get("blob").and_then(Value::as_str) {
                out.push((format!("/attachments/{i}/blob"), b.to_string()));
            }
        }
    }
    if let Some(b) = table_blob(rec) {
        out.push(("/results_table/blob".into(), b.to_string()));
    }
    out
}

/// An entry's blobs: each in the store (LB601, at `missing`'s severity), and, when `deep`, each
/// hashing to its name (LB602) and the result table valid (LB408).
pub fn check_entry(
    lb: &Logbook,
    store: &Store,
    rec: &Record,
    deep: bool,
    missing: Severity,
) -> Vec<Problem> {
    let mut out = Vec::new();
    for (ptr, addr) in blobs_of(rec) {
        if !hash::is_sha256(&addr) {
            continue; // The schema says so.
        }
        let line = rec.line_of(&ptr).unwrap_or(0);
        if store.is_pointer(&addr) {
            out.push(
                Problem::new(
                    Rule::BlobMissing,
                    &rec.path,
                    format!("only {addr}'s Git LFS pointer is in the blob store: fetch the blob (git lfs pull)"),
                )
                .at(line, 0)
                .pointer(ptr.clone())
                .severity(missing),
            );
            continue;
        }
        if !store.has(&addr) {
            out.push(
                Problem::new(
                    Rule::BlobMissing,
                    &rec.path,
                    format!(
                        "{addr} is not in the blob store ({}): fetch it, through Git LFS or the synced folder",
                        store.dir.display()
                    ),
                )
                .at(line, 0)
                .pointer(ptr.clone())
                .severity(missing),
            );
            continue;
        }
        if !deep {
            continue;
        }
        match store.verify(&addr) {
            Ok(true) => {}
            Ok(false) => out.push(
                Problem::new(
                    Rule::BlobHash,
                    &rec.path,
                    format!("the stored {addr} has been altered: its bytes hash to something else"),
                )
                .at(line, 0)
                .pointer(ptr.clone()),
            ),
            Err(e) => out.push(
                Problem::new(Rule::BlobMissing, &rec.path, format!("{addr}: {e}"))
                    .at(line, 0)
                    .pointer(ptr.clone()),
            ),
        }
        if ptr == "/results_table/blob"
            && let Ok(kind) = lb.kinds.resolve(&rec.kind)
            && kind.results_row.is_some()
        {
            match store
                .get(&addr)
                .map_err(|e| e.to_string())
                .and_then(|b| read_table(kind, &b))
            {
                Ok(t) => out.extend(check_table(kind, rec, &t)),
                Err(e) => out.push(
                    Problem::new(Rule::ResultsTable, &rec.path, format!("result table: {e}"))
                        .at(line, 0)
                        .pointer("/results_table"),
                ),
            }
        }
    }
    out
}

/// The blob a Git LFS pointer names, `sha256:<hex>` (None: these bytes are no pointer).
pub fn lfs_pointer(bytes: &[u8]) -> Option<String> {
    if bytes.len() > 1024 {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines();
    if !lines
        .next()?
        .starts_with("version https://git-lfs.github.com/spec/")
    {
        return None;
    }
    let oid = lines.find_map(|l| l.strip_prefix("oid sha256:"))?.trim();
    let addr = format!("sha256:{oid}");
    hash::is_sha256(&addr).then_some(addr)
}

fn is_pointer_file(p: &Path) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.len() <= 1024)
        && std::fs::read(p).is_ok_and(|b| lfs_pointer(&b).is_some())
}

/// The blob a path names, `sha256:<hex>`, when the path (from the logbook's root) is a blob in
/// a store inside the logbook: `<blobs.dir>/sha256/<aa>/<bb>/<hex>`.
pub fn named_by_path(lb: &Logbook, path: &str) -> Option<String> {
    let dir = lb.config.blobs.dir.trim_end_matches('/');
    if Path::new(dir).is_absolute() {
        return None;
    }
    let rest = path.strip_prefix(dir)?.strip_prefix("/sha256/")?;
    let parts: Vec<&str> = rest.split('/').collect();
    let [a, b, h] = parts[..] else {
        return None;
    };
    let addr = format!("sha256:{h}");
    (hash::is_sha256(&addr)
        && h.starts_with(a)
        && h[2..].starts_with(b)
        && a.len() == 2
        && b.len() == 2)
        .then_some(addr)
}

/// `.logbook/.gitattributes`, for a store kept by Git LFS: every blob a pointer in Git.
pub const LFS_ATTRIBUTES: &str = "# The blob store, kept by Git LFS (see the Logbook's guide).\nblobs/** filter=lfs diff=lfs merge=lfs -text\n";

/// `.logbook/.gitignore` for a store kept by Git LFS: the store is no longer ignored.
pub const LFS_GITIGNORE: &str =
    "# The blob store is kept by Git LFS: see .gitattributes and the Logbook's guide.\n";

/// Whether a logbook's store is kept by Git LFS: its `.logbook/.gitattributes` says so.
pub fn kept_by_lfs(attributes: &str) -> bool {
    attributes
        .lines()
        .any(|l| l.trim_start().starts_with("blobs/") && l.contains("filter=lfs"))
}

/// The rows of an entry's result table as results, when the table is in the store and can be
/// read (`None` otherwise, and for an entry without a table).
pub fn table_results(lb: &Logbook, store: &Store, rec: &Record) -> Option<Vec<ResultValue>> {
    let addr = table_blob(rec)?;
    let kind = lb.kinds.resolve(&rec.kind).ok()?;
    let bytes = store.get(addr).ok()?;
    let t = read_table(kind, &bytes).ok()?;
    Some(table_values(&rec.id, &t))
}

/// Add the rows of every result table in the store to a tree's results, for the queries.
pub fn load_tables(lb: &Logbook, store: &Store, tree: &mut Tree) {
    let found: Vec<(String, Vec<ResultValue>)> = tree
        .records
        .iter()
        .filter_map(|rec| Some((rec.id.clone(), table_results(lb, store, rec)?)))
        .collect();
    for (id, values) in found {
        tree.add_results(&id, values);
    }
}

/// `ox logbook verify` on blobs: every blob a record names is in the store and hashes to its
/// name, and every result table is valid. Problems are errors.
pub fn verify(lb: &Logbook, store: &Store, tree: &Tree) -> Vec<Problem> {
    let mut out = Vec::new();
    for rec in &tree.records {
        out.extend(check_entry(lb, store, rec, true, Severity::Error));
    }
    out
}

#[cfg(test)]
mod tests;
