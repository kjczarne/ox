//! Pandoc's and Quarto's syntax on the way out (P13, memory/proposals/P13-quarto.md).
//!
//! HTML: fenced divs become `<div>`s and `.callout-*` divs callouts; heading attributes become
//! ids and classes; figures, tables and equations with labels get their anchors and numbers;
//! `@fig-growth` becomes "Figure 1", linked; braced code fences lose their braces and `#|`
//! options; shortcodes Ox knows are drawn, and the others are left for the editor (or a
//! plugin) to draw before the file is saved.
//!
//! GFM: callout divs become GitHub alerts, as Obsidian callouts do; everything else is kept as
//! written. CommonMark keeps it all as written, for Pandoc or Quarto to read.

use super::{FENCE, HEADING, code_spans, escape_html, github_alert};
use crate::pandoc::{self, Attrs, Label};
use base64::Engine;
use regex::{Captures, Regex};
use std::collections::HashMap;
use std::sync::LazyLock;

/// `![caption](src "title"){attributes}`.
static IMAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"!\[([^\]]*)\]\(([^)]*)\)\{([^}\n]*)\}").unwrap());
/// `[@fig-a]`, `[-@fig-a]`, `[@fig-a; @fig-b]`: a group of references in brackets.
static REF_GROUP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\[\]\n]*@[^\[\]\n]*)\]").unwrap());
/// `@fig-a`, not inside a word or an address.
static REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|[^\w@.\\])(-?)@([A-Za-z]+-[\w:.-]*\w)").unwrap());

/// Whether a code line is a Quarto cell option: `#| echo: false`, `%%| label: x`, `//| …`.
pub(super) fn is_cell_option(line: &str) -> bool {
    let t = line.trim_start();
    ["#|", "%%|", "//|", "--|"].iter().any(|p| t.starts_with(p))
}

fn fence_closes(line: &str, c: char, len: usize) -> bool {
    let t = line.trim();
    t.len() >= len && t.chars().all(|ch| ch == c)
}

fn capitalised(kind: &str) -> String {
    let mut c = kind.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// The callout type of a div: `note` for `{.callout-note}`.
fn callout_kind(a: &Attrs) -> Option<&str> {
    a.classes.iter().find_map(|c| c.strip_prefix("callout-"))
}

/// An open div, while its lines are written.
struct Div {
    label: Option<String>,
    /// The caption from `fig-cap=`, if that is where it came from.
    cap_attr: Option<String>,
    /// Where its lines start in the output.
    start: usize,
    /// A `.flashcard`, and a `.flashcards` list.
    card: bool,
    list: bool,
}

pub(super) struct Html {
    labels: HashMap<String, Label>,
    meta: Option<serde_yaml_ng::Value>,
    /// The exported note, for plugins' shortcodes (`var` looks for `_variables.yml` from it).
    path: String,
    /// Shortcodes left for the editor to draw.
    pub placeholders: bool,
}

impl Html {
    pub(super) fn new(md: &str, fm: Option<&str>, path: &str) -> Self {
        let labels = crate::parse::parse_markdown(md)
            .labels
            .into_iter()
            .map(|l| (l.id.clone(), l))
            .collect();
        let meta = fm.and_then(|f| serde_yaml_ng::from_str(f).ok());
        Html {
            labels,
            meta,
            path: path.to_string(),
            placeholders: false,
        }
    }

    pub(super) fn run(&mut self, md: &str) -> String {
        let lines: Vec<&str> = md.split('\n').collect();
        let mut out: Vec<String> = Vec::with_capacity(lines.len());
        let mut fence: Option<(char, usize)> = None;
        let mut options = false;
        let mut math: Option<usize> = None;
        let mut divs: Vec<Div> = Vec::new();
        let mut skip: Option<usize> = None;
        for (i, &line) in lines.iter().enumerate() {
            if skip == Some(i) {
                continue;
            }
            if let Some((c, len)) = fence {
                if fence_closes(line, c, len) {
                    fence = None;
                } else if options && is_cell_option(line) {
                    continue;
                }
                options = false;
                out.push(line.to_string());
                continue;
            }
            if let Some(c) = FENCE.captures(line) {
                let marker = &c[2];
                fence = Some((marker.chars().next().unwrap_or('`'), marker.len()));
                let info = c[3].trim();
                options = pandoc::fence_braced(info);
                if options {
                    out.push(format!("{}{marker}{}", &c[1], pandoc::fence_lang(info)));
                } else {
                    out.push(line.to_string());
                }
                continue;
            }
            let t = line.trim();
            if let Some(open) = math {
                if let Some(rest) = t.strip_prefix("$$") {
                    math = None;
                    if let Some(l) = self.trailing_label(rest) {
                        out.push(format!("\\tag{{{}}}", l.number));
                        out[open] =
                            format!("<a id=\"{}\"></a>\n\n{}", escape_html(&l.id), out[open]);
                        out.push("$$".into());
                        continue;
                    }
                }
                out.push(line.to_string());
                continue;
            }
            if let Some(rest) = t.strip_prefix("$$") {
                match rest.find("$$") {
                    None => {
                        math = Some(out.len());
                        out.push(line.to_string());
                    }
                    Some(p) => match self.trailing_label(&rest[p + 2..]) {
                        Some(l) => out.push(format!(
                            "<a id=\"{}\"></a>\n\n$$ {} \\tag{{{}}} $$",
                            escape_html(&l.id),
                            rest[..p].trim(),
                            l.number
                        )),
                        None => out.push(line.to_string()),
                    },
                }
                continue;
            }
            if let Some(d) = pandoc::div_fence(line) {
                match d.attrs {
                    Some(a) => {
                        let id = a.id.clone().filter(|id| self.labels.contains_key(id));
                        let cap_attr = a.get("fig-cap").or(a.get("tbl-cap")).map(str::to_string);
                        if let Some(kind) = callout_kind(&a) {
                            // The title: `title=`, else a heading that opens the div.
                            let mut title = a.get("title").map(str::to_string);
                            if title.is_none()
                                && let Some(j) =
                                    (i + 1..lines.len()).find(|&j| !lines[j].trim().is_empty())
                                && let Some(h) = HEADING.captures(lines[j])
                            {
                                title = Some(strip_attrs(&h[2]).to_string());
                                skip = Some(j);
                            }
                            let title = title.unwrap_or_else(|| capitalised(kind));
                            out.push(format!(
                                "<div class=\"callout callout-{}\"{}>\n<div class=\"callout-title\">{}</div>\n",
                                escape_html(kind),
                                id_attr(a.id.as_deref()),
                                escape_html(&title)
                            ));
                        } else {
                            out.push(format!("{}\n", div_open(&a)));
                        }
                        divs.push(Div {
                            label: id,
                            cap_attr,
                            start: out.len(),
                            card: a.has_class("flashcard"),
                            list: a.has_class("flashcards"),
                        });
                    }
                    None => match divs.pop() {
                        Some(div) => {
                            if let Some(l) = div.label.as_ref().and_then(|id| self.labels.get(id)) {
                                let word = l.reference_text();
                                match div.cap_attr {
                                    Some(cap) => out.push(format!(
                                        "\n<p class=\"caption\">{}: {}</p>",
                                        escape_html(&word),
                                        escape_html(&cap)
                                    )),
                                    None => {
                                        // The last paragraph is the caption.
                                        if let Some(k) = (div.start..out.len()).rev().find(|&k| {
                                            let s = out[k].trim_start();
                                            !s.is_empty()
                                                && !s.starts_with(['!', '<', '|', '`', '~'])
                                        }) {
                                            out[k] = format!("{word}: {}", out[k].trim_start());
                                        }
                                    }
                                }
                            }
                            out.push("\n</div>\n".into());
                        }
                        None => out.push(line.to_string()),
                    },
                }
                continue;
            }
            // A flashcard's question and answer, one after the other with a line between.
            if t == ". . ." && divs.last().is_some_and(|d| d.card) {
                out.push("\n<hr class=\"flashcard-line\">\n".into());
                continue;
            }
            // Headings: only the id and classes reach pulldown-cmark.
            if let Some(h) = HEADING.captures(line)
                && let Some((at, a)) = pandoc::trailing_attrs(&h[2])
            {
                let mut s = format!("{} {}", &h[1], h[2][..at].trim_end());
                let words: Vec<String> =
                    a.id.iter()
                        .map(|id| format!("#{id}"))
                        .chain(a.classes.iter().map(|c| format!(".{c}")))
                        .collect();
                if !words.is_empty() {
                    s.push_str(&format!(" {{{}}}", words.join(" ")));
                }
                out.push(self.inline(&s));
                continue;
            }
            // A table's caption: `: Totals {#tbl-totals}`.
            if let Some(cap) = t.strip_prefix("Table:").or_else(|| t.strip_prefix(':'))
                && cap.starts_with(' ')
                && !divs.iter().any(|d| d.list)
                && let Some((at, a)) = pandoc::trailing_attrs(cap)
            {
                let text = self.inline(cap[..at].trim());
                let (word, id) = match a.id.as_ref().and_then(|id| self.labels.get(id)) {
                    Some(l) => (format!("{}: ", l.reference_text()), id_attr(Some(&l.id))),
                    None => (String::new(), String::new()),
                };
                out.push(format!("<p class=\"caption\"{id}>{word}{text}</p>\n"));
                continue;
            }
            // A figure: an image with a label, alone on its line.
            if let Some(c) = IMAGE.captures(t)
                && c.get(0).is_some_and(|m| m.len() == t.len())
                && let Some(a) = pandoc::parse_attrs(&c[3])
                && let Some(l) = a.id.as_ref().and_then(|id| self.labels.get(id))
            {
                out.push(format!(
                    "<figure id=\"{}\">\n{}\n<figcaption>{}: {}</figcaption>\n</figure>\n",
                    escape_html(&l.id),
                    img(
                        &c[1],
                        &c[2],
                        &Attrs {
                            id: None,
                            ..a.clone()
                        }
                    ),
                    escape_html(&l.reference_text()),
                    escape_html(&c[1])
                ));
                continue;
            }
            out.push(self.inline(line));
        }
        out.join("\n")
    }

    /// A label from attributes after `$$`.
    fn trailing_label(&self, rest: &str) -> Option<&Label> {
        let (at, a) = pandoc::trailing_attrs(rest.trim_start())?;
        (at == 0).then_some(())?;
        self.labels.get(a.id.as_deref()?)
    }

    /// Images with attributes, cross-references and shortcodes on a line, outside code.
    fn inline(&mut self, line: &str) -> String {
        let mut out = String::new();
        for (code, seg) in code_spans(line) {
            if code {
                out.push_str(seg);
                continue;
            }
            let s = IMAGE.replace_all(seg, |c: &Captures| match pandoc::parse_attrs(&c[3]) {
                Some(a) => img(&c[1], &c[2], &a),
                None => c[0].to_string(),
            });
            let s = REF_GROUP.replace_all(&s, |c: &Captures| {
                let items: Vec<&str> = c[1].split(';').map(str::trim).collect();
                let refs: Option<Vec<String>> = items
                    .iter()
                    .map(|it| {
                        let (bare, id) = match it.strip_prefix("-@") {
                            Some(id) => (true, id),
                            None => (false, it.strip_prefix('@')?),
                        };
                        pandoc::crossref_kind(id)?;
                        Some(self.reference(id, bare))
                    })
                    .collect();
                refs.map(|r| r.join(", "))
                    .unwrap_or_else(|| c[0].to_string())
            });
            let s = REF.replace_all(&s, |c: &Captures| {
                if pandoc::crossref_kind(&c[3]).is_none() {
                    return c[0].to_string();
                }
                format!("{}{}", &c[1], self.reference(&c[3], !c[2].is_empty()))
            });
            out.push_str(&self.shortcodes(&s));
        }
        spans_html(&out)
    }

    /// "Figure 2", linked; just "2" when `bare` (`[-@fig-a]`); `?@fig-a` when there is no such
    /// label, as Quarto shows it.
    fn reference(&self, id: &str, bare: bool) -> String {
        match self.labels.get(id) {
            Some(l) => {
                let text = if bare {
                    l.number.to_string()
                } else {
                    l.reference_text()
                };
                format!(
                    "<a class=\"crossref\" href=\"#{}\">{}</a>",
                    escape_html(id),
                    escape_html(&text)
                )
            }
            None => format!("<strong>?@{}</strong>", escape_html(id)),
        }
    }

    fn shortcodes(&mut self, s: &str) -> String {
        let found = pandoc::shortcodes(s);
        let mut out = String::new();
        let mut at = 0;
        // `{{{< x >}}}` is written out as `{{< x >}}`.
        let escaped = |text: &str| text.replace("{{{<", "{{&lt;").replace(">}}}", "&gt;}}");
        for sc in &found {
            out.push_str(&escaped(&s[at..sc.start]));
            out.push_str(&self.shortcode(sc, &s[sc.start..sc.end]));
            at = sc.end;
        }
        out.push_str(&escaped(&s[at..]));
        out
    }

    fn shortcode(&mut self, sc: &pandoc::Shortcode, raw: &str) -> String {
        let arg = sc.args.first().map(String::as_str).unwrap_or("");
        match sc.name.as_str() {
            "meta" => self
                .meta_value(arg)
                .map(|v| escape_html(&v))
                .unwrap_or_default(),
            "pagebreak" => "<div style=\"break-after: page\"></div>".into(),
            "kbd" => format!("<kbd>{}</kbd>", escape_html(&sc.args.join(" "))),
            "video" if !arg.is_empty() => video(arg),
            _ => {
                self.placeholders = true;
                let args = serde_json::json!({ "args": sc.args, "kv": sc.kv });
                format!(
                    "<span class=\"ox-shortcode\" data-name=\"{}\" data-path=\"{}\" data-args=\"{}\">{}</span>",
                    escape_html(&sc.name),
                    escape_html(&self.path),
                    base64::engine::general_purpose::STANDARD.encode(args.to_string()),
                    escape_html(raw)
                )
            }
        }
    }

    /// A frontmatter value by its dotted key, `author.name`, as text.
    fn meta_value(&self, key: &str) -> Option<String> {
        let mut v = self.meta.as_ref()?;
        for part in key.split('.') {
            v = v.get(part)?;
        }
        Some(match v {
            serde_yaml_ng::Value::String(s) => s.clone(),
            serde_yaml_ng::Value::Sequence(items) => items
                .iter()
                .map(|x| {
                    serde_yaml_ng::to_string(x)
                        .unwrap_or_default()
                        .trim()
                        .to_string()
                })
                .collect::<Vec<_>>()
                .join(", "),
            other => serde_yaml_ng::to_string(other)
                .unwrap_or_default()
                .trim()
                .to_string(),
        })
    }
}

/// `![Growth](g.png){width=50%}` as an `<img>`, with its id and size.
fn img(alt: &str, dest: &str, a: &Attrs) -> String {
    let dest = dest.trim();
    let src = match dest.strip_prefix('<') {
        Some(r) => r.split('>').next().unwrap_or(r),
        None => dest.split_whitespace().next().unwrap_or(""),
    };
    let mut s = format!(
        "<img src=\"{}\" alt=\"{}\"",
        escape_html(src),
        escape_html(alt)
    );
    s.push_str(&id_attr(a.id.as_deref()));
    if !a.classes.is_empty() {
        s.push_str(&format!(" class=\"{}\"", escape_html(&a.classes.join(" "))));
    }
    let size: Vec<String> = ["width", "height"]
        .iter()
        .filter_map(|k| a.get(k).map(|v| format!("{k}: {}", css_length(v))))
        .collect();
    if !size.is_empty() {
        s.push_str(&format!(" style=\"{}\"", escape_html(&size.join("; "))));
    }
    s.push('>');
    s
}

/// `300` is pixels; `50%`, `4in` and `10em` are as written.
fn css_length(v: &str) -> String {
    if v.chars().all(|c| c.is_ascii_digit() || c == '.') {
        format!("{v}px")
    } else {
        v.to_string()
    }
}

fn id_attr(id: Option<&str>) -> String {
    id.map(|i| format!(" id=\"{}\"", escape_html(i)))
        .unwrap_or_default()
}

/// A div's opening tag: its id, classes and other attributes (as `data-` ones).
fn div_open(a: &Attrs) -> String {
    tag_open("div", a)
}

/// `[text]{.class}` spans as HTML; their text stays Markdown.
fn spans_html(line: &str) -> String {
    if !line.contains("]{") {
        return line.to_string();
    }
    let mut out = String::new();
    let mut at = 0;
    for s in crate::flashcards::format::spans(line) {
        // One inside another is written with it.
        if s.start < at {
            continue;
        }
        out.push_str(&line[at..s.start]);
        out.push_str(&tag_open("span", &s.attrs));
        out.push_str(&spans_html(&line[s.text.0..s.text.1]));
        out.push_str("</span>");
        at = s.end;
    }
    out.push_str(&line[at..]);
    out
}

fn tag_open(tag: &str, a: &Attrs) -> String {
    let mut s = format!("<{tag}{}", id_attr(a.id.as_deref()));
    if !a.classes.is_empty() {
        s.push_str(&format!(" class=\"{}\"", escape_html(&a.classes.join(" "))));
    }
    for (k, v) in &a.kv {
        if k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            s.push_str(&format!(
                " data-{}=\"{}\"",
                k.to_ascii_lowercase(),
                escape_html(v)
            ));
        }
    }
    s.push('>');
    s
}

/// `{{< video URL >}}`: YouTube and Vimeo in a frame, anything else in a `<video>`.
fn video(url: &str) -> String {
    let yt = url
        .split_once("youtube.com/watch?v=")
        .map(|(_, r)| r)
        .or_else(|| url.split_once("youtu.be/").map(|(_, r)| r))
        .map(|r| r.split(['&', '?', '#']).next().unwrap_or(r).to_string());
    let vimeo = url
        .split_once("vimeo.com/")
        .map(|(_, r)| r.split(['?', '#', '/']).next().unwrap_or(r).to_string())
        .filter(|id| id.chars().all(|c| c.is_ascii_digit()) && !id.is_empty());
    let frame = yt
        .map(|id| format!("https://www.youtube.com/embed/{id}"))
        .or_else(|| vimeo.map(|id| format!("https://player.vimeo.com/video/{id}")));
    match frame {
        Some(src) => format!(
            "<iframe class=\"video\" src=\"{}\" width=\"640\" height=\"360\" allowfullscreen></iframe>",
            escape_html(&src)
        ),
        None => format!("<video src=\"{}\" controls></video>", escape_html(url)),
    }
}

/// A heading's text without its attributes.
pub(super) fn strip_attrs(text: &str) -> &str {
    match pandoc::trailing_attrs(text) {
        Some((at, _)) => text[..at].trim_end(),
        None => text,
    }
}

/// GFM: callout divs as GitHub alerts (or quotes with a bold title); other divs as written.
pub(super) fn gfm_callouts(md: &str) -> String {
    let lines: Vec<&str> = md.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut fence: Option<(char, usize)> = None;
    // For each open div, whether it is a callout (and so quoted).
    let mut divs: Vec<bool> = Vec::new();
    let mut skip: Option<usize> = None;
    for (i, &line) in lines.iter().enumerate() {
        if skip == Some(i) {
            continue;
        }
        let depth = divs.iter().filter(|c| **c).count();
        let quote = |s: &str, depth: usize| -> String {
            let p = "> ".repeat(depth);
            if s.is_empty() {
                p.trim_end().to_string()
            } else {
                format!("{p}{s}")
            }
        };
        if let Some((c, len)) = fence {
            if fence_closes(line, c, len) {
                fence = None;
            }
            out.push(quote(line, depth));
            continue;
        }
        if let Some(c) = FENCE.captures(line) {
            let marker = &c[2];
            fence = Some((marker.chars().next().unwrap_or('`'), marker.len()));
            out.push(quote(line, depth));
            continue;
        }
        match pandoc::div_fence(line) {
            Some(pandoc::DivFence { attrs: Some(a), .. }) => match callout_kind(&a) {
                Some(kind) => {
                    let default = capitalised(kind);
                    let mut title = a.get("title").map(str::to_string);
                    if title.is_none()
                        && let Some(j) = (i + 1..lines.len()).find(|&j| !lines[j].trim().is_empty())
                        && let Some(h) = HEADING.captures(lines[j])
                    {
                        title = Some(strip_attrs(&h[2]).to_string());
                        skip = Some(j);
                    }
                    match github_alert(kind) {
                        Some(alert) => {
                            out.push(quote(&format!("> [!{alert}]"), depth));
                            if let Some(t) = title.filter(|t| !t.eq_ignore_ascii_case(&default)) {
                                out.push(quote(&format!("> **{t}**"), depth));
                            }
                        }
                        None => {
                            out.push(quote(&format!("> **{}**", title.unwrap_or(default)), depth));
                            out.push(quote(">", depth));
                        }
                    }
                    divs.push(true);
                }
                None => {
                    out.push(quote(line, depth));
                    divs.push(false);
                }
            },
            Some(_) => match divs.pop() {
                Some(true) => {}
                Some(false) => out.push(quote(line, depth)),
                None => out.push(line.to_string()),
            },
            None => out.push(quote(line, depth)),
        }
    }
    out.join("\n")
}
