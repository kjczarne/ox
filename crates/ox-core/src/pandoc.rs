//! Pandoc's and Quarto's Markdown syntax, as far as Ox reads it (P13, memory/proposals/P13-quarto.md):
//! code-fence languages in braces, attribute blocks, fenced divs, cross-reference labels and
//! shortcodes. They work in every Markdown note, `.md` as well as `.qmd`. The editor keeps the
//! same rules in `ui/src/editor/pandoc.ts`.

use serde::Serialize;
use std::sync::LazyLock;

/// The language of a code fence's info string: `python` for ```` ```python ````,
/// ```` ```{python} ````, ```` ```{python echo=false} ````, ```` ```{.python} ```` and
/// ```` ```{r, echo=FALSE} ````. Empty when there is none.
pub fn fence_lang(info: &str) -> &str {
    let s = info.trim();
    let s = match s.strip_prefix('{') {
        Some(inner) => inner.trim_start().trim_start_matches('.'),
        None => s,
    };
    let end = s
        .find(|c: char| c.is_whitespace() || matches!(c, '}' | ',' | '{'))
        .unwrap_or(s.len());
    &s[..end]
}

/// Whether a fence's info string is in braces: Quarto runs ```` ```{python} ````, and shows
/// ```` ```python ```` as code.
pub fn fence_braced(info: &str) -> bool {
    info.trim_start().starts_with('{')
}

/// An attribute block, `{#id .class key=value}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Attrs {
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub kv: Vec<(String, String)>,
}

impl Attrs {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.kv
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|c| c == class)
    }
}

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.')
}

/// What is between `{` and `}`, as attributes: `#id`, `.class`, `key=value`, `key="two words"`,
/// and `-` for `.unnumbered`. `None` unless every word is one of these, so `{d2}` (a depth tag)
/// and braces in prose are not attributes.
pub fn parse_attrs(inner: &str) -> Option<Attrs> {
    let mut a = Attrs::default();
    let s = inner.trim();
    if s.is_empty() {
        return None;
    }
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('#') {
            let n = r.find(char::is_whitespace).unwrap_or(r.len());
            let id = &r[..n];
            if id.is_empty() || !id.chars().all(ident_char) || a.id.is_some() {
                return None;
            }
            a.id = Some(id.to_string());
            rest = &r[n..];
        } else if let Some(r) = rest.strip_prefix('.') {
            let n = r.find(char::is_whitespace).unwrap_or(r.len());
            let class = &r[..n];
            if class.is_empty() || !class.chars().all(ident_char) {
                return None;
            }
            a.classes.push(class.to_string());
            rest = &r[n..];
        } else if rest == "-" || rest.starts_with("- ") {
            a.classes.push("unnumbered".into());
            rest = &rest[1..];
        } else {
            let eq = rest.find('=')?;
            let key = &rest[..eq];
            if key.is_empty()
                || !key
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphabetic() || c == '_')
                || !key.chars().all(ident_char)
            {
                return None;
            }
            let v = &rest[eq + 1..];
            let (value, len) = match v.chars().next() {
                Some(q @ ('"' | '\'')) => {
                    let mut out = String::new();
                    let mut esc = false;
                    let mut end = None;
                    for (i, c) in v.char_indices().skip(1) {
                        if esc {
                            out.push(c);
                            esc = false;
                        } else if c == '\\' {
                            esc = true;
                        } else if c == q {
                            end = Some(i + 1);
                            break;
                        } else {
                            out.push(c);
                        }
                    }
                    (out, end?)
                }
                _ => {
                    let n = v.find(char::is_whitespace).unwrap_or(v.len());
                    (v[..n].to_string(), n)
                }
            };
            a.kv.push((key.to_string(), value));
            rest = &v[len..];
        }
        if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
            return None;
        }
        rest = rest.trim_start();
    }
    Some(a)
}

/// An attribute block at the end of `text` (a heading's, an image's, a table caption's):
/// where its `{` starts, with the spaces before it, and the attributes.
pub fn trailing_attrs(text: &str) -> Option<(usize, Attrs)> {
    let t = text.trim_end();
    if !t.ends_with('}') {
        return None;
    }
    let open = t.rfind('{')?;
    let attrs = parse_attrs(&t[open + 1..t.len() - 1])?;
    let start = t[..open].trim_end().len();
    Some((start, attrs))
}

/// A fenced div's fence: `::: {.callout-note}` or `::: warning` opens one, `:::` closes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DivFence {
    pub colons: usize,
    /// The opening fence's attributes; `None` for a closing fence. A single word is a class.
    pub attrs: Option<Attrs>,
}

/// The fenced-div fence on `line`, if it is one.
pub fn div_fence(line: &str) -> Option<DivFence> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let s = &line[indent..];
    let colons = s.bytes().take_while(|&b| b == b':').count();
    if colons < 3 {
        return None;
    }
    let rest = s[colons..].trim();
    if rest.is_empty() {
        return Some(DivFence {
            colons,
            attrs: None,
        });
    }
    // Attributes, or one word, maybe followed by more colons.
    let rest = rest.trim_end_matches(':').trim_end();
    let attrs = if let Some(inner) = rest.strip_prefix('{') {
        let inner = inner.strip_suffix('}')?;
        // `::: {}` is an empty attribute set, as in Pandoc: a plain div.
        if inner.trim().is_empty() {
            Attrs::default()
        } else {
            parse_attrs(inner)?
        }
    } else if !rest.is_empty() && rest.chars().all(ident_char) {
        Attrs {
            classes: vec![rest.to_string()],
            ..Attrs::default()
        }
    } else {
        return None;
    };
    Some(DivFence {
        colons,
        attrs: Some(attrs),
    })
}

/// The prefixes that make an id a cross-reference label (`fig-growth`), as Quarto has them.
pub const CROSSREF_PREFIXES: [&str; 16] = [
    "fig", "tbl", "sec", "eq", "lst", "thm", "lem", "cor", "prp", "cnj", "def", "exm", "exr",
    "sol", "rem", "alg",
];

/// The kind of a cross-reference label: `fig` for `fig-growth`.
pub fn crossref_kind(id: &str) -> Option<&'static str> {
    let (prefix, rest) = id.split_once('-')?;
    if rest.is_empty() {
        return None;
    }
    CROSSREF_PREFIXES.iter().copied().find(|p| *p == prefix)
}

/// What a reference to a label of this kind says: `Figure`, `Table`…
pub fn kind_word(kind: &str) -> &'static str {
    match kind {
        "fig" => "Figure",
        "tbl" => "Table",
        "sec" => "Section",
        "eq" => "Equation",
        "lst" => "Listing",
        "thm" => "Theorem",
        "lem" => "Lemma",
        "cor" => "Corollary",
        "prp" => "Proposition",
        "cnj" => "Conjecture",
        "def" => "Definition",
        "exm" => "Example",
        "exr" => "Exercise",
        "sol" => "Solution",
        "rem" => "Remark",
        "alg" => "Algorithm",
        _ => "",
    }
}

/// A cross-reference label in a note: a figure, table, section, equation…
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub id: String,
    /// `fig`, `tbl`, `sec`…
    pub kind: String,
    /// Its number among the note's labels of its kind, from 1.
    pub number: u32,
    pub caption: Option<String>,
    /// Zero-based line number.
    pub line: u32,
}

impl Label {
    /// How a reference to it reads: `Figure 2`, or a section's heading.
    pub fn reference_text(&self) -> String {
        if self.kind == "sec" {
            return self
                .caption
                .clone()
                .unwrap_or_else(|| format!("Section {}", self.number));
        }
        format!("{} {}", kind_word(&self.kind), self.number)
    }
}

/// Number the labels of each kind in the order they come.
pub fn number_labels(labels: &mut [Label]) {
    let mut counts: std::collections::HashMap<String, u32> = Default::default();
    for l in labels.iter_mut() {
        let n = counts.entry(l.kind.clone()).or_default();
        *n += 1;
        l.number = *n;
    }
}

/// A shortcode, `{{< include _part.qmd >}}`.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Shortcode {
    pub name: String,
    /// Arguments in order, unquoted; `key=value` ones are in `kv` instead.
    pub args: Vec<String>,
    pub kv: Vec<(String, String)>,
    /// Byte range of the whole shortcode in the text scanned.
    pub start: usize,
    pub end: usize,
    /// Byte range of the first argument (what a rename rewrites for `include`).
    pub arg_start: usize,
    pub arg_end: usize,
}

static SHORTCODE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"\{\{<\s*([A-Za-z][\w-]*)((?:[^>]|>[^}])*?)\s*>\}\}").unwrap()
});

/// The shortcodes in `text`. An escaped one, `{{{< … >}}}`, is left as text.
pub fn shortcodes(text: &str) -> Vec<Shortcode> {
    let mut out = Vec::new();
    for c in SHORTCODE.captures_iter(text) {
        let m = c.get(0).unwrap();
        if text[..m.start()].ends_with('{') {
            continue;
        }
        let args_m = c.get(2).unwrap();
        let mut args = Vec::new();
        let mut kv = Vec::new();
        let mut first: Option<(usize, usize)> = None;
        let s = args_m.as_str();
        let mut i = 0;
        let b = s.as_bytes();
        while i < b.len() {
            if b[i].is_ascii_whitespace() {
                i += 1;
                continue;
            }
            let start = i;
            let (word, inner) = if b[i] == b'"' || b[i] == b'\'' {
                let q = b[i];
                let end = s[i + 1..]
                    .find(q as char)
                    .map(|p| i + 1 + p)
                    .unwrap_or(b.len());
                i = (end + 1).min(b.len());
                (&s[start + 1..end], (start + 1, end))
            } else {
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                (&s[start..i], (start, i))
            };
            match word.split_once('=') {
                Some((k, v)) if b[start] != b'"' && b[start] != b'\'' => {
                    kv.push((k.to_string(), v.trim_matches(['"', '\'']).to_string()))
                }
                _ => {
                    if first.is_none() {
                        first = Some(inner);
                    }
                    args.push(word.to_string());
                }
            }
        }
        let base = args_m.start();
        let (arg_start, arg_end) = first
            .map(|(a, b)| (base + a, base + b))
            .unwrap_or((base, base));
        out.push(Shortcode {
            name: c[1].to_string(),
            args,
            kv,
            start: m.start(),
            end: m.end(),
            arg_start,
            arg_end,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fence_languages() {
        for (info, lang) in [
            ("python", "python"),
            ("{python}", "python"),
            ("{python echo=false}", "python"),
            ("{.python}", "python"),
            ("{r, echo=FALSE}", "r"),
            (" { mermaid } ", "mermaid"),
            ("dataviewjs", "dataviewjs"),
            ("python title=x.py", "python"),
            ("", ""),
        ] {
            assert_eq!(fence_lang(info), lang, "{info}");
        }
        assert!(fence_braced("{python}") && !fence_braced("python"));
    }

    #[test]
    fn attribute_blocks() {
        let a = parse_attrs("#sec-intro .unnumbered .x key=v title=\"Two words\" t='q'").unwrap();
        assert_eq!(a.id.as_deref(), Some("sec-intro"));
        assert_eq!(a.classes, ["unnumbered", "x"]);
        assert_eq!(a.get("title"), Some("Two words"));
        assert_eq!(a.get("t"), Some("q"));
        assert_eq!(parse_attrs("-").unwrap().classes, ["unnumbered"]);
        // Not attributes: depth tags, prose, a second id.
        for s in [
            "d2",
            "sd3",
            "e",
            "some words",
            "#a #b",
            "",
            "x = y",
            "#",
            ".",
            "=v",
        ] {
            assert_eq!(parse_attrs(s), None, "{s}");
        }
        let (at, a) = trailing_attrs("Results {#sec-results}").unwrap();
        assert_eq!((at, a.id.as_deref()), (7, Some("sec-results")));
        assert_eq!(trailing_attrs("Batch details.{d2}"), None);
        assert_eq!(trailing_attrs("a set {x, y}"), None);
    }

    #[test]
    fn div_fences() {
        let open = div_fence("::: {.callout-note title=\"Read me\"}").unwrap();
        let a = open.attrs.unwrap();
        assert!(a.has_class("callout-note") && a.get("title") == Some("Read me"));
        assert_eq!(
            div_fence(":::: warning ::::")
                .unwrap()
                .attrs
                .unwrap()
                .classes,
            ["warning"]
        );
        assert_eq!(div_fence("::: {.cols}").unwrap().colons, 3);
        assert_eq!(div_fence(":::").unwrap().attrs, None);
        assert_eq!(div_fence("::::::").unwrap().colons, 6);
        for s in ["::: {}", "::: { }", ":::: {} ::::"] {
            assert_eq!(div_fence(s).unwrap().attrs, Some(Attrs::default()), "{s}");
        }
        for s in [
            ":: x",
            "::: two words",
            "    ::: {.x}",
            "::: {d2}",
            "a ::: b",
            "::: {.x",
        ] {
            assert_eq!(div_fence(s), None, "{s}");
        }
    }

    #[test]
    fn crossref_kinds() {
        assert_eq!(crossref_kind("fig-growth"), Some("fig"));
        assert_eq!(crossref_kind("tbl-a-b"), Some("tbl"));
        assert_eq!(crossref_kind("smith2020"), None);
        assert_eq!(crossref_kind("fig-"), None);
        assert_eq!(crossref_kind("figure-x"), None);
        let mut ls = vec![
            Label {
                id: "fig-a".into(),
                kind: "fig".into(),
                number: 0,
                caption: None,
                line: 1,
            },
            Label {
                id: "tbl-a".into(),
                kind: "tbl".into(),
                number: 0,
                caption: None,
                line: 2,
            },
            Label {
                id: "fig-b".into(),
                kind: "fig".into(),
                number: 0,
                caption: None,
                line: 3,
            },
            Label {
                id: "sec-r".into(),
                kind: "sec".into(),
                number: 0,
                caption: Some("Results".into()),
                line: 4,
            },
        ];
        number_labels(&mut ls);
        assert_eq!(
            ls.iter().map(Label::reference_text).collect::<Vec<_>>(),
            ["Figure 1", "Table 1", "Figure 2", "Results"]
        );
    }

    #[test]
    fn shortcode_scanning() {
        let t = r#"Intro {{< include "_parts/a b.qmd" >}} and {{< video https://x.org/v.mp4 width=400 >}} {{{< meta title >}}}"#;
        let s = shortcodes(t);
        assert_eq!(s.len(), 2, "{s:?}");
        assert_eq!(s[0].name, "include");
        assert_eq!(s[0].args, ["_parts/a b.qmd"]);
        assert_eq!(&t[s[0].arg_start..s[0].arg_end], "_parts/a b.qmd");
        assert_eq!(
            &t[s[0].start..s[0].end],
            r#"{{< include "_parts/a b.qmd" >}}"#
        );
        assert_eq!(s[1].name, "video");
        assert_eq!(s[1].args, ["https://x.org/v.mp4"]);
        assert_eq!(s[1].kv, [("width".to_string(), "400".to_string())]);
        let e = shortcodes("{{< embed nb.ipynb#fig-x echo=true >}}");
        assert_eq!(e[0].args, ["nb.ipynb#fig-x"]);
    }
}
