//! The vault: a folder of notes and the single save path for the editor, the CLI and agents.

use crate::config::{self, Config};
use crate::daily;
use crate::graph::{self, LinkGraph};
use crate::index::{FileEntry, FileKind, Index, hash_bytes, link_name, parent, parse_file};
use crate::links;
use crate::notebook::{CellSpan, Notebook};
use crate::schema::Schemas;
use crate::search::{self, SearchIndex};
use crate::tagreg::TagRegistry;
use crate::template;
use chrono::{Local, NaiveDate};
use parking_lot::{Mutex, RwLock};
use rayon::prelude::*;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Instant, UNIX_EPOCH};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("already exists: {0}")]
    Exists(String),
    #[error("{path} changed on disk since it was opened")]
    Conflict { path: String, disk_hash: String },
    #[error("{0} is not a UTF-8 text file")]
    NotText(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// Something to ask the user first (the code says what: `sidecar_exists`,
    /// `sidecar_changed`, `no_kernel`, `kernel_missing`).
    #[error("{1}")]
    Ask(&'static str, String),
    /// A guard refused a write, rename, move or trash (guard.rs); `sealed` for the rules on
    /// sealed notes.
    #[error("{}", .0.message)]
    Refused(crate::guard::Refusal),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::Invalid(_) => "invalid",
            Error::NotFound(_) => "not_found",
            Error::Exists(_) => "exists",
            Error::Conflict { .. } => "conflict",
            Error::NotText(_) => "not_text",
            Error::Io(_) => "io",
            Error::Ask(code, _) => code,
            Error::Refused(r) => r.code,
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Created,
    Modified,
    Removed,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// Written through this core (editor, CLI, agent).
    Ox,
    /// Written by something else (Git, Syncthing, another editor).
    External,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    File {
        path: String,
        change: Change,
        hash: Option<String>,
        origin: Origin,
    },
    Renamed {
        moves: Vec<(String, String)>,
    },
    /// Folders appeared or disappeared.
    Tree,
    /// A configuration file changed: "config", "keymap", "vimrc", "tags", "schemas" or
    /// "extensions" (outside plugins); or "flashcards", the progress of cards.
    Config {
        file: &'static str,
    },
    /// The core asks the editor something (the active note, the selection, to open a note);
    /// the editor answers with `ui.reply`.
    UiRequest {
        id: u64,
        method: String,
        params: Value,
    },
    /// Output from a terminal session (base64).
    Term {
        id: u64,
        data: String,
    },
    /// A terminal session ended.
    TermExit {
        id: u64,
        code: Option<u32>,
    },
    /// A change to an agent conversation (`agent/mod.rs`): `data.kind` is item, delta,
    /// thinking or state. `seq` counts up by one per conversation, so a window that missed
    /// one asks for the whole conversation again.
    Agent {
        session: String,
        seq: u64,
        data: Value,
    },
    /// A notebook's kernel: `data.kind` is status (starting, idle, busy, dead, off) or cell
    /// (queued, running, done, error, aborted, with the cell's outputs).
    Kernel {
        path: String,
        data: Value,
    },
    /// The reference library was read again (it changed, or its settings did).
    Library {
        count: usize,
    },
    /// A source's tasks changed (a pull, or an edit), or its queue of edits to send did
    /// (P14).
    Sources {
        source: String,
        pending: usize,
    },
}

#[derive(Default)]
struct LibraryState {
    lib: Option<Arc<crate::library::Library>>,
    source: Option<crate::library::Source>,
    error: Option<String>,
    notes: Vec<String>,
    checked: Option<Instant>,
    loading: bool,
}

#[derive(Serialize, Debug)]
pub struct ReadResult {
    pub path: String,
    /// The text; for a notebook, its text view (notebook.rs).
    pub content: String,
    pub hash: String,
    pub kind: FileKind,
    /// For a notebook: its cell map, with each code cell's outputs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notebook: Option<Value>,
}

/// A note made from a template for an agent, or the questions to answer first.
#[derive(Debug)]
pub enum FromTemplate {
    Created(WriteResult),
    Questions(Vec<template::Question>),
}

/// Where a line reads `expect`: at `line`, or within 50 lines of it.
pub fn find_line(text: &str, line: u32, expect: &str) -> Option<u32> {
    let lines: Vec<&str> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let expect = expect.trim_end_matches(['\r', '\n']);
    let at = line as usize;
    std::iter::once(at)
        .chain((1..=50usize).flat_map(|d| [at.checked_sub(d), Some(at + d)].into_iter().flatten()))
        .find(|&i| lines.get(i) == Some(&expect))
        .map(|i| i as u32)
}

/// Lines of a note to change (`Vault::stage_lines`): `expect` is what they read now, near
/// `line`, and `new` what replaces them.
#[derive(serde::Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct LineEdit {
    pub path: String,
    pub line: u32,
    pub expect: Vec<String>,
    pub new: Vec<String>,
}

/// What an edit does once written: where its lines are, what they read, and what they read
/// before.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LineChange {
    pub path: String,
    pub line: u32,
    pub lines: Vec<String>,
    pub before: Vec<String>,
}

impl LineChange {
    /// The edit that puts these lines back.
    pub fn undo(&self) -> LineEdit {
        LineEdit {
            path: self.path.clone(),
            line: self.line,
            expect: self.lines.clone(),
            new: self.before.clone(),
        }
    }
}

/// Edits checked and worked out, ready to write.
pub struct StagedLines {
    pub files: Vec<StagedFile>,
    /// One for each edit, in the order given.
    pub changes: Vec<LineChange>,
}

pub struct StagedFile {
    pub path: String,
    pub hash: String,
    pub before: String,
    pub after: String,
}

#[derive(Serialize, Debug)]
pub struct WriteResult {
    pub path: String,
    pub hash: String,
    /// False when the file already had exactly this content.
    pub written: bool,
    pub created: bool,
    /// For a notebook: the cell map as saved (`notebook::saved_payload`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notebook: Option<Value>,
    /// The text written, when a guard gave other text than was sent (a formatter's).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

/// Where `Vault::attach` saved a file, and the link to it from the note.
#[derive(Serialize, Debug)]
pub struct AttachResult {
    pub path: String,
    /// The shortest wikilink target that reaches the file from the note.
    pub link: String,
}

/// What `Vault::attach_copies` saved, and the names of the copied files it left out.
#[derive(Serialize, Debug)]
pub struct AttachedCopies {
    pub saved: Vec<AttachResult>,
    pub skipped: Vec<String>,
}

/// The folder a file pasted into `note` goes to, by Obsidian's `attachmentFolderPath`: "/" is
/// the vault's root, "./" the note's folder, "./sub" a folder inside it, anything else a folder
/// from the root.
pub fn attachment_dir(setting: &str, note: &str) -> String {
    let s = setting.trim();
    let beside = if s == "." {
        Some("")
    } else {
        s.strip_prefix("./")
    };
    match beside {
        Some(sub) => {
            crate::index::join_normalize(parent(note), sub.trim_matches('/')).unwrap_or_default()
        }
        None => s.trim_matches('/').to_string(),
    }
}

#[derive(Serialize, Debug, Default)]
pub struct RenameResult {
    pub moves: Vec<(String, String)>,
    /// Notes whose links were rewritten (new paths).
    pub updated: Vec<String>,
    /// Notes that changed on disk mid-rename and were left alone.
    pub skipped: Vec<String>,
}

type Listener = Box<dyn Fn(&Event) + Send + Sync>;

pub struct Vault {
    root: PathBuf,
    index: RwLock<Index>,
    config: RwLock<Config>,
    config_warnings: RwLock<Vec<String>>,
    listeners: RwLock<Vec<Listener>>,
    /// Serialises writes, renames and watcher updates.
    op_lock: Mutex<()>,
    pub scan_ms: u64,
    /// Where this device keeps its own settings, out of the vault: a device folder (the Android
    /// app's private storage) for its `[editor]` and `[appearance]` settings and its window
    /// layout, and the settings of programs on it (`config::DEVICE_KEYS`).
    local: RwLock<config::Local>,
    /// Syncthing's conflict copies in the vault (`syncthing::is_conflict`), indexed or not.
    conflicts: Mutex<BTreeSet<String>>,
    /// Conflict copies are left out of the index (the Syncthing plugin is on and lists them).
    hide_conflicts: std::sync::atomic::AtomicBool,
    /// The Syncthing plugin's connection and its scans after saves.
    pub syncthing: crate::syncthing::State,
    /// The Git plugin: one operation at a time, and what the last one did.
    pub git: crate::git::State,
    /// When `rescan` last saw each of Ox's settings files (None: not there).
    settings_mtimes: Mutex<HashMap<String, Option<i64>>>,
    search: Mutex<SearchState>,
    /// Notes changed since the full-text index last saw them.
    search_dirty: Mutex<HashSet<String>>,
    search_started: std::sync::atomic::AtomicBool,
    graph: Mutex<Option<(u64, Arc<LinkGraph>)>>,
    /// The task dependency graph, for an index version and the task settings it was built with.
    task_graph: Mutex<Option<(u64, u64, Arc<crate::taskgraph::TaskGraph>)>>,
    schemas: RwLock<Arc<Schemas>>,
    tags: RwLock<Option<Arc<TagRegistry>>>,
    /// Requests to the editor waiting for `ui.reply`.
    ui_pending: Mutex<HashMap<u64, std::sync::mpsc::Sender<std::result::Result<Value, String>>>>,
    ui_next: std::sync::atomic::AtomicU64,
    pub terminals: crate::term::Terminals,
    /// Agent conversations and the harnesses running for them.
    pub agents: crate::agent::Agents,
    /// Notebooks' kernels.
    pub kernels: crate::kernel::Kernels,
    /// This Ox's MCP endpoint, once the host has started it.
    mcp_url: RwLock<Option<String>>,
    /// Editor windows connected (they answer `ui_request`).
    ui_windows: std::sync::atomic::AtomicIsize,
    /// This vault, for work that outlives a call (the agent's threads).
    me: std::sync::Weak<Vault>,
    /// The reference library for citations.
    library: Mutex<LibraryState>,
    /// The citation style, with the settings it was loaded for.
    cite_style: Mutex<Option<(String, String, Arc<crate::library::CiteStyle>)>>,
    /// What core modules check writes, renames and trashing with (guard.rs).
    guards: RwLock<Vec<Arc<dyn crate::guard::Guard>>>,
    /// The logbooks in the vault and their tables in the index (logbook.rs).
    pub(crate) logbook: crate::logbook::State,
    /// The roster and the team's settings, made again after the settings change (team.rs).
    team: Mutex<Option<Arc<crate::team::Team>>>,
    /// What serves tasks from outside the vault (sources/).
    sources: RwLock<Vec<Arc<dyn crate::sources::Source>>>,
    /// The GitHub plugin's queue, conflicts and what it learnt of projects (github/).
    pub(crate) github: crate::github::State,
    /// Calendars from elsewhere (P25): this device's copies, and when each was fetched.
    pub calendars: crate::calendars::State,
    /// Outside plugins (P22).
    pub extensions: crate::extensions::State,
    /// The vault's flashcards and their schedule (P24).
    pub flashcards: crate::flashcards::State,
}

#[derive(Default)]
struct SearchState {
    index: Option<SearchIndex>,
    ready: bool,
    error: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct SearchResult {
    pub hits: Vec<search::Hit>,
    pub total: usize,
    /// Whether the full-text index answered (otherwise the files were scanned).
    pub indexed: bool,
}

pub fn is_hidden(rel: &str) -> bool {
    rel.split('/').any(|s| s.starts_with('.'))
}

/// A note named in the settings, with `.md` added when it has no extension.
fn config_note_path(s: &str) -> String {
    let s = s.trim().trim_start_matches('/');
    if s.to_ascii_lowercase().ends_with(".md") {
        s.to_string()
    } else {
        format!("{s}.md")
    }
}

/// A file's name as a sidecar records its note: the base name, extension included.
fn link_name_md(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Settings files a rescan looks at (they are hidden from the index).
const RESCANNED_SETTINGS: &[&str] = &[
    ".ox/config.toml",
    ".ox/keymap.toml",
    ".ox/vimrc",
    ".ox/tags.yaml",
    ".obsidian/daily-notes.json",
    ".obsidian/templates.json",
    ".obsidian/hotkeys.json",
    ".obsidian.vimrc",
];

fn mtime_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn load_entry(rel: &str, abs: &Path) -> Option<FileEntry> {
    let meta = fs::metadata(abs).ok()?;
    if FileKind::from_path(rel).is_note() {
        let bytes = fs::read(abs).ok()?;
        let hash = hash_bytes(&bytes);
        let text = String::from_utf8_lossy(&bytes);
        Some(FileEntry::new(
            rel.to_string(),
            meta.len(),
            mtime_ms(&meta),
            Some(hash),
            parse_file(rel, &text),
        ))
    } else {
        Some(FileEntry::new(
            rel.to_string(),
            meta.len(),
            mtime_ms(&meta),
            None,
            None,
        ))
    }
}

fn rel_of(root: &Path, abs: &Path) -> Option<String> {
    let rel = abs.strip_prefix(root).ok()?;
    let s = rel.to_str()?;
    if s.is_empty() {
        return None;
    }
    Some(if std::path::MAIN_SEPARATOR == '/' {
        s.to_string()
    } else {
        s.replace(std::path::MAIN_SEPARATOR, "/")
    })
}

/// The vault's folders and the files Ox indexes, and Syncthing's conflict copies, which are
/// left out of the files when `hide_conflicts`.
#[allow(clippy::type_complexity)]
pub(crate) fn listing(
    root: &Path,
    hide_conflicts: bool,
) -> (Vec<String>, Vec<(String, PathBuf)>, BTreeSet<String>) {
    let (folders, mut files) = walk(root, root);
    let conflicts: BTreeSet<String> = files
        .iter()
        .filter(|(rel, _)| crate::syncthing::is_conflict(rel))
        .map(|(rel, _)| rel.clone())
        .collect();
    if hide_conflicts {
        files.retain(|(rel, _)| !conflicts.contains(rel));
    }
    (folders, files, conflicts)
}

/// The files `listing` gives, for a vault not opened: its settings say whether conflict copies
/// are left out.
pub(crate) fn listing_unopened(root: &Path) -> (Vec<String>, Vec<(String, PathBuf)>) {
    let local = config::Local {
        device_dir: None,
        computer_dir: own_computer_dir(),
    };
    let (config, _) = config::load(root, &local);
    let (folders, files, _) = listing(root, crate::syncthing::hides_conflicts(&config));
    (folders, files)
}

/// Walk a folder, skipping hidden entries. Returns (folders, files) as vault-relative paths.
fn walk(root: &Path, start: &Path) -> (Vec<String>, Vec<(String, PathBuf)>) {
    let mut folders = Vec::new();
    let mut files = Vec::new();
    let walker = walkdir::WalkDir::new(start)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'));
    for entry in walker.flatten() {
        let Some(rel) = rel_of(root, entry.path()) else {
            continue;
        };
        if is_hidden(&rel) {
            continue;
        }
        if entry.file_type().is_dir() {
            folders.push(rel);
        } else if entry.file_type().is_file() {
            files.push((rel, entry.path().to_path_buf()));
        }
    }
    (folders, files)
}

fn atomic_write(abs: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = abs
        .parent()
        .ok_or_else(|| std::io::Error::other("no parent folder"))?;
    fs::create_dir_all(dir)?;
    let name = abs.file_name().and_then(|n| n.to_str()).unwrap_or("note");
    let tmp = dir.join(format!(".{name}.ox-{}.tmp", std::process::id()));
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Ok(meta) = fs::metadata(abs) {
            let _ = fs::set_permissions(&tmp, meta.permissions());
        }
        fs::rename(&tmp, abs)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// This computer's settings folder. The unit tests have none until they set one: they must not
/// depend on the settings of whoever runs them, nor read what is private there.
fn own_computer_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    config::computer_dir()
}

impl Vault {
    /// Open a vault and build its index.
    pub fn open(root: impl AsRef<Path>) -> Result<Arc<Vault>> {
        let root = fs::canonicalize(root.as_ref())
            .map_err(|e| Error::Invalid(format!("{}: {e}", root.as_ref().display())))?;
        if !root.is_dir() {
            return Err(Error::Invalid(format!(
                "{} is not a folder",
                root.display()
            )));
        }
        let started = Instant::now();
        let local = config::Local {
            device_dir: None,
            computer_dir: own_computer_dir(),
        };
        let (config, warnings) = config::load(&root, &local);
        let hide = crate::syncthing::hides_conflicts(&config);
        let (folders, files, conflicts) = listing(&root, hide);
        let entries: Vec<FileEntry> = files
            .par_iter()
            .filter_map(|(rel, abs)| load_entry(rel, abs))
            .collect();
        let mut index = Index::default();
        index.set_links(&config.links);
        for f in &folders {
            index.add_folder(f);
        }
        for e in entries {
            index.insert(e);
        }
        let schemas_cfg = config.schemas.clone();
        let vault = Arc::new_cyclic(|me| Vault {
            me: me.clone(),
            index: RwLock::new(index),
            config: RwLock::new(config),
            config_warnings: RwLock::new(warnings),
            listeners: RwLock::new(Vec::new()),
            op_lock: Mutex::new(()),
            scan_ms: started.elapsed().as_millis() as u64,
            local: RwLock::new(local),
            conflicts: Mutex::new(conflicts),
            hide_conflicts: std::sync::atomic::AtomicBool::new(hide),
            syncthing: crate::syncthing::State::default(),
            git: crate::git::State::default(),
            settings_mtimes: Mutex::new(
                RESCANNED_SETTINGS
                    .iter()
                    .map(|rel| {
                        let m = fs::metadata(root.join(rel)).ok().map(|m| mtime_ms(&m));
                        (rel.to_string(), m)
                    })
                    .collect(),
            ),
            search: Mutex::new(SearchState::default()),
            search_dirty: Mutex::new(HashSet::new()),
            search_started: std::sync::atomic::AtomicBool::new(false),
            graph: Mutex::new(None),
            task_graph: Mutex::new(None),
            schemas: RwLock::new(Arc::new(Schemas::load(&root, &schemas_cfg))),
            tags: RwLock::new(TagRegistry::load(&root).map(Arc::new)),
            ui_pending: Mutex::new(HashMap::new()),
            ui_next: std::sync::atomic::AtomicU64::new(1),
            terminals: crate::term::Terminals::default(),
            agents: crate::agent::Agents::default(),
            kernels: crate::kernel::Kernels::default(),
            mcp_url: RwLock::new(None),
            ui_windows: std::sync::atomic::AtomicIsize::new(0),
            library: Mutex::new(LibraryState::default()),
            cite_style: Mutex::new(None),
            guards: RwLock::new(Vec::new()),
            logbook: crate::logbook::State::default(),
            team: Mutex::new(None),
            sources: RwLock::new(Vec::new()),
            github: crate::github::State::default(),
            calendars: crate::calendars::State::default(),
            extensions: crate::extensions::State::default(),
            flashcards: crate::flashcards::State::default(),
            root,
        });
        // Their records are read when first asked for; their guard is always there.
        vault.find_logbooks(true);
        vault.add_guard(Arc::new(crate::logbook::guard::LogbookGuard));
        vault.index.write().cite_name = vault.config.read().citations.note_name.clone();
        vault.kernels.set_vault(Arc::downgrade(&vault));
        crate::kernel::Kernels::cleanup_stale(&vault.root);
        // Sidecars named as before P13 (`Report.ipynb`) become `_Report.ipynb`.
        vault.migrate_sidecars();
        let weak = Arc::downgrade(&vault);
        vault.terminals.set_emitter(Arc::new(move |e| {
            if let Some(v) = weak.upgrade() {
                v.broadcast(e);
            }
        }));
        // The Syncthing plugin's scans after Ox writes a note.
        let weak = Arc::downgrade(&vault);
        vault.subscribe(move |e| crate::syncthing::on_event(&weak, e));
        // GitHub's tasks, as last pulled on this device.
        vault.add_source(Arc::new(crate::github::GithubSource));
        crate::github::load_cache(&vault);
        crate::calendars::on_config(&vault);
        Ok(vault)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// This vault as a shared handle.
    pub fn arc(&self) -> Arc<Vault> {
        self.me.upgrade().expect("the vault is alive while in use")
    }

    pub fn name(&self) -> String {
        self.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn index(&self) -> parking_lot::RwLockReadGuard<'_, Index> {
        self.index.read()
    }

    pub fn config(&self) -> Config {
        self.config.read().clone()
    }

    /// The roster (with who you are, from Git, joined to it) and `[plugins.team]`.
    pub fn team(&self) -> Arc<crate::team::Team> {
        if let Some(t) = self.team.lock().clone() {
            return t;
        }
        let cfg = self.config();
        let me = crate::people::me(self, None);
        let top = crate::git::identity(self, None).top;
        let mailmap = crate::people::mailmap(self, top.as_deref());
        let t = Arc::new(crate::team::Team {
            roster: crate::people::Roster::new(&cfg, &me, mailmap),
            settings: crate::team::Settings::from_config(&cfg).0,
        });
        *self.team.lock() = Some(t.clone());
        t
    }

    pub fn config_warnings(&self) -> Vec<String> {
        self.config_warnings.read().clone()
    }

    /// Keep this device's own settings and layout in `dir` (see `config::DEVICE_SECTIONS`),
    /// and read the settings again with them.
    pub fn set_device_dir(&self, dir: Option<PathBuf>) {
        self.local.write().device_dir = dir;
        self.reload_config();
    }

    pub fn device_dir(&self) -> Option<PathBuf> {
        self.local.read().device_dir.clone()
    }

    /// Keep this computer's own settings (`config::DEVICE_KEYS`, where there is no device
    /// folder) in `dir` rather than `config::computer_dir()`, and read the settings again.
    pub fn set_computer_dir(&self, dir: Option<PathBuf>) {
        self.local.write().computer_dir = dir;
        self.reload_config();
    }

    /// Where this device keeps its own settings.
    pub fn local(&self) -> config::Local {
        self.local.read().clone()
    }

    /// Give the index `[links]` as the configuration says, with what logbooks add.
    pub(crate) fn apply_links(&self) {
        let links = crate::logbook::links_with_logbooks(
            &self.config.read().links,
            !self.logbooks().is_empty(),
        );
        if &links != self.index.read().links_config() {
            self.index.write().set_links(&links);
        }
    }

    pub fn reload_config(&self) {
        let local = self.local();
        let (c, w) = config::load(&self.root, &local);
        let hide = crate::syncthing::hides_conflicts(&c);
        let schemas_changed = c.schemas != self.config.read().schemas;
        let citations_changed = c.citations != self.config.read().citations;
        if c.citations.note_name != self.index.read().cite_name {
            let mut idx = self.index.write();
            idx.cite_name = c.citations.note_name.clone();
            idx.version += 1;
        }
        *self.config.write() = c;
        *self.team.lock() = None;
        crate::github::on_config(self);
        crate::calendars::on_config(self);
        // `[links]`, with what logbooks add (`logbook::links_with_logbooks`).
        self.apply_links();
        if citations_changed {
            // Read again on next use, from wherever the settings now point.
            self.library.lock().checked = Some(Instant::now() - std::time::Duration::from_secs(60));
        }
        *self.config_warnings.write() = w;
        if schemas_changed {
            self.reload_schemas();
        }
        if self.hide_conflicts.swap(hide, Ordering::SeqCst) != hide
            && let Some(v) = self.me.upgrade()
        {
            // The Syncthing plugin was switched on or off. In a thread of its own, since this
            // may run inside a change the watcher is applying.
            std::thread::spawn(move || v.reconcile_conflicts());
        }
    }

    /// Whether a file belongs in the index: not hidden, and not a conflict copy while the
    /// Syncthing plugin lists those instead.
    fn indexes(&self, rel: &str) -> bool {
        !is_hidden(rel)
            && !(self.hide_conflicts.load(Ordering::SeqCst) && crate::syncthing::is_conflict(rel))
    }

    /// Syncthing's conflict copies in the vault, whether indexed or not.
    pub fn conflict_copies(&self) -> Vec<String> {
        self.conflicts.lock().iter().cloned().collect()
    }

    /// Take conflict copies out of the index, or put them back, as the Syncthing plugin is on
    /// or off; the editors hear of each as removed or created.
    pub fn reconcile_conflicts(&self) {
        let _g = self.op_lock.lock();
        let hide = self.hide_conflicts.load(Ordering::SeqCst);
        let mut events = vec![];
        for rel in self.conflict_copies() {
            let indexed = self.index.read().get(&rel).is_some();
            if hide && indexed {
                if self.index.write().remove(&rel).is_some() {
                    events.push(Event::File {
                        path: rel,
                        change: Change::Removed,
                        hash: None,
                        origin: Origin::External,
                    });
                }
            } else if !hide
                && !indexed
                && let Some(e) = load_entry(&rel, &self.root.join(&rel))
            {
                let hash = e.hash.clone();
                self.index.write().insert(e);
                events.push(Event::File {
                    path: rel,
                    change: Change::Created,
                    hash,
                    origin: Origin::External,
                });
            }
        }
        for e in events {
            self.emit(e);
        }
    }

    /// Conflict copies at `from` (a file, or a folder's) are now at `to`.
    fn move_conflicts(&self, from: &str, to: &str) {
        let mut c = self.conflicts.lock();
        let prefix = format!("{from}/");
        let moved: Vec<String> = c
            .iter()
            .filter(|p| *p == from || p.starts_with(&prefix))
            .cloned()
            .collect();
        for p in moved {
            c.remove(&p);
            let moved_to = format!("{to}{}", &p[from.len()..]);
            if !to.is_empty() && crate::syncthing::is_conflict(&moved_to) {
                c.insert(moved_to);
            }
        }
        if !to.is_empty() && crate::syncthing::is_conflict(to) {
            c.insert(to.to_string());
        }
    }

    pub fn schemas(&self) -> Arc<Schemas> {
        self.schemas.read().clone()
    }

    pub fn reload_schemas(&self) {
        let cfg = self.config.read().schemas.clone();
        *self.schemas.write() = Arc::new(Schemas::load(&self.root, &cfg));
    }

    pub fn tag_registry(&self) -> Option<Arc<TagRegistry>> {
        self.tags.read().clone()
    }

    pub fn reload_tags(&self) {
        *self.tags.write() = TagRegistry::load(&self.root).map(Arc::new);
    }

    /// Whether a vault path is a schema file (in one of the schema folders).
    fn is_schema_path(&self, rel: &str) -> bool {
        self.config.read().schemas.dirs.iter().any(|d| {
            let d = d.trim_matches('/');
            !d.is_empty() && (rel == d || rel.starts_with(&format!("{d}/")))
        })
    }

    /// Diagnostics for a note: its text as given (an editor's unsaved text), or as on disk.
    pub fn lint(&self, path: &str, text: Option<&str>) -> Result<crate::lint::LintResult> {
        let owned;
        let text = match text {
            Some(t) => t,
            None => {
                owned = self.read(path)?.content;
                &owned
            }
        };
        let cfg = self.config.read().clone();
        let tags = self.tag_registry();
        let mut r = crate::lint::lint(path, text, &cfg, &self.schemas(), tags.as_deref());
        self.guard_lint(path, text, &mut r);
        let note = match FileKind::from_path(path) {
            FileKind::Markdown => Some(crate::parse::parse_markdown(text)),
            FileKind::Html => Some(crate::parse::parse_html(text)),
            _ => None,
        };
        if let Some(note) = note {
            let mut found =
                crate::taskgraph::lint_note(&self.index.read(), &cfg.tasks, path, &note);
            found.extend(crate::events::lint_note(
                &self.index.read(),
                &cfg,
                path,
                &note,
            ));
            found.extend(crate::flashcards::lint_note(self, path, &note));
            if !found.is_empty() {
                r.diagnostics.extend(found);
                r.diagnostics.sort_by_key(|d| (d.line, d.col));
            }
        }
        Ok(r)
    }

    /// The guards' problems and protection for a note (guard.rs).
    fn guard_lint(&self, path: &str, text: &str, r: &mut crate::lint::LintResult) {
        let guards = self.guards_for(path);
        if guards.is_empty() {
            return;
        }
        for g in guards {
            if g.owns_frontmatter(self, path, text) {
                r.diagnostics.retain(|d| d.source != "schema");
                r.schema = None;
            }
            r.diagnostics.extend(g.problems(self, path, text));
            let p = g.protection(self, path, text);
            if p.sealed.is_some() {
                r.protection.sealed = p.sealed;
            }
            r.protection.locked.extend(p.locked);
            if p.locked_hint.is_some() {
                r.protection.locked_hint = p.locked_hint;
            }
        }
        r.diagnostics.sort_by_key(|d| (d.line, d.col));
    }

    /// Diagnostics for every note that has any, sorted by path.
    pub fn lint_all(&self) -> Vec<(String, Vec<crate::lint::Diagnostic>)> {
        let paths: Vec<String> = {
            let idx = self.index.read();
            idx.files
                .values()
                .filter(|e| matches!(e.kind, FileKind::Markdown | FileKind::Html))
                .map(|e| e.path.clone())
                .collect()
        };
        let cfg = self.config.read().clone();
        let tags = self.tag_registry();
        let schemas = self.schemas();
        let tasks = self.task_graph();
        let mut out: Vec<(String, Vec<crate::lint::Diagnostic>)> = paths
            .par_iter()
            .filter_map(|p| {
                let text = fs::read_to_string(self.root.join(p)).ok()?;
                let mut r = crate::lint::lint(p, &text, &cfg, &schemas, tags.as_deref());
                self.guard_lint(p, &text, &mut r);
                let found = tasks.diagnostics(p);
                if !found.is_empty() {
                    r.diagnostics.extend(found);
                    r.diagnostics.sort_by_key(|d| (d.line, d.col));
                }
                (!r.diagnostics.is_empty()).then(|| (p.clone(), r.diagnostics))
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// Ask the editor something and wait for its answer (`ui.reply`). Fails when no window
    /// answers within `timeout`.
    pub fn ui_request(
        &self,
        method: &str,
        params: Value,
        timeout: std::time::Duration,
    ) -> std::result::Result<Value, String> {
        if self.ui_windows.load(std::sync::atomic::Ordering::SeqCst) <= 0 {
            return Err("Ox has no window open on this vault. Open it in Ox (`ox` or the desktop app) and try again.".into());
        }
        let id = self
            .ui_next
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (tx, rx) = std::sync::mpsc::channel();
        self.ui_pending.lock().insert(id, tx);
        self.emit(Event::UiRequest {
            id,
            method: method.to_string(),
            params,
        });
        let r = rx.recv_timeout(timeout);
        self.ui_pending.lock().remove(&id);
        match r {
            Ok(r) => r,
            Err(_) => Err("No Ox window answered. Open this vault in Ox (`ox` or the desktop app) and try again.".into()),
        }
    }

    /// The editor's answer to `ui_request`. Later answers to the same request are ignored.
    pub fn ui_reply(&self, id: u64, result: std::result::Result<Value, String>) -> bool {
        match self.ui_pending.lock().remove(&id) {
            Some(tx) => tx.send(result).is_ok(),
            None => false,
        }
    }

    /// An editor window connected (`+1`) or went away (`-1`).
    pub fn ui_window(&self, delta: isize) {
        self.ui_windows
            .fetch_add(delta, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn set_mcp_url(&self, url: Option<String>) {
        *self.mcp_url.write() = url;
    }

    pub fn mcp_url(&self) -> Option<String> {
        self.mcp_url.read().clone()
    }

    /// Send an event to every listener (terminal output comes this way).
    pub fn broadcast(&self, e: Event) {
        self.emit(e);
    }

    pub fn subscribe(&self, f: impl Fn(&Event) + Send + Sync + 'static) {
        self.listeners.write().push(Box::new(f));
    }

    /// Tell the windows that an outside plugin came, went, changed or was allowed.
    pub fn extensions_changed(&self) {
        self.emit(Event::Config { file: "extensions" });
    }

    fn emit(&self, e: Event) {
        match &e {
            Event::File { path, .. } => {
                self.search_dirty.lock().insert(path.clone());
                self.logbook_files_changed([path.as_str()]);
            }
            Event::Renamed { moves } => {
                // A logbook's folder may have moved.
                self.find_logbooks(false);
                {
                    let mut d = self.search_dirty.lock();
                    for (a, b) in moves {
                        d.insert(a.clone());
                        d.insert(b.clone());
                    }
                }
                self.logbook_files_changed(
                    moves.iter().flat_map(|(a, b)| [a.as_str(), b.as_str()]),
                );
            }
            // Folders came or went: a logbook may be among them.
            Event::Tree => self.find_logbooks(false),
            _ => {}
        }
        for l in self.listeners.read().iter() {
            l(&e);
        }
        if matches!(e, Event::File { .. } | Event::Renamed { .. }) {
            self.flush_search();
        }
    }

    // -----------------------------------------------------------------------------------------
    // Full-text index (.ox/index.sqlite)

    pub fn search_index_path(&self) -> PathBuf {
        self.root.join(".ox/index.sqlite")
    }

    fn note_hashes(&self) -> Vec<(String, String)> {
        self.index
            .read()
            .files
            .values()
            .filter(|e| e.kind.is_note())
            .filter_map(|e| e.hash.clone().map(|h| (e.path.clone(), h)))
            .collect()
    }

    fn build_search(&self, st: &mut SearchState) {
        let started = Instant::now();
        let notes = self.note_hashes();
        let read = |p: &str| fs::read_to_string(self.root.join(p)).ok();
        let attempt = || -> rusqlite::Result<(SearchIndex, usize)> {
            let mut idx = SearchIndex::open(&self.search_index_path())?;
            let n = idx.sync(&notes, read)?;
            Ok((idx, n))
        };
        // A damaged index is a cache: delete it and build a new one.
        let result = attempt().or_else(|e| {
            eprintln!("ox: rebuilding the full-text index ({e})");
            self.remove_search_files();
            attempt()
        });
        match result {
            Ok((idx, n)) => {
                if n > 0 {
                    eprintln!(
                        "ox: full-text index: {n} notes updated in {} ms",
                        started.elapsed().as_millis()
                    );
                }
                st.index = Some(idx);
                st.ready = true;
                st.error = None;
            }
            Err(e) => st.error = Some(format!("full-text index unavailable: {e}")),
        }
    }

    fn remove_search_files(&self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(format!("{}{suffix}", self.search_index_path().display()));
        }
        // The Logbook's tables were in the same file.
        self.logbook.mark_stale();
    }

    /// What an Ox that stays open does in the background when it opens a vault: build or
    /// refresh the full-text index (and the logbooks' tables), and read the reference library,
    /// so they are ready when first needed. One-shot commands do neither: they read what they
    /// need when they need it, and a thread still reading when the command ends would leave a
    /// copy of the Zotero database behind.
    pub fn start_background(self: &Arc<Self>) {
        if self
            .search_started
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            return;
        }
        let v = self.clone();
        std::thread::spawn(move || {
            v.library();
        });
        let v = self.clone();
        std::thread::spawn(move || {
            {
                let mut st = v.search.lock();
                v.build_search(&mut st);
            }
            v.flush_search();
            if let Err(e) = v.ensure_logbook_tables() {
                eprintln!("ox: {e}");
            }
        });
    }

    /// Build the full-text index now (for one-shot CLI commands).
    pub fn ensure_search(&self) {
        self.search_started
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let mut st = self.search.lock();
        if !st.ready {
            self.build_search(&mut st);
        }
    }

    /// Delete and rebuild the full-text index.
    pub fn rebuild_search(&self) -> Result<()> {
        let mut st = self.search.lock();
        st.index = None;
        st.ready = false;
        self.remove_search_files();
        self.build_search(&mut st);
        Ok(())
    }

    pub fn search_status(&self) -> (bool, usize, Option<String>) {
        match self.search.try_lock() {
            Some(st) => (
                st.ready,
                st.index.as_ref().map(|i| i.count()).unwrap_or(0),
                st.error.clone(),
            ),
            None => (false, 0, None),
        }
    }

    /// Apply pending note changes to the full-text index (skipped while it is being built).
    fn flush_search(&self) {
        let Some(mut st) = self.search.try_lock() else {
            return;
        };
        if !st.ready {
            return;
        }
        let dirty: Vec<String> = self.search_dirty.lock().drain().collect();
        let Some(idx) = st.index.as_mut() else { return };
        for path in dirty {
            let hash = self
                .index
                .read()
                .get(&path)
                .filter(|e| e.kind.is_note())
                .and_then(|e| e.hash.clone());
            let r = match hash {
                Some(h) => match fs::read_to_string(self.root.join(&path)) {
                    Ok(text) => idx.update(&path, &h, &text),
                    Err(_) => idx.remove(&path),
                },
                None => idx.remove(&path),
            };
            if let Err(e) = r {
                eprintln!("ox: full-text index update failed for {path}: {e}");
            }
        }
    }

    /// Notes matching the query. Text terms match anywhere in a word (as in Obsidian), so the
    /// notes are scanned; the full-text index, when ready, orders the results by relevance.
    fn matching_notes(&self, p: &search::Parsed, max_lines: usize) -> (Vec<search::Hit>, bool) {
        let cands = search::scan_candidates(&self.index.read(), p);
        let outputs = crate::notebook::search_outputs_default(&self.config.read());
        let mut hits = search::collect_hits(&self.root, &cands, p, usize::MAX, max_lines, outputs);
        let mut ranked = false;
        if let Some(expr) = search::fts_expr(p)
            && let Some(st) = self.search.try_lock()
            && let (true, Some(idx)) = (st.ready, st.index.as_ref())
        {
            match idx.matching(&expr, 10_000) {
                Ok(order) => {
                    let pos: HashMap<&str, usize> = order
                        .iter()
                        .enumerate()
                        .map(|(i, p)| (p.as_str(), i))
                        .collect();
                    hits.sort_by_key(|h| pos.get(h.path.as_str()).copied().unwrap_or(usize::MAX));
                    ranked = true;
                }
                Err(e) => eprintln!("ox: full-text index query failed: {e}"),
            }
        }
        (hits, ranked)
    }

    /// Full-text search with filters (`tag:`, `path:`, `file:`, `kind:`, `field=value`).
    pub fn search(&self, q: &str, limit: usize) -> SearchResult {
        let p = search::parse_query(q);
        if p == search::Parsed::default() {
            return SearchResult {
                hits: vec![],
                total: 0,
                indexed: false,
            };
        }
        let (mut hits, indexed) = self.matching_notes(&p, 20);
        let total = hits.len();
        hits.truncate(limit);
        SearchResult {
            hits,
            total,
            indexed,
        }
    }

    /// Replace text in every note the query matches. With `dry_run`, only count.
    pub fn search_replace(
        &self,
        q: &str,
        find: &str,
        replacement: &str,
        is_regex: bool,
        case_sensitive: bool,
        dry_run: bool,
    ) -> Result<Vec<(String, usize)>> {
        let p = search::parse_query(q);
        if p == search::Parsed::default() {
            return Err(Error::Invalid(
                "search for something first; replace works on the search results".into(),
            ));
        }
        let (hits, _) = self.matching_notes(&p, 0);
        let mut out = Vec::new();
        for h in hits {
            let r = self.read(&h.path)?;
            let (text, n) =
                search::replace_all(&r.content, find, replacement, is_regex, case_sensitive)
                    .map_err(Error::Invalid)?;
            if n == 0 {
                continue;
            }
            if !dry_run {
                self.write(&h.path, &text, Some(&r.hash), false)?;
            }
            out.push((h.path, n));
        }
        Ok(out)
    }

    // -----------------------------------------------------------------------------------------
    // Link graph

    pub fn link_graph(&self) -> Arc<LinkGraph> {
        let version = self.index.read().version;
        let mut g = self.graph.lock();
        if let Some((v, graph)) = g.as_ref()
            && *v == version
        {
            return graph.clone();
        }
        let graph = Arc::new(graph::build(&self.index.read()));
        *g = Some((version, graph.clone()));
        graph
    }

    /// The task dependency graph (P20), built again when the index or the task settings change.
    pub fn task_graph(&self) -> Arc<crate::taskgraph::TaskGraph> {
        let version = self.index.read().version;
        let tasks = self.config.read().tasks.clone();
        let sig = xxhash_rust::xxh3::xxh3_64(
            format!("{:?}\u{0}{}", tasks.statuses, tasks.global_filter).as_bytes(),
        );
        let mut g = self.task_graph.lock();
        if let Some((v, s, graph)) = g.as_ref()
            && *v == version
            && *s == sig
        {
            return graph.clone();
        }
        let graph = Arc::new(crate::taskgraph::build(&self.index.read(), &tasks));
        *g = Some((version, sig, graph.clone()));
        graph
    }

    /// The date a note stands for: its daily-note date, else its frontmatter `date`.
    pub fn note_date(&self, path: &str) -> Option<NaiveDate> {
        if let Some(d) = daily::date_of(&self.config().daily, path) {
            return Some(d);
        }
        let idx = self.index.read();
        let fm = idx.get(path)?.note.as_ref()?.frontmatter.as_ref()?;
        let s = fm.get("date")?.as_str()?;
        NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok()
    }

    /// Replace one line of a note, checking it still reads `expect` (searching nearby lines if
    /// the note shifted). `f` returns the replacement lines.
    pub fn edit_line(
        &self,
        rel: &str,
        line: u32,
        expect: &str,
        f: impl FnOnce(&str) -> Vec<String>,
    ) -> Result<WriteResult> {
        self.edit_line_at(rel, line, expect, f).map(|(w, _)| w)
    }

    /// Several line edits across notes, checked before anything is written (P20): every edit's
    /// lines must be found, at its line or within 50 lines of it, or the whole change is a
    /// conflict. The result says where each edit's lines are once written; `commit_lines`
    /// writes them.
    pub fn stage_lines(&self, edits: &[LineEdit]) -> Result<StagedLines> {
        let mut files: Vec<StagedFile> = Vec::new();
        let mut changes = vec![];
        let mut paths: Vec<&str> = edits.iter().map(|e| e.path.as_str()).collect();
        paths.dedup();
        let mut seen = HashSet::new();
        paths.retain(|p| seen.insert(*p));
        for path in paths {
            let r = self.read(path)?;
            let crlf = r.content.contains("\r\n");
            let lines: Vec<String> = r
                .content
                .split('\n')
                .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
                .collect();
            // (where, how many lines, the new lines, the edit)
            let mut spans: Vec<(usize, usize, usize)> = vec![];
            for (k, e) in edits.iter().enumerate().filter(|(_, e)| e.path == path) {
                let expect: Vec<&str> = e
                    .expect
                    .iter()
                    .map(|l| l.trim_end_matches(['\r', '\n']))
                    .collect();
                let fits = |at: usize| {
                    at + expect.len() <= lines.len()
                        && expect.iter().enumerate().all(|(j, l)| lines[at + j] == *l)
                        && !spans
                            .iter()
                            .any(|&(s, n, _)| at < s + n.max(1) && s < at + expect.len().max(1))
                };
                let at = e.line as usize;
                let found = if fits(at) {
                    Some(at)
                } else {
                    (1..=50usize)
                        .flat_map(|d| [at.checked_sub(d), Some(at + d)])
                        .flatten()
                        .find(|&i| fits(i))
                };
                let Some(found) = found else {
                    return Err(Error::Conflict {
                        path: path.to_string(),
                        disk_hash: r.hash,
                    });
                };
                spans.push((found, expect.len(), k));
            }
            spans.sort();
            let mut after = Vec::with_capacity(lines.len());
            let mut pos = 0;
            for &(at, n, k) in &spans {
                after.extend_from_slice(&lines[pos..at]);
                changes.push((
                    k,
                    LineChange {
                        path: path.to_string(),
                        line: after.len() as u32,
                        lines: edits[k].new.clone(),
                        before: lines[at..at + n].to_vec(),
                    },
                ));
                after.extend(edits[k].new.iter().cloned());
                pos = at + n;
            }
            after.extend_from_slice(&lines[pos..]);
            let sep = if crlf { "\r\n" } else { "\n" };
            files.push(StagedFile {
                path: path.to_string(),
                hash: r.hash,
                before: r.content,
                after: after.join(sep),
            });
        }
        changes.sort_by_key(|(k, _)| *k);
        Ok(StagedLines {
            files,
            changes: changes.into_iter().map(|(_, c)| c).collect(),
        })
    }

    /// Write what `stage_lines` worked out. A note that changed on disk since is a conflict;
    /// the notes already written are then put back as they were.
    pub fn commit_lines(&self, staged: &StagedLines) -> Result<()> {
        let mut written: Vec<(&StagedFile, String)> = vec![];
        for f in &staged.files {
            if f.after == f.before {
                continue;
            }
            match self.write(&f.path, &f.after, Some(&f.hash), false) {
                Ok(w) => written.push((f, w.hash)),
                Err(e) => {
                    for (done, hash) in written.into_iter().rev() {
                        let _ = self.write(&done.path, &done.before, Some(&hash), false);
                    }
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    /// `edit_line`, also returning the zero-based line the edit was made at.
    pub fn edit_line_at(
        &self,
        rel: &str,
        line: u32,
        expect: &str,
        f: impl FnOnce(&str) -> Vec<String>,
    ) -> Result<(WriteResult, usize)> {
        let r = self.read(rel)?;
        let crlf = r.content.contains("\r\n");
        let mut lines: Vec<String> = r
            .content
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect();
        let expect = expect.trim_end_matches(['\r', '\n']);
        let idx = find_line(&r.content, line, expect).map(|i| i as usize);
        let Some(idx) = idx else {
            return Err(Error::Conflict {
                path: rel.to_string(),
                disk_hash: r.hash,
            });
        };
        let replacement = f(expect);
        lines.splice(idx..=idx, replacement);
        let text = lines.join(if crlf { "\r\n" } else { "\n" });
        self.write(rel, &text, Some(&r.hash), false)
            .map(|w| (w, idx))
    }

    /// Validate a vault-relative path and return its absolute form. Hidden paths are refused,
    /// except Ox's own configuration when `config` is true.
    pub fn check(&self, rel: &str, config: bool) -> Result<PathBuf> {
        let bad = |why: &str| Err(Error::Invalid(format!("invalid path {rel:?}: {why}")));
        if rel.is_empty()
            || rel.contains('\0')
            || rel.contains('\\')
            || rel.starts_with('/')
            || rel.ends_with('/')
        {
            return bad("must be a relative path inside the vault");
        }
        if rel
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
        {
            return bad("empty, '.' or '..' segment");
        }
        if is_hidden(rel) && !(config && (rel.starts_with(".ox/") || rel == ".obsidian.vimrc")) {
            return bad("hidden files are not part of the vault");
        }
        Ok(self.root.join(rel))
    }

    pub fn read(&self, rel: &str) -> Result<ReadResult> {
        let abs = self.check(rel, true)?;
        let bytes = fs::read(&abs).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Error::NotFound(rel.to_string()),
            _ => Error::Io(e),
        })?;
        let hash = hash_bytes(&bytes);
        let content = String::from_utf8(bytes).map_err(|_| Error::NotText(rel.to_string()))?;
        let kind = FileKind::from_path(rel);
        if kind == FileKind::Notebook {
            let nb = Notebook::parse(&content)
                .map_err(|e| Error::Invalid(format!("{rel} cannot be opened: {e}")))?;
            return Ok(ReadResult {
                path: rel.to_string(),
                content: nb.view().text,
                hash,
                kind,
                notebook: Some(nb.payload()),
            });
        }
        // A note with `jupyter:` in its frontmatter runs as a notebook (and so may a `.qmd`
        // note: `notebook::note_kernel`): its outputs are in its sidecar.
        let notebook = (kind == FileKind::Markdown
            && (content.starts_with("---") && content.contains("jupyter:")
                || rel.to_ascii_lowercase().ends_with(".qmd")))
        .then(|| self.paired_payload(rel, &content))
        .flatten();
        Ok(ReadResult {
            path: rel.to_string(),
            content,
            hash,
            kind,
            notebook,
        })
    }

    /// For a paired note: its kernel, and its code blocks with their outputs from the sidecar.
    pub fn paired_payload(&self, rel: &str, md: &str) -> Option<Value> {
        let fm = crate::parse::find_frontmatter(md)
            .and_then(|(ys, ye, _, _)| crate::parse::parse_yaml(&md[ys..ye]).ok());
        let nk = crate::notebook::note_kernel(rel, fm.as_ref(), Some(md))?;
        let kernel = self.kernel_for(&nk);
        let name = kernel.as_ref().map(|k| k.name.clone()).unwrap_or(nk.name);
        let side = crate::notebook::sidecar_path(rel);
        let sidecar = fs::read_to_string(self.root.join(&side))
            .ok()
            .and_then(|t| Notebook::parse(&t).ok());
        let ours = sidecar
            .as_ref()
            .is_some_and(|nb| nb.paired_to().as_deref() == Some(link_name_md(rel)));
        let language = kernel
            .as_ref()
            .map(|k| k.language.clone())
            .or(nk.language)
            .or_else(|| sidecar.as_ref().map(Notebook::language))
            .unwrap_or_else(|| "python".into());
        let cells = Notebook::paired_payload(md, sidecar.as_ref().filter(|_| ours), &language);
        let kernel_json = match (&kernel, name.is_empty()) {
            (Some(k), _) => {
                serde_json::json!({ "name": k.name, "display_name": k.display_name, "language": k.language })
            }
            (None, false) => serde_json::json!({ "name": name, "display_name": name }),
            (None, true) => Value::Null,
        };
        let widgets = sidecar
            .as_ref()
            .filter(|_| ours)
            .and_then(Notebook::widget_state);
        Some(serde_json::json!({
            "language": language, "kernel": kernel_json, "cells": cells, "paired": side,
            "widgets": widgets,
            "sidecar": match (&sidecar, ours) { (None, _) => "none", (Some(_), true) => "ours", (Some(_), false) => "other" },
        }))
    }

    /// The notebook that holds a file's outputs: a notebook itself, or a note's sidecar when
    /// the sidecar is that note's.
    pub fn outputs_notebook(&self, rel: &str) -> Option<(String, Notebook)> {
        let side = match FileKind::from_path(rel) {
            FileKind::Notebook => rel.to_string(),
            FileKind::Markdown => crate::notebook::sidecar_path(rel),
            _ => return None,
        };
        let nb = Notebook::parse(&fs::read_to_string(self.root.join(&side)).ok()?).ok()?;
        if side != rel && nb.paired_to().as_deref() != Some(link_name_md(rel)) {
            return None;
        }
        Some((side, nb))
    }

    /// For a note that runs (a notebook, or a paired note with `text` its text): the language
    /// its code is in, and each code block's code with its saved outputs (none for a block
    /// without). None for a note that does not run.
    pub fn code_outputs(
        &self,
        rel: &str,
        text: &str,
    ) -> Option<(String, Vec<(String, serde_json::Value)>)> {
        if FileKind::from_path(rel) == FileKind::Notebook {
            let (_, nb) = self.outputs_notebook(rel)?;
            return Some((nb.language(), nb.code_outputs()));
        }
        let fm = crate::parse::find_frontmatter(text)
            .and_then(|(ys, ye, _, _)| crate::parse::parse_yaml(&text[ys..ye]).ok());
        let nk = crate::notebook::note_kernel(rel, fm.as_ref(), Some(text))?;
        let sidecar = self.outputs_notebook(rel).map(|(_, nb)| nb);
        let language = self
            .kernel_for(&nk)
            .map(|k| k.language)
            .or(nk.language)
            .or_else(|| sidecar.as_ref().map(Notebook::language))
            .unwrap_or_else(|| "python".into());
        let cells = match &sidecar {
            Some(nb) => Notebook::matched_outputs(text, nb, &language),
            None => vec![],
        };
        Some((language, cells))
    }

    /// A notebook made a note with its outputs beside it: `Analysis.ipynb` becomes
    /// `Analysis.md` (its text, with `jupyter:` naming its kernel) and `_Analysis.ipynb` (the
    /// notebook, as the note's sidecar, outputs and all). Links to the notebook go to the note.
    /// Returns the note.
    pub fn notebook_to_note(&self, rel: &str) -> Result<String> {
        if FileKind::from_path(rel) != FileKind::Notebook {
            return Err(Error::Invalid(format!("{rel} is not a notebook")));
        }
        let raw = fs::read_to_string(self.root.join(rel))
            .map_err(|_| Error::NotFound(rel.to_string()))?;
        let mut nb = Notebook::parse(&raw).map_err(|e| Error::Invalid(format!("{rel}: {e}")))?;
        if let Some(note) = nb.paired_to() {
            return Err(Error::Invalid(format!(
                "{rel} holds the outputs of {note}: open the note instead"
            )));
        }
        let stem = &rel[..rel.len() - ".ipynb".len()];
        let note = format!("{stem}.md");
        let side = crate::notebook::sidecar_path(&note);
        for p in [&note, &side] {
            if self.root.join(p).exists() {
                return Err(Error::Exists(p.clone()));
            }
        }
        let kernel = nb.kernel_name().unwrap_or_else(|| "python3".into());
        let text = crate::notebook::with_jupyter(&nb.view().text, &kernel);
        nb.set_paired(link_name_md(&note));
        self.put_notebook(&side, &nb)?;
        // The notebook becomes the note, so links follow it.
        self.move_file(rel, &note, Some(&text))?;
        let k = crate::kernel::find_kernel(self, &kernel);
        self.sync_sidecar(&note, &text, k.as_ref(), None, Some("overwrite"))?;
        Ok(note)
    }

    /// A note that runs made a notebook of its own: `Report.md` and its `_Report.ipynb` become
    /// `Report.ipynb`, with the note's text as cells and the outputs; the sidecar goes to the
    /// trash. Links to the note go to the notebook. Returns the notebook.
    pub fn note_to_notebook(&self, rel: &str) -> Result<String> {
        if FileKind::from_path(rel) != FileKind::Markdown {
            return Err(Error::Invalid(format!("{rel} is not a note")));
        }
        let text = fs::read_to_string(self.root.join(rel))
            .map_err(|_| Error::NotFound(rel.to_string()))?
            .replace("\r\n", "\n");
        let fm = crate::parse::find_frontmatter(&text)
            .and_then(|(ys, ye, _, _)| crate::parse::parse_yaml(&text[ys..ye]).ok());
        let nk = crate::notebook::note_kernel(rel, fm.as_ref(), Some(&text)).ok_or_else(|| {
            Error::Invalid(format!(
                "{rel} does not run: add jupyter: to its frontmatter, naming a kernel"
            ))
        })?;
        let target = format!("{}.ipynb", crate::index::strip_markdown_ext(rel));
        if self.root.join(&target).exists() {
            return Err(Error::Exists(target));
        }
        // The sidecar up to date with the note (made if there is none).
        let k = self.kernel_for(&nk);
        let (mut nb, _) = self.sync_sidecar(rel, &text, k.as_ref(), None, None)?;
        nb.unpair();
        let side = crate::notebook::sidecar_path(rel);
        self.move_file(rel, &target, Some(&nb.to_json()))?;
        self.trash_one(&side)?;
        Ok(target)
    }

    /// The kernel a note runs in: the one it names, or one for its language (`python3` first
    /// for Python), as installed here.
    pub fn kernel_for(
        &self,
        nk: &crate::notebook::NoteKernel,
    ) -> Option<crate::kernel::KernelInfo> {
        if !nk.name.is_empty() {
            return crate::kernel::find_kernel(self, &nk.name);
        }
        let lang = nk.language.as_deref()?;
        let extra = crate::kernel::extra_dirs(&self.config(), &self.root);
        let all = crate::kernel::list_kernels(&extra);
        let of_lang: Vec<_> = all
            .into_iter()
            .filter(|k| k.language.eq_ignore_ascii_case(lang))
            .collect();
        of_lang
            .iter()
            .find(|k| k.name == "python3")
            .or(of_lang.first())
            .cloned()
    }

    /// Sidecars named as before P13 (`Report.ipynb` beside `Report.md`) renamed to
    /// `_Report.ipynb`, when the notebook says it is that note's and the new name is free.
    /// Returns the renamed sidecars' new paths.
    pub fn migrate_sidecars(&self) -> Vec<String> {
        let old: Vec<(String, String)> = {
            let idx = self.index.read();
            idx.files
                .values()
                .filter(|e| e.kind == FileKind::Notebook)
                .filter_map(|e| {
                    let name = e.note.as_ref()?.paired.as_ref()?;
                    let dir = crate::index::parent(&e.path);
                    let note = if dir.is_empty() {
                        name.clone()
                    } else {
                        format!("{dir}/{name}")
                    };
                    (crate::notebook::old_sidecar_path(&note) == e.path && idx.get(&note).is_some())
                        .then(|| (e.path.clone(), crate::notebook::sidecar_path(&note)))
                })
                .collect()
        };
        old.into_iter()
            .filter(|(_, new)| !self.root.join(new).exists())
            .filter_map(|(from, to)| self.rename_one(&from, &to).ok().map(|_| to))
            .collect()
    }

    /// Write a notebook's JSON, creating the file if needed.
    pub fn put_notebook(&self, rel: &str, nb: &Notebook) -> Result<WriteResult> {
        let abs = self.check(rel, false)?;
        let _g = self.op_lock.lock();
        let existing = fs::read(&abs).ok();
        self.commit(rel, &abs, existing, &nb.to_json(), None, true, None)
    }

    /// Bring a paired note's sidecar up to date with the note: its text, its kernel, its cells
    /// matched to the note's blocks. A notebook of the same name that is not this note's sidecar
    /// is not replaced unless `on_existing` is "replace" (it goes to the trash); a sidecar edited
    /// outside Ox is kept as a copy (`on_changed` "copy") or overwritten ("overwrite"); without
    /// those, `Error::Ask` says what to ask. Returns the sidecar and its code cells' keys.
    pub fn sync_sidecar(
        &self,
        note: &str,
        md: &str,
        kernel: Option<&crate::kernel::KernelInfo>,
        on_existing: Option<&str>,
        on_changed: Option<&str>,
    ) -> Result<(Notebook, Vec<String>)> {
        let side = crate::notebook::sidecar_path(note);
        let name = link_name_md(note).to_string();
        let existing = match fs::read_to_string(self.root.join(&side)) {
            Ok(t) => Some(Notebook::parse(&t).map_err(|e| {
                Error::Ask(
                    "sidecar_exists",
                    format!("{side} is there but is not a notebook Ox can read ({e})"),
                )
            })),
            Err(_) => None,
        };
        let old = match existing {
            Some(Err(e)) if on_existing != Some("replace") => return Err(e),
            Some(Err(_)) => {
                self.trash(&side)?;
                None
            }
            Some(Ok(nb)) if nb.paired_to().as_deref() != Some(name.as_str()) => {
                if on_existing != Some("replace") {
                    return Err(Error::Ask(
                        "sidecar_exists",
                        format!("{side} is a notebook of its own, not the outputs of {note}."),
                    ));
                }
                self.trash(&side)?;
                None
            }
            Some(Ok(nb)) if nb.tampered() => match on_changed {
                Some("copy") => {
                    let mut copy = nb.clone();
                    copy.unpair();
                    // Beside the note, named after it: a notebook of its own has no underscore.
                    let stem = crate::index::strip_markdown_ext(note);
                    let mut n = 1;
                    let mut dest = format!("{stem} (edited).ipynb");
                    while self.root.join(&dest).exists() {
                        n += 1;
                        dest = format!("{stem} (edited {n}).ipynb");
                    }
                    self.put_notebook(&dest, &copy)?;
                    Some(nb)
                }
                Some("overwrite") => Some(nb),
                _ => {
                    return Err(Error::Ask(
                        "sidecar_changed",
                        format!("{side} was changed outside Ox since Ox last wrote it."),
                    ));
                }
            },
            Some(Ok(nb)) => Some(nb),
            None => None,
        };
        let language = kernel
            .map(|k| k.language.clone())
            .or_else(|| old.as_ref().map(Notebook::language))
            .unwrap_or_else(|| "python".into());
        let (mut nb, keys) = Notebook::sync_from_md(
            old.as_ref(),
            md,
            &name,
            &language,
            kernel.map(|k| {
                (
                    k.name.as_str(),
                    k.display_name.as_str(),
                    k.language.as_str(),
                )
            }),
        );
        self.kernels.save_widgets_into(note, &mut nb);
        self.put_notebook(&side, &nb)?;
        Ok((nb, keys))
    }

    /// Whether `side` is the sidecar of note `note`.
    fn sidecar_of(&self, side: &str, note: &str) -> bool {
        self.index.read().get(side).is_some_and(|e| {
            e.note.as_ref().and_then(|n| n.paired.as_deref()) == Some(link_name_md(note))
        })
    }

    pub fn read_bytes(&self, rel: &str) -> Result<Vec<u8>> {
        let abs = self.check(rel, false)?;
        fs::read(&abs).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Error::NotFound(rel.to_string()),
            _ => Error::Io(e),
        })
    }

    fn reindex_text(&self, rel: &str, abs: &Path, text: &str, hash: String) {
        let meta = fs::metadata(abs).ok();
        let entry = FileEntry::new(
            rel.to_string(),
            meta.as_ref().map(|m| m.len()).unwrap_or(text.len() as u64),
            meta.as_ref().map(mtime_ms).unwrap_or(0),
            Some(hash),
            parse_file(rel, text),
        );
        self.index.write().insert(entry);
    }

    /// Write a note. With `base_hash`, refuse (unless `force`) if the file changed on disk since
    /// that version was read. Writing identical content leaves the file untouched. A notebook is
    /// written from its text view.
    pub fn write(
        &self,
        rel: &str,
        content: &str,
        base_hash: Option<&str>,
        force: bool,
    ) -> Result<WriteResult> {
        self.write_cells(rel, content, None, base_hash, force)
    }

    /// `write`, with the cell map of a notebook's text view (from the editor). Without one, the
    /// notebook's current map is carried over to the new text.
    pub fn write_cells(
        &self,
        rel: &str,
        content: &str,
        cells: Option<&[CellSpan]>,
        base_hash: Option<&str>,
        force: bool,
    ) -> Result<WriteResult> {
        let abs = self.check(rel, true)?;
        let _g = self.op_lock.lock();
        let existing = match fs::read(&abs) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        // A notebook: the text view goes back into the file's cells, in the file's layout.
        let mut saved_nb = None;
        let json;
        let sent = content;
        let content = if FileKind::from_path(rel) == FileKind::Notebook {
            let nb = match &existing {
                Some(b) => Notebook::parse(&String::from_utf8_lossy(b))
                    .map_err(|e| Error::Invalid(format!("{rel} cannot be saved: {e}")))?
                    .with_view(content, cells),
                // A new notebook: Python blocks become code cells.
                None => Notebook::from_markdown(content, "python"),
            };
            // The state of its widgets, while its kernel runs.
            let mut nb = nb;
            self.kernels.save_widgets_into(rel, &mut nb);
            json = nb.to_json();
            saved_nb = Some(crate::notebook::saved_payload(&nb, sent));
            json.as_str()
        } else {
            content
        };
        self.commit(rel, &abs, existing, content, base_hash, force, saved_nb)
    }

    /// Change a notebook in place (outputs, kernel), keeping the rest of the file as it is. `f`
    /// returns whether it changed anything. Fails if the file is not a readable notebook.
    pub fn update_notebook(
        &self,
        rel: &str,
        f: impl FnOnce(&mut Notebook) -> bool,
    ) -> Result<WriteResult> {
        let abs = self.check(rel, false)?;
        let _g = self.op_lock.lock();
        let bytes = fs::read(&abs).map_err(|_| Error::NotFound(rel.to_string()))?;
        let mut nb = Notebook::parse(&String::from_utf8_lossy(&bytes))
            .map_err(|e| Error::Invalid(format!("{rel}: {e}")))?;
        let changed = f(&mut nb);
        let json = if changed {
            nb.to_json()
        } else {
            String::from_utf8_lossy(&bytes).into_owned()
        };
        self.commit(rel, &abs, Some(bytes), &json, None, true, None)
    }

    /// Serve tasks from outside the vault (sources/).
    pub fn add_source(&self, s: Arc<dyn crate::sources::Source>) {
        self.sources.write().push(s);
    }

    /// Put a source's tasks in the index, in place of those it had (None: take them out).
    pub fn set_source_tasks(&self, name: &str, tasks: Option<crate::sources::SourceTasks>) {
        {
            let mut idx = self.index.write();
            match tasks {
                Some(t) => {
                    idx.sources.insert(name.to_string(), Arc::new(t));
                }
                None => {
                    idx.sources.remove(name);
                }
            }
            idx.version += 1;
        }
        self.emit(Event::Sources {
            source: name.to_string(),
            pending: 0,
        });
    }

    /// Show these calendars beside the vault's events.
    pub fn set_calendars(&self, list: Vec<Arc<crate::calendars::Calendar>>) {
        {
            let mut idx = self.index.write();
            idx.calendars = list;
            idx.version += 1;
        }
        self.sources_changed("calendars", 0);
    }

    /// Tell windows a source's queue of edits changed.
    pub fn sources_changed(&self, name: &str, pending: usize) {
        self.emit(Event::Sources {
            source: name.to_string(),
            pending,
        });
    }

    /// Change a task from a source: its copy in the index changes at once, and the source
    /// queues the change to send on.
    pub fn edit_source(
        &self,
        source: &str,
        id: &str,
        edits: &crate::tasks::FieldEdits,
    ) -> Result<crate::sources::Edited> {
        let invalid = |m: String| Error::Invalid(m);
        let src = self
            .sources
            .read()
            .iter()
            .find(|s| s.handles(source))
            .cloned()
            .ok_or_else(|| invalid(format!("no source called {source}")))?;
        let cfg = self.config();
        // The task is changed on a copy, outside the index's lock: the source may read the
        // index to name a status.
        let before = self
            .index
            .read()
            .sources
            .get(source)
            .ok_or_else(|| invalid(format!("no tasks from {source} (pull it first)")))?
            .tasks
            .iter()
            .find(|e| e.id == id)
            .cloned()
            .ok_or_else(|| invalid(format!("{source} has no item {id}")))?;
        let iterations = self
            .index
            .read()
            .sources
            .get(source)
            .map(|t| t.iterations.clone())
            .unwrap_or_default();
        let mut copy = before.clone();
        let changes = crate::sources::apply(
            &mut copy,
            edits,
            &cfg.tasks,
            &|st| src.status_option(self, source, st),
            &|o| src.status_type_of(self, source, o),
            &iterations,
        )
        .map_err(invalid)?;
        if let Some(c) = changes
            .iter()
            .find(|c| !src.can_change(self, source, &c.field))
        {
            return Err(invalid(format!(
                "{} cannot be changed in {source}",
                c.field.trim_start_matches("field:")
            )));
        }
        if changes.is_empty() {
            return Ok(crate::sources::Edited::default());
        }
        let put = |e: &crate::sources::ExternalTask| {
            let mut idx = self.index.write();
            if let Some(tasks) = idx.sources.get_mut(source) {
                let tasks = Arc::make_mut(tasks);
                if let Some(slot) = tasks.tasks.iter_mut().find(|x| x.id == id) {
                    *slot = e.clone();
                }
            }
            idx.version += 1;
        };
        put(&copy);
        let pending = match src.queue(self, source, id, &changes) {
            Ok(n) => n,
            Err(m) => {
                // Not queued: the task is as it was.
                put(&before);
                self.emit(Event::Sources {
                    source: source.to_string(),
                    pending: 0,
                });
                return Err(invalid(m));
            }
        };
        self.emit(Event::Sources {
            source: source.to_string(),
            pending,
        });
        Ok(crate::sources::Edited {
            written: true,
            undo: crate::sources::undo_edits(&changes),
            pending,
            changes,
        })
    }

    /// Register a guard (guard.rs): it is asked about every write, rename and trash of the
    /// files it covers.
    pub fn add_guard(&self, g: Arc<dyn crate::guard::Guard>) {
        self.guards.write().push(g);
    }

    /// The guards that cover `rel`.
    pub fn guards_for(&self, rel: &str) -> Vec<Arc<dyn crate::guard::Guard>> {
        self.guards
            .read()
            .iter()
            .filter(|g| g.covers(self, rel))
            .cloned()
            .collect()
    }

    /// A note with one frontmatter property set (`None`: removed): by the writer of a guard
    /// that owns its frontmatter (a logbook's record), else by Ox's, which changes only that
    /// key's lines.
    pub fn with_property(
        &self,
        rel: &str,
        text: &str,
        key: &str,
        value: Option<&Value>,
    ) -> Result<String> {
        for g in self.guards_for(rel) {
            if let Some(r) = g.set_property(self, rel, text, key, value) {
                return r.map_err(Error::Invalid);
            }
        }
        let yaml = value.map(crate::yamlw::from_json);
        Ok(crate::yamlw::set_property(text, key, yaml.as_ref()))
    }

    /// Ask the guards about writing `new` over `old`: the text to write, or why not.
    fn guarded(&self, rel: &str, old: Option<&str>, new: &str) -> Result<Option<String>> {
        let mut text: Option<String> = None;
        for g in self.guards_for(rel) {
            let v = g.check_write(self, rel, old, text.as_deref().unwrap_or(new));
            if let Some(r) = v.refused {
                return Err(Error::Refused(r));
            }
            if v.text.is_some() {
                text = v.text;
            }
        }
        Ok(text.filter(|t| t != new))
    }

    /// The second half of a write: refuse on a conflict, ask the guards, skip identical
    /// content, write, index and tell the editors. The caller holds `op_lock`.
    #[allow(clippy::too_many_arguments)]
    fn commit(
        &self,
        rel: &str,
        abs: &Path,
        existing: Option<Vec<u8>>,
        content: &str,
        base_hash: Option<&str>,
        force: bool,
        saved_nb: Option<Value>,
    ) -> Result<WriteResult> {
        if let Some(b) = &existing {
            let disk_hash = hash_bytes(b);
            if let Some(base) = base_hash
                && base != disk_hash
                && !force
                && b != content.as_bytes()
            {
                return Err(Error::Conflict {
                    path: rel.to_string(),
                    disk_hash,
                });
            }
        }
        let old = existing.as_deref().map(String::from_utf8_lossy);
        let formatted = self.guarded(rel, old.as_deref(), content)?;
        let content = formatted.as_deref().unwrap_or(content);
        if let Some(b) = &existing {
            let disk_hash = hash_bytes(b);
            if b == content.as_bytes() {
                return Ok(WriteResult {
                    path: rel.to_string(),
                    hash: disk_hash,
                    written: false,
                    created: false,
                    notebook: saved_nb,
                    content: formatted,
                });
            }
        }
        let new_folder =
            !parent(rel).is_empty() && !self.index.read().folders.contains(parent(rel));
        atomic_write(abs, content.as_bytes())?;
        let hash = hash_bytes(content.as_bytes());
        let created = existing.is_none();
        if crate::syncthing::is_conflict(rel) && !is_hidden(rel) {
            self.conflicts.lock().insert(rel.to_string());
        }
        if self.indexes(rel) {
            self.reindex_text(rel, abs, content, hash.clone());
            let change = if created {
                Change::Created
            } else {
                Change::Modified
            };
            self.emit(Event::File {
                path: rel.to_string(),
                change,
                hash: Some(hash.clone()),
                origin: Origin::Ox,
            });
            if new_folder {
                self.emit(Event::Tree);
            }
        }
        Ok(WriteResult {
            path: rel.to_string(),
            hash,
            written: true,
            created,
            notebook: saved_nb,
            content: formatted,
        })
    }

    /// Create a new note; fails if the path exists.
    pub fn create(&self, rel: &str, content: &str) -> Result<WriteResult> {
        let abs = self.check(rel, false)?;
        if abs.exists() {
            return Err(Error::Exists(rel.to_string()));
        }
        self.write(rel, content, None, false)
    }

    pub fn create_folder(&self, rel: &str) -> Result<()> {
        let abs = self.check(rel, false)?;
        if abs.exists() {
            return Err(Error::Exists(rel.to_string()));
        }
        let _g = self.op_lock.lock();
        fs::create_dir_all(&abs)?;
        self.index.write().add_folder(rel);
        self.emit(Event::Tree);
        Ok(())
    }

    /// Save a pasted image (or other file) beside note `note`, where Obsidian would: in the
    /// attachment folder, named `Pasted image YYYYMMDDHHmmss.ext`. Returns where it went and
    /// the shortest link to it from the note.
    pub fn attach(&self, note: &str, ext: &str, bytes: &[u8]) -> Result<AttachResult> {
        let stem = format!("Pasted image {}", Local::now().format("%Y%m%d%H%M%S"));
        self.attach_as(note, &stem, ext, bytes)
    }

    /// Save image files copied in another app (a file manager copies where a file is, not the
    /// picture) as pasted images beside `note`, each under its own extension. Files Ox does not
    /// show as images are left out, by name; nothing is saved if one cannot be read. Not in the
    /// method table: it reads outside the vault, so only the desktop app calls it, with the paths
    /// on the desktop's clipboard.
    pub fn attach_copies(&self, note: &str, files: &[PathBuf]) -> Result<AttachedCopies> {
        let mut images = Vec::new();
        let mut skipped = Vec::new();
        for f in files {
            let name = f
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| f.to_string_lossy().to_string());
            match name.rsplit_once('.') {
                Some((_, ext)) if FileKind::from_path(&name) == FileKind::Image && f.is_file() => {
                    images.push((ext.to_string(), fs::read(f)?));
                }
                _ => skipped.push(name),
            }
        }
        let saved = images
            .iter()
            .map(|(ext, bytes)| self.attach(note, ext, bytes))
            .collect::<Result<_>>()?;
        Ok(AttachedCopies { saved, skipped })
    }

    pub(crate) fn attach_as(
        &self,
        note: &str,
        stem: &str,
        ext: &str,
        bytes: &[u8],
    ) -> Result<AttachResult> {
        let ext = ext.trim_start_matches('.').to_ascii_lowercase();
        if ext.is_empty() || ext.len() > 8 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error::Invalid(format!("invalid file extension {ext:?}")));
        }
        self.check(note, false)?;
        let dir = attachment_dir(&self.config().files.attachment_folder, note);
        let _g = self.op_lock.lock();
        // A name not taken yet: "Pasted image 20261203101500 1.png" after the first, as in Obsidian.
        let (rel, abs) = (0..)
            .map(|n| {
                let name = match n {
                    0 => format!("{stem}.{ext}"),
                    n => format!("{stem} {n}.{ext}"),
                };
                if dir.is_empty() {
                    name
                } else {
                    format!("{dir}/{name}")
                }
            })
            .map(|rel| self.check(&rel, false).map(|abs| (rel, abs)))
            .find(|r| r.as_ref().map_or(true, |(_, abs)| !abs.exists()))
            .expect("an endless range")?;
        let new_folder = !dir.is_empty() && !self.index.read().folders.contains(&dir);
        atomic_write(&abs, bytes)?;
        if self.indexes(&rel)
            && let Some(entry) = load_entry(&rel, &abs)
        {
            self.index.write().insert(entry);
            self.emit(Event::File {
                path: rel.clone(),
                change: Change::Created,
                hash: None,
                origin: Origin::Ox,
            });
            if new_folder {
                self.emit(Event::Tree);
            }
        }
        let link = self.index.read().link_text(&rel, note);
        Ok(AttachResult { path: rel, link })
    }

    /// Rename or move a file or folder and rewrite every link to what moved.
    /// Rename or move a file or folder and rewrite every link to what moved. A paired note's
    /// sidecar moves with it.
    pub fn rename(&self, from: &str, to: &str) -> Result<RenameResult> {
        let side = crate::notebook::sidecar_path(from);
        let moves_sidecar = FileKind::from_path(from) == FileKind::Markdown
            && side != from
            && self.sidecar_of(&side, from);
        let mut r = self.rename_one(from, to)?;
        let new_side = crate::notebook::sidecar_path(to);
        if moves_sidecar
            && !self.root.join(&new_side).exists()
            && let Ok(r2) = self.rename_one(&side, &new_side)
        {
            r.moves.extend(r2.moves);
            r.updated.extend(r2.updated);
            r.skipped.extend(r2.skipped);
            let note = link_name_md(to).to_string();
            let _ = self.update_notebook(&new_side, |nb| nb.set_paired(&note));
        }
        Ok(r)
    }

    fn rename_one(&self, from: &str, to: &str) -> Result<RenameResult> {
        self.move_file(from, to, None)
    }

    /// Move `from` to `to`, rewriting links to it; with `content`, the file arrives with that
    /// content instead of its own (a notebook converted to a note), so nothing ever reads the
    /// old content under the new name.
    fn move_file(&self, from: &str, to: &str, content: Option<&str>) -> Result<RenameResult> {
        let from_abs = self.check(from, false)?;
        let to_abs = self.check(to, false)?;
        if from == to {
            return Ok(RenameResult::default());
        }
        if to.starts_with(&format!("{from}/")) {
            return Err(Error::Invalid(format!("cannot move {from} into itself")));
        }
        let _g = self.op_lock.lock();
        let meta =
            fs::symlink_metadata(&from_abs).map_err(|_| Error::NotFound(from.to_string()))?;
        let case_only = from.to_lowercase() == to.to_lowercase();
        if to_abs.exists() && !case_only {
            return Err(Error::Exists(to.to_string()));
        }
        let is_dir = meta.is_dir();

        // Phase 1: what moves, and which links point at it (old index).
        let (moves, pending, old_folders) = {
            let idx = self.index.read();
            let moves: HashMap<String, String> = if is_dir {
                idx.files_under(from)
                    .map(|e| (e.path.clone(), format!("{to}{}", &e.path[from.len()..])))
                    .collect()
            } else {
                HashMap::from([(from.to_string(), to.to_string())])
            };
            let pending = links::collect(&idx, &moves);
            let prefix = format!("{from}/");
            let old_folders: Vec<String> = idx
                .folders
                .iter()
                .filter(|f| *f == from || f.starts_with(&prefix))
                .cloned()
                .collect();
            (moves, pending, old_folders)
        };
        self.check_moves(from, to, is_dir, &moves, &pending)?;

        if let Some(p) = to_abs.parent() {
            fs::create_dir_all(p)?;
        }
        match content {
            Some(c) if !is_dir => {
                atomic_write(&to_abs, c.as_bytes())?;
                fs::remove_file(&from_abs)?;
            }
            _ => fs::rename(&from_abs, &to_abs)?,
        }
        self.move_conflicts(from, to);

        // Phase 2: re-key the index.
        {
            let mut idx = self.index.write();
            for (old, new) in &moves {
                if let Some(e) = idx.remove(old)
                    && self.indexes(new)
                {
                    idx.insert(e.moved_to(new.clone()));
                }
            }
            if is_dir {
                idx.folders.retain(|f| !old_folders.contains(f));
                for f in &old_folders {
                    idx.add_folder(&format!("{to}{}", &f[from.len()..]));
                }
            }
            if !is_dir
                && !moves.keys().any(|k| idx.files.contains_key(k))
                && !idx.files.contains_key(to)
                && self.indexes(to)
            {
                // A file the index did not know (e.g. hidden by a race): index it now.
                if let Some(e) = load_entry(to, &to_abs) {
                    idx.insert(e);
                }
            }
            idx.add_folder(parent(to));
        }
        let replaced = content.filter(|_| !is_dir).map(|c| {
            let hash = hash_bytes(c.as_bytes());
            self.reindex_text(to, &to_abs, c, hash.clone());
            hash
        });

        // Phase 3: rewrite links (new index).
        let edits = links::finish(&self.index.read(), &moves, &pending);
        let mut result = RenameResult {
            moves: moves.iter().map(|(a, b)| (a.clone(), b.clone())).collect(),
            ..Default::default()
        };
        result.moves.sort();
        for (path, edits) in edits {
            // Links inside a file that arrived with new content were found in its old content.
            if replaced.is_some() && (path == to || path == from) {
                continue;
            }
            let abs = self.root.join(&path);
            let Ok(bytes) = fs::read(&abs) else { continue };
            let indexed = self.index.read().get(&path).and_then(|e| e.hash.clone());
            if indexed.as_deref() != Some(hash_bytes(&bytes).as_str()) {
                result.skipped.push(path);
                continue;
            }
            let Ok(text) = String::from_utf8(bytes) else {
                continue;
            };
            // Link offsets in a notebook are into its text view.
            let nb = if FileKind::from_path(&path) == FileKind::Notebook {
                match Notebook::parse(&text) {
                    Ok(nb) => Some(nb),
                    Err(_) => continue,
                }
            } else {
                None
            };
            let view = nb.as_ref().map(|n| n.view().text);
            let before = view.as_deref().unwrap_or(&text);
            let edited = links::apply_edits(before, &edits);
            if edited != before {
                let updated = match &nb {
                    Some(n) => n.with_view(&edited, None).to_json(),
                    None => edited,
                };
                // Through the guards, as every write is (checked before the move, too).
                let updated = match self.guarded(&path, Some(&text), &updated) {
                    Ok(t) => t.unwrap_or(updated),
                    Err(_) => {
                        result.skipped.push(path);
                        continue;
                    }
                };
                atomic_write(&abs, updated.as_bytes())?;
                let hash = hash_bytes(updated.as_bytes());
                self.reindex_text(&path, &abs, &updated, hash);
                result.updated.push(path);
            }
        }
        self.kernels.renamed(&result.moves);
        self.emit(Event::Renamed {
            moves: result.moves.clone(),
        });
        if let Some(hash) = replaced {
            // Editors that followed the move read the new content.
            self.emit(Event::File {
                path: to.to_string(),
                change: Change::Modified,
                hash: Some(hash),
                origin: Origin::Ox,
            });
        }
        for p in &result.updated {
            let hash = self.index.read().get(p).and_then(|e| e.hash.clone());
            self.emit(Event::File {
                path: p.clone(),
                change: Change::Modified,
                hash,
                origin: Origin::Ox,
            });
        }
        self.emit(Event::Tree);
        Ok(result)
    }

    /// Whether a guard calls the indexed note at `rel` sealed: the word for it ("entry").
    fn sealed_noun(&self, rel: &str) -> Option<&'static str> {
        let note = self.index.read().get(rel)?.note.clone()?;
        self.guards_for(rel)
            .iter()
            .find_map(|g| g.sealed(self, rel, &note))
    }

    /// The rule for renames and moves (OX-143), before anything moves: refused when a link in a
    /// sealed note would change, what it says or what it points at, or when a guard refuses the
    /// rewritten text of a note it covers. `pending` are the links a move could change.
    fn check_moves(
        &self,
        from: &str,
        to: &str,
        is_dir: bool,
        moves: &HashMap<String, String>,
        pending: &[links::Pending],
    ) -> Result<()> {
        if self.guards.read().is_empty() {
            return Ok(());
        }
        // A guard may keep a file where it is (a sealed entry in its logbook).
        for (src, dst) in moves {
            let guards = self.guards_for(src);
            if guards.is_empty() {
                continue;
            }
            let Ok(old) = fs::read_to_string(self.root.join(src)) else {
                continue;
            };
            for g in guards {
                if let Some(r) = g.check_move(self, src, dst, &old) {
                    return Err(Error::Refused(r));
                }
            }
        }
        let guarded: Vec<links::Pending> = pending
            .iter()
            .filter(|p| !self.guards_for(&p.src_old).is_empty())
            .cloned()
            .collect();
        if guarded.is_empty() {
            return Ok(());
        }
        let sim = self.index.read().with_moves(moves);
        let edits = links::finish(&sim, moves, &guarded);
        let src_of = |src_new: &str| {
            guarded
                .iter()
                .find(|p| p.src_new == src_new)
                .map(|p| p.src_old.clone())
                .unwrap_or_default()
        };
        let what = if is_dir {
            format!("\"{from}\"")
        } else {
            format!("\"{}\"", link_name(from))
        };
        let renamed = link_name(from).to_lowercase() != link_name(to).to_lowercase();
        let verb = if renamed { "renamed" } else { "moved" };
        let mut sealed: Vec<String> = Vec::new();
        let mut noun = "note";
        for (src_new, e) in &edits {
            let src = src_of(src_new);
            if let Some(n) = self.sealed_noun(&src) {
                noun = n;
                sealed.push(src);
                continue;
            }
            // Otherwise the guards judge the note as the rename would leave it.
            let Ok(text) = fs::read_to_string(self.root.join(&src)) else {
                continue;
            };
            let after = links::apply_edits(&text, e);
            for g in self.guards_for(src_new) {
                if let Some(r) = g.check_write(self, src_new, Some(&text), &after).refused {
                    return Err(Error::Refused(crate::guard::Refusal {
                        message: format!("{what} can't be {verb}: {}", r.message),
                        ..r
                    }));
                }
            }
        }
        if sealed.is_empty() {
            return Ok(());
        }
        let list = crate::guard::sealed_list(self, noun, &sealed);
        let moved_sealed = self.sealed_noun(from).is_some();
        let message = if sealed.iter().all(|s| moves.contains_key(s)) {
            format!(
                "{what} can't be {verb}: it is a sealed {noun}, and its links by path would change."
            )
        } else if is_dir {
            let file = guarded
                .iter()
                .find(|p| sealed.contains(&p.src_old) && moves.contains_key(&p.target_old))
                .map(|p| link_name(&p.target_old).to_string())
                .unwrap_or_default();
            let verb = if link_name(from) != link_name(to) {
                "renamed"
            } else {
                "moved"
            };
            format!("{what} can't be {verb}: \"{file}\" in it is linked to in {list}.")
        } else if renamed {
            format!(
                "{what} can't be renamed: it is linked to in {list}. To give it another name, add the name to its aliases."
            )
        } else {
            // A move that keeps the name: a nearer file with the same name, or a link by path.
            let other = guarded
                .iter()
                .filter(|p| sealed.contains(&p.src_old))
                .find_map(|p| sim.resolve(&p.link.target, &p.src_new))
                .filter(|o| o != to);
            match other {
                Some(o) => format!(
                    "{what} can't be moved there: it is linked to by name in {list}, and the link would then find \"{o}\" instead."
                ),
                None => format!("{what} can't be moved: it is linked to by its path in {list}."),
            }
        };
        let mut data = serde_json::json!({ "sealed": sealed, "path": from });
        if renamed && !is_dir && !moved_sealed {
            data["alias"] = Value::String(link_name(to).to_string());
        }
        Err(Error::Refused(crate::guard::Refusal {
            code: "sealed",
            message,
            data,
        }))
    }

    /// The rule for trashing (OX-143): refused when a sealed note links to the file, or to a
    /// file in the folder, since the link would point at nothing; and when a guard refuses to
    /// let one of its files go.
    fn check_trash(&self, rel: &str) -> Result<()> {
        if self.guards.read().is_empty() {
            return Ok(());
        }
        let gone: Vec<String> = {
            let idx = self.index.read();
            if idx.files.contains_key(rel) {
                vec![rel.to_string()]
            } else {
                idx.files_under(rel).map(|e| e.path.clone()).collect()
            }
        };
        for p in &gone {
            for g in self.guards_for(p) {
                let text = fs::read_to_string(self.root.join(p)).unwrap_or_default();
                if let Some(r) = g.check_delete(self, p, &text) {
                    return Err(Error::Refused(r));
                }
            }
        }
        let graph = self.link_graph();
        let mut sealed: Vec<String> = Vec::new();
        let mut noun = "note";
        let mut linked = String::new();
        for p in &gone {
            for h in graph.inc.get(p).into_iter().flatten() {
                if gone.contains(&h.path) || sealed.contains(&h.path) {
                    continue;
                }
                if let Some(n) = self.sealed_noun(&h.path) {
                    noun = n;
                    sealed.push(h.path.clone());
                    if linked.is_empty() {
                        linked = link_name(p).to_string();
                    }
                }
            }
        }
        if sealed.is_empty() {
            return Ok(());
        }
        sealed.sort();
        let list = crate::guard::sealed_list(self, noun, &sealed);
        let message = if gone.len() == 1 && gone[0] == rel {
            format!(
                "\"{}\" can't be moved to the trash: it is linked to in {list}. Move it to another folder instead.",
                link_name(rel)
            )
        } else {
            format!(
                "\"{rel}\" can't be moved to the trash: \"{linked}\" in it is linked to in {list}. Move it to another folder instead."
            )
        };
        Err(Error::Refused(crate::guard::Refusal {
            code: "sealed",
            message,
            data: serde_json::json!({ "sealed": sealed, "path": rel }),
        }))
    }

    /// Move a file or folder to the vault's `.trash/` folder. Links to it are left as they are.
    pub fn trash(&self, rel: &str) -> Result<String> {
        self.check_trash(rel)?;
        let side = crate::notebook::sidecar_path(rel);
        let with_sidecar = FileKind::from_path(rel) == FileKind::Markdown
            && side != rel
            && self.sidecar_of(&side, rel);
        let dest = self.trash_one(rel)?;
        if with_sidecar {
            let _ = self.trash_one(&side);
        }
        Ok(dest)
    }

    fn trash_one(&self, rel: &str) -> Result<String> {
        let abs = self.check(rel, false)?;
        self.kernels.shutdown(rel);
        let _g = self.op_lock.lock();
        let meta = fs::symlink_metadata(&abs).map_err(|_| Error::NotFound(rel.to_string()))?;
        let mut dest = format!(".trash/{rel}");
        let mut n = 1;
        while self.root.join(&dest).exists() {
            dest = match rel.rsplit_once('.') {
                Some((stem, ext)) if !meta.is_dir() && !stem.is_empty() => {
                    format!(".trash/{stem} {n}.{ext}")
                }
                _ => format!(".trash/{rel} {n}"),
            };
            n += 1;
        }
        let dest_abs = self.root.join(&dest);
        if let Some(p) = dest_abs.parent() {
            fs::create_dir_all(p)?;
        }
        fs::rename(&abs, &dest_abs)?;
        self.move_conflicts(rel, "");
        let removed = {
            let mut idx = self.index.write();
            if meta.is_dir() {
                idx.remove_folder(rel)
            } else {
                idx.remove(rel).map(|e| vec![e.path]).unwrap_or_default()
            }
        };
        if removed.is_empty() && crate::syncthing::is_conflict(rel) {
            // A conflict copy the index left out: no event tells the Syncthing plugin.
            crate::syncthing::wrote(&self.me, vec![rel.to_string()]);
        }
        for p in removed {
            self.emit(Event::File {
                path: p,
                change: Change::Removed,
                hash: None,
                origin: Origin::Ox,
            });
        }
        self.emit(Event::Tree);
        Ok(dest)
    }

    /// Look over the whole vault for changes the watcher did not report (on Android, where
    /// other apps' changes in shared storage may not reach it, or after the app slept): files
    /// whose size or modification time differ from the index, new files and folders, ones that
    /// are gone, and Ox's own settings files. Applies them as the watcher's events would be, and
    /// returns how many paths changed.
    pub fn rescan(&self) -> usize {
        let (folders, mut files) = walk(&self.root, &self.root);
        let mut changed: Vec<PathBuf> = Vec::new();
        {
            // Conflict copies that came or went, whether or not the index has them.
            let known = self.conflicts.lock().clone();
            let on_disk: BTreeSet<String> = files
                .iter()
                .filter(|(rel, _)| crate::syncthing::is_conflict(rel))
                .map(|(rel, _)| rel.clone())
                .collect();
            changed.extend(
                on_disk
                    .symmetric_difference(&known)
                    .map(|rel| self.root.join(rel)),
            );
            if self.hide_conflicts.load(Ordering::SeqCst) {
                files.retain(|(rel, _)| !on_disk.contains(rel));
            }
        }
        {
            let idx = self.index.read();
            let on_disk: HashSet<&str> = files.iter().map(|(r, _)| r.as_str()).collect();
            for (rel, abs) in &files {
                let same = idx.get(rel).is_some_and(|e| {
                    fs::metadata(abs).is_ok_and(|m| m.len() == e.size && mtime_ms(&m) == e.mtime_ms)
                });
                if !same {
                    changed.push(abs.clone());
                }
            }
            for rel in idx.files.keys() {
                if !on_disk.contains(rel.as_str()) {
                    changed.push(self.root.join(rel));
                }
            }
            let dirs: HashSet<&str> = folders.iter().map(String::as_str).collect();
            for f in &folders {
                if !idx.folders.contains(f) {
                    changed.push(self.root.join(f));
                }
            }
            for f in &idx.folders {
                if !f.is_empty() && !dirs.contains(f.as_str()) {
                    changed.push(self.root.join(f));
                }
            }
        }
        // Settings files are hidden from the index: compare them with when they were last seen.
        {
            let mut seen = self.settings_mtimes.lock();
            for rel in RESCANNED_SETTINGS {
                let m = fs::metadata(self.root.join(rel)).ok().map(|m| mtime_ms(&m));
                if seen.get(*rel) != Some(&m) {
                    if seen.contains_key(*rel) {
                        changed.push(self.root.join(rel));
                    }
                    seen.insert(rel.to_string(), m);
                }
            }
        }
        let n = changed.len();
        if n > 0 {
            self.handle_fs_events(changed);
        }
        n
    }

    /// Update the index from file-system events (absolute paths) and notify listeners.
    pub fn handle_fs_events(&self, paths: impl IntoIterator<Item = PathBuf>) {
        let _g = self.op_lock.lock();
        let mut seen = BTreeSet::new();
        let mut tree = false;
        let mut configs: BTreeSet<&'static str> = BTreeSet::new();
        for abs in paths {
            let Some(rel) = rel_of(&self.root, &abs) else {
                continue;
            };
            if !seen.insert(rel.clone()) {
                continue;
            }
            if self.is_schema_path(&rel) {
                self.reload_schemas();
                configs.insert("schemas");
            }
            if is_hidden(&rel) {
                if rel.contains(".logbook/") {
                    self.logbook_hidden_changed(&rel);
                }
                match rel.as_str() {
                    ".ox/config.toml"
                    | ".obsidian/daily-notes.json"
                    | ".obsidian/templates.json" => {
                        self.reload_config();
                        configs.insert("config");
                        configs.insert("schemas");
                    }
                    crate::tagreg::PATH => {
                        self.reload_tags();
                        configs.insert("tags");
                    }
                    ".ox/keymap.toml" | ".obsidian/hotkeys.json" => {
                        configs.insert("keymap");
                    }
                    ".ox/vimrc" | ".obsidian.vimrc" => {
                        configs.insert("vimrc");
                    }
                    // Outside plugins, but not what they keep, which changes as they run.
                    r if (r == crate::extensions::DIR || r.starts_with(".ox/extensions/"))
                        && !r.rsplit('/').next().unwrap_or("").starts_with("data.json") =>
                    {
                        configs.insert("extensions");
                    }
                    // Another device's reviews arrived (or this one's were written).
                    r if r.starts_with(crate::flashcards::DIR) => {
                        configs.insert("flashcards");
                    }
                    _ => {}
                }
                continue;
            }
            let meta = fs::symlink_metadata(&abs);
            if crate::syncthing::is_conflict(&rel) && !meta.as_ref().is_ok_and(|m| m.is_dir()) {
                // A conflict copy: known whether or not the index takes it.
                if meta.as_ref().is_ok_and(|m| m.is_file()) {
                    self.conflicts.lock().insert(rel.clone());
                } else {
                    self.conflicts.lock().remove(&rel);
                }
                if !self.indexes(&rel) {
                    continue;
                }
            }
            match meta {
                Ok(m) if m.is_dir() => {
                    let known = self.index.read().folders.contains(&rel);
                    let (folders, files) = walk(&self.root, &abs);
                    let mut idx_new = Vec::new();
                    for (frel, fabs) in files {
                        if crate::syncthing::is_conflict(&frel) {
                            self.conflicts.lock().insert(frel.clone());
                            if !self.indexes(&frel) {
                                continue;
                            }
                        }
                        if self.index.read().get(&frel).is_none()
                            && let Some(e) = load_entry(&frel, &fabs)
                        {
                            idx_new.push(e);
                        }
                    }
                    let mut idx = self.index.write();
                    for f in folders {
                        idx.add_folder(&f);
                    }
                    let created: Vec<(String, Option<String>)> = idx_new
                        .iter()
                        .map(|e| (e.path.clone(), e.hash.clone()))
                        .collect();
                    for e in idx_new {
                        idx.insert(e);
                    }
                    drop(idx);
                    for (path, hash) in created {
                        self.emit(Event::File {
                            path,
                            change: Change::Created,
                            hash,
                            origin: Origin::External,
                        });
                    }
                    tree |= !known;
                }
                Ok(m) if m.is_file() => {
                    let (prev_hash, prev_size, prev_mtime, existed) =
                        match self.index.read().get(&rel) {
                            Some(e) => (e.hash.clone(), e.size, e.mtime_ms, true),
                            None => (None, 0, 0, false),
                        };
                    let kind = FileKind::from_path(&rel);
                    if !kind.is_note()
                        && existed
                        && prev_size == m.len()
                        && prev_mtime == mtime_ms(&m)
                    {
                        continue;
                    }
                    let Some(entry) = load_entry(&rel, &abs) else {
                        continue;
                    };
                    if kind.is_note() && existed && entry.hash == prev_hash {
                        continue;
                    }
                    let hash = entry.hash.clone();
                    let new_folder = !parent(&rel).is_empty()
                        && !self.index.read().folders.contains(parent(&rel));
                    self.index.write().insert(entry);
                    let change = if existed {
                        Change::Modified
                    } else {
                        Change::Created
                    };
                    self.emit(Event::File {
                        path: rel,
                        change,
                        hash,
                        origin: Origin::External,
                    });
                    tree |= new_folder;
                }
                _ => {
                    self.move_conflicts(&rel, "");
                    let removed = {
                        let mut idx = self.index.write();
                        if idx.files.contains_key(&rel) {
                            idx.remove(&rel).map(|e| vec![e.path]).unwrap_or_default()
                        } else if idx.folders.contains(&rel) {
                            tree = true;
                            idx.remove_folder(&rel)
                        } else {
                            vec![]
                        }
                    };
                    for p in removed {
                        self.emit(Event::File {
                            path: p,
                            change: Change::Removed,
                            hash: None,
                            origin: Origin::External,
                        });
                    }
                }
            }
        }
        if tree {
            self.emit(Event::Tree);
        }
        for file in configs {
            self.emit(Event::Config { file });
        }
    }

    pub fn today() -> NaiveDate {
        Local::now().date_naive()
    }

    /// Render a template file for a note titled `title` dated `date` at `path` (may be "").
    /// `interactive` leaves `{{cursor}}`, `{{prompt:…}}` and the like for the editor. Questions
    /// a Jinja template asks take their defaults here; see [`Vault::render_template_with`].
    pub fn render_template(
        &self,
        template_path: &str,
        title: &str,
        date: NaiveDate,
        path: &str,
        interactive: bool,
    ) -> Result<String> {
        let out = self.render_template_with(
            template_path,
            title,
            date,
            path,
            interactive,
            &template::Inputs::default(),
        )?;
        Ok(out.text.unwrap_or_default())
    }

    /// Render a template with either engine. An interactive Jinja render that meets
    /// unanswered questions returns them instead of text; `inputs` carries the answers.
    pub fn render_template_with(
        &self,
        template_path: &str,
        title: &str,
        date: NaiveDate,
        path: &str,
        interactive: bool,
        inputs: &template::Inputs,
    ) -> Result<template::Output> {
        let text = self.read(template_path)?.content;
        let cfg = self.config();
        let ctx = template::Ctx {
            title,
            date,
            now: Local::now().naive_local(),
            date_format: &cfg.templates.date_format,
            time_format: &cfg.templates.time_format,
            path,
            interactive,
        };
        template::render_with(template_path, &text, &ctx, inputs, || {
            Arc::new(TemplateLookup(self.arc()))
        })
        .map_err(Error::Invalid)
    }

    /// The template an agent names: a path from `templates()`, or a name or path looked for
    /// where templates are kept (as `{% include %}` looks).
    pub fn find_template(&self, name: &str) -> Option<String> {
        let name = name.trim().trim_start_matches("./").trim_start_matches('/');
        let all = self.templates();
        if let Some(p) = all.iter().find(|p| p.as_str() == name) {
            return Some(p.clone());
        }
        self.template_source(name).map(|(p, _)| p)
    }

    /// A new note at `path` from a template, without the editor (for agents): rendered for
    /// today with the note's title (its file name unless given), the template's questions
    /// answered from `answers` (keyed as the questions say), and those not answered taking their
    /// defaults when `defaults`; otherwise they are returned, and nothing is made. The cursor
    /// marker and the selection are left out.
    pub fn new_from_template(
        &self,
        template_path: &str,
        path: &str,
        title: Option<&str>,
        answers: HashMap<String, String>,
        defaults: bool,
    ) -> Result<FromTemplate> {
        if self.root.join(path).exists() {
            return Err(Error::Exists(path.to_string()));
        }
        let file = path.rsplit('/').next().unwrap_or(path);
        let title = title
            .map(str::to_string)
            .unwrap_or_else(|| crate::index::strip_markdown_ext(file).to_string());
        let text = self.read(template_path)?.content;
        let inputs = template::Inputs {
            clipboard: answers.get("clipboard").cloned(),
            answers: answers.clone(),
            selection: None,
            extra: HashMap::new(),
        };
        let interactive = !crate::jinja::opts_in(&text) || !defaults;
        let out = self.render_template_with(
            template_path,
            &title,
            Self::today(),
            path,
            interactive,
            &inputs,
        )?;
        if !out.questions.is_empty() {
            return Ok(FromTemplate::Questions(out.questions));
        }
        let rendered = out.text.unwrap_or_default();
        let content = if out.engine == "plain" {
            match template::fill_interactive(&rendered, &answers, defaults) {
                Ok(t) => t,
                Err(q) => return Ok(FromTemplate::Questions(q)),
            }
        } else {
            rendered
        };
        Ok(FromTemplate::Created(self.create(path, &content)?))
    }

    /// A template named in another (`{% include "Header" %}`): looked for in the templates
    /// folder (by path, then by name anywhere in it) and in `.ox/templates/`, nowhere else.
    pub fn template_source(&self, name: &str) -> Option<(String, String)> {
        let name = name.trim().trim_start_matches('/');
        if name.is_empty() || name.split('/').any(|s| s == ".." || s == ".") {
            return None;
        }
        let with_md = |p: &str| {
            if p.to_ascii_lowercase().ends_with(".md") {
                vec![p.to_string()]
            } else {
                vec![format!("{p}.md"), p.to_string()]
            }
        };
        let folder = self.config().templates.folder;
        let folder = folder.trim_matches('/');
        let mut cands = Vec::new();
        for dir in [folder, ".ox/templates"] {
            if dir.is_empty() {
                continue;
            }
            let p = match name.strip_prefix(dir).and_then(|r| r.strip_prefix('/')) {
                Some(_) => name.to_string(),
                None => format!("{dir}/{name}"),
            };
            cands.extend(with_md(&p));
        }
        for c in &cands {
            if let Ok(r) = self.read(c) {
                return Some((c.clone(), r.content));
            }
        }
        if folder.is_empty() || name.contains('/') {
            return None;
        }
        let stem = name.strip_suffix(".md").unwrap_or(name).to_lowercase();
        let found = self
            .index()
            .files_under(folder)
            .filter(|e| e.kind == FileKind::Markdown)
            .find(|e| link_name(&e.path).to_lowercase() == stem)
            .map(|e| e.path.clone())?;
        self.read(&found).ok().map(|r| (found, r.content))
    }

    /// The reference library: read the first time it is asked for, then read again (in the
    /// background) when its files change or the settings point elsewhere. None when there is no
    /// library, or it could not be read (see [`Vault::library_status`]).
    pub fn library(&self) -> Option<Arc<crate::library::Library>> {
        let mut st = self.library.lock();
        if st.checked.is_none() {
            self.load_library(&mut st);
            return st.lib.clone();
        }
        let due = st
            .checked
            .is_some_and(|t| t.elapsed() > std::time::Duration::from_secs(3));
        if due && !st.loading {
            st.checked = Some(Instant::now());
            let (src, _) = crate::library::find_source(&self.root, &self.config().citations);
            let stale = src != st.source || st.lib.as_ref().is_some_and(|l| l.changed());
            if stale {
                st.loading = true;
                let v = self.arc();
                std::thread::spawn(move || {
                    let mut st = v.library.lock();
                    v.load_library(&mut st);
                    let count = st.lib.as_ref().map_or(0, |l| l.len());
                    drop(st);
                    v.emit(Event::Library { count });
                });
            }
        }
        st.lib.clone()
    }

    fn load_library(&self, st: &mut LibraryState) {
        let (src, notes) = crate::library::find_source(&self.root, &self.config().citations);
        st.notes = notes;
        st.checked = Some(Instant::now());
        st.loading = false;
        match &src {
            None => {
                st.lib = None;
                st.error = None;
            }
            Some(s) => match crate::library::Library::load(s) {
                Ok(l) => {
                    st.lib = Some(Arc::new(l));
                    st.error = None;
                }
                // Keep what was read before (a copy taken mid-write can fail); say why.
                Err(e) => st.error = Some(e),
            },
        }
        st.source = src;
    }

    /// Read the library again now.
    pub fn reload_library(&self) {
        let count = {
            let mut st = self.library.lock();
            self.load_library(&mut st);
            st.lib.as_ref().map_or(0, |l| l.len())
        };
        self.emit(Event::Library { count });
    }

    /// Where the library comes from, how many references it has, and what went wrong.
    pub fn library_status(&self) -> Value {
        let lib = self.library();
        let st = self.library.lock();
        let cfg = self.config().citations;
        let style = self.cite_style().err();
        serde_json::json!({
            "source": st.source.as_ref().map(|s| s.describe()),
            "count": lib.as_ref().map_or(0, |l| l.len()),
            "error": st.error,
            "notes": st.notes,
            "warnings": lib.as_ref().map(|l| l.warnings.clone()).unwrap_or_default(),
            "style": cfg.style,
            "style_error": style,
            "notes_folder": cfg.notes_folder,
            "note_name": cfg.note_name,
        })
    }

    /// The citation style from the settings (loaded once per setting).
    pub fn cite_style(&self) -> std::result::Result<Arc<crate::library::CiteStyle>, String> {
        let cfg = self.config().citations;
        let mut cache = self.cite_style.lock();
        if let Some((s, l, style)) = cache.as_ref()
            && *s == cfg.style
            && *l == cfg.locale
        {
            return Ok(style.clone());
        }
        let style = Arc::new(crate::library::CiteStyle::load(
            &self.root,
            &cfg.style,
            &cfg.locale,
        )?);
        *cache = Some((cfg.style.clone(), cfg.locale.clone(), style.clone()));
        Ok(style)
    }

    /// The citation key a literature note's name stands for (`@smith2020` → `smith2020`).
    pub fn cite_key_of(&self, name: &str) -> Option<String> {
        let pattern = self.config().citations.note_name;
        let name = name.rsplit('/').next().unwrap_or(name);
        let name = name.strip_suffix(".md").unwrap_or(name);
        let (pre, post) = pattern.split_once("{{citekey}}")?;
        let key = name.strip_prefix(pre)?.strip_suffix(post)?;
        (!key.is_empty()).then(|| key.to_string())
    }

    /// The literature note for a reference: the one there is, or a new one made from the
    /// literature note template. Returns its path and whether it was made.
    pub fn literature_note(&self, key: &str) -> Result<(String, bool)> {
        let lib = self
            .library()
            .ok_or_else(|| Error::Invalid("there is no reference library".into()))?;
        let r = lib
            .get(key)
            .ok_or_else(|| Error::NotFound(format!("@{key} in the library")))?
            .clone();
        if let Some(p) = self.index().resolve_cite(key, "") {
            return Ok((p, false));
        }
        let cfg = self.config();
        let name = cfg.citations.note_name.replace("{{citekey}}", key);
        let folder = cfg.citations.notes_folder.trim_matches('/');
        let path = if folder.is_empty() {
            format!("{name}.md")
        } else {
            format!("{folder}/{name}.md")
        };
        let template = self.literature_template();
        let text = crate::library::fill_note_template(&template, &r);
        let out = self.render_template_text(
            &cfg.citations.note_template,
            &text,
            &name,
            Vault::today(),
            &path,
            &template::Inputs {
                extra: [(
                    "ref".to_string(),
                    serde_json::to_value(&r).unwrap_or_default(),
                )]
                .into_iter()
                .collect(),
                ..Default::default()
            },
        )?;
        self.create(&path, &out)?;
        Ok((path, true))
    }

    /// The literature note template: `[citations] note_template`, else the Citations plugin's.
    fn literature_template(&self) -> String {
        let cfg = self.config().citations;
        if !cfg.note_template.trim().is_empty() {
            let p = config_note_path(&cfg.note_template);
            if let Ok(r) = self.read(&p) {
                return r.content;
            }
        }
        std::fs::read_to_string(
            self.root
                .join(".obsidian/plugins/obsidian-citation-plugin/data.json"),
        )
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| {
            v.get("literatureNoteContentTemplate")?
                .as_str()
                .map(str::to_string)
        })
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| crate::library::DEFAULT_NOTE_TEMPLATE.to_string())
    }

    /// Render a template's text (already read) with either engine, on its own.
    fn render_template_text(
        &self,
        name: &str,
        text: &str,
        title: &str,
        date: NaiveDate,
        path: &str,
        inputs: &template::Inputs,
    ) -> Result<String> {
        let cfg = self.config();
        let ctx = template::Ctx {
            title,
            date,
            now: Local::now().naive_local(),
            date_format: &cfg.templates.date_format,
            time_format: &cfg.templates.time_format,
            path,
            interactive: false,
        };
        let name = if name.is_empty() {
            "literature note template"
        } else {
            name
        };
        template::render_with(name, text, &ctx, inputs, || {
            Arc::new(TemplateLookup(self.arc()))
        })
        .map(|o| o.text.unwrap_or_default())
        .map_err(Error::Invalid)
    }

    /// Template notes: `.ox/templates/` and the configured templates folder.
    pub fn templates(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(self.root.join(".ox/templates")) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.ends_with(".md") && !name.starts_with('.') {
                    out.push(format!(".ox/templates/{name}"));
                }
            }
        }
        let folder = self.config().templates.folder;
        if !folder.is_empty() {
            out.extend(
                self.index()
                    .files_under(&folder)
                    .filter(|e| e.kind == FileKind::Markdown)
                    .map(|e| e.path.clone()),
            );
        }
        out.sort();
        out
    }

    /// Open (creating from the template if needed) the daily note for `date`.
    pub fn daily_open(&self, date: NaiveDate) -> Result<(String, bool)> {
        let cfg = self.config();
        let path = daily::path_for(&cfg.daily, date);
        if self.root.join(&path).exists() {
            return Ok((path, false));
        }
        let content = if cfg.daily.template.is_empty() {
            String::new()
        } else {
            match self.render_template(&cfg.daily.template, link_name(&path), date, &path, false) {
                Ok(t) => t,
                Err(Error::NotFound(_)) => String::new(),
                Err(e) => return Err(e),
            }
        };
        self.create(&path, &content)?;
        Ok((path, true))
    }

    /// The vimrc: `.ox/vimrc`, else `.obsidian.vimrc` (or the name the Obsidian plugin uses).
    pub fn vimrc(&self) -> Option<(String, String)> {
        let mut names = vec![".ox/vimrc".to_string(), ".obsidian.vimrc".to_string()];
        if let Ok(t) = fs::read_to_string(
            self.root
                .join(".obsidian/plugins/obsidian-vimrc-support/data.json"),
        ) && let Some(n) = serde_json::from_str::<serde_json::Value>(&t)
            .ok()
            .and_then(|v| v.get("vimrcFileName")?.as_str().map(str::to_string))
        {
            names.push(n);
        }
        names
            .into_iter()
            .find_map(|n| fs::read_to_string(self.root.join(&n)).ok().map(|t| (n, t)))
    }
}

/// The vault as Jinja templates see it: notes from the index, and tasks and queries run as
/// the editor's blocks run them (through `rpc::dispatch`).
struct TemplateLookup(Arc<Vault>);

impl crate::jinja::Lookup for TemplateLookup {
    fn template(&self, name: &str) -> Option<(String, String)> {
        self.0.template_source(name)
    }

    fn resolve(&self, target: &str, from: &str) -> Option<String> {
        self.0.index().resolve(target, from)
    }

    fn meta(&self, path: &str) -> Option<Value> {
        let idx = self.0.index();
        let n = idx.get(path)?.note.clone()?;
        Some(serde_json::json!({
            "title": n.title, "frontmatter": n.frontmatter, "headings": n.headings,
            "tags": n.tags, "aliases": n.aliases,
        }))
    }

    fn text(&self, path: &str) -> Option<String> {
        self.0.read(path).ok().map(|r| r.content)
    }

    fn files(&self, folder: Option<&str>, tag: Option<&str>) -> Vec<String> {
        let idx = self.0.index();
        let tag = tag.map(str::to_lowercase);
        let has_tag = |e: &FileEntry| match &tag {
            None => true,
            Some(t) => e.note.as_ref().is_some_and(|n| {
                n.tags.iter().any(|x| {
                    let x = x.to_lowercase();
                    x == *t || x.starts_with(&format!("{t}/"))
                })
            }),
        };
        let notes: Box<dyn Iterator<Item = &FileEntry>> = match folder {
            Some(f) if !f.is_empty() => Box::new(idx.files_under(f)),
            _ => Box::new(idx.files.values()),
        };
        notes
            .filter(|e| e.kind == FileKind::Markdown && has_tag(e))
            .map(|e| e.path.clone())
            .collect()
    }

    fn tasks(&self, query: &str, from: &str) -> std::result::Result<Value, String> {
        crate::rpc::dispatch(
            &self.0,
            "tasks.query",
            serde_json::json!({ "query": query, "path": from }),
        )
        .map_err(|e| e.message)
    }

    fn events(&self, day: NaiveDate) -> Vec<Value> {
        let cfg = self.0.config();
        let idx = self.0.index();
        crate::events::list(&idx, &cfg, day, day)
            .into_iter()
            .map(|e| {
                serde_json::json!({
                    "title": crate::events::without_tags(&e.title),
                    "start": e.start,
                    "end": e.end,
                    "date": e.date,
                    "end_date": e.end_date,
                    "all_day": e.all_day,
                    // Time for a task, or a day that began before this one, is no meeting.
                    "notes": e.wants_notes && e.task.is_none() && e.day == day,
                    "tags": e.tags,
                    "path": e.path,
                    "line": e.line,
                    "location": e.location,
                    "calendar": e.calendar.map(|c| c.name),
                })
            })
            .collect()
    }

    /// The calendar's working day, in the timeline plugin's settings.
    fn working_day(&self) -> crate::template::WorkingDay {
        let cfg = self.0.config();
        let usual = crate::template::WorkingDay::default();
        let time = |k: &str, or: u32| {
            cfg.plugins
                .get("timeline")
                .and_then(|t| t.get(k)?.as_str())
                .and_then(crate::events::parse_time)
                .unwrap_or(or)
        };
        let (from, to) = (time("work_start", usual.from), time("work_end", usual.to));
        crate::template::WorkingDay {
            from,
            // As the calendar has it.
            to: if to > from { to } else { 1440 },
            length: crate::timeline::Settings::from_config(&cfg).0.event_minutes,
        }
    }

    fn query(&self, query: &str, from: &str) -> std::result::Result<Value, String> {
        crate::rpc::dispatch(
            &self.0,
            "query.run",
            serde_json::json!({ "query": query, "path": from }),
        )
        .map_err(|e| e.message)
    }

    fn link(&self, path: &str) -> String {
        // The name alone, unless another note has it too.
        let name = link_name(path);
        if self.0.index().paths_named(name).len() > 1 {
            format!("[[{}]]", path.strip_suffix(".md").unwrap_or(path))
        } else {
            format!("[[{name}]]")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, Arc<Vault>) {
        let dir = tempfile::tempdir().unwrap();
        for (p, t) in files {
            let abs = dir.path().join(p);
            fs::create_dir_all(abs.parent().unwrap()).unwrap();
            fs::write(abs, t).unwrap();
        }
        let v = Vault::open(dir.path()).unwrap();
        (dir, v)
    }

    #[test]
    fn the_library_is_read_in_the_background_only_by_an_ox_that_stays_open() {
        // A one-shot command opens the vault and never starts reading the library: a read
        // still going when it ends would leave a copy of the Zotero database behind.
        let (_d, v) = vault(&[
            ("refs.json", "[]"),
            (
                ".ox/config.toml",
                "[citations]\nlibrary = \"refs.json\"\nzotero = \"off\"\n",
            ),
        ]);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(v.library.lock().checked.is_none());
        // An Ox that stays open reads it at once.
        v.start_background();
        let start = Instant::now();
        while v.library.lock().checked.is_none() {
            assert!(start.elapsed().as_secs() < 5, "the library was never read");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn scan_skips_hidden() {
        let (_d, v) = vault(&[
            ("a.md", "# A"),
            (".obsidian/x.md", ""),
            ("sub/.hidden.md", ""),
            ("sub/b.html", "<h1>B</h1>"),
            ("img.png", "x"),
        ]);
        let idx = v.index();
        let paths: Vec<_> = idx.files.keys().cloned().collect();
        assert_eq!(paths, vec!["a.md", "img.png", "sub/b.html"]);
        assert_eq!(idx.note_count(), 2);
    }

    #[test]
    fn attachment_folders() {
        assert_eq!(attachment_dir("/", "a/b/Note.md"), "");
        assert_eq!(attachment_dir("", "a/Note.md"), "");
        assert_eq!(attachment_dir("./", "a/b/Note.md"), "a/b");
        assert_eq!(attachment_dir(".", "a/Note.md"), "a");
        assert_eq!(attachment_dir("./", "Note.md"), "");
        assert_eq!(attachment_dir("./assets/", "a/Note.md"), "a/assets");
        assert_eq!(attachment_dir("Images/", "a/Note.md"), "Images");
        assert_eq!(attachment_dir("/Images", "a/Note.md"), "Images");
        assert_eq!(
            attachment_dir("./../../..", "a/Note.md"),
            "",
            "not above the root"
        );
    }

    #[test]
    fn pasted_images_are_saved_beside_the_note() {
        let (d, v) = vault(&[
            ("Notes/Day.md", "# Day\n"),
            (".obsidian/app.json", r#"{"attachmentFolderPath":"./"}"#),
        ]);
        let events = Arc::new(StdMutex::new(Vec::<String>::new()));
        let ev = events.clone();
        v.subscribe(move |e| {
            if let Event::File { path, change, .. } = e {
                ev.lock().unwrap().push(format!("{path} {change:?}"));
            }
        });
        let png = b"\x89PNG\r\n\x1a\n\0\0";
        let r = v
            .attach_as("Notes/Day.md", "Pasted image 20261203101500", "PNG", png)
            .unwrap();
        assert_eq!(r.path, "Notes/Pasted image 20261203101500.png");
        assert_eq!(r.link, "Pasted image 20261203101500.png");
        assert_eq!(fs::read(d.path().join(&r.path)).unwrap(), png);
        assert!(v.index().get(&r.path).is_some(), "indexed at once");
        // The same second again: a number on the end, as Obsidian does.
        let r2 = v
            .attach_as("Notes/Day.md", "Pasted image 20261203101500", "png", b"two")
            .unwrap();
        assert_eq!(r2.path, "Notes/Pasted image 20261203101500 1.png");
        assert_eq!(fs::read(d.path().join(&r.path)).unwrap(), png, "untouched");
        let evs = events.lock().unwrap().clone();
        assert_eq!(
            evs,
            vec![
                "Notes/Pasted image 20261203101500.png Created",
                "Notes/Pasted image 20261203101500 1.png Created"
            ]
        );
        // The name of the day.
        let r3 = v.attach("Notes/Day.md", "jpg", b"three").unwrap();
        let name = r3.path.strip_prefix("Notes/Pasted image ").unwrap();
        assert!(name.ends_with(".jpg") && name[..14].bytes().all(|b| b.is_ascii_digit()));
        // Through the method table, as the editor sends it.
        let r4 = crate::rpc::dispatch(
            &v,
            "file.attach",
            serde_json::json!({ "note": "Notes/Day.md", "ext": "webp", "data": "UklGRg==" }),
        )
        .unwrap();
        let p4 = r4["path"].as_str().unwrap();
        assert!(
            p4.starts_with("Notes/Pasted image ") && p4.ends_with(".webp"),
            "{r4}"
        );
        assert_eq!(fs::read(d.path().join(p4)).unwrap(), b"RIFF");
        assert_eq!(r4["link"].as_str(), p4.strip_prefix("Notes/"));
        let bad = serde_json::json!({ "note": "Notes/Day.md", "ext": "png", "data": "%%" });
        assert!(crate::rpc::dispatch(&v, "file.attach", bad).is_err());
        // Not a file type, nor a hidden note.
        assert!(v.attach("Notes/Day.md", "p/ng", b"x").is_err());
        assert!(v.attach("Notes/Day.md", "", b"x").is_err());
        assert!(v.attach(".obsidian/x.md", "png", b"x").is_err());
    }

    #[test]
    fn copied_image_files_are_pasted_as_images() {
        let (d, v) = vault(&[
            ("Notes/Day.md", "# Day\n"),
            (".obsidian/app.json", r#"{"attachmentFolderPath":"./"}"#),
        ]);
        // Copied in a file manager, from outside the vault.
        let away = tempfile::tempdir().unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let p = away.path().join(name);
            fs::write(&p, bytes).unwrap();
            p
        };
        let photo = file("Cat photo.JPG", b"\xff\xd8\xff photo");
        let drawing = file("diagram.svg", b"<svg/>");
        let pdf = file("notes.pdf", b"%PDF");
        let folder = away.path().join("Pictures");
        fs::create_dir(&folder).unwrap();
        let gone = away.path().join("gone.png");
        let r = v
            .attach_copies("Notes/Day.md", &[photo, pdf, drawing, folder, gone])
            .unwrap();
        let paths: Vec<&str> = r.saved.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(paths.len(), 2, "{r:?}");
        assert!(paths[0].starts_with("Notes/Pasted image ") && paths[0].ends_with(".jpg"));
        assert!(paths[1].starts_with("Notes/Pasted image ") && paths[1].ends_with(".svg"));
        assert_eq!(
            fs::read(d.path().join(paths[0])).unwrap(),
            b"\xff\xd8\xff photo"
        );
        assert_eq!(fs::read(d.path().join(paths[1])).unwrap(), b"<svg/>");
        assert_eq!(r.saved[0].link, paths[0].strip_prefix("Notes/").unwrap());
        assert_eq!(r.skipped, vec!["notes.pdf", "Pictures", "gone.png"]);
        // Not a method: a client of `ox serve` may not have the server read outside the vault.
        let p = serde_json::json!({ "note": "Notes/Day.md", "files": ["/etc/hostname"] });
        assert!(crate::rpc::dispatch(&v, "file.attach_copies", p).is_err());
    }

    #[test]
    fn pasted_images_can_go_in_a_new_folder() {
        let (d, v) = vault(&[
            ("Day.md", "# Day\n"),
            ("Old/Pasted image 1.png", "x"),
            (
                ".obsidian/app.json",
                r#"{"attachmentFolderPath":"Attachments"}"#,
            ),
        ]);
        let tree = Arc::new(StdMutex::new(0));
        let t = tree.clone();
        v.subscribe(move |e| {
            if matches!(e, Event::Tree) {
                *t.lock().unwrap() += 1;
            }
        });
        let r = v
            .attach_as("Day.md", "Pasted image 1", "png", b"new")
            .unwrap();
        assert_eq!(r.path, "Attachments/Pasted image 1.png");
        // Another file has its name, so the link says which.
        assert_eq!(r.link, "Attachments/Pasted image 1.png");
        assert!(d.path().join("Attachments/Pasted image 1.png").is_file());
        assert!(v.index().folders.contains("Attachments"));
        assert_eq!(
            *tree.lock().unwrap(),
            1,
            "the file tree hears of the new folder"
        );
    }

    #[test]
    fn rescan_finds_what_the_watcher_missed() {
        let (d, v) = vault(&[("a.md", "# A\n"), ("gone.md", "x"), ("sub/b.md", "# B\n")]);
        let events = Arc::new(StdMutex::new(Vec::<String>::new()));
        let ev = events.clone();
        v.subscribe(move |e| {
            let s = match e {
                Event::File { path, change, .. } => format!("{path} {change:?}"),
                Event::Config { .. } => "config".into(),
                Event::Tree => "tree".into(),
                _ => return,
            };
            ev.lock().unwrap().push(s);
        });
        assert_eq!(v.rescan(), 0, "nothing changed");
        // Another app changes the folder while Ox is not watching.
        fs::write(
            d.path().join("a.md"),
            "# A\n\nMore, from the phone's sync.\n",
        )
        .unwrap();
        fs::remove_file(d.path().join("gone.md")).unwrap();
        fs::create_dir_all(d.path().join("new")).unwrap();
        fs::write(d.path().join("new/c.md"), "# C [[a]]\n").unwrap();
        fs::create_dir_all(d.path().join(".ox")).unwrap();
        fs::write(d.path().join(".ox/config.toml"), "[editor]\nvim = false\n").unwrap();
        assert!(v.rescan() >= 4);
        let evs = events.lock().unwrap().clone();
        assert!(evs.contains(&"a.md Modified".to_string()), "{evs:?}");
        assert!(evs.contains(&"gone.md Removed".to_string()), "{evs:?}");
        assert!(evs.contains(&"new/c.md Created".to_string()), "{evs:?}");
        assert!(evs.contains(&"config".to_string()), "{evs:?}");
        let idx = v.index();
        assert!(idx.get("gone.md").is_none() && idx.get("new/c.md").is_some());
        assert!(idx.folders.contains("new"));
        drop(idx);
        assert!(!v.config().editor.vim, "the settings were read again");
        assert_eq!(v.rescan(), 0, "and then nothing more");
    }

    #[test]
    fn a_device_keeps_its_own_editor_settings_and_layout() {
        let (d, v) = vault(&[
            ("a.md", "# A"),
            (
                ".ox/config.toml",
                "[editor]\nvim = true\nline_numbers = true\n\n[daily]\nfolder = \"Daily\"\n",
            ),
            (".ox/workspace.json", "{\"panes\": \"the desktop's\"}\n"),
        ]);
        let device = tempfile::tempdir().unwrap();
        std::fs::write(
            device.path().join("config.toml"),
            "[editor]\nvim = false\n\n[daily]\nfolder = \"Ignored\"\n",
        )
        .unwrap();
        v.set_device_dir(Some(device.path().to_path_buf()));
        let c = v.config();
        assert!(!c.editor.vim, "the device's own editor settings");
        assert!(
            c.editor.line_numbers,
            "the vault's where the device has none"
        );
        assert_eq!(
            c.daily.folder, "Daily",
            "only editor and appearance are per device"
        );
        let call = |m: &str, p: serde_json::Value| crate::rpc::dispatch(&v, m, p).unwrap();
        // The device starts with a layout of its own, not the desktop's.
        assert_eq!(
            call("vault.info", serde_json::json!({}))["workspace"],
            serde_json::Value::Null
        );
        call(
            "workspace.save",
            serde_json::json!({ "workspace": { "panes": "the phone's" } }),
        );
        assert_eq!(
            call("vault.info", serde_json::json!({}))["workspace"]["panes"],
            "the phone's"
        );
        assert!(
            fs::read_to_string(d.path().join(".ox/workspace.json"))
                .unwrap()
                .contains("desktop")
        );
        // Settings: the editor's go to the device, the rest to the vault.
        call(
            "config.set",
            serde_json::json!({ "values": { "editor.tab_size": 2, "daily.folder": "Journal" } }),
        );
        let dev = fs::read_to_string(device.path().join("config.toml")).unwrap();
        let shared = fs::read_to_string(d.path().join(".ox/config.toml")).unwrap();
        assert!(
            dev.contains("tab_size = 2") && !shared.contains("tab_size"),
            "{dev}\n---\n{shared}"
        );
        assert!(shared.contains("folder = \"Journal\""));
        assert_eq!(v.config().editor.tab_size, 2);
        assert_eq!(v.config().daily.folder, "Journal");
    }

    #[test]
    fn write_conflicts_and_identical_bytes() {
        let (d, v) = vault(&[("a.md", "one")]);
        let r = v.read("a.md").unwrap();
        let w = v.write("a.md", "one", Some(&r.hash), false).unwrap();
        assert!(!w.written);
        let w = v.write("a.md", "two", Some(&r.hash), false).unwrap();
        assert!(w.written);
        fs::write(d.path().join("a.md"), "external").unwrap();
        let e = v.write("a.md", "three", Some(&w.hash), false).unwrap_err();
        assert_eq!(e.code(), "conflict");
        v.write("a.md", "three", Some(&w.hash), true).unwrap();
        assert_eq!(fs::read_to_string(d.path().join("a.md")).unwrap(), "three");
        assert!(v.check("../x.md", false).is_err());
        assert!(v.check(".obsidian/app.json", true).is_err());
        assert!(v.check(".ox/keymap.toml", true).is_ok());
        assert!(v.write(".git/config", "x", None, false).is_err());
    }

    #[test]
    fn rename_rewrites_links_and_emits() {
        let (d, v) = vault(&[
            ("A.md", "[[B]] and [b](B.md)"),
            ("B.md", "[[A]]"),
            ("dir/C.md", "[[dir/D]] [a](../A.md)"),
            ("dir/D.md", ""),
        ]);
        let events = Arc::new(StdMutex::new(Vec::new()));
        let ev = events.clone();
        v.subscribe(move |e| ev.lock().unwrap().push(format!("{e:?}")));
        let r = v.rename("B.md", "sub/Bee.md").unwrap();
        assert_eq!(r.updated, vec!["A.md"]);
        assert_eq!(
            fs::read_to_string(d.path().join("A.md")).unwrap(),
            "[[Bee]] and [b](sub/Bee.md)"
        );
        assert!(v.index().get("sub/Bee.md").is_some());
        let r = v.rename("dir", "archive/dir").unwrap();
        assert_eq!(r.updated, vec!["archive/dir/C.md"]);
        assert_eq!(
            fs::read_to_string(d.path().join("archive/dir/C.md")).unwrap(),
            "[[dir/D]] [a](../../A.md)"
        );
        assert!(v.index().folders.contains("archive/dir"));
        assert!(!v.index().folders.contains("dir"));
        assert!(events.lock().unwrap().iter().any(|e| e.contains("Renamed")));
        assert_eq!(v.rename("A.md", "sub/Bee.md").unwrap_err().code(), "exists");
    }

    #[test]
    fn trash_and_fs_events() {
        let (d, v) = vault(&[("A.md", "x"), ("f/B.md", "y")]);
        let t = v.trash("A.md").unwrap();
        assert_eq!(t, ".trash/A.md");
        assert!(d.path().join(".trash/A.md").exists());
        assert!(v.index().get("A.md").is_none());
        fs::write(d.path().join("A.md"), "new").unwrap();
        assert_eq!(v.trash("A.md").unwrap(), ".trash/A 1.md");

        let events = Arc::new(StdMutex::new(Vec::new()));
        let ev = events.clone();
        v.subscribe(move |e| ev.lock().unwrap().push(serde_json::to_string(e).unwrap()));
        fs::write(d.path().join("f/B.md"), "changed [[X]]").unwrap();
        fs::write(d.path().join("New.md"), "n").unwrap();
        fs::remove_dir_all(d.path().join("f")).unwrap();
        v.handle_fs_events([
            d.path().join("New.md"),
            d.path().join("f"),
            d.path().join(".ox/keymap.toml"),
        ]);
        let ev = events.lock().unwrap().join("\n");
        assert!(ev.contains(r#""path":"New.md","change":"created""#), "{ev}");
        assert!(ev.contains(r#""path":"f/B.md","change":"removed""#), "{ev}");
        assert!(ev.contains(r#""type":"config","file":"keymap""#), "{ev}");
        assert!(v.index().get("New.md").is_some());
        // Our own write produces no external event when the watcher reports it.
        events.lock().unwrap().clear();
        v.write("New.md", "mine", None, false).unwrap();
        v.handle_fs_events([d.path().join("New.md")]);
        let ev = events.lock().unwrap().join("\n");
        assert!(
            ev.contains(r#""origin":"ox""#) && !ev.contains("external"),
            "{ev}"
        );
    }

    #[test]
    fn daily_from_template() {
        let (d, v) = vault(&[
            (
                ".obsidian/daily-notes.json",
                r#"{"folder":"Daily","template":"T/Daily"}"#,
            ),
            (
                "T/Daily.md",
                "# {{title}}\ndate: {{date}}\nprev: [[{{date-1d}}]]",
            ),
        ]);
        let date = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let (p, created) = v.daily_open(date).unwrap();
        assert_eq!((p.as_str(), created), ("Daily/2026-11-26.md", true));
        assert_eq!(
            fs::read_to_string(d.path().join(&p)).unwrap(),
            "# 2026-11-26\ndate: 2026-11-26\nprev: [[2026-11-25]]"
        );
        assert!(!v.daily_open(date).unwrap().1);
    }

    #[test]
    fn citations_from_the_library() {
        use serde_json::json;
        let refs = r#"[
          { "id": "smith2020", "type": "article-journal", "title": "Deep \"learning\" for proteins",
            "author": [{ "family": "Smith", "given": "Ann" }, { "family": "Jones", "given": "Bo" }],
            "issued": { "date-parts": [[2020]] }, "container-title": "Nature", "DOI": "10.1000/xyz" },
          { "id": "doe2021", "type": "book", "title": "A book", "author": [{ "family": "Doe", "given": "Cy" }],
            "issued": { "date-parts": [[2021]] }, "publisher": "MIT Press", "abstract": "All about it." }
        ]"#;
        let (d, v) = vault(&[
            (
                ".ox/config.toml",
                "[citations]\nlibrary = \"refs.json\"\nnotes_folder = \"Literature\"\nnote_template = \"T/Lit\"\n",
            ),
            ("refs.json", refs),
            (
                "T/Lit.md",
                "---\ntitle: \"{{title}}\"\nauthors: {{authorString}}\nmade: {{date}}\n---\n# {{title}}\n{{abstract}} {{unknown}}\n",
            ),
            ("Literature/@smith2020.md", "# Smith\n"),
            (
                "Essay.md",
                "# Essay\nAs shown [@smith2020, p. 3]. See [[@doe2021]] and [[@doe2021|The book]].\n\n[bibliography]\n",
            ),
            ("Other.md", "Mail [me@example.com] and `[@smith2020]`.\n"),
        ]);
        let st = v.library_status();
        assert_eq!(st["count"], 2, "{st}");
        assert!(st["source"].as_str().unwrap().ends_with("refs.json"));
        // A citation is a link to the literature note: backlinks, the graph and queries see it.
        let bl = crate::rpc::dispatch(
            &v,
            "links.backlinks",
            json!({ "path": "Literature/@smith2020.md" }),
        )
        .unwrap();
        assert_eq!(bl.as_array().unwrap().len(), 1, "{bl}");
        assert_eq!(bl[0]["path"], "Essay.md");
        assert_eq!(bl[0]["items"][0]["ranges"], json!([[10, 20]]));
        let q = crate::rpc::dispatch(
            &v,
            "query.run",
            json!({ "query": "LIST FROM [[@smith2020]]" }),
        )
        .unwrap();
        assert_eq!(q["count"], 1, "{q}");
        // Completing `[[@do` offers the reference, which has no note yet.
        let c = crate::rpc::dispatch(
            &v,
            "links.complete",
            json!({ "q": "@do", "from": "Essay.md" }),
        )
        .unwrap();
        assert_eq!(
            (c[0]["kind"].as_str(), c[0]["link"].as_str()),
            (Some("reference"), Some("@doe2021"))
        );
        assert_eq!(c[0]["detail"], "Doe 2021 · A book");
        // Rendering what a note cites, in order.
        let r = crate::rpc::dispatch(
            &v,
            "cite.render",
            json!({ "groups": ["[@smith2020, p. 3]", "[@doe2021]", "[@nobody]"] }),
        )
        .unwrap();
        assert_eq!(r["citations"][0]["text"], "(Smith & Jones, 2020, p. 3)");
        assert_eq!(r["citations"][1]["text"], "(Doe, 2021)");
        assert!(r["citations"][2].is_null());
        assert_eq!(r["unknown"], json!(["nobody"]));
        // A literature note from the template: the reference's variables, then Ox's.
        let (p, made) = v.literature_note("doe2021").unwrap();
        assert_eq!((p.as_str(), made), ("Literature/@doe2021.md", true));
        let today = Vault::today().format("%Y-%m-%d").to_string();
        assert_eq!(
            fs::read_to_string(d.path().join(&p)).unwrap(),
            format!(
                "---\ntitle: \"A book\"\nauthors: Cy Doe\nmade: {today}\n---\n# A book\nAll about it. {{{{unknown}}}}\n"
            )
        );
        assert_eq!(
            v.literature_note("smith2020").unwrap(),
            ("Literature/@smith2020.md".into(), false)
        );
        assert!(v.literature_note("nobody").is_err());
        let (p, _) = {
            // Quotes in a title are escaped inside a quoted YAML value.
            v.trash("Literature/@smith2020.md").unwrap();
            v.literature_note("smith2020").unwrap()
        };
        assert!(
            fs::read_to_string(d.path().join(&p))
                .unwrap()
                .starts_with("---\ntitle: \"Deep \\\"learning\\\" for proteins\"\n")
        );
        // HTML export: formatted citations, the bibliography at its marker.
        let opts = crate::export::Options::default();
        let html = crate::export::render(&v, "Essay.md", crate::export::Format::Html, &opts)
            .unwrap()
            .text;
        assert!(
            html.contains(">(Smith &amp; Jones, 2020, p. 3)</span>"),
            "{html}"
        );
        assert!(
            html.contains(
                "The book <span class=\"citation\" data-cites=\"doe2021\">(Doe, 2021)</span>"
            ),
            "{html}"
        );
        assert!(
            html.contains("<div class=\"references\">") && !html.contains("[bibliography]"),
            "{html}"
        );
        assert!(html.contains("<i>A book</i>"), "{html}");
        // Markdown export: Pandoc citations, and the references beside it.
        let md_opts = crate::export::Options {
            frontmatter: true,
            ..Default::default()
        };
        let md = crate::export::render(&v, "Essay.md", crate::export::Format::Gfm, &md_opts)
            .unwrap()
            .text;
        assert!(
            md.starts_with("---\nbibliography: \"Essay.json\"\n---\n"),
            "{md}"
        );
        assert!(
            md.contains("As shown [@smith2020, p. 3]. See [@doe2021] and The book [@doe2021]."),
            "{md}"
        );
        let out = d.path().join("out/Essay.md");
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        let refs_file = crate::export::save_references(&v, &out, crate::export::Format::Gfm, &md)
            .unwrap()
            .unwrap();
        let written: Value = serde_json::from_str(&fs::read_to_string(refs_file).unwrap()).unwrap();
        assert_eq!(written.as_array().unwrap().len(), 2);
        let plain = crate::export::Options {
            citations: false,
            ..Default::default()
        };
        let md = crate::export::render(&v, "Essay.md", crate::export::Format::Gfm, &plain)
            .unwrap()
            .text;
        // Without citations, a link to a literature note stays a link.
        assert!(
            md.contains(
                "See [@doe2021](Literature/@doe2021.md) and [The book](Literature/@doe2021.md)."
            ),
            "{md}"
        );
        // Agents find references, and get one by key.
        let found =
            crate::mcp::call_tool_text(&v, "find_reference", &json!({ "query": "proteins" }))
                .unwrap();
        assert!(found.starts_with("@smith2020 — Smith & Jones 2020 · Deep \"learning\" for proteins. Nature (literature note: Literature/@smith2020.md)"), "{found}");
        let got =
            crate::mcp::call_tool_text(&v, "get_reference", &json!({ "key": "@doe2021" })).unwrap();
        assert!(
            got.contains("Publisher: MIT Press")
                && got.contains("Reference (apa): Doe, C. (2021). A book. MIT Press.")
                && got.contains("Abstract: All about it."),
            "{got}"
        );
        assert!(
            crate::mcp::call_tool_text(&v, "get_reference", &json!({ "key": "nope" })).is_err()
        );
    }

    #[test]
    fn jinja_templates_read_the_vault() {
        let daily = "---\nox-template: jinja\ntags: [daily]\n---\n# {{ title }}\n{% include \"Header\" %}\n{% set due = tasks(\"not done\\ndue before tomorrow\") %}\n{% if due %}\n## Due\n{% for t in due %}\n- {{ t.link }} {{ t.description }}\n{% endfor %}\n{% endif %}\n## Projects\n{% for n in files(\"Projects\") %}\n- {{ n }}: {{ n.status | default(\"?\") }}\n{% endfor %}\n{% for r in query(\"LIST FROM \\\"People\\\"\") %}\n- {{ r.file.name }}\n{% endfor %}\nLead: {{ note(\"Alpha\").frontmatter.lead }}\n";
        let (d, v) = vault(&[
            (
                ".obsidian/daily-notes.json",
                r#"{"folder":"Daily","template":"T/Daily"}"#,
            ),
            (".obsidian/templates.json", r#"{"folder":"T"}"#),
            ("T/Daily.md", daily),
            ("T/Parts/Header.md", "Made {{date:dddd}}.\n"),
            ("T/Broken.md", "---\nox-template: jinja\n---\n{% if %}\n"),
            (
                "T/Sneaky.md",
                "---\nox-template: jinja\n---\n{% include \"../Secret\" %}\n",
            ),
            ("Secret.md", "secret\n"),
            (
                "Projects/Alpha.md",
                "---\nstatus: active\nlead: Ann\n---\n# Alpha\n- [ ] Write the report 📅 2026-11-26\n- [ ] Later 📅 2099-12-30\n",
            ),
            ("Projects/Beta.md", "# Beta\n"),
            ("People/Ann.md", "---\ntags: [person]\n---\n"),
        ]);
        let date = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let (p, created) = v.daily_open(date).unwrap();
        assert!(created);
        assert_eq!(
            fs::read_to_string(d.path().join(&p)).unwrap(),
            "---\ntags: [daily]\n---\n# 2026-11-26\nMade Thursday.\n## Due\n- [[Alpha]] Write the report\n## Projects\n- [[Alpha]]: active\n- [[Beta]]: ?\n- Ann\nLead: Ann\n"
        );
        // A broken template names itself and its line, and makes no note.
        let e = v
            .render_template("T/Broken.md", "X", date, "X.md", false)
            .unwrap_err()
            .to_string();
        assert!(e.starts_with("T/Broken.md, line 4: syntax error"), "{e}");
        // Templates load only from the templates folder.
        let e = v
            .render_template("T/Sneaky.md", "X", date, "X.md", false)
            .unwrap_err()
            .to_string();
        assert!(e.contains("non-existing template"), "{e}");
        assert!(v.template_source("Header").is_some());
        assert!(v.template_source("../Secret").is_none());
        assert!(v.template_source("Projects/Alpha").is_none());
        // A plain template is untouched by the new engine.
        let out = v
            .render_template_with(
                "T/Parts/Header.md",
                "X",
                date,
                "X.md",
                true,
                &template::Inputs::default(),
            )
            .unwrap();
        assert_eq!(
            (out.engine, out.text.as_deref()),
            ("plain", Some("Made Thursday.\n"))
        );
    }

    #[test]
    fn notebooks_are_notes() {
        let raw = include_str!("../testdata/notebooks/jupyter.ipynb");
        let path = "Reports/Growth report.ipynb";
        let (d, v) = vault(&[
            (path, raw),
            ("Field data.md", "# Field data\n"),
            ("Methods.md", "# Methods\n## Sampling\n"),
            (
                "Index.md",
                "See [[Growth report]] and [[Growth report.ipynb#Notes]].\n",
            ),
        ]);
        {
            let idx = v.index();
            let e = idx.get(path).unwrap();
            assert_eq!(e.kind, FileKind::Notebook);
            assert_eq!(e.note.as_ref().unwrap().aliases, ["Growth report"]);
            assert_eq!(
                idx.resolve("Growth report", "Index.md").as_deref(),
                Some(path)
            );
            assert_eq!(
                idx.resolve("Growth report.ipynb", "Index.md").as_deref(),
                Some(path)
            );
        }
        // Links in Markdown cells are backlinks, shown with their line of the text view.
        let bl = graph::backlinks(v.root(), &v.index(), &v.link_graph(), "Field data.md");
        assert_eq!(bl[0].path, path);
        assert!(
            bl[0].items[0].text.starts_with("Based on [[Field data]]"),
            "{:?}",
            bl[0].items
        );
        let into = graph::backlinks(v.root(), &v.index(), &v.link_graph(), path);
        assert_eq!(into[0].path, "Index.md");
        // Reading gives the text view and the cells with their outputs.
        let r = v.read(path).unwrap();
        assert!(r.content.starts_with("---\ntags: [report, plotly]"));
        let cells = r.notebook.as_ref().unwrap()["cells"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(cells.len(), 8);
        assert_eq!(cells[3]["outputs"][0]["output_type"], "execute_result");
        assert_eq!(cells[3]["execution_count"], 2);
        // A task edit changes one line of the file.
        let line = r
            .content
            .lines()
            .position(|l| l.starts_with("- [ ] Check"))
            .unwrap();
        v.edit_line(
            path,
            line as u32,
            "- [ ] Check the outliers 📅 2026-12-01",
            |l| vec![l.replace("[ ]", "[x]")],
        )
        .unwrap();
        let disk = fs::read_to_string(d.path().join(path)).unwrap();
        let changed = raw
            .lines()
            .zip(disk.lines())
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!((changed, raw.lines().count()), (1, disk.lines().count()));
        // Renaming a note it links to rewrites the link inside the notebook.
        v.rename("Methods.md", "Methods and materials.md").unwrap();
        let disk = fs::read_to_string(d.path().join(path)).unwrap();
        assert!(
            disk.contains("See [[Methods and materials#Sampling]]."),
            "{disk}"
        );
        assert!(Notebook::parse(&disk).is_ok());
        // Search finds text in outputs, at the cell they belong to.
        let s = v.search("Kraków", 10);
        assert_eq!(s.hits.len(), 1);
        let m = &s.hits[0].matches[0];
        assert!(m.output);
        assert_eq!(
            v.read(path).unwrap().content.lines().nth(m.line as usize),
            Some("```")
        );
        // `search-outputs: false` in its frontmatter leaves them out.
        let r = v.read(path).unwrap();
        let text = crate::yamlw::set_property(
            &r.content,
            "search-outputs",
            Some(&serde_yaml_ng::Value::Bool(false)),
        );
        v.write(path, &text, Some(&r.hash), false).unwrap();
        assert!(v.search("Kraków", 10).hits.is_empty());
        assert_eq!(
            v.search("Sampling", 10).hits.len(),
            2,
            "the text view is still searched"
        );
        // A new notebook from Markdown gets a code cell for the Python block.
        let w = v
            .create("New.ipynb", "# New\n\n```python\nprint(1)\n```\n")
            .unwrap();
        let saved = w.notebook.unwrap();
        assert_eq!(saved["cells"].as_array().unwrap().len(), 2);
        assert_eq!(saved["text"], "# New\n\n```python\nprint(1)\n```");
        let r = v.read("New.ipynb").unwrap();
        assert_eq!(r.notebook.unwrap()["cells"][1]["kind"], "code");
    }
}
