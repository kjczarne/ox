//! Jupyter notebooks (`.ipynb`, nbformat 4) as notes.
//!
//! A notebook is edited and indexed as Markdown text, its *text view*: Markdown cells as they
//! are, code cells as fenced blocks in the notebook's language, the first raw cell as the
//! frontmatter when it holds YAML (Quarto's convention), other raw cells as `raw` fences, one
//! blank line between cells. Next to the text goes the *cell map*: each cell's kind, key (its
//! nbformat `id`, or `#<index>` in notebooks without ids) and first line. Cell boundaries live
//! in the map only, so the text has no marker lines.
//!
//! Writing goes the other way, cell by cell: a cell whose text did not change is written back
//! exactly as it was, metadata, outputs and fields Ox does not know included, and the file keeps
//! its own layout (key order, indent, final newline). So a notebook saved by Ox reads as it did
//! in Jupyter, VS Code or Colab, and an edit shows as a small diff.
//!
//! Features that edit notes as lines of text (task toggles, renames, search and replace,
//! frontmatter properties) work on the text view; without a cell map, the old map is carried
//! over to the new text by a line diff.

use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

// ---------------------------------------------------------------------------------------------
// JSON that keeps its key order

/// A JSON value whose objects keep their keys in file order (serde_json's map would sort them).
#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(serde_json::Number),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&[J]> {
        match self {
            J::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            J::Num(n) => n.as_i64(),
            _ => None,
        }
    }

    /// Set a key: in place when it exists; otherwise where it sorts among keys that are in
    /// order (as Jupyter writes them), or at the end.
    pub fn set(&mut self, key: &str, value: J) {
        let J::Obj(m) = self else { return };
        if let Some(slot) = m.iter_mut().find(|(k, _)| k == key) {
            slot.1 = value;
            return;
        }
        let sorted = m.windows(2).all(|w| w[0].0 <= w[1].0);
        let at = if sorted {
            m.iter()
                .position(|(k, _)| k.as_str() > key)
                .unwrap_or(m.len())
        } else {
            m.len()
        };
        m.insert(at, (key.to_string(), value));
    }

    pub fn remove(&mut self, key: &str) {
        if let J::Obj(m) = self {
            m.retain(|(k, _)| k != key);
        }
    }

    /// From serde_json (whose maps are sorted, as Jupyter writes them).
    pub fn from_value(v: &serde_json::Value) -> J {
        use serde_json::Value as V;
        match v {
            V::Null => J::Null,
            V::Bool(b) => J::Bool(*b),
            V::Number(n) => J::Num(n.clone()),
            V::String(s) => J::Str(s.clone()),
            V::Array(a) => J::Arr(a.iter().map(J::from_value).collect()),
            V::Object(m) => J::Obj(
                m.iter()
                    .map(|(k, v)| (k.clone(), J::from_value(v)))
                    .collect(),
            ),
        }
    }

    pub fn to_value(&self) -> serde_json::Value {
        use serde_json::Value as V;
        match self {
            J::Null => V::Null,
            J::Bool(b) => V::Bool(*b),
            J::Num(n) => V::Number(n.clone()),
            J::Str(s) => V::String(s.clone()),
            J::Arr(a) => V::Array(a.iter().map(J::to_value).collect()),
            J::Obj(m) => V::Object(m.iter().map(|(k, v)| (k.clone(), v.to_value())).collect()),
        }
    }
}

impl<'de> Deserialize<'de> for J {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<J, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = J;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON")
            }
            fn visit_unit<E>(self) -> Result<J, E> {
                Ok(J::Null)
            }
            fn visit_none<E>(self) -> Result<J, E> {
                Ok(J::Null)
            }
            fn visit_bool<E>(self, b: bool) -> Result<J, E> {
                Ok(J::Bool(b))
            }
            fn visit_i64<E>(self, n: i64) -> Result<J, E> {
                Ok(J::Num(n.into()))
            }
            fn visit_u64<E>(self, n: u64) -> Result<J, E> {
                Ok(J::Num(n.into()))
            }
            fn visit_f64<E: de::Error>(self, n: f64) -> Result<J, E> {
                serde_json::Number::from_f64(n)
                    .map(J::Num)
                    .ok_or_else(|| E::custom("not a JSON number"))
            }
            fn visit_str<E>(self, s: &str) -> Result<J, E> {
                Ok(J::Str(s.to_string()))
            }
            fn visit_string<E>(self, s: String) -> Result<J, E> {
                Ok(J::Str(s))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<J, A::Error> {
                let mut v = Vec::new();
                while let Some(x) = a.next_element()? {
                    v.push(x);
                }
                Ok(J::Arr(v))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<J, A::Error> {
                let mut m = Vec::new();
                while let Some((k, v)) = a.next_entry::<String, J>()? {
                    m.push((k, v));
                }
                Ok(J::Obj(m))
            }
        }
        d.deserialize_any(V)
    }
}

/// How a file was laid out, to write it back the same way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Spaces per level; None for JSON on one line.
    pub indent: Option<usize>,
    /// On one line: `", "` and `": "` (Python) rather than `","` and `":"` (JavaScript).
    pub spaced: bool,
    pub final_newline: bool,
}

impl Style {
    /// Jupyter's: one space per level, a final newline.
    pub const JUPYTER: Style = Style {
        indent: Some(1),
        spaced: false,
        final_newline: true,
    };

    fn detect(raw: &str) -> Style {
        let final_newline = raw.ends_with('\n');
        let body = raw.trim_end();
        match body.find('\n') {
            Some(i) => {
                let next = &body[i + 1..];
                let n = next.len() - next.trim_start_matches(' ').len();
                Style {
                    indent: Some(n),
                    spaced: false,
                    final_newline,
                }
            }
            None => Style {
                indent: None,
                spaced: body.contains("\": ") || body.contains(", \""),
                final_newline,
            },
        }
    }
}

fn quote(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_json(out: &mut String, v: &J, style: &Style, depth: usize) {
    let (item_sep, key_sep) = match style.indent {
        Some(_) => (",", ": "),
        None if style.spaced => (", ", ": "),
        None => (",", ":"),
    };
    let newline = |out: &mut String, depth: usize| {
        if let Some(n) = style.indent {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', n * depth));
        }
    };
    match v {
        J::Null => out.push_str("null"),
        J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        J::Num(n) => out.push_str(&n.to_string()),
        J::Str(s) => quote(out, s),
        J::Arr(a) if a.is_empty() => out.push_str("[]"),
        J::Obj(m) if m.is_empty() => out.push_str("{}"),
        J::Arr(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(item_sep);
                }
                newline(out, depth + 1);
                write_json(out, x, style, depth + 1);
            }
            newline(out, depth);
            out.push(']');
        }
        J::Obj(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push_str(item_sep);
                }
                newline(out, depth + 1);
                quote(out, k);
                out.push_str(key_sep);
                write_json(out, x, style, depth + 1);
            }
            newline(out, depth);
            out.push('}');
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The text view and the cell map

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CellKind {
    Markdown,
    Code,
    Raw,
}

/// A cell in the text view: its kind, its key, and its first line (zero-based).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CellSpan {
    pub kind: CellKind,
    pub start: u32,
    /// The cell this text came from; None for a new cell.
    #[serde(default)]
    pub key: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub text: String,
    pub cells: Vec<CellSpan>,
}

#[derive(Clone, Debug)]
pub struct Notebook {
    pub root: J,
    pub style: Style,
}

/// A code cell's outputs as JSON (`[]` without any).
fn outputs_of(cell: &J) -> serde_json::Value {
    cell.get("outputs")
        .map(J::to_value)
        .unwrap_or_else(|| serde_json::json!([]))
}

pub(crate) fn kind_of(cell: &J) -> CellKind {
    match cell.get("cell_type").and_then(J::as_str) {
        Some("code") => CellKind::Code,
        Some("markdown") => CellKind::Markdown,
        _ => CellKind::Raw,
    }
}

/// A cell's key: its nbformat `id`, or its position for notebooks without ids.
pub(crate) fn key_of(cell: &J, index: usize) -> String {
    cell.get("id")
        .and_then(J::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("#{index}"))
}

/// A multi-line string field (`source`, stream `text`, data): one string or a list of lines.
pub fn text_of(v: Option<&J>) -> String {
    match v {
        Some(J::Str(s)) => s.clone(),
        Some(J::Arr(a)) => a.iter().filter_map(J::as_str).collect(),
        _ => String::new(),
    }
}

/// Text as nbformat writes it: a list of lines, each but the last ending in `\n`.
pub fn line_list(s: &str) -> J {
    J::Arr(
        s.split_inclusive('\n')
            .map(|l| J::Str(l.to_string()))
            .collect(),
    )
}

/// Frontmatter in a raw cell: a YAML block between `---` lines and nothing after it.
fn is_frontmatter(src: &str) -> bool {
    crate::parse::find_frontmatter(src).is_some_and(|(_, _, body, _)| src[body..].trim().is_empty())
}

fn fence_for(info: &str, src: &str) -> String {
    let longest = src
        .lines()
        .map(|l| l.trim_start().chars().take_while(|&c| c == '`').count())
        .max()
        .unwrap_or(0);
    let ticks = "`".repeat(longest.max(2) + 1);
    format!("{ticks}{info}\n{src}\n{ticks}")
}

fn is_fence_line(l: &str) -> bool {
    let t = l.trim_start();
    t.starts_with("```") || t.starts_with("~~~")
}

/// The source inside a fenced block (the fence lines dropped when they are there).
fn unfence(lines: &[&str]) -> String {
    let mut inner = lines;
    if inner.first().is_some_and(|l| is_fence_line(l)) {
        inner = &inner[1..];
        if inner.last().is_some_and(|l| {
            let t = l.trim();
            t.len() >= 3 && (t.chars().all(|c| c == '`') || t.chars().all(|c| c == '~'))
        }) {
            inner = &inner[..inner.len() - 1];
        }
    }
    inner.join("\n")
}

static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A new cell id, as Jupyter makes them (8 hex digits), not already in `taken`.
fn new_id(taken: &mut HashSet<String>) -> String {
    loop {
        let n = IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let id = format!(
            "{:08x}",
            xxhash_rust::xxh3::xxh3_64(format!("{t}:{n}").as_bytes()) as u32
        );
        if taken.insert(id.clone()) {
            return id;
        }
    }
}

/// A cell of a Markdown note: the frontmatter (a raw cell), a code block in the notebook's
/// language, or the Markdown between them. Lines are zero-based and inclusive.
#[derive(Clone, Debug, PartialEq)]
pub struct MdCell {
    pub kind: CellKind,
    pub start: u32,
    pub end: u32,
    /// The cell's text: the YAML block with its `---` lines, the code inside the fences, or the
    /// Markdown without blank lines around it.
    pub source: String,
}

/// Whether a fence's info string (` ```python`, ` ```{python}`, ` ```py title="x"`) names the
/// kernel's language.
pub fn runs_in(info: &str, language: &str) -> bool {
    // `{r, echo=FALSE}` is R's cell; IRkernel calls its language "R".
    let word = crate::pandoc::fence_lang(info).to_ascii_lowercase();
    let language = language.to_ascii_lowercase();
    word == language
        || (language == "python" && matches!(word.as_str(), "py" | "python3" | "ipython"))
}

/// A Markdown note as cells: code blocks in `language` are code cells (blocks in other
/// languages, and anything inside them, stay Markdown).
pub fn md_cells(text: &str, language: &str) -> Vec<MdCell> {
    let text = text.replace("\r\n", "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    if let Some((_, _, body, consumed)) = crate::parse::find_frontmatter(&text) {
        out.push(MdCell {
            kind: CellKind::Raw,
            start: 0,
            end: consumed.saturating_sub(1),
            source: text[..body].trim_end_matches('\n').to_string(),
        });
        i = consumed as usize;
    }
    let fence_of = |line: &str| -> Option<(String, String)> {
        let t = line.trim_start();
        let ticks: String = t.chars().take_while(|&c| c == '`' || c == '~').collect();
        (ticks.len() >= 3 && ticks.chars().all(|c| c == ticks.as_bytes()[0] as char))
            .then(|| (ticks.clone(), t[ticks.len()..].to_string()))
    };
    let closes = |line: &str, fence: &str| {
        let t = line.trim();
        let f = fence.as_bytes()[0] as char;
        t.len() >= fence.len() && t.chars().all(|c| c == f)
    };
    let mut md_start: Option<usize> = None;
    let flush = |out: &mut Vec<MdCell>, from: Option<usize>, to: usize| {
        let Some(from) = from else { return };
        let chunk = lines[from..to].join("\n");
        let src = chunk.trim_matches('\n');
        if src.trim().is_empty() {
            return;
        }
        // The lines the text itself is on, without the blank ones around it.
        let lead = chunk.len() - chunk.trim_start_matches('\n').len();
        let trail = chunk.len() - chunk.trim_end_matches('\n').len();
        out.push(MdCell {
            kind: CellKind::Markdown,
            start: (from + lead) as u32,
            end: (to - 1 - trail) as u32,
            source: src.to_string(),
        });
    };
    let mut other: Option<String> = None;
    while i < lines.len() {
        let line = lines[i];
        if let Some(f) = &other {
            if closes(line, f) {
                other = None;
            }
            i += 1;
            continue;
        }
        if let Some((fence, info)) = fence_of(line) {
            if runs_in(&info, language) {
                flush(&mut out, md_start.take(), i);
                let open = i;
                let mut j = i + 1;
                while j < lines.len() && !closes(lines[j], &fence) {
                    j += 1;
                }
                let body_end = j.min(lines.len());
                out.push(MdCell {
                    kind: CellKind::Code,
                    start: open as u32,
                    end: j.min(lines.len() - 1) as u32,
                    source: lines[open + 1..body_end].join("\n"),
                });
                i = j + 1;
                continue;
            }
            other = Some(fence);
        }
        md_start.get_or_insert(i);
        i += 1;
    }
    flush(&mut out, md_start, lines.len());
    out
}

impl Notebook {
    pub fn parse(raw: &str) -> Result<Notebook, String> {
        let body = raw.trim_start_matches('\u{feff}');
        let root: J = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
        if root.get("cells").and_then(J::as_arr).is_none() {
            return Err("not a Jupyter notebook (it has no cells)".into());
        }
        match root.get("nbformat").and_then(J::as_i64) {
            Some(4) => {}
            Some(n) => {
                return Err(format!(
                    "only nbformat 4 notebooks can be opened (this one is version {n}); \
                     `jupyter nbconvert --to notebook` upgrades it"
                ));
            }
            None => return Err("not a Jupyter notebook (no nbformat)".into()),
        }
        Ok(Notebook {
            root,
            style: Style::detect(body),
        })
    }

    /// A new, empty notebook in Jupyter's current format.
    pub fn empty() -> Notebook {
        Notebook {
            root: J::Obj(vec![
                ("cells".into(), J::Arr(vec![])),
                ("metadata".into(), J::Obj(vec![])),
                ("nbformat".into(), J::Num(4.into())),
                ("nbformat_minor".into(), J::Num(5.into())),
            ]),
            style: Style::JUPYTER,
        }
    }

    /// A new notebook from Markdown: frontmatter becomes a raw cell, fenced blocks in
    /// `language` become code cells, and the text between them Markdown cells.
    pub fn from_markdown(text: &str, language: &str) -> Notebook {
        let mut nb = Notebook::empty();
        let mut taken = HashSet::new();
        let cells: Vec<J> = md_cells(text, language)
            .iter()
            .map(|c| nb.new_cell(c.kind, &c.source, &mut taken))
            .collect();
        nb.root.set("cells", J::Arr(cells));
        nb
    }

    pub fn to_json(&self) -> String {
        let mut out = String::new();
        write_json(&mut out, &self.root, &self.style, 0);
        if self.style.final_newline {
            out.push('\n');
        }
        out
    }

    pub fn cells(&self) -> &[J] {
        self.root.get("cells").and_then(J::as_arr).unwrap_or(&[])
    }

    fn minor(&self) -> i64 {
        self.root
            .get("nbformat_minor")
            .and_then(J::as_i64)
            .unwrap_or(0)
    }

    /// The kernel's language: `metadata.kernelspec.language`, then `language_info.name`.
    pub fn language(&self) -> String {
        let md = self.root.get("metadata");
        md.and_then(|m| m.get("kernelspec"))
            .and_then(|k| k.get("language"))
            .or_else(|| {
                md.and_then(|m| m.get("language_info"))
                    .and_then(|l| l.get("name"))
            })
            .and_then(J::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("python")
            .to_string()
    }

    /// The fence's info for a code cell: VS Code's per-cell language, else the notebook's.
    fn cell_language(cell: &J, default: &str) -> String {
        cell.get("metadata")
            .and_then(|m| m.get("vscode"))
            .and_then(|v| v.get("languageId"))
            .and_then(J::as_str)
            .unwrap_or(default)
            .to_string()
    }

    pub fn view(&self) -> View {
        let lang = self.language();
        let mut text = String::new();
        let mut cells = Vec::new();
        let mut line = 0u32;
        for (i, c) in self.cells().iter().enumerate() {
            if i > 0 {
                text.push_str("\n\n");
            }
            let kind = kind_of(c);
            let src = text_of(c.get("source"));
            let piece = match kind {
                CellKind::Markdown => src,
                CellKind::Raw if i == 0 && is_frontmatter(&src) => src,
                CellKind::Raw => fence_for("raw", &src),
                CellKind::Code => fence_for(&Self::cell_language(c, &lang), &src),
            };
            cells.push(CellSpan {
                kind,
                start: line,
                key: Some(key_of(c, i)),
            });
            line += piece.split('\n').count() as u32 + 1;
            text.push_str(&piece);
        }
        View { text, cells }
    }

    /// The notebook with `text` (a text view) as its content. `spans` is the cell map for
    /// `text`; without one, the current map is carried over by a line diff.
    pub fn with_view(&self, text: &str, spans: Option<&[CellSpan]>) -> Notebook {
        let text = text.replace("\r\n", "\n");
        let lines: Vec<&str> = text.split('\n').collect();
        let spans = match spans {
            Some(s) => s.to_vec(),
            None => self.realign(&text),
        };
        let mut out = self.clone();
        if text.is_empty() && spans.len() <= 1 && self.cells().is_empty() {
            return out;
        }
        let spans = normalize(spans, lines.len());
        let originals: HashMap<String, &J> = self
            .cells()
            .iter()
            .enumerate()
            .map(|(i, c)| (key_of(c, i), c))
            .collect();
        let mut taken: HashSet<String> = self
            .cells()
            .iter()
            .filter_map(|c| c.get("id").and_then(J::as_str).map(str::to_string))
            .collect();
        let mut used = HashSet::new();
        let mut cells = Vec::new();
        for (si, sp) in spans.iter().enumerate() {
            let end = spans
                .get(si + 1)
                .map(|n| n.start as usize)
                .unwrap_or(lines.len());
            let mut seg: Vec<&str> = lines[sp.start as usize..end].to_vec();
            if si + 1 < spans.len() && seg.len() > 1 && seg.last() == Some(&"") {
                seg.pop();
            }
            let original = sp
                .key
                .as_ref()
                .filter(|k| !used.contains(*k))
                .and_then(|k| originals.get(k).copied());
            if let Some(k) = &sp.key
                && original.is_some()
            {
                used.insert(k.clone());
            }
            let source = match sp.kind {
                CellKind::Code => unfence(&seg),
                CellKind::Raw if si == 0 && is_frontmatter(&seg.join("\n")) => seg.join("\n"),
                CellKind::Raw => unfence(&seg),
                CellKind::Markdown => seg.join("\n"),
            };
            // Frontmatter added at the top of the first Markdown cell (by a property edit, say)
            // becomes the raw cell Quarto and Ox read it from. A cell that already began that
            // way in the file is left as it is.
            if si == 0 && sp.kind == CellKind::Markdown {
                let was = original
                    .map(|o| text_of(o.get("source")))
                    .unwrap_or_default();
                if let Some((_, _, body, _)) = crate::parse::find_frontmatter(&source)
                    && !was.starts_with("---")
                {
                    let fm = source[..body].trim_end_matches(['\n', '\r']);
                    cells.push(self.new_cell(CellKind::Raw, fm, &mut taken));
                    let rest = source[body..].trim_start_matches('\n');
                    if !rest.is_empty() || original.is_some() {
                        cells.push(match original {
                            Some(o) => updated(o, CellKind::Markdown, rest),
                            None => self.new_cell(CellKind::Markdown, rest, &mut taken),
                        });
                    }
                    continue;
                }
            }
            cells.push(match original {
                Some(o) => updated(o, sp.kind, &source),
                None => self.new_cell(sp.kind, &source, &mut taken),
            });
        }
        out.root.set("cells", J::Arr(cells));
        out
    }

    fn new_cell(&self, kind: CellKind, source: &str, taken: &mut HashSet<String>) -> J {
        let mut m: Vec<(String, J)> = vec![(
            "cell_type".into(),
            J::Str(
                match kind {
                    CellKind::Code => "code",
                    CellKind::Markdown => "markdown",
                    CellKind::Raw => "raw",
                }
                .into(),
            ),
        )];
        if kind == CellKind::Code {
            m.push(("execution_count".into(), J::Null));
        }
        if self.minor() >= 5 {
            m.push(("id".into(), J::Str(new_id(taken))));
        }
        m.push(("metadata".into(), J::Obj(vec![])));
        if kind == CellKind::Code {
            m.push(("outputs".into(), J::Arr(vec![])));
        }
        m.push(("source".into(), line_list(source)));
        J::Obj(m)
    }

    /// The current cell map moved onto `text` by a line diff.
    fn realign(&self, text: &str) -> Vec<CellSpan> {
        let old = self.view();
        if old.text == text {
            return old.cells;
        }
        let a: Vec<&str> = old.text.split('\n').collect();
        let b: Vec<&str> = text.split('\n').collect();
        let map = line_map(&a, &b);
        old.cells
            .into_iter()
            .map(|c| CellSpan {
                start: map[c.start as usize] as u32,
                ..c
            })
            .collect()
    }

    pub(crate) fn cell_mut(&mut self, key: &str) -> Option<&mut J> {
        let J::Obj(root) = &mut self.root else {
            return None;
        };
        let (_, J::Arr(cells)) = root.iter_mut().find(|(k, _)| k == "cells")? else {
            return None;
        };
        cells
            .iter_mut()
            .enumerate()
            .find(|(i, c)| key_of(c, *i) == key)
            .map(|(_, c)| c)
    }

    /// The source of the code cell with `key`.
    pub fn code_of(&self, key: &str) -> Option<String> {
        self.cells()
            .iter()
            .enumerate()
            .find(|(i, c)| key_of(c, *i) == key && kind_of(c) == CellKind::Code)
            .map(|(_, c)| text_of(c.get("source")))
    }

    /// Keys of the code cells, in order.
    pub fn code_keys(&self) -> Vec<String> {
        self.cells()
            .iter()
            .enumerate()
            .filter(|(_, c)| kind_of(c) == CellKind::Code)
            .map(|(i, c)| key_of(c, i))
            .collect()
    }

    /// Set a code cell's outputs and run number. Returns whether the cell was there and changed.
    pub fn set_outputs(&mut self, key: &str, outputs: Vec<J>, count: Option<i64>) -> bool {
        let Some(c) = self.cell_mut(key) else {
            return false;
        };
        if kind_of(c) != CellKind::Code {
            return false;
        }
        let before = c.clone();
        c.set("outputs", J::Arr(outputs));
        c.set(
            "execution_count",
            count.map(|n| J::Num(n.into())).unwrap_or(J::Null),
        );
        *c != before
    }

    /// The kernel the notebook asks for: `metadata.kernelspec.name`.
    pub fn kernel_name(&self) -> Option<String> {
        self.root
            .get("metadata")?
            .get("kernelspec")?
            .get("name")?
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    /// Record the kernel in `metadata.kernelspec`, as Jupyter does. Returns whether it changed.
    pub fn set_kernelspec(&mut self, name: &str, display_name: &str, language: &str) -> bool {
        let J::Obj(root) = &mut self.root else {
            return false;
        };
        if !root.iter().any(|(k, _)| k == "metadata") {
            root.push(("metadata".into(), J::Obj(vec![])));
        }
        let before = self.root.clone();
        let spec = J::Obj(vec![
            ("display_name".into(), J::Str(display_name.into())),
            ("language".into(), J::Str(language.into())),
            ("name".into(), J::Str(name.into())),
        ]);
        if let J::Obj(root) = &mut self.root
            && let Some((_, md)) = root.iter_mut().find(|(k, _)| k == "metadata")
        {
            md.set("kernelspec", spec);
        }
        self.root != before
    }

    /// The widgets the code cells' outputs show (their model IDs), in order.
    pub fn widget_roots(&self) -> Vec<String> {
        let mut out = vec![];
        for c in self.cells() {
            for o in c.get("outputs").and_then(J::as_arr).unwrap_or(&[]) {
                if let Some(id) = o
                    .get("data")
                    .and_then(|d| d.get(crate::widgets::VIEW_MIME))
                    .and_then(|v| v.get("model_id"))
                    .and_then(J::as_str)
                    && !out.iter().any(|x| x == id)
                {
                    out.push(id.to_string());
                }
            }
        }
        out
    }

    /// The saved widget state (`metadata.widgets`), as JupyterLab saves it.
    pub fn widget_state(&self) -> Option<serde_json::Value> {
        self.root
            .get("metadata")?
            .get("widgets")?
            .get(crate::widgets::STATE_MIME)
            .map(J::to_value)
    }

    /// Save the widget state, or remove it (None). Returns whether the notebook changed.
    pub fn set_widget_state(&mut self, state: Option<&serde_json::Value>) -> bool {
        if self.widget_state().as_ref() == state {
            return false;
        }
        let J::Obj(root) = &mut self.root else {
            return false;
        };
        if !root.iter().any(|(k, _)| k == "metadata") {
            if state.is_none() {
                return false;
            }
            root.push(("metadata".into(), J::Obj(vec![])));
        }
        let Some((_, md)) = root.iter_mut().find(|(k, _)| k == "metadata") else {
            return false;
        };
        match state {
            Some(s) => {
                let mut w = md.get("widgets").cloned().unwrap_or(J::Obj(vec![]));
                w.set(crate::widgets::STATE_MIME, J::from_value(s));
                md.set("widgets", w);
            }
            None => {
                let rest = md.get("widgets").cloned().map(|mut w| {
                    w.remove(crate::widgets::STATE_MIME);
                    w
                });
                match rest {
                    Some(J::Obj(m)) if !m.is_empty() => md.set("widgets", J::Obj(m)),
                    _ => md.remove("widgets"),
                }
            }
        }
        true
    }

    /// What the editor needs besides the text: the cell map with each code cell's outputs.
    pub fn payload(&self) -> serde_json::Value {
        let view = self.view();
        let cells: Vec<serde_json::Value> = view
            .cells
            .iter()
            .zip(self.cells())
            .map(|(sp, c)| {
                let mut v =
                    serde_json::json!({ "kind": sp.kind, "start": sp.start, "key": sp.key });
                if sp.kind == CellKind::Code {
                    v["execution_count"] = c
                        .get("execution_count")
                        .map(J::to_value)
                        .unwrap_or(serde_json::Value::Null);
                    v["outputs"] = c
                        .get("outputs")
                        .map(J::to_value)
                        .unwrap_or(serde_json::json!([]));
                    with_comments(&mut v, c);
                }
                v
            })
            .collect();
        let kernel = self
            .root
            .get("metadata")
            .and_then(|m| m.get("kernelspec"))
            .map(J::to_value);
        serde_json::json!({ "language": self.language(), "kernel": kernel, "cells": cells,
                            "widgets": self.widget_state() })
    }

    /// Text of each code cell's outputs, for search: (the cell's last line in the text view,
    /// the text). Each output is capped at 20 KB.
    pub fn output_texts(&self) -> Vec<(u32, String)> {
        let view = self.view();
        let total = view.text.split('\n').count() as u32;
        let mut out = Vec::new();
        for (i, (sp, c)) in view.cells.iter().zip(self.cells()).enumerate() {
            if sp.kind != CellKind::Code {
                continue;
            }
            let last = view
                .cells
                .get(i + 1)
                .map(|n| n.start.saturating_sub(2))
                .unwrap_or(total.saturating_sub(1));
            for o in c.get("outputs").and_then(J::as_arr).unwrap_or(&[]) {
                let t = output_text(o);
                if !t.trim().is_empty() {
                    out.push((last, cap(&t, 20_000)));
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// Paired notes: a Markdown note with `jupyter:` in its frontmatter, and its outputs in a
// notebook beside it (the sidecar), which Ox rebuilds from the note.

/// The kernel a note asks for with `jupyter:` (Quarto's `jupyter: python3`, or Jupytext's
/// mapping with `kernelspec.name`). `Some("")` for `jupyter:` with no kernel named; None when
/// the note is not a notebook.
pub fn paired_kernel(frontmatter: Option<&serde_json::Value>) -> Option<String> {
    let v = frontmatter?.get("jupyter")?;
    Some(match v {
        serde_json::Value::String(s) => s.trim().to_string(),
        serde_json::Value::Object(m) => m
            .get("kernelspec")
            .and_then(|k| k.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    })
}

/// Whether and how a note runs as a notebook: the kernel it names (empty when it names none),
/// and, when it names none, the language to find one by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteKernel {
    pub name: String,
    pub language: Option<String>,
}

/// Code-fence languages Quarto draws rather than runs.
const NOT_RUN: &[&str] = &["mermaid", "dot", "ojs", "graphviz", "tikz"];

/// The language of a `.qmd` note's first cell in braces that runs (```` ```{python} ````).
pub fn first_cell_language(text: &str) -> Option<String> {
    let body = match crate::parse::find_frontmatter(text) {
        Some((_, _, body, _)) => &text[body.min(text.len())..],
        None => text,
    };
    for l in body.lines() {
        let t = l.trim_start();
        let Some(info) = t.strip_prefix("```").or_else(|| t.strip_prefix("~~~")) else {
            continue;
        };
        let info = info.trim_start_matches(['`', '~']);
        if !crate::pandoc::fence_braced(info) {
            continue;
        }
        let lang = crate::pandoc::fence_lang(info).to_ascii_lowercase();
        if !lang.is_empty() && !NOT_RUN.contains(&lang.as_str()) {
            return Some(lang);
        }
    }
    None
}

/// Whether a note runs as a notebook, and in what. A note with `jupyter:` names its kernel. A
/// `.qmd` note runs as Quarto would run it with Jupyter: with `engine: jupyter`, or with no
/// engine named and a cell in braces, in a kernel for the first cell's language (`text` is
/// needed for that; without it, any such `.qmd` counts). Other notes do not run: a `.md`
/// note's code blocks never do without `jupyter:`.
pub fn note_kernel(
    path: &str,
    frontmatter: Option<&serde_json::Value>,
    text: Option<&str>,
) -> Option<NoteKernel> {
    if let Some(name) = paired_kernel(frontmatter) {
        return Some(NoteKernel {
            name,
            language: None,
        });
    }
    if !path.to_ascii_lowercase().ends_with(".qmd") {
        return None;
    }
    let engine = frontmatter
        .and_then(|f| f.get("engine"))
        .and_then(|e| e.as_str())
        .map(|e| e.trim().to_ascii_lowercase());
    match engine.as_deref() {
        None | Some("jupyter") => {}
        Some(_) => return None,
    }
    let language = match text {
        Some(t) => Some(first_cell_language(t)?),
        None => None,
    };
    Some(NoteKernel {
        name: String::new(),
        language,
    })
}

/// A notebook's text view made a note's: `jupyter: kernel` in its frontmatter (added, or a
/// frontmatter made for it), unless it names one already.
pub fn with_jupyter(text: &str, kernel: &str) -> String {
    let line = format!("jupyter: {kernel}\n");
    if let Some(rest) = text.strip_prefix("---\n") {
        let mut at = 0;
        for l in rest.split_inclusive('\n') {
            if l.trim_end() == "---" || l.trim_end() == "..." {
                let yaml = &rest[..at];
                if yaml.lines().any(|y| y.starts_with("jupyter:")) {
                    return text.to_string();
                }
                return format!("---\n{yaml}{line}{}", &rest[at..]);
            }
            at += l.len();
        }
    }
    format!("---\n{line}---\n\n{text}")
}

/// A note's sidecar: `Report.md` (or `Report.qmd`) → `_Report.ipynb`, beside it. The
/// underscore keeps it out of Quarto's renders and listings, as Quarto does for its own files.
pub fn sidecar_path(note: &str) -> String {
    let stem = crate::index::strip_markdown_ext(note);
    match stem.rsplit_once('/') {
        Some((dir, name)) => format!("{dir}/_{name}.ipynb"),
        None => format!("_{stem}.ipynb"),
    }
}

/// Where a note's sidecar was before proposal 13: `Report.ipynb`.
pub fn old_sidecar_path(note: &str) -> String {
    format!("{}.ipynb", crate::index::strip_markdown_ext(note))
}

/// The Quarto options at the top of a code cell, in order: `#| label: fig-growth`,
/// `#| echo: false` (also `//|` and `--|` for languages whose comments start so). Values lose
/// their quotes.
pub fn cell_options(src: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for l in src.lines() {
        let t = l.trim();
        let opt = ["#|", "//|", "--|", "%%|"]
            .iter()
            .find_map(|p| t.strip_prefix(p));
        match opt {
            Some(opt) => {
                if let Some((k, v)) = opt.split_once(':') {
                    out.push((
                        k.trim().to_string(),
                        v.trim().trim_matches(['"', '\'']).to_string(),
                    ));
                }
            }
            None if t.is_empty() => {}
            None => break,
        }
    }
    out
}

/// A cell option's value read as true or false (`false`, `no`, `FALSE`…); None when unset or
/// something else (`echo: fenced`).
pub fn cell_flag(src: &str, key: &str) -> Option<bool> {
    let opts = cell_options(src);
    let v = opts
        .iter()
        .rev()
        .find(|(k, _)| k == key)?
        .1
        .to_ascii_lowercase();
    match v.as_str() {
        "true" | "yes" => Some(true),
        "false" | "no" => Some(false),
        _ => None,
    }
}

/// `#| label: name` among the options at the top of a code cell.
pub fn cell_label(src: &str) -> Option<String> {
    cell_options(src)
        .into_iter()
        .find(|(k, _)| k == "label")
        .map(|(_, v)| v)
        .filter(|v| !v.is_empty())
}

/// A short hash of text (FNV-1a, 32 bits): the editor computes the same one.
pub fn fnv(s: &str) -> String {
    let mut h: u32 = 0x811c9dc5;
    for b in s.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    format!("{h:08x}")
}

/// How alike two texts are, by their lines (0 to 1).
fn likeness(a: &str, b: &str) -> f64 {
    let al: Vec<&str> = a.lines().collect();
    let bl: Vec<&str> = b.lines().collect();
    if al.is_empty() && bl.is_empty() {
        return 1.0;
    }
    let mut pool: HashMap<&str, usize> = HashMap::new();
    for l in &bl {
        *pool.entry(l).or_default() += 1;
    }
    let mut common = 0;
    for l in &al {
        if let Some(n) = pool.get_mut(l)
            && *n > 0
        {
            *n -= 1;
            common += 1;
        }
    }
    2.0 * common as f64 / (al.len() + bl.len()) as f64
}

/// Match `new` texts to `old` ones (cells of one kind): by label, then the same text, then, in
/// each stretch between matched cells, in order when the counts agree, else by likeness.
/// Returns, for each new text, the index of its old one.
pub fn match_texts(new: &[&str], old: &[&str], labels: bool) -> Vec<Option<usize>> {
    let mut out: Vec<Option<usize>> = vec![None; new.len()];
    let mut used = vec![false; old.len()];
    if labels {
        for (i, n) in new.iter().enumerate() {
            let Some(l) = cell_label(n) else { continue };
            if let Some(j) = (0..old.len())
                .find(|&j| !used[j] && cell_label(old[j]).as_deref() == Some(l.as_str()))
            {
                out[i] = Some(j);
                used[j] = true;
            }
        }
    }
    for (i, n) in new.iter().enumerate() {
        if out[i].is_some() {
            continue;
        }
        if let Some(j) = (0..old.len()).find(|&j| !used[j] && old[j] == *n) {
            out[i] = Some(j);
            used[j] = true;
        }
    }
    // The stretches between matched cells.
    let mut i = 0;
    while i < new.len() {
        if out[i].is_some() {
            i += 1;
            continue;
        }
        let start = i;
        while i < new.len() && out[i].is_none() {
            i += 1;
        }
        let lo = out[..start]
            .iter()
            .rev()
            .find_map(|x| *x)
            .map(|j| j + 1)
            .unwrap_or(0);
        let hi = out[i..]
            .iter()
            .find_map(|x| *x)
            .filter(|&j| j >= lo)
            .unwrap_or(old.len());
        let olds: Vec<usize> = (lo..hi).filter(|&j| !used[j]).collect();
        if olds.len() == i - start {
            for (k, &j) in olds.iter().enumerate() {
                out[start + k] = Some(j);
                used[j] = true;
            }
        } else {
            for n in start..i {
                let best = olds
                    .iter()
                    .copied()
                    .filter(|&j| !used[j])
                    .map(|j| (j, likeness(new[n], old[j])))
                    .filter(|(_, l)| *l >= 0.5)
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((j, _)) = best {
                    out[n] = Some(j);
                    used[j] = true;
                }
            }
        }
    }
    out
}

impl Notebook {
    /// The note a sidecar belongs to (`metadata.ox.paired`, a file name beside it).
    pub fn paired_to(&self) -> Option<String> {
        self.root
            .get("metadata")?
            .get("ox")?
            .get("paired")?
            .as_str()
            .map(str::to_string)
    }

    fn ox_meta(&mut self) -> &mut J {
        let J::Obj(root) = &mut self.root else {
            unreachable!("a notebook is an object")
        };
        if !root.iter().any(|(k, _)| k == "metadata") {
            root.push(("metadata".into(), J::Obj(vec![])));
        }
        let (_, md) = root.iter_mut().find(|(k, _)| k == "metadata").unwrap();
        if md.get("ox").is_none() {
            md.set("ox", J::Obj(vec![]));
        }
        let J::Obj(m) = md else { unreachable!() };
        &mut m.iter_mut().find(|(k, _)| k == "ox").unwrap().1
    }

    /// Record the note a sidecar belongs to (after the note was renamed).
    pub fn set_paired(&mut self, note: &str) -> bool {
        if self.paired_to().as_deref() == Some(note) {
            return false;
        }
        self.ox_meta().set("paired", J::Str(note.to_string()));
        true
    }

    /// A digest of the cells, to tell a sidecar edited outside Ox from one Ox wrote.
    pub fn digest(&self) -> String {
        let mut out = String::new();
        let cells = self.root.get("cells").cloned().unwrap_or(J::Arr(vec![]));
        write_json(
            &mut out,
            &cells,
            &Style {
                indent: None,
                spaced: false,
                final_newline: false,
            },
            0,
        );
        fnv(&out)
    }

    /// Record the digest after Ox changed the sidecar.
    pub fn seal(&mut self) {
        let d = self.digest();
        self.ox_meta().set("digest", J::Str(d));
    }

    /// Whether the sidecar was changed since Ox last wrote it.
    pub fn tampered(&self) -> bool {
        let written = self
            .root
            .get("metadata")
            .and_then(|m| m.get("ox"))
            .and_then(|o| o.get("digest"))
            .and_then(J::as_str);
        written.is_some_and(|d| d != self.digest())
    }

    /// Record which code produced a cell's outputs (`metadata.ox.ran`, a hash of it).
    pub fn set_ran(&mut self, key: &str, code: &str) {
        if let Some(c) = self.cell_mut(key) {
            if c.get("metadata").is_none() {
                c.set("metadata", J::Obj(vec![]));
            }
            let J::Obj(m) = c else { return };
            let (_, md) = m.iter_mut().find(|(k, _)| k == "metadata").unwrap();
            md.set("ox", J::Obj(vec![("ran".into(), J::Str(fnv(code)))]));
        }
    }

    /// A sidecar made a notebook of its own: Ox's pairing metadata goes.
    pub fn unpair(&mut self) -> bool {
        let before = self.root.clone();
        if let J::Obj(root) = &mut self.root
            && let Some((_, md)) = root.iter_mut().find(|(k, _)| k == "metadata")
        {
            md.remove("ox");
        }
        if let J::Obj(root) = &mut self.root
            && let Some((_, J::Arr(cells))) = root.iter_mut().find(|(k, _)| k == "cells")
        {
            for c in cells {
                if let J::Obj(m) = c
                    && let Some((_, md)) = m.iter_mut().find(|(k, _)| k == "metadata")
                {
                    md.remove("ox");
                }
            }
        }
        self.root != before
    }

    /// The sidecar of note `note_name` with the note's text: its frontmatter, Markdown and code
    /// as cells. Cells already in this sidecar keep their IDs, metadata and outputs (matched by
    /// label, text and place); `kernel` (name, display name, language) goes in the metadata.
    /// Returns the notebook and the keys of the note's code blocks, in order.
    pub fn sync_from_md(
        old: Option<&Notebook>,
        md: &str,
        note_name: &str,
        language: &str,
        kernel: Option<(&str, &str, &str)>,
    ) -> (Notebook, Vec<String>) {
        let mut nb = old.cloned().unwrap_or_else(Notebook::empty);
        let blocks = md_cells(md, language);
        let old_cells: Vec<J> = nb.cells().to_vec();
        let mut taken: HashSet<String> = old_cells
            .iter()
            .filter_map(|c| c.get("id").and_then(J::as_str).map(str::to_string))
            .collect();
        // Match each kind of cell on its own.
        let mut chosen: Vec<Option<usize>> = vec![None; blocks.len()];
        for kind in [CellKind::Raw, CellKind::Markdown, CellKind::Code] {
            let new_ix: Vec<usize> = (0..blocks.len())
                .filter(|&i| blocks[i].kind == kind)
                .collect();
            let old_ix: Vec<usize> = (0..old_cells.len())
                .filter(|&j| kind_of(&old_cells[j]) == kind)
                .collect();
            let new_src: Vec<&str> = new_ix.iter().map(|&i| blocks[i].source.as_str()).collect();
            let old_src: Vec<String> = old_ix
                .iter()
                .map(|&j| text_of(old_cells[j].get("source")))
                .collect();
            let old_ref: Vec<&str> = old_src.iter().map(String::as_str).collect();
            for (k, m) in match_texts(&new_src, &old_ref, kind == CellKind::Code)
                .into_iter()
                .enumerate()
            {
                chosen[new_ix[k]] = m.map(|m| old_ix[m]);
            }
        }
        let cells: Vec<J> = blocks
            .iter()
            .zip(&chosen)
            .map(|(b, m)| match m {
                Some(j) => updated(&old_cells[*j], b.kind, &b.source),
                None => nb.new_cell(b.kind, &b.source, &mut taken),
            })
            .collect();
        let keys: Vec<String> = cells
            .iter()
            .enumerate()
            .filter(|(_, c)| kind_of(c) == CellKind::Code)
            .map(|(i, c)| key_of(c, i))
            .collect();
        nb.root.set("cells", J::Arr(cells));
        nb.ox_meta().set("paired", J::Str(note_name.to_string()));
        if let Some((name, display, lang)) = kernel {
            nb.set_kernelspec(name, display, lang);
        }
        nb.seal();
        (nb, keys)
    }

    /// The code cell labelled `label` (`#| label: fig-growth`).
    pub fn labelled_cell(&self, label: &str) -> Option<&J> {
        self.cells().iter().find(|c| {
            kind_of(c) == CellKind::Code
                && cell_label(&text_of(c.get("source"))).as_deref() == Some(label)
        })
    }

    /// Each code cell's code and outputs, in order.
    pub fn code_outputs(&self) -> Vec<(String, serde_json::Value)> {
        self.cells()
            .iter()
            .filter(|c| kind_of(c) == CellKind::Code)
            .map(|c| (text_of(c.get("source")), outputs_of(c)))
            .collect()
    }

    /// A paired note's code blocks, each with the outputs of the sidecar cell it matches (as
    /// the editor matches them: by label, text and place), or none.
    pub fn matched_outputs(
        md: &str,
        sidecar: &Notebook,
        language: &str,
    ) -> Vec<(String, serde_json::Value)> {
        let blocks: Vec<MdCell> = md_cells(md, language)
            .into_iter()
            .filter(|c| c.kind == CellKind::Code)
            .collect();
        let old = sidecar.code_outputs();
        let old_ref: Vec<&str> = old.iter().map(|(s, _)| s.as_str()).collect();
        let new_src: Vec<&str> = blocks.iter().map(|b| b.source.as_str()).collect();
        let m = match_texts(&new_src, &old_ref, true);
        blocks
            .into_iter()
            .zip(m)
            .map(|(b, m)| {
                let outputs = m
                    .map(|k| old[k].1.clone())
                    .unwrap_or_else(|| serde_json::json!([]));
                (b.source, outputs)
            })
            .collect()
    }

    /// A paired note's code blocks, each with the sidecar's code cell it matches (its index
    /// among the sidecar's cells, and the cell), as the editor matches them: by label, text and
    /// place.
    pub fn matched_code_cells<'a>(
        md: &str,
        sidecar: Option<&'a Notebook>,
        language: &str,
    ) -> Vec<(MdCell, Option<(usize, &'a J)>)> {
        let blocks: Vec<MdCell> = md_cells(md, language)
            .into_iter()
            .filter(|c| c.kind == CellKind::Code)
            .collect();
        let old: Vec<(usize, &J)> = sidecar
            .map(|nb| {
                nb.cells()
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| kind_of(c) == CellKind::Code)
                    .collect()
            })
            .unwrap_or_default();
        let old_src: Vec<String> = old.iter().map(|(_, c)| text_of(c.get("source"))).collect();
        let old_ref: Vec<&str> = old_src.iter().map(String::as_str).collect();
        let new_src: Vec<&str> = blocks.iter().map(|b| b.source.as_str()).collect();
        let m = match_texts(&new_src, &old_ref, true);
        blocks
            .into_iter()
            .zip(m)
            .map(|(b, m)| (b, m.map(|k| old[k])))
            .collect()
    }

    /// What the editor needs for a paired note: each code block of `md` (by its first line)
    /// with the sidecar cell it matches, that cell's outputs and comments, and whether its code
    /// changed since the outputs were made.
    pub fn paired_payload(
        md: &str,
        sidecar: Option<&Notebook>,
        language: &str,
    ) -> Vec<serde_json::Value> {
        Self::matched_code_cells(md, sidecar, language)
            .into_iter()
            .map(|(b, m)| {
                let mut v = serde_json::json!({ "kind": "code", "start": b.start, "key": null });
                if let Some((i, c)) = m {
                    let ran = c
                        .get("metadata")
                        .and_then(|m| m.get("ox"))
                        .and_then(|o| o.get("ran"))
                        .and_then(J::as_str);
                    v["key"] = serde_json::Value::String(key_of(c, i));
                    v["execution_count"] = c
                        .get("execution_count")
                        .map(J::to_value)
                        .unwrap_or(serde_json::Value::Null);
                    v["outputs"] = c
                        .get("outputs")
                        .map(J::to_value)
                        .unwrap_or(serde_json::json!([]));
                    v["ran"] = ran
                        .map(|r| serde_json::Value::String(r.into()))
                        .unwrap_or(serde_json::Value::Null);
                    v["stale"] = serde_json::Value::Bool(ran.is_some_and(|r| r != fnv(&b.source)));
                    with_comments(&mut v, c);
                }
                v
            })
            .collect()
    }
}

/// The outputs of a paired note's code cells as search text, at the blocks' last lines in the
/// note: (the note's text, its line count, each added line's anchor). None if not paired.
pub fn paired_search_text(
    note_path: &str,
    note: &str,
    sidecar_raw: &str,
    vault_default: bool,
) -> Option<(String, usize, Vec<u32>)> {
    let fm = crate::parse::find_frontmatter(note)
        .and_then(|(ys, ye, _, _)| crate::parse::parse_yaml(&note[ys..ye]).ok());
    note_kernel(note_path, fm.as_ref(), Some(note))?;
    let nb = Notebook::parse(sidecar_raw).ok()?;
    let language = nb.language();
    let lines = note.split('\n').count();
    let mut text = note.to_string();
    let mut anchors = Vec::new();
    if outputs_searched(fm.as_ref(), vault_default) {
        let blocks: Vec<MdCell> = md_cells(note, &language)
            .into_iter()
            .filter(|c| c.kind == CellKind::Code)
            .collect();
        let payload = Notebook::paired_payload(note, Some(&nb), &language);
        for (b, p) in blocks.iter().zip(payload) {
            for o in p["outputs"].as_array().into_iter().flatten() {
                let t = output_text(&J::from_value(o));
                if t.trim().is_empty() {
                    continue;
                }
                for l in cap(&t, 20_000).split('\n') {
                    text.push('\n');
                    text.push_str(l);
                    anchors.push(b.end);
                }
            }
        }
    }
    Some((text, lines, anchors))
}

/// The cell with `kind` and `source`, everything else kept. Unchanged cells are returned as
/// they were, so the file does not change where the text did not.
fn updated(orig: &J, kind: CellKind, source: &str) -> J {
    if kind_of(orig) == kind && text_of(orig.get("source")) == source {
        return orig.clone();
    }
    let mut c = orig.clone();
    if kind_of(orig) != kind {
        let name = match kind {
            CellKind::Code => "code",
            CellKind::Markdown => "markdown",
            CellKind::Raw => "raw",
        };
        c.set("cell_type", J::Str(name.into()));
        if kind == CellKind::Code {
            c.remove("attachments");
            c.set("execution_count", J::Null);
            c.set("outputs", J::Arr(vec![]));
        } else {
            c.remove("execution_count");
            c.remove("outputs");
        }
    }
    let src = match orig.get("source") {
        Some(J::Str(_)) => J::Str(source.to_string()),
        _ => line_list(source),
    };
    c.set("source", src);
    // Comments on the code follow their lines.
    if kind == CellKind::Code && kind_of(orig) == CellKind::Code {
        let mut threads = crate::comments::cells::of_cell(orig);
        if !threads.is_empty() {
            let was = text_of(orig.get("source"));
            let a: Vec<&str> = was.split('\n').collect();
            let b: Vec<&str> = source.split('\n').collect();
            crate::comments::cells::moved(&mut threads, &line_map(&a, &b), b.len());
            if threads != crate::comments::cells::of_cell(&c) {
                crate::comments::cells::set_cell(&mut c, &threads);
            }
        }
    }
    c
}

/// A code cell's comment threads in what the editor is sent, when it has any.
fn with_comments(v: &mut serde_json::Value, cell: &J) {
    let threads = crate::comments::cells::of_cell(cell);
    if !threads.is_empty() {
        v["comments"] = serde_json::to_value(threads).unwrap_or_default();
    }
}

/// Spans in order, one per line at most (a cell whose text was deleted gives way to the next),
/// the first at line 0.
fn normalize(mut spans: Vec<CellSpan>, lines: usize) -> Vec<CellSpan> {
    let max = lines.saturating_sub(1) as u32;
    for s in &mut spans {
        s.start = s.start.min(max);
    }
    spans.sort_by_key(|s| s.start);
    let mut out: Vec<CellSpan> = Vec::new();
    for s in spans {
        if out.last().is_some_and(|l| l.start == s.start) {
            out.pop();
        }
        out.push(s);
    }
    match out.first_mut() {
        Some(f) => f.start = 0,
        None => out.push(CellSpan {
            kind: CellKind::Markdown,
            start: 0,
            key: None,
        }),
    }
    out
}

/// For each line of `a`, the line of `b` it became (or, if it was removed, where it was).
pub(crate) fn line_map(a: &[&str], b: &[&str]) -> Vec<usize> {
    let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..]
        .iter()
        .rev()
        .zip(b[pre..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mut map: Vec<usize> = (0..pre).collect();
    if am.len() * bm.len() > 4_000_000 {
        // Too large to diff: spread the changed lines evenly.
        map.extend((0..am.len()).map(|i| pre + i * bm.len() / am.len().max(1)));
    } else {
        // Longest common subsequence, then walk it: removed lines map to where the
        // replacement starts.
        let (n, m) = (am.len(), bm.len());
        let mut dp = vec![0u32; (n + 1) * (m + 1)];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[i * (m + 1) + j] = if am[i] == bm[j] {
                    dp[(i + 1) * (m + 1) + j + 1] + 1
                } else {
                    dp[(i + 1) * (m + 1) + j].max(dp[i * (m + 1) + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n {
            if j < m && am[i] == bm[j] {
                map.push(pre + j);
                i += 1;
                j += 1;
            } else if j < m && dp[(i + 1) * (m + 1) + j] < dp[i * (m + 1) + j + 1] {
                j += 1;
            } else {
                map.push(pre + j);
                i += 1;
            }
        }
    }
    let shift = b.len() as isize - a.len() as isize;
    map.extend((a.len() - suf..a.len()).map(|i| (i as isize + shift) as usize));
    map
}

fn cap(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

/// ANSI colour codes out of terminal text (tracebacks, coloured logs).
pub fn strip_ansi(s: &str) -> String {
    static ANSI: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\x1b\[[0-9;?]*[A-Za-z]").unwrap());
    ANSI.replace_all(s, "").into_owned()
}

/// What a line shows after carriage returns (progress bars rewrite their line).
pub fn after_returns(s: &str) -> String {
    s.split('\n')
        .map(|l| l.rsplit('\r').find(|p| !p.is_empty()).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The searchable text of one output.
pub fn output_text(o: &J) -> String {
    match o.get("output_type").and_then(J::as_str) {
        Some("stream") => strip_ansi(&after_returns(&text_of(o.get("text")))),
        Some("error") => {
            let mut t = format!(
                "{}: {}",
                o.get("ename").and_then(J::as_str).unwrap_or(""),
                o.get("evalue").and_then(J::as_str).unwrap_or("")
            );
            for l in o.get("traceback").and_then(J::as_arr).unwrap_or(&[]) {
                t.push('\n');
                t.push_str(&strip_ansi(l.as_str().unwrap_or("")));
            }
            t
        }
        Some("execute_result") | Some("display_data") => {
            let data = o.get("data");
            let get = |m: &str| data.and_then(|d| d.get(m)).map(|v| text_of(Some(v)));
            if let Some(t) = get("text/plain") {
                strip_ansi(&t)
            } else if let Some(t) = get("text/markdown") {
                t
            } else if let Some(h) = get("text/html") {
                crate::search::index_text("x.html", &h)
            } else {
                String::new()
            }
        }
        _ => String::new(),
    }
}

/// Whether a notebook's outputs are searched: its frontmatter's `search-outputs`, else the
/// vault's `[plugins.notebook] search_outputs` (default on).
pub fn outputs_searched(frontmatter: Option<&serde_json::Value>, vault_default: bool) -> bool {
    match frontmatter.and_then(|f| f.get("search-outputs")) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => !matches!(s.trim(), "false" | "no" | "off"),
        _ => vault_default,
    }
}

/// A note's text as links, headings and lines refer to it: a notebook's text view, any other
/// note as it is.
pub fn note_text<'a>(path: &str, raw: &'a str) -> std::borrow::Cow<'a, str> {
    if crate::index::FileKind::from_path(path) == crate::index::FileKind::Notebook {
        std::borrow::Cow::Owned(
            Notebook::parse(raw)
                .map(|nb| nb.view().text)
                .unwrap_or_default(),
        )
    } else {
        std::borrow::Cow::Borrowed(raw)
    }
}

/// The cell map alone, sent back after a save: keys of new cells, and the text view when the
/// save changed it (frontmatter moved into its own cell, say).
pub fn saved_payload(nb: &Notebook, sent: &str) -> serde_json::Value {
    let view = nb.view();
    let mut v = serde_json::json!({ "cells": view.cells });
    // Comments on code, moved with their lines by the save.
    let comments = crate::comments::cells::by_key(nb);
    if !comments.is_empty() {
        v["comments"] = serde_json::Value::Object(
            comments
                .into_iter()
                .map(|(k, t)| (k, serde_json::to_value(t).unwrap_or_default()))
                .collect(),
        );
    }
    if view.text != sent.replace("\r\n", "\n") {
        v["text"] = serde_json::Value::String(view.text);
    }
    v
}

/// `[plugins.notebook] search_outputs` (default on).
pub fn search_outputs_default(cfg: &crate::config::Config) -> bool {
    cfg.plugins
        .get("notebook")
        .and_then(|p| p.get("search_outputs"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// A notebook's searchable text: the text view, then the outputs' text unless switched off.
/// Returns the text, how many of its lines are the text view, and for each line after those,
/// the text-view line its output belongs to.
pub fn search_text(raw: &str, vault_default: bool) -> Option<(String, usize, Vec<u32>)> {
    let nb = Notebook::parse(raw).ok()?;
    let view = nb.view();
    let lines = view.text.split('\n').count();
    let fm = crate::parse::find_frontmatter(&view.text)
        .and_then(|(ys, ye, _, _)| crate::parse::parse_yaml(&view.text[ys..ye]).ok());
    let mut text = view.text;
    let mut anchors = Vec::new();
    if outputs_searched(fm.as_ref(), vault_default) {
        for (line, t) in nb.output_texts() {
            for l in t.split('\n') {
                text.push('\n');
                text.push_str(l);
                anchors.push(line);
            }
        }
    }
    Some((text, lines, anchors))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JUPYTER: &str = include_str!("../testdata/notebooks/jupyter.ipynb");
    const COLAB: &str = include_str!("../testdata/notebooks/colab.ipynb");

    #[test]
    fn a_converted_notebook_names_its_kernel() {
        assert_eq!(
            with_jupyter("# A\n", "python3"),
            "---\njupyter: python3\n---\n\n# A\n"
        );
        assert_eq!(
            with_jupyter("---\ntitle: A\n---\n# A\n", "ir"),
            "---\ntitle: A\njupyter: ir\n---\n# A\n"
        );
        let named = "---\njupyter: julia-1.10\n---\n# A\n";
        assert_eq!(with_jupyter(named, "python3"), named);
    }

    #[test]
    fn quarto_cells_run_in_their_language() {
        assert!(runs_in("{python}", "python") && runs_in("{.python echo=false}", "python"));
        assert!(runs_in("{r, echo=FALSE}", "R") && runs_in("r", "R"));
        assert!(!runs_in("{rust}", "R") && !runs_in("bash", "python"));
    }

    #[test]
    fn notebooks_are_written_back_byte_for_byte() {
        for raw in [JUPYTER, COLAB] {
            let nb = Notebook::parse(raw).unwrap();
            assert_eq!(nb.to_json(), raw);
            let v = nb.view();
            assert_eq!(
                nb.with_view(&v.text, Some(&v.cells)).to_json(),
                raw,
                "through the text view"
            );
            assert_eq!(
                nb.with_view(&v.text, None).to_json(),
                raw,
                "without a cell map"
            );
        }
        let colab = Notebook::parse(COLAB).unwrap();
        assert_eq!(
            colab.style,
            Style {
                indent: Some(2),
                spaced: false,
                final_newline: false
            }
        );
    }

    #[test]
    fn the_text_view_is_markdown_with_fenced_code() {
        let nb = Notebook::parse(JUPYTER).unwrap();
        let v = nb.view();
        assert!(v.text.starts_with("---\ntags: [report, plotly]\naliases: [Growth report]\n---\n\n# Growth report\n\nBased on"), "{}", v.text);
        assert!(
            v.text.contains("\n\n```python\nimport pandas as pd\n"),
            "{}",
            v.text
        );
        // A code cell holding ``` gets a longer fence.
        assert!(
            v.text
                .contains("\n````python\ndf.plot()\n```not a fence```\n````\n"),
            "{}",
            v.text
        );
        assert!(
            v.text
                .ends_with("See [[Methods#Sampling]].\n\n\n```python\n\n```"),
            "{:?}",
            v.text
        );
        let kinds: Vec<CellKind> = v.cells.iter().map(|c| c.kind).collect();
        use CellKind::*;
        assert_eq!(
            kinds,
            [Raw, Markdown, Code, Code, Code, Code, Markdown, Code]
        );
        assert_eq!(
            v.cells[1],
            CellSpan {
                kind: Markdown,
                start: 5,
                key: Some("5e6f7a8b".into())
            }
        );
        let lines: Vec<&str> = v.text.split('\n').collect();
        for c in &v.cells[1..] {
            assert_eq!(
                lines[c.start as usize - 1],
                "",
                "a blank line before each cell"
            );
        }
        assert_eq!(lines[v.cells[2].start as usize], "```python");
        // The parser sees the frontmatter, links, tags and tasks, and not the code.
        let note = crate::parse::parse_markdown(&v.text);
        assert_eq!(note.aliases, ["Growth report"]);
        assert!(
            note.tags.contains(&"analysis".to_string())
                && note.tags.contains(&"report".to_string())
        );
        let targets: Vec<&str> = note.links.iter().map(|l| l.target.as_str()).collect();
        assert_eq!(targets, ["Field data", "chart.png", "Methods"]);
        assert_eq!(note.items.iter().filter(|i| i.task.is_some()).count(), 2);
        assert_eq!(note.headings[0].text, "Growth report");
    }

    #[test]
    fn an_edit_changes_only_its_cell() {
        let nb = Notebook::parse(JUPYTER).unwrap();
        let v = nb.view();
        let text = v
            .text
            .replace("- [ ] Check the outliers", "- [x] Check the outliers");
        let out = nb.with_view(&text, None).to_json();
        let diff: Vec<(&str, &str)> = JUPYTER
            .lines()
            .zip(out.lines())
            .filter(|(a, b)| a != b)
            .collect();
        assert_eq!(
            diff,
            [(
                "    \"- [ ] Check the outliers 📅 2026-12-01\\n\",",
                "    \"- [x] Check the outliers 📅 2026-12-01\\n\","
            )]
        );
        // A line that becomes two (a recurring task's next occurrence) moves the cells below.
        let two = v.text.replace(
            "- [ ] Check the outliers 📅 2026-12-01",
            "- [ ] Next\n- [x] Done",
        );
        let nb2 = nb.with_view(&two, None);
        assert_eq!(nb2.cells().len(), 8);
        assert_eq!(
            text_of(nb2.cells()[2].get("source")),
            text_of(nb.cells()[2].get("source"))
        );
        assert!(text_of(nb2.cells()[1].get("source")).contains("- [ ] Next\n- [x] Done\n"));
        // Code edits keep the outputs; the editor decides when they are out of date.
        let code = v.text.replace("df.head()", "df.tail()");
        let nb3 = nb.with_view(&code, None);
        assert_eq!(text_of(nb3.cells()[3].get("source")), "df.tail()");
        assert_eq!(nb3.cells()[3].get("outputs"), nb.cells()[3].get("outputs"));
        assert_eq!(
            nb3.cells()[3].get("source"),
            Some(&J::Arr(vec![J::Str("df.tail()".into())]))
        );
    }

    #[test]
    fn cells_split_merge_and_change_kind() {
        let nb = Notebook::parse(JUPYTER).unwrap();
        let v = nb.view();
        // Split the Notes cell: a new cell starting at its "See …" line.
        let notes = &v.cells[6];
        let mut lines: Vec<String> = v.text.split('\n').map(str::to_string).collect();
        let at = notes.start as usize + 2;
        lines.insert(at, String::new());
        let mut cells = v.cells.clone();
        for c in &mut cells[7..] {
            c.start += 1;
        }
        cells.insert(
            7,
            CellSpan {
                kind: CellKind::Markdown,
                start: at as u32 + 1,
                key: None,
            },
        );
        let split = nb.with_view(&lines.join("\n"), Some(&cells));
        assert_eq!(split.cells().len(), 9);
        assert_eq!(text_of(split.cells()[6].get("source")), "## Notes\n");
        assert_eq!(
            text_of(split.cells()[7].get("source")),
            "See [[Methods#Sampling]].\n"
        );
        let id = split.cells()[7].get("id").and_then(J::as_str).unwrap();
        assert_eq!(id.len(), 8);
        assert_eq!(split.view().cells[7].key.as_deref(), Some(id));
        // Merge it back as the editor does: drop the span and the blank line before it.
        let sv = split.view();
        let mut merged_cells = sv.cells.clone();
        let gone = merged_cells.remove(7);
        for c in &mut merged_cells[7..] {
            c.start -= 1;
        }
        let mut merged_lines: Vec<&str> = sv.text.split('\n').collect();
        merged_lines.remove(gone.start as usize - 1);
        let merged = split.with_view(&merged_lines.join("\n"), Some(&merged_cells));
        assert_eq!(merged.cells().len(), 8);
        assert_eq!(
            text_of(merged.cells()[6].get("source")),
            "## Notes\n\nSee [[Methods#Sampling]].\n"
        );
        // A code cell made Markdown loses its outputs; a Markdown cell made code gets fences.
        let mut kinds = v.cells.clone();
        kinds[5].kind = CellKind::Markdown;
        let md = nb.with_view(&v.text, Some(&kinds));
        let c = &md.cells()[5];
        assert_eq!(c.get("cell_type").and_then(J::as_str), Some("markdown"));
        assert!(c.get("outputs").is_none() && c.get("execution_count").is_none());
        assert_eq!(text_of(c.get("source")), "```python\n1 / 0\n```");
        // New cells in a notebook without ids get none.
        let colab = Notebook::parse(COLAB).unwrap();
        let cv = colab.view();
        let text = format!("{}\n\nnew text", cv.text);
        let mut spans = cv.cells.clone();
        spans.push(CellSpan {
            kind: CellKind::Markdown,
            start: text.split('\n').count() as u32 - 1,
            key: None,
        });
        let added = colab.with_view(&text, Some(&spans));
        assert!(added.cells()[2].get("id").is_none());
        assert_eq!(
            added.cells()[2].get("source"),
            Some(&J::Arr(vec![J::Str("new text".into())]))
        );
    }

    #[test]
    fn frontmatter_goes_to_a_raw_cell() {
        let colab = Notebook::parse(COLAB).unwrap();
        let v = colab.view();
        let text = crate::yamlw::set_property(
            &v.text,
            "status",
            Some(&serde_yaml_ng::Value::String("draft".into())),
        );
        assert!(
            text.starts_with("---\nstatus: draft\n---\n# Quick look"),
            "{text}"
        );
        let nb = colab.with_view(&text, None);
        assert_eq!(nb.cells().len(), 3);
        assert_eq!(
            nb.cells()[0].get("cell_type").and_then(J::as_str),
            Some("raw")
        );
        assert_eq!(
            text_of(nb.cells()[0].get("source")),
            "---\nstatus: draft\n---"
        );
        assert_eq!(
            text_of(nb.cells()[1].get("source")),
            "# Quick look\nLinks to [[Growth report.ipynb]]."
        );
        let again = nb.view();
        assert!(
            again
                .text
                .starts_with("---\nstatus: draft\n---\n\n# Quick look")
        );
        let note = crate::parse::parse_markdown(&again.text);
        assert_eq!(note.frontmatter.unwrap()["status"], "draft");
    }

    #[test]
    fn outputs_as_search_text() {
        let nb = Notebook::parse(JUPYTER).unwrap();
        let texts = nb.output_texts();
        let v = nb.view();
        let lines: Vec<&str> = v.text.split('\n').collect();
        assert_eq!(
            texts[0].1, "loading… 100%\nrows: 3\n",
            "a progress bar shows its last state"
        );
        assert_eq!(
            lines[texts[0].0 as usize], "```",
            "anchored at the cell's closing fence"
        );
        assert!(texts[1].1.contains("Kraków     1.5"));
        assert_eq!(texts[2].1, "<Figure size 640x480 with 1 Axes>");
        assert!(
            texts[3]
                .1
                .starts_with("ZeroDivisionError: division by zero\n---"),
            "{}",
            texts[3].1
        );
        assert!(!texts[3].1.contains('\u{1b}'));
        let (text, view_lines, anchors) = search_text(JUPYTER, true).unwrap();
        assert_eq!(view_lines, lines.len());
        assert_eq!(text.split('\n').count(), view_lines + anchors.len());
        assert!(search_text(JUPYTER, false).unwrap().2.is_empty());
        let fm = serde_json::json!({ "search-outputs": false });
        assert!(!outputs_searched(Some(&fm), true));
        assert!(outputs_searched(None, true));
    }

    #[test]
    fn json_is_written_as_jupyter_and_javascript_do() {
        let j: J = serde_json::from_str(r#"{"b":[1,2.5,{}],"a":"x\u001b\"é","c":[]}"#).unwrap();
        let mut s = String::new();
        write_json(
            &mut s,
            &j,
            &Style {
                indent: None,
                spaced: false,
                final_newline: false,
            },
            0,
        );
        assert_eq!(s, r#"{"b":[1,2.5,{}],"a":"x\u001b\"é","c":[]}"#);
        let mut p = String::new();
        write_json(&mut p, &j, &Style::JUPYTER, 0);
        assert_eq!(
            p,
            "{\n \"b\": [\n  1,\n  2.5,\n  {}\n ],\n \"a\": \"x\\u001b\\\"é\",\n \"c\": []\n}"
        );
        assert!(
            Notebook::parse(r#"{"cells": [], "nbformat": 3}"#)
                .unwrap_err()
                .contains("version 3")
        );
        assert!(Notebook::parse("[]").is_err());
        let empty = Notebook::empty();
        assert_eq!(empty.view().text, "");
        assert_eq!(empty.with_view("", None).cells().len(), 0);
        let one = empty.with_view("# Hi", None);
        assert_eq!(one.cells().len(), 1);
        assert!(
            one.to_json()
                .contains("\"cell_type\": \"markdown\",\n   \"id\": ")
        );
    }

    #[test]
    fn a_notebook_from_markdown() {
        let md = "---\ntags: [a]\n---\n# Title\n\nText with [[Link]].\n\n```python\nx = 1\n```\n\n```bash\n```python\nnot code\n```\n\n```{python}\nprint(x)\n```\n";
        let nb = Notebook::from_markdown(md, "python");
        let kinds: Vec<CellKind> = nb.cells().iter().map(kind_of).collect();
        use CellKind::*;
        assert_eq!(kinds, [Raw, Markdown, Code, Markdown, Code]);
        let src: Vec<String> = nb
            .cells()
            .iter()
            .map(|c| text_of(c.get("source")))
            .collect();
        assert_eq!(src[0], "---\ntags: [a]\n---");
        assert_eq!(src[1], "# Title\n\nText with [[Link]].");
        assert_eq!(src[2], "x = 1");
        assert_eq!(
            src[3], "```bash\n```python\nnot code\n```",
            "another language's block stays text"
        );
        assert_eq!(src[4], "print(x)");
        assert!(Notebook::from_markdown("", "python").cells().is_empty());
    }

    #[test]
    fn outputs_and_kernels_are_set_in_place() {
        let mut nb = Notebook::parse(JUPYTER).unwrap();
        assert_eq!(nb.kernel_name().as_deref(), Some("reports"));
        assert_eq!(
            nb.code_keys(),
            ["9c0d1e2f", "3a4b5c6d", "7e8f9a0b", "1c2d3e4f", "9e0f1a2b"]
        );
        assert_eq!(nb.code_of("3a4b5c6d").as_deref(), Some("df.head()"));
        assert_eq!(nb.code_of("5e6f7a8b"), None, "a Markdown cell has no code");
        let out = J::Obj(vec![
            ("name".into(), J::Str("stdout".into())),
            ("output_type".into(), J::Str("stream".into())),
            ("text".into(), line_list("42\n")),
        ]);
        assert!(nb.set_outputs("9e0f1a2b", vec![out], Some(5)));
        let json = nb.to_json();
        let changed: Vec<(&str, &str)> = JUPYTER
            .lines()
            .zip(json.lines())
            .filter(|(a, b)| a != b)
            .collect();
        assert_eq!(
            changed[0],
            (
                "   \"execution_count\": null,",
                "   \"execution_count\": 5,"
            )
        );
        assert!(json.contains("\"outputs\": [\n    {\n     \"name\": \"stdout\",\n     \"output_type\": \"stream\",\n     \"text\": [\n      \"42\\n\"\n     ]\n    }\n   ],"), "{json}");
        assert!(
            !nb.set_outputs(
                "9e0f1a2b",
                vec![nb.cells()[7].get("outputs").unwrap().as_arr().unwrap()[0].clone()],
                Some(5)
            ),
            "the same again changes nothing"
        );
        // A notebook without a kernel gets one in Jupyter's place and shape.
        let mut colab = Notebook::parse(COLAB).unwrap();
        assert!(colab.set_kernelspec("reports", "Python 3 (reports)", "python"));
        assert_eq!(colab.kernel_name().as_deref(), Some("reports"));
        assert!(!colab.set_kernelspec("reports", "Python 3 (reports)", "python"));
        let mut bare = Notebook::empty();
        assert!(bare.set_kernelspec("python3", "Python 3", "python"));
        assert!(
            bare.to_json().contains(
                "\"metadata\": {\n  \"kernelspec\": {\n   \"display_name\": \"Python 3\","
            )
        );
    }

    const NOTE: &str = "---\njupyter: reports\ntags: [report]\n---\n# Report\n\nIntro.\n\n```python\nx = 1\n```\n\n```bash\n```python\nnot a cell\n```\n\n```{python}\n#| label: fig-load\nplot(x)\n```\nEnd.";

    #[test]
    fn a_note_as_cells() {
        let cells = md_cells(NOTE, "python");
        let v: Vec<(CellKind, u32, u32, &str)> = cells
            .iter()
            .map(|c| (c.kind, c.start, c.end, c.source.as_str()))
            .collect();
        use CellKind::*;
        assert_eq!(
            v,
            [
                (Raw, 0, 3, "---\njupyter: reports\ntags: [report]\n---"),
                (Markdown, 4, 6, "# Report\n\nIntro."),
                (Code, 8, 10, "x = 1"),
                (Markdown, 12, 15, "```bash\n```python\nnot a cell\n```"),
                (Code, 17, 20, "#| label: fig-load\nplot(x)"),
                (Markdown, 21, 21, "End."),
            ]
        );
        let fm = serde_json::json!({ "jupyter": "reports" });
        assert_eq!(paired_kernel(Some(&fm)).as_deref(), Some("reports"));
        let jt = serde_json::json!({ "jupyter": { "kernelspec": { "name": "python3" } } });
        assert_eq!(paired_kernel(Some(&jt)).as_deref(), Some("python3"));
        assert_eq!(
            paired_kernel(Some(&serde_json::json!({ "jupyter": null }))).as_deref(),
            Some("")
        );
        assert_eq!(
            paired_kernel(Some(&serde_json::json!({ "tags": [] }))),
            None
        );
        assert_eq!(sidecar_path("Reports/Growth.md"), "Reports/_Growth.ipynb");
        assert_eq!(sidecar_path("Talk.qmd"), "_Talk.ipynb");
        assert_eq!(
            old_sidecar_path("Reports/Growth.md"),
            "Reports/Growth.ipynb"
        );
        assert_eq!(
            cell_label("#| echo: false\n#| label: 'fig-a'\nx"),
            Some("fig-a".into())
        );
        assert_eq!(cell_label("x\n#| label: late"), None);
        assert_eq!(fnv(""), "811c9dc5");
        assert_eq!(
            (fnv("a").as_str(), fnv("foobar").as_str()),
            ("e40c292c", "bf9cf968"),
            "FNV-1a's test values"
        );
        assert_eq!(fnv("x = 1"), fnv("x = 1"));
    }

    #[test]
    fn blocks_find_their_cells() {
        let old = [
            "a = 1",
            "#| label: chart\nplot(a)",
            "b = 2\nc = 3",
            "print(b)",
        ];
        // Reordered with a label, one edited in place, one inserted.
        let new = [
            "#| label: chart\nplot(a, 'r')",
            "a = 1",
            "b = 2\nc = 4",
            "brand_new()",
            "print(b)",
        ];
        assert_eq!(
            match_texts(&new, &old, true),
            [Some(1), Some(0), Some(2), None, Some(3)]
        );
        // A one-line edit between matched cells keeps its cell.
        assert_eq!(
            match_texts(
                &["a = 1", "hey", "print(b)"],
                &["a = 1", "hi", "print(b)"],
                true
            ),
            [Some(0), Some(1), Some(2)]
        );
        assert_eq!(match_texts(&["x"], &[], true), [None]);
    }

    #[test]
    fn a_sidecar_follows_its_note() {
        let (mut nb, keys) = Notebook::sync_from_md(
            None,
            NOTE,
            "Report.md",
            "python",
            Some(("reports", "Python 3 (reports)", "python")),
        );
        assert_eq!(nb.paired_to().as_deref(), Some("Report.md"));
        assert_eq!(nb.kernel_name().as_deref(), Some("reports"));
        assert_eq!(nb.cells().len(), 6);
        assert_eq!(keys.len(), 2);
        assert!(!nb.tampered());
        // Outputs come in for the first block.
        let out = J::Obj(vec![
            ("name".into(), J::Str("stdout".into())),
            ("output_type".into(), J::Str("stream".into())),
            ("text".into(), line_list("1\n")),
        ]);
        nb.set_outputs(&keys[0], vec![out.clone()], Some(1));
        nb.set_ran(&keys[0], "x = 1");
        nb.seal();
        let p = Notebook::paired_payload(NOTE, Some(&nb), "python");
        assert_eq!(
            (
                p[0]["key"].as_str(),
                p[0]["stale"].as_bool(),
                p[0]["execution_count"].as_i64()
            ),
            (Some(keys[0].as_str()), Some(false), Some(1))
        );
        assert_eq!(
            (p[0]["start"].as_u64(), p[1]["start"].as_u64()),
            (Some(8), Some(17))
        );
        // The code is edited: the outputs stay with the block, marked as from other code.
        let edited = NOTE.replace("x = 1", "x = 2");
        let p = Notebook::paired_payload(&edited, Some(&nb), "python");
        assert_eq!(
            (p[0]["key"].as_str(), p[0]["stale"].as_bool()),
            (Some(keys[0].as_str()), Some(true))
        );
        let (nb2, keys2) = Notebook::sync_from_md(Some(&nb), &edited, "Report.md", "python", None);
        assert_eq!(keys2, keys, "the cells keep their IDs");
        let c = nb2
            .cells()
            .iter()
            .find(|c| c.get("id").and_then(J::as_str) == Some(keys[0].as_str()))
            .unwrap();
        assert_eq!(text_of(c.get("source")), "x = 2");
        assert_eq!(
            c.get("outputs"),
            Some(&J::Arr(vec![out])),
            "and their outputs"
        );
        assert!(
            Notebook::paired_payload(&edited, Some(&nb2), "python")[0]["stale"]
                .as_bool()
                .unwrap(),
            "still from the old code"
        );
        // Edited outside Ox: the digest no longer matches.
        assert!(!nb2.tampered());
        let mut outside = nb2.clone();
        outside.set_outputs(&keys[1], vec![], Some(7));
        assert!(outside.tampered());
        // Unpaired, it is a notebook of its own.
        let mut own = nb2.clone();
        assert!(own.unpair());
        assert_eq!(own.paired_to(), None);
        assert!(!own.to_json().contains("\"ox\""));
        // Its search text puts outputs at the block's last line.
        let (text, lines, anchors) =
            paired_search_text("Growth.md", NOTE, &nb.to_json(), true).unwrap();
        assert_eq!(
            (lines, anchors.as_slice()),
            (NOTE.split('\n').count(), &[10u32, 10][..])
        );
        assert!(text.ends_with("\n1\n"));
        assert!(paired_search_text("No.md", "# No\n", &nb.to_json(), true).is_none());
    }

    #[test]
    fn line_maps_follow_inserts_and_deletes() {
        let a = ["a", "b", "c", "d"];
        assert_eq!(line_map(&a, &["a", "b", "c", "d"]), [0, 1, 2, 3]);
        assert_eq!(line_map(&a, &["x", "a", "b", "c", "d"]), [1, 2, 3, 4]);
        assert_eq!(line_map(&a, &["a", "c", "d"]), [0, 1, 1, 2]);
        assert_eq!(line_map(&a, &["a", "B1", "B2", "c", "d"]), [0, 1, 3, 4]);
    }
}
