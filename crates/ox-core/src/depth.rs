//! 3DMarkdown (3DMD): a depth axis for Markdown (spec 1.0, github.com/kjczarne/3dmd,
//! `docs/SPEC.md`). Content tagged `{dN}` / `{depth=N}` (a block, or the text before an inline
//! tag, back to the previous tag or the start of its paragraph, list item, heading or table
//! row), or inside a span `{sdN}` … `{e}` (`{start depth=N}` … `{end}`), belongs to depth N;
//! rendering at depth N keeps untagged content and everything at depth N or less, drops the
//! rest, and removes the tags. Fenced code, inline code and TeX math are left alone.
//!
//! This is a port of the reference implementation, threedmd 1.0 (`src/threedmd/parser.py` and
//! `renderer.py`), tested against its output (`testdata/3dmd/golden.json`, made by
//! `testdata/3dmd/generate.py`).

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
/// A line that starts a Markdown element of its own within a block: a list item, an ATX heading
/// or a table row, maybe in a blockquote. A trailing tag reaches back no further (spec 3.4).
static ELEMENT_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[ \t]*(?:>[ \t]?)*(?:(#{1,6}(?:[ \t]|$))|[-*+][ \t]|\d{1,9}[.)][ \t]|\|)")
        .unwrap()
});
static DIGIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d").unwrap());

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

/// Whether a blank line starts at `i`: a newline, spaces or tabs, and another newline.
fn blank_at(b: &[u8], i: usize) -> bool {
    b.get(i) == Some(&b'\n') && {
        let k = i
            + 1
            + b[i + 1..]
                .iter()
                .take_while(|&&c| c == b' ' || c == b'\t')
                .count();
        b.get(k) == Some(&b'\n')
    }
}

/// Whitespace as Python's `\s` has it (`str.isspace`).
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Inline code as the reference finds it: a run of backticks (not after a backslash), then at
/// least one character, up to a run of exactly as many, within a paragraph.
fn code_spans(text: &str) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut p = 0;
    while p < b.len() {
        if b[p] == b'`' && (p == 0 || !matches!(b[p - 1], b'`' | b'\\')) {
            let ticks = b[p..].iter().take_while(|&&c| c == b'`').count();
            let mut q = p + ticks;
            let mut end = None;
            while q < b.len() && !blank_at(b, q) {
                q += 1;
                let run = b[q..].iter().take_while(|&&c| c == b'`').count();
                if b[q - 1] != b'`' && run == ticks {
                    end = Some(q + ticks);
                    break;
                }
            }
            if let Some(e) = end {
                out.push((p, e));
                p = e;
                continue;
            }
        }
        p += 1;
    }
    out
}

/// TeX math as the reference (and Pandoc) finds it: `$$…$$`, or `$…$` where the opening `$` is
/// not followed by a space and the closing one not preceded by one or followed by a digit, so
/// that "$5 and $10" is not math. Neither runs across a blank line.
fn math_spans(text: &str) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut p = 0;
    while p < b.len() {
        if b[p] == b'$'
            && (p == 0 || !matches!(b[p - 1], b'$' | b'\\'))
            && let Some(e) = math_at(text, p)
        {
            out.push((p, e));
            p = e;
            continue;
        }
        p += 1;
    }
    out
}

fn math_at(text: &str, p: usize) -> Option<usize> {
    let b = text.as_bytes();
    if b.get(p + 1) == Some(&b'$') {
        // Display math: no `$` inside, closed by `$$`.
        let mut q = p + 2;
        if q >= b.len() || b[q] == b'$' {
            return None;
        }
        while q < b.len() && b[q] != b'$' {
            if blank_at(b, q) {
                return None;
            }
            q += 1;
        }
        return (b.get(q + 1) == Some(&b'$')).then_some(q + 2);
    }
    let first = text[p + 1..].chars().next()?;
    if py_space(first) {
        return None;
    }
    let mut q = p + 1;
    loop {
        match *b.get(q)? {
            b'$' => return None,
            b'\\' => {
                if matches!(b.get(q + 1), None | Some(b'\n')) {
                    return None;
                }
                q += 1 + text[q + 1..].chars().next()?.len_utf8();
            }
            b'\n' => {
                if blank_at(b, q) {
                    return None;
                }
                q += 1;
            }
            _ => q += text[q..].chars().next()?.len_utf8(),
        }
        if b.get(q) == Some(&b'$') {
            let before = text[..q].chars().next_back()?;
            if !py_space(before) && before != '\\' && !DIGIT.is_match(&text[q + 1..]) {
                return Some(q + 1);
            }
        }
    }
}

/// Finds regions of a text: their starts and ends.
type Scanner = fn(&str) -> Vec<(usize, usize)>;

/// Regions never read for tags, as opaque tokens: fenced code (with `fenced`), then inline code,
/// then maths. Returns the text and the tokens with what they stand for, in order.
fn protect(text: &str, fenced: bool) -> (String, Vec<(String, String)>) {
    let mut vault: Vec<(String, String)> = Vec::new();
    let mut text = text.to_string();
    let scanners: [Scanner; 3] = [fences, code_spans, math_spans];
    for scan in scanners.iter().skip(if fenced { 0 } else { 1 }) {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for (a, z) in scan(&text) {
            let token = format!("\u{0}VERBATIM{}\u{0}", vault.len());
            out.push_str(&text[last..a]);
            out.push_str(&token);
            vault.push((token, text[a..z].to_string()));
            last = z;
        }
        out.push_str(&text[last..]);
        text = out;
    }
    (text, vault)
}

/// The text with its tokens put back, newest first: maths may hold a token for code.
fn restore(text: &str, vault: &[(String, String)]) -> String {
    let mut s = text.to_string();
    for (token, orig) in vault.iter().rev() {
        if s.contains(token.as_str()) {
            s = s.replace(token.as_str(), orig);
        }
    }
    s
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

/// Where the elements of a block start: the newline before each list item, heading or table
/// row, and the one after a heading.
fn element_starts(raw: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut offset = 0;
    let mut after_heading = false;
    for line in raw.split('\n') {
        let m = ELEMENT_LINE.captures(line);
        if offset > 0 && (m.is_some() || after_heading) {
            starts.push(offset - 1);
        }
        after_heading = m.is_some_and(|c| c.get(1).is_some());
        offset += line.len() + 1;
    }
    starts
}

/// A block's text in runs: text before `{dN}` has depth N, back to the previous tag or the start
/// of its element (a list item, heading or table row: the newline before it goes with it);
/// `{sdN}` … `{e}` gives what is between depth N (spans nest, and may carry on from the block
/// before: `entry`). Returns the runs and the span still open at the end.
fn inline(raw: &str, entry: Option<u32>) -> (Vec<Span>, Option<u32>) {
    let mut spans = Vec::new();
    let mut stack: Vec<u32> = entry.into_iter().collect();
    let starts = element_starts(raw);
    let mut pos = 0;
    for c in INLINE_MARKER.captures_iter(raw) {
        let m = c.get(0).unwrap();
        let before = &raw[pos..m.start()];
        if let Some(d) = c.get(1) {
            let i = starts.partition_point(|&s| s < m.start());
            let start = match i.checked_sub(1).map(|i| starts[i]) {
                Some(s) if s > pos => s,
                _ => pos,
            };
            if start > pos {
                spans.push(Span {
                    text: raw[pos..start].into(),
                    depth: stack.last().copied(),
                });
            }
            if m.start() > start {
                spans.push(Span {
                    text: raw[start..m.start()].into(),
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
    // Code and maths out of the way, as opaque tokens.
    let (protected, vault) = protect(&source, true);
    let mut blocks = Vec::new();
    // An inline span still open carries on into the blocks after it, tagged or not.
    let mut open: Option<u32> = None;
    for (block, depth) in split_blocks(&expand_spans(&protected)) {
        let raw = restore(&block, &vault);
        if is_fenced(raw.trim()) {
            blocks.push(Block {
                raw,
                depth,
                spans: vec![],
                verbatim: true,
            });
            continue;
        }
        // Inline tags apply in tagged blocks too (spec 3.5), and never inside code or maths.
        let (mut spans, exit) = inline(&block, open);
        open = exit;
        for s in &mut spans {
            s.text = restore(&s.text, &vault);
        }
        // Runs whenever there is a marker, even one that changes nothing (a stray `{e}`), so
        // that no marker is left in the output.
        let marked = spans.iter().any(|s| s.depth.is_some()) || INLINE_MARKER.is_match(&block);
        blocks.push(Block {
            raw,
            depth,
            spans: if marked { spans } else { vec![] },
            verbatim: false,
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

/// A line without its depth tags (for search snippets of notes that use them). Code and maths
/// keep theirs.
pub fn strip_markers(line: &str) -> String {
    let (text, vault) = protect(line, false);
    restore(&ANY_MARKER.replace_all(&text, ""), &vault)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = include_str!("../testdata/3dmd/golden.json");

    #[test]
    fn renders_as_the_reference_does() {
        let golden: serde_json::Value = serde_json::from_str(GOLDEN).unwrap();
        let mut checked = 0;
        for (name, case) in golden.as_object().unwrap() {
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
        assert!(checked >= 300, "{checked}");
    }

    #[test]
    fn tags_inside_tagged_blocks_and_spans() {
        // Spec 3.5: both depths apply; a block tag inside a span overrides the span.
        let doc = parse("{d2}\nKeep{d3} drop{d2}.\n");
        assert_eq!(render(&doc, 1), "");
        assert_eq!(render(&doc, 2), "drop.");
        let doc = parse("{sd2}\nSpan.\n\n{d3}\nOverride.\n{e}\n");
        assert_eq!(doc.levels(), [2, 3]);
        assert_eq!(render(&doc, 2), "Span.");
        // A stray end or an empty span leaves nothing behind.
        assert_eq!(render(&parse("A {e}b {sd2}{e}c."), 1), "A b c.");
    }

    #[test]
    fn a_trailing_tag_stays_in_its_item_heading_or_row() {
        let at1 = |s: &str| render(&parse(s), 1);
        assert_eq!(at1("- one\n- two{d2}\n- three"), "- one\n- three");
        assert_eq!(at1("1. one\n   wraps{d2}\n2. two"), "2. two");
        assert_eq!(at1("- [ ] a\n- [x] b{d2}"), "- [ ] a");
        assert_eq!(at1("> - a\n> - b{d2}"), "> - a");
        assert_eq!(at1("## H\nText.{d2}\n## I"), "## H\n## I");
        assert_eq!(at1("| a |\n|---|\n| 1 |\n| 2 |{d2}"), "| a |\n|---|\n| 1 |");
        // Within a paragraph a tag still reaches across its lines.
        assert_eq!(at1("One{d1} two\nthree{d2}."), "One.");
    }

    #[test]
    fn code_and_maths_are_never_read_for_tags() {
        let at1 = |s: &str| render(&parse(s), 1);
        assert_eq!(at1("Use `x{d2}` here."), "Use `x{d2}` here.");
        assert_eq!(at1("Run ``a{e}`` now{d2}."), ".");
        assert_eq!(
            at1("$\\mathrm{e}^x$ and $x_{d2}$."),
            "$\\mathrm{e}^x$ and $x_{d2}$."
        );
        assert_eq!(at1("$$\n\\sum_{d1} x\n$$"), "$$\n\\sum_{d1} x\n$$");
        assert_eq!(at1("{d2}\nSee{d3}:\n```\nx = '{d3}'\n```"), "");
        assert_eq!(
            render(&parse("{d2}\nSee{d3}:\n```\nx = '{d3}'\n```"), 2),
            ":\n```\nx = '{d3}'\n```"
        );
        // Dollar amounts are not maths.
        assert_eq!(at1("It cost $5 and $10{d2}."), ".");
        assert!(!has_tags("Math: $x_{d2}$ and `{sd3}`."));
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
        assert_eq!(
            strip_markers("$\\mathrm{e}$ and `{d2}`{d3}."),
            "$\\mathrm{e}$ and `{d2}`."
        );
    }
}
