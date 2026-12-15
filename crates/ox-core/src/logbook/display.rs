//! What the editor's Logbook plugin shows (OX-161): a record's bar (its kind, ID, label and
//! status, and the entry that supersedes it), and the log of a note outside any logbook: the
//! notes that link to it from their frontmatter, newest first by their date.

use crate::vault::{Result, Vault};
use ox_logbook::config::Depth;
use ox_logbook::gate;
use ox_logbook::kinds::RecordType;
use ox_logbook::record::{self, Parsed};
use ox_logbook::rules::Severity;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashSet, VecDeque};

/// A record, as named in a bar or a link.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Named {
    pub id: String,
    pub path: String,
}

/// What a record's bar shows.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RecordBar {
    pub id: String,
    /// As written: `vhh@1`.
    pub kind: String,
    /// The kind's title: `VHH`.
    pub title: String,
    /// `entity` or `entry`.
    #[serde(rename = "type")]
    pub record_type: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// An entry's: `draft`, `sealed`, or `superseded` when a sealed entry supersedes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<Named>,
    /// The entry this one corrects.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<String>,
    /// The logbook's folder.
    pub logbook: String,
    pub errors: usize,
    pub warnings: usize,
    /// An entry's files in the blob store: its result table, then its attachments.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blobs: Vec<BlobRef>,
    /// An entity's identity, without its hash: where a derived entity's starts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity: Option<Value>,
    /// A sealed entry's timestamp token (OX-164): when, or that it waits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamp: Option<super::timestamps::Stamp>,
}

/// A blob a record names, with what it calls it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct BlobRef {
    pub address: String,
    pub name: String,
}

/// A note in the log of a note outside any logbook.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct NoteLogItem {
    pub path: String,
    /// Its `date`, else a daily note's day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// The frontmatter key it links by.
    pub key: String,
    /// The note it links to: the one asked about, or one further down.
    pub via: String,
    /// Steps from the note asked about: 0 when it links to it directly.
    pub generation: u32,
}

/// A blob, as a link to it shows it: whether the store has it, and its text when it is text.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct BlobShown {
    pub address: String,
    pub exists: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// What the linking record calls it: an attachment's name, or `results table`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its text, when it is UTF-8 and at most [`BLOB_TEXT_MAX`] bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// The most of a blob's text a link shows.
pub const BLOB_TEXT_MAX: u64 = 512 * 1024;

impl Vault {
    /// The blob `address` (`sha256:…`) as linked from the note `from`, in its logbook's store.
    pub fn logbook_blob(&self, address: &str, from: &str) -> Result<BlobShown> {
        if !ox_logbook::hash::is_sha256(address) {
            return Err(crate::vault::Error::Invalid(format!(
                "`{address}` is not a blob's name (sha256: and 64 hex digits)"
            )));
        }
        // The note's logbook; from a note outside any, whichever logbook has the blob.
        let books = match self.logbook_of(from) {
            Some(b) => vec![b],
            None => self.logbooks().to_vec(),
        };
        let Some(first) = books.first() else {
            return Err(crate::vault::Error::Invalid(
                "the vault has no logbook: `ox logbook init` makes one".into(),
            ));
        };
        let found = books.iter().find_map(|b| {
            let path = ox_logbook::blobs::Store::of(&b.lb).path(address)?;
            path.is_file().then_some((b, path))
        });
        let book = found.as_ref().map_or(first, |(b, _)| *b);
        // What the note calls it, if it is a record that names it; else a record that does.
        let named_in = |path: &str| {
            let text = std::fs::read_to_string(self.root().join(path)).ok()?;
            if !text.contains(address) {
                return None;
            }
            match record::parse(book.rel(path).unwrap_or(path), &text) {
                Parsed::Record(r) => blob_name(&r.fm, address),
                _ => None,
            }
        };
        let name = named_in(from).or_else(|| {
            walkdir::WalkDir::new(self.root().join(&book.dir))
                .into_iter()
                .filter_entry(|e| {
                    e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.')
                })
                .filter_map(|e| e.ok())
                .filter(|e| {
                    e.file_type().is_file() && e.path().extension().is_some_and(|x| x == "md")
                })
                .find_map(|e| {
                    let rel = e
                        .path()
                        .strip_prefix(self.root())
                        .ok()?
                        .to_string_lossy()
                        .replace('\\', "/");
                    named_in(&rel)
                })
        });
        let path = found.map(|(_, p)| p);
        let size = path
            .as_ref()
            .and_then(|p| p.metadata().ok())
            .map(|m| m.len());
        let text = match (&path, size) {
            (Some(p), Some(n)) if n <= BLOB_TEXT_MAX => std::fs::read(p)
                .ok()
                .and_then(|b| String::from_utf8(b).ok()),
            _ => None,
        };
        Ok(BlobShown {
            address: address.to_string(),
            exists: path.is_some(),
            size,
            name,
            text,
        })
    }

    /// The bar of the record at `path`; none for a note that is not a record in a logbook.
    pub fn logbook_bar(&self, path: &str) -> Result<Option<RecordBar>> {
        let Some(book) = self.logbook_of(path) else {
            return Ok(None);
        };
        let rel = book.rel(path).unwrap_or(path).to_string();
        let Ok(text) = std::fs::read_to_string(self.root().join(path)) else {
            return Ok(None);
        };
        let Parsed::Record(rec) = record::parse(&rel, &text) else {
            return Ok(None);
        };
        let rec = *rec;
        let kind = book.lb.kinds.resolve(&rec.kind).ok();
        let record_type = kind.map_or(RecordType::Entity, |k| k.record_type);
        let (problems, successor) = self.with_records(&book, |recs| {
            let problems = gate::check_record(&book.lb, recs, &rec);
            let successor = recs
                .referring(&rec.id, "supersedes")
                .into_iter()
                .find(|r| r.status.as_deref() == Some("sealed"));
            (problems, successor)
        })?;
        let mut status = match record_type {
            RecordType::Entry => rec.status().map(str::to_string),
            RecordType::Entity => None,
        };
        if successor.is_some() {
            status = Some("superseded".into());
        }
        let stamp = (record_type == RecordType::Entry && rec.is_sealed())
            .then(|| self.logbook_stamp(&book, &rec.id))
            .flatten();
        let supersedes = match rec.fm.get("supersedes") {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Object(o)) => o.get("ref").and_then(Value::as_str).map(str::to_string),
            _ => None,
        };
        Ok(Some(RecordBar {
            title: kind
                .and_then(|k| k.title.clone())
                .unwrap_or_else(|| rec.kind.clone()),
            record_type: record_type.as_str(),
            label: rec.label().map(str::to_string),
            status,
            superseded_by: successor.map(|r| Named {
                path: book.vault_path(&r.path),
                id: r.id,
            }),
            supersedes,
            logbook: book.dir.clone(),
            errors: problems.iter().filter(|p| p.is_error()).count(),
            warnings: problems
                .iter()
                .filter(|p| p.severity == Severity::Warning)
                .count(),
            blobs: blobs_of(&rec.fm),
            identity: (record_type == RecordType::Entity)
                .then(|| rec.fm.get("identity").cloned())
                .flatten()
                .map(|mut v| {
                    if let Some(m) = v.as_object_mut() {
                        m.remove("identity_hash");
                    }
                    v
                }),
            id: rec.id.clone(),
            kind: rec.kind.clone(),
            stamp,
        }))
    }

    /// The log of a note outside any logbook (OX-155): the notes that link to it from their
    /// frontmatter (`project: "[[Alpha]]"`), and, `depth` steps further, the notes that link to
    /// those; newest first by date, then undated ones by path. A project's meetings, or a
    /// device's repairs, read in order.
    pub fn note_log(&self, path: &str, depth: Depth) -> Vec<NoteLogItem> {
        let graph = self.link_graph();
        let max = match depth {
            Depth::All => u32::MAX,
            Depth::N(n) => n,
        };
        let mut seen: HashSet<String> = HashSet::from([path.to_string()]);
        let mut queue = VecDeque::from([(path.to_string(), 0u32)]);
        let mut out = Vec::new();
        while let Some((target, generation)) = queue.pop_front() {
            for hop in graph.inc.get(&target).into_iter().flatten() {
                let Some(key) = &hop.key else { continue };
                if !seen.insert(hop.path.clone()) {
                    continue;
                }
                out.push(NoteLogItem {
                    path: hop.path.clone(),
                    date: self.date_text(&hop.path),
                    key: key.clone(),
                    via: target.clone(),
                    generation,
                });
                if generation < max {
                    queue.push_back((hop.path.clone(), generation + 1));
                }
            }
        }
        out.sort_by(|a, b| match (&a.date, &b.date) {
            (Some(x), Some(y)) => y.cmp(x).then_with(|| a.path.cmp(&b.path)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.path.cmp(&b.path),
        });
        out
    }

    /// A note's `date` as written, else a daily note's day.
    fn date_text(&self, path: &str) -> Option<String> {
        let written = {
            let idx = self.index();
            idx.get(path)
                .and_then(|e| e.note.as_ref())
                .and_then(|n| n.frontmatter.as_ref())
                .and_then(|fm| fm.get("date"))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        written.or_else(|| {
            crate::daily::date_of(&self.config().daily, path)
                .map(|d| d.format("%Y-%m-%d").to_string())
        })
    }
}

/// The blobs a record names: its result table, then its attachments.
fn blobs_of(fm: &serde_json::Map<String, Value>) -> Vec<BlobRef> {
    let blob = |v: &Value| v.get("blob").and_then(Value::as_str).map(str::to_string);
    let mut out = Vec::new();
    if let Some(address) = fm.get("results_table").and_then(blob) {
        out.push(BlobRef {
            address,
            name: "results table".into(),
        });
    }
    for a in fm
        .get("attachments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(address) = blob(a) {
            let name = a.get("name").and_then(Value::as_str).unwrap_or(&address);
            out.push(BlobRef {
                name: name.to_string(),
                address,
            });
        }
    }
    out
}

/// What a record calls the blob `address`.
fn blob_name(fm: &serde_json::Map<String, Value>, address: &str) -> Option<String> {
    blobs_of(fm)
        .into_iter()
        .find(|b| b.address == address)
        .map(|b| b.name)
}

#[cfg(test)]
mod tests;
