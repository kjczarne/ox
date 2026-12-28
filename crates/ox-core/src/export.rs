//! Exporting a note as GitHub-flavored Markdown, CommonMark, HTML or PDF.
//!
//! Obsidian syntax becomes plain Markdown on the way out: wikilinks become relative links (or
//! text when the target does not exist), embedded notes are copied in, images become image
//! links (or data URIs in HTML), callouts become GitHub alerts or quotes with a bold title,
//! `==highlights==` become `<mark>`, comments and block IDs go, and `tasks`, `query` and
//! `timeline` blocks are replaced by their results as lists and tables, as of the export.
//!
//! Pandoc's and Quarto's syntax (fenced divs, attributes, cross-references, shortcodes) is
//! drawn in HTML and kept as written in Markdown; see `quarto.rs`.
//!
//! HTML is rendered from the GitHub-flavored result with pulldown-cmark into one standalone
//! file. Maths is left as `<span class="math …">` for the editor to typeset (it does so
//! before saving); PDF is that HTML printed by a headless Chrome or Chromium.

use crate::index::FileKind;
use crate::rpc;
use crate::vault::{Error, Result, Vault};
use base64::Engine;
use regex::{Captures, Regex};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

mod outputs;
mod quarto;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Gfm,
    CommonMark,
    Html,
    Pdf,
}

impl Format {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.to_ascii_lowercase().as_str() {
            "gfm" | "github" | "markdown" | "md" => Self::Gfm,
            "commonmark" | "cm" => Self::CommonMark,
            "html" => Self::Html,
            "pdf" => Self::Pdf,
            _ => return None,
        })
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Gfm | Self::CommonMark => "md",
            Self::Html => "html",
            Self::Pdf => "pdf",
        }
    }
}

/// Which Markdown the note is turned into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flavor {
    Gfm,
    CommonMark,
    /// GitHub-flavored, on its way to HTML: links and images are written as HTML.
    Html,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Keep the YAML frontmatter (Markdown formats).
    pub frontmatter: bool,
    /// Copy embedded notes (`![[Note]]` on a line of its own) into the export.
    pub embeds: bool,
    /// Replace `tasks`, `query` and `timeline` blocks with their results.
    pub queries: bool,
    /// Start HTML and PDF with the note's name as a title.
    pub title: bool,
    /// 3DMD: the depth to render at (depth.rs). Without one, a note with depth tags is exported
    /// whole, with its tags removed.
    pub depth: Option<u32>,
    /// Citations: formatted with a bibliography (HTML and PDF), or as Pandoc citations with a
    /// CSL JSON file of the references beside the export (Markdown). `[[@key]]` links to a
    /// reference in the library count as citations.
    pub citations: bool,
    /// Keep comments (P10), as footnotes; without this they are left out: their
    /// references, their definitions, and the highlights they added.
    pub comments: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            frontmatter: false,
            embeds: true,
            queries: true,
            title: true,
            depth: None,
            citations: true,
            comments: false,
        }
    }
}

/// A note's text at the export's depth (3DMD), or as it is if it has no depth tags; without its
/// comments unless they are kept.
fn at_depth(text: String, opts: &Options) -> String {
    let text =
        if opts.comments || !crate::comments::may_have(crate::comments::Kind::Markdown, &text) {
            text
        } else {
            crate::comments::strip(crate::comments::Kind::Markdown, &text)
        };
    match opts.depth {
        Some(d) => crate::depth::render_text(&text, d),
        None if crate::depth::has_tags(&text) => crate::depth::render_text(&text, u32::MAX),
        None => text,
    }
}

/// A note made ready for export.
pub struct Rendered {
    pub title: String,
    /// The Markdown text, or the whole HTML document.
    pub text: String,
    /// HTML with maths or Mermaid diagrams for the editor to draw before saving.
    pub needs_render: bool,
}

pub fn render(v: &Vault, path: &str, format: Format, opts: &Options) -> Result<Rendered> {
    let content = at_depth(v.read(path)?.content.replace("\r\n", "\n"), opts);
    let title = title_of(v, path);
    let flavor = match format {
        Format::Gfm => Flavor::Gfm,
        Format::CommonMark => Flavor::CommonMark,
        Format::Html | Format::Pdf => Flavor::Html,
    };
    let (fm, body) = split_frontmatter(&content);
    let lib = if opts.citations { v.library() } else { None };
    let mut conv = Conv {
        v,
        flavor,
        opts,
        lib: lib.clone(),
        root_dir: parent(path).to_string(),
        depth: 0,
        runs: HashMap::new(),
    };
    let mut md = conv.convert(body, path);
    if flavor == Flavor::Gfm {
        md = quarto::gfm_callouts(&md);
    }
    if flavor != Flavor::Html {
        let mut text = String::new();
        // Pandoc finds the references in the file written beside the export.
        let cited = lib
            .as_ref()
            .is_some_and(|l| crate::cite::keys(&md).iter().any(|k| l.get(k).is_some()));
        let bib_line = format!(
            "bibliography: \"{}.json\"\n",
            stem(path).replace('"', "\\\"")
        );
        if opts.frontmatter && (fm.is_some() || cited) {
            let fm = fm.unwrap_or("");
            text.push_str("---\n");
            text.push_str(fm);
            if !fm.is_empty() && !fm.ends_with('\n') {
                text.push('\n');
            }
            if cited && !fm.lines().any(|l| l.starts_with("bibliography:")) {
                text.push_str(&bib_line);
            }
            text.push_str("---\n\n");
        }
        text.push_str(md.trim_start_matches('\n'));
        if !text.ends_with('\n') {
            text.push('\n');
        }
        return Ok(Rendered {
            title,
            text,
            needs_render: false,
        });
    }
    let mut q = quarto::Html::new(&md, fm, path);
    md = q.run(&md);
    if let Some(lib) = &lib {
        md = cite_html(v, lib, &md);
    }
    let body_html = markdown_to_html(&md);
    let needs_render = body_html.contains("class=\"math ")
        || body_html.contains("language-mermaid")
        || body_html.contains("class=\"ox-block\"")
        || body_html.contains("class=\"ox-outputs\" data-draw=")
        || q.placeholders;
    let show_title = opts.title && !starts_with_heading(&body_html, &title);
    let cfg = v.config();
    Ok(Rendered {
        text: html_document(&title, &body_html, show_title, &cfg.appearance),
        title,
        needs_render,
    })
}

fn title_of(v: &Vault, path: &str) -> String {
    let idx = v.index();
    idx.files
        .get(path)
        .and_then(|e| e.note.as_ref())
        .and_then(|n| n.title.clone())
        .unwrap_or_else(|| stem(path).to_string())
}

fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name)
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

/// `(frontmatter, body)` of a note.
fn split_frontmatter(text: &str) -> (Option<&str>, &str) {
    let Some(rest) = text.strip_prefix("---\n") else {
        return (None, text);
    };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" || line.trim_end() == "..." {
            return (Some(&rest[..at]), &rest[at + line.len()..]);
        }
        at += line.len();
    }
    (None, text)
}

static FENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s{0,3})(`{3,}|~{3,})\s*(.*)$").unwrap());
static CALLOUT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*)>\s?\[!([A-Za-z][\w-]*)\]([+-]?)\s*(.*)$").unwrap());
static QUOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)>( ?)(.*)$").unwrap());
static EMBED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"!\[\[([^\]\n]+)\]\]").unwrap());
static WIKILINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[([^\]\n]+)\]\]").unwrap());
static HIGHLIGHT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"==([^=\s](?:[^=]*[^=\s])?)==").unwrap());
static BLOCK_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s\^[A-Za-z0-9-]+\s*$").unwrap());
static TASK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*(?:[-*+]|\d+[.)])\s+)\[(.)\]").unwrap());
static HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(#{1,6})\s+(.*?)\s*#*\s*$").unwrap());
static SOLE_EMBED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*!\[\[([^\]\n]+)\]\]\s*$").unwrap());

const AUDIO_EXT: &[&str] = &["mp3", "ogg", "oga", "opus", "wav", "m4a", "aac", "flac"];
const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "avif"];

struct Conv<'a> {
    v: &'a Vault,
    flavor: Flavor,
    opts: &'a Options,
    /// The reference library, when citations are exported as citations.
    lib: Option<std::sync::Arc<crate::library::Library>>,
    /// Folder of the exported note: relative links start here.
    root_dir: String,
    depth: u32,
    /// The saved outputs of each note converted that runs (a notebook, a paired note), by the
    /// code of its blocks; None for a note that does not run.
    runs: HashMap<String, Option<Ran>>,
}

/// A note that runs, as an export sees it: the language its cells are in, and the outputs of
/// each block, by the block's code (blocks with the same code in order).
struct Ran {
    language: String,
    outputs: HashMap<String, VecDeque<Value>>,
}

/// A link written `target#sub|alias`.
struct LinkParts<'s> {
    target: &'s str,
    sub: Option<&'s str>,
    alias: Option<&'s str>,
}

fn link_parts(inner: &str) -> LinkParts<'_> {
    let (rest, alias) = match inner.split_once('|') {
        Some((a, b)) => (a, Some(b.trim())),
        None => (inner, None),
    };
    let (target, sub) = match rest.split_once('#') {
        Some((a, b)) => (a.trim(), Some(b.trim())),
        None => (rest.trim(), None),
    };
    LinkParts { target, sub, alias }
}

impl Conv<'_> {
    fn resolve(&self, target: &str, from: &str) -> Option<(String, FileKind)> {
        let idx = self.v.index();
        let p = idx.resolve(target, from)?;
        let kind = idx.files.get(&p).map(|e| e.kind)?;
        Some((p, kind))
    }

    /// The outputs of note `from` if it runs, read the first time they are asked for.
    fn ran(&mut self, from: &str) -> Option<&mut Ran> {
        if !self.runs.contains_key(from) {
            let ran = self.load_ran(from);
            self.runs.insert(from.to_string(), ran);
        }
        self.runs.get_mut(from)?.as_mut()
    }

    fn load_ran(&self, from: &str) -> Option<Ran> {
        let text = String::from_utf8(self.v.read_bytes(from).ok()?).ok()?;
        let (language, cells) = self.v.code_outputs(from, &text.replace("\r\n", "\n"))?;
        let mut outputs: HashMap<String, VecDeque<Value>> = HashMap::new();
        for (code, o) in cells {
            outputs
                .entry(code.trim_end_matches('\n').to_string())
                .or_default()
                .push_back(o);
        }
        Some(Ran { language, outputs })
    }

    /// A fenced block (`lines`, its fences included; `closed` when the last is its closing
    /// fence) in a note that runs, when the block is one of its cells: its code unless
    /// `#| echo: false`, then its saved outputs unless `#| output: false` or `#| eval: false`;
    /// nothing with `#| include: false`. In HTML the `#|` lines are not shown. None for other
    /// blocks and notes.
    fn code_cell(
        &mut self,
        from: &str,
        info: &str,
        lines: &[&str],
        closed: bool,
    ) -> Option<Vec<String>> {
        let html = self.flavor == Flavor::Html;
        let ran = self.ran(from)?;
        if !crate::notebook::runs_in(info, &ran.language) {
            return None;
        }
        let inner = &lines[1..lines.len() - usize::from(closed && lines.len() > 1)];
        let code = inner.join("\n");
        let outputs = ran
            .outputs
            .get_mut(code.trim_end_matches('\n'))
            .and_then(VecDeque::pop_front)
            .unwrap_or_else(|| json!([]));
        let flag = |k: &str| crate::notebook::cell_flag(&code, k);
        let mut out = vec![];
        if flag("include") == Some(false) {
            return Some(out);
        }
        if flag("echo") != Some(false) {
            out.push(lines[0].to_string());
            let skip = if html {
                inner
                    .iter()
                    .take_while(|l| quarto::is_cell_option(l) || l.trim().is_empty())
                    .count()
            } else {
                0
            };
            out.extend(inner[skip..].iter().map(|l| l.to_string()));
            if closed {
                out.push(lines[lines.len() - 1].to_string());
            }
        }
        if flag("output") != Some(false) && flag("eval") != Some(false) {
            let asis = crate::notebook::cell_options(&code)
                .iter()
                .any(|(k, v)| k == "output" && v == "asis");
            let o = outputs::render(&outputs, html, asis);
            if !o.is_empty() {
                out.push(String::new());
                out.push(o);
                out.push(String::new());
            }
        }
        Some(out)
    }

    /// The outputs of the cell labelled `label` in notebook `path` (or in note `path`'s
    /// sidecar), and its code with `echo`: `![[Analysis.ipynb#^fig-load]]`,
    /// `{{< embed Analysis.ipynb#fig-load >}}`. None when there is no such cell.
    fn cell_embed(&self, path: &str, label: &str, echo: bool) -> Option<String> {
        let (_, nb) = self.v.outputs_notebook(path)?;
        let cell = nb.labelled_cell(label)?;
        let code = crate::notebook::text_of(cell.get("source"));
        let html = self.flavor == Flavor::Html;
        let mut parts = vec![];
        if echo {
            let shown: Vec<&str> = code
                .lines()
                .skip_while(|l| html && (quarto::is_cell_option(l) || l.trim().is_empty()))
                .collect();
            parts.push(format!("```{}\n{}\n```", nb.language(), shown.join("\n")));
        }
        let outputs = cell
            .get("outputs")
            .map(crate::notebook::J::to_value)
            .unwrap_or_else(|| json!([]));
        let asis = crate::notebook::cell_options(&code)
            .iter()
            .any(|(k, v)| k == "output" && v == "asis");
        let o = outputs::render(&outputs, html, asis);
        if !o.is_empty() {
            parts.push(o);
        }
        Some(parts.join("\n\n"))
    }

    fn convert(&mut self, text: &str, from: &str) -> String {
        let lines: Vec<&str> = text.split('\n').collect();
        let mut out: Vec<String> = Vec::with_capacity(lines.len());
        let mut in_comment = false;
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i];
            if !in_comment && let Some(c) = FENCE.captures(line) {
                let fence = c[2].to_string();
                let lang = c[3]
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let mut j = i + 1;
                while j < lines.len() {
                    let t = lines[j].trim();
                    if t.starts_with(&fence[..3])
                        && t.chars().all(|ch| ch == fence.as_bytes()[0] as char)
                        && t.len() >= fence.len()
                    {
                        break;
                    }
                    j += 1;
                }
                let end = j.min(lines.len() - 1);
                // A section's metadata is left out, as frontmatter is.
                if c[3].trim() == crate::sections::LANG
                    && out
                        .iter()
                        .rfind(|l| !l.trim().is_empty())
                        .is_some_and(|l| l.trim_start().starts_with('#'))
                {
                    i = end + 1;
                    while out.last().is_some_and(|l| l.is_empty())
                        && lines.get(i).is_some_and(|l| l.trim().is_empty())
                    {
                        i += 1;
                    }
                    continue;
                }
                if self.opts.queries && matches!(lang.as_str(), "tasks" | "query" | "timeline") {
                    let body = lines[i + 1..j.min(lines.len())].join("\n");
                    let list = self.query_block(&lang, &body, from);
                    if self.flavor == Flavor::Html {
                        // The editor draws the block itself into this placeholder before saving
                        // (the timeline as a chart, tasks with their fields); the list stays
                        // for exports made without the editor.
                        out.push(format!(
                            "<div class=\"ox-block\" data-lang=\"{lang}\" data-path=\"{}\" data-source=\"{}\">\n\n{}\n\n</div>",
                            escape_html(from),
                            base64::engine::general_purpose::STANDARD.encode(body.as_bytes()),
                            list.trim_matches('\n')
                        ));
                    } else {
                        out.push(list.trim_matches('\n').to_string());
                    }
                } else if let Some(cell) =
                    self.code_cell(from, &c[3], &lines[i..=end], j < lines.len())
                {
                    out.extend(cell);
                } else {
                    out.extend(lines[i..=end].iter().map(|l| l.to_string()));
                }
                i = end + 1;
                continue;
            }
            if !in_comment && line.trim() == "$$" {
                let mut j = i + 1;
                // The closing `$$` may carry a label: `$$ {#eq-energy}`.
                while j < lines.len() && !lines[j].trim_start().starts_with("$$") {
                    j += 1;
                }
                let end = j.min(lines.len() - 1);
                out.extend(lines[i..=end].iter().map(|l| l.to_string()));
                i = end + 1;
                continue;
            }
            let Some(line) = strip_comments(line, &mut in_comment) else {
                i += 1;
                continue;
            };
            if let Some(c) = CALLOUT.captures(&line) {
                let indent = c[1].len();
                let mut body = vec![];
                let mut j = i + 1;
                while j < lines.len() {
                    match QUOTE.captures(lines[j]) {
                        Some(q) if q[1].len() == indent => body.push(q[3].to_string()),
                        _ => break,
                    }
                    j += 1;
                }
                let kind = c[2].to_ascii_lowercase();
                let title = c[4].trim().to_string();
                out.push(self.callout(&kind, &title, &body.join("\n"), from, &c[1]));
                i = j;
                continue;
            }
            if self.opts.embeds
                && let Some(text) = self.include(&line, from)
            {
                out.push(String::new());
                out.push(text);
                out.push(String::new());
                i += 1;
                continue;
            }
            if self.opts.embeds
                && let Some(c) = SOLE_EMBED.captures(&line)
                && let Some(text) = self.embed_note(&c[1], from)
            {
                out.push(String::new());
                out.push(text);
                out.push(String::new());
                i += 1;
                continue;
            }
            out.push(self.inline_line(&line, from));
            i += 1;
        }
        out.join("\n")
    }

    /// Links, embeds, highlights, block IDs and task statuses on one line (code spans kept).
    fn inline_line(&mut self, line: &str, from: &str) -> String {
        let line = BLOCK_ID.replace(line, "");
        let line = self.task_status(&line);
        let mut out = String::new();
        for (code, seg) in code_spans(&line) {
            if code {
                out.push_str(seg);
                continue;
            }
            let s = EMBED
                .replace_all(seg, |c: &Captures| self.embed_inline(&c[1], from))
                .into_owned();
            let s = WIKILINK
                .replace_all(&s, |c: &Captures| self.wikilink(&c[1], from))
                .into_owned();
            // A line of only `=` underlines a heading.
            if line.trim().chars().all(|c| c == '=') {
                out.push_str(&s);
            } else {
                out.push_str(&HIGHLIGHT.replace_all(&s, "<mark>$1</mark>"));
            }
        }
        out
    }

    /// Statuses other than `[ ]` and `[x]` become one of the two.
    fn task_status(&self, line: &str) -> String {
        let Some(c) = TASK.captures(line) else {
            return line.to_string();
        };
        let sym = &c[2];
        if sym == " " || sym == "x" {
            return line.to_string();
        }
        let cfg = self.v.config();
        let done = cfg
            .tasks
            .statuses
            .iter()
            .find(|s| s.symbol == sym)
            .map(|s| s.kind == "DONE" || s.kind == "CANCELLED")
            .unwrap_or(sym == "X");
        format!(
            "{}[{}]{}",
            &c[1],
            if done { "x" } else { " " },
            &line[c.get(0).unwrap().end()..]
        )
    }

    fn display(p: &LinkParts) -> String {
        if let Some(a) = p.alias.filter(|a| !a.is_empty()) {
            return a.to_string();
        }
        match (p.target.is_empty(), p.sub) {
            (true, Some(s)) => s.trim_start_matches('^').to_string(),
            (false, Some(s)) => format!("{} › {}", p.target, s.trim_start_matches('^')),
            _ => p.target.to_string(),
        }
    }

    fn wikilink(&self, inner: &str, from: &str) -> String {
        let p = link_parts(inner);
        // `[[@key]]` for a reference in the library is a citation: `[@key]`, after its alias.
        if p.sub.is_none()
            && let Some(lib) = &self.lib
            && let Some(key) = self.v.cite_key_of(p.target)
            && lib.get(&key).is_some()
        {
            return match p.alias.filter(|a| !a.is_empty()) {
                Some(a) => format!("{} [@{key}]", escape_md(a)),
                None => format!("[@{key}]"),
            };
        }
        let text = Self::display(&p);
        let anchor = p
            .sub
            .filter(|s| !s.starts_with('^'))
            .map(|s| slug(s.rsplit('#').next().unwrap_or(s)));
        if p.target.is_empty() {
            return match anchor {
                Some(a) => format!("[{}](#{a})", escape_md(&text)),
                None => escape_md(&text),
            };
        }
        let Some((path, _)) = self.resolve(p.target, from) else {
            return escape_md(&text);
        };
        if self.flavor == Flavor::Html {
            // Only this note is exported, so other notes are not there to link to.
            return format!(
                "<span class=\"internal-link\" title=\"{}\">{}</span>",
                escape_html(&path),
                escape_html(&text)
            );
        }
        let mut url = relative_url(&self.root_dir, &path);
        if let Some(a) = anchor {
            url.push('#');
            url.push_str(&a);
        }
        format!("[{}]({url})", escape_md(&text))
    }

    fn embed_inline(&self, inner: &str, from: &str) -> String {
        let p = link_parts(inner);
        let Some((path, kind)) = self.resolve(p.target, from) else {
            return escape_md(&Self::display(&p));
        };
        let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if kind == FileKind::Image || IMAGE_EXT.contains(&ext.as_str()) {
            let width = p
                .alias
                .and_then(|a| a.split('x').next())
                .and_then(|w| w.trim().parse::<u32>().ok());
            let alt = p
                .alias
                .filter(|a| a.parse::<u32>().is_err() && !a.contains('x'))
                .unwrap_or(stem(&path));
            if self.flavor == Flavor::Html {
                let src = self
                    .data_uri(&path, &ext)
                    .unwrap_or_else(|| relative_url(&self.root_dir, &path));
                let w = width.map(|w| format!(" width=\"{w}\"")).unwrap_or_default();
                return format!("<img src=\"{src}\" alt=\"{}\"{w}>", escape_html(alt));
            }
            let url = relative_url(&self.root_dir, &path);
            if let (Some(w), Flavor::Gfm) = (width, self.flavor) {
                return format!(
                    "<img src=\"{url}\" alt=\"{}\" width=\"{w}\">",
                    escape_html(alt)
                );
            }
            return format!("![{}]({url})", escape_md(alt));
        }
        if self.flavor == Flavor::Html && AUDIO_EXT.contains(&ext.as_str()) {
            let src = self
                .data_uri(&path, &ext)
                .unwrap_or_else(|| relative_url(&self.root_dir, &path));
            return format!("<audio src=\"{src}\" controls></audio>");
        }
        self.wikilink(inner, from)
    }

    fn data_uri(&self, path: &str, ext: &str) -> Option<String> {
        let bytes = std::fs::read(self.v.root().join(path)).ok()?;
        let mime = match ext {
            "jpg" | "jpeg" => "image/jpeg",
            "svg" => "image/svg+xml",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "bmp" => "image/bmp",
            "avif" => "image/avif",
            "mp3" => "audio/mpeg",
            "ogg" | "oga" | "opus" => "audio/ogg",
            "wav" => "audio/wav",
            "m4a" | "aac" => "audio/mp4",
            "flac" => "audio/flac",
            _ => "image/png",
        };
        Some(format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }

    /// The text of an embedded note (or a section of it), converted, when the embed is a note.
    fn embed_note(&mut self, inner: &str, from: &str) -> Option<String> {
        let p = link_parts(inner);
        let (path, kind) = self.resolve(p.target, from)?;
        // `![[Analysis.ipynb#^fig-load]]`: the output of the cell with that label.
        if let Some(label) = p.sub.and_then(|s| s.strip_prefix('^'))
            && matches!(kind, FileKind::Notebook | FileKind::Markdown)
            && let Some(text) = self.cell_embed(&path, label, false)
        {
            return Some(text);
        }
        if kind != FileKind::Markdown || self.depth >= 3 {
            return None;
        }
        let text = at_depth(
            self.v.read(&path).ok()?.content.replace("\r\n", "\n"),
            self.opts,
        );
        let (_, body) = split_frontmatter(&text);
        let part = match p.sub {
            Some(s) => section(body, s)?,
            None => body.to_string(),
        };
        self.depth += 1;
        let converted = self.convert(part.trim_matches('\n'), &path);
        self.depth -= 1;
        Some(if self.flavor == Flavor::Html {
            format!(
                "<div class=\"embed\" title=\"{}\">\n\n{converted}\n\n</div>",
                escape_html(&path)
            )
        } else {
            converted
        })
    }

    /// `{{< include _intro.qmd >}}` alone on a line: the file's text, converted, in its place.
    /// `{{< embed Analysis.ipynb#fig-load >}}`: the output of the cell with that label (and its
    /// code with `echo=true`).
    fn include(&mut self, line: &str, from: &str) -> Option<String> {
        let t = line.trim();
        if !t.starts_with("{{<") || self.depth >= 3 {
            return None;
        }
        let sc = crate::pandoc::shortcodes(t)
            .into_iter()
            .next()
            .filter(|s| {
                s.start == 0 && s.end == t.len() && (s.name == "include" || s.name == "embed")
            })?;
        let arg = &t[sc.arg_start..sc.arg_end];
        let (target, sub) = arg.split_once('#').unwrap_or((arg, ""));
        let path = crate::links::resolve_include(&self.v.index(), target, from)?;
        if sc.name == "embed" {
            let echo = sc
                .kv
                .iter()
                .any(|(k, v)| k == "echo" && v.eq_ignore_ascii_case("true"));
            return self.cell_embed(&path, sub.trim_start_matches('^'), echo);
        }
        if FileKind::from_path(&path) != FileKind::Markdown {
            return None;
        }
        let text = at_depth(
            self.v.read(&path).ok()?.content.replace("\r\n", "\n"),
            self.opts,
        );
        let (_, body) = split_frontmatter(&text);
        self.depth += 1;
        let converted = self.convert(body.trim_matches('\n'), &path);
        self.depth -= 1;
        Some(converted)
    }

    fn callout(&mut self, kind: &str, title: &str, body: &str, from: &str, indent: &str) -> String {
        let default_title = {
            let mut c = kind.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        };
        let shown = if title.is_empty() {
            default_title.clone()
        } else {
            title.to_string()
        };
        let inner = self.convert(body, from);
        if self.flavor == Flavor::Html {
            return format!(
                "<div class=\"callout callout-{}\">\n<div class=\"callout-title\">{}</div>\n\n{inner}\n\n</div>",
                escape_html(kind),
                escape_html(&self.inline_line(&shown, from))
            );
        }
        let quote = |s: &str| -> String {
            s.split('\n')
                .map(|l| {
                    if l.is_empty() {
                        format!("{indent}>")
                    } else {
                        format!("{indent}> {l}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut head = vec![];
        let alert = if self.flavor == Flavor::Gfm {
            github_alert(kind)
        } else {
            None
        };
        match alert {
            Some(a) => {
                head.push(format!("{indent}> [!{a}]"));
                if !title.is_empty() && !title.eq_ignore_ascii_case(&default_title) {
                    head.push(format!("{indent}> **{}**", self.inline_line(title, from)));
                }
            }
            None => head.push(format!("{indent}> **{}**", self.inline_line(&shown, from))),
        }
        if inner.trim().is_empty() {
            return head.join("\n");
        }
        if alert.is_none() {
            head.push(format!("{indent}>"));
        }
        format!("{}\n{}", head.join("\n"), quote(&inner))
    }

    fn query_block(&mut self, lang: &str, body: &str, from: &str) -> String {
        let method = match lang {
            "tasks" => "tasks.query",
            "query" => "query.run",
            _ => "timeline.query",
        };
        if lang == "timeline"
            && let Some(days) = crate::mcp::calendar_block(self.v, body, from)
        {
            return days;
        }
        let params = if lang == "timeline" {
            json!({ "source": body, "path": from })
        } else {
            json!({ "query": body, "path": from })
        };
        let r = match rpc::dispatch(self.v, method, params) {
            Ok(r) => r,
            Err(e) => return format!("> {lang} block not exported: {}", e.message),
        };
        let mut lines: Vec<String> = vec![];
        for e in r["errors"].as_array().into_iter().flatten() {
            lines.push(format!("> {}", e.as_str().unwrap_or("")));
        }
        match lang {
            "tasks" => {
                for g in r["groups"].as_array().into_iter().flatten() {
                    let names: Vec<&str> = g["names"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .filter(|n| !n.trim().is_empty())
                        .collect();
                    if !names.is_empty() {
                        lines.push(String::new());
                        lines.push(format!("**{}**", names.join(" › ")));
                        lines.push(String::new());
                    }
                    for t in g["tasks"].as_array().into_iter().flatten() {
                        lines.push(self.task_line(t, from));
                    }
                }
                if r["total"].as_u64() == Some(0) {
                    lines.push("*No tasks.*".into());
                }
            }
            "query" => lines.extend(self.query_result(&r, from)),
            _ => {
                for lane in r["lanes"].as_array().into_iter().flatten() {
                    let rows = lane["rows"].as_array().cloned().unwrap_or_default();
                    if rows.is_empty() {
                        continue;
                    }
                    // Lanes without a name (no grouping) get no heading.
                    if let Some(name) = lane["name"].as_str().filter(|n| !n.trim().is_empty()) {
                        lines.push(String::new());
                        lines.push(format!("**{name}**"));
                        lines.push(String::new());
                    }
                    for row in &rows {
                        lines.push(self.task_line(row, from));
                    }
                }
                let later = r["later"].as_array().cloned().unwrap_or_default();
                if !later.is_empty() {
                    lines.push(String::new());
                    lines.push("**Later**".into());
                    lines.push(String::new());
                    for row in &later {
                        lines.push(self.task_line(row, from));
                    }
                }
            }
        }
        let text = lines.join("\n");
        format!("\n{}\n", text.trim_matches('\n'))
    }

    fn task_line(&mut self, t: &Value, from: &str) -> String {
        let done = matches!(t["status_type"].as_str(), Some("DONE" | "CANCELLED"));
        let mut s = format!(
            "- [{}] {}",
            if done { "x" } else { " " },
            t["description"].as_str().unwrap_or("").trim()
        );
        for (label, key) in [
            ("start", "start"),
            ("scheduled", "scheduled"),
            ("due", "due"),
        ] {
            if let Some(d) = t[key].as_str() {
                s.push_str(&format!(" · {label} {d}"));
            }
        }
        if let Some(p) = t["path"].as_str()
            && p != from
        {
            s.push_str(&format!(" · [[{p}|{}]]", stem(p)));
        }
        self.inline_line(&s, from)
    }

    fn query_result(&mut self, r: &Value, from: &str) -> Vec<String> {
        let mut out = vec![];
        let kind = r["kind"].as_str().unwrap_or("list");
        let columns: Vec<String> = r["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| c.as_str().unwrap_or("").to_string())
            .collect();
        for g in r["groups"].as_array().into_iter().flatten() {
            if !g["key"].is_null() {
                out.push(String::new());
                out.push(format!("**{}**", self.cell(&g["key"], from)));
                out.push(String::new());
            }
            let rows = g["rows"].as_array().cloned().unwrap_or_default();
            match kind {
                "table" => {
                    let width = rows
                        .first()
                        .map(|r| r["cells"].as_array().map(Vec::len).unwrap_or(0))
                        .unwrap_or(columns.len());
                    let with_file = columns.len() == width + 1;
                    let header: Vec<String> =
                        columns.iter().map(|c| c.replace('|', "\\|")).collect();
                    out.push(format!("| {} |", header.join(" | ")));
                    out.push(format!(
                        "|{}|",
                        vec![" --- "; header.len().max(1)].join("|")
                    ));
                    for row in &rows {
                        let mut cells = vec![];
                        if with_file && let Some(p) = row["path"].as_str() {
                            cells.push(self.inline_line(&format!("[[{p}|{}]]", stem(p)), from));
                        }
                        for c in row["cells"].as_array().into_iter().flatten() {
                            cells.push(self.cell(c, from).replace('|', "\\|").replace('\n', " "));
                        }
                        out.push(format!("| {} |", cells.join(" | ")));
                    }
                    out.push(String::new());
                }
                "task" => {
                    for row in &rows {
                        if !row["task"].is_null() {
                            out.push(self.task_line(&row["task"], from));
                        }
                    }
                }
                _ => {
                    for row in &rows {
                        let cells: Vec<String> = row["cells"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|c| self.cell(c, from))
                            .collect();
                        let text = if cells.is_empty() {
                            row["path"]
                                .as_str()
                                .map(|p| self.inline_line(&format!("[[{p}|{}]]", stem(p)), from))
                                .unwrap_or_default()
                        } else {
                            cells.join(": ")
                        };
                        out.push(format!("- {text}"));
                    }
                }
            }
        }
        if r["count"].as_u64() == Some(0) {
            out.push("*No results.*".into());
        }
        out
    }

    fn cell(&mut self, v: &Value, from: &str) -> String {
        match v {
            Value::Null => String::new(),
            Value::Bool(b) => if *b { "✓" } else { "✗" }.into(),
            Value::Number(n) => n.to_string(),
            Value::String(s) => self.inline_line(s, from),
            Value::Array(a) => a
                .iter()
                .map(|x| self.cell(x, from))
                .collect::<Vec<_>>()
                .join(", "),
            Value::Object(o) => {
                if let Some(p) = o.get("$link").and_then(Value::as_str) {
                    let shown = o
                        .get("display")
                        .and_then(Value::as_str)
                        .unwrap_or_else(|| stem(p));
                    return self.inline_line(&format!("[[{p}|{shown}]]"), from);
                }
                o.iter()
                    .map(|(k, x)| format!("{k}: {}", self.cell(x, from)))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
    }
}

/// Remove `%%comments%%`. Returns None for a line that was all comment.
fn strip_comments(line: &str, in_comment: &mut bool) -> Option<String> {
    if !line.contains("%%") {
        return if *in_comment {
            None
        } else {
            Some(line.to_string())
        };
    }
    let mut out = String::new();
    let mut rest = line;
    while let Some(k) = rest.find("%%") {
        if !*in_comment {
            out.push_str(&rest[..k]);
        }
        *in_comment = !*in_comment;
        rest = &rest[k + 2..];
    }
    if !*in_comment {
        out.push_str(rest);
    }
    if out.trim().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Split a line into `(is_code, text)` pieces at backtick code spans.
fn code_spans(line: &str) -> Vec<(bool, &str)> {
    let mut out = vec![];
    let bytes = line.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let mut n = 0;
            while i + n < bytes.len() && bytes[i + n] == b'`' {
                n += 1;
            }
            let ticks = &line[i..i + n];
            if let Some(close) = line[i + n..].find(ticks) {
                let end = i + n + close + n;
                if start < i {
                    out.push((false, &line[start..i]));
                }
                out.push((true, &line[i..end]));
                start = end;
                i = end;
                continue;
            }
            i += n;
            continue;
        }
        i += 1;
    }
    if start < line.len() {
        out.push((false, &line[start..]));
    }
    out
}

/// The lines of a section: `Heading` (or `H1#H2`) or `^block-id`.
fn section(body: &str, sub: &str) -> Option<String> {
    let lines: Vec<&str> = body.split('\n').collect();
    if let Some(id) = sub.strip_prefix('^') {
        let i = lines
            .iter()
            .position(|l| l.trim_end().ends_with(&format!("^{id}")))?;
        let is_item = TASK.is_match(lines[i]) || lines[i].trim_start().starts_with(['-', '*', '+']);
        let (mut a, mut b) = (i, i);
        if !is_item {
            while a > 0 && !lines[a - 1].trim().is_empty() {
                a -= 1;
            }
            while b + 1 < lines.len() && !lines[b + 1].trim().is_empty() {
                b += 1;
            }
        }
        return Some(lines[a..=b].join("\n"));
    }
    let want = sub.rsplit('#').next().unwrap_or(sub).trim().to_lowercase();
    let mut in_code = false;
    let mut start: Option<(usize, usize)> = None;
    for (i, l) in lines.iter().enumerate() {
        if FENCE.is_match(l) {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if let Some(c) = HEADING.captures(l) {
            let level = c[1].len();
            match start {
                None if quarto::strip_attrs(c[2].trim()).to_lowercase() == want => {
                    start = Some((i, level))
                }
                Some((s, lv)) if level <= lv => return Some(lines[s..i].join("\n")),
                _ => {}
            }
        }
    }
    start.map(|(s, _)| lines[s..].join("\n"))
}

/// GitHub's alert for an Obsidian callout type, if it has one.
fn github_alert(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "note" | "info" | "todo" | "abstract" | "summary" | "tldr" => "NOTE",
        "tip" | "hint" | "success" | "check" | "done" => "TIP",
        "important" => "IMPORTANT",
        "warning" | "caution" | "attention" => "WARNING",
        "danger" | "error" | "failure" | "fail" | "missing" | "bug" => "CAUTION",
        _ => return None,
    })
}

/// A heading's anchor as GitHub makes it: lower case, spaces to hyphens, punctuation dropped.
pub fn slug(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                Some(c)
            } else if c == ' ' {
                Some('-')
            } else {
                None
            }
        })
        .collect()
}

/// A link from folder `from_dir` to vault path `to`, percent-encoded for Markdown.
fn relative_url(from_dir: &str, to: &str) -> String {
    let a: Vec<&str> = from_dir.split('/').filter(|s| !s.is_empty()).collect();
    let b: Vec<&str> = to.split('/').collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<String> = vec!["..".into(); a.len() - common];
    parts.extend(b[common..].iter().map(|s| s.to_string()));
    parts
        .join("/")
        .chars()
        .map(|c| match c {
            ' ' => "%20".into(),
            '(' => "%28".into(),
            ')' => "%29".into(),
            '<' => "%3C".into(),
            '>' => "%3E".into(),
            '#' => "%23".into(),
            '?' => "%3F".into(),
            '%' => "%25".into(),
            c => c.to_string(),
        })
        .collect()
}

fn escape_md(s: &str) -> String {
    s.replace('[', "\\[").replace(']', "\\]")
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn starts_with_heading(html: &str, title: &str) -> bool {
    let h = html.trim_start();
    h.starts_with("<h1")
        && h.split_once('>')
            .map(|(_, r)| {
                r.trim_start()
                    .to_lowercase()
                    .starts_with(&escape_html(title).to_lowercase())
            })
            .unwrap_or(false)
}

/// GitHub-flavored Markdown to HTML, with GitHub-style IDs on headings.
pub fn markdown_to_html(md: &str) -> String {
    to_html(md, false)
}

/// Markdown from somewhere untrusted (a model's answer) to HTML: raw HTML is shown as text.
pub fn markdown_to_safe_html(md: &str) -> String {
    to_html(md, true)
}

fn to_html(md: &str, safe: bool) -> String {
    use pulldown_cmark::{CowStr, Event, Options as O, Parser, Tag, TagEnd, html};
    // `# Results {#sec-results}`: exports have their attributes rewritten to ids and classes
    // (quarto.rs); a model's answer has its braces shown.
    let attrs = if safe {
        O::empty()
    } else {
        O::ENABLE_HEADING_ATTRIBUTES
    };
    let opts = attrs
        | O::ENABLE_TABLES
        | O::ENABLE_FOOTNOTES
        | O::ENABLE_STRIKETHROUGH
        | O::ENABLE_TASKLISTS
        | O::ENABLE_MATH
        | O::ENABLE_DEFINITION_LIST
        | O::ENABLE_GFM;
    let mut events: Vec<Event> = Parser::new_ext(md, opts)
        .map(|e| match e {
            Event::Html(t) | Event::InlineHtml(t) if safe => Event::Text(t),
            // Links and images to javascript: and the like go nowhere.
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) if safe && !safe_url(&dest_url) => Event::Start(Tag::Link {
                link_type,
                dest_url: CowStr::from("#"),
                title,
                id,
            }),
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) if safe && !safe_url(&dest_url) => Event::Start(Tag::Image {
                link_type,
                dest_url: CowStr::from(""),
                title,
                id,
            }),
            e => e,
        })
        .collect();
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut i = 0;
    while i < events.len() {
        if let Event::Start(Tag::Heading { id: None, .. }) = &events[i] {
            let mut text = String::new();
            for e in &events[i + 1..] {
                match e {
                    Event::End(TagEnd::Heading(_)) => break,
                    Event::Text(t) | Event::Code(t) => text.push_str(t),
                    _ => {}
                }
            }
            let base = slug(&text);
            let n = used.entry(base.clone()).or_insert(0);
            let id = if *n == 0 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            *n += 1;
            if let Event::Start(Tag::Heading { id: slot, .. }) = &mut events[i] {
                *slot = Some(CowStr::from(id));
            }
        }
        i += 1;
    }
    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    out
}

fn safe_url(u: &str) -> bool {
    let l = u.trim().to_ascii_lowercase();
    !l.contains(':')
        || l.starts_with("http:")
        || l.starts_with("https:")
        || l.starts_with("mailto:")
        || l.starts_with("ox-note:")
}

const CSS: &str = r#"
:root { --text: #1f1f24; --muted: #6a6a75; --border: #e1e1e6; --code-bg: #f3f3f6; --accent: #5b4bc4; }
* { box-sizing: border-box; }
html { -webkit-print-color-adjust: exact; print-color-adjust: exact; }
body { margin: 0; color: var(--text); background: #fff; font: 16px/1.6 var(--font-text); }
main { max-width: 46rem; margin: 0 auto; padding: 2.5rem 1.5rem 4rem; }
h1, h2, h3, h4, h5, h6 { line-height: 1.25; margin: 1.6em 0 0.6em; }
h1 { font-size: 1.9em; } h2 { font-size: 1.45em; } h3 { font-size: 1.2em; } h4 { font-size: 1.05em; }
h5, h6 { font-size: 1em; color: var(--muted); }
h1.title { margin-top: 0; }
p, ul, ol, blockquote, table, pre { margin: 0 0 1em; }
a { color: var(--accent); }
.internal-link { color: var(--accent); }
code, pre { font-family: var(--font-mono); font-size: 0.88em; }
code { background: var(--code-bg); padding: 0.1em 0.35em; border-radius: 4px; }
pre { background: var(--code-bg); padding: 0.9em 1em; border-radius: 6px; overflow-x: auto; }
pre code { background: none; padding: 0; }
blockquote { margin-left: 0; padding: 0.1em 1em; border-left: 3px solid var(--border); color: var(--muted); }
table { border-collapse: collapse; }
th, td { border: 1px solid var(--border); padding: 0.35em 0.7em; text-align: left; vertical-align: top; }
th { background: var(--code-bg); }
img { max-width: 100%; }
mark { background: #fff3a3; color: inherit; padding: 0 0.1em; }
hr { border: none; border-top: 1px solid var(--border); margin: 2em 0; }
li > input[type=checkbox] { margin: 0 0.45em 0 -1.3em; }
ul:has(> li > input[type=checkbox]) { list-style: none; }
.callout { border-left: 4px solid var(--c, #5b8def); background: color-mix(in srgb, var(--c, #5b8def) 8%, #fff); border-radius: 6px; padding: 0.7em 1em 0.1em; margin: 0 0 1em; }
.callout-title { font-weight: 650; color: var(--c, #5b8def); margin-bottom: 0.4em; }
.callout-tip, .callout-hint, .callout-success, .callout-check, .callout-done { --c: #2e9e5b; }
.callout-warning, .callout-caution, .callout-attention, .callout-question, .callout-help, .callout-faq { --c: #d98a00; }
.callout-danger, .callout-error, .callout-failure, .callout-fail, .callout-missing, .callout-bug { --c: #d64545; }
.callout-example { --c: #8a5cf5; }
.callout-quote, .callout-cite { --c: #8a8a96; }
dl { margin: 0 0 1em; } dt { font-weight: 600; } dd { margin: 0 0 0.5em 1.6em; }
.cloze { border-bottom: 2px solid var(--accent); }
.flashcard, .flashcards { border: 1px solid var(--border); border-radius: 6px; padding: 0.8em 1em 0; margin: 0 0 1em; break-inside: avoid; }
hr.flashcard-line { margin: 0 0 0.8em; }
.embed { border-left: 2px solid var(--border); padding-left: 1em; margin: 0 0 1em; }
.ox-block { margin: 0 0 1.2em; overflow-x: auto; }
.ox-block .ox-render { font-size: 14px; }
@media print { .ox-block { overflow: visible; } }
figure { margin: 0 0 1em; } figcaption, .caption { color: var(--muted); font-size: 0.92em; margin: 0.4em 0 1em; }
kbd { font-family: var(--font-mono); font-size: 0.85em; border: 1px solid var(--border); border-bottom-width: 2px; border-radius: 4px; padding: 0 0.35em; }
iframe.video, video { max-width: 100%; border: 0; }
.ox-outputs { margin: -0.4em 0 1em; padding-left: 0.8em; border-left: 2px solid var(--border); overflow-x: auto; }
.ox-outputs pre.nb-output { background: none; padding: 0.2em 0; margin: 0 0 0.4em; white-space: pre-wrap; }
.ox-outputs pre.nb-error, .ox-outputs pre.nb-stderr { color: #b3261e; }
.ox-outputs img { max-width: 100%; height: auto; display: block; margin: 0.4em 0; }
.ox-outputs .nb-html table { font-size: 0.9em; }
.ox-outputs .nb-chart { color: var(--muted); font-style: italic; }
.math-display { display: block; text-align: center; margin: 1em 0; overflow-x: auto; }
.footnote-definition { font-size: 0.9em; color: var(--muted); }
@media print { main { max-width: none; padding: 0; } a { color: inherit; } pre, blockquote, .callout, table, img { break-inside: avoid; } }
"#;

/// A whole HTML file: the body, the stylesheet and the note's fonts.
pub fn html_document(
    title: &str,
    body: &str,
    show_title: bool,
    ap: &crate::config::AppearanceConfig,
) -> String {
    let font = |v: &str, fallback: &str| {
        if v.trim().is_empty() {
            fallback.to_string()
        } else {
            format!("{}, {fallback}", v.trim())
        }
    };
    let text_font = font(
        &ap.text_font,
        "system-ui, -apple-system, \"Segoe UI\", Roboto, \"Noto Sans\", sans-serif",
    );
    let mono_font = font(
        &ap.mono_font,
        "ui-monospace, \"SFMono-Regular\", Menlo, Consolas, monospace",
    );
    let accent = if ap.light.accent.is_empty() {
        "#5b4bc4"
    } else {
        &ap.light.accent
    };
    // Heading sizes from the settings, after the built-in ones.
    let headings: String = ap
        .heading_size
        .entries()
        .iter()
        .filter(|(_, v)| crate::config::is_heading_size(v))
        .map(|(k, v)| format!("{k} {{ font-size: {v}; }}"))
        .collect::<Vec<_>>()
        .join(" ");
    let t = escape_html(title);
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"generator\" content=\"Ox\">\n<title>{t}</title>\n<style>:root {{ --font-text: {text_font}; --font-mono: {mono_font}; }}{CSS}:root {{ --accent: {accent}; }}{headings}</style>\n</head>\n<body>\n<main>\n{}{body}</main>\n</body>\n</html>\n",
        if show_title {
            format!("<h1 class=\"title\">{t}</h1>\n")
        } else {
            String::new()
        }
    )
}

// ---------------------------------------------------------------------------------------------
// Files and PDF

/// The folder exports go to by default: Downloads, else the home folder.
pub fn default_folder() -> PathBuf {
    // Android's apps run without HOME; its Downloads are in shared storage.
    if cfg!(target_os = "android") {
        return PathBuf::from("/storage/emulated/0/Download");
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dl = home.join("Downloads");
    if dl.is_dir() { dl } else { home }
}

/// `~` expanded; empty means the default folder.
pub fn expand_folder(folder: &str) -> PathBuf {
    let f = folder.trim();
    if f.is_empty() {
        return default_folder();
    }
    if let Some(rest) = f.strip_prefix("~")
        && let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
    {
        return PathBuf::from(home).join(rest.trim_start_matches(['/', '\\']));
    }
    PathBuf::from(f)
}

/// Where an export of `note` goes: `<folder>/<note name>.<ext>`.
pub fn target(folder: &str, note: &str, format: Format) -> Result<PathBuf> {
    let dir = expand_folder(folder);
    if !dir.is_absolute() {
        return Err(Error::Invalid(format!(
            "the export folder must be a full path, not {folder:?}"
        )));
    }
    let name: String = stem(note)
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '-'
            } else {
                c
            }
        })
        .collect();
    Ok(dir.join(format!("{name}.{}", format.extension())))
}

/// Chrome, Chromium, Edge or Brave, for printing PDFs. `OX_CHROME` names one explicitly.
pub fn find_browser() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("OX_CHROME")
        .map(PathBuf::from)
        .filter(|p| p.exists())
    {
        return Some(p);
    }
    let names = [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "microsoft-edge",
        "microsoft-edge-stable",
        "brave-browser",
        "chrome",
    ];
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            for n in names {
                for cand in [dir.join(n), dir.join(format!("{n}.exe"))] {
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
        }
    }
    let fixed = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
        "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
        "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/snap/bin/chromium",
    ];
    fixed.iter().map(PathBuf::from).find(|p| p.is_file())
}

/// Print an HTML document to a PDF file with a headless browser.
pub fn print_pdf(html: &str, out: &Path) -> std::result::Result<(), String> {
    let browser = find_browser().ok_or_else(|| {
        "no Chrome, Chromium, Edge or Brave found (set OX_CHROME to one)".to_string()
    })?;
    let work = std::env::temp_dir().join(format!(
        "ox-export-{}-{:x}",
        std::process::id(),
        rand_suffix()
    ));
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = (|| {
        let page = work.join("page.html");
        std::fs::write(&page, html).map_err(|e| e.to_string())?;
        let tmp_out = work.join("out.pdf");
        let mut child = Command::new(&browser)
            .arg("--headless")
            .arg("--disable-gpu")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-extensions")
            .arg("--no-pdf-header-footer")
            .arg(format!(
                "--user-data-dir={}",
                work.join("profile").display()
            ))
            .arg(format!("--print-to-pdf={}", tmp_out.display()))
            .arg(format!("file://{}", page.display()))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("could not start {}: {e}", browser.display()))?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if started.elapsed() > Duration::from_secs(90) => {
                    let _ = child.kill();
                    return Err("the browser took too long to print".into());
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(e) => return Err(e.to_string()),
            }
        }
        if !tmp_out.is_file() {
            let mut err = String::new();
            if let Some(mut s) = child.stderr.take() {
                use std::io::Read;
                let _ = s.read_to_string(&mut err);
            }
            let last = err
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("no output");
            return Err(format!("the browser printed no PDF ({last})"));
        }
        if let Some(dir) = out.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::copy(&tmp_out, out).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn rand_suffix() -> u64 {
    use std::hash::{BuildHasher, RandomState};
    RandomState::new().hash_one(Instant::now())
}

/// Write an export: text for Markdown and HTML, a printed PDF for PDF.
/// Citations in Markdown on its way to HTML, formatted in the vault's style, with the
/// bibliography at a `[bibliography]` line or at the end.
fn cite_html(v: &Vault, lib: &crate::library::Library, md: &str) -> String {
    let groups = crate::cite::scan(md);
    if groups.is_empty() {
        return md.to_string();
    }
    let Ok(style) = v.cite_style() else {
        return md.to_string();
    };
    let items: Vec<Vec<crate::cite::Item>> = groups.iter().map(|g| g.items.clone()).collect();
    let out = lib.render(&style, &items);
    let mut text = String::with_capacity(md.len());
    let mut at = 0;
    for (g, r) in groups.iter().zip(&out.citations) {
        let Some(r) = r else { continue };
        text.push_str(&md[at..g.start]);
        let keys: Vec<&str> = g.items.iter().map(|i| i.key.as_str()).collect();
        text.push_str(&format!(
            "<span class=\"citation\" data-cites=\"{}\">{}</span>",
            keys.join(" ").replace('"', "&quot;"),
            r.html
        ));
        at = g.end;
    }
    text.push_str(&md[at..]);
    if out.bibliography.is_empty() {
        return text;
    }
    let entries: String = out
        .bibliography
        .iter()
        .map(|(k, h)| {
            format!(
                "<div class=\"csl-entry\" id=\"ref-{}\">{h}</div>\n",
                k.replace('"', "")
            )
        })
        .collect();
    let block = format!("<div class=\"references\">\n{entries}</div>\n");
    match text.lines().position(|l| l.trim() == "[bibliography]") {
        Some(n) => text
            .lines()
            .enumerate()
            .map(|(i, l)| {
                if i == n {
                    block.trim_end().to_string()
                } else {
                    l.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        None => format!("{}\n\n## References\n\n{block}", text.trim_end()),
    }
}

/// For a Markdown export: the cited references as CSL JSON beside it (`Note.json`), so Pandoc
/// or Quarto can format them. Returns the file written, if any.
pub fn save_references(
    v: &Vault,
    out: &Path,
    format: Format,
    content: &str,
) -> std::result::Result<Option<PathBuf>, String> {
    if !matches!(format, Format::Gfm | Format::CommonMark) {
        return Ok(None);
    }
    let keys = crate::cite::keys(content);
    let Some(lib) = v.library().filter(|_| !keys.is_empty()) else {
        return Ok(None);
    };
    let json = lib.csl_json(&keys);
    if json.as_array().is_none_or(|a| a.is_empty()) {
        return Ok(None);
    }
    let path = out.with_extension("json");
    let text = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
    std::fs::write(&path, text + "\n").map_err(|e| e.to_string())?;
    Ok(Some(path))
}

/// Write an export. A Markdown export's output images (data URIs) go in a folder beside it.
pub fn save(out: &Path, format: Format, content: &str) -> std::result::Result<(), String> {
    match format {
        Format::Pdf => print_pdf(content, out),
        _ => {
            if let Some(dir) = out.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let text = if format == Format::Html {
                std::borrow::Cow::Borrowed(content)
            } else {
                std::borrow::Cow::Owned(outputs::save_images(out, content)?)
            };
            std::fs::write(out, text.as_bytes()).map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, std::sync::Arc<Vault>) {
        let d = tempfile::tempdir().unwrap();
        for (p, t) in files {
            let path = d.path().join(p);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, t).unwrap();
        }
        let v = Vault::open(d.path()).unwrap();
        (d, v)
    }

    fn md(v: &Vault, path: &str, f: Format) -> String {
        render(v, path, f, &Options::default()).unwrap().text
    }

    const QUARTO_NOTE: &str = "---\ntitle: Report\nauthor: Ana\n---\n# Results {#sec-results}\n\n\
::: {.callout-tip}\n## Read this first\nInside the **tip**.\n:::\n\n\
:::: {.columns #main}\n::: {}\nIn a div.\n:::\n::::\n\n\
![Growth by year](g.png){#fig-growth width=50%}\n\n\
As @fig-growth shows (see [@fig-growth] and [-@fig-growth]), in @sec-results; not @fig-missing \
or user@fig-mail.com. By {{< meta author >}}, press {{< kbd Ctrl-C >}}, {{< var site.name >}}.\n\n\
| a |\n|---|\n| 1 |\n: Totals {#tbl-totals}\n\n\
$$\nE = mc^2\n$$ {#eq-energy}\n\n\
```{python}\n#| code-fold: true\nprint(1)\n```\n\n\
```{mermaid}\n%%| fig-cap: Flow\ngraph LR; A-->B\n```\n\n\
`@fig-growth` stays, as does {{{< meta author >}}}.\n";

    #[test]
    fn quarto_syntax_in_html() {
        let (_d, v) = vault(&[("Report.qmd", QUARTO_NOTE), ("g.png", "")]);
        let r = render(&v, "Report.qmd", Format::Html, &Options::default()).unwrap();
        let h = &r.text;
        assert!(r.needs_render, "the var shortcode is left for the editor");
        for want in [
            "<h1 id=\"sec-results\">Results</h1>",
            "<div class=\"callout callout-tip\">\n<div class=\"callout-title\">Read this first</div>",
            "Inside the <strong>tip</strong>.",
            "<div id=\"main\" class=\"columns\">\n<div>",
            "<figure id=\"fig-growth\">",
            "<img src=\"g.png\" alt=\"Growth by year\" style=\"width: 50%\">",
            "<figcaption>Figure 1: Growth by year</figcaption>",
            "As <a class=\"crossref\" href=\"#fig-growth\">Figure 1</a> shows (see <a class=\"crossref\" href=\"#fig-growth\">Figure 1</a> and <a class=\"crossref\" href=\"#fig-growth\">1</a>), in <a class=\"crossref\" href=\"#sec-results\">Results</a>; not <strong>?@fig-missing</strong>",
            "user@fig-mail.com",
            "By Ana, press <kbd>Ctrl-C</kbd>,",
            "<span class=\"ox-shortcode\" data-name=\"var\"",
            "<p class=\"caption\" id=\"tbl-totals\">Table 1: Totals</p>",
            "<a id=\"eq-energy\"></a>",
            "\\tag{1}",
            "<code class=\"language-python\">print(1)",
            "<code class=\"language-mermaid\">graph LR",
            "<code>@fig-growth</code> stays, as does {{&lt; meta author &gt;}}.",
        ] {
            assert!(h.contains(want), "missing {want:?} in\n{h}");
        }
        for not in ["{#", ":::", "#|", "%%|", "{python}"] {
            assert!(!h.contains(not), "{not:?} left in\n{h}");
        }
    }

    #[test]
    fn flashcards_spans_and_definition_lists_in_html() {
        let note = "::: {.flashcard #abc234 deck=\"x\"}\nWhat *is* it? ![[s.mp3]]\n\n. . .\n\nIt [is [so]{.cloze n=2} `]{.x}`]{.cloze n=1}\n:::\n\n::: {.flashcards}\n[perro]{#dog234}\n:   a **dog** {#not-a-caption}\n\n    more\n:::\n\nterm\n: other\n\n. . .\n";
        let (_d, v) = vault(&[("Cards.md", note), ("s.mp3", "x")]);
        let h = render(&v, "Cards.md", Format::Html, &Options::default())
            .unwrap()
            .text;
        for want in [
            "<div id=\"abc234\" class=\"flashcard\" data-deck=\"x\">",
            "<p>What <em>is</em> it? <audio src=\"data:audio/mpeg;base64,eA==\" controls></audio></p>\n<hr class=\"flashcard-line\">",
            "It <span class=\"cloze\" data-n=\"1\">is <span class=\"cloze\" data-n=\"2\">so</span> <code>]{.x}</code></span>",
            "<dt><span id=\"dog234\">perro</span></dt>\n<dd>",
            "a <strong>dog</strong> {#not-a-caption}",
            "<p>more</p>\n</dd>",
            "<dt>term</dt>\n<dd>other</dd>",
            "<p>. . .</p>",
        ] {
            assert!(h.contains(want), "missing {want:?} in\n{h}");
        }
    }

    #[test]
    fn quarto_syntax_kept_in_markdown() {
        let (_d, v) = vault(&[("Report.qmd", QUARTO_NOTE), ("g.png", "")]);
        let body = QUARTO_NOTE
            .split_once("---\n\n")
            .map(|(_, b)| b)
            .unwrap_or("");
        let cm = md(&v, "Report.qmd", Format::CommonMark);
        assert!(cm.ends_with(body), "CommonMark keeps it all:\n{cm}");
        let gfm = md(&v, "Report.qmd", Format::Gfm);
        assert!(
            gfm.contains("> [!TIP]\n> **Read this first**\n> Inside the **tip**.\n\n"),
            "{gfm}"
        );
        assert!(
            gfm.contains(":::: {.columns #main}\n::: {}\nIn a div.\n:::\n::::"),
            "{gfm}"
        );
        assert!(
            gfm.contains("As @fig-growth shows") && gfm.contains("{{< meta author >}}"),
            "{gfm}"
        );
    }

    #[test]
    fn quarto_includes_are_copied_in() {
        let (_d, v) = vault(&[
            ("_quarto.yml", "project:\n  type: book\n"),
            (
                "Book/Ch1.qmd",
                "# One\n\n{{< include _part.qmd >}}\n\n{{< include /shared/_end.md >}}\n",
            ),
            (
                "Book/_part.qmd",
                "---\ntitle: x\n---\nThe **part** with [[Ch1]].\n",
            ),
            ("shared/_end.md", "The end."),
        ]);
        let out = md(&v, "Book/Ch1.qmd", Format::Gfm);
        assert!(
            out.contains("The **part** with [Ch1](Ch1.qmd).") && out.contains("The end."),
            "{out}"
        );
        assert!(
            !out.contains("include") && !out.contains("title: x"),
            "{out}"
        );
    }

    /// A notebook in nbformat 4: markdown cells and (code, outputs) cells.
    fn notebook(cells: &[(&str, &str, &str)], paired: Option<&str>) -> String {
        let cells: Vec<Value> = cells
            .iter()
            .map(|(kind, src, outputs)| {
                if *kind == "markdown" {
                    json!({ "cell_type": "markdown", "metadata": {}, "source": src })
                } else {
                    json!({ "cell_type": "code", "execution_count": 1, "metadata": {},
                            "source": src, "outputs": serde_json::from_str::<Value>(outputs).unwrap() })
                }
            })
            .collect();
        let mut meta = json!({ "kernelspec": { "name": "python3", "display_name": "Python 3", "language": "python" } });
        if let Some(note) = paired {
            meta["ox"] = json!({ "paired": note });
        }
        json!({ "cells": cells, "metadata": meta, "nbformat": 4, "nbformat_minor": 5 }).to_string()
    }

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

    #[test]
    fn outputs_and_cell_options_in_exports() {
        let stream =
            |t: &str| format!(r#"[{{"output_type":"stream","name":"stdout","text":"{t}"}}]"#);
        let image = format!(
            r#"[{{"output_type":"display_data","metadata":{{}},"data":{{"image/png":"{PNG}","text/plain":"<Figure>"}}}}]"#
        );
        let result = r#"[{"output_type":"execute_result","execution_count":1,"metadata":{},"data":{"text/plain":"42"}}]"#;
        let nb = notebook(
            &[
                ("markdown", "# Analysis", ""),
                (
                    "code",
                    "#| label: fig-load\nprint('loaded')",
                    &stream("loaded\\n"),
                ),
                ("code", "plot()", &image),
                ("code", "#| echo: false\nanswer()", result),
                ("code", "#| include: false\nsecret()", &stream("hidden\\n")),
                ("code", "#| output: false\nquiet()", &stream("unseen\\n")),
            ],
            None,
        );
        let side = notebook(
            &[
                ("code", "print('paired')", &stream("from the sidecar\\n")),
                ("code", "#| eval: false\nskipped()", &stream("stale\\n")),
            ],
            Some("Report.md"),
        );
        let (d, v) = vault(&[
            ("Analysis.ipynb", &nb),
            (
                "Report.md",
                "---\njupyter: python3\n---\nText.\n\n```python\nprint('paired')\n```\n\n```{python}\n#| eval: false\nskipped()\n```\n\n```bash\nls\n```\n",
            ),
            ("_Report.ipynb", &side),
            (
                "Uses.md",
                "![[Analysis.ipynb#^fig-load]]\n\n{{< embed Analysis.ipynb#fig-load echo=true >}}\n\n![[Report#^nothing]]\n",
            ),
        ]);

        // HTML: outputs after their code, `#|` lines hidden, options applied.
        let html = md(&v, "Analysis.ipynb", Format::Html);
        assert!(
            html.contains("<pre class=\"nb-output\">loaded</pre>"),
            "{html}"
        );
        assert!(html.contains(&format!("<img class=\"nb-image\" src=\"data:image/png;base64,{PNG}\" alt=\"&lt;Figure&gt;\">")), "{html}");
        assert!(
            html.contains("<pre class=\"nb-output\">42</pre>") && !html.contains("answer()"),
            "{html}"
        );
        assert!(
            !html.contains("secret()") && !html.contains("hidden"),
            "{html}"
        );
        assert!(
            html.contains("quiet()") && !html.contains("unseen"),
            "{html}"
        );
        assert!(
            !html.contains("#| label") && !html.contains("#| echo"),
            "{html}"
        );
        // Markdown: text in code blocks, images as data URIs, the code as written.
        let gfm = md(&v, "Analysis.ipynb", Format::Gfm);
        assert!(
            gfm.contains("```python\n#| label: fig-load\nprint('loaded')\n```\n\n```\nloaded\n```"),
            "{gfm}"
        );
        assert!(
            gfm.contains(&format!("![](data:image/png;base64,{PNG})")),
            "{gfm}"
        );
        assert!(
            gfm.contains("```\n42\n```") && !gfm.contains("answer()"),
            "{gfm}"
        );
        assert!(
            !gfm.contains("secret()") && !gfm.contains("unseen"),
            "{gfm}"
        );

        // A paired note: its sidecar's outputs, matched to its blocks; other languages alone.
        let html = md(&v, "Report.md", Format::Html);
        assert!(
            html.contains("<pre class=\"nb-output\">from the sidecar</pre>"),
            "{html}"
        );
        assert!(
            html.contains("skipped()") && !html.contains("stale"),
            "{html}"
        );
        assert!(
            html.contains("ls") && html.matches("class=\"ox-outputs\"").count() == 1,
            "{html}"
        );

        // Embeds by label: the output, and the code too with echo=true.
        let html = md(&v, "Uses.md", Format::Html);
        assert_eq!(
            html.matches("<pre class=\"nb-output\">loaded</pre>")
                .count(),
            2,
            "{html}"
        );
        assert_eq!(
            html.matches("print(&#x27;loaded&#x27;)").count()
                + html.matches("print('loaded')").count(),
            1,
            "{html}"
        );
        let gfm = md(&v, "Uses.md", Format::Gfm);
        assert!(gfm.starts_with("```\nloaded\n```"), "{gfm}");
        assert!(!gfm.contains("embed"), "{gfm}");

        // Saved as Markdown, output images go in a folder beside the export.
        let gfm = md(&v, "Analysis.ipynb", Format::Gfm);
        let out = d.path().join("out/My Analysis.md");
        save(&out, Format::Gfm, &gfm).unwrap();
        let saved = std::fs::read_to_string(&out).unwrap();
        assert!(
            saved.contains("![](<My Analysis_files/output-1.png>)") && !saved.contains("base64"),
            "{saved}"
        );
        let png = std::fs::read(d.path().join("out/My Analysis_files/output-1.png")).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
    }

    #[test]
    fn comments_are_left_out_unless_kept() {
        let note = "# A\n\nOne ==two==[^c1] ==three[^c2]== four.[^1]\n\n[^1]: A footnote.\n\n[^c1]: **Ana**, 2026-12-07 09:00: Hm.\n    - **Bo**, 2026-12-07 10:00: Yes.\n[^c2]: **Ana**, 2026-12-07 09:05: Kept.\n";
        let (_d, v) = vault(&[("A.md", note), ("B.md", "Before\n\n![[A]]\n")]);
        let out = md(&v, "A.md", Format::Gfm);
        assert!(
            out.contains("One two <mark>three</mark> four.[^1]"),
            "{out}"
        );
        assert!(
            !out.contains("c1") && !out.contains("Ana") && out.contains("[^1]: A footnote."),
            "{out}"
        );
        // Embedded, too.
        let out = md(&v, "B.md", Format::Gfm);
        assert!(out.contains("One two") && !out.contains("Ana"), "{out}");
        let kept = render(
            &v,
            "A.md",
            Format::Gfm,
            &Options {
                comments: true,
                ..Options::default()
            },
        )
        .unwrap()
        .text;
        assert!(
            kept.contains("[^c1]") && kept.contains("**Bo**, 2026-12-07 10:00: Yes."),
            "{kept}"
        );
    }

    #[test]
    fn comments_on_code_are_left_out_kept_or_not() {
        let mut nb: Value =
            serde_json::from_str(&notebook(&[("code", "x = 1", "[]")], None)).unwrap();
        nb["cells"][0]["metadata"] = json!({ "ox": { "comments": [ {
            "id": "c1", "line": 0, "anchor": "x = 1",
            "comment": { "author": "Ana", "time": "2026-12-07 09:00", "text": "Why one?" },
            "replies": [] } ] } });
        let (_d, v) = vault(&[("N.ipynb", &nb.to_string())]);
        for comments in [false, true] {
            for f in [Format::Gfm, Format::Html] {
                let out = render(
                    &v,
                    "N.ipynb",
                    f,
                    &Options {
                        comments,
                        ..Options::default()
                    },
                )
                .unwrap()
                .text;
                assert!(
                    out.contains("x = 1") && !out.contains("Why one?") && !out.contains("Ana"),
                    "{out}"
                );
            }
        }
    }

    #[test]
    fn links_embeds_and_marks() {
        let (_d, v) = vault(&[
            (
                "Notes/A.md",
                "---\ntags: [x]\n---\n# A\nSee [[B]] and [[Projects/C#Plan|the plan]] and [[Missing]].\n==important== `[[code]]` ^abc\n%%hidden%%\nKept %%gone%% here\n![[pic.png|200]]\n",
            ),
            ("Notes/B.md", "B text"),
            ("Projects/C.md", "# Plan\nDo it."),
            ("Notes/pic.png", "PNG"),
        ]);
        let out = md(&v, "Notes/A.md", Format::Gfm);
        assert!(!out.contains("tags:"), "frontmatter dropped: {out}");
        assert!(
            out.contains("See [B](B.md) and [the plan](../Projects/C.md#plan) and Missing."),
            "{out}"
        );
        assert!(out.contains("<mark>important</mark> `[[code]]`\n"), "{out}");
        assert!(
            !out.contains("hidden") && out.contains("Kept  here"),
            "{out}"
        );
        assert!(
            out.contains("<img src=\"pic.png\" alt=\"pic\" width=\"200\">"),
            "{out}"
        );
        let cm = md(&v, "Notes/A.md", Format::CommonMark);
        assert!(cm.contains("![pic](pic.png)"), "{cm}");
    }

    #[test]
    fn callouts() {
        let (_d, v) = vault(&[
            (
                "A.md",
                "> [!warning] Mind the gap\n> Text [[B]]\n\n> [!quote]\n> Words\n",
            ),
            ("B.md", ""),
        ]);
        let g = md(&v, "A.md", Format::Gfm);
        assert!(
            g.contains("> [!WARNING]\n> **Mind the gap**\n> Text [B](B.md)"),
            "{g}"
        );
        assert!(g.contains("> **Quote**\n>\n> Words"), "{g}");
        let c = md(&v, "A.md", Format::CommonMark);
        assert!(c.contains("> **Mind the gap**\n>\n> Text [B](B.md)"), "{c}");
        let h = render(&v, "A.md", Format::Html, &Options::default())
            .unwrap()
            .text;
        assert!(h.contains("<div class=\"callout callout-warning\">\n<div class=\"callout-title\">Mind the gap</div>"), "{h}");
        assert!(
            h.contains("<span class=\"internal-link\" title=\"B.md\">B</span>"),
            "{h}"
        );
    }

    #[test]
    fn section_metadata_and_calendars() {
        let (_d, v) = vault(&[
            (
                "A.md",
                "## Sync\n\n```meta\nstartTime: 14:00\n```\n\ntext\n\n```meta\nx: 1\n```\n",
            ),
            (
                "B.md",
                "---\ndate: 2027-01-12\n---\n- Dentist [startTime:: 14:00] [endTime:: 15:00]\n\n```timeline\nlayout calendar\nspan 3 days\n```\n",
            ),
        ]);
        let out = md(&v, "A.md", Format::Gfm);
        assert!(out.contains("## Sync\n\ntext"), "{out}");
        assert!(
            out.contains("x: 1"),
            "one that is not right under a heading is code: {out}"
        );
        let out = md(&v, "B.md", Format::Gfm);
        assert!(
            out.contains("**Tuesday, 12 January 2027**\n\n- 14:00–15:00 Dentist"),
            "{out}"
        );
    }

    #[test]
    fn embedded_notes_and_sections() {
        let (_d, v) = vault(&[
            ("A.md", "Before\n![[B#Two]]\nAfter ![[B]] inline\n"),
            (
                "B.md",
                "# One\nfirst\n## Two\nsecond [[A]]\n# Three\nthird\n",
            ),
        ]);
        let out = md(&v, "A.md", Format::Gfm);
        assert!(
            out.contains("Before\n\n## Two\nsecond [A](A.md)\n\nAfter [B](B.md) inline"),
            "{out}"
        );
        assert!(!out.contains("third"), "{out}");
    }

    #[test]
    fn query_blocks_become_lists() {
        let (_d, v) = vault(&[
            (
                "A.md",
                "```tasks\nnot done\n```\n```js\n[[NotALink]]\n```\n",
            ),
            (
                "T.md",
                "- [ ] Write it 📅 2026-12-01\n- [x] Done one\n- [/] Halfway\n",
            ),
        ]);
        let out = md(&v, "A.md", Format::Gfm);
        assert!(
            out.contains("- [ ] Write it · due 2026-12-01 · [T](T.md)"),
            "{out}"
        );
        assert!(out.contains("- [ ] Halfway"), "{out}");
        assert!(!out.contains("Done one"), "{out}");
        assert!(
            out.contains("```js\n[[NotALink]]\n```"),
            "code untouched: {out}"
        );
        let tasks = md(&v, "T.md", Format::Gfm);
        assert!(
            tasks.contains("- [ ] Halfway"),
            "custom status mapped: {tasks}"
        );
    }

    #[test]
    fn query_blocks_in_html_leave_a_placeholder_to_draw() {
        let (_d, v) = vault(&[
            ("Day.md", "# Day\n\n```timeline\nnot done\n```\n"),
            ("T.md", "- [ ] Write it 📅 2026-12-01\n"),
        ]);
        let r = render(&v, "Day.md", Format::Html, &Options::default()).unwrap();
        assert!(r.needs_render);
        let src = base64::engine::general_purpose::STANDARD.encode("not done");
        assert!(
            r.text.contains(&format!("<div class=\"ox-block\" data-lang=\"timeline\" data-path=\"Day.md\" data-source=\"{src}\">")),
            "{}",
            r.text
        );
        assert!(r.text.contains("Write it"), "the list stays as a fallback");
        assert!(
            !r.text.contains("<hr"),
            "a lane without a name is not a heading: {}",
            r.text
        );
        let md = render(&v, "Day.md", Format::Gfm, &Options::default())
            .unwrap()
            .text;
        assert!(!md.contains("ox-block") && !md.contains("****"), "{md}");
    }

    #[test]
    fn notes_at_a_depth() {
        let note = "# Survey\n\nThree candidates passed.{d1} Two were close calls.{d3}\n\n{d2}\nBatch details.\n\n```python\nprint('{d2} stays in code')\n```\n";
        let (_d, v) = vault(&[("Survey.3dmd", note), ("Index.md", "See [[Survey]].\n")]);
        assert_eq!(
            v.index().resolve("Survey", "Index.md").as_deref(),
            Some("Survey.3dmd")
        );
        let at = |depth| {
            render(
                &v,
                "Survey.3dmd",
                Format::Gfm,
                &Options {
                    depth,
                    ..Options::default()
                },
            )
            .unwrap()
            .text
        };
        let one = at(Some(1));
        assert!(
            one.contains("Three candidates passed.")
                && !one.contains("close calls")
                && !one.contains("Batch details"),
            "{one}"
        );
        assert!(
            !one.contains("{d1}") && !one.contains("{d3}"),
            "no tags outside code: {one}"
        );
        assert!(
            one.contains("print('{d2} stays in code')"),
            "code untouched: {one}"
        );
        let all = at(None);
        assert!(
            all.contains("Two were close calls.")
                && all.contains("Batch details.")
                && !all.contains("{d1}"),
            "{all}"
        );
        // Agents read at a depth.
        let read = crate::mcp::call_tool_text(
            &v,
            "read_note",
            &serde_json::json!({ "path": "Survey.3dmd", "depth": 2 }),
        )
        .unwrap();
        assert!(
            read.contains("Batch details.") && !read.contains("close calls"),
            "{read}"
        );
        // Search snippets read without the tags.
        let s = v.search("close", 10);
        assert_eq!(
            s.hits[0].matches[0].text,
            "Three candidates passed. Two were close calls."
        );
        let r = crate::rpc::dispatch(
            &v,
            "depth.render",
            serde_json::json!({ "path": "Survey.3dmd", "depth": 2 }),
        )
        .unwrap();
        assert_eq!(r["levels"], serde_json::json!([1, 2, 3]));
        assert!(r["text"].as_str().unwrap().contains("Batch details."));
    }

    #[test]
    fn html_document() {
        let (_d, v) = vault(&[(
            "Note.md",
            "## Intro\nMaths $x^2$ and ~~old~~.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] done\n",
        )]);
        let r = render(&v, "Note.md", Format::Html, &Options::default()).unwrap();
        assert!(r.needs_render);
        let h = &r.text;
        assert!(
            h.starts_with("<!doctype html>")
                && h.contains("<title>Note</title>")
                && h.contains("<h1 class=\"title\">Note</h1>"),
            "{h}"
        );
        assert!(h.contains("<h2 id=\"intro\">Intro</h2>"), "{h}");
        assert!(h.contains("class=\"math math-inline\""), "{h}");
        assert!(
            h.contains("<del>old</del>")
                && h.contains("<table>")
                && h.contains("type=\"checkbox\""),
            "{h}"
        );
        // Heading sizes from the settings follow the built-in ones; anything else is left out.
        let mut ap = crate::config::AppearanceConfig::default();
        ap.heading_size.h2 = "30px".into();
        ap.heading_size.h3 = "1em; } body { x".into();
        let h = super::html_document("T", "<h2>x</h2>", false, &ap);
        assert!(h.contains("}h2 { font-size: 30px; }</style>"), "{h}");
        assert!(!h.contains("body { x"), "{h}");
    }

    #[test]
    fn safe_html_for_model_answers() {
        let h = markdown_to_safe_html(
            "Hi <script>alert(1)</script> [x](javascript:alert(1)) [n](ox-note:Alpha) **b**",
        );
        assert!(
            !h.contains("<script>") && h.contains("&lt;script&gt;"),
            "{h}"
        );
        assert!(
            h.contains("href=\"#\"")
                && h.contains("href=\"ox-note:Alpha\"")
                && h.contains("<strong>b</strong>"),
            "{h}"
        );
    }

    #[test]
    fn paths_and_slugs() {
        assert_eq!(
            relative_url("Daily", "Projects/My Plan (v2).md"),
            "../Projects/My%20Plan%20%28v2%29.md"
        );
        assert_eq!(relative_url("", "a.md"), "a.md");
        assert_eq!(slug("Hello, World: 2!"), "hello-world-2");
        let t = target("/tmp/out", "Daily/2026-11-27.md", Format::Pdf).unwrap();
        assert_eq!(t, PathBuf::from("/tmp/out/2026-11-27.pdf"));
        assert!(target("relative", "a.md", Format::Gfm).is_err());
    }
}
