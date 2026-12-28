//! Parsers for Markdown and HTML notes.
//!
//! The parser extracts what the index needs: frontmatter, headings, links (with byte ranges so
//! renames can rewrite them in place), tags and block IDs. It is a line scanner, not a full
//! CommonMark parser: it skips frontmatter, fenced code, math blocks, `%%comments%%`, inline
//! code and inline math, which is where false positives would come from.

use serde::Serialize;
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    /// The heading's text, without a trailing attribute block (`{#sec-results}`).
    pub text: String,
    /// Zero-based line number.
    pub line: u32,
    /// The id from its attribute block, `## Results {#sec-results}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    /// `[[target#subpath|alias]]`
    Wiki,
    /// `[alias](target#subpath)`
    Markdown,
    /// Quarto's `{{< include part.qmd >}}` and `{{< embed nb.ipynb#label >}}`: a path relative to
    /// the note, or to the Quarto project's folder when it starts with `/` (pandoc.rs).
    Include,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub kind: LinkKind,
    pub embed: bool,
    /// Link target as written, decoded (percent-decoding for Markdown links, `\|` for wiki
    /// links). Empty for links to the note itself (`[[#heading]]`).
    pub target: String,
    /// `#heading` or `#^block`, including the leading `#`.
    pub subpath: Option<String>,
    pub alias: Option<String>,
    pub line: u32,
    /// Byte range of the whole link.
    pub start: usize,
    pub end: usize,
    /// Byte range of the raw target text inside the link (what a rename rewrites).
    pub target_start: usize,
    pub target_end: usize,
    /// For Markdown links: the target was wrapped in `<…>`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub angle: bool,
    /// For a link in the frontmatter: the top-level key it is under, which is its type
    /// (`related: "[[Note]]"`). None in the body.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct BlockId {
    pub id: String,
    pub line: u32,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct ParsedNote {
    pub frontmatter: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frontmatter_error: Option<String>,
    /// Byte range of the YAML text (without delimiters).
    #[serde(skip)]
    pub frontmatter_range: Option<(usize, usize)>,
    pub title: Option<String>,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
    pub headings: Vec<Heading>,
    pub links: Vec<Link>,
    pub blocks: Vec<BlockId>,
    /// Tasks and the list items nested under them.
    #[serde(skip)]
    pub items: Vec<crate::tasks::ListItem>,
    /// Dataview-style inline fields: `key:: value` lines and `[key:: value]` outside tasks.
    #[serde(skip)]
    pub fields: Vec<(String, String)>,
    /// Every inline `#tag` with where it is: (line, byte column of `#`, tag).
    #[serde(skip)]
    pub tag_spans: Vec<(u32, u32, String)>,
    /// A notebook that holds a note's outputs (a sidecar): the note's file name beside it.
    #[serde(skip)]
    pub paired: Option<String>,
    /// Pandoc citations (`[@key]`): each cited key, with where its `@key` is.
    #[serde(skip)]
    pub cites: Vec<CiteSpan>,
    /// Quarto's cross-reference labels: `{#fig-growth}`, `#| label: tbl-x`, `{#sec-intro}`…
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<crate::pandoc::Label>,
    /// Each heading's section, in order, with its own metadata if it has any (sections.rs).
    #[serde(skip)]
    pub sections: Vec<crate::sections::Section>,
    /// List items that may be events, for the calendar (events.rs).
    #[serde(skip)]
    pub events: Vec<ListEvent>,
    /// Lines of `meta` blocks that are not right under a heading.
    #[serde(skip)]
    pub stray_meta: Vec<u32>,
    /// Flashcards (P24, flashcards/format.rs), and what is wrong with those that are not.
    #[serde(skip)]
    pub flashcards: Vec<crate::flashcards::format::Card>,
    #[serde(skip)]
    pub flashcard_problems: Vec<crate::flashcards::format::Problem>,
}

/// One key cited in a note: `@key` at bytes `start..end`, on a zero-based line.
#[derive(Clone, Debug, PartialEq)]
pub struct CiteSpan {
    pub key: String,
    pub line: u32,
    pub start: usize,
    pub end: usize,
}

/// The keys a note cites, with their lines (for the index and backlinks).
pub fn cite_spans(text: &str) -> Vec<CiteSpan> {
    let mut out = Vec::new();
    let mut line = 0u32;
    let mut at = 0usize;
    for g in crate::cite::scan(text) {
        for it in g.items {
            line += text[at..it.key_start].matches('\n').count() as u32;
            at = it.key_start;
            out.push(CiteSpan {
                key: it.key,
                line,
                start: it.key_start,
                end: it.key_end,
            });
        }
    }
    out
}

static INLINE_FIELD_LINE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"^\s*(?:[-*+]\s+)?([A-Za-z][\w -]*?)::\s*(.*?)\s*$").unwrap()
});
static INLINE_FIELD: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"[\[(]([A-Za-z][\w-]*)::\s*([^\])]*?)\s*[\])]").unwrap());

/// A list item without a checkbox that has an event's fields.
#[derive(Clone, Debug, PartialEq)]
pub struct ListEvent {
    pub line: u32,
    pub raw: String,
    /// The line of the task it is right under.
    pub task: Option<u32>,
}

/// Split text into lines, yielding `(line_number, byte_offset, line_without_eol)`.
/// A trailing newline yields a final empty line, as in CodeMirror.
pub(crate) fn lines_with_offsets(text: &str) -> impl Iterator<Item = (u32, usize, &str)> {
    let mut offset = 0usize;
    let mut n = 0u32;
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        let rest = &text[offset..];
        let (line, next) = match rest.find('\n') {
            Some(i) => (&rest[..i], Some(offset + i + 1)),
            None => (rest, None),
        };
        let item = (n, offset, line.strip_suffix('\r').unwrap_or(line));
        n += 1;
        match next {
            Some(o) => offset = o,
            None => done = true,
        }
        Some(item)
    })
}

/// Find YAML frontmatter at the start of a Markdown document.
/// Returns `(yaml_start, yaml_end, body_start, lines_consumed)`.
pub fn find_frontmatter(text: &str) -> Option<(usize, usize, usize, u32)> {
    let bom = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let mut lines = lines_with_offsets(&text[bom..]);
    let (_, _, first) = lines.next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let mut yaml_start = None;
    for (n, off, line) in lines {
        let off = off + bom;
        let ys = *yaml_start.get_or_insert(off);
        let t = line.trim_end();
        if t == "---" || t == "..." {
            let after = off + line.len();
            let body = if text[after..].starts_with("\r\n") {
                after + 2
            } else if text[after..].starts_with('\n') {
                after + 1
            } else {
                after
            };
            return Some((ys, off, body, n + 1));
        }
    }
    None
}

/// Parse YAML text into JSON. Keys that are not strings are stringified.
pub fn parse_yaml(yaml: &str) -> Result<Value, String> {
    if yaml.trim().is_empty() {
        return Ok(Value::Object(Default::default()));
    }
    let v: serde_yaml_ng::Value = serde_yaml_ng::from_str(yaml).map_err(|e| e.to_string())?;
    Ok(yaml_to_json(v))
}

fn yaml_to_json(v: serde_yaml_ng::Value) -> Value {
    use serde_yaml_ng::Value as Y;
    match v {
        Y::Null => Value::Null,
        Y::Bool(b) => Value::Bool(b),
        Y::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::from(i)
            } else if let Some(u) = n.as_u64() {
                Value::from(u)
            } else {
                n.as_f64()
                    .and_then(serde_json::Number::from_f64)
                    .map(Value::Number)
                    .unwrap_or(Value::Null)
            }
        }
        Y::String(s) => Value::String(s),
        Y::Sequence(s) => Value::Array(s.into_iter().map(yaml_to_json).collect()),
        Y::Mapping(m) => {
            let mut out = serde_json::Map::new();
            for (k, v) in m {
                let key = match k {
                    Y::String(s) => s,
                    other => match yaml_to_json(other) {
                        Value::String(s) => s,
                        v => v.to_string(),
                    },
                };
                out.insert(key, yaml_to_json(v));
            }
            Value::Object(out)
        }
        Y::Tagged(t) => yaml_to_json(t.value),
    }
}

/// Read a list-valued frontmatter key that may also be written as a single string.
fn string_list(fm: &Value, keys: &[&str], split_spaces: bool) -> Vec<String> {
    let mut out = Vec::new();
    for key in keys {
        match fm.get(*key) {
            Some(Value::Array(items)) => {
                for item in items {
                    match item {
                        Value::String(s) => out.push(s.trim().to_string()),
                        Value::Number(n) => out.push(n.to_string()),
                        _ => {}
                    }
                }
            }
            Some(Value::String(s)) => {
                for part in s.split(',') {
                    if split_spaces {
                        out.extend(part.split_whitespace().map(str::to_string));
                    } else if !part.trim().is_empty() {
                        out.push(part.trim().to_string());
                    }
                }
            }
            _ => {}
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

fn apply_frontmatter(note: &mut ParsedNote, yaml: &str) {
    match parse_yaml(yaml) {
        Ok(fm) => {
            note.aliases = string_list(&fm, &["aliases", "alias"], false);
            for tag in string_list(&fm, &["tags", "tag"], true) {
                let tag = tag.trim_start_matches('#').to_string();
                if !tag.is_empty() && !note.tags.contains(&tag) {
                    note.tags.push(tag);
                }
            }
            if let Some(Value::String(t)) = fm.get("title") {
                note.title = Some(t.clone());
            } else if let (Some(Value::String(_)), Some(Value::String(_)), Some(Value::String(l))) =
                (fm.get("id"), fm.get("kind"), fm.get("label"))
            {
                // A logbook's record names itself by its label (its file is named by its ID).
                note.title = Some(l.clone());
            }
            note.frontmatter = Some(fm);
        }
        Err(e) => note.frontmatter_error = Some(e),
    }
}

/// The top-level key a frontmatter line starts, if it starts one: `related:` → `related`.
fn top_key(line: &str) -> Option<String> {
    if line.starts_with([' ', '\t', '-', '#']) {
        return None;
    }
    let (k, _) = line.split_once(':')?;
    let k = k.trim().trim_matches(['"', '\'']);
    (!k.is_empty()).then(|| k.to_string())
}

/// Wikilinks in the frontmatter (`text[ys..ye]`), as Obsidian counts them: `key: "[[Note]]"`
/// and lists of them. Each carries the top-level key it is under as its `key`.
fn frontmatter_links(note: &mut ParsedNote, text: &str, ys: usize, ye: usize) {
    let first = text[..ys].matches('\n').count() as u32;
    let mut key: Option<String> = None;
    for (n, off, line) in lines_with_offsets(&text[ys..ye]) {
        if line.trim_start().starts_with('#') {
            continue;
        }
        if let Some(k) = top_key(line) {
            key = Some(k);
        }
        let Some(k) = &key else { continue };
        let mut i = 0;
        while let Some(p) = line[i..].find("[[") {
            let at = i + p;
            let embed = at > 0 && line.as_bytes()[at - 1] == b'!';
            let start = if embed { at - 1 } else { at };
            match scan_wikilink(note, line, ys + off, first + n, start, at, embed) {
                Some(next) => {
                    if let Some(l) = note.links.last_mut() {
                        l.key = Some(k.clone());
                    }
                    i = next;
                }
                None => i = at + 2,
            }
        }
    }
}

/// Leading container prefix of a line: indentation, blockquote markers and list markers.
fn strip_container_prefix(line: &str) -> &str {
    let mut s = line.trim_start();
    loop {
        if let Some(rest) = s.strip_prefix('>') {
            s = rest.trim_start();
            continue;
        }
        break;
    }
    s
}

fn fence_open(line: &str) -> Option<(u8, usize)> {
    let s = strip_container_prefix(line);
    let s = s
        .strip_prefix("- ")
        .or_else(|| s.strip_prefix("* "))
        .or_else(|| s.strip_prefix("+ "))
        .unwrap_or(s)
        .trim_start();
    let c = *s.as_bytes().first()?;
    if c != b'`' && c != b'~' {
        return None;
    }
    let n = s.bytes().take_while(|&b| b == c).count();
    if n < 3 {
        return None;
    }
    if c == b'`' && s[n..].contains('`') {
        return None;
    }
    Some((c, n))
}

fn fence_close(line: &str, c: u8, len: usize) -> bool {
    let s = strip_container_prefix(line);
    let n = s.bytes().take_while(|&b| b == c).count();
    n >= len && s[n..].trim().is_empty()
}

fn atx_heading(line: &str) -> Option<(u8, &str)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let s = &line[indent..];
    let level = s.bytes().take_while(|&b| b == b'#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let rest = &s[level..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let mut text = rest.trim();
    // Closing sequence of #s, if separated by a space.
    let trimmed = text.trim_end_matches('#');
    if trimmed.len() != text.len() && (trimmed.is_empty() || trimmed.ends_with(' ')) {
        text = trimmed.trim_end();
    }
    Some((level as u8, text))
}

fn is_paragraph_line(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() || line.starts_with("    ") || line.starts_with('\t') {
        return false;
    }
    let first = t.as_bytes()[0];
    if matches!(first, b'#' | b'>' | b'|' | b'<') {
        return false;
    }
    if (t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ")) || t == "-" || t == "*" {
        return false;
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    !(digits > 0 && matches!(t.as_bytes().get(digits), Some(b'.') | Some(b')')))
}

static BLOCK_ID: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"(?:^|\s)\^([A-Za-z0-9][A-Za-z0-9-]*)\s*$").unwrap());

fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/') || (c as u32) >= 0x1F000
}

pub fn percent_decode(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let (h, l) = (bytes.get(i + 1).copied(), bytes.get(i + 2).copied());
            if let (Some(h), Some(l)) = (h, l)
                && h.is_ascii_hexdigit()
                && l.is_ascii_hexdigit()
            {
                let hex = [h, l];
                out.push(u8::from_str_radix(std::str::from_utf8(&hex).unwrap(), 16).unwrap());
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// Encode a path for use as a Markdown link target.
pub fn percent_encode_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '%' => out.push_str("%25"),
            '#' => out.push_str("%23"),
            '^' => out.push_str("%5E"),
            _ => out.push(c),
        }
    }
    out
}

fn has_scheme(url: &str) -> bool {
    let Some(colon) = url.find(':') else {
        return false;
    };
    let scheme = &url[..colon];
    !scheme.is_empty()
        && scheme.len() > 1 // `C:\…` drive letters are not schemes
        && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

struct InlineState {
    in_comment: bool,
}

/// Scan one line of Markdown text for inline elements.
fn scan_inline(note: &mut ParsedNote, line: &str, base: usize, line_no: u32, st: &mut InlineState) {
    let b = line.as_bytes();
    let mut i = 0usize;
    if st.in_comment {
        match line.find("%%") {
            Some(p) => {
                st.in_comment = false;
                i = p + 2;
            }
            None => return,
        }
    }
    while i < b.len() {
        let c = b[i];
        match c {
            b'\\' => {
                i += 2;
                continue;
            }
            b'`' => {
                let n = b[i..].iter().take_while(|&&x| x == b'`').count();
                let fence = &line[i..i + n];
                let mut j = i + n;
                let mut closed = None;
                while let Some(p) = line[j..].find(fence) {
                    let at = j + p;
                    let run = b[at..].iter().take_while(|&&x| x == b'`').count();
                    if run == n {
                        closed = Some(at + n);
                        break;
                    }
                    j = at + run;
                }
                i = closed.unwrap_or(i + n);
                continue;
            }
            b'$' => {
                // Inline math: $x$ with no space after the opening and before the closing $.
                let dbl = b.get(i + 1) == Some(&b'$');
                let open = if dbl { 2 } else { 1 };
                let start = i + open;
                if start < b.len() && !b[start].is_ascii_whitespace() {
                    let delim = if dbl { "$$" } else { "$" };
                    let mut j = start;
                    let mut end = None;
                    while let Some(p) = line[j..].find(delim) {
                        let at = j + p;
                        if at > start && b[at - 1] != b'\\' && !b[at - 1].is_ascii_whitespace() {
                            end = Some(at + open);
                            break;
                        }
                        j = at + 1;
                    }
                    if let Some(e) = end {
                        i = e;
                        continue;
                    }
                }
                i += open;
                continue;
            }
            b'<' if b
                .get(i + 1)
                .is_some_and(|n| n.is_ascii_alphabetic() || *n == b'/' || *n == b'!') =>
            {
                // Inline HTML tag: attributes are not tags or links.
                match line[i..].find('>') {
                    Some(p) => i += p + 1,
                    None => i += 1,
                }
                continue;
            }
            b'{' => {
                // A shortcode: `include` and `embed` are links; the others are skipped.
                if line[i..].starts_with("{{<") && !(i > 0 && b[i - 1] == b'{') {
                    if let Some(sc) = crate::pandoc::shortcodes(&line[i..])
                        .into_iter()
                        .next()
                        .filter(|sc| sc.start == 0)
                    {
                        if matches!(sc.name.as_str(), "include" | "embed")
                            && sc.arg_end > sc.arg_start
                        {
                            let raw = &line[i + sc.arg_start..i + sc.arg_end];
                            let (target, subpath) = match raw.find('#') {
                                Some(h) => (&raw[..h], Some(raw[h..].to_string())),
                                None => (raw, None),
                            };
                            note.links.push(Link {
                                kind: LinkKind::Include,
                                embed: true,
                                target: target.to_string(),
                                subpath,
                                alias: None,
                                line: line_no,
                                start: base + i,
                                end: base + i + sc.end,
                                // The span covers the whole argument, `#subpath` included;
                                // `angle` says it was quoted.
                                target_start: base + i + sc.arg_start,
                                target_end: base + i + sc.arg_end,
                                angle: sc.arg_start > 0
                                    && matches!(b.get(i + sc.arg_start - 1), Some(b'"' | b'\'')),
                                key: None,
                            });
                        }
                        i += sc.end;
                        continue;
                    }
                } else if let Some(close) = line[i..].find('}')
                    && crate::pandoc::parse_attrs(&line[i + 1..i + close]).is_some()
                {
                    // An attribute block, `{.class #id}`: its `#id` is not a tag.
                    i += close + 1;
                    continue;
                }
                i += 1;
                continue;
            }
            b'%' if b.get(i + 1) == Some(&b'%') => match line[i + 2..].find("%%") {
                Some(p) => {
                    i = i + 2 + p + 2;
                    continue;
                }
                None => {
                    st.in_comment = true;
                    return;
                }
            },
            b'!' | b'[' => {
                let embed = c == b'!';
                let at = if embed { i + 1 } else { i };
                if b.get(at) != Some(&b'[') {
                    i += 1;
                    continue;
                }
                if b.get(at + 1) == Some(&b'[') {
                    if let Some(consumed) = scan_wikilink(note, line, base, line_no, i, at, embed) {
                        i = consumed;
                        continue;
                    }
                    i = at + 2;
                    continue;
                }
                if let Some(consumed) = scan_mdlink(note, line, base, line_no, i, at, embed) {
                    i = consumed;
                    continue;
                }
                i = at + 1;
                continue;
            }
            b'#' => {
                let prev_ok = i == 0 || {
                    let prev = line[..i].chars().next_back().unwrap();
                    prev.is_whitespace() || matches!(prev, '(' | ',' | ';')
                };
                if prev_ok {
                    let rest = &line[i + 1..];
                    let len: usize = rest
                        .chars()
                        .take_while(|&ch| is_tag_char(ch))
                        .map(char::len_utf8)
                        .sum();
                    let tag = rest[..len].trim_end_matches('/');
                    if !tag.is_empty()
                        && tag
                            .chars()
                            .any(|ch| !ch.is_ascii_digit() && ch != '/' && ch != '-' && ch != '_')
                    {
                        let tag = tag.to_string();
                        note.tag_spans.push((line_no, i as u32, tag.clone()));
                        if !note.tags.contains(&tag) {
                            note.tags.push(tag);
                        }
                    }
                    i += 1 + len;
                    continue;
                }
                i += 1;
                continue;
            }
            _ => {}
        }
        // Advance by one UTF-8 character.
        i += line[i..].chars().next().map_or(1, char::len_utf8);
    }
}

fn scan_wikilink(
    note: &mut ParsedNote,
    line: &str,
    base: usize,
    line_no: u32,
    start: usize,
    at: usize,
    embed: bool,
) -> Option<usize> {
    let inner_start = at + 2;
    let close = line[inner_start..].find("]]")? + inner_start;
    let inner = &line[inner_start..close];
    if inner.contains("[[") {
        return None;
    }
    // Alias separator: the first `|` (or `\|` inside tables).
    let (target_part, alias) = match inner.find('|') {
        Some(p) => {
            let left = &inner[..p];
            let left = left.strip_suffix('\\').unwrap_or(left);
            (left, Some(inner[p + 1..].to_string()))
        }
        None => (inner, None),
    };
    let (target_raw, subpath) = match target_part.find('#') {
        Some(p) => (&target_part[..p], Some(target_part[p..].to_string())),
        None => (target_part, None),
    };
    let target_start = base + inner_start;
    note.links.push(Link {
        kind: LinkKind::Wiki,
        embed,
        target: target_raw.trim().to_string(),
        subpath,
        alias,
        line: line_no,
        start: base + start,
        end: base + close + 2,
        target_start,
        target_end: target_start + target_raw.len(),
        angle: false,
        key: None,
    });
    Some(close + 2)
}

fn scan_mdlink(
    note: &mut ParsedNote,
    line: &str,
    base: usize,
    line_no: u32,
    start: usize,
    at: usize,
    embed: bool,
) -> Option<usize> {
    let b = line.as_bytes();
    // Find the matching `]`, allowing balanced nested brackets.
    let mut depth = 0i32;
    let mut j = at;
    let mut close = None;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 1,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(j);
                    break;
                }
            }
            _ => {}
        }
        j += 1;
    }
    let close = close?;
    if b.get(close + 1) != Some(&b'(') {
        return None;
    }
    let url_start = close + 2;
    let mut k = url_start;
    let mut paren = 1i32;
    let mut in_angle = false;
    while k < b.len() {
        match b[k] {
            b'\\' => k += 1,
            b'<' if k == url_start => in_angle = true,
            b'>' if in_angle => in_angle = false,
            b'(' if !in_angle => paren += 1,
            b')' if !in_angle => {
                paren -= 1;
                if paren == 0 {
                    break;
                }
            }
            _ => {}
        }
        k += 1;
    }
    if k >= b.len() {
        return None;
    }
    let dest_all = &line[url_start..k];
    let leading_ws = dest_all.len() - dest_all.trim_start().len();
    let dest_trim = dest_all.trim_start();
    let (raw, raw_off, angle) = if let Some(rest) = dest_trim.strip_prefix('<') {
        let e = rest.find('>')?;
        (&rest[..e], url_start + leading_ws + 1, true)
    } else {
        let e = dest_trim
            .find(|c: char| c.is_whitespace())
            .unwrap_or(dest_trim.len());
        (&dest_trim[..e], url_start + leading_ws, false)
    };
    let end = k + 1;
    if raw.is_empty() || has_scheme(raw) || raw.starts_with("//") {
        return Some(end);
    }
    let (path_raw, subpath) = match raw.find('#') {
        Some(p) => (&raw[..p], Some(percent_decode(&raw[p..]))),
        None => (raw, None),
    };
    let alias = line[at + 1..close].to_string();
    note.links.push(Link {
        kind: LinkKind::Markdown,
        embed,
        target: percent_decode(path_raw),
        subpath,
        alias: Some(alias),
        line: line_no,
        start: base + start,
        end: base + end,
        target_start: base + raw_off,
        target_end: base + raw_off + path_raw.len(),
        angle,
        key: None,
    });
    Some(end)
}

/// Parse a Markdown note.
/// Record a cross-reference label, if `id` is one (`fig-…`, `tbl-…`, `sec-…`; pandoc.rs).
fn label(note: &mut ParsedNote, id: &str, caption: Option<String>, line: u32) -> Option<usize> {
    let kind = crate::pandoc::crossref_kind(id)?;
    note.labels.push(crate::pandoc::Label {
        id: id.to_string(),
        kind: kind.to_string(),
        number: 0,
        caption: caption.filter(|c| !c.is_empty()),
        line,
    });
    Some(note.labels.len() - 1)
}

/// What follows a code fence's backticks or tildes: ```` ```{python} ```` → `{python}`.
fn fence_info(line: &str, c: u8, len: usize) -> &str {
    let run = String::from_utf8(vec![c; len]).unwrap_or_default();
    line.find(&run).map_or("", |p| line[p + len..].trim())
}

/// A Quarto cell option, `#| key: value`, inside a braced code cell.
fn cell_option(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start().strip_prefix("#|")?;
    let (k, v) = rest.split_once(':')?;
    Some((k.trim(), v.trim().trim_matches(['"', '\''])))
}

static IMAGE_ATTRS: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"!\[([^\]]*)\]\([^)]*\)\{([^}]*)\}").unwrap());

/// A code cell being read: where it opened, and its `#| label` and caption.
struct Cell {
    line: u32,
    braced: bool,
    label: Option<String>,
    caption: Option<String>,
}

/// A section's `meta` block, read: its YAML (`text[ys..ye]`) as the last section's metadata, and
/// its tags and links as the note's.
fn section_meta(note: &mut ParsedNote, text: &str, block: (u32, u32), ys: usize, ye: usize) {
    let read = parse_yaml(&text[ys..ye]);
    if let Ok(v) = &read {
        for tag in string_list(v, &["tags", "tag"], true) {
            let tag = tag.trim_start_matches('#').to_string();
            if !tag.is_empty() && !note.tags.contains(&tag) {
                note.tags.push(tag);
            }
        }
        frontmatter_links(note, text, ys, ye);
    }
    let Some(s) = note.sections.last_mut() else {
        return;
    };
    s.block = Some(block);
    s.yaml = Some((ys, ye));
    match read {
        Ok(v) => s.meta = Some(v),
        Err(e) => s.error = Some(e),
    }
}

/// Where each section ends, whether anything is written in it, and its heading's attributes.
fn finish_sections(
    note: &mut ParsedNote,
    own: &[u32],
    attrs: &[Vec<(String, String)>],
    total: u32,
) {
    let n = note.sections.len();
    // From the last to the first, so what is under a section is known before it.
    for i in (0..n).rev() {
        let level = note.sections[i].level;
        let mut text = own[i] > 0;
        let mut j = i + 1;
        while j < n && note.sections[j].level > level {
            text |= note.sections[j].has_text;
            // Skip what is under it: its end is known.
            let end = note.sections[j].end;
            j += 1;
            while j < n && note.sections[j].line < end {
                j += 1;
            }
        }
        let end = note.sections.get(j).map_or(total, |s| s.line);
        let s = &mut note.sections[i];
        s.end = end;
        s.has_text = text;
        s.meta = crate::sections::merge(s.meta.take(), &attrs[i]);
    }
}

pub fn parse_markdown(text: &str) -> ParsedNote {
    let mut note = ParsedNote::default();
    let mut skip_lines = 0u32;
    if let Some((ys, ye, _body, consumed)) = find_frontmatter(text) {
        note.frontmatter_range = Some((ys, ye));
        apply_frontmatter(&mut note, &text[ys..ye]);
        frontmatter_links(&mut note, text, ys, ye);
        skip_lines = consumed;
    }
    let mut fence: Option<(u8, usize)> = None;
    let mut cell: Option<Cell> = None;
    // Open fenced divs: the label each holds, and whether its caption came from its attributes.
    let mut divs: Vec<Option<(usize, bool)>> = Vec::new();
    let mut in_math = false;
    let mut st = InlineState { in_comment: false };
    let mut prev_paragraph: Option<(u32, usize, String)> = None;
    let mut lists = crate::tasks::ListTracker::default();
    // How many lines each heading has of its own that are not blank, for its section.
    let mut own: Vec<u32> = Vec::new();
    let mut attrs: Vec<Vec<(String, String)>> = Vec::new();
    // A section's `meta` block being read: where its first line is, and its YAML starts.
    let mut meta: Option<(u32, usize)> = None;
    let mut total = 0;
    for (n, off, line) in lines_with_offsets(text) {
        total = n + 1;
        if n < skip_lines {
            continue;
        }
        if meta.is_none()
            && !line.trim().is_empty()
            && let Some(c) = own.last_mut()
        {
            *c += 1;
        }
        if let Some((c, len)) = fence {
            if fence_close(line, c, len) {
                fence = None;
                if let Some((open, ys)) = meta.take() {
                    let ys = if ys == usize::MAX { off } else { ys };
                    section_meta(&mut note, text, (open, n), ys, off);
                }
                if let Some(Cell {
                    line,
                    label: Some(id),
                    caption,
                    ..
                }) = cell.take()
                {
                    label(&mut note, &id, caption, line);
                }
            } else if let Some((_, ys)) = meta.as_mut() {
                if *ys == usize::MAX {
                    *ys = off;
                }
            } else if let Some(cl) = cell.as_mut().filter(|c| c.braced)
                && let Some((k, v)) = cell_option(line)
            {
                match k {
                    "label" => cl.label = Some(v.to_string()),
                    "fig-cap" | "tbl-cap" | "lst-cap" => cl.caption = Some(v.to_string()),
                    _ => {}
                }
            }
            prev_paragraph = None;
            continue;
        }
        if in_math {
            if let Some(p) = line.find("$$") {
                in_math = false;
                // `$$ {#eq-energy}` names the equation.
                if let Some((0, a)) = crate::pandoc::trailing_attrs(line[p + 2..].trim_start())
                    && let Some(id) = a.id
                {
                    label(&mut note, &id, None, n);
                }
            }
            continue;
        }
        if st.in_comment {
            match line.find("%%") {
                Some(_) => {
                    // Handled by scan_inline, which resumes after the closing %%.
                }
                None => continue,
            }
        } else {
            if let Some(f) = fence_open(line) {
                fence = Some(f);
                let info = fence_info(line, f.0, f.1);
                if info == crate::sections::LANG {
                    let bare = line.trim_start_matches(' ').starts_with(f.0 as char)
                        && !line.starts_with("    ");
                    match own.last_mut() {
                        Some(c)
                            if bare
                                && *c == 1
                                && note.sections.last().is_some_and(|s| s.block.is_none()) =>
                        {
                            *c = 0;
                            meta = Some((n, usize::MAX));
                        }
                        _ => note.stray_meta.push(n),
                    }
                }
                cell = Some(Cell {
                    line: n,
                    braced: crate::pandoc::fence_braced(info),
                    label: None,
                    caption: None,
                });
                prev_paragraph = None;
                continue;
            }
            let t = strip_container_prefix(line);
            if let Some(rest) = t.strip_prefix("$$") {
                match rest.find("$$") {
                    None => in_math = true,
                    Some(p) => {
                        if let Some((0, a)) =
                            crate::pandoc::trailing_attrs(rest[p + 2..].trim_start())
                            && let Some(id) = a.id
                        {
                            label(&mut note, &id, None, n);
                        }
                    }
                }
                prev_paragraph = None;
                continue;
            }
            // Fenced divs: `::: {#fig-growth}` … `:::`.
            if let Some(d) = crate::pandoc::div_fence(line) {
                match d.attrs {
                    Some(a) => {
                        let cap = a.get("fig-cap").or(a.get("tbl-cap")).map(str::to_string);
                        let fixed = cap.is_some();
                        let at = a.id.as_deref().and_then(|id| label(&mut note, id, cap, n));
                        divs.push(at.map(|i| (i, fixed)));
                    }
                    None => {
                        divs.pop();
                    }
                }
                prev_paragraph = None;
                continue;
            }
            if let Some((level, htext)) = atx_heading(line) {
                lists.heading(htext);
                // `## Results {#sec-results .unnumbered}`: the attributes are not the text.
                let (text, id, kv) = match crate::pandoc::trailing_attrs(htext) {
                    Some((at, a)) => (&htext[..at], a.id, a.kv),
                    None => (htext, None, vec![]),
                };
                if let Some(c) = own.last_mut() {
                    *c -= 1;
                }
                own.push(0);
                attrs.push(kv);
                note.sections.push(crate::sections::Section {
                    line: n,
                    level,
                    title: text.to_string(),
                    raw: line.to_string(),
                    ..Default::default()
                });
                if let Some(id) = &id {
                    label(&mut note, id, Some(text.to_string()), n);
                }
                note.headings.push(Heading {
                    level,
                    text: text.to_string(),
                    line: n,
                    id,
                });
                scan_inline(&mut note, line, off, n, &mut st);
                prev_paragraph = None;
                continue;
            }
            // Setext headings: a paragraph line followed by === or ---.
            let tt = line.trim();
            if let Some((pn, _, ptext)) = &prev_paragraph
                && !tt.is_empty()
                && (tt.bytes().all(|c| c == b'=') || tt.bytes().all(|c| c == b'-'))
                && line.len() - line.trim_start().len() <= 3
            {
                let level = if tt.starts_with('=') { 1 } else { 2 };
                if let Some(c) = own.last_mut() {
                    *c = c.saturating_sub(2);
                }
                own.push(0);
                attrs.push(vec![]);
                note.sections.push(crate::sections::Section {
                    line: *pn,
                    level,
                    title: ptext.trim().to_string(),
                    raw: ptext.to_string(),
                    ..Default::default()
                });
                note.headings.push(Heading {
                    level,
                    text: ptext.trim().to_string(),
                    line: *pn,
                    id: None,
                });
                prev_paragraph = None;
                continue;
            }
        }
        if let Some(cap) = BLOCK_ID.captures(line) {
            note.blocks.push(BlockId {
                id: cap[1].to_string(),
                line: n,
            });
        }
        if !st.in_comment {
            lists.line(n, line);
            if line.contains("::") && crate::tasks::split_task_line(line).is_none() {
                if let Some(c) = INLINE_FIELD_LINE
                    .captures(line)
                    .filter(|c| !c[1].contains("  "))
                {
                    note.fields
                        .push((c[1].trim().to_string(), c[2].to_string()));
                } else {
                    for c in INLINE_FIELD.captures_iter(line) {
                        note.fields.push((c[1].to_string(), c[2].to_string()));
                    }
                }
            }
        }
        if !st.in_comment {
            // A figure's caption is its image's text: `![Growth](g.png){#fig-growth}`.
            if line.contains("](") && line.contains('{') {
                for c in IMAGE_ATTRS.captures_iter(line) {
                    if let Some(id) = crate::pandoc::parse_attrs(&c[2]).and_then(|a| a.id) {
                        label(&mut note, &id, Some(c[1].to_string()), n);
                    }
                }
            }
            // A table's caption line: `: Results {#tbl-results}`.
            let tt = line.trim_start();
            if let Some(cap) = tt.strip_prefix("Table:").or_else(|| tt.strip_prefix(':'))
                && cap.starts_with(' ')
                && let Some((at, a)) = crate::pandoc::trailing_attrs(cap)
                && let Some(id) = a.id
            {
                label(&mut note, &id, Some(cap[..at].trim().to_string()), n);
            }
        }
        scan_inline(&mut note, line, off, n, &mut st);
        prev_paragraph = if is_paragraph_line(line) {
            // The last paragraph of a figure's div is its caption.
            if let Some(Some((i, false))) = divs.last()
                && !line.trim_start().starts_with("![")
            {
                note.labels[*i].caption = Some(line.trim().to_string());
            }
            Some((n, off, line.to_string()))
        } else {
            None
        };
    }
    note.items = lists.items;
    note.events = lists.events;
    finish_sections(&mut note, &own, &attrs, total);
    crate::pandoc::number_labels(&mut note.labels);
    if text.contains("@") {
        note.cites = cite_spans(text);
    }
    (note.flashcards, note.flashcard_problems) = crate::flashcards::format::read(text);
    note
}

static HTML_FRONTMATTER: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r#"(?is)<script\b([^>]*)>(.*?)</script\s*>"#).unwrap());
static HTML_HEADING: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"(?is)<h([1-6])\b[^>]*>(.*?)</h[1-6]\s*>").unwrap());
static HTML_TITLE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"(?is)<title\b[^>]*>(.*?)</title\s*>").unwrap());
static HTML_TAG: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"(?s)<[^>]*>").unwrap());
static HTML_SKIP: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?is)<(script|style)\b[^>]*>.*?</(script|style)\s*>|<!--.*?-->").unwrap()
});

/// Decode the common HTML entities and numeric references.
pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let Some(semi) = rest[..rest.len().min(12)].find(';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..semi];
        let decoded = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn html_text(fragment: &str) -> String {
    let no_tags = HTML_TAG.replace_all(fragment, "");
    let decoded = decode_entities(&no_tags);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn line_of(text: &str, byte: usize) -> u32 {
    text.as_bytes()[..byte]
        .iter()
        .filter(|&&c| c == b'\n')
        .count() as u32
}

/// Parse an HTML note. Metadata lives in `<script type="application/yaml" id="frontmatter">`.
pub fn parse_html(text: &str) -> ParsedNote {
    let mut note = ParsedNote::default();
    for cap in HTML_FRONTMATTER.captures_iter(text) {
        let attrs = cap.get(1).unwrap().as_str().to_ascii_lowercase();
        let is_fm = attrs.contains("application/yaml")
            && (attrs.contains("id=\"frontmatter\"")
                || attrs.contains("id='frontmatter'")
                || attrs.contains("id=frontmatter"));
        if is_fm {
            let body = cap.get(2).unwrap();
            note.frontmatter_range = Some((body.start(), body.end()));
            apply_frontmatter(&mut note, body.as_str());
            frontmatter_links(&mut note, text, body.start(), body.end());
            break;
        }
    }
    // Blank out script, style and comments, keeping byte offsets, before looking for headings.
    let mut bytes = text.as_bytes().to_vec();
    for m in HTML_SKIP.find_iter(text) {
        for b in &mut bytes[m.start()..m.end()] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }
    // Whole UTF-8 sequences inside matches were replaced, so this cannot fail.
    let masked = String::from_utf8(bytes).unwrap_or_default();
    for cap in HTML_HEADING.captures_iter(&masked) {
        let level: u8 = cap[1].parse().unwrap_or(1);
        let whole = cap.get(0).unwrap();
        let htext = html_text(&cap[2]);
        if !htext.is_empty() {
            note.headings.push(Heading {
                level,
                text: htext,
                line: line_of(text, whole.start()),
                id: None,
            });
        }
    }
    if note.title.is_none()
        && let Some(cap) = HTML_TITLE.captures(&masked)
    {
        let t = html_text(&cap[1]);
        if !t.is_empty() {
            note.title = Some(t);
        }
    }
    if note.title.is_none() {
        note.title = note
            .headings
            .iter()
            .find(|h| h.level == 1)
            .map(|h| h.text.clone());
    }
    note
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ox_140_wikilinks_in_the_frontmatter_carry_their_key() {
        let text = "---\ntitle: \"[[Not a key]]\" is a title\nrelated: \"[[Alpha]]\"\n# a comment [[Skipped]]\nsources:\n  - \"[[Beta|the beta]]\"\n  - \"![[Gamma#Part]]\"\n---\nBody [[Delta]]\n";
        let n = parse_markdown(text);
        let got: Vec<(&str, Option<&str>, u32, bool)> = n
            .links
            .iter()
            .map(|l| (l.target.as_str(), l.key.as_deref(), l.line, l.embed))
            .collect();
        assert_eq!(
            got,
            [
                ("Not a key", Some("title"), 1, false),
                ("Alpha", Some("related"), 2, false),
                ("Beta", Some("sources"), 5, false),
                ("Gamma", Some("sources"), 6, true),
                ("Delta", None, 8, false),
            ]
        );
        let beta = &n.links[2];
        assert_eq!(&text[beta.target_start..beta.target_end], "Beta");
        assert_eq!(beta.alias.as_deref(), Some("the beta"));
        // HTML notes keep theirs in a script block.
        let html = "<html><head><script type=\"application/yaml\" id=\"frontmatter\">\nup: \"[[Index]]\"\n</script></head><body></body></html>";
        let h = parse_html(html);
        assert_eq!(h.links.len(), 1);
        assert_eq!(
            (
                h.links[0].target.as_str(),
                h.links[0].key.as_deref(),
                h.links[0].line
            ),
            ("Index", Some("up"), 1)
        );
    }

    #[test]
    fn frontmatter_and_tags() {
        let text = "---\ntags:\n  - daily\n  - lab/seminar\naliases: [Foo, Bar Baz]\ndate: 2026-11-26\n---\n# Title\nSome #todo/later/moving text and #123 not a tag, #cs101.\n";
        let n = parse_markdown(text);
        assert_eq!(n.aliases, vec!["Foo", "Bar Baz"]);
        assert_eq!(
            n.tags,
            vec!["daily", "lab/seminar", "todo/later/moving", "cs101"]
        );
        assert_eq!(
            n.headings,
            vec![Heading {
                level: 1,
                text: "Title".into(),
                line: 7,
                id: None,
            }]
        );
        assert_eq!(n.frontmatter.unwrap()["date"], "2026-11-26");
    }

    #[test]
    fn frontmatter_string_tags_and_crlf() {
        let text = "---\r\ntags: a, b c\r\n---\r\n# H\r\n";
        let n = parse_markdown(text);
        assert_eq!(n.tags, vec!["a", "b", "c"]);
        assert_eq!(n.headings[0].line, 3);
        let (ys, ye, body, _) = find_frontmatter(text).unwrap();
        assert_eq!(&text[ys..ye], "tags: a, b c\r\n");
        assert_eq!(&text[body..], "# H\r\n");
    }

    #[test]
    fn wikilinks() {
        let text = "See [[Note A]], [[folder/Note B#Heading|alias]] and ![[image.png]] and [[#Local]].\n| [[Table\\|alias]] |\n";
        let n = parse_markdown(text);
        let l: Vec<_> = n
            .links
            .iter()
            .map(|l| {
                (
                    l.target.as_str(),
                    l.subpath.as_deref(),
                    l.alias.as_deref(),
                    l.embed,
                )
            })
            .collect();
        assert_eq!(
            l,
            vec![
                ("Note A", None, None, false),
                ("folder/Note B", Some("#Heading"), Some("alias"), false),
                ("image.png", None, None, true),
                ("", Some("#Local"), None, false),
                ("Table", None, Some("alias"), false),
            ]
        );
        let first = &n.links[0];
        assert_eq!(&text[first.target_start..first.target_end], "Note A");
        assert_eq!(&text[first.start..first.end], "[[Note A]]");
        assert_eq!(
            &text[n.links[4].target_start..n.links[4].target_end],
            "Table"
        );
    }

    #[test]
    fn markdown_links() {
        let text = "[a](Other%20Note.md) [b](<sub/My Note.md#Head>) [c](https://x.org/#y) ![img](pics/a.png \"title\")\n";
        let n = parse_markdown(text);
        let l: Vec<_> = n
            .links
            .iter()
            .map(|l| (l.target.as_str(), l.subpath.as_deref(), l.angle))
            .collect();
        assert_eq!(
            l,
            vec![
                ("Other Note.md", None, false),
                ("sub/My Note.md", Some("#Head"), true),
                ("pics/a.png", None, false)
            ]
        );
        assert_eq!(
            &text[n.links[0].target_start..n.links[0].target_end],
            "Other%20Note.md"
        );
        assert_eq!(
            &text[n.links[1].target_start..n.links[1].target_end],
            "sub/My Note.md"
        );
        assert!(n.links[2].embed);
    }

    #[test]
    fn skips_code_math_and_comments() {
        let text = "```js\n[[NotALink]] #nottag\n```\n`[[inline]]` $[[math]]$ %%[[comment]]%%\n$$\n[[mathblock]]\n$$\n%%\n[[multi]]\n%%\n[[Real]] #real\n";
        let n = parse_markdown(text);
        let targets: Vec<_> = n.links.iter().map(|l| l.target.as_str()).collect();
        assert_eq!(targets, vec!["Real"]);
        assert_eq!(n.tags, vec!["real"]);
    }

    #[test]
    fn headings_and_blocks() {
        let text = "# One\n\nPara line\n---\n\n## Two ##\n- item ^abc-1\n####### not\n#nospace\n";
        let n = parse_markdown(text);
        let h: Vec<_> = n
            .headings
            .iter()
            .map(|h| (h.level, h.text.as_str(), h.line))
            .collect();
        assert_eq!(h, vec![(1, "One", 0), (2, "Para line", 2), (2, "Two", 5)]);
        assert_eq!(
            n.blocks,
            vec![BlockId {
                id: "abc-1".into(),
                line: 6
            }]
        );
        assert_eq!(n.tags, vec!["nospace"]);
    }

    #[test]
    fn pandoc_heading_attributes_and_labels() {
        let t = "# Results {#sec-results .unnumbered}\n\n![Growth by year](g.png){#fig-growth width=50%}\n\n\
::: {#fig-panel}\n![](a.png)\n\nBoth panels\n:::\n\n\
| a |\n|---|\n| 1 |\n\n: Totals {#tbl-totals}\n\n\
$$ E = mc^2 $$ {#eq-energy}\n\n$$\nx\n$$ {#eq-two}\n\n\
```{python}\n#| label: fig-plot\n#| fig-cap: \"A plot\"\nplot()\n```\n\n\
## Plain {.unlisted}\n";
        let n = parse_markdown(t);
        assert_eq!(n.headings[0].text, "Results");
        assert_eq!(n.headings[0].id.as_deref(), Some("sec-results"));
        assert_eq!(n.headings[1].text, "Plain");
        assert_eq!(n.headings[1].id, None);
        let got: Vec<(&str, u32, Option<&str>)> = n
            .labels
            .iter()
            .map(|l| (l.id.as_str(), l.number, l.caption.as_deref()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("sec-results", 1, Some("Results")),
                ("fig-growth", 1, Some("Growth by year")),
                ("fig-panel", 2, Some("Both panels")),
                ("tbl-totals", 1, Some("Totals")),
                ("eq-energy", 1, None),
                ("eq-two", 2, None),
                ("fig-plot", 3, Some("A plot")),
            ]
        );
        // A `#id` in an attribute block is not a tag; a depth tag `{d2}` is left alone.
        assert!(n.tags.is_empty(), "{:?}", n.tags);
        let n = parse_markdown("Text {d2} and #real {.note #not-a-tag}\n");
        assert_eq!(n.tags, ["real"]);
    }

    #[test]
    fn include_shortcodes_are_links() {
        let t = "See {{< include _intro.qmd >}} and {{< embed \"my nb.ipynb#fig-a\" >}}.\n\
{{< video https://example.com/v.mp4 >}} {{{< include not.qmd >}}}\n`{{< include code.qmd >}}`\n";
        let n = parse_markdown(t);
        let got: Vec<(LinkKind, &str, Option<&str>, &str)> = n
            .links
            .iter()
            .map(|l| {
                (
                    l.kind,
                    l.target.as_str(),
                    l.subpath.as_deref(),
                    &t[l.target_start..l.target_end],
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                (LinkKind::Include, "_intro.qmd", None, "_intro.qmd"),
                (
                    LinkKind::Include,
                    "my nb.ipynb",
                    Some("#fig-a"),
                    "my nb.ipynb#fig-a"
                ),
            ]
        );
        assert!(!n.links[0].angle && n.links[1].angle);
    }

    #[test]
    fn html_note() {
        let text = "<!doctype html><html><head><title>Report &amp; Co</title>\n<script type=\"application/yaml\" id=\"frontmatter\">\ntags: [report]\naliases: [Weekly]\n</script>\n<style>h1{}</style></head>\n<body><h1>Main</h1>\n<h2 class=\"x\">Sub <em>part</em></h2>\n<script>var s='<h3>no</h3>'</script></body></html>";
        let n = parse_html(text);
        assert_eq!(n.title.as_deref(), Some("Report & Co"));
        assert_eq!(n.tags, vec!["report"]);
        assert_eq!(n.aliases, vec!["Weekly"]);
        let h: Vec<_> = n
            .headings
            .iter()
            .map(|h| (h.level, h.text.as_str(), h.line))
            .collect();
        assert_eq!(h, vec![(1, "Main", 6), (2, "Sub part", 7)]);
    }

    #[test]
    fn empty_and_tiny() {
        assert!(parse_markdown("").headings.is_empty());
        assert_eq!(parse_markdown("#").headings.len(), 1);
        assert!(find_frontmatter("---\nunterminated").is_none());
    }
}
