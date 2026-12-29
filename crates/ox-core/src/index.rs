//! In-memory index of the vault: every file, parsed note metadata, and name lookup for link
//! resolution. It is always rebuildable from the files.

use crate::parse::{self, ParsedNote};
use nucleo_matcher::Utf32String;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Markdown,
    Html,
    /// A Jupyter notebook, indexed through its text view (notebook.rs).
    Notebook,
    Image,
    Pdf,
    Other,
}

/// The extensions of Markdown notes: `.3dmd` is Markdown with depth tags (depth.rs), and `.qmd`
/// is Quarto's Markdown. The UI keeps the same list (`ui/src/notekind.ts`).
pub const MARKDOWN_EXTS: [&str; 4] = ["md", "markdown", "3dmd", "qmd"];

/// What a bare `[[name]]` may also name when there is no `name.md`, in this order. Links to these
/// files are written with their extension (`[[Report.qmd]]`), and the bare name finds them too.
pub const BARE_LINK_EXTS: [&str; 4] = ["3dmd", "qmd", "html", "ipynb"];

/// Whether a path is a Markdown note, by its extension.
pub fn is_markdown_path(path: &str) -> bool {
    FileKind::from_path(path) == FileKind::Markdown
}

/// `name` without a Markdown extension (`Talk.qmd` → `Talk`); other names are kept whole.
pub fn strip_markdown_ext(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty()
                && !stem.ends_with('/')
                && MARKDOWN_EXTS.iter().any(|e| ext.eq_ignore_ascii_case(e)) =>
        {
            stem
        }
        _ => name,
    }
}

/// A note's file name without its Markdown extension: `Talks/Report.qmd` → `Report`.
pub fn note_stem(path: &str) -> &str {
    strip_markdown_ext(path.rsplit('/').next().unwrap_or(path))
}

impl FileKind {
    pub fn from_path(path: &str) -> Self {
        let ext = path
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            e if MARKDOWN_EXTS.contains(&e) => FileKind::Markdown,
            "html" | "htm" => FileKind::Html,
            "ipynb" => FileKind::Notebook,
            "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "bmp" | "avif" | "ico" => {
                FileKind::Image
            }
            "pdf" => FileKind::Pdf,
            _ => FileKind::Other,
        }
    }

    pub fn is_note(self) -> bool {
        matches!(
            self,
            FileKind::Markdown | FileKind::Html | FileKind::Notebook
        )
    }
}

pub struct FileEntry {
    pub path: String,
    pub kind: FileKind,
    pub size: u64,
    pub mtime_ms: i64,
    /// Content hash (notes only).
    pub hash: Option<String>,
    pub note: Option<Arc<ParsedNote>>,
    pub(crate) name_u32: Utf32String,
    pub(crate) path_u32: Utf32String,
    pub(crate) alias_u32: Vec<Utf32String>,
    pub(crate) heading_u32: Vec<Utf32String>,
}

impl FileEntry {
    pub fn new(
        path: String,
        size: u64,
        mtime_ms: i64,
        hash: Option<String>,
        note: Option<ParsedNote>,
    ) -> Self {
        Self::with_note(path, size, mtime_ms, hash, note.map(Arc::new))
    }

    pub fn with_note(
        path: String,
        size: u64,
        mtime_ms: i64,
        hash: Option<String>,
        note: Option<Arc<ParsedNote>>,
    ) -> Self {
        let kind = FileKind::from_path(&path);
        let name = link_name(&path).to_string();
        let path_no_ext = path.strip_suffix(".md").unwrap_or(&path);
        let alias_u32 = note
            .as_ref()
            .map(|n| {
                n.aliases
                    .iter()
                    .map(|a| Utf32String::from(a.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        let heading_u32 = note
            .as_ref()
            .map(|n| {
                n.headings
                    .iter()
                    .map(|h| Utf32String::from(h.text.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        FileEntry {
            name_u32: Utf32String::from(name.as_str()),
            path_u32: Utf32String::from(path_no_ext),
            path,
            kind,
            size,
            mtime_ms,
            hash,
            note,
            alias_u32,
            heading_u32,
        }
    }

    pub fn name(&self) -> &str {
        link_name(&self.path)
    }

    /// A sidecar: a notebook holding a note's outputs.
    pub fn is_sidecar(&self) -> bool {
        self.note.as_ref().is_some_and(|n| n.paired.is_some())
    }

    /// The same entry at another path.
    pub fn moved_to(self, path: String) -> Self {
        Self::with_note(path, self.size, self.mtime_ms, self.hash, self.note)
    }
}

/// The name a wikilink uses for a file: the basename, without `.md` for Markdown notes.
pub fn link_name(path: &str) -> &str {
    let base = path.rsplit('/').next().unwrap_or(path);
    base.strip_suffix(".md").unwrap_or(base)
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

/// Join a relative path onto a folder, resolving `.` and `..`. Returns None if it escapes the root.
pub fn join_normalize(dir: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = if rel.starts_with('/') {
        vec![]
    } else {
        dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    format!("{:016x}", xxhash_rust::xxh3::xxh3_64(bytes))
}

pub fn parse_file(path: &str, text: &str) -> Option<ParsedNote> {
    match FileKind::from_path(path) {
        FileKind::Markdown => Some(parse::parse_markdown(text)),
        FileKind::Html => Some(parse::parse_html(text)),
        // A notebook that cannot be read is still listed, without links or headings. A sidecar
        // (a note's outputs) repeats its note's text, so its links, tags and tasks are the note's
        // and not counted twice.
        FileKind::Notebook => Some(match crate::notebook::Notebook::parse(text) {
            Ok(nb) => match nb.paired_to() {
                Some(note) => ParsedNote {
                    paired: Some(note),
                    ..Default::default()
                },
                None => parse::parse_markdown(&nb.view().text),
            },
            Err(_) => ParsedNote::default(),
        }),
        _ => None,
    }
}

#[derive(Default)]
pub struct Index {
    pub files: BTreeMap<String, FileEntry>,
    pub folders: BTreeSet<String>,
    /// Lowercase link name → paths with that name.
    names: HashMap<String, Vec<String>>,
    /// Lowercase path → path, for case-insensitive exact matches.
    lower_paths: HashMap<String, String>,
    /// Bumped on every change, so derived data (the link graph) knows when to rebuild.
    pub version: u64,
    /// A literature note's name for a citation key (`@{{citekey}}`; empty means that).
    pub cite_name: String,
    /// `[links]`: the frontmatter key holding a note's ID, and the keys whose values are IDs.
    links: crate::config::LinksConfig,
    /// ID → the notes with it (more than one is a duplicate).
    ids: HashMap<String, Vec<String>>,
    /// Tasks from outside the vault, by source name (sources/).
    pub sources: BTreeMap<String, Arc<crate::sources::SourceTasks>>,
    /// Calendars from elsewhere (calendars/).
    pub calendars: Vec<Arc<crate::calendars::Calendar>>,
}

/// A frontmatter value as an ID: a string, or a number (`id: 202612141030`).
fn id_value(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Every string and number in a frontmatter value, in order.
fn scalars<'a>(v: &'a serde_json::Value, out: &mut Vec<&'a serde_json::Value>) {
    match v {
        serde_json::Value::Array(a) => a.iter().for_each(|x| scalars(x, out)),
        serde_json::Value::Object(m) => m.values().for_each(|x| scalars(x, out)),
        serde_json::Value::String(_) | serde_json::Value::Number(_) => out.push(v),
        _ => {}
    }
}

impl Index {
    pub fn insert(&mut self, entry: FileEntry) {
        self.version += 1;
        let path = entry.path.clone();
        if self.files.contains_key(&path) {
            self.remove(&path);
        }
        let mut dir = parent(&path);
        while !dir.is_empty() {
            if !self.folders.insert(dir.to_string()) {
                break;
            }
            dir = parent(dir);
        }
        self.names
            .entry(link_name(&path).to_lowercase())
            .or_default()
            .push(path.clone());
        self.lower_paths.insert(path.to_lowercase(), path.clone());
        if let Some(id) = self.id_in(&entry) {
            self.ids.entry(id).or_default().push(path.clone());
        }
        self.files.insert(path, entry);
    }

    /// The ID a file's frontmatter gives it under `[links] id_key`.
    fn id_in(&self, entry: &FileEntry) -> Option<String> {
        if self.links.id_key.is_empty() {
            return None;
        }
        let fm = entry.note.as_ref()?.frontmatter.as_ref()?;
        id_value(fm.get(&self.links.id_key)?)
    }

    /// The index as it would be after `moves` (old path → new path), for resolving links
    /// before anything moves. Notes are shared, not parsed again.
    pub fn with_moves(&self, moves: &HashMap<String, String>) -> Index {
        let mut idx = Index {
            cite_name: self.cite_name.clone(),
            ..Default::default()
        };
        idx.set_links(&self.links);
        for e in self.files.values() {
            let path = moves
                .get(&e.path)
                .cloned()
                .unwrap_or_else(|| e.path.clone());
            idx.insert(FileEntry::with_note(
                path,
                e.size,
                e.mtime_ms,
                e.hash.clone(),
                e.note.clone(),
            ));
        }
        idx
    }

    /// Apply `[links]`: the ID map is built again when the key changes.
    pub fn set_links(&mut self, links: &crate::config::LinksConfig) {
        if &self.links == links {
            return;
        }
        self.links = links.clone();
        self.version += 1;
        self.ids.clear();
        let found: Vec<(String, String)> = self
            .files
            .values()
            .filter_map(|e| Some((self.id_in(e)?, e.path.clone())))
            .collect();
        for (id, path) in found {
            self.ids.entry(id).or_default().push(path);
        }
    }

    pub fn links_config(&self) -> &crate::config::LinksConfig {
        &self.links
    }

    /// The note with ID `id` (with duplicates, the nearest to `from`, as for names).
    pub fn by_id(&self, id: &str, from: &str) -> Option<String> {
        self.choose(self.ids.get(id.trim())?, from)
    }

    /// Every note with ID `id`.
    pub fn paths_with_id(&self, id: &str) -> &[String] {
        self.ids.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// A note's ID, under `[links] id_key`.
    pub fn id_of(&self, path: &str) -> Option<String> {
        self.id_in(self.files.get(path)?)
    }

    /// The notes a note's frontmatter names by ID under `[links] property_keys`: (key, path),
    /// in the order of the keys. Values that are no note's ID are left out.
    pub fn property_links(&self, note: &ParsedNote, from: &str) -> Vec<(String, String)> {
        let Some(fm) = note.frontmatter.as_ref().filter(|_| !self.ids.is_empty()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for key in &self.links.property_keys {
            let mut vals = Vec::new();
            if let Some(v) = fm.get(key) {
                scalars(v, &mut vals);
            }
            for v in vals {
                if let Some(path) = id_value(v).and_then(|id| self.by_id(&id, from)) {
                    out.push((key.clone(), path));
                }
            }
        }
        out
    }

    pub fn remove(&mut self, path: &str) -> Option<FileEntry> {
        let entry = self.files.remove(path)?;
        self.version += 1;
        let key = link_name(path).to_lowercase();
        if let Some(v) = self.names.get_mut(&key) {
            v.retain(|p| p != path);
            if v.is_empty() {
                self.names.remove(&key);
            }
        }
        self.lower_paths.remove(&path.to_lowercase());
        if let Some(id) = self.id_in(&entry)
            && let Some(v) = self.ids.get_mut(&id)
        {
            v.retain(|p| p != path);
            if v.is_empty() {
                self.ids.remove(&id);
            }
        }
        Some(entry)
    }

    pub fn add_folder(&mut self, path: &str) {
        let mut dir = path;
        while !dir.is_empty() {
            if !self.folders.insert(dir.to_string()) {
                break;
            }
            dir = parent(dir);
        }
    }

    /// Remove a folder and everything indexed under it.
    pub fn remove_folder(&mut self, path: &str) -> Vec<String> {
        let prefix = format!("{path}/");
        let files: Vec<String> = self
            .files
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .map(|(k, _)| k.clone())
            .collect();
        for f in &files {
            self.remove(f);
        }
        self.folders
            .retain(|f| f != path && !f.starts_with(&prefix));
        files
    }

    pub fn files_under<'a>(&'a self, folder: &str) -> impl Iterator<Item = &'a FileEntry> + 'a {
        let prefix = format!("{folder}/");
        self.files
            .range(prefix.clone()..)
            .take_while(move |(k, _)| k.starts_with(&prefix))
            .map(|(_, v)| v)
    }

    pub fn get(&self, path: &str) -> Option<&FileEntry> {
        self.files.get(path)
    }

    pub fn paths_named(&self, name: &str) -> &[String] {
        self.names
            .get(&name.to_lowercase())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn choose<'a>(
        &self,
        cands: impl IntoIterator<Item = &'a String>,
        from: &str,
    ) -> Option<String> {
        let dir = parent(from);
        cands
            .into_iter()
            .min_by_key(|p| (parent(p) != dir, p.len(), p.as_str()))
            .cloned()
    }

    fn exact(&self, p: &str) -> Option<String> {
        if self.files.contains_key(p) {
            return Some(p.to_string());
        }
        let md = format!("{p}.md");
        if self.files.contains_key(&md) {
            return Some(md);
        }
        self.lower_paths
            .get(&p.to_lowercase())
            .or_else(|| self.lower_paths.get(&md.to_lowercase()))
            .cloned()
    }

    /// The literature note a citation key stands for, if there is one.
    pub fn resolve_cite(&self, key: &str, from: &str) -> Option<String> {
        let pattern = if self.cite_name.is_empty() {
            "@{{citekey}}"
        } else {
            self.cite_name.as_str()
        };
        self.resolve(&pattern.replace("{{citekey}}", key), from)
    }

    /// Resolve a link target written in note `from`, Obsidian style: exact vault path, then path
    /// relative to the note, then by name (closest folder, then shortest path). With
    /// `[links] id_key` set, a note's ID comes before all of these.
    pub fn resolve(&self, target: &str, from: &str) -> Option<String> {
        let t = target.trim();
        if t.is_empty() {
            return self.files.contains_key(from).then(|| from.to_string());
        }
        if let Some(p) = self.by_id(t, from) {
            return Some(p);
        }
        let abs = t.trim_start_matches('/');
        if let Some(p) = join_normalize("", abs).and_then(|p| self.exact(&p)) {
            return Some(p);
        }
        if !t.starts_with('/')
            && let Some(p) = join_normalize(parent(from), t).and_then(|p| self.exact(&p))
        {
            return Some(p);
        }
        let lower = abs.to_lowercase();
        let base = lower.rsplit('/').next().unwrap_or(&lower);
        let base_no_md = base.strip_suffix(".md").unwrap_or(base);
        let has_dir = lower.contains('/');
        let suffix_ok = |p: &String| -> bool {
            if !has_dir {
                return true;
            }
            let pl = p.to_lowercase();
            let pl_no = pl.strip_suffix(".md").unwrap_or(&pl);
            let want = lower.strip_suffix(".md").unwrap_or(&lower);
            pl_no == want || pl_no.ends_with(&format!("/{want}"))
        };
        let mut found: Vec<&String> = Vec::new();
        for key in [base_no_md.to_string(), format!("{base_no_md}.md")] {
            if let Some(v) = self.names.get(&key) {
                found.extend(v.iter().filter(|p| suffix_ok(p)));
            }
        }
        // Prefer Markdown notes over other files with the same name.
        let md: Vec<&String> = found
            .iter()
            .copied()
            .filter(|p| p.ends_with(".md"))
            .collect();
        if !md.is_empty() && !base.contains('.') {
            return self.choose(md, from);
        }
        if let Some(p) = self.choose(found, from) {
            return Some(p);
        }
        // `[[report]]` may name `report.qmd`, `report.html` or the notebook `report.ipynb` when
        // there is no `report.md`; `[[sub/report]]` the same in a folder `sub`.
        if !base.contains('.') {
            for ext in BARE_LINK_EXTS {
                let dot_ext = format!(".{ext}");
                let in_folder = |p: &&String| -> bool {
                    if !has_dir {
                        return true;
                    }
                    let pl = p.to_lowercase();
                    let pl_no = pl.strip_suffix(&dot_ext).unwrap_or(&pl);
                    pl_no == lower || pl_no.ends_with(&format!("/{lower}"))
                };
                if let Some(v) = self.names.get(&format!("{base}.{ext}"))
                    && let Some(p) = self.choose(v.iter().filter(in_folder), from)
                {
                    return Some(p);
                }
            }
        }
        None
    }

    /// The shortest wikilink target that resolves to `path` from note `from`.
    pub fn link_text(&self, path: &str, from: &str) -> String {
        let name = link_name(path);
        if self.resolve(name, from).as_deref() == Some(path) {
            return name.to_string();
        }
        path.strip_suffix(".md").unwrap_or(path).to_string()
    }

    pub fn note_count(&self) -> usize {
        self.files.values().filter(|f| f.kind.is_note()).count()
    }
}

#[cfg(test)]
pub(crate) fn test_index(paths: &[&str]) -> Index {
    let mut idx = Index::default();
    for p in paths {
        idx.insert(FileEntry::new(p.to_string(), 0, 0, None, parse_file(p, "")));
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution() {
        let idx = test_index(&[
            "Daily/2026-11-26.md",
            "a/Note.md",
            "b/Note.md",
            "Note.md",
            "x/Only.md",
            "img/pic.png",
            "r/report.html",
            "a/sub/Deep.md",
            "a/Dup.md",
            "c/Dup.md",
        ]);
        assert_eq!(
            idx.resolve("2026-11-26", "x/Only.md").as_deref(),
            Some("Daily/2026-11-26.md")
        );
        // Like Obsidian: a vault-root path wins, then the note's own folder, then the shortest path.
        assert_eq!(
            idx.resolve("Note", "a/Other.md").as_deref(),
            Some("Note.md")
        );
        assert_eq!(
            idx.resolve("Dup", "a/Other.md").as_deref(),
            Some("a/Dup.md")
        );
        assert_eq!(
            idx.resolve("Dup", "c/x/Other.md").as_deref(),
            Some("a/Dup.md")
        );
        assert_eq!(idx.resolve("Note", "x/Only.md").as_deref(), Some("Note.md"));
        assert_eq!(
            idx.resolve("b/Note", "x/Only.md").as_deref(),
            Some("b/Note.md")
        );
        assert_eq!(idx.resolve("note", "x/Only.md").as_deref(), Some("Note.md"));
        assert_eq!(
            idx.resolve("sub/Deep", "x/Only.md").as_deref(),
            Some("a/sub/Deep.md")
        );
        assert_eq!(
            idx.resolve("../Note.md", "a/Other.md").as_deref(),
            Some("Note.md")
        );
        assert_eq!(
            idx.resolve("pic.png", "Note.md").as_deref(),
            Some("img/pic.png")
        );
        assert_eq!(
            idx.resolve("report.html", "Note.md").as_deref(),
            Some("r/report.html")
        );
        assert_eq!(
            idx.resolve("report", "Note.md").as_deref(),
            Some("r/report.html")
        );
        assert_eq!(
            idx.resolve("Only.md", "Note.md").as_deref(),
            Some("x/Only.md")
        );
        assert_eq!(idx.resolve("", "Note.md").as_deref(), Some("Note.md"));
        assert_eq!(idx.resolve("Missing", "Note.md"), None);
    }

    #[test]
    fn link_texts() {
        let idx = test_index(&["a/Note.md", "b/Note.md", "x/Only.md"]);
        assert_eq!(idx.link_text("x/Only.md", "a/Note.md"), "Only");
        assert_eq!(idx.link_text("b/Note.md", "x/Only.md"), "b/Note");
        assert_eq!(idx.link_text("a/Note.md", "a/X.md"), "Note");
    }

    #[test]
    fn folders() {
        let mut idx = test_index(&["a/b/c.md", "a/d.md", "e.md"]);
        assert!(idx.folders.contains("a") && idx.folders.contains("a/b"));
        let removed = idx.remove_folder("a");
        assert_eq!(removed.len(), 2);
        assert_eq!(idx.files.len(), 1);
        assert!(idx.folders.is_empty());
        assert_eq!(idx.resolve("c", "e.md"), None);
    }

    #[test]
    fn quarto_notes_are_markdown() {
        for p in ["Talk.qmd", "a/Talk.QMD", "x.md", "y.markdown", "z.3dmd"] {
            assert_eq!(FileKind::from_path(p), FileKind::Markdown, "{p}");
            assert!(is_markdown_path(p));
        }
        assert_eq!(FileKind::from_path("Talk.qmd.ipynb"), FileKind::Notebook);
        assert_eq!(note_stem("Talks/Report.qmd"), "Report");
        assert_eq!(note_stem("Report.md"), "Report");
        assert_eq!(note_stem("pic.png"), "pic.png");
        assert_eq!(note_stem(".qmd"), ".qmd");
        assert_eq!(strip_markdown_ext("Talks/Report.qmd"), "Talks/Report");
        assert_eq!(strip_markdown_ext("Talks/report.html"), "Talks/report.html");
        // A `.qmd` keeps its extension in its link name, as `.html` does.
        assert_eq!(link_name("Talks/Report.qmd"), "Report.qmd");
    }

    #[test]
    fn bare_links_find_quarto_and_other_notes() {
        let idx = test_index(&[
            "Talks/Report.qmd",
            "Both.md",
            "Both.qmd",
            "sub/page.html",
            "Survey.3dmd",
            "Survey.qmd",
        ]);
        assert_eq!(
            idx.resolve("Report", "x.md").as_deref(),
            Some("Talks/Report.qmd")
        );
        assert_eq!(
            idx.resolve("Report.qmd", "x.md").as_deref(),
            Some("Talks/Report.qmd")
        );
        assert_eq!(
            idx.resolve("Talks/Report", "x.md").as_deref(),
            Some("Talks/Report.qmd")
        );
        assert_eq!(
            idx.resolve("Talks/Report.qmd", "x.md").as_deref(),
            Some("Talks/Report.qmd")
        );
        // A Markdown `.md` note wins the bare name; the `.qmd` is reached with its extension.
        assert_eq!(idx.resolve("Both", "x.md").as_deref(), Some("Both.md"));
        assert_eq!(idx.resolve("Both.qmd", "x.md").as_deref(), Some("Both.qmd"));
        // In a folder, too (this missed `sub/page.html` before).
        assert_eq!(
            idx.resolve("sub/page", "x.md").as_deref(),
            Some("sub/page.html")
        );
        assert_eq!(idx.resolve("other/page", "x.md"), None);
        // `.3dmd` comes before `.qmd`, as listed in BARE_LINK_EXTS.
        assert_eq!(
            idx.resolve("Survey", "x.md").as_deref(),
            Some("Survey.3dmd")
        );
        // Completion writes the extension.
        assert_eq!(idx.link_text("Talks/Report.qmd", "x.md"), "Report.qmd");
    }
}
