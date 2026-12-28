//! Pandoc citations in notes: `[@smith2020]`, `[see @smith2020, p. 12; -@doe2021]`.
//!
//! Only citations in brackets count. A bare `@key` (Pandoc's in-text form) is too easily an
//! e-mail address or a mention, and the vault does not use it. Code, maths and comments are
//! skipped, as the other scanners skip them. Keys with Quarto's cross-reference prefixes
//! (`@fig-growth`, `@tbl-…`, `@sec-…`) are cross-references, not citations.

use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

/// One cited item: `see @smith2020, p. 12, emphasis added`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    pub key: String,
    /// Text before the key (`see`).
    pub prefix: String,
    /// A locator's kind (`page`, `chapter`, … as CSL names them) and its value (`12`, `33-35`).
    pub locator: Option<(String, String)>,
    /// Text after the key and locator (`, emphasis added`).
    pub suffix: String,
    /// `-@key`: the date without the author, for "Smith says (2020)".
    pub suppress_author: bool,
    /// Byte range of `@key` in the text scanned.
    pub key_start: usize,
    pub key_end: usize,
}

/// A bracketed citation: one or more items between `[` and `]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Group {
    /// Byte range of the brackets and what is between them.
    pub start: usize,
    pub end: usize,
    pub items: Vec<Item>,
}

const KEY_PUNCT: &str = ":.#$%&-+?<>~/";

fn key_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A key starting at `s[0]` (after the `@`): its length in bytes, and the key.
fn key_at(s: &str) -> Option<(usize, String)> {
    if let Some(inner) = s.strip_prefix('{') {
        let end = inner.find('}')?;
        let key = inner[..end].trim();
        return (!key.is_empty()).then(|| (end + 2, key.to_string()));
    }
    let mut chars = s.char_indices().peekable();
    let (_, first) = chars.next()?;
    if !key_char(first) {
        return None;
    }
    let mut len = first.len_utf8();
    while let Some((i, c)) = chars.next() {
        if key_char(c) {
            len = i + c.len_utf8();
        } else if KEY_PUNCT.contains(c) {
            // Punctuation counts only inside a key: `@smith:2020`, not the `.` ending a sentence.
            match chars.peek() {
                Some(&(_, n)) if key_char(n) => len = i + c.len_utf8(),
                _ => break,
            }
        } else {
            break;
        }
    }
    Some((len, s[..len].to_string()))
}

/// Locator terms, as Pandoc reads them in English, with the CSL locator each stands for.
const TERMS: &[(&str, &str)] = &[
    ("book", "book"),
    ("books", "book"),
    ("bk.", "book"),
    ("bks.", "book"),
    ("chapter", "chapter"),
    ("chapters", "chapter"),
    ("chap.", "chapter"),
    ("chaps.", "chapter"),
    ("ch.", "chapter"),
    ("column", "column"),
    ("columns", "column"),
    ("col.", "column"),
    ("cols.", "column"),
    ("figure", "figure"),
    ("figures", "figure"),
    ("fig.", "figure"),
    ("figs.", "figure"),
    ("folio", "folio"),
    ("folios", "folio"),
    ("fol.", "folio"),
    ("fols.", "folio"),
    ("number", "issue"),
    ("numbers", "issue"),
    ("no.", "issue"),
    ("nos.", "issue"),
    ("line", "line"),
    ("lines", "line"),
    ("l.", "line"),
    ("ll.", "line"),
    ("note", "note"),
    ("notes", "note"),
    ("n.", "note"),
    ("nn.", "note"),
    ("opus", "opus"),
    ("opera", "opus"),
    ("op.", "opus"),
    ("opp.", "opus"),
    ("page", "page"),
    ("pages", "page"),
    ("p.", "page"),
    ("pp.", "page"),
    ("paragraph", "paragraph"),
    ("paragraphs", "paragraph"),
    ("para.", "paragraph"),
    ("paras.", "paragraph"),
    ("¶¶", "paragraph"),
    ("¶", "paragraph"),
    ("part", "part"),
    ("parts", "part"),
    ("pt.", "part"),
    ("pts.", "part"),
    ("section", "section"),
    ("sections", "section"),
    ("sec.", "section"),
    ("secs.", "section"),
    ("§§", "section"),
    ("§", "section"),
    ("sub verbo", "sub-verbo"),
    ("sub verbis", "sub-verbo"),
    ("s.v.", "sub-verbo"),
    ("s.vv.", "sub-verbo"),
    ("verse", "verse"),
    ("verses", "verse"),
    ("v.", "verse"),
    ("vv.", "verse"),
    ("volume", "volume"),
    ("volumes", "volume"),
    ("vol.", "volume"),
    ("vols.", "volume"),
];

/// A locator's value: numbers or roman numerals, with ranges and lists (`33-35, 38`, `iv & vi`).
static VALUE: LazyLock<Regex> = LazyLock::new(|| {
    let tok = r"(?:[0-9]+[a-zA-Z]?|[ivxlcdm]+|[IVXLCDM]+)\b";
    let one = format!(r"{tok}(?:\s*[-–—]\s*{tok})?");
    Regex::new(&format!(r"^{one}(?:\s*(?:,|&|and)\s*{one})*")).unwrap()
});

/// Split what follows a key into a locator and the rest: `p. 33-35, emphasis added` →
/// `(page, 33-35)` and `, emphasis added`. A bare number is a page.
fn locator(s: &str) -> (Option<(String, String)>, String) {
    let t = s.trim_start();
    let lower = t.to_lowercase();
    let mut best: Option<(&str, &str)> = None;
    for (term, kind) in TERMS {
        if lower.starts_with(term) && best.is_none_or(|(b, _)| term.len() > b.len()) {
            // A word must end there ("pages", not the "page" of "pageant").
            let next = t[term.len()..].chars().next();
            let ends = term.ends_with('.')
                || term.ends_with('¶')
                || term.ends_with('§')
                || next.is_none_or(|c| !c.is_alphabetic());
            if ends {
                best = Some((term, kind));
            }
        }
    }
    let (kind, rest) = match best {
        Some((term, kind)) => (kind, t[term.len()..].trim_start()),
        None if t.starts_with(|c: char| c.is_ascii_digit()) => ("page", t),
        None => return (None, s.trim().to_string()),
    };
    if let Some(inner) = rest.strip_prefix('{')
        && let Some(end) = inner.find('}')
    {
        return (
            Some((kind.into(), inner[..end].trim().to_string())),
            inner[end + 1..].trim_end().to_string(),
        );
    }
    match VALUE.find(rest) {
        Some(m) => (
            Some((kind.into(), m.as_str().trim().to_string())),
            rest[m.end()..].trim_end().to_string(),
        ),
        None => (None, s.trim().to_string()),
    }
}

/// The citation whose `[` is at `text[at]`, if that bracket holds one.
pub fn group_at(text: &str, at: usize) -> Option<Group> {
    let b = text.as_bytes();
    if b.get(at) != Some(&b'[') || b.get(at + 1) == Some(&b'[') {
        return None;
    }
    if at > 0 && matches!(b[at - 1], b'!' | b'[' | b'\\') {
        return None;
    }
    let mut close = None;
    let mut j = at + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 1,
            b'\n' | b'[' => return None,
            b']' => {
                close = Some(j);
                break;
            }
            _ => {}
        }
        j += 1;
    }
    let close = close?;
    // `[@key](url)` and `[@key][ref]` are links; `[@key]: …` defines one.
    if matches!(b.get(close + 1), Some(b'(' | b'[')) {
        return None;
    }
    let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    if b.get(close + 1) == Some(&b':') && text[line_start..at].trim().is_empty() {
        return None;
    }
    let inner_start = at + 1;
    let inner = &text[inner_start..close];
    if !inner.contains('@') {
        return None;
    }
    let mut items = Vec::new();
    let mut part_start = 0;
    for part in inner.split(';') {
        let base = inner_start + part_start;
        part_start += part.len() + 1;
        items.push(item(part, base)?);
    }
    // `[@fig-growth]` is a Quarto cross-reference, not a citation (pandoc.rs).
    items.retain(|it| crate::pandoc::crossref_kind(&it.key).is_none());
    if items.is_empty() {
        return None;
    }
    Some(Group {
        start: at,
        end: close + 1,
        items,
    })
}

/// One `;`-separated part of a citation: `see @key, p. 3`.
fn item(part: &str, base: usize) -> Option<Item> {
    let mut search = 0;
    while let Some(p) = part[search..].find('@').map(|p| p + search) {
        let before = &part[..p];
        let (suppress, prefix_end) = match before.strip_suffix('-') {
            Some(b) if b.trim_end().len() == b.len() || b.is_empty() => (true, b.len()),
            _ => (false, p),
        };
        let starts_word = before.is_empty()
            || before.ends_with(char::is_whitespace)
            || (suppress
                && (part[..prefix_end].is_empty()
                    || part[..prefix_end].ends_with(char::is_whitespace)));
        if starts_word && let Some((len, key)) = key_at(&part[p + 1..]) {
            let after = &part[p + 1 + len..];
            let after = after.trim_start();
            let after = after.strip_prefix(',').unwrap_or(after);
            let (locator, suffix) = locator(after);
            return Some(Item {
                key,
                prefix: part[..prefix_end].trim().to_string(),
                locator,
                suffix,
                suppress_author: suppress,
                key_start: base + p,
                key_end: base + p + 1 + len,
            });
        }
        search = p + 1;
    }
    None
}

/// Every citation in a note's text, skipping frontmatter, code, maths and comments.
pub fn scan(text: &str) -> Vec<Group> {
    let mut out = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut in_math = false;
    let mut in_comment = false;
    let mut pos = 0;
    let mut first = true;
    let mut in_frontmatter = false;
    for line in text.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let body = line.trim_end_matches(['\n', '\r']);
        if first {
            first = false;
            if body.trim_end() == "---" {
                in_frontmatter = true;
                continue;
            }
        }
        if in_frontmatter {
            if matches!(body.trim_end(), "---" | "...") {
                in_frontmatter = false;
            }
            continue;
        }
        let t = body.trim_start();
        if let Some((c, n)) = fence {
            let run = t.chars().take_while(|&x| x == c).count();
            if run >= n && t[run * c.len_utf8()..].trim().is_empty() {
                fence = None;
            }
            continue;
        }
        if in_math {
            if body.contains("$$") {
                in_math = false;
            }
            continue;
        }
        if !in_comment && body.len() - t.len() <= 3 {
            for c in ['`', '~'] {
                let run = t.chars().take_while(|&x| x == c).count();
                if run >= 3 {
                    fence = Some((c, run));
                }
            }
            if fence.is_some() {
                continue;
            }
            if let Some(rest) = t.strip_prefix("$$") {
                if !rest.contains("$$") {
                    in_math = true;
                }
                continue;
            }
        }
        scan_line(text, start, start + body.len(), &mut in_comment, &mut out);
    }
    out
}

fn scan_line(text: &str, from: usize, to: usize, in_comment: &mut bool, out: &mut Vec<Group>) {
    let b = text.as_bytes();
    let mut i = from;
    while i < to {
        if *in_comment {
            match text[i..to].find("%%") {
                Some(p) => {
                    *in_comment = false;
                    i += p + 2;
                    continue;
                }
                None => return,
            }
        }
        match b[i] {
            b'\\' => i += 1 + text[i + 1..].chars().next().map_or(0, char::len_utf8),
            b'`' => {
                let n = b[i..to].iter().take_while(|&&x| x == b'`').count();
                let fence = &text[i..i + n];
                let mut j = i + n;
                let mut end = i + n;
                while let Some(p) = text[j..to].find(fence) {
                    let at = j + p;
                    let run = b[at..to].iter().take_while(|&&x| x == b'`').count();
                    if run == n {
                        end = at + n;
                        break;
                    }
                    j = at + run;
                }
                i = end;
            }
            b'$' => {
                let open = if b.get(i + 1) == Some(&b'$') { 2 } else { 1 };
                let delim = &text[i..i + open];
                match text[i + open..to].find(delim) {
                    Some(p) if p > 0 && !b[i + open].is_ascii_whitespace() => {
                        i += open + p + open;
                    }
                    _ => i += open,
                }
            }
            b'%' if b.get(i + 1) == Some(&b'%') => {
                i += 2;
                *in_comment = true;
            }
            b'[' => match group_at(&text[..to], i) {
                Some(g) => {
                    i = g.end;
                    out.push(g);
                }
                None => i += 1,
            },
            _ => i += text[i..].chars().next().map_or(1, char::len_utf8),
        }
    }
}

/// The keys a text cites, each once, in order.
pub fn keys(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for g in scan(text) {
        for it in g.items {
            if !out.contains(&it.key) {
                out.push(it.key);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (prefix, key, locator, suffix, suppress author) of each item.
    type Row = (String, String, Option<(String, String)>, String, bool);

    fn items(text: &str) -> Vec<Vec<Row>> {
        scan(text)
            .into_iter()
            .map(|g| {
                g.items
                    .into_iter()
                    .map(|i| (i.prefix, i.key, i.locator, i.suffix, i.suppress_author))
                    .collect()
            })
            .collect()
    }

    fn loc(k: &str, v: &str) -> Option<(String, String)> {
        Some((k.into(), v.into()))
    }

    #[test]
    fn a_backslash_before_any_letter() {
        assert_eq!(keys("a \\é \\[@no] [@yes] \\"), ["yes"]);
    }

    #[test]
    fn cross_references_are_not_citations() {
        assert_eq!(
            keys("As [@fig-growth] shows, and [@tbl-a; @smith2020], see [@sec-intro]."),
            ["smith2020"]
        );
        assert!(scan("[@fig-a; @fig-b]").is_empty());
        // Not a cross-reference prefix: still a citation.
        assert_eq!(keys("[@figueroa2020]"), ["figueroa2020"]);
    }

    #[test]
    fn pandoc_citations() {
        let t = "As shown [@smith2020]. See [see @smith2020, p. 12; also @doe2021, chap. 3, emphasis added] and [-@doe2021, pp. 33-35, 38].";
        assert_eq!(
            items(t),
            vec![
                vec![("".into(), "smith2020".into(), None, "".into(), false)],
                vec![
                    (
                        "see".into(),
                        "smith2020".into(),
                        loc("page", "12"),
                        "".into(),
                        false
                    ),
                    (
                        "also".into(),
                        "doe2021".into(),
                        loc("chapter", "3"),
                        ", emphasis added".into(),
                        false
                    ),
                ],
                vec![(
                    "".into(),
                    "doe2021".into(),
                    loc("page", "33-35, 38"),
                    "".into(),
                    true
                )],
            ]
        );
        let g = &scan(t)[0];
        assert_eq!(&t[g.start..g.end], "[@smith2020]");
        assert_eq!(&t[g.items[0].key_start..g.items[0].key_end], "@smith2020");
    }

    #[test]
    fn keys_and_locators() {
        // Internal punctuation belongs to the key; a sentence's full stop does not.
        assert_eq!(
            keys("[@smith:2020.a] [@doe_2021.] [@{odd key}]"),
            ["smith:2020.a", "doe_2021", "odd key"]
        );
        assert_eq!(locator(" 33"), (loc("page", "33"), "".into()));
        assert_eq!(locator("sec. iv"), (loc("section", "iv"), "".into()));
        assert_eq!(
            locator("pages 3–5 and 9, passim"),
            (loc("page", "3–5 and 9"), ", passim".into())
        );
        assert_eq!(
            locator("vol. {II, part 3}"),
            (loc("volume", "II, part 3"), "".into())
        );
        assert_eq!(locator("emphasis mine"), (None, "emphasis mine".into()));
        assert_eq!(locator("pageant 3"), (None, "pageant 3".into()));
    }

    #[test]
    fn what_is_not_a_citation() {
        let t = "Mail [chris@example.com] or [x @ y]. A [[@smith2020]] wikilink, ![@img](a.png), [@a](http://x) and [@a][ref]. `[@code]` $[@math]$ %%[@comment]%% \\[@escaped]\n[@def]: http://x\n```\n[@fenced]\n```\n$$\n[@maths]\n$$\nA bare @smith2020 too. [see @a; and nothing]";
        assert!(scan(t).is_empty(), "{:?}", scan(t));
        let fm = "---\nref: \"[@inyaml]\"\n---\n[@body]";
        assert_eq!(keys(fm), ["body"]);
        assert_eq!(keys("~~~\n[@x]\n~~~\n[@y] %%\n[@z]\n%% [@w]"), ["y", "w"]);
    }
}
