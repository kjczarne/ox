//! Comments (proposal 10). A comment is a footnote labelled `c1`, `c2`…, so it reads in
//! Obsidian and in any Markdown tool:
//!
//! ```markdown
//! Periods ranged from ==1.0–5.7 d==[^c1], with false-alarm probabilities below 0.005.
//!
//! [^c1]: **Chris Czarnecki**, 2026-12-06 14:03: The table says 5.4 d at most.
//!     - **Ana Nowak**, 2026-12-07 09:12: Fixed in the table; 5.7 is right.
//! ```
//!
//! - **The anchor** is the highlight just before the reference. Ox adds it with the comment and
//!   takes it away when the thread is resolved. A passage that was highlighted already keeps its
//!   highlight: the reference goes inside it (`==text[^c1]==`), and resolving leaves it.
//! - **Replies** are list items in the footnote, each with its author and time.
//! - **Ordinary footnotes** keep their numbers, and Ox leaves them alone.
//!
//! HTML notes follow Pandoc's footnote markup, with classes of their own: the anchor in a
//! `<mark>`, the reference `<a class="comment-ref" href="#c1">`, and the threads in a
//! `<section class="comments">` at the end, a line for each remark.
//!
//! An edit is returned as changes to the text, so it touches only what it changes and the editor
//! can apply it as an edit of its own (with its undo). The editor's own reading of comments (for
//! its markers and the panel) is `ui/src/comments.ts`; both read `testdata/comments/cases.json`.

use crate::vault::Vault;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// One remark: the comment that starts a thread, or a reply.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Remark {
    pub author: String,
    /// `YYYY-MM-DD HH:MM`, as written.
    pub time: String,
    pub text: String,
}

/// A thread of comments in a note.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Thread {
    /// Its label: `c1`, `c2`…
    pub id: String,
    /// The text it is on: its highlight, if it has one.
    pub anchor: Option<String>,
    /// The highlight was there before the comment, so resolving leaves it.
    pub kept: bool,
    /// The line of its reference (from 0), or none when the reference is gone (an edit in
    /// another app took it away): the thread is still listed.
    pub line: Option<usize>,
    /// Where the reference starts, in UTF-16 code units (the editor's offsets).
    pub at: Option<usize>,
    /// The line its definition starts on.
    pub def_line: usize,
    pub comment: Remark,
    pub replies: Vec<Remark>,
    /// A thread on code (a notebook's code cell, or a paired note's code block): the key of the
    /// cell whose metadata keeps it (`cells`). None for a footnote.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell: Option<String>,
}

impl Thread {
    /// The time of its latest remark, for "newest first".
    pub fn latest(&self) -> &str {
        self.replies
            .iter()
            .map(|r| r.time.as_str())
            .chain([self.comment.time.as_str()])
            .max()
            .unwrap_or("")
    }
}

/// What kind of text the comments are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Markdown,
    Html,
}

impl Kind {
    pub fn of(path: &str) -> Option<Kind> {
        let lower = path.to_ascii_lowercase();
        if crate::index::is_markdown_path(&lower) {
            Some(Kind::Markdown)
        } else if lower.ends_with(".html") || lower.ends_with(".htm") {
            Some(Kind::Html)
        } else {
            None
        }
    }
}

/// A change to the text: bytes `from..to` replaced by `insert`.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub from: usize,
    pub to: usize,
    pub insert: String,
}

/// A change in the editor's terms: UTF-16 offsets.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct EditorChange {
    pub from: usize,
    pub to: usize,
    pub insert: String,
}

/// What to do.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Op {
    /// A new thread on the text `from..to` (UTF-16 offsets; equal: a reference alone, at the
    /// cursor). `defs_at` (UTF-16): where its definition goes, at the end of the note unless
    /// given (a notebook's Markdown cell gives the cell's end).
    Add {
        from: usize,
        to: usize,
        text: String,
        #[serde(default)]
        defs_at: Option<usize>,
    },
    /// A reply at the end of a thread.
    Reply { id: String, text: String },
    /// New words for a remark: the comment (no `reply`), or the nth reply.
    Edit {
        id: String,
        #[serde(default)]
        reply: Option<usize>,
        text: String,
    },
    /// Take the thread away: its reference, its definition, and the highlight Ox added.
    Resolve { id: String },
}

/// An edit's result: the changes, and the thread's label.
#[derive(Debug, Clone, PartialEq)]
pub struct Edited {
    pub changes: Vec<Change>,
    pub id: String,
}

pub type Result<T> = std::result::Result<T, String>;

// ---------------------------------------------------------------------------------------------
// Reading.

/// A reference in the text: where it is, and the highlight it is on.
#[derive(Debug, Clone)]
struct Ref {
    id: String,
    start: usize,
    end: usize,
    /// The highlight: where its opening mark starts, where its closing mark ends, whether it
    /// was there before (the reference inside it), and its text.
    mark: Option<Mark>,
}

#[derive(Debug, Clone)]
struct Mark {
    open: usize,
    kept: bool,
    text: String,
}

/// A thread's definition: the lines it takes (bytes, from a line's start to the next's), and
/// where each remark's text is, for edits.
#[derive(Debug, Clone)]
struct Def {
    id: String,
    start: usize,
    end: usize,
    line: usize,
    /// Each remark's line(s): `[start, end)` of its text, without the newline at the end. The
    /// first is the comment.
    remarks: Vec<RemarkSpan>,
}

#[derive(Debug, Clone)]
struct RemarkSpan {
    /// Where the remark's words start (after its author and time) and where its last line ends.
    text_from: usize,
    text_to: usize,
    remark: Remark,
}

#[derive(Debug, Default)]
struct Parsed {
    refs: Vec<Ref>,
    defs: Vec<Def>,
}

static DEF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[\^(c\d+)\]:[ \t]?").unwrap());
static HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\*\*([^*\n]+)\*\*,[ \t]*(\d{4}-\d\d-\d\d(?:[ T]\d\d:\d\d)?):[ \t]?").unwrap()
});
static REPLY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([ \t]+)[-*+][ \t]+").unwrap());
static REF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\^(c\d+)\]").unwrap());
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s{0,3}(`{3,}|~{3,})").unwrap());

/// The lines of a text: `(start, end without the newline, end with it)`.
fn lines(text: &str) -> Vec<(usize, usize, usize)> {
    let mut out = vec![];
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let (body, next) = match rest.find('\n') {
            Some(i) => (at + i, at + i + 1),
            None => (text.len(), text.len()),
        };
        let body_end = if body > at && text.as_bytes()[body - 1] == b'\r' {
            body - 1
        } else {
            body
        };
        out.push((at, body_end, next));
        at = next;
    }
    out
}

fn blank(s: &str) -> bool {
    s.trim().is_empty()
}

fn indented(s: &str) -> bool {
    s.starts_with(' ') || s.starts_with('\t')
}

/// Where inline code runs in a line (byte ranges within it).
fn code_spans(line: &str) -> Vec<(usize, usize)> {
    let b = line.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'`' {
            i += 1;
            continue;
        }
        let mut n = 0;
        while i + n < b.len() && b[i + n] == b'`' {
            n += 1;
        }
        let open = i;
        let mut j = i + n;
        let mut closed = None;
        while j < b.len() {
            if b[j] == b'`' {
                let mut m = 0;
                while j + m < b.len() && b[j + m] == b'`' {
                    m += 1;
                }
                if m == n {
                    closed = Some(j + m);
                    break;
                }
                j += m;
            } else {
                j += 1;
            }
        }
        match closed {
            Some(end) => {
                out.push((open, end));
                i = end;
            }
            None => i = open + n,
        }
    }
    out
}

/// The remark a definition's first line or a reply's line starts with.
fn head(s: &str) -> (Remark, usize) {
    match HEAD.captures(s) {
        Some(c) => (
            Remark {
                author: c[1].trim().to_string(),
                time: c[2].replace('T', " "),
                text: String::new(),
            },
            c.get(0).unwrap().end(),
        ),
        None => (Remark::default(), 0),
    }
}

/// The highlight a reference at `start..end` of a line is on (offsets within the line).
fn mark_of(line: &str, start: usize, end: usize) -> Option<(usize, usize, bool, String)> {
    let ok = |inner: &str| {
        !inner.is_empty()
            && !inner.starts_with(char::is_whitespace)
            && !inner.ends_with(char::is_whitespace)
            && !inner.contains("==")
    };
    // Ox's: `==text==[^c1]`.
    if line[..start].ends_with("==") && !line[..start - 2].ends_with('=') {
        let close = start - 2;
        if let Some(open) = line[..close].rfind("==") {
            let inner = &line[open + 2..close];
            if ok(inner) {
                return Some((open, start, false, inner.to_string()));
            }
        }
    }
    // One there before: `==text[^c1]==`.
    if line[end..].starts_with("==")
        && let Some(open) = line[..start].rfind("==")
    {
        let inner = &line[open + 2..start];
        if ok(inner) {
            return Some((open, end + 2, true, inner.to_string()));
        }
    }
    None
}

fn parse_markdown(text: &str) -> Parsed {
    let ls = lines(text);
    let mut p = Parsed::default();
    let mut i = 0;
    let mut fence: Option<String> = None;
    // Frontmatter at the very start.
    if ls
        .first()
        .is_some_and(|&(s, e, _)| text[s..e].trim_end() == "---")
    {
        i = 1;
        while i < ls.len() {
            let l = text[ls[i].0..ls[i].1].trim_end();
            i += 1;
            if l == "---" || l == "..." {
                break;
            }
        }
    }
    while i < ls.len() {
        let (s, e, _) = ls[i];
        let line = &text[s..e];
        if let Some(f) = &fence {
            if let Some(c) = FENCE.captures(line)
                && c[1].starts_with(&f[..1])
                && c[1].len() >= f.len()
                && line.trim_start()[c[1].len()..].trim().is_empty()
            {
                fence = None;
            }
            i += 1;
            continue;
        }
        if let Some(c) = FENCE.captures(line) {
            fence = Some(c[1].to_string());
            i += 1;
            continue;
        }
        if let Some(c) = DEF.captures(line) {
            let def = read_def(text, &ls, i, c[1].to_string(), c.get(0).unwrap().end());
            i = def.0;
            p.defs.push(def.1);
            continue;
        }
        let code = code_spans(line);
        for m in REF.find_iter(line) {
            if code.iter().any(|&(a, b)| m.start() >= a && m.start() < b) {
                continue;
            }
            let id = line[m.start() + 2..m.end() - 1].to_string();
            let mark = mark_of(line, m.start(), m.end()).map(|(o, _, kept, t)| Mark {
                open: s + o,
                kept,
                text: t,
            });
            p.refs.push(Ref {
                id,
                start: s + m.start(),
                end: s + m.end(),
                mark,
            });
        }
        i += 1;
    }
    p
}

/// A definition from line `i`: its lines, and the line after it.
fn read_def(
    text: &str,
    ls: &[(usize, usize, usize)],
    i: usize,
    id: String,
    after_label: usize,
) -> (usize, Def) {
    let (s, e, _) = ls[i];
    let first = &text[s + after_label..e];
    let (mut remark, h) = head(first);
    let mut spans = vec![RemarkSpan {
        text_from: s + after_label + h,
        text_to: e,
        remark: Remark::default(),
    }];
    let mut texts = vec![first[h..].to_string()];
    remark.text = String::new();
    let mut remarks = vec![remark];
    let mut j = i + 1;
    let mut last = i;
    while j < ls.len() {
        let (ls_, le, _) = ls[j];
        let line = &text[ls_..le];
        if blank(line) {
            // A blank line continues the definition only if an indented line follows.
            let mut k = j + 1;
            while k < ls.len() && blank(&text[ls[k].0..ls[k].1]) {
                k += 1;
            }
            if k < ls.len() && indented(&text[ls[k].0..ls[k].1]) {
                j = k;
                continue;
            }
            break;
        }
        if !indented(line) {
            break;
        }
        if let Some(c) = REPLY.captures(line) {
            let rest = &line[c.get(0).unwrap().end()..];
            let (r, h) = head(rest);
            if !r.author.is_empty() {
                let from = ls_ + c.get(0).unwrap().end() + h;
                spans.push(RemarkSpan {
                    text_from: from,
                    text_to: le,
                    remark: Remark::default(),
                });
                texts.push(rest[h..].to_string());
                remarks.push(r);
                last = j;
                j += 1;
                continue;
            }
        }
        // More words of the last remark.
        let t = texts.last_mut().unwrap();
        t.push('\n');
        t.push_str(line.trim());
        spans.last_mut().unwrap().text_to = le;
        last = j;
        j += 1;
    }
    for ((r, t), sp) in remarks.iter_mut().zip(texts).zip(spans.iter_mut()) {
        r.text = t.trim().to_string();
        sp.remark = r.clone();
    }
    (
        last + 1,
        Def {
            id,
            start: s,
            end: ls[last].2,
            line: i,
            remarks: spans,
        },
    )
}

static HTML_REF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r##"<a\s+class="comment-ref"\s+href="#(c\d+)"[^>]*>.*?</a>"##).unwrap()
});
static HTML_DEF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\s*<div\s+class="comment"\s+id="(c\d+)"\s*>\s*$"#).unwrap());
static HTML_REMARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^\s*<p(?:\s+class="(reply)")?>\s*<strong>(.*?)</strong>,\s*(\d{4}-\d\d-\d\d(?: \d\d:\d\d)?):\s?(.*)</p>\s*$"#,
    )
    .unwrap()
});
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());

fn unescape(s: &str) -> String {
    s.replace("<br>", "\n")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn parse_html(text: &str) -> Parsed {
    let ls = lines(text);
    let mut p = Parsed::default();
    let mut i = 0;
    while i < ls.len() {
        let (s, e, _) = ls[i];
        let line = &text[s..e];
        if let Some(c) = HTML_DEF.captures(line) {
            let id = c[1].to_string();
            let mut remarks = vec![];
            let mut j = i + 1;
            while j < ls.len() {
                let (rs, re, _) = ls[j];
                let l = &text[rs..re];
                if l.trim() == "</div>" {
                    break;
                }
                if let Some(m) = HTML_REMARK.captures(l) {
                    let words = m.get(4).unwrap();
                    remarks.push(RemarkSpan {
                        text_from: rs + words.start(),
                        text_to: rs + words.end(),
                        remark: Remark {
                            author: unescape(&m[2]),
                            time: m[3].to_string(),
                            text: unescape(words.as_str()).trim().to_string(),
                        },
                    });
                }
                j += 1;
            }
            let end_line = j.min(ls.len() - 1);
            if !remarks.is_empty() {
                p.defs.push(Def {
                    id,
                    start: s,
                    end: ls[end_line].2,
                    line: i,
                    remarks,
                });
            }
            i = end_line + 1;
            continue;
        }
        for m in HTML_REF.captures_iter(line) {
            let all = m.get(0).unwrap();
            let id = m[1].to_string();
            let (start, end) = (s + all.start(), s + all.end());
            // `<mark>text</mark><a…>` (Ox's) or `<mark>text<a…></mark>` (there before).
            let before = &line[..all.start()];
            let after = &line[all.end()..];
            let mark = if let Some(b) = before.strip_suffix("</mark>") {
                b.rfind("<mark>").map(|o| Mark {
                    open: s + o,
                    kept: false,
                    text: unescape(&TAG.replace_all(&b[o + 6..], "")),
                })
            } else if after.starts_with("</mark>") {
                before.rfind("<mark>").map(|o| Mark {
                    open: s + o,
                    kept: true,
                    text: unescape(&TAG.replace_all(&before[o + 6..], "")),
                })
            } else {
                None
            };
            p.refs.push(Ref {
                id,
                start,
                end,
                mark,
            });
        }
        i += 1;
    }
    p
}

fn parse(kind: Kind, text: &str) -> Parsed {
    match kind {
        Kind::Markdown => parse_markdown(text),
        Kind::Html => parse_html(text),
    }
}

/// UTF-16 offset of byte `b`.
pub fn utf16_at(text: &str, b: usize) -> usize {
    text[..b.min(text.len())].encode_utf16().count()
}

/// Byte offset of UTF-16 offset `u` (none if it falls inside a character or past the end).
pub fn byte_at(text: &str, u: usize) -> Option<usize> {
    let mut n = 0;
    for (b, ch) in text.char_indices() {
        if n == u {
            return Some(b);
        }
        if n > u {
            return None;
        }
        n += ch.len_utf16();
    }
    (n == u).then_some(text.len())
}

fn line_of(text: &str, b: usize) -> usize {
    text[..b].matches('\n').count()
}

/// The threads in a note, in the order their references come (threads whose reference is gone
/// after them, in the order of their definitions).
pub fn threads(kind: Kind, text: &str) -> Vec<Thread> {
    let p = parse(kind, text);
    let mut out: Vec<Thread> = vec![];
    let mut placed = std::collections::HashSet::new();
    let thread = |d: &Def, r: Option<&Ref>| {
        let mut remarks = d.remarks.iter().map(|s| s.remark.clone());
        Thread {
            id: d.id.clone(),
            anchor: r.and_then(|r| r.mark.as_ref().map(|m| m.text.clone())),
            kept: r.and_then(|r| r.mark.as_ref()).is_some_and(|m| m.kept),
            line: r.map(|r| line_of(text, r.start)),
            at: r.map(|r| utf16_at(text, r.start)),
            def_line: d.line,
            comment: remarks.next().unwrap_or_default(),
            replies: remarks.collect(),
            cell: None,
        }
    };
    for r in &p.refs {
        if placed.contains(&r.id) {
            continue;
        }
        if let Some(d) = p.defs.iter().find(|d| d.id == r.id) {
            placed.insert(r.id.clone());
            out.push(thread(d, Some(r)));
        }
    }
    for d in &p.defs {
        if placed.insert(d.id.clone()) {
            out.push(thread(d, None));
        }
    }
    out
}

/// Whether a text may have comments, cheaply (before reading it properly).
pub fn may_have(kind: Kind, text: &str) -> bool {
    match kind {
        Kind::Markdown => text.contains("[^c"),
        Kind::Html => text.contains("class=\"comment"),
    }
}

// ---------------------------------------------------------------------------------------------
// Writing.

/// A name as it is written: no stars or line breaks, which would end the bold.
fn clean_name(name: &str) -> String {
    name.replace(['*', '\n', '\r'], " ").trim().to_string()
}

/// A remark's words: trimmed, without blank lines (which would end the footnote in other
/// readers).
fn clean_text(text: &str) -> Vec<String> {
    let lines: Vec<String> = text
        .replace("\r\n", "\n")
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        vec![String::new()]
    } else {
        lines
    }
}

fn md_words(lines: &[String], indent: &str, nl: &str) -> String {
    let mut s = lines[0].clone();
    for l in &lines[1..] {
        s.push_str(nl);
        s.push_str(indent);
        s.push_str(l);
    }
    s
}

fn html_words(lines: &[String]) -> String {
    lines
        .iter()
        .map(|l| escape(l))
        .collect::<Vec<_>>()
        .join("<br>")
}

/// The next free label: past every label in the text and every one `reserved` (a notebook's
/// code cells' threads, which share the note's numbering).
fn next_id(p: &Parsed, reserved: &[String]) -> String {
    let n = p
        .refs
        .iter()
        .map(|r| r.id.as_str())
        .chain(p.defs.iter().map(|d| d.id.as_str()))
        .chain(reserved.iter().map(String::as_str))
        .filter(|id| id.starts_with('c'))
        .filter_map(|id| id[1..].parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("c{}", n + 1)
}

/// The text's line ending.
fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn in_fence_or_frontmatter(text: &str, b: usize) -> bool {
    let ls = lines(text);
    let mut fence: Option<String> = None;
    let mut i = 0;
    if ls
        .first()
        .is_some_and(|&(s, e, _)| text[s..e].trim_end() == "---")
    {
        i = 1;
        while i < ls.len() {
            let l = text[ls[i].0..ls[i].1].trim_end();
            if b < ls[i].2 {
                return true;
            }
            i += 1;
            if l == "---" || l == "..." {
                break;
            }
        }
    }
    while i < ls.len() {
        let (s, e, n) = ls[i];
        let line = &text[s..e];
        let opens = FENCE.captures(line).map(|c| c[1].to_string());
        match (&fence, opens) {
            (Some(f), Some(c)) if c.starts_with(&f[..1]) && c.len() >= f.len() => {
                if b >= s && b < n {
                    return true;
                }
                fence = None;
            }
            (Some(_), _) => {
                if b >= s && b < n {
                    return true;
                }
            }
            (None, Some(c)) => {
                if b >= s && b < n {
                    return true;
                }
                fence = Some(c);
            }
            (None, None) => {}
        }
        i += 1;
    }
    false
}

/// The line (from 0) of a code fence that is never closed, so that the rest of the note is code.
fn unclosed_fence(text: &str) -> Option<usize> {
    let ls = lines(text);
    let mut fence: Option<(String, usize)> = None;
    let mut i = 0;
    if ls
        .first()
        .is_some_and(|&(s, e, _)| text[s..e].trim_end() == "---")
    {
        i = 1;
        while i < ls.len() {
            let l = text[ls[i].0..ls[i].1].trim_end();
            i += 1;
            if l == "---" || l == "..." {
                break;
            }
        }
    }
    for (n, &(s, e, _)) in ls.iter().enumerate().skip(i) {
        let line = &text[s..e];
        let Some(c) = FENCE.captures(line) else {
            continue;
        };
        let f = c[1].to_string();
        match &fence {
            Some((open, _))
                if f.starts_with(&open[..1])
                    && f.len() >= open.len()
                    && line.trim_start()[f.len()..].trim().is_empty() =>
            {
                fence = None
            }
            Some(_) => {}
            None => fence = Some((f, n)),
        }
    }
    fence.map(|(_, n)| n)
}

/// Whether `b` is inside inline code (between its backticks, not at either end).
fn in_inline_code(text: &str, b: usize) -> bool {
    let start = text[..b].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let end = text[b..].find('\n').map(|i| b + i).unwrap_or(text.len());
    let at = b - start;
    code_spans(&text[start..end])
        .iter()
        .any(|&(a, e)| at > a && at < e)
}

/// Where a new Markdown definition goes, and what goes before it: after the last comment's
/// definition when the note ends with one, else after a blank line at the end.
fn md_def_place(text: &str, p: &Parsed, at: Option<usize>) -> (usize, String) {
    let nl = newline(text);
    if let Some(at) = at {
        // A notebook's Markdown cell: `at` is the end of its last line. The definition goes on
        // a line of its own there, after a blank line unless the cell ends with a comment.
        let before = &text[..at];
        let ends_def = p
            .defs
            .iter()
            .any(|d| d.start < at && text[..d.end].trim_end() == before.trim_end());
        let lead = if before.trim().is_empty() {
            String::new()
        } else if ends_def {
            nl.to_string()
        } else {
            format!("{nl}{nl}")
        };
        return (at, lead);
    }
    let trimmed = text.trim_end();
    let last_is_comment = p.defs.iter().any(|d| text[..d.end].trim_end() == trimmed);
    let lead = if text.is_empty() {
        String::new()
    } else if last_is_comment {
        if text.ends_with('\n') {
            String::new()
        } else {
            nl.to_string()
        }
    } else if text.ends_with('\n') {
        // One blank line, always (after blank lines already there too), so resolving takes away
        // just that one.
        nl.to_string()
    } else {
        format!("{nl}{nl}")
    };
    (text.len(), lead)
}

#[allow(clippy::too_many_arguments)]
fn add_markdown(
    text: &str,
    p: &Parsed,
    from: usize,
    to: usize,
    who: &str,
    now: &str,
    words: &str,
    defs_at: Option<usize>,
    reserved: &[String],
) -> Result<Edited> {
    let nl = newline(text);
    if in_fence_or_frontmatter(text, from)
        || in_fence_or_frontmatter(text, to)
        || in_inline_code(text, from)
        || in_inline_code(text, to)
    {
        return Err("A comment goes on the note's text, not in its frontmatter or code".into());
    }
    if p.defs.iter().any(|d| from < d.end && to > d.start) {
        return Err("A comment cannot go on a comment".into());
    }
    if defs_at.is_none()
        && let Some(n) = unclosed_fence(text)
    {
        return Err(format!(
            "The code block at line {} is never closed, so the end of the note, where comments go, is code: close it with ``` first",
            n + 1
        ));
    }
    let id = next_id(p, reserved);
    let reference = format!("[^{id}]");
    let mut changes = vec![];
    // The selection, without white space at its ends.
    let sel = &text[from..to];
    let (from, to) = (
        from + (sel.len() - sel.trim_start().len()),
        to - (sel.len() - sel.trim_end().len()),
    );
    let sel = &text[from.min(to)..to];
    let one_line = !sel.contains('\n');
    if from >= to || !one_line {
        // A reference alone: at the cursor, or after a selection of several lines.
        changes.push(Change {
            from: to,
            to,
            insert: reference.clone(),
        });
    } else if text[..from].ends_with("==") && text[to..].starts_with("==") {
        // Exactly a highlight there before: the reference goes inside it, and stays its own.
        changes.push(Change {
            from: to,
            to,
            insert: reference.clone(),
        });
    } else if sel.starts_with("==")
        && sel.ends_with("==")
        && sel.len() > 4
        && !sel[2..sel.len() - 2].contains("==")
    {
        changes.push(Change {
            from: to - 2,
            to: to - 2,
            insert: reference.clone(),
        });
    } else if sel.contains("==") {
        // Part of a highlight: a reference alone, after the selection.
        changes.push(Change {
            from: to,
            to,
            insert: reference.clone(),
        });
    } else {
        changes.push(Change {
            from,
            to: from,
            insert: "==".into(),
        });
        changes.push(Change {
            from: to,
            to,
            insert: format!("=={reference}"),
        });
    }
    let (at, lead) = md_def_place(text, p, defs_at);
    let lines = clean_text(words);
    // At the end of the note it ends with a newline; in a cell, the cell's own newline follows.
    let def = format!(
        "{lead}[^{id}]: **{}**, {now}: {}{}",
        clean_name(who),
        md_words(&lines, "    ", nl),
        if defs_at.is_some() { "" } else { nl }
    );
    changes.push(Change {
        from: at,
        to: at,
        insert: def,
    });
    Ok(Edited { changes, id })
}

fn html_section_place(text: &str) -> (usize, String, String) {
    let nl = newline(text);
    let lower = text.to_ascii_lowercase();
    match lower.rfind("</body>") {
        Some(b) => {
            let line_start = text[..b].rfind('\n').map(|i| i + 1).unwrap_or(0);
            if text[line_start..b].trim().is_empty() {
                (line_start, String::new(), String::new())
            } else {
                (b, nl.to_string(), nl.to_string())
            }
        }
        None => {
            let lead = if text.is_empty() || text.ends_with('\n') {
                String::new()
            } else {
                nl.to_string()
            };
            (text.len(), lead, String::new())
        }
    }
}

fn add_html(
    text: &str,
    p: &Parsed,
    from: usize,
    to: usize,
    who: &str,
    now: &str,
    words: &str,
) -> Result<Edited> {
    let nl = newline(text);
    // Not inside a tag: the last `<` before each end must be closed before it.
    let inside_tag = |b: usize| {
        let before = &text[..b];
        before
            .rfind('<')
            .is_some_and(|lt| !before[lt..].contains('>'))
    };
    if inside_tag(from) || inside_tag(to) {
        return Err("Select the note's text, not its markup".into());
    }
    if p.defs.iter().any(|d| from < d.end && to > d.start) {
        return Err("A comment cannot go on a comment".into());
    }
    let id = next_id(p, &[]);
    let reference =
        format!("<a class=\"comment-ref\" href=\"#{id}\" id=\"{id}-ref\"><sup>{id}</sup></a>");
    let sel = &text[from..to];
    let (from, to) = (
        from + (sel.len() - sel.trim_start().len()),
        to - (sel.len() - sel.trim_end().len()),
    );
    let sel = &text[from.min(to)..to];
    let mut changes = vec![];
    if from < to && text[..from].ends_with("<mark>") && text[to..].starts_with("</mark>") {
        changes.push(Change {
            from: to,
            to,
            insert: reference,
        });
    } else if from < to && !sel.contains('<') && !sel.contains('>') && !sel.contains('\n') {
        changes.push(Change {
            from,
            to: from,
            insert: "<mark>".into(),
        });
        changes.push(Change {
            from: to,
            to,
            insert: format!("</mark>{reference}"),
        });
    } else {
        changes.push(Change {
            from: to,
            to,
            insert: reference,
        });
    }
    let remark = format!(
        "<p><strong>{}</strong>, {now}: {}</p>",
        escape(&clean_name(who)),
        html_words(&clean_text(words))
    );
    let thread = format!("<div class=\"comment\" id=\"{id}\">{nl}{remark}{nl}</div>{nl}");
    // Into the section, before its end; or a new section.
    let ls = lines(text);
    let end_of_section = ls
        .iter()
        .rev()
        .find(|&&(s, e, _)| text[s..e].trim() == "</section>")
        .filter(|&&(s, _, _)| {
            text[..s]
                .rfind("<section")
                .is_some_and(|o| text[o..].starts_with("<section class=\"comments\""))
        });
    match end_of_section {
        Some(&(s, _, _)) => changes.push(Change {
            from: s,
            to: s,
            insert: thread,
        }),
        None => {
            let (at, lead, _) = html_section_place(text);
            changes.push(Change {
                from: at,
                to: at,
                insert: format!("{lead}<section class=\"comments\">{nl}{thread}</section>{nl}"),
            });
        }
    }
    Ok(Edited { changes, id })
}

fn reply_change(kind: Kind, text: &str, d: &Def, who: &str, now: &str, words: &str) -> Change {
    let nl = newline(text);
    let lines = clean_text(words);
    match kind {
        Kind::Markdown => {
            // After the definition's last line (its end may be the end of a text without a
            // newline at the end).
            let at = d.end;
            let lead = if text[..at].ends_with('\n') { "" } else { nl };
            Change {
                from: at,
                to: at,
                insert: format!(
                    "{lead}    - **{}**, {now}: {}{}",
                    clean_name(who),
                    md_words(&lines, "      ", nl),
                    if lead.is_empty() { nl } else { "" }
                ),
            }
        }
        Kind::Html => {
            // Before the thread's `</div>`.
            let ls = lines_in(text, d.start, d.end);
            let close = ls
                .iter()
                .rev()
                .find(|&&(s, e, _)| text[s..e].trim() == "</div>")
                .map(|&(s, _, _)| s)
                .unwrap_or(d.end);
            Change {
                from: close,
                to: close,
                insert: format!(
                    "<p class=\"reply\"><strong>{}</strong>, {now}: {}</p>{nl}",
                    escape(&clean_name(who)),
                    html_words(&lines)
                ),
            }
        }
    }
}

fn lines_in(text: &str, from: usize, to: usize) -> Vec<(usize, usize, usize)> {
    lines(text)
        .into_iter()
        .filter(|&(s, _, _)| s >= from && s < to)
        .collect()
}

/// The changes that take a thread away.
fn resolve_changes(kind: Kind, text: &str, p: &Parsed, id: &str) -> Vec<Change> {
    let mut changes = vec![];
    for r in p.refs.iter().filter(|r| r.id == id) {
        match &r.mark {
            Some(m) if !m.kept => {
                let (open_len, close_len) = match kind {
                    Kind::Markdown => (2, 2),
                    Kind::Html => (6, 7),
                };
                changes.push(Change {
                    from: m.open,
                    to: m.open + open_len,
                    insert: String::new(),
                });
                changes.push(Change {
                    from: r.start - close_len,
                    to: r.end,
                    insert: String::new(),
                });
            }
            _ => changes.push(Change {
                from: r.start,
                to: r.end,
                insert: String::new(),
            }),
        }
    }
    if let Some(d) = p.defs.iter().find(|d| d.id == id) {
        let (mut from, to) = (d.start, d.end);
        match kind {
            Kind::Markdown => {
                // The blank line before it goes too, as adding it made it, unless another
                // footnote's definition follows (they share that blank line).
                let before = &text[..from];
                let crlf = before.ends_with("\r\n\r\n");
                let prev_blank = before.ends_with("\n\n") || crlf;
                let next_def = text[to..].starts_with("[^");
                if prev_blank && !next_def && from > 0 {
                    from -= if crlf { 2 } else { 1 };
                }
                changes.push(Change {
                    from,
                    to,
                    insert: String::new(),
                });
            }
            Kind::Html => {
                // The last thread takes its section with it.
                let others = p.defs.iter().filter(|o| o.id != id).count();
                let section = text[..from]
                    .rfind("<section class=\"comments\"")
                    .map(|o| text[..o].rfind('\n').map(|i| i + 1).unwrap_or(0));
                let close = text[to..].find("</section>").map(|c| {
                    let e = to + c + "</section>".len();
                    text[e..]
                        .find('\n')
                        .map(|n| e + n + 1)
                        .unwrap_or(text.len())
                });
                match (others, section, close) {
                    (0, Some(s), Some(e)) => changes.push(Change {
                        from: s,
                        to: e,
                        insert: String::new(),
                    }),
                    _ => changes.push(Change {
                        from,
                        to,
                        insert: String::new(),
                    }),
                }
            }
        }
    }
    changes.sort_by_key(|c| (c.from, c.to));
    changes
}

/// An edit to the comments in a note's text. `who` signs a new comment or reply, at `now`
/// (`YYYY-MM-DD HH:MM`).
pub fn edit(kind: Kind, text: &str, op: &Op, who: &str, now: &str) -> Result<Edited> {
    edit_reserving(kind, text, op, who, now, &[])
}

/// `edit`, with labels a new comment must not take: those of a notebook's code cells, kept
/// outside the text (`cells`).
pub fn edit_reserving(
    kind: Kind,
    text: &str,
    op: &Op,
    who: &str,
    now: &str,
    reserved: &[String],
) -> Result<Edited> {
    let p = parse(kind, text);
    let at = |u: usize| byte_at(text, u).ok_or_else(|| format!("offset {u} is not in the note"));
    let need_who = || {
        if clean_name(who).is_empty() {
            Err("Ox does not know your name: set it in Git (git config user.name), or in the Git plugin's author settings".to_string())
        } else {
            Ok(())
        }
    };
    let def = |id: &str| {
        p.defs
            .iter()
            .find(|d| d.id == id)
            .ok_or_else(|| format!("No comment {id} in this note"))
    };
    match op {
        Op::Add {
            from,
            to,
            text: words,
            defs_at,
        } => {
            need_who()?;
            if words.trim().is_empty() {
                return Err("A comment needs some words".into());
            }
            let (from, to) = (at(*from.min(to))?, at(*from.max(to))?);
            let defs_at = defs_at.map(at).transpose()?;
            match kind {
                Kind::Markdown => {
                    add_markdown(text, &p, from, to, who, now, words, defs_at, reserved)
                }
                Kind::Html => add_html(text, &p, from, to, who, now, words),
            }
        }
        Op::Reply { id, text: words } => {
            need_who()?;
            if words.trim().is_empty() {
                return Err("A reply needs some words".into());
            }
            let d = def(id)?;
            Ok(Edited {
                changes: vec![reply_change(kind, text, d, who, now, words)],
                id: id.clone(),
            })
        }
        Op::Edit {
            id,
            reply,
            text: words,
        } => {
            if words.trim().is_empty() {
                return Err("A remark needs some words: resolve the thread to take it away".into());
            }
            let d = def(id)?;
            let span = d
                .remarks
                .get(reply.map(|r| r + 1).unwrap_or(0))
                .ok_or_else(|| format!("{id} has no such reply"))?;
            let lines = clean_text(words);
            let insert = match kind {
                Kind::Markdown => md_words(
                    &lines,
                    if reply.is_some() { "      " } else { "    " },
                    newline(text),
                ),
                Kind::Html => html_words(&lines),
            };
            Ok(Edited {
                changes: vec![Change {
                    from: span.text_from,
                    to: span.text_to,
                    insert,
                }],
                id: id.clone(),
            })
        }
        Op::Resolve { id } => {
            if !p.refs.iter().any(|r| &r.id == id) && !p.defs.iter().any(|d| &d.id == id) {
                return Err(format!("No comment {id} in this note"));
            }
            Ok(Edited {
                changes: resolve_changes(kind, text, &p, id),
                id: id.clone(),
            })
        }
    }
}

/// Apply changes (sorted, not overlapping) to a text.
pub fn apply(text: &str, changes: &[Change]) -> String {
    let mut sorted: Vec<&Change> = changes.iter().collect();
    sorted.sort_by_key(|c| (c.from, c.to));
    let mut out = String::with_capacity(text.len() + 64);
    let mut at = 0;
    for c in sorted {
        out.push_str(&text[at..c.from]);
        out.push_str(&c.insert);
        at = c.to;
    }
    out.push_str(&text[at..]);
    out
}

/// The changes in the editor's terms.
pub fn for_editor(text: &str, changes: &[Change]) -> Vec<EditorChange> {
    changes
        .iter()
        .map(|c| EditorChange {
            from: utf16_at(text, c.from),
            to: utf16_at(text, c.to),
            insert: c.insert.clone(),
        })
        .collect()
}

/// A note without its comments, for exports: every thread resolved.
pub fn strip(kind: Kind, text: &str) -> String {
    let p = parse(kind, text);
    if p.refs.is_empty() && p.defs.is_empty() {
        return text.to_string();
    }
    let mut ids: Vec<&str> = p.refs.iter().map(|r| r.id.as_str()).collect();
    ids.extend(p.defs.iter().map(|d| d.id.as_str()));
    ids.sort();
    ids.dedup();
    let mut changes: Vec<Change> = vec![];
    if kind == Kind::Html {
        // The whole section at once.
        for r in &p.refs {
            changes.extend(resolve_changes(
                kind,
                text,
                &Parsed {
                    refs: vec![r.clone()],
                    defs: vec![],
                },
                &r.id,
            ));
        }
        if let (Some(o), Some(_)) = (text.find("<section class=\"comments\""), p.defs.first()) {
            let s = text[..o].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let e = text[o..]
                .find("</section>")
                .map(|c| {
                    let e = o + c + "</section>".len();
                    text[e..]
                        .find('\n')
                        .map(|n| e + n + 1)
                        .unwrap_or(text.len())
                })
                .unwrap_or(text.len());
            changes.push(Change {
                from: s,
                to: e,
                insert: String::new(),
            });
        }
    } else {
        // One at a time, as resolving each would: the blank lines between them come out right.
        let mut out = text.to_string();
        for id in ids {
            let p = parse(kind, &out);
            let c = resolve_changes(kind, &out, &p, id);
            out = apply(&out, &c);
        }
        return out;
    }
    apply(text, &changes)
}

// ---------------------------------------------------------------------------------------------
// In the vault.

/// The time a remark is signed with: now, to the minute, in the device's time zone.
pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

/// A thread in a note of the vault.
#[derive(Serialize, Clone, Debug)]
pub struct Listed {
    pub path: String,
    #[serde(flatten)]
    pub thread: Thread,
}

/// What kind of text a note's comments are in: a notebook's text view is Markdown.
pub fn kind_for(path: &str) -> Option<Kind> {
    if path.to_ascii_lowercase().ends_with(".ipynb") {
        Some(Kind::Markdown)
    } else {
        Kind::of(path)
    }
}

fn not_commentable(path: &str) -> crate::vault::Error {
    crate::vault::Error::Invalid(format!(
        "{path}: comments go in Markdown and HTML notes and notebooks"
    ))
}

fn invalid(e: String) -> crate::vault::Error {
    crate::vault::Error::Invalid(e)
}

/// The labels of a text's footnote comments.
fn footnote_ids(kind: Kind, text: &str) -> Vec<String> {
    let p = parse(kind, text);
    p.refs
        .into_iter()
        .map(|r| r.id)
        .chain(p.defs.into_iter().map(|d| d.id))
        .collect()
}

/// The labels of a note's threads on code: a notebook's code cells', or a paired note's (kept
/// in its outputs notebook). A new footnote comment must not take one.
pub fn code_ids(v: &Vault, path: &str) -> Vec<String> {
    v.outputs_notebook(path)
        .map(|(_, nb)| cells::ids(&nb))
        .unwrap_or_default()
}

/// A paired note's (or a `.qmd`'s) language, when it runs: the note's text read with its
/// notebook payload.
fn paired_language(doc: &crate::vault::ReadResult) -> Option<String> {
    let nb = doc.notebook.as_ref()?;
    nb.get("paired")?;
    Some(nb.get("language")?.as_str().unwrap_or("python").to_string())
}

/// A note's threads in its order: its footnotes', and its code's (a notebook's code cells, a
/// paired note's code blocks).
pub fn note_threads(v: &Vault, path: &str) -> crate::vault::Result<Vec<Thread>> {
    let kind = kind_for(path).ok_or_else(|| not_commentable(path))?;
    let doc = v.read(path)?;
    let footnotes = threads(kind, &doc.content);
    let code = if path.to_ascii_lowercase().ends_with(".ipynb") {
        v.outputs_notebook(path)
            .map(|(_, nb)| cells::in_view(&nb))
            .unwrap_or_default()
    } else if let Some(lang) = paired_language(&doc) {
        v.outputs_notebook(path)
            .map(|(_, nb)| cells::in_paired(&doc.content, &nb, &lang))
            .unwrap_or_default()
    } else {
        vec![]
    };
    Ok(cells::merged(footnotes, code))
}

/// Every thread in the vault's Markdown and HTML notes and notebooks, newest first. A paired
/// note's threads on code are listed with the note, not its outputs notebook.
pub fn all(v: &Vault) -> Vec<Listed> {
    let paths: Vec<(String, bool)> = v
        .index()
        .files
        .values()
        .filter(|e| kind_for(&e.path).is_some())
        // A paired note's outputs notebook: its threads are the note's.
        .filter(|e| e.note.as_ref().is_none_or(|n| n.paired.is_none()))
        .map(|e| {
            (
                e.path.clone(),
                e.path.to_ascii_lowercase().ends_with(".ipynb"),
            )
        })
        .collect();
    let mut out = vec![];
    for (path, notebook) in paths {
        let kind = kind_for(&path).unwrap();
        let Ok(text) = std::fs::read_to_string(v.root().join(&path)) else {
            continue;
        };
        let found = if notebook {
            let Ok(nb) = crate::notebook::Notebook::parse(&text) else {
                continue;
            };
            let view = nb.view().text;
            let footnotes = if may_have(kind, &view) {
                threads(kind, &view)
            } else {
                vec![]
            };
            cells::merged(footnotes, cells::in_view(&nb))
        } else {
            // A note that runs may have threads on its code, in its outputs notebook.
            let runs = kind == Kind::Markdown
                && (text.starts_with("---") && text.contains("jupyter:")
                    || path.to_ascii_lowercase().ends_with(".qmd"))
                && v.root().join(crate::notebook::sidecar_path(&path)).exists();
            if runs {
                note_threads(v, &path).unwrap_or_default()
            } else if may_have(kind, &text) {
                threads(kind, &text)
            } else {
                vec![]
            }
        };
        for t in found {
            out.push(Listed {
                path: path.clone(),
                thread: t,
            });
        }
    }
    out.sort_by(|a, b| {
        b.thread
            .latest()
            .cmp(a.thread.latest())
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.thread.line.cmp(&b.thread.line))
    });
    out
}

/// An edit to a note in the vault, through its save path (based on the version read, so a note
/// changed meanwhile is never overwritten). Returns the thread's label and the note's new hash.
pub fn edit_note(
    v: &Vault,
    path: &str,
    op: &Op,
    who: &str,
) -> crate::vault::Result<(String, String)> {
    let op = op.clone();
    edit_note_with(v, path, who, move |_| Ok(op))
}

/// Like `edit_note`, with the op made from the note's text as read (a quoted passage found in
/// it, say), so the edit is based on the very version it was worked out from.
pub fn edit_note_with(
    v: &Vault,
    path: &str,
    who: &str,
    op: impl FnOnce(&str) -> std::result::Result<Op, String>,
) -> crate::vault::Result<(String, String)> {
    let kind = kind_for(path).ok_or_else(|| not_commentable(path))?;
    let doc = v.read(path)?;
    let op = op(&doc.content).map_err(invalid)?;
    let reserved = code_ids(v, path);
    let e = edit_reserving(kind, &doc.content, &op, who, &now(), &reserved).map_err(invalid)?;
    let text = apply(&doc.content, &e.changes);
    let w = v.write(path, &text, Some(&doc.hash), false)?;
    Ok((e.id, w.hash))
}

/// Where a note's threads on code go: a new one on the cell `key` (a notebook's) or on the
/// note's `block`th code block (a paired note's, counted from 0); the other edits find their
/// thread by its label. The notebook (or the paired note's outputs notebook, brought up to date
/// with the note first) is changed in place. Returns the thread's label.
pub fn edit_cell(
    v: &Vault,
    path: &str,
    key: Option<&str>,
    block: Option<usize>,
    op: &cells::CellOp,
    who: &str,
) -> crate::vault::Result<String> {
    let doc = v.read(path)?;
    let reserved = footnote_ids(Kind::Markdown, &doc.content);
    let mut out: std::result::Result<String, String> = Err(String::new());
    if path.to_ascii_lowercase().ends_with(".ipynb") {
        v.update_notebook(path, |nb| {
            out = cells::edit(nb, key, op, who, &now(), &reserved);
            out.is_ok()
        })?;
        return out.map_err(invalid);
    }
    if paired_language(&doc).is_none() {
        return Err(invalid(format!(
            "{path} does not run, so its code blocks take no comments: comment on its text"
        )));
    }
    let side = crate::notebook::sidecar_path(path);
    let key = match (op, block) {
        (cells::CellOp::Add { .. }, Some(b)) => {
            // The outputs notebook up to date with the note, so the block has its cell.
            let fm = crate::parse::find_frontmatter(&doc.content)
                .and_then(|(ys, ye, _, _)| crate::parse::parse_yaml(&doc.content[ys..ye]).ok());
            let nk = crate::notebook::note_kernel(path, fm.as_ref(), Some(&doc.content))
                .ok_or_else(|| invalid(format!("{path} does not run")))?;
            let k = v.kernel_for(&nk);
            let (_, keys) = v
                .sync_sidecar(path, &doc.content, k.as_ref(), None, None)
                .map_err(|e| match e {
                    crate::vault::Error::Ask(_, m) => invalid(format!(
                        "{m} Comments on the code are kept there: run the note to settle it first."
                    )),
                    e => e,
                })?;
            Some(
                keys.get(b)
                    .cloned()
                    .ok_or_else(|| invalid(format!("{path} has no code block {}", b + 1)))?,
            )
        }
        (cells::CellOp::Add { .. }, None) => key.map(str::to_string),
        _ => None,
    };
    if !v.root().join(&side).exists() {
        let id = match op {
            cells::CellOp::Reply { id, .. }
            | cells::CellOp::Edit { id, .. }
            | cells::CellOp::Resolve { id } => id.as_str(),
            cells::CellOp::Add { .. } => "the comment",
        };
        return Err(invalid(format!("No comment {id} in {path}")));
    }
    v.update_notebook(&side, |nb| {
        out = cells::edit(nb, key.as_deref(), op, who, &now(), &reserved);
        if out.is_ok() {
            // Ox's own change: not taken for an edit made outside Ox.
            nb.seal();
        }
        out.is_ok()
    })?;
    out.map_err(invalid)
}

/// An agent's comment on a passage it quotes (the `nth` time it occurs): a footnote on text,
/// or a thread in the metadata when the passage is code (a notebook's code cell, a paired
/// note's code block). Returns the thread's label.
pub fn add_quoted(
    v: &Vault,
    path: &str,
    quote: &str,
    nth: usize,
    text: &str,
    who: &str,
) -> crate::vault::Result<String> {
    kind_for(path).ok_or_else(|| not_commentable(path))?;
    let doc = v.read(path)?;
    let missing = || {
        invalid(format!(
            "the passage {quote:?} is not in {path}{}: quote it exactly as written",
            if nth > 0 {
                format!(" {} times", nth + 1)
            } else {
                String::new()
            }
        ))
    };
    let b = if quote.is_empty() {
        None
    } else {
        doc.content.match_indices(quote).nth(nth).map(|(b, _)| b)
    }
    .ok_or_else(missing)?;
    let line = line_of(&doc.content, b);
    let add = |defs_at: Option<usize>| {
        let text = text.to_string();
        let quote = quote.to_string();
        edit_note_with(v, path, who, move |content| {
            let (from, to) = find_quote(content, &quote, nth).ok_or_else(|| {
                format!("the passage {quote:?} is no longer in {path}: read it again")
            })?;
            Ok(Op::Add {
                from,
                to,
                text,
                defs_at,
            })
        })
        .map(|(id, _)| id)
    };
    // On the code: a thread on the quoted words, at the line (of the code) they start on.
    let with_line = |l: usize| cells::CellOp::Add {
        line: l,
        anchor: Some(quote.to_string()),
        text: text.to_string(),
    };
    if path.to_ascii_lowercase().ends_with(".ipynb") {
        let nb = v
            .outputs_notebook(path)
            .map(|(_, nb)| nb)
            .ok_or_else(|| invalid(format!("{path} cannot be read as a notebook")))?;
        let view = nb.view();
        let i = view
            .cells
            .iter()
            .rposition(|c| c.start as usize <= line)
            .unwrap_or(0);
        let sp = &view.cells[i];
        let next = view.cells.get(i + 1).map(|n| n.start as usize);
        return match sp.kind {
            crate::notebook::CellKind::Markdown => {
                // The definition at the end of the cell: the line before the blank line that
                // ends it, unless it is the last cell.
                let defs_at = next.map(|n| {
                    let ends: Vec<usize> = doc
                        .content
                        .split_inclusive('\n')
                        .scan(0, |at, l| {
                            *at += l.len();
                            Some(*at)
                        })
                        .collect();
                    let last = n.saturating_sub(2).max(sp.start as usize);
                    let end = ends.get(last).map(|e| e - 1).unwrap_or(doc.content.len());
                    utf16_at(&doc.content, end)
                });
                add(defs_at)
            }
            crate::notebook::CellKind::Code => {
                let code_lines = next
                    .map(|n| n.saturating_sub(2))
                    .unwrap_or_else(|| doc.content.split('\n').count().saturating_sub(1));
                if line <= sp.start as usize || line >= code_lines {
                    return Err(invalid("quote the code itself, not its fences".into()));
                }
                let key = sp.key.clone().unwrap_or_default();
                edit_cell(
                    v,
                    path,
                    Some(&key),
                    None,
                    &with_line(line - sp.start as usize - 1),
                    who,
                )
            }
            crate::notebook::CellKind::Raw => Err(invalid(
                "that passage is in a raw cell, which takes no comments".into(),
            )),
        };
    }
    if let Some(lang) = paired_language(&doc) {
        let blocks: Vec<_> = crate::notebook::md_cells(&doc.content, &lang)
            .into_iter()
            .filter(|c| c.kind == crate::notebook::CellKind::Code)
            .collect();
        if let Some((bi, blk)) = blocks
            .iter()
            .enumerate()
            .find(|(_, c)| (c.start as usize) <= line && line <= c.end as usize)
        {
            if line == blk.start as usize || line == blk.end as usize {
                return Err(invalid("quote the code itself, not its fences".into()));
            }
            return edit_cell(
                v,
                path,
                None,
                Some(bi),
                &with_line(line - blk.start as usize - 1),
                who,
            );
        }
    }
    add(None)
}

/// An agent's reply, edit or resolve: on a thread in the text, or on code.
pub fn edit_any(v: &Vault, path: &str, op: &Op, who: &str) -> crate::vault::Result<String> {
    let id = match op {
        Op::Reply { id, .. } | Op::Edit { id, .. } | Op::Resolve { id } => id,
        Op::Add { .. } => return edit_note(v, path, op, who).map(|(id, _)| id),
    };
    if !code_ids(v, path).contains(id) {
        return edit_note(v, path, op, who).map(|(id, _)| id);
    }
    let cop = match op.clone() {
        Op::Reply { id, text } => cells::CellOp::Reply { id, text },
        Op::Edit { id, reply, text } => cells::CellOp::Edit { id, reply, text },
        Op::Resolve { id } => cells::CellOp::Resolve { id },
        Op::Add { .. } => unreachable!(),
    };
    edit_cell(v, path, None, None, &cop, who)
}

/// Whether agents may resolve threads (`[plugins.comments] agents_resolve`; off unless set).
pub fn agents_resolve(v: &Vault) -> bool {
    v.config()
        .plugins
        .get("comments")
        .and_then(|p| p.get("agents_resolve"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

/// A UTF-16 offset of a quoted passage: the nth time it occurs (from 0), for agents that quote
/// what they comment on.
pub fn find_quote(text: &str, quote: &str, nth: usize) -> Option<(usize, usize)> {
    if quote.is_empty() {
        return None;
    }
    let b = text.match_indices(quote).nth(nth)?.0;
    Some((utf16_at(text, b), utf16_at(text, b + quote.len())))
}

pub mod cells;

#[cfg(test)]
mod tests;
