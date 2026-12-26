//! The reference library's engine: BibLaTeX and CSL JSON files read, and citations formatted in
//! a CSL style, with hayagriva.

use super::*;
use crate::cite;
use hayagriva::citationberg::json::Item as CslItem;
use hayagriva::citationberg::taxonomy::Locator;
use hayagriva::citationberg::{IndependentStyle, Locale, Style};
use hayagriva::{
    BibliographyDriver, BibliographyRequest, CitationItem, CitationRequest, CitePurpose, ElemChild,
    ElemChildren, LocatorPayload, SpecificLocator,
};

pub(super) enum Items {
    Csl(Vec<CslItem>),
    Bib(Vec<hayagriva::Entry>),
}

/// A reference as CSL JSON, where the library was read as such.
pub(super) fn csl(items: &Items, i: usize) -> Option<Value> {
    match items {
        Items::Csl(items) => Some(serde_json::to_value(&items[i]).unwrap_or_default()),
        Items::Bib(_) => None,
    }
}

/// Zotero's items in the order of their keys, as the references are.
pub(super) fn sort_csl(items: &mut Items) {
    if let Items::Csl(items) = items {
        items.sort_by(|a, b| a.id().cmp(&b.id()));
    }
}

pub(super) fn load_file(p: &Path) -> Result<Library, String> {
    let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let stamps = vec![(p.to_path_buf(), mtime(p))];
    let source = p.display().to_string();
    let is_json = p
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        || text.trim_start().starts_with('[');
    if is_json {
        let items: Vec<Value> =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        return Ok(from_csl(source, items, vec![], stamps));
    }
    let lib = hayagriva::io::from_biblatex_str(&text).map_err(|errs| {
        format!(
            "{}: {}",
            p.display(),
            errs.iter()
                .take(3)
                .map(|e| format!("{e:?}"))
                .collect::<Vec<_>>()
                .join("; ")
        )
    })?;
    let entries: Vec<hayagriva::Entry> = lib.iter().cloned().collect();
    let refs = entries.iter().map(entry_reference).collect();
    Ok(Library::build(
        source,
        refs,
        Items::Bib(entries),
        vec![],
        stamps,
    ))
}

pub(super) fn from_csl(
    source: String,
    items: Vec<Value>,
    mut warnings: Vec<String>,
    stamps: Vec<(PathBuf, Option<SystemTime>)>,
) -> Library {
    let mut refs = Vec::new();
    let mut csl = Vec::new();
    let mut seen = HashSet::new();
    for v in items {
        let Some(key) = v.get("id").and_then(|k| match k {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }) else {
            continue;
        };
        if !seen.insert(key.clone()) {
            warnings.push(format!("the key {key} is used twice; the first is kept"));
            continue;
        }
        // Ox's own fields, and values CSL JSON has no place for (true/false, null), are left
        // out of what hayagriva reads.
        let mut clean = v.clone();
        if let Some(o) = clean.as_object_mut() {
            o.retain(|k, x| !k.starts_with("ox-") && !matches!(x, Value::Bool(_) | Value::Null));
        }
        match serde_json::from_value::<CslItem>(clean) {
            Ok(item) => {
                let mut r = csl_reference(&key, &v);
                r.zotero = v
                    .get("ox-zotero")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or(r.zotero);
                r.generated_key = v.get("ox-generated").and_then(Value::as_bool) == Some(true);
                refs.push(r);
                csl.push(item);
            }
            Err(e) => warnings.push(format!("{key}: {e}")),
        }
    }
    Library::build(source, refs, Items::Csl(csl), warnings, stamps)
}

/// A reference from a BibLaTeX entry.
fn entry_reference(e: &hayagriva::Entry) -> Reference {
    let names: Vec<(String, String)> = e
        .authors()
        .or_else(|| e.editors())
        .unwrap_or(&[])
        .iter()
        .map(|p| match &p.given_name {
            Some(g) => (format!("{}, {g}", p.name), format!("{g} {}", p.name)),
            None => (p.name.clone(), p.name.clone()),
        })
        .collect();
    let date = e.date_any();
    let parent = e.parents().first();
    let opt = |s: String| (!s.trim().is_empty()).then(|| s.trim().to_string());
    Reference {
        key: e.key().to_string(),
        kind: format!("{:?}", e.entry_type()).to_lowercase(),
        title: e.title().map(|t| t.to_string()).unwrap_or_default(),
        authors: names.iter().map(|n| n.0.clone()).collect(),
        author_string: names
            .iter()
            .map(|n| n.1.clone())
            .collect::<Vec<_>>()
            .join(", "),
        year: date.map(|d| d.year.to_string()),
        date: date.map(|d| {
            let mut s = d.year.to_string();
            if let Some(m) = d.month {
                s.push_str(&format!("-{:02}", m + 1));
                if let Some(day) = d.day {
                    s.push_str(&format!("-{:02}", day + 1));
                }
            }
            s
        }),
        container: parent.and_then(|p| p.title()).map(|t| t.to_string()),
        volume: e
            .volume()
            .or_else(|| parent.and_then(|p| p.volume()))
            .map(|v| v.to_string())
            .and_then(opt),
        issue: e
            .issue()
            .or_else(|| parent.and_then(|p| p.issue()))
            .map(|v| v.to_string())
            .and_then(opt),
        page: e.page_range().map(|v| v.to_string()).and_then(opt),
        publisher: e
            .publisher()
            .or_else(|| parent.and_then(|p| p.publisher()))
            .and_then(|p| p.name())
            .map(|v| v.to_string()),
        place: e.location().map(|v| v.to_string()),
        doi: e.doi().map(str::to_string),
        url: e.url_any().map(|u| u.value.to_string()),
        abstract_: e.abstract_().map(|v| v.to_string()),
        zotero: Some(format!("zotero://select/items/@{}", e.key())),
        generated_key: false,
    }
}

/// A CSL style with the locales it needs.
pub struct CiteStyle {
    pub name: String,
    style: IndependentStyle,
    locales: Vec<Locale>,
    locale: Option<hayagriva::citationberg::LocaleCode>,
}

impl CiteStyle {
    /// A style by name (`apa`, `ieee`, …) or from a `.csl` file.
    pub fn load(root: &Path, spec: &str, locale: &str) -> Result<CiteStyle, String> {
        let spec = spec.trim();
        let spec = if spec.is_empty() { "apa" } else { spec };
        let style = if spec.to_ascii_lowercase().ends_with(".csl") {
            let p = expand(root, spec);
            let xml = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            match Style::from_xml(&xml).map_err(|e| format!("{}: {e}", p.display()))? {
                Style::Independent(s) => s,
                Style::Dependent(d) => {
                    // A dependent style names its parent; use it if Ox has it.
                    let parent = d
                        .parent_link
                        .href
                        .rsplit('/')
                        .next()
                        .unwrap_or("")
                        .to_string();
                    match hayagriva::archive::ArchivedStyle::by_name(&parent).map(|a| a.get()) {
                        Some(Style::Independent(s)) => s,
                        _ => {
                            return Err(format!(
                                "{} depends on the style {parent}, which Ox does not have",
                                p.display()
                            ));
                        }
                    }
                }
            }
        } else {
            match hayagriva::archive::ArchivedStyle::by_name(spec).map(|a| a.get()) {
                Some(Style::Independent(s)) => s,
                _ => return Err(format!("no citation style named {spec}")),
            }
        };
        let locale = locale.trim();
        Ok(CiteStyle {
            name: spec.to_string(),
            style,
            locales: hayagriva::archive::locales(),
            locale: (!locale.is_empty())
                .then(|| hayagriva::citationberg::LocaleCode(locale.to_string())),
        })
    }
}

fn locator_kind(k: &str) -> Locator {
    match k {
        "book" => Locator::Book,
        "chapter" => Locator::Chapter,
        "column" => Locator::Column,
        "figure" => Locator::Figure,
        "folio" => Locator::Folio,
        "issue" => Locator::Issue,
        "line" => Locator::Line,
        "note" => Locator::Note,
        "opus" => Locator::Opus,
        "paragraph" => Locator::Paragraph,
        "part" => Locator::Part,
        "section" => Locator::Section,
        "sub-verbo" => Locator::SubVerbo,
        "verse" => Locator::Verse,
        "volume" => Locator::Volume,
        _ => Locator::Page,
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Rendered output as HTML, with all text escaped and only web links kept.
fn html(children: &ElemChildren) -> String {
    use hayagriva::citationberg::{
        FontStyle, FontVariant, FontWeight, TextDecoration, VerticalAlign,
    };
    fn text(out: &mut String, t: &hayagriva::Formatted) {
        let f = t.formatting;
        let mut close = Vec::new();
        let mut open = |o: &str, c: &'static str| {
            out.push_str(o);
            close.push(c);
        };
        if f.font_style == FontStyle::Italic {
            open("<i>", "</i>");
        }
        if f.font_weight == FontWeight::Bold {
            open("<b>", "</b>");
        }
        if f.font_variant == FontVariant::SmallCaps {
            open("<span style=\"font-variant: small-caps\">", "</span>");
        }
        if f.text_decoration == TextDecoration::Underline {
            open("<u>", "</u>");
        }
        match f.vertical_align {
            VerticalAlign::Sup => open("<sup>", "</sup>"),
            VerticalAlign::Sub => open("<sub>", "</sub>"),
            _ => {}
        }
        out.push_str(&esc(&t.text));
        for c in close.into_iter().rev() {
            out.push_str(c);
        }
    }
    fn walk(out: &mut String, cs: &ElemChildren) {
        for c in &cs.0 {
            match c {
                ElemChild::Text(t) => text(out, t),
                ElemChild::Elem(e) => walk(out, &e.children),
                ElemChild::Markup(m) => out.push_str(&esc(m)),
                ElemChild::Link { text: t, url } => {
                    if url.starts_with("https://") || url.starts_with("http://") {
                        out.push_str(&format!("<a href=\"{}\">", esc(url)));
                        text(out, t);
                        out.push_str("</a>");
                    } else {
                        text(out, t);
                    }
                }
                ElemChild::Transparent { .. } => {}
            }
        }
    }
    let mut out = String::new();
    walk(&mut out, children);
    tidy(out)
}

fn plain(children: &ElemChildren) -> String {
    let mut s = String::new();
    let _ = children.write_buf(&mut s, hayagriva::BufWriteFormat::Plain);
    tidy(s)
}

/// hayagriva 0.10 keeps the comma meant for a month the date does not have: "(2023,)".
fn tidy(s: String) -> String {
    static YEAR_COMMA: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\b(\d{4}[a-z]?),\)").unwrap());
    if s.contains(",)") {
        YEAR_COMMA.replace_all(&s, "$1)").into_owned()
    } else {
        s
    }
}

/// How each group was asked for: as one citation, or (with prefixes, suffixes or suppressed
/// authors, which hayagriva does not place) one citation per item, put together here.
enum Plan<'a> {
    Unknown,
    One,
    Split(&'a [cite::Item]),
}

macro_rules! render_impl {
    ($name:ident, $t:ty) => {
        fn $name(
            entries: &[$t],
            by_key: &HashMap<String, usize>,
            style: &CiteStyle,
            groups: &[Vec<cite::Item>],
        ) -> RenderOut {
            let mut driver = BibliographyDriver::<$t>::new();
            let mut plans = Vec::new();
            for g in groups {
                let idx: Option<Vec<usize>> =
                    g.iter().map(|it| by_key.get(&it.key).copied()).collect();
                let Some(idx) = idx.filter(|i| !i.is_empty()) else {
                    plans.push(Plan::Unknown);
                    continue;
                };
                fn item<'a>(
                    entries: &'a [$t],
                    it: &'a cite::Item,
                    i: usize,
                ) -> CitationItem<'a, $t> {
                    let loc = it.locator.as_ref().map(|(k, v)| {
                        SpecificLocator(locator_kind(k), LocatorPayload::Str(v.as_str()))
                    });
                    let ci = CitationItem::with_locator(&entries[i], loc);
                    if it.suppress_author {
                        ci.kind(CitePurpose::Year)
                    } else {
                        ci
                    }
                }
                let simple = g
                    .iter()
                    .all(|it| it.prefix.is_empty() && it.suffix.is_empty() && !it.suppress_author);
                if simple {
                    let items = g
                        .iter()
                        .zip(&idx)
                        .map(|(it, &i)| item(entries, it, i))
                        .collect();
                    driver.citation(CitationRequest::new(
                        items,
                        &style.style,
                        style.locale.clone(),
                        &style.locales,
                        None,
                    ));
                    plans.push(Plan::One);
                } else {
                    for (it, &i) in g.iter().zip(&idx) {
                        driver.citation(CitationRequest::new(
                            vec![item(entries, it, i)],
                            &style.style,
                            style.locale.clone(),
                            &style.locales,
                            None,
                        ));
                    }
                    plans.push(Plan::Split(g));
                }
            }
            let done = driver.finish(BibliographyRequest::new(
                &style.style,
                style.locale.clone(),
                &style.locales,
            ));
            let layout = &style.style.citation.layout;
            let (pre, suf) = (
                layout.prefix.as_deref().unwrap_or(""),
                layout.suffix.as_deref().unwrap_or(""),
            );
            let delim = layout.delimiter.as_deref().unwrap_or("; ");
            let mut rendered = done.citations.into_iter();
            let mut out = RenderOut::default();
            for plan in plans {
                out.citations.push(match plan {
                    Plan::Unknown => None,
                    Plan::One => rendered.next().map(|c| Rendered {
                        text: plain(&c.citation),
                        html: html(&c.citation),
                    }),
                    Plan::Split(items) => {
                        let mut text = Vec::new();
                        let mut htm = Vec::new();
                        for it in items {
                            let Some(c) = rendered.next() else { break };
                            let (mut t, mut h) = (plain(&c.citation), html(&c.citation));
                            if !it.suppress_author {
                                for s in [&mut t, &mut h] {
                                    if let Some(x) =
                                        s.strip_prefix(pre).and_then(|x| x.strip_suffix(suf))
                                    {
                                        *s = x.to_string();
                                    }
                                }
                            }
                            let space = |s: &str| {
                                if s.starts_with(|c: char| c.is_alphanumeric()) {
                                    " "
                                } else {
                                    ""
                                }
                            };
                            let p = if it.prefix.is_empty() {
                                String::new()
                            } else {
                                format!("{} ", it.prefix)
                            };
                            text.push(format!("{p}{t}{}{}", space(&it.suffix), it.suffix));
                            htm.push(format!(
                                "{}{h}{}{}",
                                esc(&p),
                                space(&it.suffix),
                                esc(&it.suffix)
                            ));
                        }
                        Some(Rendered {
                            text: format!("{pre}{}{suf}", text.join(delim)),
                            html: format!("{}{}{}", esc(pre), htm.join(&esc(delim)), esc(suf)),
                        })
                    }
                });
            }
            if let Some(b) = done.bibliography {
                out.bibliography = b
                    .items
                    .iter()
                    .map(|i| (i.key.clone(), html(&i.content)))
                    .collect();
            }
            out
        }
    };
}

render_impl!(render_csl, CslItem);
render_impl!(render_bib, hayagriva::Entry);

impl Library {
    /// Citations (each a group of items), rendered in a style in the order given, as in a
    /// document, with the bibliography of everything cited.
    pub fn render(&self, style: &CiteStyle, groups: &[Vec<cite::Item>]) -> RenderOut {
        match &self.items {
            Items::Csl(items) => render_csl(items, &self.by_key, style, groups),
            Items::Bib(entries) => render_bib(entries, &self.by_key, style, groups),
        }
    }

    /// One reference's bibliography entry, as HTML.
    pub fn entry_html(&self, style: &CiteStyle, key: &str) -> Option<String> {
        let item = cite::Item {
            key: key.to_string(),
            prefix: String::new(),
            locator: None,
            suffix: String::new(),
            suppress_author: false,
            key_start: 0,
            key_end: 0,
        };
        self.render(style, &[vec![item]])
            .bibliography
            .into_iter()
            .next()
            .map(|(_, h)| h)
    }
}
