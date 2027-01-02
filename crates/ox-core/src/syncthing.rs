//! The Syncthing plugin's half in the core. Syncthing keeps the vault's folder in step across
//! devices by itself; this talks to it through its REST API on this device: how the vault's
//! folder is doing (for the status bar), a scan of each note Ox writes so the change leaves at
//! once, and Syncthing's conflict copies (`Note.sync-conflict-20261201-120000-ABCDEFG.md`), which
//! the index leaves out while the plugin is on and the plugin lists instead.
//!
//! Where Syncthing is: the address and API key in this device's own settings (kept out of the
//! vault, `config::DEVICE_KEYS`), or else Syncthing's own `config.xml` on this computer (the
//! desktop), so it works there with nothing to set. Which folder is the vault's: the one whose
//! path holds the vault, or the ID set in the plugin's settings.

use crate::config::Config;
use crate::vault::{Event, Origin, Vault};
use parking_lot::{Condvar, Mutex, RwLock};
use regex::Regex;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Syncthing's own default for its web page and API.
pub const DEFAULT_ADDRESS: &str = "http://127.0.0.1:8384";
/// How long after a write the scan waits, gathering the writes that follow (autosave).
const SCAN_DELAY: Duration = Duration::from_millis(800);
/// How long the vault's folder, once found, is taken as known.
const FOLDER_TTL: Duration = Duration::from_secs(30);
/// More notes than this in one scan: scan the whole vault instead.
const MAX_SUBS: usize = 100;

/// The plugin's settings (`[plugins.syncthing]`; `address` and `api_key` from this device).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    pub enabled: bool,
    pub address: String,
    pub api_key: String,
    /// The vault's folder ID in Syncthing, when finding it by its path is not enough.
    pub folder: String,
    pub scan_after_save: bool,
}

pub fn settings(cfg: &Config) -> Settings {
    let t = cfg.plugins.get("syncthing");
    let s = |k: &str| {
        t.and_then(|t| t.get(k))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let b = |k: &str, d: bool| {
        t.and_then(|t| t.get(k))
            .and_then(Value::as_bool)
            .unwrap_or(d)
    };
    Settings {
        enabled: b("enabled", false),
        address: s("address"),
        api_key: s("api_key"),
        folder: s("folder"),
        scan_after_save: b("scan_after_save", true),
    }
}

/// Whether conflict copies stay out of the index: while the plugin is on, it lists them.
pub fn hides_conflicts(cfg: &Config) -> bool {
    settings(cfg).enabled
}

// ---------------------------------------------------------------------------------------------
// Conflict copies

static CONFLICT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?)\.sync-conflict-(\d{8})-(\d{6})-([0-9A-Z]{7})(\.[^.]*)?$").unwrap()
});

/// What a conflict copy's name says.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct ConflictName {
    /// The file it is a copy of (for a copy of a copy, the first).
    pub original: String,
    /// When Syncthing found the conflict, `2026-12-01 12:00:00` (that device's time).
    pub when: String,
    /// The short ID Syncthing put in the name.
    pub device: String,
}

/// Whether a vault path is one of Syncthing's conflict copies.
pub fn is_conflict(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.contains(".sync-conflict-") && !name.starts_with('.') && CONFLICT.is_match(name)
}

/// Read a conflict copy's name: Syncthing puts `.sync-conflict-<date>-<time>-<device>` before
/// the file's last extension.
pub fn parse_conflict(rel: &str) -> Option<ConflictName> {
    let (dir, name) = match rel.rsplit_once('/') {
        Some((d, n)) => (Some(d), n),
        None => (None, rel),
    };
    if name.starts_with('.') {
        return None;
    }
    let c = CONFLICT.captures(name)?;
    let strip = |c: &regex::Captures| format!("{}{}", &c[1], c.get(5).map_or("", |m| m.as_str()));
    let mut original = strip(&c);
    while let Some(inner) = CONFLICT.captures(&original) {
        original = strip(&inner);
    }
    let (d, t) = (&c[2], &c[3]);
    Some(ConflictName {
        original: match dir {
            Some(dir) => format!("{dir}/{original}"),
            None => original,
        },
        when: format!(
            "{}-{}-{} {}:{}:{}",
            &d[0..4],
            &d[4..6],
            &d[6..8],
            &t[0..2],
            &t[2..4],
            &t[4..6]
        ),
        device: c[4].to_string(),
    })
}

/// The vault's conflict copies, each with the note it belongs to, oldest note first.
pub fn conflicts(v: &Vault) -> Vec<Value> {
    let mut out: Vec<(ConflictName, Value)> = v
        .conflict_copies()
        .into_iter()
        .filter_map(|path| {
            let c = parse_conflict(&path)?;
            let meta = std::fs::metadata(v.root().join(&path)).ok()?;
            let j = json!({
                "path": path,
                "original": c.original,
                "when": c.when,
                "device": c.device,
                "original_exists": v.root().join(&c.original).is_file(),
                "size": meta.len(),
            });
            Some((c, j))
        })
        .collect();
    out.sort_by(|a, b| (&a.0.original, &a.0.when).cmp(&(&b.0.original, &b.0.when)));
    out.into_iter().map(|(_, j)| j).collect()
}

// ---------------------------------------------------------------------------------------------
// Reaching Syncthing

/// Why Syncthing could not be asked (shown in the status bar, and as RPC errors).
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Problem {
    /// not_configured, bad_address, unreachable, unauthorized, no_folder or http.
    pub code: &'static str,
    pub message: String,
}

impl Problem {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Problem {
            code,
            message: message.into(),
        }
    }
}

/// How to reach Syncthing on this device.
#[derive(Debug, Clone, PartialEq)]
pub struct Conn {
    /// `http://127.0.0.1:8384`, without a slash at the end.
    pub base: String,
    pub key: String,
    /// Syncthing's own settings file it came from (None: the plugin's settings).
    pub from_file: Option<PathBuf>,
}

/// Syncthing's web page and API, as its `config.xml` gives them.
#[derive(Debug, Clone, PartialEq)]
pub struct Gui {
    pub address: String,
    pub tls: bool,
    pub api_key: String,
}

impl Gui {
    /// The address to call: a listening address such as `0.0.0.0:8384` is reached on this
    /// computer. None for a Unix socket, which Ox does not speak.
    pub fn base(&self) -> Option<String> {
        let a = self.address.trim();
        if a.is_empty() || a.starts_with("unix://") || a.starts_with('/') {
            return None;
        }
        let a = a
            .strip_prefix("http://")
            .or_else(|| a.strip_prefix("https://"))
            .unwrap_or(a);
        let (host, port) = a.rsplit_once(':')?;
        let host = match host {
            "" | "0.0.0.0" => "127.0.0.1",
            "[::]" => "[::1]",
            h => h,
        };
        let scheme = if self.tls { "https" } else { "http" };
        Some(format!("{scheme}://{host}:{port}"))
    }
}

static GUI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<gui\b([^>]*)>(.*?)</gui>").unwrap());
static TLS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\btls\s*=\s*"true""#).unwrap());
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<address>\s*([^<]*?)\s*</address>").unwrap());
static APIKEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<apikey>\s*([^<]*?)\s*</apikey>").unwrap());

/// The `<gui>` part of Syncthing's `config.xml`, when it has an API key.
pub fn parse_config_xml(text: &str) -> Option<Gui> {
    let g = GUI.captures(text)?;
    let api_key = APIKEY.captures(&g[2])?[1].to_string();
    if api_key.is_empty() {
        return None;
    }
    Some(Gui {
        address: ADDRESS
            .captures(&g[2])
            .map(|c| c[1].to_string())
            .unwrap_or_default(),
        tls: TLS.is_match(&g[1]),
        api_key,
    })
}

/// Where Syncthing keeps `config.xml` on this computer, in the order it looks (none on Android,
/// where it is another app's private storage).
pub fn config_candidates() -> Vec<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let mut dirs = vec![];
    if cfg!(target_os = "android") {
        return dirs;
    }
    dirs.extend(env("STCONFDIR"));
    dirs.extend(env("STHOMEDIR"));
    let home = env("HOME").or_else(|| env("USERPROFILE"));
    if cfg!(windows) {
        dirs.extend(env("LOCALAPPDATA").map(|d| d.join("Syncthing")));
    } else if cfg!(target_os = "macos") {
        dirs.extend(
            home.as_ref()
                .map(|h| h.join("Library/Application Support/Syncthing")),
        );
    } else {
        // Syncthing 1.27 and later keep it in the state folder; older ones in the config folder.
        dirs.extend(
            env("XDG_STATE_HOME")
                .or_else(|| home.as_ref().map(|h| h.join(".local/state")))
                .map(|d| d.join("syncthing")),
        );
        dirs.extend(
            env("XDG_CONFIG_HOME")
                .or_else(|| home.as_ref().map(|h| h.join(".config")))
                .map(|d| d.join("syncthing")),
        );
    }
    dirs.into_iter().map(|d| d.join("config.xml")).collect()
}

/// An address as typed, made into a base URL (`127.0.0.1:8384` → `http://127.0.0.1:8384`).
pub fn normalize_address(a: &str) -> Result<String, Problem> {
    let t = a.trim();
    let url = if t.contains("://") {
        t.to_string()
    } else {
        format!("http://{t}")
    };
    let url = url.trim_end_matches('/').to_string();
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"));
    match rest {
        Some(host) if !host.is_empty() && !host.contains(char::is_whitespace) => Ok(url),
        _ => Err(Problem::new(
            "bad_address",
            format!("“{a}” is not an address Ox can call Syncthing at (such as {DEFAULT_ADDRESS})"),
        )),
    }
}

/// Whether a base URL points at this device.
fn is_loopback(base: &str) -> bool {
    let rest = base.split_once("://").map_or(base, |(_, r)| r);
    let hostport = rest.split('/').next().unwrap_or("");
    let host = if let Some(h) = hostport.strip_prefix('[') {
        h.split(']').next().unwrap_or("")
    } else {
        hostport.rsplit_once(':').map_or(hostport, |(h, _)| h)
    };
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// An HTTP client for Syncthing at `base`. Syncthing's HTTPS uses a certificate of its own,
/// which cannot be checked: on this device's own address it is taken as it is (also after
/// Syncthing sends a plain `http://` call on to HTTPS); elsewhere it must be one the system
/// trusts.
fn http(base: &str, timeout: Duration) -> ureq::Agent {
    let mut b = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_global(Some(timeout));
    if is_loopback(base) {
        b = b.tls_config(
            ureq::tls::TlsConfig::builder()
                .disable_verification(true)
                .build(),
        );
    }
    b.build().into()
}

fn unreachable(conn: &Conn, e: ureq::Error) -> Problem {
    Problem::new(
        "unreachable",
        format!("Syncthing is not running, or not at {} ({e})", conn.base),
    )
}

/// Check a response: JSON on success, else what went wrong.
fn answer(conn: &Conn, mut resp: ureq::http::Response<ureq::Body>) -> Result<Value, Problem> {
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    match status {
        200..=299 => Ok(serde_json::from_str(&text).unwrap_or(Value::Null)),
        401 | 403 => Err(Problem::new(
            "unauthorized",
            format!(
                "Syncthing at {} refused the API key. Copy it again from Syncthing's settings \
                 (Actions → Settings → General → API Key) into the plugin's options.",
                conn.base
            ),
        )),
        _ => Err(Problem::new(
            "http",
            format!(
                "Syncthing answered {status}{}",
                if text.trim().is_empty() {
                    String::new()
                } else {
                    format!(": {}", text.trim())
                }
            ),
        )),
    }
}

fn get(conn: &Conn, path: &str, query: &[(&str, &str)]) -> Result<Value, Problem> {
    let mut req = http(&conn.base, Duration::from_secs(10))
        .get(format!("{}{path}", conn.base))
        .header("X-API-Key", &conn.key);
    for (k, v) in query {
        req = req.query(k, v);
    }
    let resp = req.call().map_err(|e| unreachable(conn, e))?;
    answer(conn, resp)
}

/// The vault's folder in Syncthing.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Folder {
    pub id: String,
    pub label: String,
    pub path: String,
    /// Where the vault is in the folder: "" when the folder is the vault, else `Notes/vault/`.
    pub sub: String,
    pub paused: bool,
    /// The other devices it is shared with.
    pub devices: Vec<String>,
}

/// Find the vault's folder among Syncthing's (`/rest/config/folders`): the one with the ID
/// `id` when given, else the nearest whose path holds the vault. `tilde` is the home folder
/// Syncthing puts for `~`, and `me` this device's ID.
pub fn match_folder(
    folders: &Value,
    root: &Path,
    id: &str,
    tilde: Option<&Path>,
    me: &str,
) -> Result<Folder, Problem> {
    let list = folders.as_array().cloned().unwrap_or_default();
    let resolve = |p: &str| -> PathBuf {
        let p = p.trim_end_matches(['/', '\\']);
        let p = match (p.strip_prefix('~'), tilde) {
            (Some(rest), Some(home)) => home.join(rest.trim_start_matches(['/', '\\'])),
            _ => PathBuf::from(if p.is_empty() { "/" } else { p }),
        };
        std::fs::canonicalize(&p).unwrap_or(p)
    };
    let holds = |f: &Value| -> Option<(PathBuf, String)> {
        let path = resolve(f["path"].as_str()?);
        let rel = root.strip_prefix(&path).ok()?;
        let sub = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        Some((
            path,
            if sub.is_empty() {
                sub
            } else {
                format!("{sub}/")
            },
        ))
    };
    let chosen = if !id.is_empty() {
        let f = list
            .iter()
            .find(|f| f["id"].as_str() == Some(id))
            .ok_or_else(|| {
                Problem::new(
                    "no_folder",
                    format!("Syncthing has no folder with the ID “{id}”."),
                )
            })?;
        let Some((_, sub)) = holds(f) else {
            return Err(Problem::new(
                "no_folder",
                format!(
                    "Syncthing's folder “{id}” is {}, which does not hold this vault ({}).",
                    f["path"].as_str().unwrap_or("?"),
                    root.display()
                ),
            ));
        };
        (f.clone(), sub)
    } else {
        list.iter()
            .filter_map(|f| holds(f).map(|(path, sub)| (f, path, sub)))
            .max_by_key(|(_, path, _)| path.components().count())
            .map(|(f, _, sub)| (f.clone(), sub))
            .ok_or_else(|| {
                Problem::new(
                    "no_folder",
                    format!(
                        "None of Syncthing's folders holds this vault ({}). Share the vault's folder \
                         in Syncthing, or set the folder's ID in the plugin's options.",
                        root.display()
                    ),
                )
            })?
    };
    let (f, sub) = chosen;
    Ok(Folder {
        id: f["id"].as_str().unwrap_or("").to_string(),
        label: f["label"].as_str().unwrap_or("").to_string(),
        path: f["path"].as_str().unwrap_or("").to_string(),
        sub,
        paused: f["paused"].as_bool().unwrap_or(false),
        devices: f["devices"]
            .as_array()
            .map(|ds| {
                ds.iter()
                    .filter_map(|d| d["deviceID"].as_str())
                    .filter(|d| *d != me)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// A folder Syncthing keeps on this device, to choose a vault from.
pub struct Shared {
    pub id: String,
    pub label: String,
    pub path: PathBuf,
    pub paused: bool,
}

/// Syncthing's folders here, before any vault is open (P27), and the address it answered at.
/// Folders kept encrypted for others hold nothing to read, and are left out.
pub fn folders(s: &Settings) -> Result<(String, Vec<Shared>), Problem> {
    let conn = State::default().connection(s)?;
    let tilde = home(&get(&conn, "/rest/system/status", &[])?);
    let folders = get(&conn, "/rest/config/folders", &[])?;
    let out = folders
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["type"] != "receiveencrypted")
        .filter_map(|f| {
            let id = f["id"].as_str()?.to_string();
            let path = f["path"].as_str()?;
            let path = match (path.strip_prefix('~'), &tilde) {
                (Some(rest), Some(h)) => h.join(rest.trim_start_matches(['/', '\\'])),
                _ => PathBuf::from(path),
            };
            let label = f["label"].as_str().filter(|l| !l.is_empty());
            Some(Shared {
                label: label.unwrap_or(&id).to_string(),
                id,
                path,
                paused: f["paused"].as_bool().unwrap_or(false),
            })
        })
        .collect();
    Ok((conn.base, out))
}

/// The home folder Syncthing puts for `~`, from its status.
fn home(status: &Value) -> Option<PathBuf> {
    status["tilde"]
        .as_str()
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
}

// ---------------------------------------------------------------------------------------------
// The plugin's state in a vault

/// The last scan Ox asked for after a write.
#[derive(Serialize, Debug, Clone)]
pub struct ScanReport {
    /// Milliseconds since 1970.
    pub at: u64,
    pub paths: usize,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Default)]
struct Queue {
    pending: Mutex<BTreeSet<String>>,
    wake: Condvar,
}

/// The plugin's state in a vault: the folder found, the scans waiting, the last scan's result.
#[derive(Default)]
pub struct State {
    /// The vault's folder, for the connection it was found with.
    folder: Mutex<Option<(Conn, String, Folder, Instant)>>,
    queue: Arc<Queue>,
    worker: AtomicBool,
    last_scan: Mutex<Option<ScanReport>>,
    /// Where to look for Syncthing's `config.xml` instead of `config_candidates()` (tests).
    candidates: RwLock<Option<Vec<PathBuf>>>,
}

impl State {
    /// Look for Syncthing's `config.xml` in these files only.
    pub fn set_config_candidates(&self, files: Option<Vec<PathBuf>>) {
        *self.candidates.write() = files;
        *self.folder.lock() = None;
    }

    /// How to reach Syncthing: the plugin's settings on this device, else Syncthing's own
    /// settings on this computer.
    pub fn connection(&self, s: &Settings) -> Result<Conn, Problem> {
        let address = (!s.address.is_empty())
            .then(|| normalize_address(&s.address))
            .transpose()?;
        if !s.api_key.is_empty() {
            return Ok(Conn {
                base: address.unwrap_or_else(|| DEFAULT_ADDRESS.to_string()),
                key: s.api_key.clone(),
                from_file: None,
            });
        }
        let files = self
            .candidates
            .read()
            .clone()
            .unwrap_or_else(config_candidates);
        for file in files {
            let Some(gui) = std::fs::read_to_string(&file)
                .ok()
                .and_then(|t| parse_config_xml(&t))
            else {
                continue;
            };
            let Some(base) = address.clone().or_else(|| gui.base()) else {
                continue;
            };
            return Ok(Conn {
                base,
                key: gui.api_key,
                from_file: Some(file),
            });
        }
        Err(Problem::new(
            "not_configured",
            if cfg!(target_os = "android") {
                "Ox needs Syncthing's API key on this device: copy it from Syncthing's web page \
                 (Actions → Settings → General → API Key) into the Syncthing plugin's options."
            } else {
                "Ox did not find Syncthing's settings on this computer. Is Syncthing installed? Or \
                 copy its API key (Actions → Settings → General → API Key) into the Syncthing \
                 plugin's options."
            },
        ))
    }

    /// The vault's folder in Syncthing, asked again when the one known is old.
    fn folder(&self, v: &Vault, s: &Settings, conn: &Conn) -> Result<Folder, Problem> {
        if let Some((c, id, f, at)) = &*self.folder.lock()
            && c == conn
            && *id == s.folder
            && at.elapsed() < FOLDER_TTL
        {
            return Ok(f.clone());
        }
        let status = get(conn, "/rest/system/status", &[])?;
        let folders = get(conn, "/rest/config/folders", &[])?;
        let tilde = home(&status);
        let f = match_folder(
            &folders,
            v.root(),
            &s.folder,
            tilde.as_deref(),
            status["myID"].as_str().unwrap_or(""),
        )?;
        *self.folder.lock() = Some((conn.clone(), s.folder.clone(), f.clone(), Instant::now()));
        Ok(f)
    }

    fn forget_folder(&self) {
        *self.folder.lock() = None;
    }

    /// Queue notes to scan, a moment from now.
    fn enqueue(&self, weak: Weak<Vault>, paths: Vec<String>) {
        self.queue.pending.lock().extend(paths);
        if !self.worker.swap(true, Ordering::SeqCst) {
            let queue = self.queue.clone();
            std::thread::spawn(move || scan_worker(weak, queue));
        }
        self.queue.wake.notify_one();
    }

    pub fn last_scan(&self) -> Option<ScanReport> {
        self.last_scan.lock().clone()
    }
}

/// Scans after writes: wait for notes to scan, let the writes that follow arrive, then ask
/// Syncthing to scan them all at once. Ends when the vault is gone.
fn scan_worker(weak: Weak<Vault>, queue: Arc<Queue>) {
    loop {
        {
            let mut p = queue.pending.lock();
            while p.is_empty() {
                let timed_out = queue
                    .wake
                    .wait_for(&mut p, Duration::from_secs(30))
                    .timed_out();
                if timed_out && weak.strong_count() == 0 {
                    return;
                }
            }
        }
        std::thread::sleep(SCAN_DELAY);
        let paths: Vec<String> = std::mem::take(&mut *queue.pending.lock())
            .into_iter()
            .collect();
        let Some(v) = weak.upgrade() else { return };
        let s = settings(&v.config());
        if !s.enabled || !s.scan_after_save {
            continue;
        }
        let r = scan(&v, &paths);
        let report = ScanReport {
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            paths: paths.len(),
            ok: r.is_ok(),
            error: r.err().map(|p| p.message),
        };
        *v.syncthing.last_scan.lock() = Some(report);
    }
}

/// Notes Ox wrote, moved or deleted go to Syncthing to scan, when the plugin asks for that.
pub(crate) fn on_event(weak: &Weak<Vault>, e: &Event) {
    let paths: Vec<String> = match e {
        Event::File {
            path,
            origin: Origin::Ox,
            ..
        } => vec![path.clone()],
        Event::Renamed { moves } => moves
            .iter()
            .flat_map(|(a, b)| [a.clone(), b.clone()])
            .collect(),
        _ => return,
    };
    wrote(weak, paths);
}

/// Ox wrote, moved or deleted these files: have Syncthing scan them, when the plugin asks for
/// that.
pub(crate) fn wrote(weak: &Weak<Vault>, paths: Vec<String>) {
    let Some(v) = weak.upgrade() else { return };
    let s = settings(&v.config());
    if s.enabled && s.scan_after_save {
        v.syncthing.enqueue(weak.clone(), paths);
    }
}

/// Ask Syncthing to scan notes of the vault now (by vault path), or the whole vault.
pub fn scan(v: &Vault, paths: &[String]) -> Result<Value, Problem> {
    let s = settings(&v.config());
    let conn = v.syncthing.connection(&s)?;
    let folder = v.syncthing.folder(v, &s, &conn)?;
    let whole = paths.is_empty() || paths.len() > MAX_SUBS;
    let post = |base: &str| {
        let mut req = http(base, Duration::from_secs(120))
            .post(format!("{base}/rest/db/scan"))
            .header("X-API-Key", &conn.key)
            .query("folder", &folder.id);
        if whole {
            if !folder.sub.is_empty() {
                req = req.query("sub", folder.sub.trim_end_matches('/'));
            }
        } else {
            for p in paths {
                req = req.query("sub", format!("{}{p}", folder.sub));
            }
        }
        req.send_empty()
    };
    let r = match (post(&conn.base), conn.base.strip_prefix("http://")) {
        // Syncthing with HTTPS sends plain calls on to it, which a POST does not follow.
        (Err(ureq::Error::RedirectFailed), Some(rest)) => post(&format!("https://{rest}")),
        (r, _) => r,
    };
    let r = r
        .map_err(|e| unreachable(&conn, e))
        .and_then(|resp| answer(&conn, resp));
    if r.is_err() {
        // The folder may have been removed or renamed in Syncthing: look again next time.
        v.syncthing.forget_folder();
    }
    r?;
    Ok(
        json!({ "folder": folder.id, "scanned": if whole { json!("all") } else { json!(paths.len()) } }),
    )
}

/// Whether the vault is in a Git repository whose `.git` Syncthing would copy too (no `.git`
/// line in an `.stignore` on the way up): the two then fight over it.
pub fn syncs_git(root: &Path) -> bool {
    if !root.ancestors().any(|d| d.join(".git").exists()) {
        return false;
    }
    !root.ancestors().any(|dir| {
        std::fs::read_to_string(dir.join(".stignore")).is_ok_and(|t| {
            t.lines()
                .map(|l| {
                    l.trim()
                        .trim_start_matches("(?d)")
                        .trim_start_matches("**/")
                        .trim_start_matches('/')
                })
                .any(|l| l == ".git" || l == ".git/")
        })
    })
}

/// How the vault's folder is doing in Syncthing, for the status bar. Problems reaching it are
/// part of the answer (`problem`), not errors.
pub fn status(v: &Vault) -> Value {
    let s = settings(&v.config());
    let mut out = json!({
        "enabled": s.enabled,
        "scan_after_save": s.scan_after_save,
        "conflicts": v.conflict_copies().len(),
        "last_scan": v.syncthing.last_scan(),
        "address": null,
        "config_file": null,
        "problem": null,
        "folder": null,
        // The Git plugin's repositories (with no list, the vault's root).
        "git": crate::git::repos(v)
            .iter()
            .any(|r| syncs_git(&v.root().join(&r.folder))),
    });
    let problem = |out: &mut Value, p: Problem| {
        out["problem"] = json!(p);
    };
    let conn = match v.syncthing.connection(&s) {
        Ok(c) => c,
        Err(p) => {
            problem(&mut out, p);
            return out;
        }
    };
    out["address"] = json!(conn.base);
    out["config_file"] = json!(conn.from_file);
    let folder = match v.syncthing.folder(v, &s, &conn) {
        Ok(f) => f,
        Err(p) => {
            problem(&mut out, p);
            return out;
        }
    };
    out["folder"] = json!(folder);
    let q = [("folder", folder.id.as_str())];
    let db = match get(&conn, "/rest/db/status", &q) {
        Ok(d) => d,
        Err(p) => {
            v.syncthing.forget_folder();
            problem(&mut out, p);
            return out;
        }
    };
    let n = |k: &str| db[k].as_u64().unwrap_or(0);
    let need_items = db["needTotalItems"].as_u64().unwrap_or_else(|| {
        n("needFiles") + n("needDirectories") + n("needSymlinks") + n("needDeletes")
    });
    out["state"] = json!(db["state"].as_str().unwrap_or("unknown"));
    out["error"] = json!(db["error"].as_str().unwrap_or(""));
    out["need_items"] = json!(need_items);
    out["need_bytes"] = json!(n("needBytes"));
    out["global_bytes"] = json!(n("globalBytes"));
    out["in_sync_bytes"] = json!(n("inSyncBytes"));
    out["pull_errors"] = json!(n("pullErrors") + n("errors"));
    // The other devices: how many are there to sync with.
    let conns = get(&conn, "/rest/system/connections", &[]).unwrap_or(Value::Null);
    let (mut connected, mut paused) = (0, 0);
    for d in &folder.devices {
        let c = &conns["connections"][d];
        if c["paused"].as_bool() == Some(true) {
            paused += 1;
        } else if c["connected"].as_bool() == Some(true) {
            connected += 1;
        }
    }
    out["devices"] =
        json!({ "total": folder.devices.len(), "connected": connected, "paused": paused });
    // What the other devices still need from this one.
    if let Ok(c) = get(&conn, "/rest/db/completion", &q) {
        out["remote"] = json!({
            "completion": c["completion"].as_f64().unwrap_or(100.0),
            "need_bytes": c["needBytes"].as_u64().unwrap_or(0),
            "need_items": c["needItems"].as_u64().unwrap_or(0),
        });
    }
    out
}

/// Syncthing's own web page.
pub fn gui_url(v: &Vault) -> Result<String, Problem> {
    let s = settings(&v.config());
    Ok(format!("{}/", v.syncthing.connection(&s)?.base))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn conflict_names() {
        let c = parse_conflict("Notes/Shared.sync-conflict-20261202-102644-EHZ6OV2.md").unwrap();
        assert_eq!(c.original, "Notes/Shared.md");
        assert_eq!(c.when, "2026-12-02 10:26:44");
        assert_eq!(c.device, "EHZ6OV2");
        // A copy of a copy, a name with dots, one without an extension.
        assert_eq!(
            parse_conflict(
                "a.sync-conflict-20261201-120000-AAAAAAA.sync-conflict-20261202-130000-BBBBBBB.md"
            )
            .unwrap()
            .original,
            "a.md"
        );
        assert_eq!(
            parse_conflict("v1.2 notes.sync-conflict-20261201-120000-ABC2DEF.md")
                .unwrap()
                .original,
            "v1.2 notes.md"
        );
        assert_eq!(
            parse_conflict("data.tar.sync-conflict-20261201-120000-ABC2DEF.gz")
                .unwrap()
                .original,
            "data.tar.gz"
        );
        assert_eq!(
            parse_conflict("Makefile.sync-conflict-20261201-120000-ABC2DEF")
                .unwrap()
                .original,
            "Makefile"
        );
        for not in [
            "Note.md",
            "Note.sync-conflict.md",
            "Note.sync-conflict-2026-12-01-ABCDEFG.md",
            "Note.sync-conflict-20261201-120000-abcdefg.md",
            ".hidden.sync-conflict-20261201-120000-ABCDEFG.md",
            "sync-conflict-20261201-120000-ABCDEFG.md",
        ] {
            assert!(!is_conflict(not), "{not}");
            assert!(parse_conflict(not).is_none(), "{not}");
        }
        assert!(is_conflict(
            "x/Shared.sync-conflict-20261202-102644-EHZ6OV2.md"
        ));
    }

    #[test]
    fn syncthing_settings_file() {
        // As Syncthing 2.1 writes it (the key made up).
        let xml = r#"<configuration version="51">
    <device id="PKJ3EBN" name="topher"><address>dynamic</address></device>
    <gui enabled="true" tls="false" sendBasicAuthPrompt="false">
        <address>127.0.0.1:8384</address>
        <metricsWithoutAuth>false</metricsWithoutAuth>
        <apikey>abc123XYZ</apikey>
        <theme>default</theme>
    </gui>
</configuration>"#;
        let g = parse_config_xml(xml).unwrap();
        assert_eq!(g.api_key, "abc123XYZ");
        assert_eq!(g.base().as_deref(), Some("http://127.0.0.1:8384"));
        let tls = xml
            .replace(r#"tls="false""#, r#"tls="true""#)
            .replace("127.0.0.1:8384", "0.0.0.0:8443");
        assert_eq!(
            parse_config_xml(&tls).unwrap().base().as_deref(),
            Some("https://127.0.0.1:8443")
        );
        let v6 = xml.replace("127.0.0.1:8384", "[::]:8384");
        assert_eq!(
            parse_config_xml(&v6).unwrap().base().as_deref(),
            Some("http://[::1]:8384")
        );
        let sock = xml.replace("127.0.0.1:8384", "unix:///run/st.sock");
        assert_eq!(parse_config_xml(&sock).unwrap().base(), None);
        assert!(parse_config_xml(&xml.replace("abc123XYZ", "")).is_none());
        assert!(parse_config_xml("<configuration/>").is_none());
    }

    #[test]
    fn a_git_repository_synced_too() {
        let d = tempfile::tempdir().unwrap();
        let vault = d.path().join("notes");
        std::fs::create_dir_all(&vault).unwrap();
        assert!(!syncs_git(&vault));
        std::fs::create_dir_all(d.path().join(".git")).unwrap();
        assert!(syncs_git(&vault), "a repository around the vault");
        std::fs::write(vault.join(".stignore"), "(?d).DS_Store\n.git\n").unwrap();
        assert!(!syncs_git(&vault), "left out of syncing");
    }

    #[test]
    fn addresses() {
        assert_eq!(
            normalize_address("127.0.0.1:8384/").unwrap(),
            "http://127.0.0.1:8384"
        );
        assert_eq!(
            normalize_address(" https://127.0.0.1:8384 ").unwrap(),
            "https://127.0.0.1:8384"
        );
        assert_eq!(
            normalize_address("ftp://x").unwrap_err().code,
            "bad_address"
        );
        assert_eq!(
            normalize_address("http://").unwrap_err().code,
            "bad_address"
        );
        assert!(is_loopback("https://127.0.0.1:8384"));
        assert!(is_loopback("https://localhost:8384"));
        assert!(is_loopback("https://[::1]:8384"));
        assert!(!is_loopback("https://192.168.1.4:8384"));
        assert!(!is_loopback("https://example.org"));
    }

    #[test]
    fn the_vaults_folder() {
        let d = tempfile::tempdir().unwrap();
        let sync = d.path().canonicalize().unwrap();
        let root = sync.join("Notes/vault");
        std::fs::create_dir_all(&root).unwrap();
        let folders = json!([
            { "id": "other", "label": "Other", "path": "/elsewhere", "devices": [] },
            { "id": "sync", "label": "Sync", "path": sync.to_str().unwrap(), "paused": false,
              "devices": [{ "deviceID": "ME" }, { "deviceID": "PHONE" }] },
            { "id": "notes", "label": "Notes", "path": format!("{}/", sync.join("Notes").display()),
              "devices": [{ "deviceID": "ME" }, { "deviceID": "PHONE" }, { "deviceID": "LAPTOP" }] },
        ]);
        // The nearest folder holding the vault.
        let f = match_folder(&folders, &root, "", None, "ME").unwrap();
        assert_eq!((f.id.as_str(), f.sub.as_str()), ("notes", "vault/"));
        assert_eq!(f.devices, ["PHONE", "LAPTOP"]);
        // By ID.
        let f = match_folder(&folders, &root, "sync", None, "ME").unwrap();
        assert_eq!((f.id.as_str(), f.sub.as_str()), ("sync", "Notes/vault/"));
        assert_eq!(
            match_folder(&folders, &root, "other", None, "ME")
                .unwrap_err()
                .code,
            "no_folder"
        );
        assert_eq!(
            match_folder(&folders, &root, "nope", None, "ME")
                .unwrap_err()
                .code,
            "no_folder"
        );
        // The vault itself, with `~` for the home folder.
        let home = sync.join("Notes");
        let tilde = json!([{ "id": "vault", "path": "~/vault", "devices": [] }]);
        let f = match_folder(&tilde, &root, "", Some(&home), "ME").unwrap();
        assert_eq!((f.id.as_str(), f.sub.as_str()), ("vault", ""));
        assert_eq!(
            match_folder(&json!([]), &root, "", None, "ME")
                .unwrap_err()
                .code,
            "no_folder"
        );
    }

    /// A stand-in for Syncthing's REST API: answers the calls Ox makes with the API key "key",
    /// and records them.
    struct Fake {
        base: String,
        calls: Arc<Mutex<Vec<String>>>,
        state: Arc<Mutex<Value>>,
    }

    fn fake(folder_path: &Path) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let calls = Arc::new(Mutex::new(vec![]));
        let state = Arc::new(Mutex::new(
            json!({ "state": "idle", "needTotalItems": 0, "needBytes": 0, "globalBytes": 2048, "inSyncBytes": 2048 }),
        ));
        let folders = json!([{ "id": "vault", "label": "Vault", "path": folder_path, "paused": false,
            "devices": [{ "deviceID": "ME-1234" }, { "deviceID": "PHONE-12" }, { "deviceID": "LAPTOP-1" }] }]);
        let (c, s) = (calls.clone(), state.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut r = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                let mut key = String::new();
                let mut len = 0;
                loop {
                    let mut h = String::new();
                    r.read_line(&mut h).unwrap();
                    let h = h.trim_end();
                    if h.is_empty() {
                        break;
                    }
                    let (k, v) = h.split_once(':').unwrap_or((h, ""));
                    if k.eq_ignore_ascii_case("x-api-key") {
                        key = v.trim().to_string();
                    } else if k.eq_ignore_ascii_case("content-length") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0; len];
                r.read_exact(&mut body).unwrap();
                let mut parts = line.split_whitespace();
                let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                c.lock().push(format!("{method} {target}"));
                let path = target.split('?').next().unwrap();
                let (status, text) = if key != "key" {
                    (403, "CSRF Error".to_string())
                } else {
                    match (method, path) {
                        ("GET", "/rest/system/status") => (
                            200,
                            json!({ "myID": "ME-1234", "tilde": "/home/x" }).to_string(),
                        ),
                        ("GET", "/rest/config/folders") => (200, folders.to_string()),
                        ("GET", "/rest/db/status") => (200, s.lock().to_string()),
                        ("GET", "/rest/system/connections") => (
                            200,
                            json!({ "connections": {
                            "PHONE-12": { "connected": true, "paused": false },
                            "LAPTOP-1": { "connected": false, "paused": false } } })
                            .to_string(),
                        ),
                        ("GET", "/rest/db/completion") => (
                            200,
                            json!({ "completion": 95.5, "needBytes": 100, "needItems": 1 })
                                .to_string(),
                        ),
                        ("POST", "/rest/db/scan") if target.contains("folder=vault") => {
                            (200, String::new())
                        }
                        ("POST", "/rest/db/scan") => (500, "no such folder".to_string()),
                        _ => (404, "not found".to_string()),
                    }
                };
                let mut w = stream;
                let _ = write!(
                    w,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                );
            }
        });
        Fake { base, calls, state }
    }

    fn vault_with(files: &[(&str, &str)]) -> (tempfile::TempDir, Arc<Vault>) {
        let d = tempfile::tempdir().unwrap();
        for (p, t) in files {
            let abs = d.path().join(p);
            std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
            std::fs::write(abs, t).unwrap();
        }
        let v = Vault::open(d.path()).unwrap();
        // Nothing from this computer: no settings file, no Syncthing's.
        let none = tempfile::tempdir().unwrap();
        v.set_computer_dir(Some(none.path().join("ox")));
        v.syncthing.set_config_candidates(Some(vec![]));
        (d, v)
    }

    fn set(v: &Vault, values: Value) {
        crate::rpc::dispatch(v, "config.set", json!({ "values": values })).unwrap();
    }

    fn wait_for(what: &str, f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(
                t.elapsed() < Duration::from_secs(10),
                "timed out waiting for {what}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn folders_before_any_vault_is_open() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("notes/.obsidian")).unwrap();
        std::fs::create_dir_all(root.join("photos")).unwrap();
        let st = fake(&root);
        let ask = |key: &str| {
            let p = json!({ "address": st.base, "api_key": key });
            crate::setup::dispatch("syncthing", p)
        };
        assert_eq!(ask("wrong").unwrap_err().code, "unauthorized");
        let r = ask("key").unwrap();
        assert_eq!(r["address"], st.base);
        let f = &r["folders"][0];
        assert_eq!((&f["id"], &f["label"]), (&json!("vault"), &json!("Vault")));
        assert_eq!(f["path"], json!(root));
        assert_eq!(
            (&f["readable"], &f["vault_like"]),
            (&json!(true), &json!(false))
        );
        assert_eq!(f["inside"], json!([root.join("notes")]));
    }

    #[test]
    fn status_scans_and_problems() {
        let (d, v) = vault_with(&[
            ("a.md", "# A\n"),
            (".ox/config.toml", "[plugins.syncthing]\nenabled = true\n"),
        ]);
        let root = d.path().canonicalize().unwrap();
        let st = fake(&root);
        // Nothing set and no Syncthing found.
        let s = status(&v);
        assert_eq!(s["problem"]["code"], "not_configured", "{s}");
        // The key goes to this computer's settings, not the vault.
        let computer = tempfile::tempdir().unwrap();
        v.set_computer_dir(Some(computer.path().to_path_buf()));
        set(
            &v,
            json!({ "plugins.syncthing.address": st.base, "plugins.syncthing.api_key": "wrong" }),
        );
        let vault_cfg = std::fs::read_to_string(root.join(".ox/config.toml")).unwrap();
        let device = std::fs::read_to_string(computer.path().join("device.toml")).unwrap();
        assert!(
            !vault_cfg.contains("api_key") && !vault_cfg.contains("address"),
            "{vault_cfg}"
        );
        assert!(
            device.starts_with("# Ox's settings for this computer")
                && device.contains("api_key = \"wrong\""),
            "{device}"
        );
        assert_eq!(status(&v)["problem"]["code"], "unauthorized");
        set(&v, json!({ "plugins.syncthing.api_key": "key" }));
        let s = status(&v);
        assert!(s["problem"].is_null(), "{s}");
        assert_eq!(s["folder"]["id"], "vault");
        assert_eq!(s["folder"]["sub"], "");
        assert_eq!(s["state"], "idle");
        assert_eq!(
            s["devices"],
            json!({ "total": 2, "connected": 1, "paused": 0 })
        );
        assert_eq!(s["remote"]["need_items"], 1);
        assert_eq!(s["address"], st.base);
        *st.state.lock() = json!({ "state": "syncing", "needTotalItems": 3, "needBytes": 5000 });
        let s = status(&v);
        assert_eq!(
            (
                s["state"].as_str(),
                s["need_items"].as_u64(),
                s["need_bytes"].as_u64()
            ),
            (Some("syncing"), Some(3), Some(5000))
        );
        // A scan of the whole vault, by RPC.
        let r = crate::rpc::dispatch(&v, "syncthing.scan", json!({})).unwrap();
        assert_eq!(r["scanned"], "all");
        assert!(
            st.calls
                .lock()
                .iter()
                .any(|c| c == "POST /rest/db/scan?folder=vault"),
            "{:?}",
            st.calls.lock()
        );
        // A note written: Syncthing is asked to scan it, a moment later.
        st.calls.lock().clear();
        v.write("Sub dir/b.md", "# B\n", None, false).unwrap();
        v.write("a.md", "# A, again\n", None, false).unwrap();
        wait_for("the scan after the writes", || {
            st.calls
                .lock()
                .iter()
                .any(|c| c.starts_with("POST /rest/db/scan"))
        });
        let scans: Vec<String> = st
            .calls
            .lock()
            .iter()
            .filter(|c| c.starts_with("POST"))
            .cloned()
            .collect();
        assert_eq!(
            scans,
            ["POST /rest/db/scan?folder=vault&sub=Sub%20dir%2Fb.md&sub=a.md"],
            "both in one scan"
        );
        wait_for("the report", || {
            v.syncthing
                .last_scan()
                .is_some_and(|r| r.ok && r.paths == 2)
        });
        // A conflict copy resolved (trashed): the index never had it, Syncthing still hears.
        let copy = "a.sync-conflict-20261202-102644-EHZ6OV2.md";
        std::fs::write(root.join(copy), "# A, elsewhere\n").unwrap();
        v.handle_fs_events([root.join(copy)]);
        assert!(v.index().get(copy).is_none() && status(&v)["conflicts"] == 1);
        st.calls.lock().clear();
        v.trash(copy).unwrap();
        wait_for("the scan of the trashed copy", || {
            st.calls
                .lock()
                .iter()
                .any(|c| c.contains("sub=a.sync-conflict-20261202-102644-EHZ6OV2.md"))
        });
        assert_eq!(status(&v)["conflicts"], 0);
        // Not when switched off.
        set(&v, json!({ "plugins.syncthing.scan_after_save": false }));
        st.calls.lock().clear();
        v.write("a.md", "# A, third\n", None, false).unwrap();
        std::thread::sleep(SCAN_DELAY + Duration::from_millis(400));
        assert!(
            !st.calls.lock().iter().any(|c| c.starts_with("POST")),
            "{:?}",
            st.calls.lock()
        );
        // Syncthing not running.
        set(
            &v,
            json!({ "plugins.syncthing.address": "http://127.0.0.1:9" }),
        );
        let s = status(&v);
        assert_eq!(s["problem"]["code"], "unreachable", "{s}");
        let e = crate::rpc::dispatch(&v, "syncthing.scan", json!({})).unwrap_err();
        assert_eq!(e.code, "unreachable");
    }

    #[test]
    fn found_through_syncthings_own_settings_and_in_a_bigger_folder() {
        let (d, v) = vault_with(&[
            ("vault/a.md", "# A\n"),
            (
                "vault/.ox/config.toml",
                "[plugins.syncthing]\nenabled = true\n",
            ),
        ]);
        drop(v);
        let parent = d.path().canonicalize().unwrap();
        let v = Vault::open(parent.join("vault")).unwrap();
        let none = tempfile::tempdir().unwrap();
        v.set_computer_dir(Some(none.path().to_path_buf()));
        let st = fake(&parent);
        let home = tempfile::tempdir().unwrap();
        let xml = home.path().join("config.xml");
        let port = st.base.rsplit(':').next().unwrap();
        std::fs::write(&xml, format!("<configuration><gui enabled=\"true\" tls=\"false\"><address>0.0.0.0:{port}</address><apikey>key</apikey></gui></configuration>")).unwrap();
        v.syncthing
            .set_config_candidates(Some(vec![home.path().join("missing.xml"), xml.clone()]));
        let s = status(&v);
        assert!(s["problem"].is_null(), "{s}");
        assert_eq!(s["config_file"], json!(xml));
        assert_eq!(s["folder"]["sub"], "vault/");
        crate::rpc::dispatch(&v, "syncthing.scan", json!({ "paths": ["a.md"] })).unwrap();
        crate::rpc::dispatch(&v, "syncthing.scan", json!({})).unwrap();
        let calls = st.calls.lock().clone();
        assert!(
            calls.contains(&"POST /rest/db/scan?folder=vault&sub=vault%2Fa.md".to_string()),
            "{calls:?}"
        );
        assert!(
            calls.contains(&"POST /rest/db/scan?folder=vault&sub=vault".to_string()),
            "only the vault: {calls:?}"
        );
    }

    #[test]
    fn conflict_copies_leave_the_index_while_the_plugin_is_on() {
        let copy = "Notes/Shared.sync-conflict-20261202-102644-EHZ6OV2.md";
        let (d, v) = vault_with(&[
            ("Notes/Shared.md", "# Shared\n- [ ] mine\n"),
            (copy, "# Shared\n- [ ] theirs\n"),
        ]);
        let indexed = |p: &str| v.index().get(p).is_some();
        assert!(indexed(copy), "an ordinary file while the plugin is off");
        assert_eq!(v.conflict_copies(), [copy]);
        set(&v, json!({ "plugins.syncthing.enabled": true }));
        wait_for("the copy to leave the index", || !indexed(copy));
        v.reconcile_conflicts();
        assert!(!indexed(copy) && indexed("Notes/Shared.md"));
        let listed = crate::rpc::dispatch(&v, "syncthing.conflicts", json!({})).unwrap();
        assert_eq!(listed[0]["path"], copy);
        assert_eq!(listed[0]["original"], "Notes/Shared.md");
        assert_eq!(listed[0]["original_exists"], true);
        // New copies, through the watcher and through a rescan.
        let second = "Other.sync-conflict-20261203-090000-ABCDEFG.md";
        std::fs::write(v.root().join(second), "x").unwrap();
        v.handle_fs_events([v.root().join(second)]);
        assert!(!indexed(second) && v.conflict_copies().contains(&second.to_string()));
        let third = "Deep/Third.sync-conflict-20261203-090000-ABCDEFG.md";
        std::fs::create_dir_all(d.path().join("Deep")).unwrap();
        std::fs::write(d.path().join(third), "x").unwrap();
        assert!(v.rescan() > 0);
        assert!(!indexed(third) && v.conflict_copies().contains(&third.to_string()));
        assert!(indexed("Notes/Shared.md"), "the rest is as it was");
        // Trashed: gone from the list.
        v.trash(second).unwrap();
        assert!(!v.conflict_copies().contains(&second.to_string()));
        // A note made again from its copy (renamed back): indexed, and no longer a copy.
        let lone = "Lone.sync-conflict-20261203-090000-ABCDEFG.md";
        std::fs::write(v.root().join(lone), "# Lone\n").unwrap();
        v.handle_fs_events([v.root().join(lone)]);
        v.rename(lone, "Lone.md").unwrap();
        assert!(indexed("Lone.md") && !v.conflict_copies().contains(&lone.to_string()));
        std::fs::remove_file(d.path().join(third)).unwrap();
        v.rescan();
        assert_eq!(v.conflict_copies(), [copy]);
        // Off again: back in the index.
        set(&v, json!({ "plugins.syncthing.enabled": false }));
        wait_for("the copy to come back", || indexed(copy));
    }
}
