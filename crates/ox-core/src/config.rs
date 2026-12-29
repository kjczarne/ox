//! Vault configuration: `.ox/config.toml`, with defaults taken from Obsidian's settings the
//! first time (Ox only ever reads `.obsidian/`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
#[derive(Default)]
pub struct Config {
    pub daily: DailyConfig,
    pub templates: TemplatesConfig,
    pub editor: EditorConfig,
    pub files: FilesConfig,
    pub tasks: TasksConfig,
    pub schemas: SchemasConfig,
    pub appearance: AppearanceConfig,
    pub citations: CitationsConfig,
    pub links: LinksConfig,
    /// Plugin switches and settings: `[plugins.<id>]` with `enabled` and the plugin's keys.
    pub plugins: std::collections::BTreeMap<String, Value>,
    /// People by the name Git (and `.mailmap`) gives them: `[people."Jane Doe"]`.
    pub people: std::collections::BTreeMap<String, PersonConfig>,
}

/// One person's settings: their colour, and for team tasks (P14) the other names they
/// go by, their GitHub login and address, their team, their hours a week and their time away.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct PersonConfig {
    /// For their lines and comments, as `#rrggbb`; empty: one picked from their name.
    pub color: String,
    /// Other names for them in `[assignee:: …]` (`Jane`, `jdoe`), matched without regard to case.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Their GitHub login.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub github: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub email: String,
    /// The team they are in, for the Team tab.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub team: String,
    /// Hours a week (`30h`, `4d`); empty: `[plugins.team] capacity`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub capacity: String,
    /// Time away: dates (`2026-12-24`) and ranges (`2026-12-22..2027-01-02`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub away: Vec<String>,
}

/// Fonts and colours. Empty values keep the built-in theme's.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct AppearanceConfig {
    /// Font for menus, sidebars and tabs (a CSS font-family list).
    pub interface_font: String,
    /// Font for note text.
    pub text_font: String,
    /// Font for code and the source view.
    pub mono_font: String,
    /// Note text size in pixels (0 = 16).
    pub text_size: u32,
    /// Heading sizes, `[appearance.heading_size]`.
    pub heading_size: HeadingSizes,
    pub light: ThemeColors,
    pub dark: ThemeColors,
}

/// Colours for one theme, as `#rrggbb`. Empty: the built-in colour.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ThemeColors {
    pub background: String,
    pub sidebar: String,
    pub text: String,
    pub accent: String,
    pub h1: String,
    pub h2: String,
    pub h3: String,
    pub h4: String,
    pub h5: String,
    pub h6: String,
}

impl ThemeColors {
    pub fn entries(&self) -> [(&'static str, &str); 10] {
        [
            ("background", &self.background),
            ("sidebar", &self.sidebar),
            ("text", &self.text),
            ("accent", &self.accent),
            ("h1", &self.h1),
            ("h2", &self.h2),
            ("h3", &self.h3),
            ("h4", &self.h4),
            ("h5", &self.h5),
            ("h6", &self.h6),
        ]
    }
}

/// Heading sizes, as `1.6em` (relative to the note text) or `26px`. Empty: the built-in size.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct HeadingSizes {
    pub h1: String,
    pub h2: String,
    pub h3: String,
    pub h4: String,
    pub h5: String,
    pub h6: String,
}

impl HeadingSizes {
    pub fn entries(&self) -> [(&'static str, &str); 6] {
        [
            ("h1", &self.h1),
            ("h2", &self.h2),
            ("h3", &self.h3),
            ("h4", &self.h4),
            ("h5", &self.h5),
            ("h6", &self.h6),
        ]
    }
}

/// A heading size: a number of `em` (up to 8) or `px` (up to 200), such as `1.6em` or `26px`.
pub fn is_heading_size(s: &str) -> bool {
    let (n, max) = if let Some(n) = s.strip_suffix("em") {
        (n, 8.0)
    } else if let Some(n) = s.strip_suffix("px") {
        (n, 200.0)
    } else {
        return false;
    };
    !n.is_empty()
        && n.chars().all(|c| c.is_ascii_digit() || c == '.')
        && n.parse::<f64>().is_ok_and(|v| v > 0.0 && v <= max)
}

impl AppearanceConfig {
    /// Problems with the colours and sizes, as messages.
    pub fn check(&self) -> Vec<String> {
        let mut out = vec![];
        for (theme, c) in [("light", &self.light), ("dark", &self.dark)] {
            for (k, v) in c.entries() {
                if !v.is_empty() && !is_hex_color(v) {
                    out.push(format!(
                        "appearance.{theme}.{k}: {v:?} is not a colour like #1f1f24"
                    ));
                }
            }
        }
        for (k, v) in self.heading_size.entries() {
            if !v.is_empty() && !is_heading_size(v) {
                out.push(format!(
                    "appearance.heading_size.{k}: {v:?} is not a size like 1.6em or 26px"
                ));
            }
        }
        if self.text_size != 0 && !(8..=48).contains(&self.text_size) {
            out.push(format!(
                "appearance.text_size: {} is outside 8–48",
                self.text_size
            ));
        }
        for (k, v) in [
            ("interface_font", &self.interface_font),
            ("text_font", &self.text_font),
            ("mono_font", &self.mono_font),
        ] {
            if v.contains([';', '{', '}', '<', '>']) {
                out.push(format!(
                    "appearance.{k}: a font list cannot contain ; {{ }} < or >"
                ));
            }
        }
        out
    }
}

pub fn is_hex_color(s: &str) -> bool {
    let Some(h) = s.strip_prefix('#') else {
        return false;
    };
    matches!(h.len(), 3 | 4 | 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit())
}

/// Task handling, compatible with the Obsidian Tasks plugin (and imported from its settings).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TasksConfig {
    /// Field syntax for tasks that have none yet: "dataview" (`[due:: …]`) or "emoji" (`📅 …`).
    pub format: String,
    pub set_done_date: bool,
    pub set_cancelled_date: bool,
    pub set_created_date: bool,
    /// Put the next occurrence of a recurring task below the completed one (default: above).
    pub recurrence_on_next_line: bool,
    /// Only checkbox items containing this text are tasks ("" = all of them).
    pub global_filter: String,
    /// Query lines added to every `tasks` block.
    pub global_query: String,
    pub statuses: Vec<StatusConfig>,
    /// Named query snippets for `preset <name>`.
    pub presets: std::collections::BTreeMap<String, String>,
    /// When a task moves later in Ox, what happens to the tasks waiting for it (P20): "off",
    /// "keep_gaps" (they move as many days) or "use_slack" (only as far as they must).
    pub push_waiting: String,
    /// Levels of what a task waits for, and of what waits for it, in the task editor's graph
    /// and a focused graph (0: every level).
    pub graph_depth_before: u32,
    pub graph_depth_after: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StatusConfig {
    pub symbol: String,
    pub name: String,
    /// Symbol the checkbox changes to when clicked.
    pub next: String,
    /// TODO, IN_PROGRESS, DONE, CANCELLED or NON_TASK.
    #[serde(rename = "type")]
    pub kind: String,
}

impl Default for TasksConfig {
    fn default() -> Self {
        let st = |symbol: &str, name: &str, next: &str, kind: &str| StatusConfig {
            symbol: symbol.into(),
            name: name.into(),
            next: next.into(),
            kind: kind.into(),
        };
        let presets = [
            ("this_file", "path includes {{query.file.path}}"),
            ("this_folder", "folder includes {{query.file.folder}}"),
            (
                "this_folder_only",
                "filter by function task.file.folder === query.file.folder",
            ),
            ("this_root", "root includes {{query.file.root}}"),
            (
                "hide_date_fields",
                "hide due date\nhide scheduled date\nhide start date\nhide created date\nhide done date\nhide cancelled date",
            ),
            (
                "hide_non_date_fields",
                "hide id\nhide depends on\nhide recurrence rule\nhide on completion\nhide priority",
            ),
            (
                "hide_query_elements",
                "hide postpone button\nhide edit button\nhide backlinks",
            ),
            (
                "hide_everything",
                "preset hide_date_fields\npreset hide_non_date_fields\npreset hide_query_elements\nhide tags",
            ),
        ];
        Self {
            format: "emoji".into(),
            set_done_date: true,
            set_cancelled_date: true,
            set_created_date: false,
            recurrence_on_next_line: false,
            global_filter: String::new(),
            global_query: String::new(),
            statuses: vec![
                st(" ", "Todo", "x", "TODO"),
                st("x", "Done", " ", "DONE"),
                st("X", "Done", " ", "DONE"),
                st("/", "In Progress", "x", "IN_PROGRESS"),
                st("-", "Cancelled", " ", "CANCELLED"),
            ],
            presets: presets
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            push_waiting: "use_slack".into(),
            graph_depth_before: 1,
            graph_depth_after: 1,
        }
    }
}

/// Frontmatter schemas (JSON Schema 2020-12, written in YAML or JSON).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SchemasConfig {
    /// Folders holding schema files, relative to the vault root. A file `name.yaml` or
    /// `name@version.yaml` is the schema for `kind: name` / `kind: name@version`.
    pub dirs: Vec<String>,
    /// For notes without `kind`: the first rule whose folder glob or tag matches picks the schema.
    pub rules: Vec<SchemaRule>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SchemaRule {
    /// A path glob such as `Projects/**` or `Meetings/*.md`.
    pub folder: Option<String>,
    /// A tag (with or without `#`); notes with the tag or a tag under it match.
    pub tag: Option<String>,
    pub schema: String,
}

impl Default for SchemasConfig {
    fn default() -> Self {
        Self {
            dirs: vec![".ox/schemas".into()],
            rules: vec![],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct DailyConfig {
    /// Folder for daily notes, relative to the vault root ("" = root).
    pub folder: String,
    /// Moment.js-style file name format; may contain `/` for subfolders.
    pub format: String,
    /// Template note used for new daily notes ("" = none).
    pub template: String,
    /// On startup, show today's note in the pinned pane.
    pub open_on_startup: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TemplatesConfig {
    pub folder: String,
    pub date_format: String,
    pub time_format: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct EditorConfig {
    pub vim: bool,
    pub line_numbers: bool,
    pub tab_size: u32,
    pub line_wrap: bool,
    /// Milliseconds after the last edit before saving; 0 disables autosave.
    pub autosave_ms: u32,
    /// Maximum text width in characters (0 = full pane width).
    pub readable_line_length: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct FilesConfig {
    /// Where new notes go: "current" (folder of the active note), "root" or "folder".
    pub new_file_location: String,
    pub new_file_folder: String,
    /// Where pasted images go, as Obsidian's `attachmentFolderPath`: "/" (the vault's root),
    /// "./" (the note's folder), "./sub" (a folder inside the note's) or a vault folder.
    pub attachment_folder: String,
}

impl Default for DailyConfig {
    fn default() -> Self {
        Self {
            folder: String::new(),
            format: "YYYY-MM-DD".into(),
            template: String::new(),
            open_on_startup: true,
        }
    }
}

/// How links name notes besides by their file names (`[links]`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct LinksConfig {
    /// A frontmatter key whose value is a note's ID: `[[ID]]` then finds the note wherever it
    /// is, before any name. Empty: off.
    pub id_key: String,
    /// Frontmatter keys whose bare values are IDs (`subjects: [SMP-01J…]`): each counts as a
    /// link of that key's type, in backlinks and the graph.
    pub property_keys: Vec<String>,
}

/// The reference library and how citations look (`[citations]`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CitationsConfig {
    /// A BibLaTeX, BibTeX or CSL JSON file: a vault path, an absolute path or `~/…`. Read
    /// instead of Zotero when set and present.
    pub library: String,
    /// Zotero's data folder (with `zotero.sqlite`); empty finds it as Zotero does, `off` never
    /// reads Zotero.
    pub zotero: String,
    /// Where literature notes go.
    pub notes_folder: String,
    /// A literature note's name, with `{{citekey}}` for the key.
    pub note_name: String,
    /// The template for new literature notes; empty uses the Citations plugin's template.
    pub note_template: String,
    /// A CSL style: a name (`apa`, `ieee`, `nature`, `chicago-author-date`, …) or a `.csl` file.
    pub style: String,
    /// The language of citations and bibliographies (`en-US`, `de-DE`, …).
    pub locale: String,
}

impl Default for CitationsConfig {
    fn default() -> Self {
        Self {
            library: String::new(),
            zotero: String::new(),
            notes_folder: "References".into(),
            note_name: "@{{citekey}}".into(),
            note_template: String::new(),
            style: "apa".into(),
            locale: "en-US".into(),
        }
    }
}

impl Default for TemplatesConfig {
    fn default() -> Self {
        Self {
            folder: String::new(),
            date_format: "YYYY-MM-DD".into(),
            time_format: "HH:mm".into(),
        }
    }
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            vim: true,
            line_numbers: false,
            tab_size: 4,
            line_wrap: true,
            autosave_ms: 1000,
            readable_line_length: 0,
        }
    }
}

impl Default for FilesConfig {
    fn default() -> Self {
        Self {
            new_file_location: "current".into(),
            new_file_folder: String::new(),
            attachment_folder: "/".into(),
        }
    }
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn note_path(s: &str) -> String {
    let s = s.trim().trim_start_matches('/');
    if s.is_empty() || s.ends_with(".md") {
        s.to_string()
    } else {
        format!("{s}.md")
    }
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Defaults overlaid with whatever Obsidian settings exist in the vault.
pub fn from_obsidian(root: &Path) -> Config {
    let mut c = Config::default();
    let ob = root.join(".obsidian");
    if let Some(d) = read_json(&ob.join("daily-notes.json")) {
        if let Some(f) = str_of(&d, "folder") {
            c.daily.folder = f.trim_matches('/').to_string();
        }
        if let Some(f) = str_of(&d, "format") {
            c.daily.format = f.to_string();
        }
        if let Some(t) = str_of(&d, "template") {
            c.daily.template = note_path(t);
        }
    }
    if let Some(p) = read_json(&ob.join("plugins/periodic-notes/data.json"))
        && let Some(d) = p
            .get("daily")
            .filter(|d| d.get("enabled").and_then(Value::as_bool).unwrap_or(false))
    {
        if let Some(f) = str_of(d, "folder") {
            c.daily.folder = f.trim_matches('/').to_string();
        }
        if let Some(f) = str_of(d, "format") {
            c.daily.format = f.to_string();
        }
        if let Some(t) = str_of(d, "template") {
            c.daily.template = note_path(t);
        }
    }
    if let Some(t) = read_json(&ob.join("templates.json")) {
        if let Some(f) = str_of(&t, "folder") {
            c.templates.folder = f.trim_matches('/').to_string();
        }
        if let Some(f) = str_of(&t, "dateFormat") {
            c.templates.date_format = f.to_string();
        }
        if let Some(f) = str_of(&t, "timeFormat") {
            c.templates.time_format = f.to_string();
        }
    }
    if let Some(a) = read_json(&ob.join("app.json")) {
        if let Some(v) = a.get("vimMode").and_then(Value::as_bool) {
            c.editor.vim = v;
        }
        if let Some(v) = a.get("showLineNumber").and_then(Value::as_bool) {
            c.editor.line_numbers = v;
        }
        if let Some(v) = a.get("tabSize").and_then(Value::as_u64) {
            c.editor.tab_size = v as u32;
        }
        if let Some(v) = a.get("readableLineLength").and_then(Value::as_bool) {
            c.editor.readable_line_length = if v { 80 } else { 0 };
        }
        if let Some(v) = str_of(&a, "newFileLocation") {
            c.files.new_file_location = v.to_string();
        }
        if let Some(v) = str_of(&a, "newFileFolderPath") {
            c.files.new_file_folder = v.trim_matches('/').to_string();
        }
        if let Some(v) = str_of(&a, "attachmentFolderPath") {
            c.files.attachment_folder = v.to_string();
        }
    }
    if let Some(t) = read_json(&ob.join("plugins/obsidian-tasks-plugin/data.json")) {
        import_tasks(&mut c.tasks, &t);
    }
    // The Citations plugin: its library export, literature note folder and name.
    if let Some(t) = read_json(&ob.join("plugins/obsidian-citation-plugin/data.json")) {
        if let Some(v) = str_of(&t, "citationExportPath") {
            c.citations.library = v.to_string();
        }
        if let Some(v) = str_of(&t, "literatureNoteFolder") {
            c.citations.notes_folder = v.trim_matches('/').to_string();
        }
        if let Some(v) = str_of(&t, "literatureNoteTitleTemplate") {
            c.citations.note_name = v.to_string();
        }
    }
    // The Banners plugin: its height, style, frontmatter key and drag modifier.
    if let Some(b) = read_json(&ob.join("plugins/obsidian-banners/data.json")) {
        let mut m = serde_json::Map::new();
        if let Some(h) = b.get("height").and_then(Value::as_f64).filter(|h| *h > 0.0) {
            m.insert("height".into(), Value::from(h.round() as i64));
        }
        if let Some(s) = str_of(&b, "style").filter(|s| ["solid", "gradient"].contains(s)) {
            m.insert("style".into(), Value::from(s));
        }
        if let Some(f) = str_of(&b, "frontmatterField").filter(|f| !f.trim().is_empty()) {
            m.insert("field".into(), Value::from(f.trim()));
        }
        if let Some(d) = str_of(&b, "bannerDragModifier") {
            let d = if d == "meta" { "ctrl" } else { d };
            if ["none", "shift", "ctrl", "alt"].contains(&d) {
                m.insert("drag_modifier".into(), Value::from(d));
            }
        }
        if !m.is_empty() {
            c.plugins.insert("banners".into(), Value::Object(m));
        }
    }
    c
}

fn import_tasks(c: &mut TasksConfig, t: &Value) {
    if let Some(f) = str_of(t, "taskFormat") {
        c.format = if f == "dataview" {
            "dataview".into()
        } else {
            "emoji".into()
        };
    }
    let flag = |k: &str| t.get(k).and_then(Value::as_bool);
    if let Some(v) = flag("setDoneDate") {
        c.set_done_date = v;
    }
    if let Some(v) = flag("setCancelledDate") {
        c.set_cancelled_date = v;
    }
    if let Some(v) = flag("setCreatedDate") {
        c.set_created_date = v;
    }
    if let Some(v) = flag("recurrenceOnNextLine") {
        c.recurrence_on_next_line = v;
    }
    if let Some(v) = t.get("globalFilter").and_then(Value::as_str) {
        c.global_filter = v.to_string();
    }
    if let Some(v) = t.get("globalQuery").and_then(Value::as_str) {
        c.global_query = v.to_string();
    }
    if let Some(ss) = t.get("statusSettings") {
        let mut statuses: Vec<StatusConfig> = Vec::new();
        for key in ["coreStatuses", "customStatuses"] {
            for s in ss.get(key).and_then(Value::as_array).into_iter().flatten() {
                let Some(symbol) = s.get("symbol").and_then(Value::as_str) else {
                    continue;
                };
                if statuses.iter().any(|x| x.symbol == symbol) {
                    continue;
                }
                statuses.push(StatusConfig {
                    symbol: symbol.to_string(),
                    name: s
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    next: s
                        .get("nextStatusSymbol")
                        .and_then(Value::as_str)
                        .unwrap_or("x")
                        .to_string(),
                    kind: s
                        .get("type")
                        .and_then(Value::as_str)
                        .unwrap_or("TODO")
                        .to_string(),
                });
            }
        }
        if !statuses.is_empty() {
            c.statuses = statuses;
        }
    }
    if let Some(p) = t.get("presets").and_then(Value::as_object) {
        for (k, v) in p {
            if let Some(v) = v.as_str() {
                c.presets.insert(k.clone(), v.to_string());
            }
        }
    }
}

pub(crate) fn merge(base: &mut toml::Value, over: toml::Value) {
    match (base, over) {
        (toml::Value::Table(b), toml::Value::Table(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(existing) => merge(existing, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

/// Sections a device keeps for itself when it has a device folder (the Android app): how the
/// editor behaves and looks on that screen. The rest of the settings travel with the vault.
pub const DEVICE_SECTIONS: &[&str] = &["editor", "appearance"];

/// Settings that belong to each device wherever Ox runs, never to the vault: how to reach the
/// programs on that device. Syncthing's API key is a secret, and the vault is copied to every
/// device. They live in the device folder when there is one (the Android app), else in this
/// computer's own settings file (`computer_file`); in `.ox/config.toml` they are ignored.
pub const DEVICE_KEYS: &[&str] = &[
    "plugins.syncthing.address",
    "plugins.syncthing.api_key",
    "plugins.git.username",
    "plugins.git.token",
    "plugins.git.author_name",
    "plugins.git.author_email",
    // Who records a logbook's records: each person's own, as Git's user.name is.
    "plugins.logbook.user",
    // Each repository's own user name, token and author: `[plugins.git.device."<folder>"]`.
    "plugins.git.device",
    // Harnesses for the Agent panel, `[plugins.agent.agents.<id>]`: programs on this computer,
    // so a vault that syncs in cannot make Ox run one.
    "plugins.agent.agents",
    // Folders the sandbox of notes-only agent conversations hides (P21): paths on this
    // computer, which a synced vault must not be able to shorten.
    "plugins.agent.hide",
    // The GitHub plugin's token, and the API's address: a synced vault must not send this
    // device's token to a server of its choosing.
    "plugins.github.token",
    "plugins.github.api",
    // Calendars from elsewhere: whoever has such an address can read the calendar.
    "plugins.timeline.calendars",
];

/// Whether a dotted setting name is one of `DEVICE_KEYS`, or inside one of them (such as
/// `plugins.agent.agents.<id>.command`).
pub fn is_device_key(key: &str) -> bool {
    DEVICE_KEYS
        .iter()
        .any(|d| key == *d || key.strip_prefix(d).is_some_and(|r| r.starts_with('.')))
}

/// The settings file in a device folder.
pub fn device_file(dir: &Path) -> std::path::PathBuf {
    dir.join("config.toml")
}

/// This computer's folder for Ox's own settings: `$XDG_CONFIG_HOME/ox` or `~/.config/ox`
/// (`%APPDATA%\ox` on Windows).
pub fn computer_dir() -> Option<std::path::PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
    };
    if cfg!(windows) {
        return env("APPDATA").map(|d| d.join("ox"));
    }
    env("XDG_CONFIG_HOME")
        .or_else(|| env("HOME").map(|h| h.join(".config")))
        .map(|d| d.join("ox"))
}

/// The settings file in this computer's folder: `DEVICE_KEYS` only.
pub fn computer_file(dir: &Path) -> std::path::PathBuf {
    dir.join("device.toml")
}

/// What a new `computer_file` starts with.
pub const COMPUTER_FILE_HEADER: &str = "# Ox's settings for this computer only, kept out of every vault: how to reach programs on\n\
     # this computer (Syncthing's address and API key, the Agent panel's harnesses).\n";

/// Where a device keeps the settings that are its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Local {
    /// A folder of the device's own (the Android app's private storage): its `DEVICE_SECTIONS`,
    /// its `DEVICE_KEYS` and its window layout.
    pub device_dir: Option<std::path::PathBuf>,
    /// This computer's settings folder (`computer_dir`), for `DEVICE_KEYS` where there is no
    /// device folder (the desktop, `ox serve`).
    pub computer_dir: Option<std::path::PathBuf>,
}

impl Local {
    /// The file that holds this device's own settings, if there is a place for one.
    pub fn file(&self) -> Option<std::path::PathBuf> {
        match (&self.device_dir, &self.computer_dir) {
            (Some(d), _) => Some(device_file(d)),
            (None, Some(c)) => Some(computer_file(c)),
            (None, None) => None,
        }
    }
}

/// Take `DEVICE_KEYS` out of a settings table. Returns their names and a table of them alone.
fn take_device_keys(t: &mut toml::Table) -> (Vec<&'static str>, toml::Table) {
    let mut found = vec![];
    let mut out = toml::Table::new();
    for key in DEVICE_KEYS {
        let parts: Vec<&str> = key.split('.').collect();
        let (last, tables) = parts.split_last().expect("dotted keys");
        let mut cur = Some(&mut *t);
        for name in tables {
            cur = cur
                .and_then(|c| c.get_mut(*name))
                .and_then(|v| v.as_table_mut());
        }
        if let Some(v) = cur.and_then(|c| c.remove(*last)) {
            found.push(*key);
            let mut at = &mut out;
            for name in tables {
                at = at
                    .entry(name.to_string())
                    .or_insert_with(|| toml::Value::Table(toml::Table::new()))
                    .as_table_mut()
                    .expect("made as a table");
            }
            at.insert(last.to_string(), v);
        }
    }
    (found, out)
}

/// Load the effective configuration: Obsidian's settings, then `.ox/config.toml` over them,
/// then the device's own settings over those (with a device folder, its `[editor]` and
/// `[appearance]`; everywhere, `DEVICE_KEYS`). Errors in `.ox/config.toml` are returned as
/// warnings and the rest of the configuration still loads.
pub fn load(root: &Path, local: &Local) -> (Config, Vec<String>) {
    let base = from_obsidian(root);
    let mut warnings = vec![];
    let mut layers = vec![];
    if let Ok(text) = std::fs::read_to_string(root.join(".ox/config.toml")) {
        match toml::from_str::<toml::Table>(&text) {
            Ok(mut t) => {
                for key in take_device_keys(&mut t).0 {
                    warnings.push(format!(
                        ".ox/config.toml: {key} is ignored there, since the vault goes to every \
                         device; set it in the plugin's options, which keep it on this device"
                    ));
                }
                layers.push(toml::Value::Table(t));
            }
            Err(e) => return (base, vec![format!(".ox/config.toml: {e}")]),
        }
    }
    if let Some(file) = local.file()
        && let Ok(text) = std::fs::read_to_string(&file)
    {
        match toml::from_str::<toml::Table>(&text) {
            Ok(mut t) => {
                let (_, keys) = take_device_keys(&mut t);
                let mut layer = toml::Value::Table(toml::Table::new());
                if local.device_dir.is_some() {
                    t.retain(|k, _| DEVICE_SECTIONS.contains(&k));
                    layer = toml::Value::Table(t);
                }
                merge(&mut layer, toml::Value::Table(keys));
                layers.push(layer);
            }
            Err(e) => warnings.push(format!("this device's settings ({}): {e}", file.display())),
        }
    }
    if layers.is_empty() {
        return (base, warnings);
    }
    let mut merged = match toml::Value::try_from(&base) {
        Ok(v) => v,
        Err(e) => return (base, vec![format!("internal: {e}")]),
    };
    for user in layers {
        merge(&mut merged, user);
    }
    match merged.try_into::<Config>() {
        Ok(mut c) => {
            let bad = c.appearance.check();
            if !bad.is_empty() {
                // Bad values would end up in the stylesheet: drop the whole section.
                c.appearance = AppearanceConfig::default();
            }
            warnings.extend(bad);
            for (name, p) in &mut c.people {
                if !p.color.is_empty() && !is_hex_color(&p.color) {
                    warnings.push(format!(
                        "people.{name:?}.color: {:?} is not a colour like #2a9d8f",
                        p.color
                    ));
                    p.color.clear();
                }
                warnings.extend(crate::people::check_person(name, p));
            }
            (c, warnings)
        }
        Err(e) => (base, vec![format!(".ox/config.toml: {e}")]),
    }
}

/// Write `values` (dotted keys such as `plugins.timeline.days_after` or `editor.vim`) into the
/// text of `.ox/config.toml`, keeping its comments and layout. A `null` value removes the key,
/// so the setting falls back to Obsidian's or the default. Returns the new text, or an error if
/// the result would not load (a wrong type, say), in which case nothing should be written.
pub fn with_values(
    root: &Path,
    current: Option<&str>,
    values: &serde_json::Map<String, Value>,
) -> Result<String, String> {
    use toml_edit::{DocumentMut, Item, Table};
    let text = current.map(str::to_string).unwrap_or_else(|| {
        "# Ox vault configuration. Missing keys fall back to Obsidian's settings, then defaults.\n\
         # Dates use Moment.js tokens (YYYY-MM-DD, dddd, MMMM Do …), as in Obsidian.\n"
            .to_string()
    });
    let mut doc: DocumentMut = text.parse().map_err(|e| format!(".ox/config.toml: {e}"))?;
    // Comments in a file with no settings yet would end up below the new tables: keep them on top.
    let mut lead = String::new();
    if doc.as_table().is_empty() {
        lead = doc.trailing().as_str().unwrap_or("").trim_end().to_string();
        if !lead.is_empty() {
            lead.push_str("\n\n");
        }
        doc.set_trailing("");
    }
    for (key, value) in values {
        let parts: Vec<&str> = key.split('.').collect();
        if parts.len() < 2
            || parts.iter().any(|p| {
                p.is_empty()
                    || !p
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            })
        {
            return Err(format!("bad setting name {key:?}"));
        }
        let (last, tables) = parts.split_last().unwrap();
        let mut t: &mut Table = doc.as_table_mut();
        for (i, name) in tables.iter().enumerate() {
            let entry = t.entry(name).or_insert_with(|| {
                let mut nt = Table::new();
                // `[plugins.timeline]` rather than an empty `[plugins]` header above it.
                nt.set_implicit(i + 1 < tables.len());
                Item::Table(nt)
            });
            t = entry.as_table_mut().ok_or_else(|| {
                format!(
                    "{} is not a table in .ox/config.toml",
                    parts[..=i].join(".")
                )
            })?;
        }
        match toml_value(value) {
            None if value.is_null() => {
                t.remove(last);
            }
            None => return Err(format!("{key}: unsupported value {value}")),
            Some(v) => {
                t.insert(last, Item::Value(v));
            }
        }
    }
    let out = format!("{lead}{doc}");
    // Refuse anything the loader would reject.
    let user: toml::Table = toml::from_str(&out).map_err(|e| e.to_string())?;
    let mut merged = toml::Value::try_from(from_obsidian(root)).map_err(|e| e.to_string())?;
    merge(&mut merged, toml::Value::Table(user));
    let cfg = merged.try_into::<Config>().map_err(|e| e.to_string())?;
    // Plugin tables are free-form here; plugins the core knows check their own keys.
    if let (_, Some(e)) = crate::timeline::Settings::from_config(&cfg) {
        return Err(e);
    }
    if let (_, Some(e)) = crate::inbox::Settings::from_config(&cfg) {
        return Err(e);
    }
    if let (_, Some(e)) = crate::team::Settings::from_config(&cfg) {
        return Err(e);
    }
    if let (_, Some(e)) = crate::github::Settings::from_config(&cfg) {
        return Err(e);
    }
    if let Some(e) = cfg.appearance.check().into_iter().next() {
        return Err(e);
    }
    Ok(out)
}

fn toml_value(v: &Value) -> Option<toml_edit::Value> {
    Some(match v {
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => match n.as_i64() {
            Some(i) => i.into(),
            None => n.as_f64()?.into(),
        },
        Value::String(s) => s.as_str().into(),
        Value::Array(a) => {
            let mut arr = toml_edit::Array::new();
            for x in a {
                arr.push(toml_value(x)?);
            }
            toml_edit::Value::Array(arr)
        }
        _ => return None,
    })
}

pub fn to_toml(c: &Config) -> String {
    let body = toml::to_string_pretty(c).unwrap_or_default();
    format!(
        "# Ox vault configuration. Missing keys fall back to Obsidian's settings, then defaults.\n\
         # Dates use Moment.js tokens (YYYY-MM-DD, dddd, MMMM Do …), as in Obsidian.\n\n{body}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_inside_a_device_key_are_the_devices_too() {
        assert!(is_device_key("plugins.syncthing.api_key"));
        assert!(is_device_key("plugins.agent.agents"));
        assert!(is_device_key("plugins.agent.agents.mine.command"));
        assert!(is_device_key("plugins.agent.hide"));
        assert!(!is_device_key("plugins.agent.agentsx"));
        assert!(!is_device_key("plugins.agent.model"));
    }

    #[test]
    fn obsidian_then_user() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".obsidian")).unwrap();
        std::fs::write(
            root.join(".obsidian/daily-notes.json"),
            r#"{"folder":"Daily","template":"Templates/Daily"}"#,
        )
        .unwrap();
        std::fs::write(
            root.join(".obsidian/templates.json"),
            r#"{"folder":"Templates"}"#,
        )
        .unwrap();
        std::fs::write(
            root.join(".obsidian/app.json"),
            r#"{"vimMode":true,"showLineNumber":true,"tabSize":2,"attachmentFolderPath":"./"}"#,
        )
        .unwrap();
        let (c, w) = load(root, &Local::default());
        assert!(w.is_empty());
        assert_eq!(c.files.attachment_folder, "./");
        assert_eq!(c.daily.folder, "Daily");
        assert_eq!(c.daily.template, "Templates/Daily.md");
        assert_eq!(c.templates.folder, "Templates");
        assert!(c.editor.line_numbers);
        assert_eq!(c.editor.tab_size, 2);

        std::fs::create_dir_all(root.join(".ox")).unwrap();
        std::fs::write(
            root.join(".ox/config.toml"),
            "[daily]\nformat = \"YYYY/MM/DD\"\n[editor]\nline_numbers = false\n",
        )
        .unwrap();
        let (c, w) = load(root, &Local::default());
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(c.daily.folder, "Daily");
        assert_eq!(c.daily.format, "YYYY/MM/DD");
        assert!(!c.editor.line_numbers);

        std::fs::write(root.join(".ox/config.toml"), "[daily\n").unwrap();
        let (c, w) = load(root, &Local::default());
        assert_eq!(w.len(), 1);
        assert_eq!(c.daily.folder, "Daily");
        assert!(to_toml(&c).contains("[daily]"));
    }

    #[test]
    fn appearance_is_checked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".ox")).unwrap();
        std::fs::write(
            root.join(".ox/config.toml"),
            "[appearance]\ntext_font = \"Georgia\"\ntext_size = 18\n[appearance.dark]\nh1 = \"#f5c2e7\"\n",
        )
        .unwrap();
        let (c, w) = load(root, &Local::default());
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(c.appearance.text_size, 18);
        assert_eq!(c.appearance.dark.h1, "#f5c2e7");
        assert_eq!(c.appearance.light.h1, "");
        // A bad colour is refused when written, and dropped (with a warning) when loaded.
        let mut v = serde_json::Map::new();
        v.insert("appearance.light.background".into(), json!("red; }"));
        assert!(
            with_values(root, None, &v)
                .unwrap_err()
                .contains("not a colour")
        );
        std::fs::write(
            root.join(".ox/config.toml"),
            "[appearance.light]\nbackground = \"url(x)\"\n",
        )
        .unwrap();
        let (c, w) = load(root, &Local::default());
        assert_eq!(w.len(), 1);
        assert_eq!(c.appearance, AppearanceConfig::default());
        assert!(is_hex_color("#abc") && is_hex_color("#AABBCCDD") && !is_hex_color("abc"));
    }

    #[test]
    fn people_have_colours() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::create_dir_all(root.join(".ox")).unwrap();
        std::fs::write(
            root.join(".ox/config.toml"),
            "[people.\"Jane Doe\"]\ncolor = \"#2a9d8f\"\n\n[people.Joe]\ncolor = \"red\"\n",
        )
        .unwrap();
        let (c, w) = load(root, &Local::default());
        assert_eq!(c.people["Jane Doe"].color, "#2a9d8f");
        // A bad colour is dropped, with a warning; the rest loads.
        assert_eq!(c.people["Joe"].color, "");
        assert_eq!(w.len(), 1, "{w:?}");
    }

    #[test]
    fn heading_sizes_are_ems_or_pixels() {
        for ok in ["1.6em", "2em", "0.9em", "26px", "13.5px"] {
            assert!(is_heading_size(ok), "{ok}");
        }
        for bad in [
            "", "1.6", "em", "-1em", "0em", "1e2px", "2rem", "9em", "1.6em;}", "1..2em",
        ] {
            assert!(!is_heading_size(bad), "{bad}");
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut v = serde_json::Map::new();
        v.insert("appearance.heading_size.h1".into(), json!("2.2em"));
        v.insert("appearance.heading_size.h3".into(), json!("20px"));
        let text = with_values(root, None, &v).unwrap();
        assert!(
            text.contains("[appearance.heading_size]\nh1 = \"2.2em\"\nh3 = \"20px\""),
            "{text}"
        );
        std::fs::create_dir_all(root.join(".ox")).unwrap();
        std::fs::write(root.join(".ox/config.toml"), &text).unwrap();
        let (c, w) = load(root, &Local::default());
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(
            (
                c.appearance.heading_size.h1.as_str(),
                c.appearance.heading_size.h2.as_str()
            ),
            ("2.2em", "")
        );
        v.insert("appearance.heading_size.h2".into(), json!("big"));
        assert!(
            with_values(root, None, &v)
                .unwrap_err()
                .contains("not a size")
        );
    }

    #[test]
    fn settings_writes_keep_comments() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let set = |cur: Option<&str>, json: &str| {
            let v: serde_json::Map<String, Value> = serde_json::from_str(json).unwrap();
            with_values(root, cur, &v)
        };
        let text = "# my notes\n[daily]\nformat = \"YYYY-MM-DD\" # keep\n";
        let out = set(Some(text), r#"{"plugins.timeline.enabled": true, "plugins.timeline.days_after": 14, "editor.vim": false}"#).unwrap();
        assert!(
            out.starts_with("# my notes\n[daily]\nformat = \"YYYY-MM-DD\" # keep\n"),
            "{out}"
        );
        assert!(
            out.contains("[plugins.timeline]\n")
                && out.contains("\nenabled = true\n")
                && out.contains("\ndays_after = 14\n"),
            "{out}"
        );
        assert!(!out.contains("[plugins]\n"), "{out}");
        std::fs::create_dir_all(root.join(".ox")).unwrap();
        std::fs::write(root.join(".ox/config.toml"), &out).unwrap();
        let (c, w) = load(root, &Local::default());
        assert!(w.is_empty(), "{w:?}");
        assert!(!c.editor.vim);
        assert_eq!(c.plugins["timeline"]["days_after"], 14);
        // null removes a key; wrong types and odd names are refused.
        let out = set(Some(&out), r#"{"plugins.timeline.days_after": null}"#).unwrap();
        assert!(!out.contains("days_after"), "{out}");
        assert!(set(Some(&out), r#"{"editor.vim": "yes"}"#).is_err());
        assert!(set(Some(&out), r#"{"editor": 1}"#).is_err());
        assert!(set(Some(&out), r#"{"plugins.a b.x": 1}"#).is_err());
        assert!(set(Some(&out), r#"{"plugins.timeline.days_after": "lots"}"#).is_err());
        assert!(set(Some(&out), r#"{"plugins.other.anything": "goes"}"#).is_ok());
        // A missing file gets the usual header.
        let fresh = set(None, r#"{"plugins.timeline.enabled": false}"#).unwrap();
        assert!(fresh.starts_with("# Ox vault configuration"), "{fresh}");
    }

    #[test]
    fn the_banners_plugins_settings_from_obsidian() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".obsidian/plugins/obsidian-banners")).unwrap();
        // As Banners 1.3.3 writes it.
        std::fs::write(
            root.join(".obsidian/plugins/obsidian-banners/data.json"),
            r#"{"height":350,"style":"solid","showInInternalEmbed":true,"frontmatterField":null,"bannerDragModifier":"none"}"#,
        )
        .unwrap();
        let (c, _) = load(root, &Local::default());
        assert_eq!(
            c.plugins["banners"],
            json!({ "height": 350, "style": "solid", "drag_modifier": "none" })
        );
        // Ox's own settings win.
        std::fs::create_dir_all(root.join(".ox")).unwrap();
        std::fs::write(
            root.join(".ox/config.toml"),
            "[plugins.banners]\nheight = 200\n",
        )
        .unwrap();
        let (c, _) = load(root, &Local::default());
        assert_eq!(
            (
                c.plugins["banners"]["height"].as_i64(),
                c.plugins["banners"]["style"].as_str()
            ),
            (Some(200), Some("solid"))
        );
        std::fs::write(
            root.join(".obsidian/plugins/obsidian-banners/data.json"),
            r#"{"height":0,"style":"gradient","frontmatterField":"cover","bannerDragModifier":"meta"}"#,
        )
        .unwrap();
        std::fs::remove_file(root.join(".ox/config.toml")).unwrap();
        let (c, _) = load(root, &Local::default());
        assert_eq!(
            c.plugins["banners"],
            json!({ "style": "gradient", "field": "cover", "drag_modifier": "ctrl" })
        );
    }

    #[test]
    fn device_keys_come_from_the_device_never_the_vault() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".ox")).unwrap();
        std::fs::write(
            root.join(".ox/config.toml"),
            "[plugins.syncthing]\nenabled = true\napi_key = \"from-the-vault\"\n",
        )
        .unwrap();
        // No device settings: the vault's key is ignored, with a warning.
        let (c, w) = load(root, &Local::default());
        assert_eq!(c.plugins["syncthing"]["enabled"], true);
        assert!(c.plugins["syncthing"].get("api_key").is_none());
        assert!(
            w.len() == 1 && w[0].contains("plugins.syncthing.api_key is ignored"),
            "{w:?}"
        );
        // A computer's file gives only the device keys.
        let computer = tempfile::tempdir().unwrap();
        std::fs::write(
            computer_file(computer.path()),
            "[plugins.syncthing]\napi_key = \"mine\"\naddress = \"http://127.0.0.1:9\"\nenabled = false\n\n[editor]\nvim = false\n",
        )
        .unwrap();
        let local = Local {
            device_dir: None,
            computer_dir: Some(computer.path().to_path_buf()),
        };
        let (c, _) = load(root, &local);
        assert_eq!(c.plugins["syncthing"]["api_key"], "mine");
        assert_eq!(c.plugins["syncthing"]["address"], "http://127.0.0.1:9");
        assert_eq!(c.plugins["syncthing"]["enabled"], true, "the vault's");
        assert_eq!(
            c.editor,
            load(root, &Local::default()).0.editor,
            "a computer's file holds no editor settings"
        );
        // A device folder gives its sections and the device keys; the computer's file is not read.
        let device = tempfile::tempdir().unwrap();
        std::fs::write(
            device_file(device.path()),
            "[plugins.syncthing]\napi_key = \"phone\"\nenabled = false\n\n[editor]\nvim = false\n",
        )
        .unwrap();
        let local = Local {
            device_dir: Some(device.path().to_path_buf()),
            computer_dir: Some(computer.path().to_path_buf()),
        };
        let (c, _) = load(root, &local);
        assert_eq!(c.plugins["syncthing"]["api_key"], "phone");
        assert!(c.plugins["syncthing"].get("address").is_none());
        assert_eq!(c.plugins["syncthing"]["enabled"], true);
        assert!(!c.editor.vim);
        assert_eq!(local.file(), Some(device_file(device.path())));
        assert!(is_device_key("plugins.syncthing.api_key") && !is_device_key("plugins.syncthing"));
    }
}
