//! Full-text search: an SQLite FTS5 index in `.ox/index.sqlite` (rebuildable from the files),
//! plus query parsing, filters and line-level matches. Until the index is built, searches scan
//! the files directly and return the same results, only slower.

use crate::index::{FileEntry, FileKind, Index, link_name};
use crate::parse;
use rayon::prelude::*;
use regex::Regex;
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::Value as Json;
use std::collections::HashMap;
use std::path::Path;

const SCHEMA_VERSION: &str = "1";

pub struct SearchIndex {
    conn: Connection,
}

/// The text that gets indexed: Markdown as written, HTML without tags, scripts and styles,
/// notebooks as their text view and (unless the notebook says not to) their outputs.
pub fn index_text(path: &str, raw: &str) -> String {
    if FileKind::from_path(path) == FileKind::Notebook {
        return crate::notebook::search_text(raw, true)
            .map(|(t, _, _)| t)
            .unwrap_or_default();
    }
    if FileKind::from_path(path) == FileKind::Html {
        static SKIP: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
            Regex::new(r"(?is)<(script|style)\b[^>]*>.*?</(script|style)\s*>|<!--.*?-->").unwrap()
        });
        static TAG: std::sync::LazyLock<Regex> =
            std::sync::LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());
        let no_skip = SKIP.replace_all(raw, " ");
        let text = TAG.replace_all(&no_skip, " ");
        return parse::decode_entities(&text);
    }
    raw.to_string()
}

impl SearchIndex {
    pub fn open(path: &Path) -> rusqlite::Result<SearchIndex> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let conn = Connection::open(path)?;
        // The Logbook's tables are written to the same file from another connection.
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        conn.execute_batch("CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT);")?;
        let version: Option<String> = conn
            .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                r.get(0)
            })
            .ok();
        if version.as_deref() != Some(SCHEMA_VERSION) {
            conn.execute_batch(
                "DROP TABLE IF EXISTS docs; DROP TABLE IF EXISTS fts;
                 CREATE TABLE docs(id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, hash TEXT NOT NULL);
                 CREATE VIRTUAL TABLE fts USING fts5(title, body, tokenize = 'unicode61 remove_diacritics 2');",
            )?;
            conn.execute(
                "INSERT OR REPLACE INTO meta(key, value) VALUES ('schema', ?1)",
                [SCHEMA_VERSION],
            )?;
        }
        Ok(SearchIndex { conn })
    }

    /// Bring the index up to date with the given notes (path, hash). `read` loads a note's text.
    pub fn sync(
        &mut self,
        notes: &[(String, String)],
        read: impl Fn(&str) -> Option<String> + Sync,
    ) -> rusqlite::Result<usize> {
        let existing: HashMap<String, (i64, String)> = {
            let mut stmt = self.conn.prepare("SELECT id, path, hash FROM docs")?;
            stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(1)?,
                    (r.get::<_, i64>(0)?, r.get::<_, String>(2)?),
                ))
            })?
            .collect::<Result<_, _>>()?
        };
        let wanted: HashMap<&str, &str> = notes
            .iter()
            .map(|(p, h)| (p.as_str(), h.as_str()))
            .collect();
        let changed: Vec<&(String, String)> = notes
            .iter()
            .filter(|(p, h)| existing.get(p).map(|(_, eh)| eh != h).unwrap_or(true))
            .collect();
        // Reading and extracting text is the slow part: do it in parallel, outside the transaction.
        let texts: Vec<(String, String, String)> = changed
            .par_iter()
            .filter_map(|(p, h)| read(p).map(|t| (p.clone(), h.clone(), index_text(p, &t))))
            .collect();
        let tx = self.conn.transaction()?;
        for (path, (id, _)) in &existing {
            if !wanted.contains_key(path.as_str()) {
                tx.execute("DELETE FROM fts WHERE rowid = ?1", [id])?;
                tx.execute("DELETE FROM docs WHERE id = ?1", [id])?;
            }
        }
        for (path, hash, text) in &texts {
            Self::put(&tx, existing.get(path).map(|(id, _)| *id), path, hash, text)?;
        }
        tx.commit()?;
        Ok(texts.len())
    }

    fn put(
        conn: &Connection,
        id: Option<i64>,
        path: &str,
        hash: &str,
        text: &str,
    ) -> rusqlite::Result<()> {
        if let Some(id) = id {
            conn.execute("DELETE FROM fts WHERE rowid = ?1", [id])?;
            conn.execute("UPDATE docs SET hash = ?1 WHERE id = ?2", params![hash, id])?;
            conn.execute(
                "INSERT INTO fts(rowid, title, body) VALUES (?1, ?2, ?3)",
                params![id, link_name(path), text],
            )?;
        } else {
            conn.execute(
                "INSERT INTO docs(path, hash) VALUES (?1, ?2)",
                params![path, hash],
            )?;
            let id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO fts(rowid, title, body) VALUES (?1, ?2, ?3)",
                params![id, link_name(path), text],
            )?;
        }
        Ok(())
    }

    pub fn update(&mut self, path: &str, hash: &str, raw: &str) -> rusqlite::Result<()> {
        let id: Option<i64> = self
            .conn
            .query_row("SELECT id FROM docs WHERE path = ?1", [path], |r| r.get(0))
            .ok();
        Self::put(&self.conn, id, path, hash, &index_text(path, raw))
    }

    pub fn remove(&mut self, path: &str) -> rusqlite::Result<()> {
        if let Ok(id) = self
            .conn
            .query_row("SELECT id FROM docs WHERE path = ?1", [path], |r| {
                r.get::<_, i64>(0)
            })
        {
            self.conn
                .execute("DELETE FROM fts WHERE rowid = ?1", [id])?;
            self.conn.execute("DELETE FROM docs WHERE id = ?1", [id])?;
        }
        Ok(())
    }

    /// Paths matching an FTS5 expression, best first.
    pub fn matching(&self, fts: &str, limit: usize) -> rusqlite::Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT docs.path FROM fts JOIN docs ON docs.id = fts.rowid WHERE fts MATCH ?1 ORDER BY bm25(fts, 5.0, 1.0) LIMIT ?2")?;
        stmt.query_map(params![fts, limit as i64], |r| r.get(0))?
            .collect()
    }

    pub fn count(&self) -> usize {
        self.conn
            .query_row("SELECT count(*) FROM docs", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize
    }
}

// ---------------------------------------------------------------------------------------------
// Queries

#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    pub terms: Vec<String>,
    pub exclude: Vec<String>,
    pub tags: Vec<String>,
    pub paths: Vec<String>,
    pub files: Vec<String>,
    pub kinds: Vec<String>,
    pub fields: Vec<(String, String)>,
}

/// `words "a phrase" -excluded tag:#todo path:Projects file:alpha kind:html status=active`
pub fn parse_query(q: &str) -> Parsed {
    let mut p = Parsed::default();
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in q.chars() {
        if c == '"' {
            quoted = !quoted;
            cur.push(c);
        } else if c.is_whitespace() && !quoted {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    for t in tokens {
        let unq = |s: &str| s.trim_matches('"').to_string();
        if let Some(v) = t.strip_prefix("tag:") {
            p.tags.push(unq(v).trim_start_matches('#').to_lowercase());
        } else if let Some(v) = t.strip_prefix("path:") {
            p.paths.push(unq(v).to_lowercase());
        } else if let Some(v) = t.strip_prefix("file:") {
            p.files.push(unq(v).to_lowercase());
        } else if let Some(v) = t.strip_prefix("kind:") {
            p.kinds.push(unq(v).to_lowercase());
        } else if let Some(v) = t.strip_prefix('-').filter(|v| !v.is_empty()) {
            p.exclude.push(unq(v).to_lowercase());
        } else if let Some((k, v)) = t.split_once('=').filter(|(k, _)| {
            !k.is_empty()
                && !k.starts_with('"')
                && k.chars().all(|c| c.is_alphanumeric() || "_-".contains(c))
        }) {
            p.fields.push((k.to_lowercase(), unq(v).to_lowercase()));
        } else {
            let t = unq(&t);
            if !t.is_empty() {
                p.terms.push(t.to_lowercase());
            }
        }
    }
    p
}

fn fts_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// The FTS5 expression for the text terms (each a word prefix or phrase).
pub fn fts_expr(p: &Parsed) -> Option<String> {
    let pos: Vec<String> = p
        .terms
        .iter()
        .filter(|t| t.chars().any(char::is_alphanumeric))
        .map(|t| {
            if t.contains(' ') {
                fts_quote(t)
            } else {
                format!("{}*", fts_quote(t))
            }
        })
        .collect();
    if pos.is_empty() {
        return None;
    }
    let mut e = pos.join(" AND ");
    for x in p
        .exclude
        .iter()
        .filter(|t| t.chars().any(char::is_alphanumeric))
    {
        e.push_str(&format!(" NOT {}*", fts_quote(x)));
    }
    Some(e)
}

fn field_matches(v: &Json, want: &str) -> bool {
    match v {
        Json::String(s) => {
            s.to_lowercase() == want || s.to_lowercase().trim_start_matches('#') == want
        }
        Json::Number(n) => n.to_string() == want,
        Json::Bool(b) => b.to_string() == want,
        Json::Array(a) => a.iter().any(|x| field_matches(x, want)),
        _ => false,
    }
}

/// Whether a note passes the non-text filters.
pub fn passes_filters(e: &FileEntry, p: &Parsed) -> bool {
    // A sidecar's text is its note's; its outputs are searched with the note.
    if !e.kind.is_note() || e.is_sidecar() {
        return false;
    }
    let lower = e.path.to_lowercase();
    if !p.paths.iter().all(|x| lower.contains(x)) {
        return false;
    }
    if !p
        .files
        .iter()
        .all(|x| link_name(&e.path).to_lowercase().contains(x))
    {
        return false;
    }
    if !p.kinds.iter().all(|k| match k.as_str() {
        "md" | "markdown" | "note" => e.kind == FileKind::Markdown,
        "qmd" | "quarto" => e.path.to_ascii_lowercase().ends_with(".qmd"),
        "html" => e.kind == FileKind::Html,
        "ipynb" | "notebook" => e.kind == FileKind::Notebook,
        _ => true,
    }) {
        return false;
    }
    let note = e.note.as_deref();
    if !p.tags.is_empty() {
        let Some(n) = note else { return false };
        let ok = p.tags.iter().all(|t| {
            n.tags.iter().any(|x| {
                let x = x.to_lowercase();
                x == *t || x.starts_with(&format!("{t}/"))
            })
        });
        if !ok {
            return false;
        }
    }
    for (k, v) in &p.fields {
        let Some(Json::Object(fm)) = note.and_then(|n| n.frontmatter.as_ref()) else {
            return false;
        };
        let found = fm
            .iter()
            .find(|(key, _)| key.to_lowercase() == *k)
            .map(|(_, val)| field_matches(val, v))
            .unwrap_or(false);
        let inline = note.is_some_and(|n| {
            n.fields
                .iter()
                .any(|(fk, fv)| fk.to_lowercase() == *k && fv.to_lowercase() == *v)
        });
        if !found && !inline {
            return false;
        }
    }
    true
}

#[derive(Serialize, Debug, Clone)]
pub struct LineMatch {
    pub line: u32,
    pub text: String,
    /// UTF-16 offsets of matched text within `text`.
    pub ranges: Vec<(usize, usize)>,
    /// In a notebook cell's output; `line` is the cell's last line.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub output: bool,
}

#[derive(Serialize, Debug)]
pub struct Hit {
    pub path: String,
    pub matches: Vec<LineMatch>,
    pub total_matches: usize,
}

fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// Occurrences of the needles in a line, as UTF-16 ranges.
pub fn find_ranges(line: &str, needles: &[String]) -> Vec<(usize, usize)> {
    let lower = line.to_lowercase();
    if lower.len() != line.len() {
        // Lowercasing changed byte lengths; match on the original with a case-insensitive regex.
        let mut out = Vec::new();
        for n in needles {
            if let Ok(re) = Regex::new(&format!("(?i){}", regex::escape(n))) {
                for m in re.find_iter(line) {
                    out.push((utf16_len(&line[..m.start()]), utf16_len(&line[..m.end()])));
                }
            }
        }
        out.sort();
        return out;
    }
    let mut out = Vec::new();
    for n in needles.iter().filter(|n| !n.is_empty()) {
        let mut from = 0;
        while let Some(i) = lower[from..].find(n.as_str()) {
            let s = from + i;
            let e = s + n.len();
            out.push((utf16_len(&line[..s]), utf16_len(&line[..e])));
            from = e;
        }
    }
    out.sort();
    out
}

/// Matches of the text terms in a note, or None if the note does not match them all.
pub fn match_text(text: &str, p: &Parsed, max_lines: usize) -> Option<(Vec<LineMatch>, usize)> {
    let lower = text.to_lowercase();
    if !p.terms.iter().all(|t| lower.contains(t.as_str()))
        || p.exclude.iter().any(|t| lower.contains(t.as_str()))
    {
        return None;
    }
    // A note with 3DMD depth tags: its snippets read without them.
    let tagged = crate::depth::has_tags(text);
    let mut out = Vec::new();
    let mut total = 0;
    for (n, line) in text.lines().enumerate() {
        let stripped;
        let line = if tagged && line.contains('{') {
            stripped = crate::depth::strip_markers(line);
            stripped.as_str()
        } else {
            line
        };
        let ranges = find_ranges(line, &p.terms);
        if ranges.is_empty() {
            continue;
        }
        total += ranges.len();
        if out.len() < max_lines {
            let shown: String = line.chars().take(400).collect();
            out.push(LineMatch {
                line: n as u32,
                text: shown,
                ranges,
                output: false,
            });
        }
    }
    Some((out, total))
}

/// Search candidates (already filtered and ordered); reads each file to find matching lines.
pub fn collect_hits(
    root: &Path,
    candidates: &[String],
    p: &Parsed,
    limit: usize,
    max_lines: usize,
    notebook_outputs: bool,
) -> Vec<Hit> {
    let mut hits: Vec<(usize, Hit)> = candidates
        .par_iter()
        .enumerate()
        .filter_map(|(i, path)| {
            if p.terms.is_empty() && p.exclude.is_empty() {
                return Some((
                    i,
                    Hit {
                        path: path.clone(),
                        matches: vec![],
                        total_matches: 0,
                    },
                ));
            }
            let raw = std::fs::read_to_string(root.join(path)).ok()?;
            if FileKind::from_path(path) == FileKind::Notebook {
                // Lines past the text view are outputs: point them at their cell.
                let (text, view_lines, anchors) =
                    crate::notebook::search_text(&raw, notebook_outputs)?;
                let (mut matches, total) = match_text(&text, p, max_lines)?;
                for m in &mut matches {
                    if let Some(&a) = (m.line as usize)
                        .checked_sub(view_lines)
                        .and_then(|i| anchors.get(i))
                    {
                        m.line = a;
                        m.output = true;
                    }
                }
                return Some((
                    i,
                    Hit {
                        path: path.clone(),
                        matches,
                        total_matches: total,
                    },
                ));
            }
            // A paired note: its outputs are in its sidecar.
            if FileKind::from_path(path) == FileKind::Markdown
                && (raw.starts_with("---") && raw.contains("jupyter:")
                    || path.to_ascii_lowercase().ends_with(".qmd"))
                && let Ok(side) =
                    std::fs::read_to_string(root.join(crate::notebook::sidecar_path(path)))
                && let Some((text, view_lines, anchors)) =
                    crate::notebook::paired_search_text(path, &raw, &side, notebook_outputs)
            {
                let (mut matches, total) = match_text(&text, p, max_lines)?;
                for m in &mut matches {
                    if let Some(&a) = (m.line as usize)
                        .checked_sub(view_lines)
                        .and_then(|i| anchors.get(i))
                    {
                        m.line = a;
                        m.output = true;
                    }
                }
                return Some((
                    i,
                    Hit {
                        path: path.clone(),
                        matches,
                        total_matches: total,
                    },
                ));
            }
            let text = index_text(path, &raw);
            let (matches, total) = match_text(&text, p, max_lines)?;
            Some((
                i,
                Hit {
                    path: path.clone(),
                    matches,
                    total_matches: total,
                },
            ))
        })
        .collect();
    hits.sort_by_key(|(i, _)| *i);
    hits.into_iter().map(|(_, h)| h).take(limit).collect()
}

/// Candidate notes when there is no full-text index (or no text terms): all notes passing the
/// filters, most recently modified first.
pub fn scan_candidates(index: &Index, p: &Parsed) -> Vec<String> {
    let mut v: Vec<&FileEntry> = index
        .files
        .values()
        .filter(|e| passes_filters(e, p))
        .collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.mtime_ms));
    v.into_iter().map(|e| e.path.clone()).collect()
}

/// Whole-word, case-insensitive mentions of `name` outside links, as UTF-16 ranges.
pub fn unlinked_ranges(line: &str, name: &str) -> Vec<(usize, usize)> {
    let Ok(re) = Regex::new(&format!(
        r"(?i)(^|[^\p{{L}}\p{{N}}_]){}($|[^\p{{L}}\p{{N}}_])",
        regex::escape(name)
    )) else {
        return vec![];
    };
    static LINKS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"!?\[\[[^\]]*\]\]|!?\[[^\]]*\]\([^)]*\)|`[^`]*`").unwrap()
    });
    let spans: Vec<(usize, usize)> = LINKS
        .find_iter(line)
        .map(|m| (m.start(), m.end()))
        .collect();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(c) = re.captures_at(line, from) {
        let m = c.get(0).unwrap();
        let s = m.start() + c.get(1).map(|g| g.len()).unwrap_or(0);
        let e = s + name.len();
        if e > line.len() || !line.is_char_boundary(e) {
            break;
        }
        if !spans.iter().any(|(a, b)| s >= *a && e <= *b) {
            out.push((utf16_len(&line[..s]), utf16_len(&line[..e])));
        }
        from = e.max(m.start() + 1);
        if from >= line.len() {
            break;
        }
    }
    out
}

/// Replace `find` in `text` (literal or regex, optionally case-insensitive). Returns the new
/// text and the number of replacements.
pub fn replace_all(
    text: &str,
    find: &str,
    replacement: &str,
    is_regex: bool,
    case_sensitive: bool,
) -> Result<(String, usize), String> {
    if find.is_empty() {
        return Ok((text.to_string(), 0));
    }
    let pat = if is_regex {
        find.to_string()
    } else {
        regex::escape(find)
    };
    let pat = if case_sensitive {
        pat
    } else {
        format!("(?i){pat}")
    };
    let re = Regex::new(&pat).map_err(|e| format!("invalid regex: {e}"))?;
    let n = re.find_iter(text).count();
    if n == 0 {
        return Ok((text.to_string(), 0));
    }
    let out = if is_regex {
        re.replace_all(text, replacement).into_owned()
    } else {
        re.replace_all(text, regex::NoExpand(replacement))
            .into_owned()
    };
    Ok((out, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_queries() {
        let p = parse_query(
            r#"deep work "focus time" -shallow tag:#todo/later path:Vault status=active kind:md"#,
        );
        assert_eq!(p.terms, vec!["deep", "work", "focus time"]);
        assert_eq!(p.exclude, vec!["shallow"]);
        assert_eq!(p.tags, vec!["todo/later"]);
        assert_eq!(p.paths, vec!["vault"]);
        assert_eq!(p.fields, vec![("status".to_string(), "active".to_string())]);
        assert_eq!(
            fts_expr(&p).unwrap(),
            r#""deep"* AND "work"* AND "focus time" NOT "shallow"*"#
        );
        assert_eq!(fts_expr(&parse_query("tag:x")), None);
    }

    #[test]
    fn fts_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let mut idx = SearchIndex::open(&dir.path().join("index.sqlite")).unwrap();
        let files: HashMap<&str, &str> = [
            ("a.md", "Deep work is rare"),
            ("b.md", "shallow work"),
            ("c.html", "<p>deep <b>focus</b></p><script>deep</script>"),
        ]
        .into();
        let notes: Vec<(String, String)> = files
            .keys()
            .map(|p| (p.to_string(), "h1".to_string()))
            .collect();
        assert_eq!(
            idx.sync(&notes, |p| files.get(p).map(|s| s.to_string()))
                .unwrap(),
            3
        );
        assert_eq!(
            idx.sync(&notes, |p| files.get(p).map(|s| s.to_string()))
                .unwrap(),
            0
        );
        let mut m = idx.matching(r#""deep"*"#, 10).unwrap();
        m.sort();
        assert_eq!(m, vec!["a.md", "c.html"]);
        assert_eq!(
            idx.matching(r#""work"* NOT "shallow"*"#, 10).unwrap(),
            vec!["a.md"]
        );
        idx.update("b.md", "h2", "now deep too").unwrap();
        assert_eq!(idx.matching(r#""deep"*"#, 10).unwrap().len(), 3);
        idx.remove("a.md").unwrap();
        assert_eq!(idx.count(), 2);
        // Re-open keeps the data.
        drop(idx);
        let idx = SearchIndex::open(&dir.path().join("index.sqlite")).unwrap();
        assert_eq!(idx.count(), 2);
    }

    #[test]
    fn line_matches_and_mentions() {
        let p = parse_query("deep focus");
        let (m, total) = match_text("intro\nDeep work needs focus.\nfocus again", &p, 10).unwrap();
        assert_eq!(total, 3);
        assert_eq!(m[0].line, 1);
        assert_eq!(m[0].ranges, vec![(0, 4), (16, 21)]);
        assert!(match_text("deep only", &p, 10).is_none());
        assert_eq!(find_ranges("ÅÅ deep", &["deep".into()]), vec![(3, 7)]);
        assert_eq!(
            unlinked_ranges("Alpha and [[Alpha]] and alphabet, alpha.", "alpha"),
            vec![(0, 5), (34, 39)]
        );
        assert_eq!(
            replace_all("Foo foo", "foo", "bar", false, false).unwrap(),
            ("bar bar".into(), 2)
        );
        assert_eq!(
            replace_all("a1 b2", r"(\w)(\d)", "$2$1", true, true).unwrap(),
            ("1a 2b".into(), 2)
        );
    }
}
