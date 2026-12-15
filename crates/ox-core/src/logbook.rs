//! The Logbook in Ox (proposal 15, OX-158): the logbooks in the vault, and their records in
//! Ox's index. The rules are `ox-logbook`'s. This module finds the logbooks, keeps their
//! tables in `.ox/index.sqlite` current from Ox's file events, and answers the gate's and the
//! queries' [`Records`] from them.
//!
//! The tables are a cache, like the full-text index beside them: they are rebuilt from the
//! files whenever they are missing, damaged or of an older layout, and a rebuild gives the same
//! rows as the updates that led to them.

pub mod agents;
pub mod display;
pub mod guard;
pub mod import;
mod index;
pub mod ops;
#[cfg(test)]
mod tests;
pub mod timestamps;

pub use index::{Indexed, LbIndex, Listed, View};

use crate::vault::{Error, Result, Vault};
use ox_logbook::Logbook;
use ox_logbook::blobs::{self, Store};
use ox_logbook::record::{self, Parsed};
use ox_logbook::tree::{Records, ResultValue, Row};
use parking_lot::{Mutex, RwLock};
use rayon::prelude::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// A logbook in the vault.
#[derive(Clone, Debug)]
pub struct Book {
    /// Its folder, relative to the vault: "" for the vault's own root.
    pub dir: String,
    pub lb: Arc<Logbook>,
}

impl Book {
    /// A vault path as the logbook names it, relative to its folder, when the path is under
    /// it. (A nested logbook's files are under both: [`Vault::logbook_of`] picks the nearer.)
    pub fn rel<'a>(&self, path: &'a str) -> Option<&'a str> {
        if self.dir.is_empty() {
            return Some(path);
        }
        path.strip_prefix(self.dir.as_str())?.strip_prefix('/')
    }

    /// A path relative to the logbook as a vault path.
    pub fn vault_path(&self, rel: &str) -> String {
        if self.dir.is_empty() {
            rel.to_string()
        } else {
            format!("{}/{rel}", self.dir)
        }
    }
}

/// The logbook that owns `path`: the nearest whose folder holds it, as a file belongs to the
/// nearest Git repository.
fn owner<'a>(books: &'a [Book], path: &str) -> Option<&'a Book> {
    books
        .iter()
        .filter(|b| b.rel(path).is_some())
        .max_by_key(|b| b.dir.len())
}

/// The one place of the record with `id`, from the tables' (logbook, vault path) for it.
fn place(books: &[Book], found: Vec<(String, String)>, id: &str) -> Result<(Book, String)> {
    let mut places = found.into_iter().filter_map(|(dir, path)| {
        books
            .iter()
            .find(|b| b.dir == dir)
            .map(|b| (b.clone(), path))
    });
    match (places.next(), places.next()) {
        (Some(one), None) => Ok(one),
        (Some((_, a)), Some((_, b))) => Err(Error::Invalid(format!(
            "{id} is the ID of more than one record ({a}, {b}): fix the copy first"
        ))),
        (None, _) => Err(Error::NotFound(format!("no record has the ID {id}"))),
    }
}

/// What the Logbook's questions (the log, lineage, matrix, description and verification) need:
/// the logbooks, the place of a record by ID, and a logbook's records. An open vault answers
/// them, and so do the tables alone ([`Tables`]), opened without the vault.
pub trait Reader {
    fn root(&self) -> &Path;
    fn books(&self) -> Arc<Vec<Book>>;
    fn find(&self, id: &str) -> Result<(Book, String)>;
    fn records<R>(&self, book: &Book, f: impl FnOnce(&dyn Records) -> R) -> Result<R>;
}

impl Reader for Vault {
    fn root(&self) -> &Path {
        Vault::root(self)
    }

    fn books(&self) -> Arc<Vec<Book>> {
        self.logbooks()
    }

    fn find(&self, id: &str) -> Result<(Book, String)> {
        self.logbook_find(id)
    }

    fn records<R>(&self, book: &Book, f: impl FnOnce(&dyn Records) -> R) -> Result<R> {
        self.with_records(book, f)
    }
}

/// The logbooks' tables, opened without opening the vault: `ox logbook`'s questions when no
/// Ox is running (OX-158). The logbooks are found and their files listed and hashed as the
/// vault's scan does, and only the files changed since the tables last saw them are read, so a
/// question does not parse every note. Links are not resolved: no question asks.
pub struct Tables {
    root: PathBuf,
    books: Arc<Vec<Book>>,
    idx: LbIndex,
}

impl Tables {
    pub fn open(root: &Path) -> Result<Tables> {
        let root = std::fs::canonicalize(root)
            .map_err(|e| Error::Invalid(format!("{}: {e}", root.display())))?;
        let started = Instant::now();
        let (folders, files) = crate::vault::listing_unopened(&root);
        let mut books: Vec<Book> = std::iter::once(String::new())
            .chain(folders)
            .filter(|d| Logbook::is_root(&root.join(d)))
            .filter_map(|dir| match Logbook::open(&root.join(&dir)) {
                Ok(lb) => Some(Book {
                    dir,
                    lb: Arc::new(lb),
                }),
                Err(e) => {
                    eprintln!("ox: logbook: {e}");
                    None
                }
            })
            .collect();
        books.sort_by(|a, b| a.dir.cmp(&b.dir));
        let listed: Vec<Listed> = files
            .par_iter()
            .filter(|(rel, _)| rel.ends_with(".md"))
            .filter_map(|(rel, abs)| {
                let b = owner(&books, rel)?;
                if !record::is_record_path(b.rel(rel)?) {
                    return None;
                }
                let bytes = std::fs::read(abs).ok()?;
                Some(Listed {
                    path: rel.clone(),
                    logbook: b.dir.clone(),
                    hash: crate::index::hash_bytes(&bytes),
                })
            })
            .collect();
        let read = |path: &str| {
            let b = owner(&books, path)?;
            let rel = b.rel(path)?;
            let text = std::fs::read_to_string(root.join(path)).ok()?;
            Some(read_file(b, &Store::of(&b.lb), rel, &text))
        };
        let has_blob = |addr: &str, dir: &str| {
            books
                .iter()
                .find(|b| b.dir == dir)
                .is_some_and(|b| Store::of(&b.lb).has(addr))
        };
        let sync = |idx: rusqlite::Result<LbIndex>| -> rusqlite::Result<(LbIndex, usize)> {
            let mut idx = idx?;
            let n = idx.sync(&listed, read, has_blob)?;
            Ok((idx, n))
        };
        let path = root.join(".ox/index.sqlite");
        std::fs::create_dir_all(root.join(".ox"))?;
        let (idx, n) = sync(LbIndex::open(&path))
            .or_else(|_| sync(LbIndex::open_fresh(&path)))
            .or_else(|_| sync(LbIndex::in_memory()))
            .map_err(|e| Error::Invalid(format!("the Logbook's index is unavailable: {e}")))?;
        if n > 0 {
            eprintln!(
                "ox: the Logbook's tables: {n} files read in {} ms",
                started.elapsed().as_millis()
            );
        }
        Ok(Tables {
            root,
            books: Arc::new(books),
            idx,
        })
    }
}

impl Reader for Tables {
    fn root(&self) -> &Path {
        &self.root
    }

    fn books(&self) -> Arc<Vec<Book>> {
        self.books.clone()
    }

    fn find(&self, id: &str) -> Result<(Book, String)> {
        let found = self
            .idx
            .locate(id)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        place(&self.books, found, id)
    }

    fn records<R>(&self, book: &Book, f: impl FnOnce(&dyn Records) -> R) -> Result<R> {
        Ok(f(&self.idx.view(book, None)))
    }
}

/// What a file adds to the tables: its record's row and results, if it is a record.
pub fn read_file(book: &Book, store: &Store, rel: &str, text: &str) -> Indexed {
    let Parsed::Record(rec) = record::parse(rel, text) else {
        return Indexed::default();
    };
    let mut results = ResultValue::inline(&rec);
    let table = blobs::table_blob(&rec).map(str::to_string);
    let mut table_read = false;
    if let Some(rows) = blobs::table_results(&book.lb, store, &rec) {
        results.extend(rows);
        table_read = true;
    }
    Indexed {
        row: Some(Row::from_record(&rec)),
        results,
        table,
        table_read,
    }
}

/// The Logbook's part of a vault.
#[derive(Default)]
pub struct State {
    /// The logbooks found, by folder.
    books: RwLock<Arc<Vec<Book>>>,
    /// The folders looked in, so a change to the tree looks only in new ones.
    looked_in: Mutex<HashSet<String>>,
    index: Mutex<Slot>,
    /// Files in a logbook changed since the tables last saw them (vault paths).
    dirty: Mutex<HashSet<String>>,
    /// The tables must be brought up to date with every file before they answer again: the
    /// index file was deleted, or the logbooks changed.
    stale: AtomicBool,
}

#[derive(Default)]
struct Slot {
    index: Option<LbIndex>,
    error: Option<String>,
}

impl State {
    /// The tables need a full sync before their next answer (the index file was deleted, say).
    pub(crate) fn mark_stale(&self) {
        self.stale.store(true, Ordering::SeqCst);
    }
}

/// Whether a hidden path changes what a logbook is: its config or its kinds.
fn is_logbook_setting(rel: &str) -> bool {
    let at = |p: &str| rel == p || rel.ends_with(&format!("/{p}"));
    at(ox_logbook::config::FILE)
        || rel.starts_with(&format!("{}/", ox_logbook::kinds::SCHEMAS))
        || rel.contains(&format!("/{}/", ox_logbook::kinds::SCHEMAS))
}

/// The blob a hidden path stores, if it looks like one: `…/sha256/aa/bb/<hex>`.
fn blob_address(rel: &str) -> Option<String> {
    let name = rel.rsplit('/').next()?;
    (name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit()) && rel.contains("/sha256/"))
        .then(|| format!("sha256:{}", name.to_ascii_lowercase()))
}

/// `[links]` in a vault with logbooks: a record's `id` is its link key unless the vault names
/// another key, and the Logbook's references (`record::REF_KEYS`) are typed links, beside the
/// keys the vault names. A link by ID to a record then never breaks, whatever its file is
/// called, and an entity's backlinks show its entries by key.
pub(crate) fn links_with_logbooks(
    cfg: &crate::config::LinksConfig,
    logbooks: bool,
) -> crate::config::LinksConfig {
    let mut links = cfg.clone();
    if logbooks {
        if links.id_key.is_empty() {
            links.id_key = "id".into();
        }
        for k in record::REF_KEYS {
            if !links.property_keys.iter().any(|p| p == k) {
                links.property_keys.push((*k).to_string());
            }
        }
    }
    links
}

impl Vault {
    /// The logbooks in the vault: the vault's own folder and every indexed folder that holds
    /// `.logbook/config.toml`. Found when the vault opens, and again when a logbook's config
    /// or kinds change.
    pub fn logbooks(&self) -> Arc<Vec<Book>> {
        self.logbook.books.read().clone()
    }

    /// The logbook a vault path belongs to, if any.
    pub fn logbook_of(&self, path: &str) -> Option<Book> {
        owner(&self.logbook.books.read(), path).cloned()
    }

    /// Look for logbooks: in every folder, each read anew, when `all` (the vault opened, or a
    /// logbook's config or kinds changed); otherwise only in folders that are new since the
    /// last look, keeping the logbooks still there (the tree changed). When the logbooks
    /// change, the tables are synced with every file before their next answer.
    pub(crate) fn find_logbooks(&self, all: bool) {
        let folders: HashSet<String> = std::iter::once(String::new())
            .chain(self.index().folders.iter().cloned())
            .collect();
        let old = self.logbooks();
        let new_dirs: Vec<String> = {
            let mut looked = self.logbook.looked_in.lock();
            let dirs = folders
                .iter()
                .filter(|d| all || !looked.contains(*d))
                .cloned()
                .collect();
            *looked = folders.clone();
            dirs
        };
        let open = |dir: String| match Logbook::open(&self.root().join(&dir)) {
            Ok(lb) => Some(Book {
                dir,
                lb: Arc::new(lb),
            }),
            Err(e) => {
                eprintln!("ox: logbook: {e}");
                None
            }
        };
        let mut found: Vec<Book> = new_dirs
            .into_iter()
            .filter(|d| Logbook::is_root(&self.root().join(d)))
            .filter_map(open)
            .collect();
        if !all {
            found.extend(
                old.iter()
                    .filter(|b| folders.contains(&b.dir) && Logbook::is_root(&b.lb.root))
                    .cloned(),
            );
        }
        found.sort_by(|a, b| a.dir.cmp(&b.dir));
        found.dedup_by(|a, b| a.dir == b.dir);
        {
            let mut books = self.logbook.books.write();
            let before: Vec<&str> = books.iter().map(|b| b.dir.as_str()).collect();
            let after: Vec<&str> = found.iter().map(|b| b.dir.as_str()).collect();
            if before != after {
                self.logbook.mark_stale();
            }
            *books = Arc::new(found);
        }
        self.apply_links();
    }

    /// Every Markdown file in a logbook, with its logbook's folder and Ox's hash of it.
    fn logbook_files(&self, books: &[Book]) -> Vec<Listed> {
        let idx = self.index();
        idx.files
            .values()
            .filter(|e| e.path.ends_with(".md"))
            .filter_map(|e| {
                let b = owner(books, &e.path)?;
                let rel = b.rel(&e.path)?;
                record::is_record_path(rel).then(|| Listed {
                    path: e.path.clone(),
                    logbook: b.dir.clone(),
                    hash: e.hash.clone().unwrap_or_default(),
                })
            })
            .collect()
    }

    /// Read one file for the tables, if it can be a record in a logbook: its logbook's folder
    /// and what it adds.
    fn read_for_index(&self, books: &[Book], path: &str) -> Option<(String, Indexed)> {
        let b = owner(books, path)?;
        let rel = b.rel(path).filter(|r| record::is_record_path(r))?;
        let text = std::fs::read_to_string(self.root().join(path)).ok()?;
        Some((b.dir.clone(), read_file(b, &Store::of(&b.lb), rel, &text)))
    }

    /// Open the tables (made anew when `fresh`) and sync them with every file.
    fn build_logbook_index(&self, slot: &mut Slot, books: &[Book], fresh: bool) {
        let started = Instant::now();
        let files = self.logbook_files(books);
        let read = |path: &str| self.read_for_index(books, path).map(|(_, i)| i);
        let has_blob = |addr: &str, dir: &str| {
            books
                .iter()
                .find(|b| b.dir == dir)
                .is_some_and(|b| Store::of(&b.lb).has(addr))
        };
        let path = self.search_index_path();
        let attempt = |idx: rusqlite::Result<LbIndex>| -> rusqlite::Result<(LbIndex, usize)> {
            let mut idx = idx?;
            let n = idx.sync(&files, read, has_blob)?;
            Ok((idx, n))
        };
        let first = if fresh {
            LbIndex::open_fresh(&path)
        } else {
            LbIndex::open(&path)
        };
        // The tables are a cache: made anew when damaged, and kept in memory when the file
        // can't hold them.
        let result = attempt(first)
            .or_else(|e| {
                eprintln!("ox: rebuilding the Logbook's tables ({e})");
                attempt(LbIndex::open_fresh(&path))
            })
            .or_else(|e| {
                eprintln!("ox: the Logbook's tables are kept in memory ({e})");
                attempt(LbIndex::in_memory())
            });
        match result {
            Ok((idx, n)) => {
                if n > 0 {
                    eprintln!(
                        "ox: the Logbook's tables: {n} files read in {} ms",
                        started.elapsed().as_millis()
                    );
                }
                slot.index = Some(idx);
                slot.error = None;
            }
            Err(e) => {
                slot.index = None;
                slot.error = Some(format!("the Logbook's index is unavailable: {e}"));
            }
        }
    }

    /// Open the tables, or build them, and bring them up to date. Called with the slot locked.
    fn ensure_logbook_index(&self, slot: &mut Slot) {
        let books = self.logbooks();
        if self.logbook.stale.swap(false, Ordering::SeqCst) || slot.index.is_none() {
            // Every file is compared with the tables, so changes noted before are in.
            self.logbook.dirty.lock().clear();
            self.build_logbook_index(slot, &books, false);
        }
        self.apply_logbook_changes(slot, &books);
    }

    /// Apply the files changed since the tables last saw them.
    fn apply_logbook_changes(&self, slot: &mut Slot, books: &[Book]) {
        let Some(idx) = slot.index.as_mut() else {
            return;
        };
        let dirty: Vec<String> = self.logbook.dirty.lock().drain().collect();
        for path in dirty {
            let hash = self.index().get(&path).and_then(|e| e.hash.clone());
            let read = hash.and_then(|h| Some((h, self.read_for_index(books, &path)?)));
            let r = match read {
                Some((h, (dir, indexed))) => idx.update(&path, &dir, &h, &indexed),
                None => idx.remove(&path),
            };
            if let Err(e) = r {
                eprintln!("ox: the Logbook's tables: {path}: {e}");
            }
        }
    }

    /// Note changed files for the tables, and apply them unless the tables are busy (they are
    /// applied before the next answer then). Called from `emit`.
    pub(crate) fn logbook_files_changed<'a>(&self, paths: impl IntoIterator<Item = &'a str>) {
        let books = self.logbooks();
        if books.is_empty() {
            return;
        }
        let mut any = false;
        {
            let mut dirty = self.logbook.dirty.lock();
            for p in paths {
                if owner(&books, p).is_some() {
                    dirty.insert(p.to_string());
                    any = true;
                }
            }
        }
        if !any {
            return;
        }
        if let Some(mut slot) = self.logbook.index.try_lock()
            && slot.index.is_some()
        {
            self.ensure_logbook_index(&mut slot);
        }
    }

    /// A hidden file in a logbook changed: its config or kinds (look for logbooks again), or a
    /// blob arrived (read the result tables that name it). Called from `handle_fs_events`.
    pub(crate) fn logbook_hidden_changed(&self, rel: &str) {
        if is_logbook_setting(rel) {
            self.find_logbooks(true);
            // A kind's change may change how a table reads.
            self.logbook.mark_stale();
            return;
        }
        let Some(addr) = blob_address(rel) else {
            return;
        };
        let books = self.logbooks();
        if owner(&books, rel).is_none() {
            return;
        }
        let mut slot = self.logbook.index.lock();
        let Some(idx) = slot.index.as_ref() else {
            return;
        };
        let naming = idx.naming_blob(&addr).unwrap_or_default();
        self.logbook.dirty.lock().extend(naming);
        self.ensure_logbook_index(&mut slot);
    }

    /// Build or refresh the tables now. Returns the number of records.
    pub fn ensure_logbook_tables(&self) -> Result<usize> {
        if self.logbooks().is_empty() {
            return Ok(0);
        }
        let mut slot = self.logbook.index.lock();
        self.ensure_logbook_index(&mut slot);
        match (&slot.index, &slot.error) {
            (Some(idx), _) => Ok(idx.count()),
            (None, Some(e)) => Err(Error::Invalid(e.clone())),
            (None, None) => Ok(0),
        }
    }

    /// Make the tables anew from the files. Returns the number of records.
    pub fn rebuild_logbook_tables(&self) -> Result<usize> {
        let books = self.logbooks();
        if books.is_empty() {
            return Ok(0);
        }
        let mut slot = self.logbook.index.lock();
        slot.index = None;
        self.logbook.stale.store(false, Ordering::SeqCst);
        self.logbook.dirty.lock().clear();
        self.build_logbook_index(&mut slot, &books, true);
        match (&slot.index, &slot.error) {
            (Some(idx), _) => Ok(idx.count()),
            (None, e) => Err(Error::Invalid(e.clone().unwrap_or_default())),
        }
    }

    /// Answer the gate's and the queries' questions about a logbook's records from the
    /// tables, brought up to date first.
    pub fn with_records<R>(&self, book: &Book, f: impl FnOnce(&dyn Records) -> R) -> Result<R> {
        let mut slot = self.logbook.index.lock();
        self.ensure_logbook_index(&mut slot);
        let Some(idx) = slot.index.as_ref() else {
            return Err(Error::Invalid(
                slot.error
                    .clone()
                    .unwrap_or_else(|| "the Logbook's index is unavailable".into()),
            ));
        };
        let index = self.index();
        let view = idx.view(book, Some(&index));
        Ok(f(&view))
    }

    /// A logbook's sealed entries, (ID, vault path), by path.
    pub fn logbook_sealed(&self, book: &Book) -> Result<Vec<(String, String)>> {
        let mut slot = self.logbook.index.lock();
        self.ensure_logbook_index(&mut slot);
        match &slot.index {
            Some(idx) => idx
                .sealed(&book.dir)
                .map_err(|e| Error::Invalid(e.to_string())),
            None => Err(Error::Invalid(slot.error.clone().unwrap_or_default())),
        }
    }

    /// The logbook and vault path of the record with `id`, in any logbook.
    pub fn logbook_find(&self, id: &str) -> Result<(Book, String)> {
        let found = {
            let mut slot = self.logbook.index.lock();
            self.ensure_logbook_index(&mut slot);
            match &slot.index {
                Some(idx) => idx.locate(id).map_err(|e| Error::Invalid(e.to_string()))?,
                None => return Err(Error::Invalid(slot.error.clone().unwrap_or_default())),
            }
        };
        place(&self.logbooks(), found, id)
    }

    /// The tables' rows, sorted, as text: for tests of rebuild determinism and for diagnosis.
    pub fn logbook_dump(&self) -> Result<Vec<String>> {
        let mut slot = self.logbook.index.lock();
        self.ensure_logbook_index(&mut slot);
        slot.index
            .as_ref()
            .map(|i| i.dump())
            .transpose()
            .map_err(|e| Error::Invalid(e.to_string()))
            .map(Option::unwrap_or_default)
    }
}
