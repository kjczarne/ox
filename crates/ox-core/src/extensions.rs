//! Outside plugins (P22): folders in `.ox/extensions/`, each a manifest (`plugin.json`), one ES
//! module (`main.js`) and perhaps `styles.css`, as the plugin standard says
//! (docs/src/plugin-standard.md, standard/plugin/).
//!
//! A plugin runs in Ox's page with full access, so its code is handed to the page only once the
//! user has allowed it on this device. The record is outside the vault, which syncs and which
//! agents write in, and holds the SHA-256 of the files that run: a changed plugin has to be
//! allowed again. The code given out is the same read that was hashed.

use crate::vault::{Error, Vault};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Where a vault's plugins are.
pub const DIR: &str = ".ox/extensions";
pub const MANIFEST: &str = "plugin.json";
pub const MODULE: &str = "main.js";
pub const STYLES: &str = "styles.css";
/// What a plugin keeps (`ox.storage`). It is not part of what is allowed.
pub const DATA: &str = "data.json";

/// The author in a new plugin's manifest, to be replaced.
const PLACEHOLDER: &str = "Your name";

const MAX_FILE: u64 = 32 * 1024 * 1024;
const MAX_DATA: usize = 8 * 1024 * 1024;
const MAX_FETCH: u64 = 64 * 1024 * 1024;

pub const SCHEMA: &str = include_str!("../../../standard/plugin/plugin.schema.json");
pub const TYPES: &str = include_str!("../../../standard/plugin/ox-plugin.d.ts");
pub const LICENSE: &str = include_str!("../../../standard/plugin/LICENSE");

/// The skill for agents, as files under `ox-plugin/` (skills/ox-plugin in the repository).
pub const SKILL: [(&str, &str); 7] = [
    ("LICENSE", LICENSE),
    (
        "SKILL.md",
        include_str!("../../../skills/ox-plugin/SKILL.md"),
    ),
    (
        "references/built-in.md",
        include_str!("../../../skills/ox-plugin/references/built-in.md"),
    ),
    ("references/ox-plugin.d.ts", TYPES),
    ("references/plugin.schema.json", SCHEMA),
    (
        "references/recipes.md",
        include_str!("../../../skills/ox-plugin/references/recipes.md"),
    ),
    (
        "references/standard.md",
        include_str!("../../../docs/src/plugin-standard.md"),
    ),
];

/// Names Ox and its built-in plugins use, for plugins, the first part of commands, and views and
/// panels. (A test compares them with the UI's sources.)
const TAKEN_IDS: &[&str] = &[
    "agent",
    "agents",
    "backlinks",
    "banners",
    "calendar",
    "calendars",
    "capture",
    "citations",
    "comment",
    "comments",
    "config",
    "daily",
    "database",
    "depth",
    "editor",
    "events",
    "export",
    "extensions",
    "file",
    "files",
    "filetree",
    "flashcard",
    "flashcards",
    "fold",
    "frontmatter",
    "git",
    "github",
    "graph",
    "help",
    "inbox",
    "kanban",
    "keymap",
    "links",
    "lint",
    "logbook",
    "mermaid",
    "nav",
    "notebook",
    "outline",
    "ox",
    "palette",
    "pane",
    "panel",
    "problems",
    "quarto",
    "reminders",
    "review",
    "search",
    "section",
    "sendto",
    "settings",
    "sidebar",
    "switcher",
    "syncthing",
    "tab",
    "table",
    "tabletab",
    "tags",
    "task",
    "tasks",
    "team",
    "template",
    "templates",
    "terminal",
    "theme",
    "threedmd",
    "timeline",
    "view",
    "workspace",
];
const TAKEN_LANGS: &[&str] = &[
    "base",
    "latex",
    "logbook",
    "logbook-matrix",
    "math",
    "mermaid",
    "meta",
    "query",
    "tasks",
    "timeline",
];
const TAKEN_SCHEMES: &[&str] = &[
    "about",
    "blob",
    "data",
    "file",
    "http",
    "https",
    "javascript",
    "mailto",
    "ox",
    "sha256",
    "zotero",
];
/// Files Ox shows itself.
const TAKEN_EXTENSIONS: &[&str] = &[
    "3dmd", "base", "htm", "html", "ipynb", "markdown", "md", "qmd",
];

/// Something wrong with a plugin. `line` counts from 1.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Problem {
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub message: String,
    /// Worth a look, but the plugin runs.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub warning: bool,
}

/// What a vault knows of its plugins while it is open.
#[derive(Default)]
pub struct State {
    /// `--no-extensions`: none run.
    off: AtomicBool,
    /// `ox plugin dev`: this folder's plugin runs without being allowed.
    dev: parking_lot::RwLock<Option<PathBuf>>,
}

impl State {
    pub fn turn_off(&self) {
        self.off.store(true, Ordering::Relaxed);
    }
    pub fn is_off(&self) -> bool {
        self.off.load(Ordering::Relaxed)
    }
    pub fn develop(&self, folder: PathBuf) {
        *self.dev.write() = Some(folder);
    }
}

/// A plugin's files, read once.
pub struct Plugin {
    pub id: String,
    pub manifest: Value,
    pub code: String,
    pub styles: Option<String>,
    /// `sha256:…` of the files that run.
    pub hash: String,
    pub problems: Vec<Problem>,
}

impl Plugin {
    pub fn broken(&self) -> bool {
        self.problems.iter().any(|p| !p.warning)
    }
}

fn problem(file: &str, line: Option<usize>, message: impl Into<String>) -> Problem {
    Problem {
        file: file.into(),
        line,
        message: message.into(),
        warning: false,
    }
}

fn read_file(dir: &Path, name: &str) -> Result<Option<String>, Problem> {
    let path = dir.join(name);
    match std::fs::metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(problem(name, None, e.to_string())),
        Ok(m) if !m.is_file() => return Err(problem(name, None, "is not a file")),
        Ok(m) if m.len() > MAX_FILE => return Err(problem(name, None, "is larger than 32 MB")),
        Ok(_) => {}
    }
    match std::fs::read(&path) {
        Ok(b) => String::from_utf8(b)
            .map(Some)
            .map_err(|_| problem(name, None, "is not UTF-8 text")),
        Err(e) => Err(problem(name, None, e.to_string())),
    }
}

/// The hash of what runs. Each part goes in with its name and length, so text cannot move from
/// one file to another under the same hash.
fn hash(parts: [(&str, Option<&str>); 3]) -> String {
    let mut all = vec![];
    for (name, text) in parts {
        if let Some(t) = text {
            all.extend_from_slice(format!("{name} {}\n", t.len()).as_bytes());
            all.extend_from_slice(t.as_bytes());
        }
    }
    ox_logbook::hash::sha256(&all)
}

/// Read and check the plugin in `dir`. `own_folder`: the folder must be called what the plugin is.
pub fn read(dir: &Path, own_folder: bool) -> Plugin {
    let folder = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut problems = vec![];
    let mut get = |name: &str, needed: bool| match read_file(dir, name) {
        Ok(None) if needed => {
            problems.push(problem(name, None, "is missing"));
            None
        }
        Ok(t) => t,
        Err(p) => {
            problems.push(p);
            None
        }
    };
    let text = get(MANIFEST, true);
    let code = get(MODULE, true);
    let styles = get(STYLES, false);
    let hash = hash([
        (MANIFEST, text.as_deref()),
        (MODULE, code.as_deref()),
        (STYLES, styles.as_deref()),
    ]);
    let mut manifest = Value::Null;
    if let Some(t) = &text {
        let (m, found) = check_manifest(t);
        manifest = m;
        problems.extend(found);
        let id = manifest["id"].as_str().unwrap_or_default();
        if own_folder && !id.is_empty() && id != folder {
            problems.push(problem(
                MANIFEST,
                line_of(t, "/id"),
                format!("the id is {id:?}, but the plugin's folder is called {folder:?}: they must be the same"),
            ));
        }
    }
    if let Some(c) = &code {
        problems.extend(check_code(c, &manifest));
    }
    Plugin {
        id: folder,
        manifest,
        code: code.unwrap_or_default(),
        styles,
        hash,
        problems,
    }
}

// ---------------------------------------------------------------------------------------------
// Checking

static VALIDATOR: LazyLock<jsonschema::Validator> = LazyLock::new(|| {
    let schema: Value = serde_json::from_str(SCHEMA).expect("the manifest's schema is JSON");
    jsonschema::options()
        .with_draft(jsonschema::Draft::Draft202012)
        .build(&schema)
        .expect("the manifest's schema compiles")
});

/// The manifest, and what is wrong with it.
pub fn check_manifest(text: &str) -> (Value, Vec<Problem>) {
    let m: Value = match serde_json::from_str(text) {
        Ok(m) => m,
        Err(e) => {
            return (
                Value::Null,
                vec![problem(
                    MANIFEST,
                    Some(e.line().max(1)),
                    format!("is not JSON: {e}"),
                )],
            );
        }
    };
    let mut out: Vec<Problem> = vec![];
    let at = |pointer: &str, message: String| problem(MANIFEST, line_of(text, pointer), message);
    for e in VALIDATOR.iter_errors(&m) {
        let pointer = e.instance_path().as_str().to_string();
        let place = match pointer.trim_start_matches('/') {
            "" => String::new(),
            p => format!("{}: ", p.replace('/', ".")),
        };
        out.push(at(&pointer, format!("{place}{e}")));
    }
    let id = m["id"].as_str().unwrap_or_default();
    if TAKEN_IDS.contains(&id) {
        out.push(at(
            "/id",
            format!("{id:?} is a name Ox uses itself: choose another"),
        ));
    }
    if m["author"] == PLACEHOLDER {
        out.push(Problem {
            warning: true,
            ..at("/author", format!("the author is still {PLACEHOLDER:?}"))
        });
    }
    if let Some(v) = m["ox"].as_str()
        && version(v) > version(env!("CARGO_PKG_VERSION"))
    {
        out.push(at(
            "/ox",
            format!(
                "needs Ox {v} or later (this is {})",
                env!("CARGO_PKG_VERSION")
            ),
        ));
    }
    let c = &m["contributes"];
    let list = |key: &str| c[key].as_array().cloned().unwrap_or_default();
    let own = |x: &str| x == id || x.strip_prefix(id).is_some_and(|r| r.starts_with(':'));
    for (key, only_with_name) in [("commands", true), ("views", false), ("panels", false)] {
        let mut seen = std::collections::HashSet::new();
        for (i, x) in list(key).iter().enumerate() {
            let Some(x) = x["id"].as_str() else { continue };
            let pointer = format!("/contributes/{key}/{i}/id");
            if !own(x) || (only_with_name && x == id) || x.ends_with(':') {
                let or = if only_with_name {
                    ""
                } else {
                    &format!(", or be {id:?}")
                };
                out.push(at(&pointer, format!("{x:?} must begin with \"{id}:\"{or}")));
            }
            if !seen.insert(x.to_string()) {
                out.push(at(&pointer, format!("{x:?} is there twice")));
            }
        }
    }
    for (key, taken) in [("renderers", TAKEN_LANGS), ("urlSchemes", TAKEN_SCHEMES)] {
        for (i, x) in list(key).iter().enumerate() {
            if let Some(x) = x.as_str().filter(|x| taken.contains(x)) {
                out.push(at(
                    &format!("/contributes/{key}/{i}"),
                    format!("Ox draws or opens {x:?} itself: choose another"),
                ));
            }
        }
    }
    for (i, v) in list("fileViews").iter().enumerate() {
        for (j, x) in v["extensions"].as_array().into_iter().flatten().enumerate() {
            if let Some(x) = x.as_str().filter(|x| TAKEN_EXTENSIONS.contains(x)) {
                out.push(at(
                    &format!("/contributes/fileViews/{i}/extensions/{j}"),
                    format!("Ox shows .{x} files itself"),
                ));
            }
        }
    }
    let mut keys = std::collections::HashSet::new();
    for (i, s) in list("settings").iter().enumerate() {
        let Some(k) = s["key"].as_str() else { continue };
        let pointer = format!("/contributes/settings/{i}");
        if k == "enabled" {
            out.push(at(
                &pointer,
                "\"enabled\" is the plugin's own switch: choose another key".into(),
            ));
        }
        if !keys.insert(k.to_string()) {
            out.push(at(&pointer, format!("the setting {k:?} is there twice")));
        }
        if s["type"] == "select"
            && let Some(o) = s["options"].as_array()
            && !o.iter().any(|o| o["value"] == s["default"])
        {
            out.push(at(
                &pointer,
                format!("the default of {k:?} is not one of its options"),
            ));
        }
    }
    (m, out)
}

fn version(v: &str) -> (u32, u32, u32) {
    let mut n = v
        .split(['.', '-', '+'])
        .map(|p| p.parse::<u32>().unwrap_or(0));
    let mut next = || n.next().unwrap_or(0);
    (next(), next(), next())
}

/// What can be seen of the module without running it: that it exports, that it imports nothing
/// it cannot reach, and that it speaks of what the manifest names.
fn check_code(code: &str, manifest: &Value) -> Vec<Problem> {
    static EXPORT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"\bexport\s+default\b|\bexport\s*\{[^}]*\bas\s+default\b|\bexport\s*\{\s*default\b",
        )
        .unwrap()
    });
    static IMPORT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"(?m)^\s*(?:import|export)\b[^;'"()]*['"]([^'"]+)['"]"#).unwrap()
    });
    let mut out = vec![];
    if !EXPORT.is_match(code) {
        out.push(problem(
            MODULE,
            None,
            "has no `export default`: export the function that starts the plugin",
        ));
    }
    for c in IMPORT.captures_iter(code) {
        let m = c.get(1).unwrap();
        let from = m.as_str();
        if !from.starts_with("data:") {
            out.push(problem(
                MODULE,
                Some(code[..m.start()].matches('\n').count() + 1),
                format!("imports {from:?}, but main.js is one file and holds all the code that runs, so that what the user allows is all there is: bundle what it needs into it (CodeMirror is in ox.codemirror)"),
            ));
        }
    }
    let c = &manifest["contributes"];
    let names = ["renderers", "divs", "shortcodes", "urlSchemes"]
        .into_iter()
        .flat_map(|k| c[k].as_array().into_iter().flatten().map(move |x| (k, x)))
        .chain(["commands", "views", "panels"].into_iter().flat_map(|k| {
            c[k].as_array()
                .into_iter()
                .flatten()
                .map(move |x| (k, &x["id"]))
        }));
    for (key, x) in names {
        if let Some(x) = x.as_str()
            && !code.contains(x)
        {
            out.push(Problem {
                warning: true,
                ..problem(
                    MODULE,
                    None,
                    format!("never mentions {x:?}, which plugin.json has under {key}"),
                )
            });
        }
    }
    out
}

/// The line, from 1, of the value a JSON pointer names in valid JSON text (or of the nearest
/// value around it).
fn line_of(text: &str, pointer: &str) -> Option<usize> {
    struct Scan<'a> {
        b: &'a [u8],
        i: usize,
        want: Vec<String>,
        best: (usize, usize),
    }
    impl Scan<'_> {
        fn space(&mut self) {
            while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
        }
        fn string(&mut self) -> String {
            let start = self.i;
            self.i += 1;
            while self.i < self.b.len() && self.b[self.i] != b'"' {
                self.i += if self.b[self.i] == b'\\' { 2 } else { 1 };
            }
            self.i = (self.i + 1).min(self.b.len());
            serde_json::from_slice(&self.b[start..self.i]).unwrap_or_default()
        }
        /// `depth`: how much of the pointer led here, when all of it did so far.
        fn value(&mut self, depth: Option<usize>, start: Option<usize>) {
            self.space();
            if let Some(d) = depth
                && d >= self.best.0
            {
                self.best = (d, start.unwrap_or(self.i));
            }
            let step = |me: &Self, name: &str| {
                depth
                    .filter(|d| me.want.get(*d).is_some_and(|w| w == name))
                    .map(|d| d + 1)
            };
            match self.b.get(self.i) {
                Some(b'{') => {
                    self.i += 1;
                    loop {
                        self.space();
                        match self.b.get(self.i) {
                            Some(b'"') => {
                                let at = self.i;
                                let k = self.string();
                                self.space();
                                self.i += 1; // the colon
                                let d = step(self, &k);
                                self.value(d, Some(at));
                            }
                            Some(b',') => self.i += 1,
                            _ => break,
                        }
                    }
                    self.i += 1;
                }
                Some(b'[') => {
                    self.i += 1;
                    let mut n = 0;
                    loop {
                        self.space();
                        match self.b.get(self.i) {
                            None | Some(b']') => break,
                            Some(b',') => self.i += 1,
                            _ => {
                                let d = step(self, &n.to_string());
                                self.value(d, None);
                                n += 1;
                            }
                        }
                    }
                    self.i += 1;
                }
                Some(b'"') => {
                    self.string();
                }
                _ => {
                    while self.i < self.b.len() && !b",]} \t\r\n".contains(&self.b[self.i]) {
                        self.i += 1;
                    }
                }
            }
        }
    }
    let mut s = Scan {
        b: text.as_bytes(),
        i: 0,
        want: pointer
            .split('/')
            .skip(1)
            .map(|p| p.replace("~1", "/").replace("~0", "~"))
            .collect(),
        best: (0, 0),
    };
    s.value(Some(0), None);
    Some(
        text.as_bytes()[..s.best.1.min(text.len())]
            .iter()
            .filter(|b| **b == b'\n')
            .count()
            + 1,
    )
}

// ---------------------------------------------------------------------------------------------
// What the user allowed on this device

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Allowed {
    vault: String,
    id: String,
    hash: String,
    /// Seconds since 1970.
    time: i64,
}

#[derive(Serialize, Deserialize, Default)]
struct Record {
    #[serde(default)]
    allowed: Vec<Allowed>,
}

static LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// The record: in this device's own folder, never in the vault.
fn record_file(v: &Vault) -> Result<PathBuf, Error> {
    let local = v.local();
    local
        .device_dir
        .or(local.computer_dir)
        .map(|d| d.join("extensions.json"))
        .ok_or_else(|| {
            Error::Invalid(
                "this device has no folder for Ox's settings, so no plugin can be allowed".into(),
            )
        })
}

fn record(v: &Vault) -> Record {
    record_file(v)
        .ok()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn vault_name(v: &Vault) -> String {
    v.root().to_string_lossy().to_string()
}

fn change_record(v: &Vault, f: impl FnOnce(&mut Vec<Allowed>)) -> Result<(), Error> {
    let _l = LOCK.lock();
    let file = record_file(v)?;
    // A record that cannot be read is not written over: it may name other vaults' plugins.
    let mut r: Record = match std::fs::read_to_string(&file) {
        Ok(t) => serde_json::from_str(&t)
            .map_err(|e| Error::Invalid(format!("{}: {e}", file.display())))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Record::default(),
        Err(e) => return Err(e.into()),
    };
    f(&mut r.allowed);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_whole(
        &file,
        &(serde_json::to_string_pretty(&r).unwrap_or_default() + "\n"),
    )
}

fn write_whole(file: &Path, text: &str) -> Result<(), Error> {
    let tmp = file.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, text)?;
    if let Err(e) = std::fs::rename(&tmp, file) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// For the page

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The plugins there are: the vault's, and one being developed (in place of the vault's of the
/// same name).
fn plugins(v: &Vault) -> Vec<(Plugin, bool)> {
    let mut out = vec![];
    if let Some(dir) = v.extensions.dev.read().clone() {
        let mut p = read(&dir, false);
        if let Some(id) = p.manifest["id"].as_str() {
            p.id = id.to_string();
        }
        out.push((p, true));
    }
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(v.root().join(DIR))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        // A folder with only a plugin's data is not a plugin (one being developed, say).
        .filter(|p| p.join(MANIFEST).exists() || p.join(MODULE).exists())
        .collect();
    dirs.sort();
    for d in dirs {
        let p = read(&d, true);
        if !p.id.starts_with('.') && !out.iter().any(|(o, _)| o.id == p.id) {
            out.push((p, false));
        }
    }
    out
}

fn status(p: &Plugin, dev: bool, record: &Record, vault: &str) -> &'static str {
    if p.broken() {
        return "broken";
    }
    if dev {
        return "dev";
    }
    match record
        .allowed
        .iter()
        .find(|a| a.vault == vault && a.id == p.id)
    {
        Some(a) if a.hash == p.hash => "allowed",
        Some(_) => "changed",
        None => "new",
    }
}

/// `extensions.list`: every plugin with its manifest and whether it may run, without its code.
pub fn list(v: &Vault) -> Value {
    let r = record(v);
    let vault = vault_name(v);
    let items: Vec<Value> = plugins(v)
        .iter()
        .map(|(p, dev)| {
            let dir = v.root().join(DIR).join(&p.id);
            let dir = match v.extensions.dev.read().clone() {
                Some(d) if *dev => d,
                _ => dir,
            };
            json!({
                "id": p.id,
                "manifest": if p.manifest.is_object() { p.manifest.clone() } else { Value::Null },
                "status": status(p, *dev, &r, &vault),
                "hash": p.hash,
                "problems": p.problems,
                "folder": dir,
                "size": p.code.len(),
                "readme": read_file(&dir, "README.md").ok().flatten(),
            })
        })
        .collect();
    json!({ "off": v.extensions.is_off(), "items": items })
}

fn find(v: &Vault, id: &str) -> Result<(Plugin, bool), Error> {
    plugins(v)
        .into_iter()
        .find(|(p, _)| p.id == id)
        .ok_or_else(|| Error::NotFound(format!("the plugin {id}")))
}

/// `extensions.load`: the code of a plugin that may run.
pub fn load(v: &Vault, id: &str) -> Result<Value, Error> {
    if v.extensions.is_off() {
        return Err(Error::Invalid(
            "Ox was started without outside plugins".into(),
        ));
    }
    let (p, dev) = find(v, id)?;
    match status(&p, dev, &record(v), &vault_name(v)) {
        "allowed" | "dev" => Ok(json!({
            "manifest": p.manifest,
            "code": p.code,
            "styles": p.styles,
            "hash": p.hash,
            "data": data(v, id)?,
        })),
        s => Err(Error::Invalid(format!(
            "the plugin {id} may not run on this device ({s})"
        ))),
    }
}

/// `extensions.allow`: let a plugin run on this device, as it was when the user looked (`hash`).
pub fn allow(v: &Vault, id: &str, hash: &str) -> Result<(), Error> {
    let (p, _) = find(v, id)?;
    if p.broken() {
        return Err(Error::Invalid(format!("the plugin {id} has errors")));
    }
    if p.hash != hash {
        return Err(Error::Invalid(format!(
            "the plugin {id} has changed since: look at it again"
        )));
    }
    let vault = vault_name(v);
    change_record(v, |l| {
        l.retain(|a| !(a.vault == vault && a.id == id));
        l.push(Allowed {
            vault,
            id: id.into(),
            hash: hash.into(),
            time: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
        });
    })?;
    v.extensions_changed();
    Ok(())
}

/// `extensions.forget`: a plugin may no longer run on this device.
pub fn forget(v: &Vault, id: &str) -> Result<(), Error> {
    let vault = vault_name(v);
    change_record(v, |l| l.retain(|a| !(a.vault == vault && a.id == id)))?;
    v.extensions_changed();
    Ok(())
}

fn data_file(v: &Vault, id: &str) -> Result<PathBuf, Error> {
    if !valid_id(id) {
        return Err(Error::Invalid(format!("{id:?} is not a plugin's name")));
    }
    Ok(v.root().join(DIR).join(id).join(DATA))
}

/// What a plugin keeps: an object, empty at first.
pub fn data(v: &Vault, id: &str) -> Result<Value, Error> {
    match std::fs::read_to_string(data_file(v, id)?) {
        Ok(t) => {
            serde_json::from_str(&t).map_err(|e| Error::Invalid(format!("{DIR}/{id}/{DATA}: {e}")))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.into()),
    }
}

/// `extensions.set_data`: one key of what a plugin keeps (null removes it).
pub fn set_data(v: &Vault, id: &str, key: &str, value: Value) -> Result<(), Error> {
    let _l = LOCK.lock();
    let file = data_file(v, id)?;
    let mut d = data(v, id)?;
    let o = d
        .as_object_mut()
        .ok_or_else(|| Error::Invalid(format!("{DIR}/{id}/{DATA} is not a JSON object")))?;
    if value.is_null() {
        o.remove(key);
    } else {
        o.insert(key.into(), value);
    }
    let text = serde_json::to_string_pretty(&d).unwrap_or_default() + "\n";
    if text.len() > MAX_DATA {
        return Err(Error::Invalid(
            "a plugin can keep 8 MB at most: put the rest in files".into(),
        ));
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_whole(&file, &text)
}

#[derive(Deserialize)]
pub struct Request {
    pub url: String,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub headers: std::collections::BTreeMap<String, String>,
    /// Base64.
    #[serde(default)]
    pub body: Option<String>,
}

/// `extensions.fetch`: an HTTP request for a plugin (`ox.fetch`), which a page could not make to
/// a site that does not allow it.
pub fn fetch(r: Request) -> Result<Value, Error> {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let bad = |e: String| Error::Invalid(format!("{}: {e}", r.url));
    if !r.url.starts_with("https://") && !r.url.starts_with("http://") {
        return Err(bad("only http and https addresses can be fetched".into()));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .allow_non_standard_methods(true)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    let method = r.method.as_deref().unwrap_or("GET").to_ascii_uppercase();
    let mut req = ureq::http::Request::builder()
        .method(method.as_str())
        .uri(&r.url);
    for (k, val) in &r.headers {
        req = req.header(k, val);
    }
    let mut res = match &r.body {
        Some(b) => {
            let bytes = b64.decode(b).map_err(|e| bad(e.to_string()))?;
            agent.run(req.body(bytes).map_err(|e| bad(e.to_string()))?)
        }
        None => agent.run(req.body(()).map_err(|e| bad(e.to_string()))?),
    }
    .map_err(|e| bad(e.to_string()))?;
    let headers: Vec<(String, String)> = res
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.to_string(),
                String::from_utf8_lossy(v.as_bytes()).to_string(),
            )
        })
        .collect();
    let body = res
        .body_mut()
        .with_config()
        .limit(MAX_FETCH)
        .read_to_vec()
        .map_err(|e| bad(e.to_string()))?;
    Ok(json!({ "status": res.status().as_u16(), "headers": headers, "body": b64.encode(body) }))
}

// ---------------------------------------------------------------------------------------------
// For authors (`ox plugin`)

/// A new plugin's files: a block that is drawn, a command and a setting.
pub fn template(id: &str) -> Vec<(&'static str, String)> {
    let name = {
        let mut s = id.replace('-', " ");
        if let Some(c) = s.get(..1).map(str::to_uppercase) {
            s.replace_range(..1, &c);
        }
        s
    };
    let fill = |t: &str| t.replace("__ID__", id).replace("__NAME__", &name);
    vec![
        (MANIFEST, fill(include_str!("extensions/plugin.json.txt"))),
        (MODULE, fill(include_str!("extensions/main.js.txt"))),
        (STYLES, fill(include_str!("extensions/styles.css.txt"))),
        ("README.md", fill(include_str!("extensions/README.md.txt"))),
        ("ox-plugin.d.ts", TYPES.to_string()),
    ]
}

/// Whether `id` can be a new plugin's.
pub fn check_id(id: &str) -> Result<(), String> {
    if !valid_id(id)
        || !id.starts_with(|c: char| c.is_ascii_lowercase())
        || id.ends_with('-')
        || id.contains("--")
    {
        return Err(format!(
            "{id:?} cannot be a plugin's name: use small letters, digits and single dashes, such as word-goal"
        ));
    }
    if TAKEN_IDS.contains(&id) {
        return Err(format!("{id:?} is a name Ox uses itself: choose another"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const CODE: &str =
        "export default function activate(ox) { ox.registerRenderer('word-goal', () => {}); }\n";
    fn manifest(extra: &str, contributes: &str) -> String {
        format!(
            "{{\n  \"standard\": 1,\n  \"id\": \"word-goal\",\n  \"name\": \"Word goal\",\n  \"version\": \"0.1.0\",\n  \"description\": \"Counts.\",\n  \"author\": \"A. Writer\",\n  \"license\": \"MIT\",\n  \"uses\": [],{extra}\n  \"contributes\": {{{contributes}}}\n}}\n"
        )
    }
    fn vault() -> (
        tempfile::TempDir,
        tempfile::TempDir,
        std::sync::Arc<Vault>,
        PathBuf,
    ) {
        let (d, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let dir = d.path().join(DIR).join("word-goal");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(MANIFEST),
            manifest("", "\"renderers\": [\"word-goal\"]"),
        )
        .unwrap();
        fs::write(dir.join(MODULE), CODE).unwrap();
        let v = Vault::open(d.path()).unwrap();
        v.set_computer_dir(Some(c.path().to_path_buf()));
        (d, c, v, dir)
    }
    fn state(v: &Vault) -> String {
        list(v)["items"][0]["status"].as_str().unwrap().to_string()
    }

    #[test]
    fn a_plugin_runs_only_once_allowed_and_stops_when_it_changes() {
        let (d, c, v, dir) = vault();
        assert_eq!(state(&v), "new");
        assert!(load(&v, "word-goal").is_err());
        assert!(
            !list(&v).to_string().contains("export default"),
            "the list has no code"
        );
        let hash = list(&v)["items"][0]["hash"].as_str().unwrap().to_string();
        assert!(
            allow(&v, "word-goal", "sha256:other").is_err(),
            "not what the user saw"
        );
        allow(&v, "word-goal", &hash).unwrap();
        assert_eq!(state(&v), "allowed");
        assert_eq!(load(&v, "word-goal").unwrap()["code"], CODE);
        // The record is this device's, not the vault's.
        assert!(c.path().join("extensions.json").exists());
        assert!(!dir.join("extensions.json").exists());
        // What it keeps changes nothing; its styles, manifest or code do.
        set_data(&v, "word-goal", "n", json!(3)).unwrap();
        assert_eq!(state(&v), "allowed");
        fs::write(dir.join(STYLES), "p {}").unwrap();
        assert_eq!(state(&v), "changed");
        assert!(load(&v, "word-goal").is_err());
        fs::remove_file(dir.join(STYLES)).unwrap();
        assert_eq!(state(&v), "allowed");
        fs::write(dir.join(MODULE), format!("{CODE}//")).unwrap();
        assert_eq!(state(&v), "changed");
        fs::write(dir.join(MODULE), CODE).unwrap();
        // The same plugin in another vault is new there.
        let other = tempfile::tempdir().unwrap();
        let to = other.path().join(DIR).join("word-goal");
        fs::create_dir_all(&to).unwrap();
        for f in [MANIFEST, MODULE] {
            fs::copy(dir.join(f), to.join(f)).unwrap();
        }
        let v2 = Vault::open(other.path()).unwrap();
        v2.set_computer_dir(Some(c.path().to_path_buf()));
        assert_eq!(state(&v2), "new");
        forget(&v, "word-goal").unwrap();
        assert_eq!(state(&v), "new");
        drop(d);
    }

    #[test]
    fn none_run_when_off_and_one_being_developed_runs_unallowed() {
        let (_d, _c, v, _) = vault();
        let dev = tempfile::tempdir().unwrap();
        fs::write(dev.path().join(MANIFEST), manifest("", "")).unwrap();
        fs::write(dev.path().join(MODULE), "export default () => 'dev';").unwrap();
        v.extensions.develop(dev.path().to_path_buf());
        assert_eq!(
            list(&v)["items"].as_array().unwrap().len(),
            1,
            "in place of the vault's"
        );
        assert_eq!(state(&v), "dev");
        assert!(
            load(&v, "word-goal").unwrap()["code"]
                .as_str()
                .unwrap()
                .contains("dev")
        );
        v.extensions.turn_off();
        assert!(load(&v, "word-goal").is_err());
        assert_eq!(list(&v)["off"], true);
    }

    #[test]
    fn what_a_plugin_keeps() {
        let (_d, _c, v, dir) = vault();
        assert_eq!(data(&v, "word-goal").unwrap(), json!({}));
        set_data(&v, "word-goal", "a", json!([1])).unwrap();
        set_data(&v, "word-goal", "b", json!("x")).unwrap();
        set_data(&v, "word-goal", "b", Value::Null).unwrap();
        assert_eq!(data(&v, "word-goal").unwrap(), json!({ "a": [1] }));
        assert!(set_data(&v, "../..", "a", json!(1)).is_err());
        // Broken data is said to be broken, and kept.
        fs::write(dir.join(DATA), "{oops").unwrap();
        assert!(set_data(&v, "word-goal", "a", json!(1)).is_err());
        assert_eq!(fs::read_to_string(dir.join(DATA)).unwrap(), "{oops");
    }

    #[test]
    fn problems_name_their_line() {
        let find = |text: &str, what: &str| {
            let (_, p) = check_manifest(text);
            p.iter()
                .find(|p| p.message.contains(what))
                .unwrap_or_else(|| panic!("no {what:?} in {p:#?}"))
                .line
        };
        assert!(check_manifest(&manifest("", "")).1.is_empty());
        assert_eq!(find("{\n  \"id\": oops\n}", "is not JSON"), Some(2));
        let m = |c: &str| manifest("", &format!("\n    {c}\n  "));
        assert_eq!(find(&m("\"renderers\": [\"mermaid\"]"), "itself"), Some(11));
        assert_eq!(
            find(
                &m("\"commands\": [\n{\"id\": \"other:x\", \"title\": \"X\", \"help\": \"X.\"}]"),
                "must begin"
            ),
            Some(12)
        );
        assert_eq!(
            find(
                &m("\"commands\": [\n{\"id\": \"word-goal:x\", \"title\": \"X\"}]"),
                "help"
            ),
            Some(12)
        );
        assert_eq!(
            find(
                &m("\"fileViews\": [{\"extensions\": [\"md\"], \"title\": \"X\"}]"),
                ".md files"
            ),
            Some(11)
        );
        assert_eq!(
            find(
                &m(
                    "\"settings\": [{\"key\": \"enabled\", \"name\": \"X\", \"type\": \"toggle\", \"default\": true}]"
                ),
                "own switch"
            ),
            Some(11)
        );
        assert_eq!(
            find(
                &m(
                    "\"settings\": [{\"key\": \"n\", \"name\": \"X\", \"type\": \"number\", \"default\": \"5\"}]"
                ),
                "number"
            ),
            Some(11)
        );
        assert_eq!(
            find(
                &m(
                    "\"settings\": [{\"key\": \"n\", \"name\": \"X\", \"type\": \"select\", \"default\": \"c\", \"options\": [{\"value\": \"a\", \"label\": \"A\"}]}]"
                ),
                "not one of"
            ),
            Some(11)
        );
        assert!(find(&manifest("\n  \"ox\": \"99.0.0\",", ""), "needs Ox 99").is_some());
        assert!(
            find(
                &manifest("", "").replace("word-goal", "kanban"),
                "uses itself"
            ) == Some(3)
        );
        assert!(find(&manifest("\n  \"colour\": 1,", ""), "colour").is_some());
    }

    #[test]
    fn what_can_be_seen_of_the_code() {
        let m: Value =
            serde_json::from_str(&manifest("", "\"renderers\": [\"word-goal\"]")).unwrap();
        assert!(check_code(CODE, &m).is_empty());
        assert!(check_code("function a(){} export { a as default }; 'word-goal'", &m).is_empty());
        assert!(
            check_code("console.log('word-goal')", &m)[0]
                .message
                .contains("export default")
        );
        let p = check_code(
            &format!("\nimport {{ x }} from \"./other.js\";\n{CODE}"),
            &m,
        );
        assert_eq!(p[0].line, Some(2));
        let p = check_code("export default () => {}", &m);
        assert!(p.len() == 1 && p[0].warning, "{p:?}");
    }

    #[test]
    fn a_new_plugin_and_the_examples_have_no_problems() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("tea-timer");
        fs::create_dir(&dir).unwrap();
        for (f, t) in template("tea-timer") {
            fs::write(dir.join(f), t).unwrap();
        }
        // Only what the author has still to fill in.
        let p = read(&dir, true).problems;
        assert!(
            p.len() == 1 && p[0].warning && p[0].message.contains("author"),
            "{p:?}"
        );
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins");
        let mut n = 0;
        for e in fs::read_dir(examples)
            .unwrap()
            .flatten()
            .filter(|e| e.path().is_dir())
        {
            assert_eq!(
                read(&e.path(), true).problems,
                vec![],
                "{}",
                e.path().display()
            );
            n += 1;
        }
        assert!(n >= 2);
        for bad in ["Tea", "a--b", "-a", "a-", "", "a/b", "tasks"] {
            assert!(check_id(bad).is_err(), "{bad}");
        }
    }

    /// The names a plugin may not take are those the UI's sources use.
    #[test]
    fn taken_names_follow_the_ui() {
        let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/src");
        let command = regex::Regex::new(r#"(?m)^  "?([a-z0-9-]+):[a-z]"#).unwrap();
        let help = fs::read_to_string(ui.join("help.ts")).unwrap();
        for c in command.captures_iter(&help) {
            assert!(TAKEN_IDS.contains(&&c[1]), "command {}", &c[1]);
        }
        let block = regex::Regex::new(r#"registerRenderer\("([a-z-]+)""#).unwrap();
        for e in walkdir::WalkDir::new(ui.join("plugins"))
            .into_iter()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().to_string();
            if name == "plugin.json" {
                let m: Value =
                    serde_json::from_str(&fs::read_to_string(e.path()).unwrap()).unwrap();
                let id = m["id"].as_str().unwrap();
                assert!(TAKEN_IDS.contains(&id), "plugin {id}");
                for view in m["contributes"]["views"].as_array().into_iter().flatten() {
                    let view = view["id"].as_str().unwrap();
                    // An outside plugin's views begin with its own name.
                    assert!(
                        TAKEN_IDS.contains(&view)
                            || TAKEN_IDS.contains(&view.split('-').next().unwrap()),
                        "view {view}"
                    );
                }
            } else if name.starts_with("index.ts") {
                for c in block.captures_iter(&fs::read_to_string(e.path()).unwrap()) {
                    assert!(TAKEN_LANGS.contains(&&c[1]), "block {}", &c[1]);
                }
            }
        }
    }

    /// The skill's copies in the repository are the sources themselves (`make skill`).
    #[test]
    fn the_skills_references_are_current() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/ox-plugin");
        for (f, text) in SKILL {
            assert_eq!(
                fs::read_to_string(dir.join(f)).unwrap_or_default(),
                text,
                "{f}: run `make skill`"
            );
        }
    }
}
