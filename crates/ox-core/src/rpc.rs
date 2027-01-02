//! JSON-RPC surface over a vault. Every transport (the WebSocket server, the Tauri shell, later
//! MCP) calls `dispatch`, so they all share one save path and one index.

use crate::daily;
use crate::hotkeys;
use crate::index::{FileKind, link_name};
use crate::links;
use crate::switcher;
use crate::vault::{Error, Vault};
use base64::Engine;
use chrono::NaiveDate;
use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::time::Instant;

#[derive(Serialize, Debug)]
pub struct RpcError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl From<Error> for RpcError {
    fn from(e: Error) -> Self {
        let data = match &e {
            Error::Conflict { disk_hash, .. } => Some(json!({ "disk_hash": disk_hash })),
            Error::Refused(r) if !r.data.is_null() => Some(r.data.clone()),
            _ => None,
        };
        RpcError {
            code: e.code().to_string(),
            message: e.to_string(),
            data,
        }
    }
}

fn invalid(msg: impl Into<String>) -> RpcError {
    RpcError {
        code: "invalid".into(),
        message: msg.into(),
        data: None,
    }
}

/// An outside plugin (`extensions.*`).
#[derive(Deserialize)]
struct ExtensionP {
    id: String,
    /// `extensions.allow`: the version the user looked at.
    #[serde(default)]
    hash: String,
    /// `extensions.set_data`
    #[serde(default)]
    key: String,
    #[serde(default)]
    value: Value,
}

/// A conversation of the Agent panel.
#[derive(Deserialize)]
struct AgentIdP {
    session: String,
}

fn params<T: DeserializeOwned>(v: Value) -> Result<T, RpcError> {
    let v = if v.is_null() { json!({}) } else { v };
    serde_json::from_value(v).map_err(|e| invalid(format!("bad params: {e}")))
}

#[derive(Deserialize)]
struct PathP {
    path: String,
}

/// A Git repository by its folder in the vault (None: the only one).
#[derive(Deserialize)]
struct RepoP {
    #[serde(default)]
    repo: Option<String>,
}

#[derive(Deserialize)]
struct DepthP {
    path: Option<String>,
    text: Option<String>,
    depth: Option<u32>,
}

#[derive(Deserialize)]
struct KernelSelectP {
    path: String,
    name: String,
}

#[derive(Deserialize)]
struct KernelRunP {
    path: String,
    /// A notebook's cells to run, by key.
    #[serde(default)]
    keys: Vec<String>,
    /// A paired note's code blocks to run, by their place among its code blocks.
    #[serde(default)]
    blocks: Vec<usize>,
    /// A notebook of the sidecar's name that is not this note's: "replace" it.
    #[serde(default)]
    on_existing: Option<String>,
    /// A sidecar edited outside Ox: keep it as a "copy", or "overwrite" it.
    #[serde(default)]
    on_changed: Option<String>,
}

/// A comm message from the page (widgets) to the notebook's kernel.
#[derive(Deserialize)]
struct KernelCommP {
    path: String,
    msg_id: String,
    msg_type: String,
    comm_id: String,
    #[serde(default)]
    target_name: String,
    #[serde(default)]
    data: serde_json::Map<String, Value>,
    #[serde(default)]
    metadata: Value,
    /// Binary buffers, base64.
    #[serde(default)]
    buffers: Option<Value>,
}

#[derive(Deserialize)]
struct KernelClearP {
    path: String,
    #[serde(default)]
    keys: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct WriteP {
    path: String,
    content: String,
    base_hash: Option<String>,
    #[serde(default)]
    force: bool,
    /// A notebook's cell map for `content` (its text view).
    #[serde(default)]
    cells: Option<Vec<crate::notebook::CellSpan>>,
}

/// A pasted file for `file.attach`: the note it goes into, its extension, and its bytes in base64.
#[derive(Deserialize)]
struct AttachP {
    note: String,
    ext: String,
    data: String,
}

#[derive(Deserialize)]
struct CreateP {
    path: String,
    #[serde(default)]
    content: String,
}

#[derive(Deserialize)]
struct RenameP {
    from: String,
    to: String,
}

#[derive(Deserialize)]
struct SwitchP {
    #[serde(default)]
    q: String,
    limit: Option<usize>,
    #[serde(default)]
    recent: Vec<String>,
    headings: Option<bool>,
    #[serde(default)]
    notes_only: bool,
}

#[derive(Deserialize)]
struct ResolveP {
    target: String,
    #[serde(default)]
    from: String,
    #[serde(default)]
    markdown: bool,
}

#[derive(Deserialize)]
struct CompleteP {
    #[serde(default)]
    q: String,
    #[serde(default)]
    from: String,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct DailyP {
    date: Option<String>,
    #[serde(default)]
    offset: i64,
}

#[derive(Deserialize)]
struct ExportP {
    path: String,
    format: String,
    #[serde(default)]
    options: crate::export::Options,
    #[serde(default)]
    folder: String,
}

#[derive(Deserialize)]
struct ExportSaveP {
    /// The note exported (names the file).
    path: String,
    format: String,
    #[serde(default)]
    folder: String,
    content: String,
}

fn export_format(s: &str) -> Result<crate::export::Format, RpcError> {
    crate::export::Format::parse(s).ok_or_else(|| {
        invalid(format!(
            "unknown export format {s:?} (gfm, commonmark, html or pdf)"
        ))
    })
}

#[derive(Deserialize)]
struct DailyRangeP {
    from: String,
    to: String,
}

#[derive(Deserialize)]
struct AdjacentP {
    path: Option<String>,
    dir: i32,
}

#[derive(Deserialize)]
struct TemplateP {
    template: String,
    #[serde(default)]
    title: String,
    date: Option<String>,
    /// The note the template is for.
    #[serde(default)]
    path: String,
    /// Leave `{{cursor}}`, `{{prompt:…}}`, `{{selection}}` and `{{clipboard}}` for the editor.
    #[serde(default = "yes")]
    interactive: bool,
    /// For Jinja templates: answers, the selection and the clipboard.
    #[serde(flatten)]
    inputs: crate::template::Inputs,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
struct WorkspaceP {
    workspace: Value,
}

#[derive(Deserialize)]
struct QueryP {
    query: String,
    path: Option<String>,
}

#[derive(Deserialize)]
struct TaskLineP {
    #[serde(default)]
    path: String,
    #[serde(default)]
    line: u32,
    #[serde(default)]
    raw: String,
    /// A task from a source (P14): the source and the item's ID, in place of a line.
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    id: Option<String>,
    field: Option<String>,
    date: Option<String>,
    new_raw: Option<String>,
    /// `tasks.update`: remove the line instead (undoing an edit that added one).
    #[serde(default)]
    delete: bool,
}

#[derive(Deserialize)]
struct RawP {
    raw: String,
}

#[derive(Deserialize)]
struct FieldsP {
    #[serde(default)]
    path: String,
    #[serde(default)]
    line: u32,
    #[serde(default)]
    raw: String,
    fields: crate::tasks::FieldEdits,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    id: Option<String>,
}

/// The source and item an edit names, if it names one.
fn source_item(
    source: &Option<String>,
    id: &Option<String>,
) -> Result<Option<(String, String)>, RpcError> {
    match (source, id) {
        (Some(s), Some(i)) => Ok(Some((s.clone(), i.clone()))),
        (None, None) => Ok(None),
        _ => Err(invalid("give both source and id")),
    }
}

#[derive(Deserialize)]
struct TimelineP {
    #[serde(default)]
    source: String,
    path: Option<String>,
    from: Option<String>,
    to: Option<String>,
}

#[derive(Deserialize)]
struct ConfigSetP {
    values: serde_json::Map<String, Value>,
}

#[derive(Deserialize)]
struct LintP {
    path: String,
    text: Option<String>,
}

#[derive(Deserialize)]
struct IdP {
    id: String,
}

#[derive(Deserialize)]
struct NumIdP {
    id: u64,
}

#[derive(Deserialize)]
struct ProjectRefP {
    owner: String,
    number: u64,
}

#[derive(Deserialize)]
struct ReplyP {
    id: u64,
    result: Option<Value>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct TermOpenP {
    #[serde(default = "default_cols")]
    cols: u16,
    #[serde(default = "default_rows")]
    rows: u16,
    shell: Option<String>,
    run: Option<String>,
    #[serde(default)]
    title: String,
}

fn default_cols() -> u16 {
    80
}
fn default_rows() -> u16 {
    24
}

#[derive(Deserialize)]
struct TermP {
    id: u64,
    data: Option<String>,
    cols: Option<u16>,
    rows: Option<u16>,
}

#[derive(Deserialize)]
struct InstallP {
    #[serde(default = "default_scope")]
    scope: String,
    #[serde(default = "default_name")]
    name: String,
}

fn default_scope() -> String {
    "local".into()
}
fn default_name() -> String {
    "ox".into()
}

#[derive(Deserialize)]
struct SearchP {
    q: String,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct ReplaceP {
    q: String,
    find: String,
    replace: String,
    #[serde(default)]
    regex: bool,
    #[serde(default)]
    case_sensitive: bool,
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize)]
struct GraphP {
    path: String,
    depth: Option<u32>,
    tag: Option<String>,
    folder: Option<String>,
    #[serde(default)]
    unresolved: bool,
    #[serde(default)]
    attachments: bool,
    /// Only links of these types: frontmatter keys, "" for the body.
    types: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct EnsureP {
    file: String,
}

#[derive(Deserialize)]
struct ImportP {
    #[serde(default)]
    force: bool,
}

fn parse_day(s: &Option<String>) -> Result<NaiveDate, RpcError> {
    match s {
        Some(s) => NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .map_err(|e| invalid(format!("bad date {s:?}: {e}"))),
        None => Ok(Vault::today()),
    }
}

/// Open a file or address in the app the system chooses for it. Builds without the `desktop`
/// feature (Android) cannot; the app's shell opens links there.
#[cfg(feature = "desktop")]
fn open_external(what: impl AsRef<std::ffi::OsStr>) -> std::io::Result<()> {
    open::that_detached(what)
}

#[cfg(not(feature = "desktop"))]
fn open_external(_what: impl AsRef<std::ffi::OsStr>) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "opening other apps is not available on this platform",
    ))
}

/// What this build of the core can do, for the UI to show only what works.
pub fn features() -> Value {
    let desktop = cfg!(feature = "desktop");
    let android = cfg!(target_os = "android");
    json!({
        "platform": std::env::consts::OS,
        "terminal": cfg!(feature = "terminal") && !android,
        "kernels": cfg!(feature = "kernels") && !android,
        "open_external": desktop,
        "pdf": desktop && !android,
        // Sending a note to another program (Pandoc…): there are none to run on a phone.
        "send_to": desktop && !android,
        // Agent harnesses over ACP (Hermes, Claude Code…): started on a computer, not a phone.
        "harnesses": desktop,
        "zotero": !android,
        // Changes by other apps may not reach the watcher (shared storage on Android): the UI
        // asks for a rescan when it comes back and now and then.
        "rescan": android,
    })
}

/// `capture.add`: text, and a file (base64) with its extension.
#[derive(Deserialize)]
struct CaptureP {
    #[serde(default)]
    text: String,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    ext: Option<String>,
    #[serde(default)]
    data: Option<String>,
}

fn capture_params(p: Value) -> Result<(CaptureP, Option<Vec<u8>>), RpcError> {
    let c: CaptureP = params(p)?;
    let bytes = match &c.data {
        Some(d) => Some(
            base64::engine::general_purpose::STANDARD
                .decode(d.as_bytes())
                .map_err(|e| invalid(format!("not base64: {e}")))?,
        ),
        None => None,
    };
    if bytes.is_some() && c.ext.is_none() {
        return Err(invalid("a file needs its extension"));
    }
    Ok((c, bytes))
}

/// The capture window's one call (`ox-desktop --capture`): `capture.add` into the vault at
/// `root`, without opening it (a running Ox sees the new note through its watcher).
pub fn capture_only(root: &std::path::Path, method: &str, p: Value) -> Result<Value, RpcError> {
    if method != "capture.add" {
        return Err(RpcError {
            code: "no_vault".into(),
            message: format!("{method}: the capture window only captures"),
            data: None,
        });
    }
    let (c, bytes) = capture_params(p)?;
    let file = c.ext.as_deref().zip(bytes.as_deref());
    ok(crate::inbox::capture_direct(
        root,
        &c.text,
        c.source.as_deref().unwrap_or("desktop"),
        file,
    )?)
}

/// The kind of text a note's comments are in: a notebook's text view is Markdown.
fn comment_kind(path: &str) -> Result<crate::comments::Kind, RpcError> {
    crate::comments::kind_for(path).ok_or_else(|| {
        invalid(format!(
            "{path}: comments go in Markdown and HTML notes and notebooks"
        ))
    })
}

fn ok<T: Serialize>(v: T) -> Result<Value, RpcError> {
    serde_json::to_value(v).map_err(|e| invalid(e.to_string()))
}

pub fn config_payload(v: &Vault) -> Value {
    let vimrc = v
        .vimrc()
        .map(|(path, text)| json!({ "path": path, "text": text }));
    json!({
        "config": v.config(),
        "warnings": v.config_warnings(),
        "keymap": hotkeys::load(v.root()),
        "vimrc": vimrc,
        "obsidian_commands": hotkeys::OBSIDIAN_COMMANDS.iter().map(|(a, b)| (a.to_string(), json!(b))).collect::<serde_json::Map<_, _>>(),
    })
}

pub fn dispatch(v: &Vault, method: &str, p: Value) -> Result<Value, RpcError> {
    if method.starts_with("logbook.") {
        return crate::logbook::ops::dispatch(v, method, p);
    }
    if method.starts_with("flashcards.") {
        return Ok(crate::flashcards::dispatch(v, method, p)?);
    }
    if method.starts_with("calendars.") {
        return Ok(crate::calendars::dispatch(v, method, p)?);
    }
    match method {
        "vault.info" => {
            let mut info = config_payload(v);
            let idx = v.index();
            // A device with a folder of its own keeps its own layout (none yet: the default).
            let layout = match v.device_dir() {
                Some(dir) => dir.join("workspace.json"),
                None => v.root().join(".ox/workspace.json"),
            };
            let workspace = std::fs::read_to_string(layout)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok());
            let o = info.as_object_mut().unwrap();
            o.insert("root".into(), json!(v.root()));
            o.insert("name".into(), json!(v.name()));
            o.insert("version".into(), json!(env!("CARGO_PKG_VERSION")));
            o.insert(
                "today".into(),
                json!(Vault::today().format("%Y-%m-%d").to_string()),
            );
            o.insert("workspace".into(), workspace.unwrap_or(Value::Null));
            o.insert("features".into(), features());
            o.insert("stats".into(), json!({ "files": idx.files.len(), "notes": idx.note_count(), "folders": idx.folders.len(), "scan_ms": v.scan_ms }));
            Ok(info)
        }
        "vault.rescan" => {
            // Changes the watcher may have missed (other apps on Android, a sleeping app).
            ok(json!({ "changed": v.rescan() }))
        }
        "config.get" => Ok(config_payload(v)),
        "config.set" => {
            // Change settings in .ox/config.toml (keeping its comments), then reload. With a
            // device folder (the Android app), the editor's and appearance settings go to that
            // device's own file instead.
            // Settings that belong to the device (`config::DEVICE_KEYS`, such as Syncthing's
            // API key) never go into the vault: without a device folder, they go to this
            // computer's own settings file.
            let ConfigSetP { values } = params(p)?;
            let local = v.local();
            let device = local.device_dir.clone();
            let (mine, shared): (serde_json::Map<_, _>, serde_json::Map<_, _>) =
                values.into_iter().partition(|(k, _)| {
                    crate::config::is_device_key(k)
                        || (device.is_some()
                            && crate::config::DEVICE_SECTIONS
                                .iter()
                                .any(|s| k.split('.').next() == Some(*s)))
                });
            if !shared.is_empty() {
                let path = ".ox/config.toml";
                let current = std::fs::read_to_string(v.root().join(path)).ok();
                let text = crate::config::with_values(v.root(), current.as_deref(), &shared)
                    .map_err(invalid)?;
                v.write(path, &text, None, true)?;
            }
            if !mine.is_empty() {
                let file = local.file().ok_or_else(|| {
                    invalid("this device has no folder for its own settings (set HOME)")
                })?;
                let current = std::fs::read_to_string(&file).ok().or_else(|| {
                    device
                        .is_none()
                        .then(|| crate::config::COMPUTER_FILE_HEADER.to_string())
                });
                let text = crate::config::with_values(v.root(), current.as_deref(), &mine)
                    .map_err(invalid)?;
                if let Some(dir) = file.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| RpcError::from(Error::Io(e)))?;
                }
                std::fs::write(&file, text).map_err(|e| RpcError::from(Error::Io(e)))?;
            }
            v.reload_config();
            Ok(config_payload(v))
        }
        "extensions.list" => Ok(crate::extensions::list(v)),
        "extensions.load" => Ok(crate::extensions::load(v, &params::<ExtensionP>(p)?.id)?),
        "extensions.allow" => {
            let e: ExtensionP = params(p)?;
            crate::extensions::allow(v, &e.id, &e.hash)?;
            Ok(crate::extensions::list(v))
        }
        "extensions.forget" => {
            crate::extensions::forget(v, &params::<ExtensionP>(p)?.id)?;
            Ok(crate::extensions::list(v))
        }
        "extensions.set_data" => {
            let e: ExtensionP = params(p)?;
            crate::extensions::set_data(v, &e.id, &e.key, e.value)?;
            Ok(json!({ "ok": true }))
        }
        "extensions.fetch" => Ok(crate::extensions::fetch(params(p)?)?),
        "vault.files" => {
            let idx = v.index();
            let files: Vec<Value> = idx
                .files
                .values()
                .map(|e| {
                    let title = e.note.as_ref().and_then(|n| n.title.clone());
                    // Files a plugin shows as something other than text: Kanban boards and
                    // databases (Obsidian Bases).
                    let view = if e.path.to_ascii_lowercase().ends_with(".base") {
                        Some("base")
                    } else if crate::timeline::is_board(&idx, &e.path) {
                        Some("kanban")
                    } else {
                        None
                    };
                    // A sidecar names the note whose outputs it holds (when that note still is
                    // a notebook).
                    let paired_with = e.note.as_ref().and_then(|n| n.paired.as_ref()).and_then(|name| {
                        let dir = crate::index::parent(&e.path);
                        let note = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
                        let fm = idx.get(&note)?.note.as_ref()?.frontmatter.clone();
                        crate::notebook::note_kernel(&note, fm.as_ref(), None).map(|_| note)
                    });
                    let id = idx.id_of(&e.path);
                    json!({ "path": e.path, "kind": e.kind, "size": e.size, "mtime": e.mtime_ms, "title": title, "view": view, "paired_with": paired_with, "id": id })
                })
                .collect();
            Ok(json!({ "files": files, "folders": idx.folders }))
        }
        "note.read" => {
            let PathP { path } = params(p)?;
            ok(v.read(&path)?)
        }
        "note.write" => {
            let w: WriteP = params(p)?;
            ok(v.write_cells(
                &w.path,
                &w.content,
                w.cells.as_deref(),
                w.base_hash.as_deref(),
                w.force,
            )?)
        }
        "note.create" => {
            let c: CreateP = params(p)?;
            ok(v.create(&c.path, &c.content)?)
        }
        "note.meta" => {
            let PathP { path } = params(p)?;
            let idx = v.index();
            let e = idx
                .get(&path)
                .ok_or_else(|| RpcError::from(Error::NotFound(path.clone())))?;
            let note = e.note.as_deref();
            Ok(json!({
                "path": e.path, "kind": e.kind, "hash": e.hash,
                "headings": note.map(|n| &n.headings), "blocks": note.map(|n| &n.blocks),
                "aliases": note.map(|n| &n.aliases), "tags": note.map(|n| &n.tags),
                "frontmatter": note.and_then(|n| n.frontmatter.as_ref()),
                "sections": note.map(|n| &n.sections),
                "daily_date": daily::date_of(&v.config().daily, &path).map(|d| d.format("%Y-%m-%d").to_string()),
            }))
        }
        "folder.create" => {
            let PathP { path } = params(p)?;
            v.create_folder(&path)?;
            Ok(Value::Null)
        }
        "file.rename" => {
            let r: RenameP = params(p)?;
            ok(v.rename(&r.from, &r.to)?)
        }
        "file.trash" => {
            let PathP { path } = params(p)?;
            Ok(json!({ "trashed_to": v.trash(&path)? }))
        }
        "file.read_base64" => {
            let PathP { path } = params(p)?;
            let bytes = v.read_bytes(&path)?;
            let mime = match FileKind::from_path(&path) {
                FileKind::Pdf => "application/pdf".to_string(),
                _ => {
                    let ext = path
                        .rsplit_once('.')
                        .map(|(_, e)| e.to_ascii_lowercase())
                        .unwrap_or_default();
                    match ext.as_str() {
                        "png" => "image/png",
                        "jpg" | "jpeg" => "image/jpeg",
                        "gif" => "image/gif",
                        "svg" => "image/svg+xml",
                        "webp" => "image/webp",
                        "bmp" => "image/bmp",
                        "avif" => "image/avif",
                        "ico" => "image/x-icon",
                        "mp3" => "audio/mpeg",
                        "ogg" | "oga" | "opus" => "audio/ogg",
                        "wav" => "audio/wav",
                        "m4a" | "aac" => "audio/mp4",
                        "flac" => "audio/flac",
                        _ => "application/octet-stream",
                    }
                    .to_string()
                }
            };
            Ok(
                json!({ "data": base64::engine::general_purpose::STANDARD.encode(bytes), "mime": mime }),
            )
        }
        "file.attach" => {
            let a: AttachP = params(p)?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(a.data.as_bytes())
                .map_err(|e| invalid(format!("not base64: {e}")))?;
            ok(v.attach(&a.note, &a.ext, &bytes)?)
        }
        "file.open_external" => {
            let PathP { path } = params(p)?;
            let abs = v.check(&path, false)?;
            open_external(abs).map_err(|e| RpcError::from(Error::Io(e)))?;
            Ok(Value::Null)
        }
        "switcher.query" => {
            let s: SwitchP = params(p)?;
            let started = Instant::now();
            let idx = v.index();
            let opts = switcher::Options {
                limit: s.limit.unwrap_or(50),
                headings: s.headings.unwrap_or(true),
                aliases: true,
                notes_only: s.notes_only,
                recent: &s.recent,
            };
            let hits = switcher::query(&idx, &s.q, &opts);
            Ok(json!({ "hits": hits, "ms": started.elapsed().as_secs_f64() * 1000.0 }))
        }
        "links.resolve" => {
            let r: ResolveP = params(p)?;
            let idx = v.index();
            let path = if r.markdown {
                links::resolve_markdown(&idx, &r.target, &r.from)
            } else {
                idx.resolve(&r.target, &r.from)
            };
            Ok(json!({ "path": path }))
        }
        "links.complete" => {
            let c: CompleteP = params(p)?;
            let idx = v.index();
            let opts = switcher::Options {
                limit: c.limit.unwrap_or(30),
                headings: false,
                aliases: true,
                notes_only: false,
                recent: &[],
            };
            let hits = switcher::query(&idx, &c.q, &opts);
            let mut out: Vec<Value> = Vec::new();
            // `[[@smi…`: references from the library first, with or without a literature note.
            let mut keys = std::collections::HashSet::new();
            let pattern = v.config().citations.note_name;
            let prefix = pattern.split("{{citekey}}").next().unwrap_or("");
            if !prefix.is_empty()
                && let Some(key_q) = c.q.strip_prefix(prefix)
                && let Some(lib) = v.library()
            {
                for r in lib.search(key_q, opts.limit) {
                    keys.insert(r.key.clone());
                    let note = idx.resolve_cite(&r.key, &c.from);
                    let name = pattern.replace("{{citekey}}", &r.key);
                    let link = match &note {
                        Some(p) => idx.link_text(p, &c.from),
                        None => name.clone(),
                    };
                    out.push(json!({ "path": note, "name": name, "kind": "reference", "file_kind": "markdown", "alias": null, "link": link, "indices": [], "detail": crate::library::short_detail(r) }));
                }
            }
            for h in hits {
                if v.cite_key_of(&h.name).is_some_and(|k| keys.contains(&k)) {
                    continue;
                }
                // A note with an ID is linked by it, with its name to read: `[[SMP-01J…|sample B7]]`.
                let (link, alias) = match idx.id_of(&h.path) {
                    Some(id) => (
                        id,
                        Some(match h.kind {
                            "alias" | "title" => h.detail.clone().unwrap_or_else(|| h.name.clone()),
                            _ => idx
                                .get(&h.path)
                                .and_then(|e| e.note.as_ref()?.title.clone())
                                .unwrap_or_else(|| h.name.clone()),
                        }),
                    ),
                    None => (
                        idx.link_text(&h.path, &c.from),
                        (h.kind == "alias").then(|| h.detail.clone()).flatten(),
                    ),
                };
                out.push(json!({ "path": h.path, "name": h.name, "kind": h.kind, "file_kind": h.file_kind, "alias": alias, "link": link, "indices": h.indices }));
            }
            out.truncate(opts.limit);
            Ok(json!(out))
        }
        "cite.status" => Ok(v.library_status()),
        "cite.reload" => {
            v.reload_library();
            Ok(v.library_status())
        }
        "cite.search" => {
            #[derive(Deserialize)]
            struct SearchRefP {
                #[serde(default)]
                q: String,
                limit: Option<usize>,
            }
            let s: SearchRefP = params(p)?;
            let Some(lib) = v.library() else {
                return Ok(json!([]));
            };
            let idx = v.index();
            let out: Vec<Value> = lib
                .search(&s.q, s.limit.unwrap_or(50))
                .into_iter()
                .map(|r| json!({ "key": r.key, "title": r.title, "authors": r.authors, "year": r.year, "container": r.container, "kind": r.kind, "detail": crate::library::short_detail(r), "note": idx.resolve_cite(&r.key, "") }))
                .collect();
            Ok(json!(out))
        }
        "cite.get" => {
            #[derive(Deserialize)]
            struct KeysP {
                keys: Vec<String>,
            }
            let k: KeysP = params(p)?;
            let lib = v.library();
            let style = v.cite_style().ok();
            let idx = v.index();
            let out: Vec<Value> = k
                .keys
                .iter()
                .map(|key| {
                    let Some(r) = lib.as_ref().and_then(|l| l.get(key)) else {
                        return json!({ "key": key, "missing": true });
                    };
                    let mut j = serde_json::to_value(r).unwrap_or_default();
                    j["note"] = json!(idx.resolve_cite(key, ""));
                    j["entry"] = json!(
                        style
                            .as_ref()
                            .and_then(|s| lib.as_ref()?.entry_html(s, key))
                    );
                    j
                })
                .collect();
            Ok(json!(out))
        }
        "cite.render" => {
            // Citations as a note has them, in order: each a bracket's text (`[see @a, p. 3]`).
            #[derive(Deserialize)]
            struct RenderP {
                groups: Vec<String>,
            }
            let r: RenderP = params(p)?;
            let parsed: Vec<Vec<crate::cite::Item>> = r
                .groups
                .iter()
                .map(|g| {
                    crate::cite::group_at(g, 0)
                        .map(|g| g.items)
                        .unwrap_or_default()
                })
                .collect();
            let Some(lib) = v.library() else {
                return Ok(
                    json!({ "citations": vec![Value::Null; parsed.len()], "unknown": [], "library": false }),
                );
            };
            let style = v.cite_style().map_err(invalid)?;
            let out = lib.render(&style, &parsed);
            let mut unknown: Vec<&str> = parsed
                .iter()
                .flatten()
                .map(|i| i.key.as_str())
                .filter(|k| lib.get(k).is_none())
                .collect();
            unknown.sort();
            unknown.dedup();
            Ok(json!({ "citations": out.citations, "unknown": unknown, "library": true }))
        }
        "cite.note" => {
            #[derive(Deserialize)]
            struct KeyP {
                key: String,
            }
            let k: KeyP = params(p)?;
            let (path, created) = v.literature_note(&k.key)?;
            Ok(json!({ "path": path, "created": created }))
        }
        "cite.zotero" => {
            // Show a reference in Zotero.
            #[derive(Deserialize)]
            struct KeyP {
                key: String,
            }
            let k: KeyP = params(p)?;
            let uri = v
                .library()
                .and_then(|l| l.get(&k.key).and_then(|r| r.zotero.clone()))
                .ok_or_else(|| invalid(format!("@{} is not in a Zotero library", k.key)))?;
            open_external(&uri).map_err(|e| invalid(e.to_string()))?;
            Ok(json!({ "uri": uri }))
        }
        "links.backlinks" => {
            let PathP { path } = params(p)?;
            let g = v.link_graph();
            let idx = v.index();
            ok(crate::graph::backlinks(v.root(), &idx, &g, &path))
        }
        "links.unlinked" => {
            let PathP { path } = params(p)?;
            let names: Vec<String> = {
                let idx = v.index();
                let mut n = vec![link_name(&path).to_string()];
                if let Some(note) = idx.get(&path).and_then(|e| e.note.as_ref()) {
                    n.extend(note.aliases.iter().cloned());
                }
                n
            };
            // Candidates: notes containing a name (full-text index if ready, else a scan).
            let mut cands: Vec<String> = Vec::new();
            for n in names.iter().filter(|n| n.chars().count() >= 3) {
                let r = v.search(&format!("\"{}\"", n.to_lowercase()), usize::MAX);
                cands.extend(r.hits.into_iter().map(|h| h.path));
            }
            cands.sort();
            cands.dedup();
            let idx = v.index();
            ok(crate::graph::unlinked(v.root(), &idx, &path, &cands))
        }
        "graph.local" => {
            let g: GraphP = params(p)?;
            let graph = v.link_graph();
            let idx = v.index();
            let o = crate::graph::LocalOptions {
                depth: g.depth.unwrap_or(1).clamp(1, 5),
                tag: g.tag.as_deref(),
                folder: g.folder.as_deref(),
                unresolved: g.unresolved,
                attachments: g.attachments,
                max_nodes: 400,
                types: g.types.as_deref(),
            };
            let (nodes, edges) = crate::graph::local(&idx, &graph, &g.path, &o);
            Ok(json!({ "nodes": nodes, "edges": edges }))
        }
        "tags.list" => ok(crate::graph::tag_counts(&v.index())),
        "tags.registry" => {
            let reg = v.tag_registry();
            Ok(json!({
                "present": reg.is_some(),
                "path": crate::tagreg::PATH,
                "tags": reg.as_ref().map(|r| r.tags.iter().map(|(t, d)| json!({ "tag": t, "description": d })).collect::<Vec<_>>()).unwrap_or_default(),
                "namespaces": reg.as_ref().map(|r| r.namespaces.iter().cloned().collect::<Vec<_>>()).unwrap_or_default(),
                "error": reg.as_ref().and_then(|r| r.error.clone()),
            }))
        }
        "tags.init_registry" => {
            // Start .ox/tags.yaml from the tags in use; never replaces an existing file.
            let path = crate::tagreg::PATH;
            if v.root().join(path).exists() {
                return Ok(json!({ "path": path, "created": false }));
            }
            let text = crate::tagreg::generate(&crate::graph::tag_counts(&v.index()), 3);
            v.write(path, &text, None, false)?;
            v.reload_tags();
            Ok(json!({ "path": path, "created": true }))
        }
        "lint.note" => {
            let l: LintP = params(p)?;
            ok(v.lint(&l.path, l.text.as_deref())?)
        }
        "lint.all" => {
            let all = v.lint_all();
            Ok(json!(
                all.into_iter()
                    .map(|(path, diagnostics)| json!({ "path": path, "diagnostics": diagnostics }))
                    .collect::<Vec<_>>()
            ))
        }
        "schema.list" => {
            let s = v.schemas();
            Ok(json!({
                "schemas": s.list.iter().map(|x| json!({ "id": x.id(), "file": x.file, "error": x.error })).collect::<Vec<_>>(),
                "errors": s.errors,
            }))
        }
        "schema.get" => {
            let IdP { id } = params(p)?;
            let s = v.schemas();
            let x = s
                .get(&id)
                .ok_or_else(|| RpcError::from(Error::NotFound(format!("schema {id}"))))?;
            Ok(json!({ "id": x.id(), "file": x.file, "schema": x.json }))
        }
        "ui.reply" => {
            let r: ReplyP = params(p)?;
            let res = match r.error {
                Some(e) => Err(e),
                None => Ok(r.result.unwrap_or(Value::Null)),
            };
            Ok(json!({ "accepted": v.ui_reply(r.id, res) }))
        }
        "term.open" => {
            let t: TermOpenP = params(p)?;
            let id = v
                .terminals
                .open(
                    v.root(),
                    t.cols,
                    t.rows,
                    t.shell.as_deref(),
                    t.run.as_deref(),
                    &t.title,
                )
                .map_err(invalid)?;
            Ok(json!({ "id": id }))
        }
        "term.write" => {
            let t: TermP = params(p)?;
            v.terminals
                .write(t.id, t.data.unwrap_or_default().as_bytes())
                .map_err(invalid)?;
            Ok(Value::Null)
        }
        "term.resize" => {
            let t: TermP = params(p)?;
            v.terminals
                .resize(t.id, t.cols.unwrap_or(80), t.rows.unwrap_or(24))
                .map_err(invalid)?;
            Ok(Value::Null)
        }
        "term.attach" => {
            let t: TermP = params(p)?;
            let (buffer, alive) = v.terminals.attach(t.id).map_err(invalid)?;
            Ok(json!({ "buffer": buffer, "alive": alive }))
        }
        "term.close" => {
            let t: TermP = params(p)?;
            Ok(json!({ "closed": v.terminals.close(t.id) }))
        }
        "term.list" => ok(v.terminals.list()),
        "mcp.status" => {
            let exe = std::env::current_exe().unwrap_or_default();
            let args = crate::mcp::install_args(&exe, v.root(), "local", "ox");
            let command = std::iter::once("claude".to_string())
                .chain(args)
                .map(|a| crate::mcp::shell_quote(&a))
                .collect::<Vec<_>>()
                .join(" ");
            Ok(json!({
                "url": v.mcp_url(),
                "command": command,
                "claude": crate::mcp::find_claude().map(|p| p.to_string_lossy().into_owned()),
                "tools": crate::mcp::tools_for(v).iter().map(|t| t["name"].clone()).collect::<Vec<_>>(),
            }))
        }
        "mcp.install" => {
            let i: InstallP = params(p)?;
            let out = crate::mcp::install(v.root(), &i.scope, &i.name).map_err(invalid)?;
            Ok(json!({ "output": out }))
        }
        "tasks.query" => {
            let q: QueryP = params(p)?;
            let cfg = v.config();
            let this_date = q.path.as_deref().and_then(|p| v.note_date(p));
            let started = Instant::now();
            let team = v.team();
            let idx = v.index();
            let ctx = crate::taskquery::Ctx {
                today: Vault::today(),
                query_path: q.path.as_deref(),
                this_date,
                cfg: &cfg.tasks,
                team: Some(&team),
            };
            let out = crate::taskquery::run(&idx, &q.query, &ctx);
            let mut j = serde_json::to_value(out).map_err(|e| invalid(e.to_string()))?;
            j["ms"] = json!(started.elapsed().as_secs_f64() * 1000.0);
            Ok(j)
        }
        "reminders.list" => {
            let cfg = v.config();
            let idx = v.index();
            let mut all = crate::reminders::list(&idx, &cfg.tasks);
            all.extend(crate::events::reminders(
                &idx,
                &cfg,
                chrono::Local::now().naive_local(),
            ));
            all.sort_by(|a, b| (&a.remind, &a.path, a.line).cmp(&(&b.remind, &b.path, b.line)));
            Ok(json!({ "reminders": all }))
        }
        "tasks.toggle" => {
            let t: TaskLineP = params(p)?;
            if let Some((source, id)) = source_item(&t.source, &t.id)? {
                let st = v
                    .index()
                    .sources
                    .get(&source)
                    .and_then(|s| s.tasks.iter().find(|e| e.id == id).map(|e| e.status_type))
                    .ok_or_else(|| invalid(format!("{source} has no item {id}")))?;
                let edits = crate::tasks::FieldEdits {
                    status: Some(crate::sources::toggled(st).to_string()),
                    ..Default::default()
                };
                return Ok(json!(v.edit_source(&source, &id, &edits)?));
            }
            let cfg = v.config();
            let today = Vault::today();
            ok(v.edit_line(&t.path, t.line, &t.raw, |l| {
                let mut lines = crate::tasks::toggle_line(l, today, &cfg.tasks);
                crate::taskdeps::fix_occurrence_ids(v, l, &mut lines);
                lines
            })?)
        }
        "tasks.toggle_text" => {
            let RawP { raw } = params(p)?;
            Ok(
                json!({ "lines": crate::tasks::toggle_line(&raw, Vault::today(), &v.config().tasks) }),
            )
        }
        "tasks.set_date" => {
            let t: TaskLineP = params(p)?;
            let field = t.field.clone().unwrap_or_else(|| "due".into());
            if !["due", "scheduled", "start", "created", "done", "cancelled"]
                .contains(&field.as_str())
            {
                return Err(invalid(format!("unknown date field {field}")));
            }
            let date = match t.date.as_deref() {
                None | Some("") => None,
                Some(d) => Some(
                    NaiveDate::parse_from_str(d, "%Y-%m-%d")
                        .map_err(|e| invalid(format!("bad date {d}: {e}")))?,
                ),
            };
            if let Some((source, id)) = source_item(&t.source, &t.id)? {
                let d = Some(t.date.clone().filter(|d| !d.is_empty()));
                let edits = match field.as_str() {
                    "due" => crate::tasks::FieldEdits {
                        due: d,
                        ..Default::default()
                    },
                    "start" => crate::tasks::FieldEdits {
                        start: d,
                        ..Default::default()
                    },
                    "scheduled" => crate::tasks::FieldEdits {
                        scheduled: d,
                        ..Default::default()
                    },
                    f => {
                        return Err(invalid(format!(
                            "{f} cannot be set on a task from a source"
                        )));
                    }
                };
                return Ok(json!(v.edit_source(&source, &id, &edits)?));
            }
            let cfg = v.config();
            ok(v.edit_line(&t.path, t.line, &t.raw, |l| {
                vec![crate::tasks::set_date_field(l, &field, date, &cfg.tasks)]
            })?)
        }
        "tasks.set_fields" => {
            let f: FieldsP = params(p)?;
            if let Some((source, id)) = source_item(&f.source, &f.id)? {
                return Ok(json!(v.edit_source(&source, &id, &f.fields)?));
            }
            let cfg = v.config();
            let today = Vault::today();
            // Check first, so a bad value is reported without touching the file.
            crate::tasks::set_fields(&f.raw, &f.fields, today, &cfg.tasks).map_err(invalid)?;
            let mut lines = Vec::new();
            let (w, at) = v.edit_line_at(&f.path, f.line, &f.raw, |l| {
                lines = crate::tasks::set_fields(l, &f.fields, today, &cfg.tasks)
                    .unwrap_or_else(|_| vec![l.to_string()]);
                crate::taskdeps::fix_occurrence_ids(v, l, &mut lines);
                lines.clone()
            })?;
            let mut j = serde_json::to_value(w).map_err(|e| invalid(e.to_string()))?;
            j["line"] = json!(at);
            j["lines"] = json!(lines);
            Ok(j)
        }
        // Task dependencies (P20): one change across several tasks, with one undo.
        "tasks.link" | "tasks.reschedule" => {
            let c: crate::taskdeps::Change = params(p)?;
            if method == "tasks.reschedule" && (c.waits_for.is_some() || c.blocks.is_some()) {
                return Err(invalid(
                    "tasks.reschedule takes dates; use tasks.link for links",
                ));
            }
            ok(crate::taskdeps::change(v, &c)?)
        }
        "tasks.update_many" => {
            #[derive(Deserialize)]
            struct ManyP {
                edits: Vec<crate::vault::LineEdit>,
            }
            let m: ManyP = params(p)?;
            ok(json!({ "changes": crate::taskdeps::update_many(v, &m.edits)? }))
        }
        "tasks.graph" => {
            let g: crate::taskdeps::GraphP = params(p)?;
            let started = Instant::now();
            let mut j = serde_json::to_value(crate::taskdeps::graph(v, &g))
                .map_err(|e| invalid(e.to_string()))?;
            j["ms"] = json!(started.elapsed().as_secs_f64() * 1000.0);
            Ok(j)
        }
        "tasks.preview_fields" => {
            let f: FieldsP = params(p)?;
            let lines =
                crate::tasks::set_fields(&f.raw, &f.fields, Vault::today(), &v.config().tasks)
                    .map_err(invalid)?;
            Ok(json!({ "lines": lines }))
        }
        "calendar.query" | "timeline.query" => {
            let t: TimelineP = params(p)?;
            let cfg = v.config();
            let this_date = t.path.as_deref().and_then(|p| v.note_date(p));
            let range = match (&t.from, &t.to) {
                (Some(_), Some(_)) => Some((parse_day(&t.from)?, parse_day(&t.to)?)),
                (None, None) => None,
                _ => return Err(invalid("give both from and to, or neither")),
            };
            let started = Instant::now();
            let team = v.team();
            let idx = v.index();
            let ctx = crate::timeline::Ctx {
                today: Vault::today(),
                query_path: t.path.as_deref(),
                this_date,
                cfg: &cfg,
                range,
                team: Some(&team),
                calendar: method == "calendar.query",
            };
            let out = crate::timeline::run(&idx, &t.source, &ctx);
            let mut j = serde_json::to_value(out).map_err(|e| invalid(e.to_string()))?;
            j["ms"] = json!(started.elapsed().as_secs_f64() * 1000.0);
            if method == "calendar.query" {
                // The day a calendar in a note is about.
                j["note_date"] = json!(this_date);
            }
            Ok(j)
        }
        "events.list" => {
            // The events of some days, whatever the tab's filter: for the sidebar, a daily
            // note's headings (by its path; another note has none), agents.
            let t: TimelineP = params(p)?;
            let from = match (&t.path, &t.from) {
                (Some(path), None) => match crate::daily::date_of(&v.config().daily, path) {
                    Some(d) => d,
                    None => return Ok(json!([])),
                },
                _ => parse_day(&t.from)?,
            };
            let to = match &t.to {
                Some(_) => parse_day(&t.to)?,
                None => from,
            };
            let cfg = v.config();
            let idx = v.index();
            ok(crate::events::list(&idx, &cfg, from.min(to), from.max(to)))
        }
        "events.create" => ok(crate::eventedit::create(v, &params(p)?)?),
        "events.update" => ok(crate::eventedit::update(v, &params(p)?)?),
        "events.to_note" => ok(crate::eventedit::to_note(v, &params(p)?)?),
        "events.take_notes" => ok(crate::eventedit::take_notes(v, &params(p)?)?),
        "events.from_calendar" => ok(crate::eventedit::from_calendar(v, &params(p)?)?),
        "events.add_sections" => {
            let t: TimelineP = params(p)?;
            ok(crate::eventedit::add_sections(v, parse_day(&t.from)?)?)
        }
        "tasks.update" => {
            let t: TaskLineP = params(p)?;
            if t.delete {
                return ok(v.edit_line(&t.path, t.line, &t.raw, |_| vec![])?);
            }
            let new_raw = t
                .new_raw
                .clone()
                .ok_or_else(|| invalid("new_raw is required"))?;
            ok(v.edit_line(&t.path, t.line, &t.raw, |_| {
                new_raw.split('\n').map(str::to_string).collect()
            })?)
        }
        "query.run" => {
            let q: QueryP = params(p)?;
            let cfg = v.config();
            let started = Instant::now();
            let idx = v.index();
            let ctx = crate::query::Ctx {
                index: &idx,
                cfg: &cfg,
                today: Vault::today(),
                now: chrono::Local::now().naive_local(),
                this_path: q.path.as_deref(),
            };
            let out = crate::query::run(&q.query, &ctx);
            let mut j = serde_json::to_value(out).map_err(|e| invalid(e.to_string()))?;
            j["ms"] = json!(started.elapsed().as_secs_f64() * 1000.0);
            Ok(j)
        }
        "search.query" => {
            let s: SearchP = params(p)?;
            let started = Instant::now();
            let r = v.search(&s.q, s.limit.unwrap_or(100));
            let mut j = serde_json::to_value(r).map_err(|e| invalid(e.to_string()))?;
            j["ms"] = json!(started.elapsed().as_secs_f64() * 1000.0);
            Ok(j)
        }
        "search.replace" => {
            let r: ReplaceP = params(p)?;
            let files = v.search_replace(
                &r.q,
                &r.find,
                &r.replace,
                r.regex,
                r.case_sensitive,
                r.dry_run,
            )?;
            let total: usize = files.iter().map(|(_, n)| n).sum();
            Ok(
                json!({ "files": files.iter().map(|(p, n)| json!({ "path": p, "count": n })).collect::<Vec<_>>(), "total": total, "written": !r.dry_run }),
            )
        }
        "index.status" => {
            let (ready, docs, error) = v.search_status();
            let idx = v.index();
            Ok(
                json!({ "notes": idx.note_count(), "files": idx.files.len(), "fts_ready": ready, "fts_docs": docs, "fts_error": error, "version": idx.version }),
            )
        }
        "daily.open" => {
            let d: DailyP = params(p)?;
            let date = parse_day(&d.date)? + chrono::Duration::days(d.offset);
            let (path, created) = v.daily_open(date)?;
            Ok(json!({ "path": path, "created": created }))
        }
        "daily.path" => {
            let d: DailyP = params(p)?;
            let date = parse_day(&d.date)? + chrono::Duration::days(d.offset);
            Ok(json!({ "path": daily::path_for(&v.config().daily, date) }))
        }
        "base.query" => {
            // A view of a database (an Obsidian base): from a `.base` file or a `base` block.
            #[derive(Deserialize)]
            struct BaseP {
                path: Option<String>,
                source: Option<String>,
                /// The note a base is embedded in (else the base file itself).
                this: Option<String>,
                view: Option<String>,
            }
            let b: BaseP = params(p)?;
            let source = match (&b.source, &b.path) {
                (Some(s), _) => s.clone(),
                (None, Some(path)) => v.read(path)?.content,
                (None, None) => return Err(invalid("base.query needs a path or a source")),
            };
            let this = b.this.clone().or_else(|| b.path.clone());
            let started = Instant::now();
            let idx = v.index();
            let out =
                crate::bases::run(&idx, v.root(), &source, this.as_deref(), b.view.as_deref());
            let mut j = serde_json::to_value(out).map_err(|e| invalid(e.to_string()))?;
            j["ms"] = json!(started.elapsed().as_secs_f64() * 1000.0);
            Ok(j)
        }
        "base.update" => {
            // Change one view's keys (sort, groupBy…) in a `.base` file, or return a block's new YAML.
            #[derive(Deserialize)]
            struct UpdateP {
                path: Option<String>,
                source: Option<String>,
                view: Option<String>,
                set: serde_json::Map<String, Value>,
            }
            let u: UpdateP = params(p)?;
            match (&u.path, &u.source) {
                (Some(path), _) => {
                    let cur = v.read(path)?;
                    let next = crate::bases::update_view(&cur.content, u.view.as_deref(), &u.set)
                        .map_err(invalid)?;
                    if next != cur.content {
                        v.write(path, &next, Some(&cur.hash), false)?;
                    }
                    Ok(json!({ "source": next }))
                }
                (None, Some(src)) => Ok(json!({
                    "source": crate::bases::update_view(src, u.view.as_deref(), &u.set).map_err(invalid)?
                })),
                (None, None) => Err(invalid("base.update needs a path or a source")),
            }
        }
        "section.set" => {
            // Keys of a section's metadata (P26); null removes one. The heading is found by its
            // text, near `line`.
            #[derive(Deserialize)]
            struct SectionP {
                path: String,
                line: u32,
                raw: String,
                values: serde_json::Map<String, Value>,
            }
            let q: SectionP = params(p)?;
            let cur = v.read(&q.path)?;
            let line = crate::vault::find_line(&cur.content, q.line, &q.raw).ok_or_else(|| {
                RpcError::from(Error::Conflict {
                    path: q.path.clone(),
                    disk_hash: cur.hash.clone(),
                })
            })?;
            let values: Vec<(&str, Value)> = q
                .values
                .iter()
                .map(|(k, v)| (k.as_str(), v.clone()))
                .collect();
            let next = crate::sections::set(&cur.content, line, &values)
                .ok_or_else(|| invalid("no section there, or its metadata does not read"))?;
            let w = v.write(&q.path, &next, Some(&cur.hash), false)?;
            Ok(json!({ "written": next != cur.content, "hash": w.hash }))
        }
        "note.extract" => ok(crate::extract::section(v, &params(p)?)?),
        "note.set_property" => {
            // One frontmatter property of a note (a database cell); null empties it.
            #[derive(Deserialize)]
            struct PropP {
                path: String,
                key: String,
                value: Value,
                #[serde(default)]
                remove: bool,
            }
            let q: PropP = params(p)?;
            let cur = v.read(&q.path)?;
            let value = (!q.remove).then_some(&q.value);
            let next = v.with_property(&q.path, &cur.content, &q.key, value)?;
            if next == cur.content {
                return Ok(json!({ "written": false }));
            }
            let w = v.write(&q.path, &next, Some(&cur.hash), false)?;
            Ok(json!({ "written": true, "hash": w.hash }))
        }
        "base.properties" => {
            #[derive(Deserialize)]
            struct FolderP {
                #[serde(default)]
                folder: String,
            }
            let f: FolderP = params(p)?;
            Ok(json!(crate::bases::properties_in(
                &v.index(),
                f.folder.trim_matches('/')
            )))
        }
        "kernel.list" => {
            let extra = crate::kernel::extra_dirs(&v.config(), v.root());
            ok(json!({ "kernels": crate::kernel::list_kernels(&extra) }))
        }
        "kernel.select"
            if crate::index::FileKind::from_path(&p_path(&p))
                == crate::index::FileKind::Markdown =>
        {
            // A paired note names its kernel in its frontmatter, as Quarto does.
            let KernelSelectP { path, name } = params(p)?;
            let extra = crate::kernel::extra_dirs(&v.config(), v.root());
            let k = crate::kernel::list_kernels(&extra)
                .into_iter()
                .find(|k| k.name == name)
                .ok_or_else(|| invalid(format!("no kernel named {name} is installed")))?;
            let r = v.read(&path)?;
            let text = crate::yamlw::set_property(
                &r.content,
                "jupyter",
                Some(&serde_yaml_ng::Value::String(name.clone())),
            );
            v.write(&path, &text, Some(&r.hash), false)?;
            if v.kernels.status(&path)["name"]
                .as_str()
                .is_some_and(|n| n != name)
            {
                v.kernels.shutdown(&path);
            }
            ok(json!({ "kernel": k }))
        }
        "kernel.select" => {
            let KernelSelectP { path, name } = params(p)?;
            let extra = crate::kernel::extra_dirs(&v.config(), v.root());
            let k = crate::kernel::list_kernels(&extra)
                .into_iter()
                .find(|k| k.name == name)
                .ok_or_else(|| invalid(format!("no kernel named {name} is installed")))?;
            v.update_notebook(&path, |nb| {
                nb.set_kernelspec(&k.name, &k.display_name, &k.language)
            })?;
            if v.kernels.status(&path)["name"]
                .as_str()
                .is_some_and(|n| n != name)
            {
                v.kernels.shutdown(&path);
            }
            ok(json!({ "kernel": k }))
        }
        "kernel.run"
            if crate::index::FileKind::from_path(&p_path(&p))
                == crate::index::FileKind::Markdown =>
        {
            let r: KernelRunP = params(p)?;
            run_paired(v, r)
        }
        "notebook.sync" => {
            // A paired note's sidecar brought up to date, if it has one Ox wrote.
            let PathP { path } = params(p)?;
            let md = v.read(&path)?.content;
            let side = crate::notebook::sidecar_path(&path);
            let synced = match std::fs::read_to_string(v.root().join(&side))
                .ok()
                .and_then(|t| crate::notebook::Notebook::parse(&t).ok())
            {
                Some(nb)
                    if nb.paired_to().as_deref() == path.rsplit('/').next() && !nb.tampered() =>
                {
                    let fm = crate::parse::find_frontmatter(&md)
                        .and_then(|(ys, ye, _, _)| crate::parse::parse_yaml(&md[ys..ye]).ok());
                    match crate::notebook::note_kernel(&path, fm.as_ref(), Some(&md)) {
                        Some(nk) => {
                            let k = v.kernel_for(&nk);
                            v.sync_sidecar(&path, &md, k.as_ref(), None, None)?;
                            true
                        }
                        None => false,
                    }
                }
                _ => false,
            };
            ok(json!({ "synced": synced }))
        }
        "notebook.unpair" => {
            let PathP { path } = params(p)?;
            ok(v.update_notebook(&path, |nb| nb.unpair())?)
        }
        "notebook.cell" => {
            // The cell labelled `label` in a notebook, or in a note's sidecar: what an embed
            // by label shows (`![[Analysis.ipynb#^fig-load]]`). Null when there is none.
            #[derive(Deserialize)]
            struct CellP {
                path: String,
                label: String,
            }
            let CellP { path, label } = params(p)?;
            let Some((notebook, nb)) = v.outputs_notebook(&path) else {
                return ok(Value::Null);
            };
            let Some(cell) = nb.labelled_cell(label.trim_start_matches('^')) else {
                return ok(Value::Null);
            };
            ok(json!({
                "notebook": notebook,
                "language": nb.language(),
                "source": crate::notebook::text_of(cell.get("source")),
                "outputs": cell.get("outputs").map(crate::notebook::J::to_value).unwrap_or(json!([])),
                "widgets": nb.widget_state(),
            }))
        }
        "notebook.to_note" => {
            let PathP { path } = params(p)?;
            ok(json!({ "path": v.notebook_to_note(&path)? }))
        }
        "notebook.to_notebook" => {
            let PathP { path } = params(p)?;
            ok(json!({ "path": v.note_to_notebook(&path)? }))
        }
        "kernel.run" => {
            let KernelRunP { path, keys, .. } = params(p)?;
            let raw = v.read_bytes(&path)?;
            let nb = crate::notebook::Notebook::parse(&String::from_utf8_lossy(&raw))
                .map_err(invalid)?;
            let name = nb.kernel_name().ok_or_else(|| RpcError {
                code: "no_kernel".into(),
                message: "Choose a kernel for this notebook first".into(),
                data: None,
            })?;
            let extra = crate::kernel::extra_dirs(&v.config(), v.root());
            let k = crate::kernel::list_kernels(&extra)
                .into_iter()
                .find(|k| k.name == name)
                .ok_or_else(|| RpcError {
                    code: "kernel_missing".into(),
                    message: format!(
                        "The kernel “{name}” this notebook uses is not installed here. Choose another, or \
                         install it (for Python: python -m ipykernel install --user --name {name})."
                    ),
                    data: Some(json!({ "name": name })),
                })?;
            let cells: Vec<(String, String)> = keys
                .iter()
                .filter_map(|key| nb.code_of(key).map(|code| (key.clone(), code)))
                .collect();
            let (cells, skipped) = without_unevaluated(cells);
            let mut out = v.kernels.run(&path, None, &k, cells);
            out["skipped"] = json!(skipped);
            ok(out)
        }
        "kernel.status" => {
            let PathP { path } = params(p)?;
            ok(v.kernels.status(&path))
        }
        "kernel.interrupt" => {
            let PathP { path } = params(p)?;
            ok(json!({ "ok": v.kernels.interrupt(&path) }))
        }
        "kernel.restart" => {
            let PathP { path } = params(p)?;
            ok(json!({ "ok": v.kernels.restart(&path) }))
        }
        "kernel.shutdown" => {
            let PathP { path } = params(p)?;
            ok(json!({ "ok": v.kernels.shutdown(&path) }))
        }
        "kernel.comm" => {
            let c: KernelCommP = params(p)?;
            let buffers = crate::widgets::decode_buffers(c.buffers.as_ref()).map_err(invalid)?;
            let msg = crate::kernel::CommOut {
                msg_id: c.msg_id,
                msg_type: c.msg_type,
                comm_id: c.comm_id,
                target_name: c.target_name,
                data: c.data,
                metadata: c.metadata,
                buffers,
            };
            ok(json!({ "ok": v.kernels.comm(&c.path, msg) }))
        }
        "kernel.clear" => {
            let KernelClearP { path, keys } = params(p)?;
            let w = v.update_notebook(&path, |nb| {
                let keys = keys.unwrap_or_else(|| nb.code_keys());
                let mut changed = false;
                for k in keys {
                    changed |= nb.set_outputs(&k, vec![], None);
                }
                // Widgets no output shows any more are not kept.
                changed | v.kernels.save_widgets_into(&path, nb)
            })?;
            ok(w)
        }
        "depth.render" => {
            // 3DMD: a note (or text) at a depth, and the depths it uses.
            let DepthP { path, text, depth } = params(p)?;
            let text = match (text, path) {
                (Some(t), _) => t,
                (None, Some(path)) => v.read(&path)?.content,
                (None, None) => return Err(invalid("give a path or a text")),
            };
            let body = crate::parse::find_frontmatter(&text)
                .map(|(_, _, b, _)| &text[b..])
                .unwrap_or(&text);
            let levels = crate::depth::parse(body).levels();
            let rendered = depth.map(|d| crate::depth::render_text(&text, d));
            ok(json!({ "levels": levels, "text": rendered }))
        }
        "markdown.html" => {
            // Markdown to HTML; raw HTML in it is shown as text.
            #[derive(Deserialize)]
            struct MdP {
                text: String,
            }
            let m: MdP = params(p)?;
            Ok(json!({ "html": crate::export::markdown_to_safe_html(&m.text) }))
        }
        "syncthing.status" => Ok(crate::syncthing::status(v)),
        "syncthing.scan" => {
            // Scan notes now (vault paths), or the whole vault.
            #[derive(Deserialize)]
            struct ScanP {
                #[serde(default)]
                paths: Vec<String>,
            }
            let s: ScanP = params(p)?;
            crate::syncthing::scan(v, &s.paths).map_err(syncthing_error)
        }
        "syncthing.conflicts" => Ok(json!(crate::syncthing::conflicts(v))),
        "syncthing.open" => {
            // Syncthing's web page, in the system's browser (the app); the UI opens it itself
            // in a browser.
            let url = crate::syncthing::gui_url(v).map_err(syncthing_error)?;
            open_external(&url).map_err(|e| invalid(e.to_string()))?;
            Ok(json!({ "url": url }))
        }
        // This device's SSH key and the servers it knows, for Ox's own Git.
        m if m.starts_with("setup.ssh_") => crate::setup::ssh(&m["setup.".len()..], p),
        "git.status" => {
            // Every repository's status; with `repo`, that one's.
            let RepoP { repo } = params(p)?;
            match repo {
                None => Ok(crate::git::status(v)),
                Some(f) => {
                    let r = crate::git::pick(v, Some(&f)).map_err(git_error)?;
                    Ok(crate::git::status_of(v, r))
                }
            }
        }
        "git.message" => {
            let RepoP { repo } = params(p)?;
            let r = crate::git::pick(v, repo.as_deref()).map_err(git_error)?;
            Ok(crate::git::default_message(v, r))
        }
        "git.sync" => {
            let RepoP { repo } = params(p)?;
            let r = crate::git::pick(v, repo.as_deref()).map_err(git_error)?;
            crate::git::sync(v, r).map_err(git_error)
        }
        "git.commit" => {
            #[derive(Deserialize)]
            struct CommitP {
                message: Option<String>,
                repo: Option<String>,
            }
            let c: CommitP = params(p)?;
            let r = crate::git::pick(v, c.repo.as_deref()).map_err(git_error)?;
            crate::git::commit(v, r, c.message.as_deref()).map_err(git_error)
        }
        "git.pull" => {
            let RepoP { repo } = params(p)?;
            let r = crate::git::pick(v, repo.as_deref()).map_err(git_error)?;
            crate::git::pull(v, r).map_err(git_error)
        }
        "git.push" => {
            let RepoP { repo } = params(p)?;
            let r = crate::git::pick(v, repo.as_deref()).map_err(git_error)?;
            crate::git::push(v, r).map_err(git_error)
        }
        "git.show" => {
            let PathP { path } = params(p)?;
            crate::git::show(v, &path).map_err(git_error)
        }
        "git.version" => {
            // A note as a commit left it, and before it: for its history.
            #[derive(Deserialize)]
            struct VersionP {
                path: String,
                id: String,
            }
            let r: VersionP = params(p)?;
            crate::git::version(v, &r.path, &r.id).map_err(git_error)
        }
        "git.blame" => {
            let PathP { path } = params(p)?;
            crate::git::blame(v, &path).map_err(git_error)
        }
        "people.me" => {
            // Who you are: for a note (its repository's Git settings), or for the vault.
            #[derive(Deserialize)]
            struct MeP {
                path: Option<String>,
            }
            let m: MeP = params(p)?;
            Ok(json!(crate::people::me(v, m.path.as_deref())))
        }
        "people.list" => {
            // The roster (P14): everyone in `[people."Name"]`, who you are, the teams,
            // and `[plugins.team]`.
            let t = v.team();
            Ok(json!({
                "people": t.roster.members,
                "me": t.roster.me,
                "teams": t.roster.teams(),
                "settings": t.settings,
            }))
        }
        "people.resolve" => {
            // The name a person goes by, for a name, an alias, a GitHub login or an address.
            #[derive(Deserialize)]
            struct ResolveP {
                name: String,
            }
            let r: ResolveP = params(p)?;
            let t = v.team();
            Ok(json!({
                "name": t.roster.resolve(&r.name),
                "person": t.roster.find(&r.name),
            }))
        }
        "people.set" => {
            // Add, change, rename or remove one person's entry in `.ox/config.toml`.
            #[derive(Deserialize)]
            struct PersonP {
                name: String,
                #[serde(default)]
                values: serde_json::Map<String, Value>,
                #[serde(default)]
                rename: Option<String>,
                #[serde(default)]
                remove: bool,
            }
            let r: PersonP = params(p)?;
            let path = ".ox/config.toml";
            let current = std::fs::read_to_string(v.root().join(path)).ok();
            let text = crate::people::with_person(
                current.as_deref(),
                &r.name,
                &r.values,
                r.rename.as_deref(),
                r.remove,
            )
            .map_err(invalid)?;
            v.write(path, &text, None, true)?;
            v.reload_config();
            Ok(config_payload(v))
        }
        "team.load" => {
            // People × weeks (or a project's iterations): capacity, load, unestimated tasks.
            #[derive(Deserialize)]
            struct LoadP {
                #[serde(default)]
                team: String,
                #[serde(default)]
                from: Option<String>,
                #[serde(default)]
                weeks: Option<usize>,
                #[serde(default)]
                source: Option<String>,
            }
            let l: LoadP = params(p)?;
            let today = Vault::today();
            let from = match l.from.as_deref() {
                Some(d) if !d.is_empty() => NaiveDate::parse_from_str(d, "%Y-%m-%d")
                    .map_err(|_| invalid(format!("not a date: {d}")))?,
                _ => today,
            };
            let n = l.weeks.unwrap_or(6).clamp(1, 52);
            let source = l.source.as_deref().filter(|s| !s.is_empty());
            let (people, work) = crate::team::plan::scope(v, &l.team, source, today);
            let mut columns = source
                .map(|s| crate::team::plan::iteration_columns(v, s, from, n))
                .unwrap_or_default();
            let by = if columns.is_empty() {
                "weeks"
            } else {
                "iterations"
            };
            if columns.is_empty() {
                columns = crate::team::plan::weeks(from, n);
            }
            let team = v.team();
            let load = crate::team::plan::load(&team, &people, &work, &columns, today);
            let tasks: serde_json::Map<String, Value> = work
                .iter()
                .map(|w| {
                    let mut t = json!(w.task);
                    t["key"] = json!(w.key);
                    t["plan_hours"] = json!(w.hours);
                    t["estimated"] = json!(w.estimated);
                    (w.key.clone(), t)
                })
                .collect();
            Ok(json!({
                "by": by,
                "today": today.to_string(),
                "columns": load.columns,
                "rows": load.rows,
                "unassigned": load.unassigned,
                "tasks": tasks,
                "teams": team.roster.teams(),
                "me": team.roster.me,
            }))
        }
        "team.forecast" => {
            // One person's open tasks, ranked, with the day each would be done.
            #[derive(Deserialize)]
            struct ForecastP {
                person: String,
                #[serde(default)]
                source: Option<String>,
            }
            let f: ForecastP = params(p)?;
            let today = Vault::today();
            let team = v.team();
            let name = team.roster.resolve(&f.person);
            let source = f.source.as_deref().filter(|s| !s.is_empty());
            // Everyone is forecast, so a task waits for a colleague's (P20).
            let (mut people, work) = crate::team::plan::scope(v, "", source, today);
            let person = crate::team::plan::Person::named(&team, &name);
            let at = match people
                .iter()
                .position(|q| q.name.eq_ignore_ascii_case(&name))
            {
                Some(i) => i,
                None => {
                    people.push(person.clone());
                    people.len() - 1
                }
            };
            let deps = v.task_graph();
            let tasks = crate::team::plan::forecast_all(&team, &people, &work, Some(&deps), today)
                .swap_remove(at);
            Ok(
                json!({ "person": name, "week_hours": person.week_hours, "today": today.to_string(), "tasks": tasks }),
            )
        }
        "team.forecasts" => {
            // Every person's forecast finish of each of their tasks, by the task's key (the
            // timeline's marks): a shared task is done when its last part is.
            let today = Vault::today();
            let team = v.team();
            let (people, work) = crate::team::plan::scope(v, "", None, today);
            let mut out: std::collections::BTreeMap<String, Value> = Default::default();
            let deps = v.task_graph();
            for list in crate::team::plan::forecast_all(&team, &people, &work, Some(&deps), today) {
                for f in list {
                    let later = match out.get(&f.key) {
                        None => true,
                        Some(prev) => match (prev["finish"].as_str(), f.finish) {
                            (Some(a), Some(b)) => b.to_string().as_str() > a,
                            (Some(_), None) => true,
                            _ => false,
                        },
                    };
                    if later {
                        out.insert(
                            f.key.clone(),
                            json!({ "finish": f.finish, "at_risk": f.at_risk }),
                        );
                    }
                }
            }
            Ok(json!({ "today": today.to_string(), "finishes": out }))
        }
        "team.free" => {
            // Each person's free hours this week (capacity less load), for the assign picker.
            let today = Vault::today();
            let (people, work) = crate::team::plan::scope(v, "", None, today);
            let team = v.team();
            let free = crate::team::plan::free_hours(&team, &people, &work, today);
            Ok(json!({ "free": free }))
        }
        "github.status" => {
            crate::github::load_cache(v);
            Ok(crate::github::status(v))
        }
        "github.sync" => {
            // Pull (not within a minute of the last, unless `force`), then push what waits.
            #[derive(Deserialize)]
            struct SyncP {
                #[serde(default)]
                force: bool,
            }
            let s: SyncP = params(p)?;
            crate::github::pull(v, s.force).map_err(github_error)?;
            crate::github::push(v).map_err(github_error)
        }
        "github.push" => crate::github::push(v).map_err(github_error),
        "github.projects" => {
            // An owner's projects, to add one.
            #[derive(Deserialize)]
            struct OwnerP {
                owner: String,
            }
            let o: OwnerP = params(p)?;
            crate::github::list_projects(v, o.owner.trim()).map_err(github_error)
        }
        "github.fields" => {
            // A project's fields, and the mapping Ox proposes.
            let r: ProjectRefP = params(p)?;
            crate::github::project_fields(v, r.owner.trim(), r.number).map_err(github_error)
        }
        "github.set_project" => {
            // A project added, its mapping changed (`project`), or taken out (`remove`).
            #[derive(Deserialize)]
            struct SetP {
                owner: String,
                number: u64,
                #[serde(default)]
                project: Option<crate::github::ProjectConfig>,
                #[serde(default)]
                remove: bool,
            }
            let s: SetP = params(p)?;
            if !s.remove && s.project.is_none() {
                return Err(invalid("give the project's mapping, or remove"));
            }
            let project = (!s.remove).then_some(s.project).flatten();
            crate::github::set_project(v, s.owner.trim(), s.number, project.as_ref())
                .map_err(github_error)?;
            Ok(config_payload(v))
        }
        "github.set_search" => {
            // A search added or changed (found by `name`), or taken out.
            #[derive(Deserialize)]
            struct SetP {
                name: String,
                #[serde(default)]
                search: Option<crate::github::SearchConfig>,
                #[serde(default)]
                remove: bool,
            }
            let s: SetP = params(p)?;
            let search = (!s.remove).then_some(s.search).flatten();
            if !s.remove && search.is_none() {
                return Err(invalid("give the search, or remove"));
            }
            crate::github::set_search(v, s.name.trim(), search.as_ref()).map_err(github_error)?;
            Ok(config_payload(v))
        }
        "github.drop" => {
            let i: NumIdP = params(p)?;
            let dropped = crate::github::drop_edit(v, i.id);
            v.sources_changed(
                "github:",
                crate::github::status(v)["pending"]
                    .as_array()
                    .map_or(0, Vec::len),
            );
            Ok(json!({ "dropped": dropped }))
        }
        "github.push_mine" => {
            // A conflict's edit, pushed whatever GitHub has now.
            let i: NumIdP = params(p)?;
            crate::github::push_mine(v, i.id).map_err(invalid)?;
            crate::github::push(v).map_err(github_error)
        }
        "github.new_item" => {
            // An item in a project: an issue in `repository` (else the project's), or a draft
            // (always, with `draft`). With `line`, from a task line: its text, dates, priority,
            // estimate and assignees.
            #[derive(Deserialize)]
            struct NewP {
                source: String,
                #[serde(default)]
                title: String,
                #[serde(default)]
                line: Option<String>,
                #[serde(default)]
                repository: Option<String>,
                #[serde(default)]
                draft: bool,
                #[serde(default)]
                fields: crate::tasks::FieldEdits,
            }
            let n: NewP = params(p)?;
            let (title, fields) = match &n.line {
                Some(l) => crate::github::from_line(l)
                    .ok_or_else(|| invalid("not a task line".to_string()))?,
                None => (n.title.clone(), n.fields.clone()),
            };
            crate::github::new_item(
                v,
                &n.source,
                &title,
                n.repository.as_deref(),
                n.draft,
                &fields,
            )
            .map_err(github_error)
        }
        "github.item" => {
            // The item a `gh_ticket` names (or a note's), with the notes and tasks tied to it.
            #[derive(Deserialize)]
            struct ItemP {
                #[serde(default)]
                ticket: Option<String>,
                #[serde(default)]
                path: Option<String>,
            }
            let i: ItemP = params(p)?;
            let ticket = i.ticket.or_else(|| {
                i.path
                    .as_deref()
                    .and_then(|p| crate::github::note_ticket(v, p))
            });
            let Some(ticket) = ticket else {
                return Ok(json!({ "ticket": null, "item": null, "companions": [] }));
            };
            crate::github::load_cache(v);
            let item = crate::github::find_item(v, &ticket);
            let title = item
                .as_ref()
                .and_then(|e| v.index().sources.get(&e.source).map(|t| t.title.clone()));
            Ok(json!({
                "ticket": ticket,
                "key": crate::github::ticket_key(&ticket),
                "item": item,
                "source_title": title,
                "companions": crate::github::companions(v, &ticket),
            }))
        }
        "agents.changes" => Ok(json!({ "changes": crate::agent_changes::list(v) })),
        "capture.add" => {
            // Into the inbox: text, and a picture or file (base64) with its extension.
            let (c, bytes) = capture_params(p)?;
            let file = c.ext.as_deref().zip(bytes.as_deref());
            ok(crate::inbox::capture(
                v,
                &c.text,
                c.source.as_deref().unwrap_or("ox"),
                file,
            )?)
        }
        "review.items" => Ok(json!({ "items": crate::inbox::items(v) })),
        "review.status" => ok(crate::inbox::status(v)),
        "review.act" => {
            let a: crate::inbox::Act = params(p)?;
            ok(crate::inbox::act(v, &a)?)
        }
        "review.undo" => {
            #[derive(Deserialize)]
            struct UndoP {
                steps: Vec<crate::inbox::Step>,
            }
            let u: UndoP = params(p)?;
            crate::inbox::undo(v, &u.steps)?;
            Ok(json!({}))
        }
        "review.finish" => Ok(json!({ "last": crate::inbox::finish(v)? })),
        "comments.edit" => {
            // An edit to the comments in an open note's text (the editor's, unsaved changes and
            // all): the changes to make, in the editor's offsets. You sign what you add.
            #[derive(Deserialize)]
            struct EditP {
                path: String,
                text: String,
                op: crate::comments::Op,
            }
            let e: EditP = params(p)?;
            let kind = comment_kind(&e.path)?;
            let me = crate::people::me(v, Some(&e.path));
            // Labels the threads on its code already have (kept outside the text).
            let reserved = crate::comments::code_ids(v, &e.path);
            let r = crate::comments::edit_reserving(
                kind,
                &e.text,
                &e.op,
                &me.name,
                &crate::comments::now(),
                &reserved,
            )
            .map_err(invalid)?;
            Ok(json!({
                "id": r.id,
                "changes": crate::comments::for_editor(&e.text, &r.changes),
                "who": me.name,
            }))
        }
        "comments.list" => {
            // A note's threads, as saved: its footnotes' and its code's.
            let PathP { path } = params(p)?;
            comment_kind(&path)?;
            Ok(json!(crate::comments::note_threads(v, &path)?))
        }
        "comments.cell" => {
            // A thread on code (a notebook's code cell, a paired note's code block), kept in
            // the cell's metadata. The editor saves the note first, so `key` (a notebook's
            // cell) or `block` (a paired note's code block, from 0) and the line are the ones
            // on disk. You sign what you add.
            #[derive(Deserialize)]
            struct CellP {
                path: String,
                #[serde(default)]
                key: Option<String>,
                #[serde(default)]
                block: Option<usize>,
                op: crate::comments::cells::CellOp,
            }
            let c: CellP = params(p)?;
            let me = crate::people::me(v, Some(&c.path));
            let id =
                crate::comments::edit_cell(v, &c.path, c.key.as_deref(), c.block, &c.op, &me.name)?;
            Ok(json!({ "id": id, "who": me.name }))
        }
        "comments.all" => Ok(json!(crate::comments::all(v))),
        "git.resolve" => {
            // A conflicted file settled: its text as resolved, or deleted.
            #[derive(Deserialize)]
            struct ResolveP {
                path: String,
                content: Option<String>,
                #[serde(default)]
                delete: bool,
            }
            let r: ResolveP = params(p)?;
            if r.content.is_none() && !r.delete {
                return Err(invalid("give the resolved content, or delete: true"));
            }
            crate::git::resolve(v, &r.path, r.content.as_deref()).map_err(git_error)
        }
        "git.abort" => {
            let RepoP { repo } = params(p)?;
            let r = crate::git::pick(v, repo.as_deref()).map_err(git_error)?;
            crate::git::abort(v, r).map_err(git_error)
        }
        "git.conflict" => {
            // A conflicted file's text with its markers (settings in hidden folders too).
            let PathP { path } = params(p)?;
            crate::git::conflict_text(v, &path).map_err(git_error)
        }
        "git.log" => {
            // A repository's last commits, or a file's (its repository found from its path).
            #[derive(Deserialize)]
            struct LogP {
                repo: Option<String>,
                path: Option<String>,
                limit: Option<usize>,
            }
            let l: LogP = params(p)?;
            let r = match (&l.path, &l.repo) {
                (Some(path), None) => crate::git::owner(v, path),
                _ => crate::git::pick(v, l.repo.as_deref()),
            }
            .map_err(git_error)?;
            crate::git::log(v, r, l.path.as_deref(), l.limit.unwrap_or(10)).map_err(git_error)
        }
        "git.repos" => Ok(crate::git::list_repos(v)),
        "git.repos.set" => {
            // A repository added to the list, its settings changed, or taken off.
            #[derive(Deserialize)]
            struct SetP {
                folder: String,
                #[serde(default)]
                values: serde_json::Map<String, Value>,
                #[serde(default)]
                device: serde_json::Map<String, Value>,
                #[serde(default)]
                remove: bool,
            }
            let s: SetP = params(p)?;
            crate::git::set_repo(v, &s.folder, &s.values, &s.device, s.remove).map_err(git_error)
        }
        "agent.models" => {
            #[derive(Deserialize)]
            struct ModelsP {
                #[serde(default)]
                url: String,
            }
            let m: ModelsP = params(p)?;
            let models = crate::agent::models(&m.url).map_err(|e| RpcError {
                code: "unreachable".into(),
                message: e,
                data: None,
            })?;
            Ok(json!({ "models": models }))
        }
        "agent.agents" => Ok(json!({ "agents": crate::agent::agents(v) })),
        "agent.sessions" => Ok(crate::agent::sessions(v)),
        "agent.open" => {
            let a: AgentIdP = params(p)?;
            crate::agent::open(&v.arc(), &a.session).map_err(invalid)
        }
        "agent.new" => {
            #[derive(Deserialize)]
            struct NewP {
                #[serde(default)]
                agent: String,
                #[serde(default)]
                model: String,
                /// `notes` for a notes-only conversation (P21); empty for the whole vault.
                #[serde(default)]
                access: String,
                #[serde(default)]
                notes: Vec<String>,
            }
            let n: NewP = params(p)?;
            crate::agent::new(&v.arc(), &n.agent, &n.model, &n.access, &n.notes).map_err(invalid)
        }
        "agent.set_notes" => {
            #[derive(Deserialize)]
            struct NotesP {
                session: String,
                notes: Vec<String>,
            }
            let a: NotesP = params(p)?;
            crate::agent::set_notes(&v.arc(), &a.session, &a.notes).map_err(invalid)
        }
        "agent.prompt" => {
            // Starts a turn; what happens comes as `agent` events for the conversation.
            #[derive(Deserialize)]
            struct PromptP {
                session: String,
                text: String,
                #[serde(default)]
                context: String,
                /// The note the context is about; a notes-only conversation gets the context
                /// only when it is one of its notes.
                #[serde(default)]
                context_note: String,
                #[serde(default)]
                settings: crate::agent::OllamaSettings,
            }
            let q: PromptP = params(p)?;
            crate::agent::prompt(
                &v.arc(),
                &q.session,
                &q.text,
                &q.context,
                &q.context_note,
                q.settings,
            )
            .map_err(invalid)?;
            Ok(json!({ "started": true }))
        }
        "agent.cancel" => {
            let a: AgentIdP = params(p)?;
            Ok(json!({ "cancelled": crate::agent::cancel(&v.arc(), &a.session).map_err(invalid)? }))
        }
        "agent.permission" => {
            #[derive(Deserialize)]
            struct PermP {
                session: String,
                request: u64,
                #[serde(default)]
                option: Option<String>,
            }
            let a: PermP = params(p)?;
            Ok(
                json!({ "answered": crate::agent::answer(&v.arc(), &a.session, a.request, a.option).map_err(invalid)? }),
            )
        }
        "agent.set_option" => {
            #[derive(Deserialize)]
            struct OptP {
                session: String,
                option: String,
                value: String,
            }
            let a: OptP = params(p)?;
            crate::agent::set_option(&v.arc(), &a.session, &a.option, &a.value).map_err(invalid)
        }
        "agent.rename" => {
            #[derive(Deserialize)]
            struct RenameP {
                session: String,
                title: String,
            }
            let a: RenameP = params(p)?;
            crate::agent::rename(&v.arc(), &a.session, &a.title).map_err(invalid)
        }
        "agent.delete" => {
            let a: AgentIdP = params(p)?;
            Ok(json!({ "deleted": crate::agent::delete(&v.arc(), &a.session).map_err(invalid)? }))
        }
        "agent.check" => {
            #[derive(Deserialize)]
            struct CheckP {
                agent: String,
            }
            let a: CheckP = params(p)?;
            crate::agent::check(&v.arc(), &a.agent).map_err(invalid)
        }
        "agent.shutdown" => {
            v.agents.shutdown();
            Ok(json!({}))
        }
        "export.render" => {
            // The note as Markdown, or as an HTML document (for HTML and PDF).
            let e: ExportP = params(p)?;
            let format = export_format(&e.format)?;
            let r = crate::export::render(v, &e.path, format, &e.options)?;
            let target = crate::export::target(&e.folder, &e.path, format)?;
            Ok(json!({
                "title": r.title,
                "text": r.text,
                "needs_render": r.needs_render,
                "target": target.to_string_lossy(),
                "exists": target.exists(),
            }))
        }
        "export.target" => {
            let e: ExportP = params(p)?;
            let format = export_format(&e.format)?;
            let target = crate::export::target(&e.folder, &e.path, format)?;
            Ok(json!({
                "target": target.to_string_lossy(),
                "exists": target.exists(),
                "browser": crate::export::find_browser().map(|b| b.to_string_lossy().into_owned()),
            }))
        }
        "export.save" => {
            // Write what export.render produced (after the editor typeset maths); PDF prints it.
            let e: ExportSaveP = params(p)?;
            let format = export_format(&e.format)?;
            let target = crate::export::target(&e.folder, &e.path, format)?;
            crate::export::save(&target, format, &e.content).map_err(|m| RpcError {
                code: if format == crate::export::Format::Pdf
                    && crate::export::find_browser().is_none()
                {
                    "no_browser".into()
                } else {
                    "export_failed".into()
                },
                message: m,
                data: None,
            })?;
            let references =
                crate::export::save_references(v, &target, format, &e.content).map_err(invalid)?;
            Ok(
                json!({ "path": target.to_string_lossy(), "references": references.map(|p| p.to_string_lossy().into_owned()) }),
            )
        }
        "export.open" => {
            // Open an exported file (or its folder) with the system's default app.
            #[derive(Deserialize)]
            struct OpenP {
                path: String,
                #[serde(default)]
                folder: bool,
            }
            let o: OpenP = params(p)?;
            let path = std::path::PathBuf::from(&o.path);
            let what = if o.folder {
                path.parent().map(|d| d.to_path_buf()).unwrap_or(path)
            } else {
                path
            };
            if !what.is_absolute() || !what.exists() {
                return Err(invalid(format!("{} does not exist", what.display())));
            }
            open_external(&what).map_err(|e| invalid(e.to_string()))?;
            Ok(json!({}))
        }
        "sendto.programs" => {
            // The programs a note has options for, with their command lines (Send to).
            let PathP { path } = params(p)?;
            ok(crate::sendto::programs(v, &path).map_err(sendto_error)?)
        }
        "sendto.run" => {
            // Run one. A command line this device has not approved is refused unless `approve`
            // says the person has just seen it.
            // With `project`, the whole Quarto project the note is in (`quarto render` there).
            #[derive(Deserialize)]
            struct RunP {
                path: String,
                program: String,
                #[serde(default)]
                approve: bool,
                #[serde(default)]
                project: bool,
            }
            let r: RunP = params(p)?;
            let inv = if r.project {
                crate::sendto::plan_project(v, &r.path, &r.program)
            } else {
                crate::sendto::plan(v, &r.path, &r.program, &[])
            }
            .map_err(sendto_error)?;
            if !crate::sendto::is_approved(v, &inv) {
                if !r.approve {
                    return Err(RpcError {
                        code: "not_approved".into(),
                        message: format!(
                            "This command line is new on this device, or its options changed: {}",
                            inv.line
                        ),
                        data: Some(
                            json!({ "line": inv.line, "cwd": inv.cwd, "once": inv.scope.is_empty() }),
                        ),
                    });
                }
                crate::sendto::approve(v, &inv);
            }
            ok(crate::sendto::run(&inv).map_err(sendto_error)?)
        }
        "linter.config" => {
            // The linter config at the vault's root (the Lint plugin), or null.
            ok(json!({ "file": crate::linter::config_file(v) }))
        }
        "linter.write_config" => {
            // The Lint plugin's starting config, where the vault has no linter config.
            let file = crate::linter::write_starting_config(v).map_err(sendto_error)?;
            ok(json!({ "file": file }))
        }
        "sendto.plan_folder" => {
            // The command line that runs a program on a folder's notes ("" for the vault), for a
            // terminal: the linter's, approved as for every note. Refused when not approved,
            // unless `approve` says the person has just seen it.
            #[derive(Deserialize)]
            struct FolderP {
                program: String,
                #[serde(default)]
                folder: String,
                #[serde(default)]
                approve: bool,
            }
            let r: FolderP = params(p)?;
            let inv = crate::sendto::plan_folder(v, &r.program, &r.folder).map_err(sendto_error)?;
            if !crate::sendto::is_approved(v, &inv) {
                if !r.approve {
                    return Err(RpcError {
                        code: "not_approved".into(),
                        message: format!("This command line is new on this device: {}", inv.line),
                        data: Some(json!({ "line": inv.line, "cwd": inv.cwd, "once": true })),
                    });
                }
                crate::sendto::approve(v, &inv);
            }
            ok(json!({ "line": inv.line, "cwd": inv.cwd }))
        }
        "daily.list" => {
            // Daily notes between two dates (inclusive), for the calendar.
            let r: DailyRangeP = params(p)?;
            let from = parse_day(&Some(r.from))?;
            let to = parse_day(&Some(r.to))?;
            let cfg = v.config();
            let idx = v.index();
            let notes: Vec<Value> = daily::all(&idx, &cfg.daily)
                .range(from..=to)
                .map(|(d, path)| {
                    let size = idx.files.get(path).map(|e| e.size).unwrap_or(0);
                    json!({ "date": d.format("%Y-%m-%d").to_string(), "path": path, "size": size })
                })
                .collect();
            Ok(json!({ "notes": notes, "today": Vault::today().format("%Y-%m-%d").to_string() }))
        }
        "daily.adjacent" => {
            let a: AdjacentP = params(p)?;
            let cfg = v.config();
            let idx = v.index();
            Ok(
                json!({ "path": daily::adjacent(&idx, &cfg.daily, a.path.as_deref(), a.dir, Vault::today()) }),
            )
        }
        "template.list" => Ok(json!(v.templates())),
        "template.render" => {
            let t: TemplateP = params(p)?;
            let date = parse_day(&t.date)?;
            let title = if t.title.is_empty() {
                link_name(&t.template).to_string()
            } else {
                t.title
            };
            ok(v.render_template_with(
                &t.template,
                &title,
                date,
                &t.path,
                t.interactive,
                &t.inputs,
            )?)
        }
        "keymap.import_obsidian" => {
            let ImportP { force } = params(p)?;
            let json = std::fs::read_to_string(v.root().join(".obsidian/hotkeys.json"))
                .map_err(|_| RpcError::from(Error::NotFound(".obsidian/hotkeys.json".into())))?;
            let imp = hotkeys::import_obsidian(&json).map_err(invalid)?;
            if v.root().join(".ox/keymap.toml").exists() && !force {
                return Err(RpcError::from(Error::Exists(".ox/keymap.toml".into())));
            }
            let text = hotkeys::keymap_toml(
                &imp.bindings,
                &imp.skipped,
                &format!(
                    "Imported from .obsidian/hotkeys.json on {}.",
                    Vault::today()
                ),
            );
            v.write(".ox/keymap.toml", &text, None, true)?;
            Ok(
                json!({ "path": ".ox/keymap.toml", "imported": imp.bindings.len(), "skipped": imp.skipped.iter().map(|(id, _)| id).collect::<Vec<_>>() }),
            )
        }
        "config.ensure" => {
            // Create .ox/config.toml or .ox/keymap.toml if missing, so they can be edited.
            let EnsureP { file } = params(p)?;
            let (path, text) = match file.as_str() {
                "config" => (".ox/config.toml", crate::config::to_toml(&v.config())),
                "keymap" => {
                    let km = hotkeys::load(v.root());
                    let header = if km.source == "obsidian" { format!("Imported from .obsidian/hotkeys.json on {}.", Vault::today()) } else { String::new() };
                    let skipped = std::fs::read_to_string(v.root().join(".obsidian/hotkeys.json")).ok().and_then(|j| hotkeys::import_obsidian(&j).ok()).map(|i| i.skipped).unwrap_or_default();
                    (".ox/keymap.toml", hotkeys::keymap_toml(&km.bindings, &skipped, &header))
                }
                "vimrc" => (".ox/vimrc", "\" Ox vimrc: map, nmap, imap, vmap, noremap forms, unmap, let mapleader, set clipboard=unnamedplus,\n\" and exmap <name> <command-id> to run any Ox command (see the command palette for IDs).\n\" Example:\n\"   exmap today daily:today\n\"   nmap <Space>d :today<CR>\n".to_string()),
                other => return Err(invalid(format!("unknown config file {other}"))),
            };
            let created = !v.root().join(path).exists();
            if created {
                v.write(path, &text, None, false)?;
            }
            Ok(json!({ "path": path, "created": created }))
        }
        "workspace.save" => {
            let WorkspaceP { workspace } = params(p)?;
            let text = serde_json::to_string_pretty(&workspace)
                .map_err(|e| invalid(e.to_string()))?
                + "\n";
            match v.device_dir() {
                Some(dir) => {
                    std::fs::create_dir_all(&dir).map_err(|e| RpcError::from(Error::Io(e)))?;
                    std::fs::write(dir.join("workspace.json"), text)
                        .map_err(|e| RpcError::from(Error::Io(e)))?;
                }
                None => {
                    v.write(".ox/workspace.json", &text, None, true)?;
                }
            }
            Ok(Value::Null)
        }
        _ => Err(RpcError {
            code: "unknown_method".into(),
            message: format!("unknown method {method}"),
            data: None,
        }),
    }
}

fn git_error(p: crate::git::Problem) -> RpcError {
    RpcError {
        code: p.code.into(),
        // The Logbook's gate's problems, when it refused a commit or a push.
        data: (!p.problems.is_empty()).then(|| json!({ "problems": p.problems })),
        message: p.message,
    }
}

fn sendto_error(p: crate::sendto::Problem) -> RpcError {
    RpcError {
        code: p.code.into(),
        message: p.message,
        data: None,
    }
}

fn github_error(p: crate::github::Problem) -> RpcError {
    RpcError {
        code: p.kind.into(),
        message: p.message,
        data: None,
    }
}

fn syncthing_error(p: crate::syncthing::Problem) -> RpcError {
    RpcError {
        code: p.code.into(),
        message: p.message,
        data: None,
    }
}

/// The `path` parameter of a call, to pick how to handle it.
fn p_path(p: &Value) -> String {
    p.get("path")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// Run a paired note's code blocks: bring its sidecar up to date, then run them in its kernel
/// with outputs going to the sidecar.
fn run_paired(v: &Vault, r: KernelRunP) -> Result<Value, RpcError> {
    let md = v.read(&r.path)?.content;
    let fm = crate::parse::find_frontmatter(&md)
        .and_then(|(ys, ye, _, _)| crate::parse::parse_yaml(&md[ys..ye]).ok());
    let nk = crate::notebook::note_kernel(&r.path, fm.as_ref(), Some(&md))
        .ok_or_else(|| invalid("add jupyter: to the note's frontmatter to run it"))?;
    // A `.qmd` note names no kernel: one for its cells' language, if one is installed.
    if nk.name.is_empty()
        && let Some(lang) = &nk.language
    {
        return v.kernel_for(&nk).map_or_else(
            || {
                Err(RpcError {
                    code: "no_kernel".into(),
                    message: format!(
                        "No Jupyter kernel for {lang} is installed here: install one, or choose a kernel for this note (jupyter: in its frontmatter)"
                    ),
                    data: None,
                })
            },
            |k| run_paired_in(v, r, &md, k),
        );
    }
    let name = nk.name;
    if name.is_empty() {
        return Err(RpcError {
            code: "no_kernel".into(),
            message: "Choose a kernel for this note first".into(),
            data: None,
        });
    }
    let k = crate::kernel::find_kernel(v, &name).ok_or_else(|| RpcError {
        code: "kernel_missing".into(),
        message: format!(
            "The kernel “{name}” this note uses is not installed here. Choose another, or install \
             it (for Python: python -m ipykernel install --user --name {name})."
        ),
        data: Some(json!({ "name": name })),
    })?;
    run_paired_in(v, r, &md, k)
}

fn run_paired_in(
    v: &Vault,
    r: KernelRunP,
    md: &str,
    k: crate::kernel::KernelInfo,
) -> Result<Value, RpcError> {
    let md = md.to_string();
    let (_, keys) = v.sync_sidecar(
        &r.path,
        &md,
        Some(&k),
        r.on_existing.as_deref(),
        r.on_changed.as_deref(),
    )?;
    let code: Vec<String> = crate::notebook::md_cells(&md, &k.language)
        .into_iter()
        .filter(|c| c.kind == crate::notebook::CellKind::Code)
        .map(|c| c.source)
        .collect();
    let cells: Vec<(String, String)> = r
        .blocks
        .iter()
        .filter_map(|&i| Some((keys.get(i)?.clone(), code.get(i)?.clone())))
        .collect();
    let side = crate::notebook::sidecar_path(&r.path);
    let (cells, skipped) = without_unevaluated(cells);
    let mut out = v.kernels.run(&r.path, Some(&side), &k, cells);
    out["notebook"] = v.paired_payload(&r.path, &md).unwrap_or(Value::Null);
    out["skipped"] = json!(skipped);
    Ok(out)
}

/// Cells to run, less those whose options say `#| eval: false` (Quarto never runs them), and
/// how many those were.
fn without_unevaluated(cells: Vec<(String, String)>) -> (Vec<(String, String)>, usize) {
    let n = cells.len();
    let keep: Vec<_> = cells
        .into_iter()
        .filter(|(_, code)| crate::notebook::cell_flag(code, "eval") != Some(false))
        .collect();
    let skipped = n - keep.len();
    (keep, skipped)
}
