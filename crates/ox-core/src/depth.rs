//! 3DMarkdown (3DMD): a depth axis for Markdown (spec v0.1, github.com/kjczarne/3dmd,
//! `docs/SPEC.md`). Content tagged `{dN}` / `{depth=N}` (a block, or the text before an inline
//! tag), or inside a span `{sdN}` … `{e}` (`{start depth=N}` … `{end}`), belongs to depth N;
//! rendering at depth N keeps untagged content and everything at depth N or less, drops the
//! rest, and removes the tags. Fenced code is left alone.
//!
//! This is a port of the reference implementation (`src/threedmd/parser.py` and `renderer.py`),
//! tested against its output (`testdata/3dmd/golden.json`), with two differences where the
//! reference does not do what the spec says: a block tag inside a span overrides the span for
//! that block (spec 3.2), and inline tags inside a tagged block are applied, not left in the
//! output (spec 4: "no depth tags present").

use regex::Regex;
use std::sync::LazyLock;

/// A run of text inside a block, with its depth (None: always shown).
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub depth: Option<u32>,
}

/// A Markdown block (paragraph, heading, list, code…) with its depth.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub raw: String,
    pub depth: Option<u32>,
    /// The block's text in runs, when some runs are tagged.
    pub spans: Vec<Span>,
    /// Fenced code, never changed.
    pub verbatim: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub blocks: Vec<Block>,
}

impl Document {
    /// The depths used in the document, in order.
    pub fn levels(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self
            .blocks
            .iter()
            .flat_map(|b| {
                b.depth
                    .into_iter()
                    .chain(b.spans.iter().filter_map(|s| s.depth))
            })
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

static BLOCK_TAG_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]*\{d(?:epth=)?(\d+)\}[ \t]*$").unwrap());
static SPAN_START_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]*\{(?:start[ \t]+depth=|sd)(\d+)\}[ \t]*$").unwrap());
static SPAN_END_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]*\{(?:end|e)\}[ \t]*$").unwrap());
/// What stops a tagged block early: a line starting with a block tag.
static TAG_AHEAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]*\{d(?:epth=)?\d+\}").unwrap());
static INLINE_MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{d(?:epth=)?(\d+)\}|\{(?:start[ \t]+depth=|sd)(\d+)\}|\{(?:end|e)\}").unwrap()
});
static PARAS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{2,}").unwrap());

/// Fenced code blocks as the reference finds them: a line starting with three or more ` or ~,
/// up to the first later line starting with the same fence.
fn fences(text: &str) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < b.len() {
        let line_start = pos == 0 || b[pos - 1] == b'\n';
        if line_start && (b[pos] == b'`' || b[pos] == b'~') {
            let c = b[pos];
            let run = b[pos..].iter().take_while(|&&x| x == c).count();
            if run >= 3 {
                let fence = &text[pos..pos + run];
                if let Some(nl) = text[pos..].find('\n').map(|i| pos + i) {
                    // The first "\n<fence>" after the opening line.
                    if let Some(k) = text[nl + 1..]
                        .match_indices('\n')
                        .map(|(i, _)| nl + 1 + i)
                        .find(|&k| text[k + 1..].starts_with(fence))
                    {
                        let end = k + 1 + fence.len();
                        out.push((pos, end));
                        pos = end;
                        continue;
                    }
                }
            }
        }
        pos += text[pos..].chars().next().map(char::len_utf8).unwrap_or(1);
    }
    out
}

/// Whether `s` (a block, trimmed) is one fenced code block.
fn is_fenced(s: &str) -> bool {
    matches!(fences(s).as_slice(), [(0, end)] if *end == s.len())
}

/// Spans of blocks as `{depth=N}` before each block they hold. A block tag inside a span
/// overrides it for its block.
fn expand_spans(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut active: Option<u32> = None;
    let mut at_block_start = true;
    for line in text.split('\n') {
        if let Some(c) = SPAN_START_LINE.captures(line) {
            active = c[1].parse().ok();
            at_block_start = true;
            continue;
        }
        if SPAN_END_LINE.is_match(line) {
            if active.is_some() {
                active = None;
                at_block_start = true;
            } else {
                out.push(line.to_string());
            }
            continue;
        }
        match active {
            Some(d) => {
                if line.trim().is_empty() {
                    at_block_start = true;
                    out.push(line.to_string());
                } else {
                    if at_block_start && !BLOCK_TAG_LINE.is_match(line) {
                        out.push(format!("{{depth={d}}}"));
                    }
                    at_block_start = false;
                    out.push(line.to_string());
                }
            }
            None => out.push(line.to_string()),
        }
    }
    out.join("\n")
}

/// Blocks with their depth: a block tag's line tags the text after it, up to a blank line or
/// the next block tag; other text splits on blank lines.
fn split_blocks(text: &str) -> Vec<(String, Option<u32>)> {
    let mut out = Vec::new();
    let paras = |s: &str, out: &mut Vec<(String, Option<u32>)>| {
        for p in PARAS.split(s) {
            let p = p.trim();
            if !p.is_empty() {
                out.push((p.to_string(), None));
            }
        }
    };
    let b = text.as_bytes();
    let mut last = 0;
    let mut scan = 0;
    while scan <= text.len() {
        // The next line start at or after `scan`.
        let line_start = if scan == 0 || b.get(scan - 1) == Some(&b'\n') {
            scan
        } else {
            match text[scan..].find('\n') {
                Some(i) => scan + i + 1,
                None => break,
            }
        };
        let Some(nl) = text[line_start..].find('\n').map(|i| line_start + i) else {
            break;
        };
        let Some(c) = BLOCK_TAG_LINE.captures(&text[line_start..nl]) else {
            scan = nl + 1;
            continue;
        };
        let depth: Option<u32> = c[1].parse().ok();
        let body = nl + 1;
        let mut q = body;
        while q < text.len() {
            if b[q] == b'\n' && (b.get(q + 1) == Some(&b'\n') || TAG_AHEAD.is_match(&text[q + 1..]))
            {
                break;
            }
            q += 1;
        }
        paras(&text[last..line_start], &mut out);
        out.push((text[body..q].trim().to_string(), depth));
        last = q;
        scan = q;
        if q >= text.len() {
            break;
        }
    }
    paras(&text[last..], &mut out);
    out
}

/// A block's text in runs: text before `{dN}` has depth N; `{sdN}` … `{e}` gives what is
/// between depth N (spans nest, and may carry on from the block before: `entry`). Returns the
/// runs and the span still open at the end.
fn inline(raw: &str, entry: Option<u32>) -> (Vec<Span>, Option<u32>) {
    let mut spans = Vec::new();
    let mut stack: Vec<u32> = entry.into_iter().collect();
    let mut pos = 0;
    for c in INLINE_MARKER.captures_iter(raw) {
        let m = c.get(0).unwrap();
        let before = &raw[pos..m.start()];
        if let Some(d) = c.get(1) {
            if !before.is_empty() {
                spans.push(Span {
                    text: before.into(),
                    depth: d.as_str().parse().ok(),
                });
            }
        } else {
            if !before.is_empty() {
                spans.push(Span {
                    text: before.into(),
                    depth: stack.last().copied(),
                });
            }
            match c.get(2) {
                Some(open) => stack.extend(open.as_str().parse::<u32>().ok()),
                None => {
                    stack.pop();
                }
            }
        }
        pos = m.end();
    }
    if pos < raw.len() {
        spans.push(Span {
            text: raw[pos..].into(),
            depth: stack.last().copied(),
        });
    }
    (spans, stack.last().copied())
}

pub fn parse(source: &str) -> Document {
    let source = source.replace("\r\n", "\n");
    // Fenced code out of the way, as opaque tokens.
    let mut vault: Vec<(String, String)> = Vec::new();
    let mut protected = String::new();
    let mut last = 0;
    for (i, (a, z)) in fences(&source).into_iter().enumerate() {
        let token = format!("\u{0}FENCE{i}\u{0}");
        protected.push_str(&source[last..a]);
        protected.push_str(&token);
        vault.push((token, source[a..z].to_string()));
        last = z;
    }
    protected.push_str(&source[last..]);
    let restore = |s: &str| {
        let mut s = s.to_string();
        for (t, orig) in &vault {
            if s.contains(t.as_str()) {
                s = s.replace(t.as_str(), orig);
            }
        }
        s
    };
    let mut blocks = Vec::new();
    let mut open: Option<u32> = None;
    for (raw, depth) in split_blocks(&expand_spans(&protected)) {
        let raw = restore(&raw);
        let verbatim = is_fenced(raw.trim());
        if verbatim {
            blocks.push(Block {
                raw,
                depth,
                spans: vec![],
                verbatim,
            });
            continue;
        }
        // Inline tags apply in tagged blocks too; an inline span open across a tagged block
        // carries on past it, as across others.
        let (spans, exit) = inline(&raw, if depth.is_some() { None } else { open });
        if depth.is_none() {
            open = exit;
        }
        let tagged = spans.iter().any(|s| s.depth.is_some());
        blocks.push(Block {
            raw,
            depth,
            spans: if tagged { spans } else { vec![] },
            verbatim,
        });
    }
    Document { blocks }
}

fn render_block(b: &Block, max: u32) -> Option<String> {
    if b.depth.is_some_and(|d| d > max) {
        return None;
    }
    if b.spans.is_empty() {
        return Some(b.raw.clone());
    }
    let text: String = b
        .spans
        .iter()
        .filter(|s| s.depth.is_none_or(|d| d <= max))
        .map(|s| s.text.as_str())
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The document at depth `max`: untagged content and content at `max` or less, tags removed.
pub fn render(doc: &Document, max: u32) -> String {
    doc.blocks
        .iter()
        .filter_map(|b| render_block(b, max))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Markdown text at depth `max` (all of it, tags removed, with `u32::MAX`). A note's
/// frontmatter is kept as it is.
pub fn render_text(text: &str, max: u32) -> String {
    match crate::parse::find_frontmatter(text) {
        Some((_, _, body, _)) => {
            let rendered = render(&parse(&text[body..]), max);
            format!(
                "{}\n{rendered}",
                text[..body].trim_end_matches(['\n', '\r'])
            )
        }
        None => render(&parse(text), max),
    }
}

/// Whether the text has depth tags (outside fenced code).
pub fn has_tags(text: &str) -> bool {
    text.contains('{') && !parse(text).levels().is_empty()
}

static ANY_MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{d(?:epth=)?\d+\}|\{(?:start[ \t]+depth=|sd)\d+\}|\{(?:end|e)\}").unwrap()
});

/// A line without its depth tags (for search snippets of notes that use them).
pub fn strip_markers(line: &str) -> String {
    ANY_MARKER.replace_all(line, "").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = include_str!("../testdata/3dmd/golden.json");

    /// Where Ox follows the spec and the reference does not (see the module's notes).
    fn spec_cases() -> Vec<(&'static str, u32, &'static str)> {
        vec![
            ("tag_in_span", 2, "Span A.\n\nSpan B.\n\nOut."),
            (
                "tag_in_span",
                3,
                "Span A.\n\nInner deep.\n\nSpan B.\n\nOut.",
            ),
            // The text before a trailing tag has its depth.
            ("inline_in_tagged", 2, "tag.\n\nPlain."),
            (
                "inline_in_tagged",
                3,
                "Tagged block with inline tag.\n\nPlain.",
            ),
        ]
    }

    #[test]
    fn renders_as_the_reference_does() {
        let golden: serde_json::Value = serde_json::from_str(GOLDEN).unwrap();
        let special: Vec<&str> = spec_cases().iter().map(|c| c.0).collect();
        let mut checked = 0;
        for (name, case) in golden.as_object().unwrap() {
            if special.contains(&name.as_str()) {
                continue;
            }
            let doc = parse(case["source"].as_str().unwrap());
            let levels: Vec<u32> = case["levels"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u32)
                .collect();
            assert_eq!(doc.levels(), levels, "{name}: levels");
            for (d, want) in case["render"].as_object().unwrap() {
                let got = render(&doc, d.parse().unwrap());
                assert_eq!(got, want.as_str().unwrap(), "{name} at depth {d}");
                checked += 1;
            }
        }
        assert!(checked >= 100, "{checked}");
    }

    #[test]
    fn follows_the_spec_where_the_reference_does_not() {
        let golden: serde_json::Value = serde_json::from_str(GOLDEN).unwrap();
        for (name, d, want) in spec_cases() {
            let doc = parse(golden[name]["source"].as_str().unwrap());
            assert_eq!(render(&doc, d), want, "{name} at depth {d}");
        }
        assert_eq!(
            parse(golden["tag_in_span"]["source"].as_str().unwrap()).levels(),
            [2, 3]
        );
        // Inside a tagged block, depth 2 keeps the text before the deeper inline tag.
        let doc = parse("{d2}\nKeep{d3} drop.\n");
        assert_eq!(render(&doc, 1), "");
        assert_eq!(render(&doc, 2), "drop.");
    }

    #[test]
    fn frontmatter_tags_and_snippets() {
        let note = "---\ntags: [x]\n---\nTop.{d1} Detail.{d3}\n\n{d2}\nMiddle.\n";
        assert_eq!(render_text(note, 1), "---\ntags: [x]\n---\nTop.");
        assert_eq!(
            render_text(note, u32::MAX),
            "---\ntags: [x]\n---\nTop. Detail.\n\nMiddle."
        );
        assert!(has_tags(note));
        assert!(!has_tags("```\n{d2}\n```\n"), "tags in code do not count");
        assert!(!has_tags("No tags {here}."));
        assert_eq!(
            strip_markers("Text{d2} and {sd3}more{e}."),
            "Text and more."
        );
    }
}
