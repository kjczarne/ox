//! The reference library that citations draw on, and citations and bibliographies rendered in
//! a CSL style (with [hayagriva](https://github.com/typst/hayagriva)).
//!
//! Sources, in order:
//! - a file set in `[citations] library`: BibLaTeX or BibTeX (`.bib`), or CSL JSON (`.json`);
//! - Zotero's own database (`zotero.sqlite` in its data folder), always read from a copy, so
//!   Zotero's file is never opened or locked, whether Zotero is running or not. Keys come from
//!   Better BibTeX's database when it has one for an item, then Zotero's Citation Key field,
//!   and are otherwise made as Better BibTeX makes them by default (author, three title words,
//!   year).

use crate::cite;
use crate::config::CitationsConfig;
use hayagriva::citationberg::json::Item as CslItem;
use hayagriva::citationberg::taxonomy::Locator;
use hayagriva::citationberg::{IndependentStyle, Locale, Style};
use hayagriva::{
    BibliographyDriver, BibliographyRequest, CitationItem, CitationRequest, CitePurpose, ElemChild,
    ElemChildren, LocatorPayload, SpecificLocator,
};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// One reference, as citations, hover cards, literature notes and agents see it.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Reference {
    pub key: String,
    /// The CSL type (`article-journal`, `book`, `paper-conference`, …).
    pub kind: String,
    pub title: String,
    /// "Family, Given", in order.
    pub authors: Vec<String>,
    /// "Given Family, Given Family" (the Citations plugin's `{{authorString}}`).
    pub author_string: String,
    pub year: Option<String>,
    /// The date as written in the library (`2021-05-14`, `2021`).
    pub date: Option<String>,
    pub container: Option<String>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub page: Option<String>,
    pub publisher: Option<String>,
    pub place: Option<String>,
    pub doi: Option<String>,
    pub url: Option<String>,
    #[serde(rename = "abstract")]
    pub abstract_: Option<String>,
    /// `zotero://select/…`, to show the item in Zotero.
    pub zotero: Option<String>,
    /// The key was made by Ox (the item had none).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub generated_key: bool,
}

enum Items {
    Csl(Vec<CslItem>),
    Bib(Vec<hayagriva::Entry>),
}

pub struct Library {
    /// Where the library came from, for status lines.
    pub source: String,
    pub refs: Vec<Reference>,
    by_key: HashMap<String, usize>,
    items: Items,
    haystacks: Vec<String>,
    pub warnings: Vec<String>,
    /// Files read, with their modification times then.
    stamps: Vec<(PathBuf, Option<SystemTime>)>,
}

/// Where the library is read from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    File(PathBuf),
    Zotero(PathBuf),
}

impl Source {
    pub fn describe(&self) -> String {
        match self {
            Source::File(p) => p.display().to_string(),
            Source::Zotero(d) => format!("Zotero ({})", d.display()),
        }
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// A path from the settings: absolute, `~/…`, or in the vault.
pub fn expand(root: &Path, p: &str) -> PathBuf {
    let p = p.trim();
    if let Some(rest) = p.strip_prefix("~/")
        && let Some(h) = home()
    {
        return h.join(rest);
    }
    let pb = PathBuf::from(p);
    if pb.is_absolute() { pb } else { root.join(pb) }
}

/// Zotero's data folder, as Zotero finds it: its profile's `dataDir`, else `~/Zotero`.
fn zotero_data_dir() -> Option<PathBuf> {
    // Unit tests never look at the machine's own Zotero.
    if cfg!(test) {
        return None;
    }
    let home = home()?;
    for profiles in [
        ".zotero/zotero",
        "Library/Application Support/Zotero/Profiles",
    ] {
        let Ok(rd) = std::fs::read_dir(home.join(profiles)) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(prefs) = std::fs::read_to_string(e.path().join("prefs.js")) else {
                continue;
            };
            if let Some(line) = prefs
                .lines()
                .find(|l| l.contains("\"extensions.zotero.dataDir\""))
                && let Some(dir) = line.split('"').nth(3)
                && Path::new(dir).join("zotero.sqlite").exists()
            {
                return Some(PathBuf::from(dir));
            }
        }
    }
    let d = home.join("Zotero");
    d.join("zotero.sqlite").exists().then_some(d)
}

/// The source the settings point to, and notes on what was passed over.
pub fn find_source(root: &Path, cfg: &CitationsConfig) -> (Option<Source>, Vec<String>) {
    let mut notes = Vec::new();
    if !cfg.library.trim().is_empty() {
        let p = expand(root, &cfg.library);
        if p.is_file() {
            return (Some(Source::File(p)), notes);
        }
        notes.push(format!("{} does not exist", cfg.library.trim()));
    }
    let z = cfg.zotero.trim();
    if z.eq_ignore_ascii_case("off") {
        return (None, notes);
    }
    let dir = if z.is_empty() {
        zotero_data_dir()
    } else {
        Some(expand(root, z))
    };
    match dir {
        Some(d) if d.join("zotero.sqlite").is_file() => (Some(Source::Zotero(d)), notes),
        Some(d) => {
            notes.push(format!("no zotero.sqlite in {}", d.display()));
            (None, notes)
        }
        None => (None, notes),
    }
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl Library {
    pub fn load(src: &Source) -> Result<Library, String> {
        match src {
            Source::File(p) => load_file(p),
            Source::Zotero(d) => load_zotero(d),
        }
    }

    /// Whether the files it was read from have changed since.
    pub fn changed(&self) -> bool {
        self.stamps.iter().any(|(p, t)| mtime(p) != *t)
    }

    pub fn len(&self) -> usize {
        self.refs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.refs.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&Reference> {
        self.by_key.get(key).map(|&i| &self.refs[i])
    }

    /// References matching a search (key, authors, title, year, container), best first.
    pub fn search(&self, q: &str, limit: usize) -> Vec<&Reference> {
        use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
        let q = q.trim().trim_start_matches('@');
        if q.is_empty() {
            let mut all: Vec<&Reference> = self.refs.iter().collect();
            all.sort_by(|a, b| b.year.cmp(&a.year).then_with(|| a.key.cmp(&b.key)));
            all.truncate(limit);
            return all;
        }
        let mut m = nucleo_matcher::Matcher::new(nucleo_matcher::Config::DEFAULT);
        let pat = Pattern::parse(q, CaseMatching::Ignore, Normalization::Smart);
        let mut scored: Vec<(u32, usize)> = self
            .haystacks
            .iter()
            .enumerate()
            .filter_map(|(i, h)| {
                let mut buf = Vec::new();
                let s = pat.score(nucleo_matcher::Utf32Str::new(h, &mut buf), &mut m)?;
                Some((s, i))
            })
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| self.refs[a.1].key.cmp(&self.refs[b.1].key))
        });
        scored
            .into_iter()
            .take(limit)
            .map(|(_, i)| &self.refs[i])
            .collect()
    }

    /// The cited references as CSL JSON (for a Markdown export's bibliography file).
    pub fn csl_json(&self, keys: &[String]) -> Value {
        let mut out = Vec::new();
        for k in keys {
            let Some(&i) = self.by_key.get(k) else {
                continue;
            };
            match &self.items {
                Items::Csl(items) => out.push(serde_json::to_value(&items[i]).unwrap_or_default()),
                Items::Bib(_) => out.push(reference_csl(&self.refs[i])),
            }
        }
        Value::Array(out)
    }

    fn build(
        source: String,
        refs: Vec<Reference>,
        items: Items,
        warnings: Vec<String>,
        stamps: Vec<(PathBuf, Option<SystemTime>)>,
    ) -> Library {
        let by_key = refs
            .iter()
            .enumerate()
            .map(|(i, r)| (r.key.clone(), i))
            .collect();
        let haystacks = refs
            .iter()
            .map(|r| {
                format!(
                    "{} {} {} {} {}",
                    r.key,
                    r.authors.join(" "),
                    r.year.as_deref().unwrap_or(""),
                    r.title,
                    r.container.as_deref().unwrap_or("")
                )
            })
            .collect();
        Library {
            source,
            refs,
            by_key,
            items,
            haystacks,
            warnings,
            stamps,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Files: CSL JSON and BibLaTeX

fn load_file(p: &Path) -> Result<Library, String> {
    let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let stamps = vec![(p.to_path_buf(), mtime(p))];
    let source = p.display().to_string();
    let is_json = p
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        || text.trim_start().starts_with('[');
    if is_json {
        let items: Vec<Value> =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        return Ok(from_csl(source, items, vec![], stamps));
    }
    let lib = hayagriva::io::from_biblatex_str(&text).map_err(|errs| {
        format!(
            "{}: {}",
            p.display(),
            errs.iter()
                .take(3)
                .map(|e| format!("{e:?}"))
                .collect::<Vec<_>>()
                .join("; ")
        )
    })?;
    let entries: Vec<hayagriva::Entry> = lib.iter().cloned().collect();
    let refs = entries.iter().map(entry_reference).collect();
    Ok(Library::build(
        source,
        refs,
        Items::Bib(entries),
        vec![],
        stamps,
    ))
}

fn from_csl(
    source: String,
    items: Vec<Value>,
    mut warnings: Vec<String>,
    stamps: Vec<(PathBuf, Option<SystemTime>)>,
) -> Library {
    let mut refs = Vec::new();
    let mut csl = Vec::new();
    let mut seen = HashSet::new();
    for v in items {
        let Some(key) = v.get("id").and_then(|k| match k {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }) else {
            continue;
        };
        if !seen.insert(key.clone()) {
            warnings.push(format!("the key {key} is used twice; the first is kept"));
            continue;
        }
        // Ox's own fields, and values CSL JSON has no place for (true/false, null), are left
        // out of what hayagriva reads.
        let mut clean = v.clone();
        if let Some(o) = clean.as_object_mut() {
            o.retain(|k, x| !k.starts_with("ox-") && !matches!(x, Value::Bool(_) | Value::Null));
        }
        match serde_json::from_value::<CslItem>(clean) {
            Ok(item) => {
                let mut r = csl_reference(&key, &v);
                r.zotero = v
                    .get("ox-zotero")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or(r.zotero);
                r.generated_key = v.get("ox-generated").and_then(Value::as_bool) == Some(true);
                refs.push(r);
                csl.push(item);
            }
            Err(e) => warnings.push(format!("{key}: {e}")),
        }
    }
    Library::build(source, refs, Items::Csl(csl), warnings, stamps)
}

fn s_of(v: &Value, k: &str) -> Option<String> {
    match v.get(k)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn csl_name(n: &Value) -> Option<(String, String)> {
    if let Some(l) = s_of(n, "literal") {
        return Some((l.clone(), l));
    }
    let family = s_of(n, "family")?;
    match s_of(n, "given") {
        Some(g) => Some((format!("{family}, {g}"), format!("{g} {family}"))),
        None => Some((family.clone(), family)),
    }
}

/// A reference from a CSL JSON item.
fn csl_reference(key: &str, v: &Value) -> Reference {
    let names: Vec<(String, String)> = v
        .get("author")
        .or_else(|| v.get("editor"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(csl_name).collect())
        .unwrap_or_default();
    let issued = v.get("issued");
    let parts = issued
        .and_then(|d| d.get("date-parts"))
        .and_then(|p| p.get(0))
        .and_then(Value::as_array);
    let date = match parts {
        Some(p) => Some(
            p.iter()
                .filter_map(|x| x.as_i64().or_else(|| x.as_str()?.parse().ok()))
                .enumerate()
                .map(|(i, n)| {
                    if i == 0 {
                        format!("{n}")
                    } else {
                        format!("{n:02}")
                    }
                })
                .collect::<Vec<_>>()
                .join("-"),
        ),
        None => issued.and_then(|d| s_of(d, "literal").or_else(|| s_of(d, "raw"))),
    }
    .filter(|d| !d.is_empty());
    let year = date
        .as_deref()
        .and_then(|d| d.get(..4))
        .filter(|y| y.chars().all(|c| c.is_ascii_digit()))
        .map(str::to_string);
    Reference {
        key: key.to_string(),
        kind: s_of(v, "type").unwrap_or_else(|| "article".into()),
        title: s_of(v, "title").unwrap_or_default(),
        authors: names.iter().map(|n| n.0.clone()).collect(),
        author_string: names
            .iter()
            .map(|n| n.1.clone())
            .collect::<Vec<_>>()
            .join(", "),
        year,
        date,
        container: s_of(v, "container-title"),
        volume: s_of(v, "volume"),
        issue: s_of(v, "issue"),
        page: s_of(v, "page"),
        publisher: s_of(v, "publisher"),
        place: s_of(v, "publisher-place"),
        doi: s_of(v, "DOI"),
        url: s_of(v, "URL"),
        abstract_: s_of(v, "abstract"),
        zotero: None,
        generated_key: false,
    }
}

/// A reference from a BibLaTeX entry.
fn entry_reference(e: &hayagriva::Entry) -> Reference {
    let names: Vec<(String, String)> = e
        .authors()
        .or_else(|| e.editors())
        .unwrap_or(&[])
        .iter()
        .map(|p| match &p.given_name {
            Some(g) => (format!("{}, {g}", p.name), format!("{g} {}", p.name)),
            None => (p.name.clone(), p.name.clone()),
        })
        .collect();
    let date = e.date_any();
    let parent = e.parents().first();
    let opt = |s: String| (!s.trim().is_empty()).then(|| s.trim().to_string());
    Reference {
        key: e.key().to_string(),
        kind: format!("{:?}", e.entry_type()).to_lowercase(),
        title: e.title().map(|t| t.to_string()).unwrap_or_default(),
        authors: names.iter().map(|n| n.0.clone()).collect(),
        author_string: names
            .iter()
            .map(|n| n.1.clone())
            .collect::<Vec<_>>()
            .join(", "),
        year: date.map(|d| d.year.to_string()),
        date: date.map(|d| {
            let mut s = d.year.to_string();
            if let Some(m) = d.month {
                s.push_str(&format!("-{:02}", m + 1));
                if let Some(day) = d.day {
                    s.push_str(&format!("-{:02}", day + 1));
                }
            }
            s
        }),
        container: parent.and_then(|p| p.title()).map(|t| t.to_string()),
        volume: e
            .volume()
            .or_else(|| parent.and_then(|p| p.volume()))
            .map(|v| v.to_string())
            .and_then(opt),
        issue: e
            .issue()
            .or_else(|| parent.and_then(|p| p.issue()))
            .map(|v| v.to_string())
            .and_then(opt),
        page: e.page_range().map(|v| v.to_string()).and_then(opt),
        publisher: e
            .publisher()
            .or_else(|| parent.and_then(|p| p.publisher()))
            .and_then(|p| p.name())
            .map(|v| v.to_string()),
        place: e.location().map(|v| v.to_string()),
        doi: e.doi().map(str::to_string),
        url: e.url_any().map(|u| u.value.to_string()),
        abstract_: e.abstract_().map(|v| v.to_string()),
        zotero: Some(format!("zotero://select/items/@{}", e.key())),
        generated_key: false,
    }
}

/// A reference as CSL JSON (for BibLaTeX libraries' Markdown export files).
fn reference_csl(r: &Reference) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), json!(r.key));
    m.insert("type".into(), json!(r.kind));
    m.insert("title".into(), json!(r.title));
    let authors: Vec<Value> = r
        .authors
        .iter()
        .map(|a| match a.split_once(", ") {
            Some((f, g)) => json!({ "family": f, "given": g }),
            None => json!({ "literal": a }),
        })
        .collect();
    m.insert("author".into(), Value::Array(authors));
    if let Some(y) = &r.year {
        m.insert(
            "issued".into(),
            json!({ "date-parts": [[y.parse::<i64>().unwrap_or(0)]] }),
        );
    }
    for (k, v) in [
        ("container-title", &r.container),
        ("volume", &r.volume),
        ("issue", &r.issue),
        ("page", &r.page),
        ("publisher", &r.publisher),
        ("publisher-place", &r.place),
        ("DOI", &r.doi),
        ("URL", &r.url),
    ] {
        if let Some(v) = v {
            m.insert(k.into(), json!(v));
        }
    }
    Value::Object(m)
}

// ---------------------------------------------------------------------------------------------
// Zotero

/// Zotero item types as CSL types.
fn csl_type(zotero: &str) -> &'static str {
    match zotero {
        "journalArticle" => "article-journal",
        "magazineArticle" => "article-magazine",
        "newspaperArticle" => "article-newspaper",
        "preprint" => "article",
        "conferencePaper" => "paper-conference",
        "book" => "book",
        "bookSection" => "chapter",
        "thesis" => "thesis",
        "report" => "report",
        "webpage" => "webpage",
        "blogPost" => "post-weblog",
        "forumPost" => "post",
        "computerProgram" => "software",
        "dataset" => "dataset",
        "document" => "document",
        "manuscript" => "manuscript",
        "presentation" => "speech",
        "patent" => "patent",
        "letter" | "email" | "instantMessage" => "personal_communication",
        "interview" => "interview",
        "film" | "videoRecording" => "motion_picture",
        "audioRecording" | "podcast" => "song",
        "radioBroadcast" | "tvBroadcast" => "broadcast",
        "encyclopediaArticle" => "entry-encyclopedia",
        "dictionaryEntry" => "entry-dictionary",
        "standard" => "standard",
        "map" => "map",
        "artwork" => "graphic",
        "case" => "legal_case",
        "statute" => "legislation",
        "bill" => "bill",
        "hearing" => "hearing",
        _ => "article",
    }
}

/// Zotero (base) fields as CSL variables.
fn csl_field(base: &str) -> Option<&'static str> {
    Some(match base {
        "title" => "title",
        "abstractNote" => "abstract",
        "publicationTitle" => "container-title",
        "journalAbbreviation" => "container-title-short",
        "shortTitle" => "title-short",
        "volume" => "volume",
        "issue" => "issue",
        "pages" => "page",
        "numPages" => "number-of-pages",
        "numberOfVolumes" => "number-of-volumes",
        "edition" => "edition",
        "publisher" => "publisher",
        "place" => "publisher-place",
        "DOI" => "DOI",
        "url" => "URL",
        "ISBN" => "ISBN",
        "ISSN" => "ISSN",
        "series" => "collection-title",
        "seriesNumber" => "collection-number",
        "seriesTitle" => "collection-title",
        "language" => "language",
        "number" => "number",
        "archiveID" => "number",
        "type" => "genre",
        "medium" => "medium",
        "archive" => "archive",
        "archiveLocation" => "archive_location",
        "callNumber" => "call-number",
        "section" => "section",
        "conferenceName" | "meetingName" => "event-title",
        "versionNumber" => "version",
        "extra" => "note",
        "accessDate" => "accessed",
        "date" => "issued",
        _ => return None,
    })
}

/// Zotero creator types as CSL name variables.
fn csl_creator(t: &str) -> &'static str {
    match t {
        "editor" => "editor",
        "bookAuthor" => "container-author",
        "seriesEditor" => "collection-editor",
        "translator" => "translator",
        "director" => "director",
        "interviewer" => "interviewer",
        "recipient" => "recipient",
        "reviewedAuthor" => "reviewed-author",
        "composer" => "composer",
        "contributor" | "commenter" | "castMember" | "guest" | "producer" | "scriptwriter"
        | "wordsBy" | "counsel" | "attorneyAgent" | "cosponsor" => "contributor",
        _ => "author",
    }
}

/// A Zotero date (`2021-05-00 May 2021`) as a CSL date.
fn csl_date(z: &str) -> Value {
    let iso = z.get(..10).unwrap_or("");
    let parts: Vec<i64> = iso.split('-').filter_map(|p| p.parse().ok()).collect();
    if parts.len() == 3 && parts[0] > 0 {
        let dp: Vec<i64> = parts.into_iter().take_while(|&n| n > 0).collect();
        return json!({ "date-parts": [dp] });
    }
    let text = z.get(11..).unwrap_or(z).trim();
    json!({ "literal": text })
}

fn copy_db(dir: &Path, name: &str, to: &Path) -> std::io::Result<bool> {
    let src = dir.join(name);
    if !src.is_file() {
        return Ok(false);
    }
    std::fs::copy(&src, to.join(name))?;
    let wal = dir.join(format!("{name}-wal"));
    if wal.is_file() {
        std::fs::copy(&wal, to.join(format!("{name}-wal")))?;
    }
    Ok(true)
}

fn table_or(db: &rusqlite::Connection, a: &'static str, b: &'static str) -> &'static str {
    let has = db
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type IN ('table','view') AND name = ?1",
            [a],
            |_| Ok(()),
        )
        .is_ok();
    if has { a } else { b }
}

/// The start of the name of each folder Zotero's files are copied into, so that one left by a
/// process that ended while reading (a killed Ox) is known and removed by the next read.
const COPY_PREFIX: &str = "ox-zotero-";

/// Remove the folders of copies in `tmp` older than `age`. A read takes a moment and removes
/// its own folder, so an older one was left behind.
fn sweep_copies(tmp: &Path, age: std::time::Duration) {
    let Ok(rd) = std::fs::read_dir(tmp) else {
        return;
    };
    for e in rd.flatten() {
        if !e.file_name().to_string_lossy().starts_with(COPY_PREFIX)
            || !e.file_type().is_ok_and(|t| t.is_dir())
        {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|a| a >= age);
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

fn load_zotero(dir: &Path) -> Result<Library, String> {
    let err = |e: &dyn std::fmt::Display| format!("Zotero ({}): {e}", dir.display());
    let stamps = ["zotero.sqlite", "zotero.sqlite-wal", "better-bibtex.sqlite"]
        .iter()
        .map(|n| (dir.join(n), mtime(&dir.join(n))))
        .collect();
    // A copy, so Zotero's own files are never opened (Zotero keeps an exclusive lock on its
    // database while it runs). The copy's write-ahead log brings in Zotero's latest changes.
    sweep_copies(&std::env::temp_dir(), std::time::Duration::from_secs(600));
    let tmp = tempfile::Builder::new()
        .prefix(COPY_PREFIX)
        .tempdir()
        .map_err(|e| err(&e))?;
    copy_db(dir, "zotero.sqlite", tmp.path()).map_err(|e| err(&e))?;
    let bbt = copy_db(dir, "better-bibtex.sqlite", tmp.path()).unwrap_or(false);
    let db = rusqlite::Connection::open(tmp.path().join("zotero.sqlite")).map_err(|e| err(&e))?;
    let (items, warnings) = zotero_items(&db, bbt.then(|| tmp.path().join("better-bibtex.sqlite")))
        .map_err(|e| err(&e))?;
    let mut lib = from_csl(
        format!("Zotero ({})", dir.display()),
        items,
        warnings,
        stamps,
    );
    lib.refs.sort_by(|a, b| a.key.cmp(&b.key));
    // `from_csl` keeps items and references in step; sort both the same way.
    if let Items::Csl(items) = &mut lib.items {
        items.sort_by(|a, b| a.id().cmp(&b.id()));
    }
    Ok(Library::build(
        lib.source,
        lib.refs,
        lib.items,
        lib.warnings,
        lib.stamps,
    ))
}

struct ZItem {
    id: i64,
    key: String,
    library: i64,
    kind: String,
    fields: Vec<(String, String)>,
    creators: Vec<(String, Option<String>, String)>,
}

/// Zotero's items as CSL JSON, with keys.
fn zotero_items(
    db: &rusqlite::Connection,
    bbt: Option<PathBuf>,
) -> rusqlite::Result<(Vec<Value>, Vec<String>)> {
    let types = table_or(db, "itemTypesCombined", "itemTypes");
    let fields = table_or(db, "fieldsCombined", "fields");
    let bases = table_or(db, "baseFieldMappingsCombined", "baseFieldMappings");
    // The person's own library comes first, so a work also in a group library is cited from it.
    let user: i64 = db
        .query_row(
            "SELECT libraryID FROM libraries WHERE type = 'user'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(1);
    let mut items: Vec<ZItem> = Vec::new();
    let mut at: HashMap<i64, usize> = HashMap::new();
    {
        let mut q = db.prepare(&format!(
            "SELECT i.itemID, i.key, i.libraryID, t.typeName FROM items i JOIN {types} t ON t.itemTypeID = i.itemTypeID \
             WHERE t.typeName NOT IN ('attachment', 'note', 'annotation') \
             AND i.itemID NOT IN (SELECT itemID FROM deletedItems) \
             ORDER BY i.libraryID != {user}, i.libraryID, i.itemID"
        ))?;
        let rows = q.query_map([], |r| {
            Ok(ZItem {
                id: r.get(0)?,
                key: r.get(1)?,
                library: r.get(2)?,
                kind: r.get(3)?,
                fields: vec![],
                creators: vec![],
            })
        })?;
        for it in rows {
            let it = it?;
            at.insert(it.id, items.len());
            items.push(it);
        }
    }
    let mut base_of: HashMap<(i64, i64), String> = HashMap::new();
    {
        let mut q = db.prepare(&format!(
            "SELECT b.itemTypeID, b.fieldID, f.fieldName FROM {bases} b JOIN {fields} f ON f.fieldID = b.baseFieldID"
        ))?;
        for r in q.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })? {
            let (t, f, base) = r?;
            base_of.insert((t, f), base);
        }
    }
    {
        let mut q = db.prepare(&format!(
            "SELECT d.itemID, i.itemTypeID, d.fieldID, f.fieldName, v.value FROM itemData d \
             JOIN items i ON i.itemID = d.itemID JOIN {fields} f ON f.fieldID = d.fieldID \
             JOIN itemDataValues v ON v.valueID = d.valueID"
        ))?;
        for r in q.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, rusqlite::types::Value>(4)?,
            ))
        })? {
            let (id, t, f, name, value) = r?;
            let Some(&i) = at.get(&id) else { continue };
            let value = match value {
                rusqlite::types::Value::Text(s) => s,
                rusqlite::types::Value::Integer(n) => n.to_string(),
                rusqlite::types::Value::Real(n) => n.to_string(),
                _ => continue,
            };
            let base = base_of.get(&(t, f)).cloned().unwrap_or(name);
            items[i].fields.push((base, value));
        }
    }
    {
        let mut q = db.prepare(
            "SELECT ic.itemID, c.lastName, c.firstName, c.fieldMode, ct.creatorType FROM itemCreators ic \
             JOIN creators c ON c.creatorID = ic.creatorID JOIN creatorTypes ct ON ct.creatorTypeID = ic.creatorTypeID \
             ORDER BY ic.itemID, ic.orderIndex",
        )?;
        for r in q.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, String>(4)?,
            ))
        })? {
            let (id, last, first, mode, ct) = r?;
            let Some(&i) = at.get(&id) else { continue };
            // fieldMode 1: the whole name in one field (an organisation).
            let first = if mode == Some(1) {
                None
            } else {
                first.filter(|f| !f.is_empty())
            };
            items[i].creators.push((last, first, ct));
        }
    }
    // Group libraries' IDs, for their zotero:// links.
    let mut groups: HashMap<i64, i64> = HashMap::new();
    if let Ok(mut q) = db.prepare("SELECT libraryID, groupID FROM groups") {
        for (l, g) in q
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?
            .flatten()
        {
            groups.insert(l, g);
        }
    }
    // Better BibTeX's keys, by library and item key.
    let mut bbt_keys: HashMap<(i64, String), String> = HashMap::new();
    if let Some(p) = bbt
        && let Ok(b) = rusqlite::Connection::open(p)
        && let Ok(mut q) = b.prepare("SELECT libraryID, itemKey, citationKey FROM citationkey")
    {
        for (l, k, c) in q
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .flatten()
        {
            bbt_keys.insert((l, k), c);
        }
    }
    let mut warnings = Vec::new();
    let mut taken: HashSet<String> = HashSet::new();
    let mut key_library: HashMap<String, i64> = HashMap::new();
    let mut out: Vec<(Option<String>, Value, &ZItem)> = Vec::new();
    for it in &items {
        let mut m = Map::new();
        m.insert("type".into(), json!(csl_type(&it.kind)));
        let mut native_key = None;
        for (f, v) in &it.fields {
            if f == "citationKey" {
                native_key = Some(v.trim().to_string()).filter(|k| !k.is_empty());
                continue;
            }
            let Some(var) = csl_field(f) else { continue };
            if m.contains_key(var) {
                continue;
            }
            let value = match var {
                "issued" | "accessed" => csl_date(v),
                _ => json!(v),
            };
            m.insert(var.into(), value);
        }
        let mut names: HashMap<&'static str, Vec<Value>> = HashMap::new();
        for (last, first, ct) in &it.creators {
            let n = match first {
                Some(f) => json!({ "family": last, "given": f }),
                None => json!({ "literal": last }),
            };
            names.entry(csl_creator(ct)).or_default().push(n);
        }
        for (k, v) in names {
            m.insert(k.into(), Value::Array(v));
        }
        let zotero = match groups.get(&it.library) {
            Some(g) => format!("zotero://select/groups/{g}/items/{}", it.key),
            None => format!("zotero://select/library/items/{}", it.key),
        };
        m.insert("ox-zotero".into(), json!(zotero));
        let key = bbt_keys
            .get(&(it.library, it.key.clone()))
            .cloned()
            .or(native_key);
        if let Some(k) = &key {
            if !taken.insert(k.clone()) {
                // The same work in a group library as well: the first (own library) is kept.
                if key_library.get(k) == Some(&it.library) {
                    warnings.push(format!(
                        "the key {k} belongs to two items; the first is used"
                    ));
                }
                continue;
            }
            key_library.insert(k.clone(), it.library);
        }
        out.push((key, Value::Object(m), it));
    }
    // Items with no key get one, as Better BibTeX would make it.
    let mut values = Vec::new();
    for (key, mut v, _) in out {
        let generated = key.is_none();
        let key = match key {
            Some(k) => k,
            None => {
                let base = make_key(&v);
                let mut k = base.clone();
                let mut n = 0u8;
                while taken.contains(&k) {
                    k = format!("{base}{}", (b'a' + n) as char);
                    n = n.saturating_add(1);
                }
                taken.insert(k.clone());
                k
            }
        };
        let o = v.as_object_mut().unwrap();
        o.insert("id".into(), json!(key));
        if generated {
            o.insert("ox-generated".into(), json!(true));
        }
        values.push(v);
    }
    Ok((values, warnings))
}

const SKIP_WORDS: &[&str] = &[
    "a", "about", "above", "across", "after", "against", "along", "among", "an", "and", "around",
    "as", "at", "before", "behind", "below", "beneath", "beside", "between", "beyond", "but", "by",
    "de", "der", "die", "down", "during", "el", "for", "from", "in", "inside", "into", "is", "la",
    "le", "les", "like", "near", "nor", "of", "off", "on", "onto", "or", "over", "per", "since",
    "so", "than", "the", "through", "to", "toward", "towards", "under", "until", "up", "upon",
    "versus", "via", "von", "with", "within", "without", "yet",
];

/// Latin letters without their accents, for keys.
fn fold(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let f = match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
            'À'..='Å' | 'Ā' | 'Ă' | 'Ą' => "A",
            'æ' => "ae",
            'Æ' => "AE",
            'ç' | 'ć' | 'č' => "c",
            'Ç' | 'Ć' | 'Č' => "C",
            'è'..='ë' | 'ē' | 'ę' | 'ě' => "e",
            'È'..='Ë' | 'Ē' | 'Ę' | 'Ě' => "E",
            'ì'..='ï' | 'ī' => "i",
            'Ì'..='Ï' | 'Ī' => "I",
            'ñ' | 'ń' | 'ň' => "n",
            'Ñ' | 'Ń' | 'Ň' => "N",
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => "o",
            'Ò'..='Ö' | 'Ø' | 'Ō' | 'Ő' => "O",
            'ù'..='ü' | 'ū' | 'ů' | 'ű' => "u",
            'Ù'..='Ü' | 'Ū' | 'Ů' | 'Ű' => "U",
            'ý' | 'ÿ' => "y",
            'Ý' => "Y",
            'ł' => "l",
            'Ł' => "L",
            'ś' | 'š' => "s",
            'Ś' | 'Š' => "S",
            'ź' | 'ż' | 'ž' => "z",
            'Ź' | 'Ż' | 'Ž' => "Z",
            'ß' => "ss",
            _ => {
                if c.is_ascii_alphanumeric() {
                    out.push(c);
                }
                continue;
            }
        };
        out.push_str(f);
    }
    out
}

/// Better BibTeX's default key: the first author's family name, three title words, the year
/// (`smithDeepLearningProteins2020`).
fn make_key(v: &Value) -> String {
    let auth = ["author", "editor"]
        .iter()
        .find_map(|k| v.get(*k)?.get(0).cloned())
        .and_then(|n| s_of(&n, "family").or_else(|| s_of(&n, "literal")))
        .map(|f| fold(f.split_whitespace().next().unwrap_or("")).to_lowercase())
        .unwrap_or_default();
    let title = s_of(v, "title").unwrap_or_default();
    let words: String = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !SKIP_WORDS.contains(&w.to_lowercase().as_str()))
        .take(3)
        .map(|w| {
            let w = fold(w);
            let mut cs = w.chars();
            match cs.next() {
                Some(f) => f.to_uppercase().collect::<String>() + cs.as_str(),
                None => String::new(),
            }
        })
        .collect();
    let year = v
        .get("issued")
        .and_then(|d| d.get("date-parts"))
        .and_then(|p| p.get(0)?.get(0)?.as_i64())
        .map(|y| y.to_string())
        .unwrap_or_default();
    let k = format!("{auth}{words}{year}");
    if k.is_empty() { "untitled".into() } else { k }
}

// ---------------------------------------------------------------------------------------------
// Styles and rendering

/// A CSL style with the locales it needs.
pub struct CiteStyle {
    pub name: String,
    style: IndependentStyle,
    locales: Vec<Locale>,
    locale: Option<hayagriva::citationberg::LocaleCode>,
}

impl CiteStyle {
    /// A style by name (`apa`, `ieee`, …) or from a `.csl` file.
    pub fn load(root: &Path, spec: &str, locale: &str) -> Result<CiteStyle, String> {
        let spec = spec.trim();
        let spec = if spec.is_empty() { "apa" } else { spec };
        let style = if spec.to_ascii_lowercase().ends_with(".csl") {
            let p = expand(root, spec);
            let xml = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            match Style::from_xml(&xml).map_err(|e| format!("{}: {e}", p.display()))? {
                Style::Independent(s) => s,
                Style::Dependent(d) => {
                    // A dependent style names its parent; use it if Ox has it.
                    let parent = d
                        .parent_link
                        .href
                        .rsplit('/')
                        .next()
                        .unwrap_or("")
                        .to_string();
                    match hayagriva::archive::ArchivedStyle::by_name(&parent).map(|a| a.get()) {
                        Some(Style::Independent(s)) => s,
                        _ => {
                            return Err(format!(
                                "{} depends on the style {parent}, which Ox does not have",
                                p.display()
                            ));
                        }
                    }
                }
            }
        } else {
            match hayagriva::archive::ArchivedStyle::by_name(spec).map(|a| a.get()) {
                Some(Style::Independent(s)) => s,
                _ => return Err(format!("no citation style named {spec}")),
            }
        };
        let locale = locale.trim();
        Ok(CiteStyle {
            name: spec.to_string(),
            style,
            locales: hayagriva::archive::locales(),
            locale: (!locale.is_empty())
                .then(|| hayagriva::citationberg::LocaleCode(locale.to_string())),
        })
    }
}

/// A citation as text and as HTML.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Rendered {
    pub text: String,
    pub html: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct RenderOut {
    /// One per group asked for, in order; None when a key is not in the library.
    pub citations: Vec<Option<Rendered>>,
    /// The bibliography of what was cited: (key, HTML).
    pub bibliography: Vec<(String, String)>,
}

fn locator_kind(k: &str) -> Locator {
    match k {
        "book" => Locator::Book,
        "chapter" => Locator::Chapter,
        "column" => Locator::Column,
        "figure" => Locator::Figure,
        "folio" => Locator::Folio,
        "issue" => Locator::Issue,
        "line" => Locator::Line,
        "note" => Locator::Note,
        "opus" => Locator::Opus,
        "paragraph" => Locator::Paragraph,
        "part" => Locator::Part,
        "section" => Locator::Section,
        "sub-verbo" => Locator::SubVerbo,
        "verse" => Locator::Verse,
        "volume" => Locator::Volume,
        _ => Locator::Page,
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Rendered output as HTML, with all text escaped and only web links kept.
fn html(children: &ElemChildren) -> String {
    use hayagriva::citationberg::{
        FontStyle, FontVariant, FontWeight, TextDecoration, VerticalAlign,
    };
    fn text(out: &mut String, t: &hayagriva::Formatted) {
        let f = t.formatting;
        let mut close = Vec::new();
        let mut open = |o: &str, c: &'static str| {
            out.push_str(o);
            close.push(c);
        };
        if f.font_style == FontStyle::Italic {
            open("<i>", "</i>");
        }
        if f.font_weight == FontWeight::Bold {
            open("<b>", "</b>");
        }
        if f.font_variant == FontVariant::SmallCaps {
            open("<span style=\"font-variant: small-caps\">", "</span>");
        }
        if f.text_decoration == TextDecoration::Underline {
            open("<u>", "</u>");
        }
        match f.vertical_align {
            VerticalAlign::Sup => open("<sup>", "</sup>"),
            VerticalAlign::Sub => open("<sub>", "</sub>"),
            _ => {}
        }
        out.push_str(&esc(&t.text));
        for c in close.into_iter().rev() {
            out.push_str(c);
        }
    }
    fn walk(out: &mut String, cs: &ElemChildren) {
        for c in &cs.0 {
            match c {
                ElemChild::Text(t) => text(out, t),
                ElemChild::Elem(e) => walk(out, &e.children),
                ElemChild::Markup(m) => out.push_str(&esc(m)),
                ElemChild::Link { text: t, url } => {
                    if url.starts_with("https://") || url.starts_with("http://") {
                        out.push_str(&format!("<a href=\"{}\">", esc(url)));
                        text(out, t);
                        out.push_str("</a>");
                    } else {
                        text(out, t);
                    }
                }
                ElemChild::Transparent { .. } => {}
            }
        }
    }
    let mut out = String::new();
    walk(&mut out, children);
    tidy(out)
}

fn plain(children: &ElemChildren) -> String {
    let mut s = String::new();
    let _ = children.write_buf(&mut s, hayagriva::BufWriteFormat::Plain);
    tidy(s)
}

/// hayagriva 0.10 keeps the comma meant for a month the date does not have: "(2023,)".
fn tidy(s: String) -> String {
    static YEAR_COMMA: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\b(\d{4}[a-z]?),\)").unwrap());
    if s.contains(",)") {
        YEAR_COMMA.replace_all(&s, "$1)").into_owned()
    } else {
        s
    }
}

/// How each group was asked for: as one citation, or (with prefixes, suffixes or suppressed
/// authors, which hayagriva does not place) one citation per item, put together here.
enum Plan<'a> {
    Unknown,
    One,
    Split(&'a [cite::Item]),
}

macro_rules! render_impl {
    ($name:ident, $t:ty) => {
        fn $name(
            entries: &[$t],
            by_key: &HashMap<String, usize>,
            style: &CiteStyle,
            groups: &[Vec<cite::Item>],
        ) -> RenderOut {
            let mut driver = BibliographyDriver::<$t>::new();
            let mut plans = Vec::new();
            for g in groups {
                let idx: Option<Vec<usize>> =
                    g.iter().map(|it| by_key.get(&it.key).copied()).collect();
                let Some(idx) = idx.filter(|i| !i.is_empty()) else {
                    plans.push(Plan::Unknown);
                    continue;
                };
                fn item<'a>(
                    entries: &'a [$t],
                    it: &'a cite::Item,
                    i: usize,
                ) -> CitationItem<'a, $t> {
                    let loc = it.locator.as_ref().map(|(k, v)| {
                        SpecificLocator(locator_kind(k), LocatorPayload::Str(v.as_str()))
                    });
                    let ci = CitationItem::with_locator(&entries[i], loc);
                    if it.suppress_author {
                        ci.kind(CitePurpose::Year)
                    } else {
                        ci
                    }
                }
                let simple = g
                    .iter()
                    .all(|it| it.prefix.is_empty() && it.suffix.is_empty() && !it.suppress_author);
                if simple {
                    let items = g
                        .iter()
                        .zip(&idx)
                        .map(|(it, &i)| item(entries, it, i))
                        .collect();
                    driver.citation(CitationRequest::new(
                        items,
                        &style.style,
                        style.locale.clone(),
                        &style.locales,
                        None,
                    ));
                    plans.push(Plan::One);
                } else {
                    for (it, &i) in g.iter().zip(&idx) {
                        driver.citation(CitationRequest::new(
                            vec![item(entries, it, i)],
                            &style.style,
                            style.locale.clone(),
                            &style.locales,
                            None,
                        ));
                    }
                    plans.push(Plan::Split(g));
                }
            }
            let done = driver.finish(BibliographyRequest::new(
                &style.style,
                style.locale.clone(),
                &style.locales,
            ));
            let layout = &style.style.citation.layout;
            let (pre, suf) = (
                layout.prefix.as_deref().unwrap_or(""),
                layout.suffix.as_deref().unwrap_or(""),
            );
            let delim = layout.delimiter.as_deref().unwrap_or("; ");
            let mut rendered = done.citations.into_iter();
            let mut out = RenderOut::default();
            for plan in plans {
                out.citations.push(match plan {
                    Plan::Unknown => None,
                    Plan::One => rendered.next().map(|c| Rendered {
                        text: plain(&c.citation),
                        html: html(&c.citation),
                    }),
                    Plan::Split(items) => {
                        let mut text = Vec::new();
                        let mut htm = Vec::new();
                        for it in items {
                            let Some(c) = rendered.next() else { break };
                            let (mut t, mut h) = (plain(&c.citation), html(&c.citation));
                            if !it.suppress_author {
                                for s in [&mut t, &mut h] {
                                    if let Some(x) =
                                        s.strip_prefix(pre).and_then(|x| x.strip_suffix(suf))
                                    {
                                        *s = x.to_string();
                                    }
                                }
                            }
                            let space = |s: &str| {
                                if s.starts_with(|c: char| c.is_alphanumeric()) {
                                    " "
                                } else {
                                    ""
                                }
                            };
                            let p = if it.prefix.is_empty() {
                                String::new()
                            } else {
                                format!("{} ", it.prefix)
                            };
                            text.push(format!("{p}{t}{}{}", space(&it.suffix), it.suffix));
                            htm.push(format!(
                                "{}{h}{}{}",
                                esc(&p),
                                space(&it.suffix),
                                esc(&it.suffix)
                            ));
                        }
                        Some(Rendered {
                            text: format!("{pre}{}{suf}", text.join(delim)),
                            html: format!("{}{}{}", esc(pre), htm.join(&esc(delim)), esc(suf)),
                        })
                    }
                });
            }
            if let Some(b) = done.bibliography {
                out.bibliography = b
                    .items
                    .iter()
                    .map(|i| (i.key.clone(), html(&i.content)))
                    .collect();
            }
            out
        }
    };
}

render_impl!(render_csl, CslItem);
render_impl!(render_bib, hayagriva::Entry);

impl Library {
    /// Citations (each a group of items), rendered in a style in the order given, as in a
    /// document, with the bibliography of everything cited.
    pub fn render(&self, style: &CiteStyle, groups: &[Vec<cite::Item>]) -> RenderOut {
        match &self.items {
            Items::Csl(items) => render_csl(items, &self.by_key, style, groups),
            Items::Bib(entries) => render_bib(entries, &self.by_key, style, groups),
        }
    }

    /// One reference's bibliography entry, as HTML.
    pub fn entry_html(&self, style: &CiteStyle, key: &str) -> Option<String> {
        let item = cite::Item {
            key: key.to_string(),
            prefix: String::new(),
            locator: None,
            suffix: String::new(),
            suppress_author: false,
            key_start: 0,
            key_end: 0,
        };
        self.render(style, &[vec![item]])
            .bibliography
            .into_iter()
            .next()
            .map(|(_, h)| h)
    }
}

/// HTML from [`Library::entry_html`] as plain text.
pub fn html_to_text(h: &str) -> String {
    let mut out = String::with_capacity(h.len());
    let mut in_tag = false;
    for c in h.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

/// "Smith et al. 2020 · Deep learning for proteins", for lists.
pub fn short_detail(r: &Reference) -> String {
    let who = match r.authors.len() {
        0 => String::new(),
        n => {
            let first = r.authors[0].split(", ").next().unwrap_or("");
            match n {
                1 => first.to_string(),
                2 => format!(
                    "{first} & {}",
                    r.authors[1].split(", ").next().unwrap_or("")
                ),
                _ => format!("{first} et al."),
            }
        }
    };
    let head = [who, r.year.clone().unwrap_or_default()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    match (head.is_empty(), r.title.is_empty()) {
        (false, false) => format!("{head} · {}", r.title),
        (true, _) => r.title.clone(),
        (false, true) => head,
    }
}

/// A literature note template for when neither Ox's settings nor the Citations plugin name one.
pub const DEFAULT_NOTE_TEMPLATE: &str = "---\ntitle: \"{{title}}\"\nauthors: {{authorString}}\nyear: {{year}}\ndoi: {{DOI}}\nzotero: {{zoteroSelectURI}}\n---\n\n# {{title}}\n\n{{abstract}}\n";

/// A literature note template with the reference's variables filled in (`{{title}}` is the
/// work's title here); Ox's own placeholders (`{{date}}`, …) are left for the template engine.
/// A value between double quotes (`title: "{{title}}"`) has its quotes escaped for YAML.
pub fn fill_note_template(template: &str, r: &Reference) -> String {
    let vars = note_variables(r);
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(p) = rest.find("{{") {
        let Some(end) = rest[p..].find("}}") else {
            break;
        };
        let name = rest[p + 2..p + end].trim();
        match vars.iter().find(|(k, _)| *k == name) {
            Some((_, v)) => {
                out.push_str(&rest[..p]);
                let quoted = rest[..p].ends_with('"') && rest[p + end + 2..].starts_with('"');
                if quoted {
                    out.push_str(&v.replace('\\', "\\\\").replace('"', "\\\""));
                } else {
                    out.push_str(v);
                }
            }
            None => out.push_str(&rest[..p + end + 2]),
        }
        rest = &rest[p + end + 2..];
    }
    out.push_str(rest);
    out
}

/// The variables a literature note template gets, named as the Citations plugin names them.
pub fn note_variables(r: &Reference) -> Vec<(&'static str, String)> {
    let o = |v: &Option<String>| v.clone().unwrap_or_default();
    vec![
        ("citekey", r.key.clone()),
        ("title", r.title.clone()),
        (
            "titleShort",
            r.title.split(':').next().unwrap_or("").trim().to_string(),
        ),
        ("authorString", r.author_string.clone()),
        ("year", o(&r.year)),
        ("containerTitle", o(&r.container)),
        ("volume", o(&r.volume)),
        ("issue", o(&r.issue)),
        ("page", o(&r.page)),
        ("publisher", o(&r.publisher)),
        ("publisherPlace", o(&r.place)),
        ("DOI", o(&r.doi)),
        ("URL", o(&r.url)),
        ("abstract", o(&r.abstract_)),
        ("type", r.kind.clone()),
        ("zoteroSelectURI", o(&r.zotero)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csl_lib() -> Library {
        let items = json!([
            { "id": "smith2020", "type": "article-journal", "title": "Deep learning for proteins",
              "author": [{ "family": "Smith", "given": "Ann" }, { "family": "Jones", "given": "Bo" }],
              "issued": { "date-parts": [[2020, 5]] }, "container-title": "Nature", "volume": "580",
              "page": "100-105", "DOI": "10.1000/xyz", "abstract": "We <b>learn</b>." },
            { "id": "doe2021", "type": "book", "title": "A book & more",
              "author": [{ "family": "Doe", "given": "Cy" }], "issued": { "date-parts": [[2021]] },
              "publisher": "MIT Press" },
            { "id": "web2023", "type": "webpage", "title": "A page", "author": [{ "family": "Rig", "given": "S" }],
              "issued": { "date-parts": [[2023]] }, "container-title": "LBC", "URL": "https://example.com/a" },
        ]);
        from_csl(
            "test".into(),
            items.as_array().unwrap().clone(),
            vec![],
            vec![],
        )
    }

    fn items(text: &str) -> Vec<Vec<cite::Item>> {
        cite::scan(text).into_iter().map(|g| g.items).collect()
    }

    #[test]
    fn apa_citations_and_bibliography() {
        let lib = csl_lib();
        let style = CiteStyle::load(Path::new("/"), "apa", "en-US").unwrap();
        let out = lib.render(
            &style,
            &items("[@smith2020] [@smith2020, p. 12; @doe2021] [see @doe2021, chap. 3, emphasis added] [-@smith2020] [@nobody]"),
        );
        let text: Vec<Option<String>> = out
            .citations
            .iter()
            .map(|c| c.as_ref().map(|c| c.text.clone()))
            .collect();
        assert_eq!(
            text,
            [
                Some("(Smith & Jones, 2020)".into()),
                // APA puts the works of one citation in alphabetical order.
                Some("(Doe, 2021; Smith & Jones, 2020, p. 12)".into()),
                Some("(see Doe, 2021, Chapter 3, emphasis added)".into()),
                Some("(2020)".into()),
                None,
            ]
        );
        // The HTML is escaped: "&" in the in-text form, the title's "&" in the bibliography.
        assert_eq!(
            out.citations[0].as_ref().unwrap().html,
            "(Smith &amp; Jones, 2020)"
        );
        assert_eq!(out.bibliography.len(), 2);
        let doe = &out
            .bibliography
            .iter()
            .find(|(k, _)| k == "doe2021")
            .unwrap()
            .1;
        assert!(doe.contains("<i>A book &amp; more</i>"), "{doe}");
        // A web page with only a year: "(2023)", not "(2023,)".
        let web = lib.entry_html(&style, "web2023").unwrap();
        assert!(
            web.starts_with("Rig, S. (2023). <i>A page</i>. LBC."),
            "{web}"
        );
        let smith = lib.entry_html(&style, "smith2020").unwrap();
        assert!(
            smith.starts_with("Smith, A., &amp; Jones, B. (2020)."),
            "{smith}"
        );
    }

    #[test]
    fn numeric_styles_number_in_order() {
        let lib = csl_lib();
        let style = CiteStyle::load(Path::new("/"), "ieee", "").unwrap();
        let out = lib.render(&style, &items("[@doe2021] [@smith2020; @doe2021]"));
        let text: Vec<String> = out
            .citations
            .iter()
            .map(|c| c.as_ref().unwrap().text.clone())
            .collect();
        assert_eq!(text, ["[1]", "[1], [2]"]);
        assert!(CiteStyle::load(Path::new("/"), "no-such-style", "").is_err());
    }

    #[test]
    fn references_search_and_note_variables() {
        let lib = csl_lib();
        let r = lib.get("smith2020").unwrap();
        assert_eq!(r.authors, ["Smith, Ann", "Jones, Bo"]);
        assert_eq!(r.author_string, "Ann Smith, Bo Jones");
        assert_eq!(
            (r.year.as_deref(), r.date.as_deref()),
            (Some("2020"), Some("2020-05"))
        );
        assert_eq!(lib.search("jones prot", 5)[0].key, "smith2020");
        assert_eq!(lib.search("@doe", 5)[0].key, "doe2021");
        assert_eq!(lib.search("", 5).len(), 3);
        let vars = note_variables(r);
        assert!(vars.contains(&("authorString", "Ann Smith, Bo Jones".into())));
        assert!(vars.contains(&("DOI", "10.1000/xyz".into())));
    }

    #[test]
    fn bibtex_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("lib.bib");
        std::fs::write(
            &p,
            "@article{smith2020,\n  author = {Smith, Ann and Jones, Bo},\n  title = {Deep Learning for {Proteins}},\n  journaltitle = {Nature},\n  date = {2020-05},\n  volume = {580},\n  doi = {10.1000/xyz},\n}\n",
        )
        .unwrap();
        let lib = Library::load(&Source::File(p.clone())).unwrap();
        let r = lib.get("smith2020").unwrap();
        assert_eq!(r.title, "Deep Learning for Proteins");
        assert_eq!(r.container.as_deref(), Some("Nature"));
        assert_eq!(r.year.as_deref(), Some("2020"));
        let style = CiteStyle::load(dir.path(), "apa", "").unwrap();
        let out = lib.render(&style, &items("[@smith2020, p. 3]"));
        assert_eq!(
            out.citations[0].as_ref().unwrap().text,
            "(Smith & Jones, 2020, p. 3)"
        );
        assert!(!lib.changed());
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&p, "@book{x, title = {X}, date = {2001}}\n").unwrap();
        assert!(lib.changed());
        let json = lib.csl_json(&["smith2020".into()]);
        assert_eq!(json[0]["DOI"], "10.1000/xyz");
    }

    /// A small database with Zotero's tables.
    pub(crate) fn fake_zotero(dir: &Path) {
        let db = rusqlite::Connection::open(dir.join("zotero.sqlite")).unwrap();
        db.execute_batch(
            "CREATE TABLE itemTypes (itemTypeID INTEGER PRIMARY KEY, typeName TEXT);
             CREATE TABLE fields (fieldID INTEGER PRIMARY KEY, fieldName TEXT);
             CREATE TABLE baseFieldMappings (itemTypeID INT, baseFieldID INT, fieldID INT);
             CREATE TABLE items (itemID INTEGER PRIMARY KEY, itemTypeID INT, libraryID INT, key TEXT);
             CREATE TABLE deletedItems (itemID INT);
             CREATE TABLE itemDataValues (valueID INTEGER PRIMARY KEY, value);
             CREATE TABLE itemData (itemID INT, fieldID INT, valueID INT);
             CREATE TABLE creators (creatorID INTEGER PRIMARY KEY, firstName TEXT, lastName TEXT, fieldMode INT);
             CREATE TABLE creatorTypes (creatorTypeID INTEGER PRIMARY KEY, creatorType TEXT);
             CREATE TABLE itemCreators (itemID INT, creatorID INT, creatorTypeID INT, orderIndex INT);
             CREATE TABLE groups (groupID INT, libraryID INT);
             CREATE TABLE libraries (libraryID INTEGER PRIMARY KEY, type TEXT);
             INSERT INTO libraries VALUES (1, 'user'), (2, 'group');
             PRAGMA journal_mode=WAL;
             INSERT INTO itemTypes VALUES (1, 'journalArticle'), (2, 'conferencePaper'), (3, 'attachment'), (4, 'preprint');
             INSERT INTO fields VALUES (1, 'title'), (2, 'date'), (3, 'publicationTitle'), (4, 'proceedingsTitle'),
               (5, 'DOI'), (6, 'citationKey'), (7, 'abstractNote'), (8, 'repository'), (9, 'publisher');
             INSERT INTO baseFieldMappings VALUES (2, 3, 4), (4, 9, 8);
             INSERT INTO items VALUES (1, 1, 1, 'AAAA1111'), (2, 2, 1, 'BBBB2222'), (3, 3, 1, 'CCCC3333'),
               (4, 1, 1, 'DDDD4444'), (5, 4, 2, 'EEEE5555'), (6, 1, 1, 'FFFF6666');
             INSERT INTO deletedItems VALUES (6);
             INSERT INTO itemDataValues VALUES (1, 'Accurate structure prediction of biomolecular interactions'),
               (2, '2024-05-08 2024-05-08'), (3, 'Nature'), (4, '10.1038/s41586'), (5, 'A paper at a conference'),
               (6, '2019-00-00 2019'), (7, 'Proc. of Things'), (8, 'zhang2019conf'), (9, 'An über preprint'),
               (10, '2023-11-00 November 2023'), (11, 'arXiv'), (12, 'Gone'), (13, 'Abstract here.');
             INSERT INTO itemData VALUES (1, 1, 1), (1, 2, 2), (1, 3, 3), (1, 5, 4), (1, 7, 13),
               (2, 1, 5), (2, 2, 6), (2, 4, 7), (2, 6, 8),
               (4, 1, 1), (4, 2, 2), (5, 1, 9), (5, 2, 10), (5, 8, 11), (6, 1, 12);
             INSERT INTO creators VALUES (1, 'Josh', 'Abramson', 0), (2, 'Jonas', 'Adler', 0), (3, '', 'DeepMind', 1),
               (4, 'Wei', 'Zhang', 0), (5, 'José', 'Müller', 0);
             INSERT INTO creatorTypes VALUES (1, 'author'), (2, 'editor');
             INSERT INTO itemCreators VALUES (1, 1, 1, 0), (1, 2, 1, 1), (1, 3, 1, 2), (2, 4, 1, 0),
               (4, 1, 1, 0), (5, 5, 1, 0);
             INSERT INTO groups VALUES (777, 2);",
        )
        .unwrap();
        let b = rusqlite::Connection::open(dir.join("better-bibtex.sqlite")).unwrap();
        b.execute_batch(
            "CREATE TABLE citationkey (itemID, itemKey, libraryID, citationKey, pinned);
             INSERT INTO citationkey VALUES (1, 'AAAA1111', 1, 'abramsonAccurateStructurePrediction2024', 0);",
        )
        .unwrap();
    }

    #[test]
    fn zotero_databases() {
        let dir = tempfile::tempdir().unwrap();
        fake_zotero(dir.path());
        let lib = Library::load(&Source::Zotero(dir.path().to_path_buf())).unwrap();
        let keys: Vec<&str> = lib.refs.iter().map(|r| r.key.as_str()).collect();
        // Better BibTeX's key; Zotero's own Citation Key; two made as Better BibTeX would (the
        // second gets a letter); no attachments, nothing from the trash.
        assert_eq!(
            keys,
            [
                "abramsonAccurateStructurePrediction2024",
                "abramsonAccurateStructurePrediction2024a",
                "mullerUberPreprint2023",
                "zhang2019conf",
            ]
        );
        let a = lib.get("abramsonAccurateStructurePrediction2024").unwrap();
        assert_eq!(a.authors, ["Abramson, Josh", "Adler, Jonas", "DeepMind"]);
        assert_eq!(a.kind, "article-journal");
        assert_eq!(a.container.as_deref(), Some("Nature"));
        assert_eq!(a.date.as_deref(), Some("2024-05-08"));
        assert_eq!(
            a.zotero.as_deref(),
            Some("zotero://select/library/items/AAAA1111")
        );
        assert!(!a.generated_key);
        let z = lib.get("zhang2019conf").unwrap();
        assert_eq!(
            (z.kind.as_str(), z.container.as_deref(), z.year.as_deref()),
            ("paper-conference", Some("Proc. of Things"), Some("2019"))
        );
        let m = lib.get("mullerUberPreprint2023").unwrap();
        assert!(m.generated_key);
        assert_eq!(m.publisher.as_deref(), Some("arXiv"));
        assert_eq!(
            m.zotero.as_deref(),
            Some("zotero://select/groups/777/items/EEEE5555")
        );
        let style = CiteStyle::load(dir.path(), "apa", "").unwrap();
        let out = lib.render(&style, &items("[@abramsonAccurateStructurePrediction2024]"));
        assert_eq!(
            out.citations[0].as_ref().unwrap().text,
            "(Abramson et al., 2024)"
        );
        // Zotero's own file is only copied: it is the same afterwards, and no lock was taken.
        assert!(!lib.changed());
    }

    #[test]
    fn copies_of_zotero_left_behind_are_swept() {
        let tmp = tempfile::tempdir().unwrap();
        let left = tmp.path().join(format!("{COPY_PREFIX}abc123"));
        std::fs::create_dir(&left).unwrap();
        std::fs::write(left.join("zotero.sqlite"), "copy").unwrap();
        let other = tmp.path().join("someone-elses");
        std::fs::create_dir(&other).unwrap();
        // A copy being read now is left alone.
        sweep_copies(tmp.path(), std::time::Duration::from_secs(600));
        assert!(left.is_dir());
        // One older than a read takes goes, and nothing else does.
        sweep_copies(tmp.path(), std::time::Duration::ZERO);
        assert!(!left.exists());
        assert!(other.is_dir());
    }
}
