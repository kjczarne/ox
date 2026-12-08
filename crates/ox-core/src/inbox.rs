//! Quick capture and the review (proposal 8). A capture is a note of its own in the inbox folder
//! (`Inbox/2026-12-06 14.03.md`), with `captured:` and `source:` in its frontmatter; a picture
//! goes beside it and is embedded. The review goes through the inbox, the folders added in the
//! settings and the open tasks left in old daily notes, and puts each item where it belongs:
//! a task in a note, a done task under the Work Log of its day, text under a heading, a new note,
//! or the trash. Each action is two edits through the save path, and can be undone.

use crate::config::Config;
use crate::daily;
use crate::index::{FileKind, Index, hash_bytes, link_name};
use crate::tasks::{self, FieldEdits, status_of};
use crate::vault::{Error, Result, Vault, attachment_dir};
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::LazyLock;

/// `[plugins.inbox]` in `.ox/config.toml`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// The inbox folder.
    pub folder: String,
    /// More folders the review goes through (comma-separated), such as `Clippings`.
    pub sources: String,
    /// Open tasks in daily notes older than this many days are reviewed too (0: none are).
    pub daily_tasks_after: u32,
    /// The heading in a daily note that done tasks go under.
    pub work_log: String,
    /// The day a review is due each week (`monday` … `sunday`), or `never`.
    pub review_day: String,
    /// The time on that day (`HH:MM`).
    pub review_time: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            folder: "Inbox".into(),
            sources: String::new(),
            daily_tasks_after: 7,
            work_log: "Work Log".into(),
            review_day: "monday".into(),
            review_time: "09:00".into(),
        }
    }
}

impl Settings {
    /// The plugin's settings from the configuration, with an error if they are not right.
    pub fn from_config(cfg: &Config) -> (Settings, Option<String>) {
        let s: Settings = match cfg.plugins.get("inbox") {
            None => return (Settings::default(), None),
            Some(v) => match serde_json::from_value(v.clone()) {
                Ok(s) => s,
                Err(e) => {
                    return (
                        Settings::default(),
                        Some(format!("[plugins.inbox] in .ox/config.toml: {e}")),
                    );
                }
            },
        };
        let bad = |what: String| (Settings::default(), Some(format!("[plugins.inbox] {what}")));
        for f in std::iter::once(s.folder.as_str()).chain(s.source_folders()) {
            if !folder_ok(f) {
                return bad(format!("folder {f:?} is not a folder in the vault"));
            }
        }
        if s.day().is_err() {
            return bad(format!(
                "review_day {:?}: a day of the week, or never",
                s.review_day
            ));
        }
        if s.time().is_none() {
            return bad(format!("review_time {:?}: HH:MM", s.review_time));
        }
        (s, None)
    }

    fn folder(&self) -> &str {
        self.folder.trim().trim_matches('/')
    }

    /// The folders added to the review, besides the inbox.
    pub fn source_folders(&self) -> impl Iterator<Item = &str> {
        self.sources
            .split(',')
            .map(|f| f.trim().trim_matches('/'))
            .filter(|f| !f.is_empty())
    }

    /// The review's weekday; `None` for never; an error names a day that is not one.
    pub fn day(&self) -> std::result::Result<Option<Weekday>, String> {
        match self.review_day.trim().to_ascii_lowercase().as_str() {
            "never" | "" => Ok(None),
            d => d.parse::<Weekday>().map(Some).map_err(|_| {
                format!("review_day: {d:?} is not a weekday (monday … sunday, or never)")
            }),
        }
    }

    fn time(&self) -> Option<NaiveTime> {
        NaiveTime::parse_from_str(self.review_time.trim(), "%H:%M").ok()
    }
}

fn folder_ok(f: &str) -> bool {
    let f = f.trim().trim_matches('/');
    !f.is_empty()
        && !f.contains(['\\', '\0'])
        && f.split('/')
            .all(|s| !s.is_empty() && s != "." && s != ".." && !s.starts_with('.'))
}

// ---------------------------------------------------------------------------------------------
// Capture

static BOX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)\[([ xX])\](\s|$)").unwrap());

/// Where a source is named in the frontmatter: one line, short.
fn clean_source(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).take(60).collect();
    match s.trim() {
        "" => "ox".into(),
        t => t.into(),
    }
}

/// A capture's note: its frontmatter, the picture (embedded) if there is one, then the text. A
/// line that begins with `[ ]` (or `[x]`) is made a task.
pub fn compose(text: &str, source: &str, at: NaiveDateTime, embed: Option<&str>) -> String {
    let text = text.replace("\r\n", "\n");
    let text = text.trim_matches('\n').trim_end();
    let mut body = String::new();
    if let Some(link) = embed {
        body.push_str(&format!("![[{link}]]\n"));
        if !text.is_empty() {
            body.push('\n');
        }
    }
    for line in text.lines() {
        body.push_str(&BOX.replace(line, "$1- [$2]$3"));
        body.push('\n');
    }
    format!(
        "---\ncaptured: {}\nsource: {}\n---\n{body}",
        at.format("%Y-%m-%dT%H:%M"),
        crate::yamlw::string(&clean_source(source)),
    )
}

/// A capture's name: when it was taken, then ` 2`, ` 3`… if that is taken.
fn note_path(folder: &str, stem: &str, n: u32) -> String {
    let name = match n {
        1 => format!("{stem}.md"),
        n => format!("{stem} {n}.md"),
    };
    match folder {
        "" => name,
        f => format!("{f}/{name}"),
    }
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Captured {
    pub path: String,
    /// The picture or file captured with it, beside the note.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachment: Option<String>,
}

/// A file captured: its extension and bytes.
pub type File<'a> = (&'a str, &'a [u8]);

fn nothing(text: &str, file: Option<File>) -> Result<()> {
    if text.trim().is_empty() && file.is_none() {
        return Err(Error::Invalid("nothing to capture".into()));
    }
    Ok(())
}

/// Capture into the inbox through the vault's save path (the app, MCP).
pub fn capture(v: &Vault, text: &str, source: &str, file: Option<File>) -> Result<Captured> {
    nothing(text, file)?;
    let (s, _) = Settings::from_config(&v.config());
    let now = Local::now().naive_local();
    let stem = now.format("%Y-%m-%d %H.%M").to_string();
    for n in 1..1000 {
        let path = note_path(s.folder(), &stem, n);
        if v.check(&path, false)?.exists() {
            continue;
        }
        let att = match file {
            Some((ext, bytes)) => Some(v.attach_as(&path, &stem, ext, bytes)?),
            None => None,
        };
        let content = compose(text, source, now, att.as_ref().map(|a| a.link.as_str()));
        match v.create(&path, &content) {
            Ok(_) => {
                return Ok(Captured {
                    path,
                    attachment: att.map(|a| a.path),
                });
            }
            Err(Error::Exists(_)) => continue,
            Err(e) => return Err(e),
        }
    }
    Err(Error::Invalid("no free name in the inbox".into()))
}

/// Write `bytes` to `dest` only if nothing is there: through a temporary file and a hard link,
/// so the file appears whole and is never overwritten.
fn write_new(dest: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    let dir = dest.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".ox-capture-{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    let r = std::fs::hard_link(&tmp, dest);
    let _ = std::fs::remove_file(&tmp);
    match r {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

/// Capture into the vault at `root` without opening it (`ox capture`, the desktop app's capture
/// window): plain files, which a running Ox sees through its watcher. Returns the note's path.
pub fn capture_direct(
    root: &Path,
    text: &str,
    source: &str,
    file: Option<File>,
) -> Result<Captured> {
    nothing(text, file)?;
    let (cfg, _) = crate::config::load(root, &crate::config::Local::default());
    let (s, err) = Settings::from_config(&cfg);
    if let Some(e) = err {
        return Err(Error::Invalid(e));
    }
    let now = Local::now().naive_local();
    let stem = now.format("%Y-%m-%d %H.%M").to_string();
    let mut attachment = None;
    let mut link = None;
    if let Some((ext, bytes)) = file {
        let ext = ext.trim_start_matches('.').to_ascii_lowercase();
        if ext.is_empty() || ext.len() > 8 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error::Invalid(format!("invalid file extension {ext:?}")));
        }
        let dir = attachment_dir(
            &cfg.files.attachment_folder,
            &note_path(s.folder(), &stem, 1),
        );
        for n in 0..1000 {
            let name = match n {
                0 => format!("{stem}.{ext}"),
                n => format!("{stem} {n}.{ext}"),
            };
            let rel = if dir.is_empty() {
                name.clone()
            } else {
                format!("{dir}/{name}")
            };
            if !folder_ok(&rel) {
                return Err(Error::Invalid(format!("invalid attachment path {rel:?}")));
            }
            if write_new(&root.join(&rel), bytes)? {
                attachment = Some(rel);
                link = Some(name);
                break;
            }
        }
    }
    let content = compose(text, source, now, link.as_deref());
    for n in 1..1000 {
        let path = note_path(s.folder(), &stem, n);
        if write_new(&root.join(&path), content.as_bytes())? {
            return Ok(Captured { path, attachment });
        }
    }
    Err(Error::Invalid("no free name in the inbox".into()))
}

// ---------------------------------------------------------------------------------------------
// What the review goes through

/// One thing to review.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Item {
    /// `note`: a note in the inbox or a source folder; `task`: an open task in an old daily note.
    pub kind: &'static str,
    pub path: String,
    /// `inbox`, the source folder, or `daily`.
    pub from: String,
    /// The file's hash when it was listed: an action on a note checks it.
    pub hash: String,
    /// A note's text after its frontmatter; a task's line.
    pub text: String,
    /// A task's line (from 0), as the action finds it again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// When it was captured (`YYYY-MM-DDTHH:MM`), or the daily note's date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

fn notes_in<'a>(idx: &'a Index, folder: &str) -> impl Iterator<Item = &'a str> + 'a {
    idx.files_under(folder)
        .filter(|e| e.kind == FileKind::Markdown)
        .map(|e| e.path.as_str())
}

fn field(idx: &Index, path: &str, name: &str) -> Option<String> {
    let fm = idx.get(path)?.note.as_ref()?.frontmatter.as_ref()?;
    match fm.get(name)? {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Null => None,
        v => Some(v.to_string()),
    }
}

/// The notes to review, by where they are: the inbox (oldest capture first), then each source.
fn note_paths(idx: &Index, s: &Settings) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    // By when each was captured; in one minute, `14.03` before `14.03 2`.
    let mut inbox: Vec<(String, String, u32, String)> = notes_in(idx, s.folder())
        .map(|p| {
            let stem = crate::index::strip_markdown_ext(p);
            let (name, n) = match stem.rsplit_once(' ') {
                Some((a, n)) if n.len() < 4 && n.parse::<u32>().is_ok() => {
                    (a, n.parse().unwrap_or(1))
                }
                _ => (stem, 1),
            };
            let captured = field(idx, p, "captured").unwrap_or_default();
            (captured, name.to_string(), n, p.to_string())
        })
        .collect();
    inbox.sort();
    out.extend(inbox.into_iter().map(|(.., p)| ("inbox".to_string(), p)));
    for f in s.source_folders() {
        if f == s.folder() {
            continue;
        }
        for p in notes_in(idx, f) {
            if !out.iter().any(|(_, q)| q == p) {
                out.push((f.to_string(), p.to_string()));
            }
        }
    }
    out
}

/// The open tasks in daily notes older than the setting allows, oldest note first. A task under
/// another open task moves with it, so only the top one is listed.
fn old_tasks(idx: &Index, cfg: &Config, s: &Settings, today: NaiveDate) -> Vec<Item> {
    if s.daily_tasks_after == 0 {
        return vec![];
    }
    let cutoff = today - Duration::days(s.daily_tasks_after as i64);
    let gf = cfg.tasks.global_filter.trim();
    let mut out = Vec::new();
    for (date, path) in daily::all(idx, &cfg.daily) {
        if date >= cutoff {
            break;
        }
        let Some(e) = idx.get(&path) else { continue };
        let Some(note) = e.note.as_deref() else {
            continue;
        };
        let open: Vec<u32> = note
            .items
            .iter()
            .filter(|i| {
                i.task
                    .as_ref()
                    .is_some_and(|t| !status_of(&cfg.tasks, t.status).0.is_done())
                    && (gf.is_empty() || i.raw.contains(gf))
            })
            .map(|i| i.line)
            .collect();
        for i in &note.items {
            if !open.contains(&i.line) || i.parent.is_some_and(|p| open.contains(&p)) {
                continue;
            }
            out.push(Item {
                kind: "task",
                path: path.clone(),
                from: "daily".into(),
                hash: e.hash.clone().unwrap_or_default(),
                text: i.raw.clone(),
                line: Some(i.line),
                date: Some(date.format("%Y-%m-%d").to_string()),
                source: None,
            });
        }
    }
    out
}

/// Everything waiting for the review, in order.
pub fn items(v: &Vault) -> Vec<Item> {
    let cfg = v.config();
    let (s, _) = Settings::from_config(&cfg);
    let (notes, tasks, fields) = {
        let idx = v.index();
        let notes = note_paths(&idx, &s);
        let fields: Vec<(Option<String>, Option<String>)> = notes
            .iter()
            .map(|(_, p)| (field(&idx, p, "captured"), field(&idx, p, "source")))
            .collect();
        (notes, old_tasks(&idx, &cfg, &s, Vault::today()), fields)
    };
    let mut out = Vec::new();
    for ((from, path), (captured, source)) in notes.into_iter().zip(fields) {
        let Ok(r) = v.read(&path) else { continue };
        let (_, body) = split_frontmatter(&r.content);
        out.push(Item {
            kind: "note",
            text: body.to_string(),
            path,
            from,
            hash: r.hash,
            line: None,
            date: captured,
            source,
        });
    }
    out.extend(tasks);
    out
}

/// How many items wait, and when the review is due.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Status {
    pub inbox: usize,
    pub sources: usize,
    pub tasks: usize,
    pub waiting: usize,
    /// The last review's date.
    pub last: Option<NaiveDate>,
    /// When the next review is due (`YYYY-MM-DDTHH:MM`, local time); none when never.
    pub next: Option<String>,
    /// It is due now.
    pub due: bool,
    pub folder: String,
}

/// The file that keeps the last review's date, in the vault so that every device knows it.
pub const REVIEW_FILE: &str = ".ox/review.toml";

#[derive(Serialize, Deserialize, Default)]
struct ReviewFile {
    last: Option<NaiveDate>,
}

pub fn last_review(root: &Path) -> Option<NaiveDate> {
    let t = std::fs::read_to_string(root.join(REVIEW_FILE)).ok()?;
    toml::from_str::<ReviewFile>(&t).ok()?.last
}

/// Note that the review was finished today.
pub fn finish(v: &Vault) -> Result<NaiveDate> {
    let today = Vault::today();
    let path = v.root().join(REVIEW_FILE);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = format!(
        "# When the inbox was last reviewed: every device reminds you from this date.\nlast = \"{}\"\n",
        today.format("%Y-%m-%d")
    );
    let tmp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)?;
    Ok(today)
}

/// When the next review is due: on the review day at the review time. A review counts for the
/// next review day at least four days after it, so one done early (on a Saturday, for a
/// Monday's) is not asked for again two days later. Never reviewed: the latest review day.
pub fn next_due(
    last: Option<NaiveDate>,
    day: Option<Weekday>,
    time: NaiveTime,
    today: NaiveDate,
) -> Option<NaiveDateTime> {
    let day = day?;
    let mut d = match last {
        Some(l) => l + Duration::days(4),
        None => today - Duration::days(6),
    };
    while d.weekday() != day {
        d += Duration::days(1);
    }
    Some(d.and_time(time))
}

pub fn status(v: &Vault) -> Status {
    let cfg = v.config();
    let (s, _) = Settings::from_config(&cfg);
    let now = Local::now().naive_local();
    let (inbox, sources, tasks) = {
        let idx = v.index();
        let notes = note_paths(&idx, &s);
        let inbox = notes.iter().filter(|(f, _)| f == "inbox").count();
        (
            inbox,
            notes.len() - inbox,
            old_tasks(&idx, &cfg, &s, now.date()).len(),
        )
    };
    let last = last_review(v.root());
    let next = next_due(
        last,
        s.day().ok().flatten(),
        s.time().unwrap_or_default(),
        now.date(),
    );
    Status {
        inbox,
        sources,
        tasks,
        waiting: inbox + sources + tasks,
        last,
        next: next.map(|n| n.format("%Y-%m-%dT%H:%M").to_string()),
        due: next.is_some_and(|n| now >= n),
        folder: s.folder().to_string(),
    }
}

// ---------------------------------------------------------------------------------------------
// Text helpers

/// A note's frontmatter and the text after it.
pub fn split_frontmatter(text: &str) -> (Option<&str>, &str) {
    let (open, rest) = match text.strip_prefix("---\n") {
        Some(r) => ("---\n", r),
        None => match text.strip_prefix("---\r\n") {
            Some(r) => ("---\r\n", r),
            None => return (None, text),
        },
    };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" || line.trim_end() == "..." {
            let end = open.len() + at + line.len();
            return (Some(&text[..end]), &text[end..]);
        }
        at += line.len();
    }
    (None, text)
}

static HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(#{1,6})[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$").unwrap());
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s{0,3}(`{3,}|~{3,})").unwrap());
static LIST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*)(?:[-*+]|\d+[.)])(?:\s+|$)").unwrap());

fn is_list(l: &str) -> bool {
    LIST.is_match(l)
}

fn lines_of(text: &str) -> (Vec<String>, &'static str, bool) {
    let crlf = text.contains("\r\n");
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();
    let trailing = text.ends_with('\n');
    if trailing || text.is_empty() {
        lines.pop();
    }
    (lines, if crlf { "\r\n" } else { "\n" }, trailing)
}

fn join(lines: &[String], eol: &str, trailing: bool) -> String {
    let mut out = lines.join(eol);
    if trailing && !lines.is_empty() {
        out.push_str(eol);
    }
    out
}

/// `text` with `add` put at the end of the section under `heading` (any level, outside code
/// blocks and the frontmatter), after its last line. A heading that is not there is added at the
/// end as `## heading`; no heading means the end of the note. Nothing else changes, and the
/// note's line endings are kept.
pub fn insert_under(text: &str, heading: &str, add: &[String]) -> String {
    let (mut lines, eol, trailing) = lines_of(text);
    let want = heading.trim().trim_start_matches('#').trim();
    let mut start = 0;
    if lines.first().is_some_and(|l| l == "---")
        && let Some(end) = lines.iter().skip(1).position(|l| l == "---" || l == "...")
    {
        start = end + 2;
    }
    let mut fence: Option<String> = None;
    let mut found: Option<(usize, usize)> = None;
    let mut end = lines.len();
    for (i, l) in lines.iter().enumerate().skip(start) {
        if let Some(c) = FENCE.captures(l) {
            let mark = &c[1];
            match &fence {
                None => fence = Some(mark.to_string()),
                Some(f)
                    if mark.starts_with(f.as_str()) && mark.chars().next() == f.chars().next() =>
                {
                    fence = None
                }
                _ => {}
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        if let Some(c) = HEADING.captures(l) {
            let level = c[1].len();
            match found {
                None if !want.is_empty() && c[2].trim().eq_ignore_ascii_case(want) => {
                    found = Some((i, level))
                }
                Some((_, lv)) if level <= lv => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
    }
    let last_text =
        |from: usize, to: usize| (from..to).rev().find(|&i| !lines[i].trim().is_empty());
    let mut add: Vec<String> = add.to_vec();
    let (pos, after_heading) = match found {
        Some((h, _)) => match last_text(h + 1, end) {
            Some(i) => (i + 1, false),
            None => (h + 1, true),
        },
        None => {
            let pos = last_text(start, lines.len()).map_or(start, |i| i + 1);
            if !want.is_empty() {
                add.insert(0, format!("## {want}"));
                if pos > 0 {
                    add.insert(0, String::new());
                }
                lines.splice(pos..pos, add);
                return join(&lines, eol, true);
            }
            (pos, pos == 0)
        }
    };
    if !after_heading
        && pos > 0
        && !(is_list(&lines[pos - 1]) && add.first().is_some_and(|a| is_list(a)))
    {
        add.insert(0, String::new());
    }
    let at_end = pos == lines.len();
    lines.splice(pos..pos, add);
    join(&lines, eol, trailing || at_end)
}

/// `text` without the `nth` time `part` occurs in it after `from` (a byte offset): whole lines
/// go with their line ending (and a blank line left doubled goes too); a part of a line leaves
/// the rest of it. `None` when it is not there.
pub fn remove_part(text: &str, from: usize, part: &str, nth: usize) -> Option<String> {
    let mut part = part.trim_matches(['\r', '\n']).to_string();
    if part.trim().is_empty() {
        return None;
    }
    if text.contains("\r\n") && !part.contains("\r\n") {
        part = part.replace('\n', "\r\n");
    }
    let s = from + text[from..].match_indices(&part).nth(nth)?.0;
    let e = s + part.len();
    let line_start = text[..s].rfind('\n').map_or(0, |i| i + 1).max(from);
    let line_end = text[e..].find('\n').map_or(text.len(), |i| e + i);
    let blank = |t: &str| t.trim().is_empty();
    if blank(&text[line_start..s]) && blank(&text[e..line_end]) {
        let cut = (line_end + 1).min(text.len());
        let mut out = format!("{}{}", &text[..line_start], &text[cut..]);
        // Two blank lines meeting where the part was: one goes. So does a blank line left first.
        let prev_blank = line_start == from
            || out[..line_start]
                .strip_suffix('\n')
                .map(|t| t.strip_suffix('\r').unwrap_or(t))
                .is_some_and(|t| blank(&t[t.rfind('\n').map_or(0, |i| i + 1)..]));
        let next_end = out[line_start..].find('\n').map(|i| line_start + i + 1);
        if prev_blank
            && let Some(ne) = next_end
            && blank(&out[line_start..ne])
        {
            out.replace_range(line_start..ne, "");
        }
        Some(out)
    } else {
        let before = text[..s].trim_end_matches([' ', '\t']);
        let after = text[e..].trim_start_matches([' ', '\t']);
        let gap =
            if !before.ends_with('\n') && !before.is_empty() && !after.starts_with(['\n', '\r']) {
                " "
            } else {
                ""
            };
        Some(format!("{before}{gap}{after}"))
    }
}

fn indent_of(l: &str) -> usize {
    l.len() - l.trim_start().len()
}

/// Lines with the indentation they all share taken off.
fn dedent(lines: &[String]) -> Vec<String> {
    let base = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| indent_of(l))
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| l.get(base..).unwrap_or(l.trim_start()).to_string())
        .collect()
}

/// A line made a task (`- [ ] …`) unless it is one, with the Tasks global filter if it lacks it.
fn to_task(line: &str, cfg: &Config) -> String {
    let line = line.trim_end();
    if tasks::split_task_line(line).is_some() {
        return line.to_string();
    }
    let text = LIST.replace(line, "").trim().to_string();
    let gf = cfg.tasks.global_filter.trim();
    if !gf.is_empty() && !text.contains(gf) {
        format!("- [ ] {gf} {text}")
    } else {
        format!("- [ ] {text}")
    }
}

/// An item's text as tasks: when every line is a list item, each one at the top is a task and
/// those under it stay under it; otherwise the first line is the task and the rest go beneath
/// it. Blank lines are dropped. The bool says which lines are tasks made here.
fn as_tasks(text: &str, cfg: &Config) -> Vec<(String, bool)> {
    let lines: Vec<String> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect();
    let lines = dedent(&lines);
    if lines.is_empty() {
        return vec![];
    }
    let under = " ".repeat(cfg.editor.tab_size.clamp(1, 8) as usize);
    if lines.iter().all(|l| is_list(l)) {
        lines
            .into_iter()
            .map(|l| {
                if indent_of(&l) == 0 {
                    (to_task(&l, cfg), true)
                } else {
                    (l, false)
                }
            })
            .collect()
    } else {
        let mut out = vec![(to_task(&lines[0], cfg), true)];
        out.extend(lines[1..].iter().map(|l| (format!("{under}{l}"), false)));
        out
    }
}

// ---------------------------------------------------------------------------------------------
// Acting on an item

/// What to do with an item (`review.act`).
#[derive(Deserialize, Debug, Clone, Default)]
pub struct Act {
    pub path: String,
    /// A note's hash when it was listed (or last edited in the review).
    #[serde(default)]
    pub hash: Option<String>,
    /// A daily note's task: its line and its text.
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub raw: Option<String>,
    /// Only this part of the note's text: the `nth` time (from 0) it occurs after the
    /// frontmatter.
    #[serde(default)]
    pub part: Option<String>,
    #[serde(default)]
    pub nth: usize,
    /// `task`, `done`, `cancel`, `move`, `new` or `delete`.
    pub action: String,
    /// The note it goes into (`task`, `move`), or the new note's path (`new`).
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub heading: Option<String>,
    #[serde(default)]
    pub scheduled: Option<String>,
    #[serde(default)]
    pub due: Option<String>,
    /// A template for the new note.
    #[serde(default)]
    pub template: Option<String>,
}

/// One file as an action changed it: its text before (none: it was not there), and its hash
/// after (none: it is gone, to `trashed`). Undo puts `before` back if the file is still `after`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Step {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trashed: Option<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Acted {
    pub steps: Vec<Step>,
    /// Where the item went, to open it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// What is left of a note when only a part was acted on: its new hash and text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<Left>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Left {
    pub hash: String,
    pub text: String,
}

fn date_arg(d: &Option<String>) -> Result<Option<Option<String>>> {
    match d.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(s) => {
            NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .map_err(|_| Error::Invalid(format!("bad date {s:?}: YYYY-MM-DD")))?;
            Ok(Some(Some(s.to_string())))
        }
    }
}

/// What the source becomes.
enum Source {
    /// The text without the item.
    Text(String),
    /// Nothing left: the note goes to the trash.
    Trash,
}

fn note_target(t: &Option<String>, what: &str) -> Result<String> {
    let t = t.as_deref().map(str::trim).unwrap_or("");
    if t.is_empty() {
        return Err(Error::Invalid(format!("{what}: which note?")));
    }
    let t = if t.ends_with(".md") {
        t.to_string()
    } else {
        format!("{t}.md")
    };
    Ok(t)
}

fn read_or_none(v: &Vault, path: &str) -> Result<Option<crate::vault::ReadResult>> {
    match v.read(path) {
        Ok(r) => Ok(Some(r)),
        Err(Error::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Write `text` to `path`, as a step (a new note when it is not there).
fn put(
    v: &Vault,
    path: &str,
    text: &str,
    before: Option<crate::vault::ReadResult>,
) -> Result<Step> {
    let w = match &before {
        Some(r) => v.write(path, text, Some(&r.hash), false)?,
        None => v.create(path, text)?,
    };
    Ok(Step {
        path: path.to_string(),
        before: before.map(|r| r.content),
        after: Some(w.hash),
        trashed: None,
    })
}

/// Put a step back as it was (on failure, or to undo).
fn put_back(v: &Vault, s: &Step) -> Result<()> {
    let now = read_or_none(v, &s.path)?;
    match (&s.before, now) {
        (Some(b), Some(r)) => {
            v.write(&s.path, b, Some(&r.hash), false)?;
        }
        (Some(b), None) => {
            v.create(&s.path, b)?;
            // The copy in the trash is the same text, back in its place: it goes.
            if let Some(t) = &s.trashed
                && t.starts_with(".trash/")
                && !t.split('/').any(|p| p == ".." || p == ".")
            {
                let abs = v.root().join(t);
                if std::fs::read(&abs)
                    .is_ok_and(|bytes| hash_bytes(&bytes) == hash_bytes(b.as_bytes()))
                {
                    let _ = std::fs::remove_file(&abs);
                }
            }
        }
        (None, Some(_)) => {
            v.trash(&s.path)?;
        }
        (None, None) => {}
    }
    Ok(())
}

/// What an action writes into its target: the note, the heading it goes under, and the lines.
type Addition = (String, String, Vec<String>);

/// Act on an item: put it where it goes, then take it out of where it was. If the second write
/// fails, the first is put back.
pub fn act(v: &Vault, a: &Act) -> Result<Acted> {
    let cfg = v.config();
    let (s, _) = Settings::from_config(&cfg);
    let today = Vault::today();
    let src = v.read(&a.path)?;
    let is_task = a.line.is_some();
    if !is_task
        && let Some(h) = &a.hash
        && *h != src.hash
    {
        return Err(Error::Conflict {
            path: a.path.clone(),
            disk_hash: src.hash,
        });
    }
    // The item's text, and what its note becomes without it.
    let (text, source, task_at) = if let Some(line) = a.line {
        let raw = a.raw.as_deref().unwrap_or("");
        let (lines, eol, trailing) = lines_of(&src.content);
        let raw = raw.trim_end_matches(['\r', '\n']);
        let at = line as usize;
        let idx = if lines.get(at).map(String::as_str) == Some(raw) {
            Some(at)
        } else {
            (1..=50usize)
                .flat_map(|d| [at.checked_sub(d), Some(at + d)])
                .flatten()
                .find(|&i| lines.get(i).map(String::as_str) == Some(raw))
        };
        let Some(idx) = idx else {
            return Err(Error::Conflict {
                path: a.path.clone(),
                disk_hash: src.hash,
            });
        };
        // The task and what is under it (indented further).
        let ind = indent_of(&lines[idx]);
        let mut end = idx + 1;
        while end < lines.len() && !lines[end].trim().is_empty() && indent_of(&lines[end]) > ind {
            end += 1;
        }
        let block = dedent(&lines[idx..end]);
        let mut rest = lines.clone();
        rest.drain(idx..end);
        (
            block.join("\n"),
            Source::Text(join(&rest, eol, trailing)),
            Some((idx, lines, eol, trailing)),
        )
    } else {
        let (fm, body) = split_frontmatter(&src.content);
        let from = fm.map_or(0, str::len);
        match a.part.as_deref().filter(|p| !p.trim().is_empty()) {
            Some(part) => {
                let rest = remove_part(&src.content, from, part, a.nth)
                    .ok_or_else(|| Error::Invalid("that part is not in the note".into()))?;
                let empty = split_frontmatter(&rest).1.trim().is_empty();
                (
                    part.trim_matches(['\r', '\n']).to_string(),
                    if empty {
                        Source::Trash
                    } else {
                        Source::Text(rest)
                    },
                    None,
                )
            }
            None => (
                body.trim_matches(['\r', '\n']).to_string(),
                Source::Trash,
                None,
            ),
        }
    };
    if text.trim().is_empty() && a.action != "delete" {
        return Err(Error::Invalid("the item is empty".into()));
    }
    // A daily note's task marked done, cancelled or dropped stays where it is.
    if let Some((idx, lines, eol, trailing)) = &task_at
        && matches!(a.action.as_str(), "done" | "cancel" | "delete")
    {
        let symbol = if a.action == "done" { 'x' } else { '-' };
        let mut lines = lines.clone();
        let changed = tasks::set_status_line(&lines[*idx], symbol, today, &cfg.tasks);
        lines.splice(*idx..=*idx, changed);
        let step = put(v, &a.path, &join(&lines, eol, *trailing), Some(src))?;
        return Ok(Acted {
            steps: vec![step],
            target: None,
            left: None,
        });
    }
    // Where it goes, and what is written there.
    let (target, add_text): (Option<String>, Option<Addition>) = match a.action.as_str() {
        "task" => {
            let t = note_target(&a.target, "a task")?;
            let edits = FieldEdits {
                scheduled: date_arg(&a.scheduled)?,
                due: date_arg(&a.due)?,
                ..Default::default()
            };
            let mut out = Vec::new();
            for (l, top) in as_tasks(&text, &cfg) {
                if !top {
                    out.push(l);
                    continue;
                }
                let mut l = tasks::set_fields(&l, &edits, today, &cfg.tasks)
                    .map_err(Error::Invalid)?
                    .remove(0);
                if cfg.tasks.set_created_date && !is_task {
                    l = tasks::set_date_field(&l, "created", Some(today), &cfg.tasks);
                }
                out.push(l);
            }
            let h = a.heading.clone().unwrap_or_default();
            (Some(t.clone()), Some((t, h, out)))
        }
        "done" | "cancel" => {
            // Under the Work Log of the day it was captured, done or cancelled.
            let day = field(&v.index(), &a.path, "captured")
                .and_then(|c| NaiveDate::parse_from_str(c.get(..10)?, "%Y-%m-%d").ok())
                .unwrap_or(today);
            let symbol = if a.action == "done" { 'x' } else { '-' };
            let mut out = Vec::new();
            for (l, top) in as_tasks(&text, &cfg) {
                if top {
                    out.extend(tasks::set_status_line(&l, symbol, day, &cfg.tasks));
                } else {
                    out.push(l);
                }
            }
            let t = daily::path_for(&cfg.daily, day);
            (Some(t.clone()), Some((t, s.work_log.clone(), out)))
        }
        "move" => {
            let t = note_target(&a.target, "move")?;
            let h = a.heading.clone().unwrap_or_default();
            let out = text.lines().map(str::to_string).collect();
            (Some(t.clone()), Some((t, h, out)))
        }
        "new" => {
            let t = note_target(&a.target, "a new note")?;
            (Some(t), None)
        }
        "delete" => (None, None),
        other => return Err(Error::Invalid(format!("unknown action {other:?}"))),
    };
    if target.as_deref() == Some(a.path.as_str()) {
        return Err(Error::Invalid("the item is in that note already".into()));
    }
    // The first write: where it goes.
    let mut steps = Vec::new();
    if let Some((t, heading, lines)) = add_text {
        v.check(&t, false)?;
        let mut before = read_or_none(v, &t)?;
        let mut created = None;
        if before.is_none() && matches!(a.action.as_str(), "done" | "cancel") {
            // A daily note is made from its template.
            if let Some(day) = daily::date_of(&cfg.daily, &t) {
                let (_, made) = v.daily_open(day)?;
                before = read_or_none(v, &t)?;
                if made {
                    created = before.as_ref().map(|r| r.hash.clone());
                }
            }
        }
        let old = before.as_ref().map_or("", |r| r.content.as_str());
        let new = insert_under(old, &heading, &lines);
        let mut step = put(v, &t, &new, before)?;
        if created.is_some() {
            step.before = None;
        }
        steps.push(step);
    } else if a.action == "new" {
        let t = target.clone().unwrap_or_default();
        let whole = !is_task && a.part.as_deref().is_none_or(|p| p.trim().is_empty());
        let content = match a
            .template
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            Some(tpl) => {
                let mut c = v.render_template(tpl, link_name(&t), today, &t, false)?;
                if !c.is_empty() && !c.ends_with('\n') {
                    c.push('\n');
                }
                if !c.is_empty() {
                    c.push('\n');
                }
                c + text.trim_end() + "\n"
            }
            // A whole note keeps its frontmatter.
            None if whole => src.content.clone(),
            None => text.trim_end().to_string() + "\n",
        };
        v.check(&t, false)?;
        if v.root().join(&t).exists() {
            return Err(Error::Exists(t));
        }
        steps.push(put(v, &t, &content, None)?);
    }
    // The second: taken out of where it was.
    let src_hash = src.hash.clone();
    let src_content = src.content.clone();
    let second = match &source {
        Source::Text(rest) => v
            .write(&a.path, rest, Some(&src_hash), false)
            .map(|w| Step {
                path: a.path.clone(),
                before: Some(src_content.clone()),
                after: Some(w.hash),
                trashed: None,
            }),
        Source::Trash => v.trash(&a.path).map(|dest| Step {
            path: a.path.clone(),
            before: Some(src_content.clone()),
            after: None,
            trashed: Some(dest),
        }),
    };
    match second {
        Ok(step) => {
            let left = match (&source, a.part.is_some(), &step.after) {
                (Source::Text(rest), true, Some(h)) => Some(Left {
                    hash: h.clone(),
                    text: split_frontmatter(rest).1.to_string(),
                }),
                _ => None,
            };
            steps.push(step);
            Ok(Acted {
                steps,
                target,
                left,
            })
        }
        Err(e) => {
            for s in steps.iter().rev() {
                let _ = put_back(v, s);
            }
            Err(e)
        }
    }
}

/// Undo an action: each file back as it was, if none changed since. Nothing is written when one
/// did.
pub fn undo(v: &Vault, steps: &[Step]) -> Result<()> {
    for s in steps {
        v.check(&s.path, false)?;
        let now = read_or_none(v, &s.path)?;
        if now.as_ref().map(|r| &r.hash) != s.after.as_ref() {
            return Err(Error::Conflict {
                path: s.path.clone(),
                disk_hash: now.map(|r| r.hash).unwrap_or_default(),
            });
        }
    }
    for s in steps.iter().rev() {
        put_back(v, s)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }
    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn v(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_capture_is_a_note_with_where_and_when() {
        assert_eq!(
            compose(
                "Call the bank\r\n[ ] about the card\n",
                "phone: share",
                at("2026-12-06 14:03"),
                None
            ),
            "---\ncaptured: 2026-12-06T14:03\nsource: \"phone: share\"\n---\nCall the bank\n- [ ] about the card\n"
        );
        assert_eq!(
            compose("", "", at("2026-12-06 14:03"), Some("2026-12-06 14.03.jpg")),
            "---\ncaptured: 2026-12-06T14:03\nsource: ox\n---\n![[2026-12-06 14.03.jpg]]\n"
        );
        assert_eq!(
            compose(
                "  [x] posted it",
                "cli",
                at("2026-12-06 14:03"),
                Some("p.png")
            ),
            "---\ncaptured: 2026-12-06T14:03\nsource: cli\n---\n![[p.png]]\n\n  - [x] posted it\n"
        );
        assert_eq!(
            note_path("Inbox", "2026-12-06 14.03", 1),
            "Inbox/2026-12-06 14.03.md"
        );
        assert_eq!(
            note_path("Inbox", "2026-12-06 14.03", 2),
            "Inbox/2026-12-06 14.03 2.md"
        );
    }

    #[test]
    fn text_goes_at_the_end_of_its_section() {
        let note = "---\ntags: [x]\n# not a heading\n---\n# Day\n\n## Work Log\n- [x] a\n\n## Notes\n```\n## Work Log\n```\nidea\n";
        assert_eq!(
            insert_under(note, "Work Log", &v(&["- [x] b"])),
            "---\ntags: [x]\n# not a heading\n---\n# Day\n\n## Work Log\n- [x] a\n- [x] b\n\n## Notes\n```\n## Work Log\n```\nidea\n"
        );
        // A paragraph after a list, or text after a paragraph, gets a blank line before it.
        assert_eq!(
            insert_under(note, "notes", &v(&["more"])),
            "---\ntags: [x]\n# not a heading\n---\n# Day\n\n## Work Log\n- [x] a\n\n## Notes\n```\n## Work Log\n```\nidea\n\nmore\n"
        );
        // An empty section: right under the heading. A subsection belongs to its section.
        assert_eq!(
            insert_under("# A\n\n## Work Log\n\n## B\n", "Work Log", &v(&["- [x] b"])),
            "# A\n\n## Work Log\n- [x] b\n\n## B\n"
        );
        assert_eq!(
            insert_under(
                "## Tasks\n- [ ] a\n### Later\n- [ ] b\n## Other\n",
                "Tasks",
                &v(&["- [ ] c"])
            ),
            "## Tasks\n- [ ] a\n### Later\n- [ ] b\n- [ ] c\n## Other\n"
        );
        // A heading that is not there is added; no heading, the end; line endings kept.
        assert_eq!(
            insert_under("Text\r\n", "Work Log", &v(&["- [x] b"])),
            "Text\r\n\r\n## Work Log\r\n- [x] b\r\n"
        );
        assert_eq!(
            insert_under("", "Work Log", &v(&["- [x] b"])),
            "## Work Log\n- [x] b\n"
        );
        assert_eq!(insert_under("- a", "", &v(&["- b"])), "- a\n- b\n");
        assert_eq!(insert_under("", "", &v(&["x"])), "x\n");
    }

    #[test]
    fn a_part_comes_out_and_the_rest_stays() {
        let fm = "---\ncaptured: x\n---\n";
        let t = format!("{fm}Call Bob\n\n- [ ] buy milk\n\nAn idea\n");
        assert_eq!(
            remove_part(&t, fm.len(), "- [ ] buy milk", 0).unwrap(),
            format!("{fm}Call Bob\n\nAn idea\n")
        );
        assert_eq!(
            remove_part(&t, fm.len(), "Call Bob", 0).unwrap(),
            format!("{fm}- [ ] buy milk\n\nAn idea\n")
        );
        assert_eq!(
            remove_part(&t, fm.len(), "Bob", 0).unwrap(),
            format!("{fm}Call\n\n- [ ] buy milk\n\nAn idea\n")
        );
        assert_eq!(remove_part(&t, fm.len(), "captured", 0), None);
        assert_eq!(remove_part("a b a\n", 0, "a", 1).unwrap(), "a b\n");
        assert_eq!(
            remove_part("x\r\ny\r\nz\r\n", 0, "y\n", 0).unwrap(),
            "x\r\nz\r\n"
        );
    }

    #[test]
    fn items_become_tasks() {
        let cfg = Config::default();
        let t = |s: &str| {
            as_tasks(s, &cfg)
                .into_iter()
                .map(|x| x.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            t("Call Bob\nabout the car"),
            v(&["- [ ] Call Bob", "    about the car"])
        );
        assert_eq!(
            t("- milk\n  - full fat\n* [x] eggs\n1. bread"),
            v(&["- [ ] milk", "  - full fat", "* [x] eggs", "- [ ] bread"])
        );
        let mut cfg = Config::default();
        cfg.tasks.global_filter = "#task".into();
        assert_eq!(as_tasks("Call Bob", &cfg)[0].0, "- [ ] #task Call Bob");
    }

    #[test]
    fn the_review_is_due_weekly() {
        let nine = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        let mon = Some(Weekday::Mon);
        // 2026-12-07 is a Monday.
        assert_eq!(
            next_due(Some(d("2026-12-07")), mon, nine, d("2026-12-07")),
            Some(at("2026-12-14 09:00"))
        );
        // Done on the Saturday before: that Monday's is done.
        assert_eq!(
            next_due(Some(d("2026-12-05")), mon, nine, d("2026-12-07")),
            Some(at("2026-12-14 09:00"))
        );
        // Done on the Thursday before: Monday's is still asked for.
        assert_eq!(
            next_due(Some(d("2026-12-03")), mon, nine, d("2026-12-07")),
            Some(at("2026-12-07 09:00"))
        );
        // Never done: the latest Monday.
        assert_eq!(
            next_due(None, mon, nine, d("2026-12-09")),
            Some(at("2026-12-07 09:00"))
        );
        assert_eq!(
            next_due(None, mon, nine, d("2026-12-07")),
            Some(at("2026-12-07 09:00"))
        );
        assert_eq!(next_due(None, None, nine, d("2026-12-07")), None);
        let s = |day: &str| Settings {
            review_day: day.into(),
            ..Default::default()
        };
        assert_eq!(s("Friday").day(), Ok(Some(Weekday::Fri)));
        assert_eq!(s("never").day(), Ok(None));
        assert!(s("someday").day().is_err());
    }

    #[test]
    fn bad_settings_are_reported() {
        let mut c = Config::default();
        c.plugins
            .insert("inbox".into(), serde_json::json!({ "folder": "../out" }));
        assert!(Settings::from_config(&c).1.unwrap().contains("folder"));
        c.plugins
            .insert("inbox".into(), serde_json::json!({ "review_time": "9am" }));
        assert!(Settings::from_config(&c).1.unwrap().contains("review_time"));
        c.plugins.insert(
            "inbox".into(),
            serde_json::json!({ "enabled": true, "sources": "Clippings, Readwise/", "review_day": "sunday" }),
        );
        let (s, e) = Settings::from_config(&c);
        assert_eq!(e, None);
        assert_eq!(
            s.source_folders().collect::<Vec<_>>(),
            ["Clippings", "Readwise"]
        );
    }

    fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, std::sync::Arc<Vault>) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ox")).unwrap();
        std::fs::write(
            dir.path().join(".ox/config.toml"),
            "[daily]\nfolder = \"Daily\"\nformat = \"YYYY-MM-DD\"\ntemplate = \"Templates/Day.md\"\n\n\
             [tasks]\nformat = \"emoji\"\n\n[plugins.inbox]\nsources = \"Clippings\"\n",
        )
        .unwrap();
        for (p, t) in files {
            let abs = dir.path().join(p);
            std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
            std::fs::write(abs, t).unwrap();
        }
        let v = Vault::open(dir.path()).unwrap();
        (dir, v)
    }

    #[test]
    fn capture_then_review_each_kind_of_item() {
        let old = (Vault::today() - Duration::days(10))
            .format("%Y-%m-%d")
            .to_string();
        let recent = (Vault::today() - Duration::days(2))
            .format("%Y-%m-%d")
            .to_string();
        let old_note = format!("Daily/{old}.md");
        let (dir, v) = vault(&[
            (
                "Templates/Day.md",
                "# {{date}}\n\n## Work Log\n\n## Notes\n",
            ),
            (
                "Projects/Plan.md",
                "# Plan\n\n## Tasks\n- [ ] first\n\n## Ideas\n",
            ),
            (
                "Clippings/Article.md",
                "---\nurl: https://example.com\n---\nA clipping\n",
            ),
            (
                old_note.as_str(),
                "# Old\n\n## Work Log\n- [ ] left open\n    - a detail\n- [x] done then\n- [ ] dropped\n- [ ] another\n",
            ),
            (format!("Daily/{recent}.md").as_str(), "- [ ] too recent\n"),
        ]);
        // Capture: a note, a picture and a task, and a second in the same minute.
        let a = capture(
            &v,
            "Call Bob\n\n[ ] buy milk\n\nAn idea for the plan",
            "test",
            None,
        )
        .unwrap();
        let b = capture(&v, "words", "test", Some(("png", b"\x89PNG"))).unwrap();
        assert!(a.path.starts_with("Inbox/") && a.path.ends_with(".md"));
        assert!(b.path.ends_with(" 2.md"), "{}", b.path);
        let pic = b.attachment.clone().unwrap();
        // In the attachment folder (the vault's root here), named by the capture's time.
        assert!(pic.ends_with(".png") && !pic.contains('/'), "{pic}");
        let bt = v.read(&b.path).unwrap().content;
        assert!(bt.contains("![[") && bt.ends_with("]]\n\nwords\n"), "{bt}");
        assert!(capture(&v, " ", "x", None).is_err());

        let items = items(&v);
        let kinds: Vec<(&str, &str)> = items
            .iter()
            .map(|i| (i.from.as_str(), i.path.as_str()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("inbox", a.path.as_str()),
                ("inbox", b.path.as_str()),
                ("Clippings", "Clippings/Article.md"),
                ("daily", old_note.as_str()),
                ("daily", old_note.as_str()),
                ("daily", old_note.as_str()),
            ]
        );
        let st = status(&v);
        assert_eq!((st.inbox, st.sources, st.tasks, st.waiting), (2, 1, 3, 6));
        assert_eq!(st.last, None);
        let first = &items[0];
        assert_eq!(first.source.as_deref(), Some("test"));

        // A part as a task in a project, scheduled.
        let r = act(
            &v,
            &Act {
                path: first.path.clone(),
                hash: Some(first.hash.clone()),
                part: Some("- [ ] buy milk".into()),
                action: "task".into(),
                target: Some("Projects/Plan".into()),
                heading: Some("Tasks".into()),
                scheduled: Some("2026-12-08".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let plan = v.read("Projects/Plan.md").unwrap().content;
        assert_eq!(
            plan,
            "# Plan\n\n## Tasks\n- [ ] first\n- [ ] buy milk ⏳ 2026-12-08\n\n## Ideas\n"
        );
        let left = r.left.clone().unwrap();
        assert_eq!(left.text, "Call Bob\n\nAn idea for the plan\n");
        // The old hash is refused now.
        let stale = Act {
            path: first.path.clone(),
            hash: Some(first.hash.clone()),
            action: "delete".into(),
            ..Default::default()
        };
        assert!(matches!(act(&v, &stale), Err(Error::Conflict { .. })));
        // Done already: under the Work Log of the day it was captured (made from the template).
        let r2 = act(
            &v,
            &Act {
                path: first.path.clone(),
                hash: Some(left.hash.clone()),
                part: Some("Call Bob".into()),
                action: "done".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let day = r2.target.clone().unwrap();
        let today = Vault::today().format("%Y-%m-%d").to_string();
        assert_eq!(day, format!("Daily/{today}.md"));
        assert_eq!(
            v.read(&day).unwrap().content,
            format!("# {today}\n\n## Work Log\n- [x] Call Bob ✅ {today}\n\n## Notes\n")
        );
        assert_eq!(r2.steps[0].before, None, "the daily note was made");
        // The rest moved under a heading: the capture is used up, to the trash.
        let h = r2.left.unwrap().hash;
        let r3 = act(
            &v,
            &Act {
                path: first.path.clone(),
                hash: Some(h),
                action: "move".into(),
                target: Some("Projects/Plan.md".into()),
                heading: Some("Ideas".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!dir.path().join(&first.path).exists());
        assert!(
            v.read("Projects/Plan.md")
                .unwrap()
                .content
                .ends_with("## Ideas\nAn idea for the plan\n")
        );
        // Undo puts both back; then the earlier ones too.
        undo(&v, &r3.steps).unwrap();
        assert!(dir.path().join(&first.path).exists());
        assert!(!dir.path().join(".trash").join(&first.path).exists());
        assert!(
            v.read("Projects/Plan.md")
                .unwrap()
                .content
                .ends_with("## Ideas\n")
        );
        undo(&v, &r2.steps).unwrap();
        assert!(!dir.path().join(&day).exists());
        undo(&v, &r.steps).unwrap();
        assert_eq!(v.read(&first.path).unwrap().hash, first.hash);
        assert_eq!(
            v.read("Projects/Plan.md").unwrap().content,
            "# Plan\n\n## Tasks\n- [ ] first\n\n## Ideas\n"
        );
        // Undo refuses when a file changed since.
        let r4 = act(
            &v,
            &Act {
                path: first.path.clone(),
                hash: Some(first.hash.clone()),
                action: "delete".into(),
                ..Default::default()
            },
        )
        .unwrap();
        v.create(&first.path, "someone else's\n").unwrap();
        assert!(undo(&v, &r4.steps).is_err());

        // A whole note made a new note, with its frontmatter.
        let clip = &items[2];
        let r5 = act(
            &v,
            &Act {
                path: clip.path.clone(),
                hash: Some(clip.hash.clone()),
                action: "new".into(),
                target: Some("Notes/Article".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            v.read("Notes/Article.md").unwrap().content,
            "---\nurl: https://example.com\n---\nA clipping\n"
        );
        assert!(!dir.path().join("Clippings/Article.md").exists());
        undo(&v, &r5.steps).unwrap();
        assert!(!dir.path().join("Notes/Article.md").exists());

        // Tasks in an old daily note: moved with what is under them, done or dropped in place.
        let t = |i: usize| Act {
            path: items[i].path.clone(),
            line: items[i].line,
            raw: Some(items[i].text.clone()),
            ..Default::default()
        };
        act(
            &v,
            &Act {
                action: "task".into(),
                target: Some("Projects/Plan".into()),
                heading: Some("Tasks".into()),
                due: Some("2026-12-24".into()),
                ..t(3)
            },
        )
        .unwrap();
        act(
            &v,
            &Act {
                action: "done".into(),
                ..t(4)
            },
        )
        .unwrap();
        act(
            &v,
            &Act {
                action: "delete".into(),
                ..t(5)
            },
        )
        .unwrap();
        assert_eq!(
            v.read(&old_note).unwrap().content,
            format!(
                "# Old\n\n## Work Log\n- [x] done then\n- [x] dropped ✅ {today}\n- [-] another ❌ {today}\n"
            )
        );
        assert!(
            v.read("Projects/Plan.md")
                .unwrap()
                .content
                .contains("- [ ] first\n- [ ] left open 📅 2026-12-24\n    - a detail\n")
        );
        // A task whose line changed is not found.
        assert!(
            act(
                &v,
                &Act {
                    action: "done".into(),
                    ..t(3)
                }
            )
            .is_err()
        );

        finish(&v).unwrap();
        assert_eq!(status(&v).last, Some(Vault::today()));
    }

    #[test]
    fn cancelled_in_place_or_into_the_work_log() {
        let old = (Vault::today() - Duration::days(10))
            .format("%Y-%m-%d")
            .to_string();
        let today = Vault::today().format("%Y-%m-%d").to_string();
        let old_note = format!("Daily/{old}.md");
        let day = format!("Daily/{today}.md");
        for (format, mark) in [
            ("emoji", format!("❌ {today}")),
            // Fields two spaces apart, as the Tasks plugin writes them in Dataview's format.
            ("dataview", format!(" [cancelled:: {today}]")),
        ] {
            let (dir, _) = vault(&[
                (
                    "Templates/Day.md",
                    "# {{date}}\n\n## Work Log\n\n## Notes\n",
                ),
                (
                    old_note.as_str(),
                    "# Old\n\n## Work Log\n- [ ] not needed now\n    - a detail\n- [ ] still open\n",
                ),
            ]);
            let cfg = dir.path().join(".ox/config.toml");
            let text = std::fs::read_to_string(&cfg)
                .unwrap()
                .replace("\"emoji\"", &format!("\"{format}\""));
            std::fs::write(&cfg, text).unwrap();
            let v = Vault::open(dir.path()).unwrap();

            // A task in an old daily note: cancelled where it is, what is under it kept.
            let task = items(&v)
                .into_iter()
                .find(|i| i.text.contains("not needed now"))
                .unwrap();
            let r = act(
                &v,
                &Act {
                    path: task.path.clone(),
                    line: task.line,
                    raw: Some(task.text.clone()),
                    action: "cancel".into(),
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(r.target, None);
            assert_eq!(
                v.read(&old_note).unwrap().content,
                format!(
                    "# Old\n\n## Work Log\n- [-] not needed now {mark}\n    - a detail\n- [ ] still open\n"
                ),
                "{format}"
            );

            // A capture: a cancelled task under the Work Log of its day, the capture used up.
            let c = capture(&v, "Call the bank", "test", None).unwrap();
            let r = act(
                &v,
                &Act {
                    path: c.path.clone(),
                    hash: Some(v.read(&c.path).unwrap().hash),
                    action: "cancel".into(),
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(r.target.as_deref(), Some(day.as_str()));
            assert_eq!(
                v.read(&day).unwrap().content,
                format!("# {today}\n\n## Work Log\n- [-] Call the bank {mark}\n\n## Notes\n"),
                "{format}"
            );
            assert!(!dir.path().join(&c.path).exists());
            // Undo: the capture back, and the daily note it made gone.
            undo(&v, &r.steps).unwrap();
            assert!(dir.path().join(&c.path).exists());
            assert!(!dir.path().join(&day).exists());
        }
    }

    #[test]
    fn capture_without_opening_the_vault() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".obsidian")).unwrap();
        std::fs::write(
            dir.path().join(".obsidian/app.json"),
            r#"{"attachmentFolderPath":"Files"}"#,
        )
        .unwrap();
        let a =
            capture_direct(dir.path(), "from the shell", "cli", Some(("JPG", b"jpeg"))).unwrap();
        let b = capture_direct(dir.path(), "again", "cli", None).unwrap();
        assert!(a.attachment.as_deref().unwrap().starts_with("Files/"));
        assert_ne!(a.path, b.path);
        let t = std::fs::read_to_string(dir.path().join(&a.path)).unwrap();
        assert!(
            t.contains("source: cli\n") && t.contains(".jpg]]\n\nfrom the shell\n"),
            "{t}"
        );
        assert!(
            std::fs::read_dir(dir.path().join("Inbox"))
                .unwrap()
                .all(|e| !e.unwrap().file_name().to_string_lossy().starts_with('.'))
        );
    }

    #[test]
    fn the_capture_window_only_captures() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let r = crate::rpc::capture_only(
            dir.path(),
            "capture.add",
            json!({ "text": "from the window", "ext": "png", "data": "iVBORw0K" }),
        )
        .unwrap();
        let path = r["path"].as_str().unwrap();
        let t = std::fs::read_to_string(dir.path().join(path)).unwrap();
        assert!(
            t.contains("source: desktop\n") && t.ends_with("from the window\n"),
            "{t}"
        );
        let pic = r["attachment"].as_str().unwrap();
        assert_eq!(std::fs::read(dir.path().join(pic)).unwrap(), b"\x89PNG\r\n");
        // Nothing else: the window has no vault open.
        let e = crate::rpc::capture_only(dir.path(), "note.read", json!({ "path": path }));
        assert_eq!(e.unwrap_err().code, "no_vault");
        // A file without its extension is refused, and nothing is written.
        let before = std::fs::read_dir(dir.path().join("Inbox")).unwrap().count();
        assert!(
            crate::rpc::capture_only(
                dir.path(),
                "capture.add",
                json!({ "text": "x", "data": "AAAA" })
            )
            .is_err()
        );
        assert_eq!(
            std::fs::read_dir(dir.path().join("Inbox")).unwrap().count(),
            before
        );
    }
}
