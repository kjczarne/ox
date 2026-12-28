//! Note diagnostics (OX-33, OX-32): YAML errors, base frontmatter checks, schema problems and
//! undeclared tag namespaces, each with a line and column. The editor shows them inline, and
//! the MCP `validate` tool reports them.
//!
//! Base checks, for every note: the frontmatter is a mapping, `tags` and `aliases` are a list
//! of strings (or one string), and dates parse. Values with `{{` (template placeholders) are
//! not checked.

use crate::config::Config;
use crate::index::FileKind;
use crate::parse::{self, ParsedNote};
use crate::schema::{self, Schemas, Selection};
use crate::tagreg::{self, TagRegistry};
use chrono::NaiveDate;
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

/// A problem at a place in the note. Lines are 0-based; columns count UTF-16 code units, as
/// editors do.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub end_col: u32,
    pub severity: Severity,
    pub message: String,
    /// "yaml", "frontmatter", "schema" or "tags"; or a guard's ("logbook", guard.rs).
    pub source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The rule's code, for a guard's problems (`LB204`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

#[derive(Serialize, Debug, Default)]
pub struct LintResult {
    pub diagnostics: Vec<Diagnostic>,
    /// The schema the note is checked against.
    pub schema: Option<Selection>,
    /// The frontmatter as parsed (for completion), if it parsed.
    pub frontmatter: Option<Value>,
    /// Lines of the frontmatter, `---` to `---` inclusive, if there is one.
    pub frontmatter_lines: Option<(u32, u32)>,
    /// What the editor protects: a sealed note, locked keys (guard.rs).
    #[serde(flatten)]
    pub protection: crate::guard::Protection,
}

const DATE_KEYS: [&str; 10] = [
    "date",
    "created",
    "updated",
    "modified",
    "due",
    "scheduled",
    "start",
    "completed",
    "published",
    "deadline",
];

static DATE_LIKE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2}").unwrap());
/// Periods that periodic notes use as their date: a year, `2026-11`, `2026-W48`, `2026-Q4`.
static PERIOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\d{4}(-(0[1-9]|1[0-2])|-W(0[1-9]|[1-4]\d|5[0-3])|-Q[1-4])?$").unwrap()
});

fn utf16_col(line: &str, byte: usize) -> u32 {
    line[..byte.min(line.len())].encode_utf16().count() as u32
}

fn parses_as_date(s: &str) -> bool {
    let s = s.trim();
    let date = &s[..s.len().min(10)];
    if NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() {
        return false;
    }
    let rest = &s[date.len()..];
    if rest.is_empty() {
        return true;
    }
    let rest = rest.trim_start_matches(['T', ' ']);
    let time = rest
        .trim_end_matches('Z')
        .split(['+', '-'])
        .next()
        .unwrap_or("");
    ["%H:%M", "%H:%M:%S", "%H:%M:%S%.f"]
        .iter()
        .any(|f| chrono::NaiveTime::parse_from_str(time, f).is_ok())
}

/// The frontmatter's lines, for finding where keys are.
struct Fm<'a> {
    /// (line number, text) of each YAML line.
    lines: Vec<(u32, &'a str)>,
    /// The `---` line.
    open: u32,
}

impl Fm<'_> {
    fn indent(s: &str) -> usize {
        s.len() - s.trim_start().len()
    }

    /// The line and key span of a JSON pointer, as near as the text allows.
    fn locate(&self, pointer: &str) -> (u32, u32, u32) {
        let segs: Vec<String> = pointer
            .trim_start_matches('/')
            .split('/')
            .filter(|s| !s.is_empty())
            .map(|s| s.replace("~1", "/").replace("~0", "~"))
            .collect();
        let mut best = (self.open, 0, 3);
        let mut from = 0usize;
        let mut min_indent = 0usize;
        for seg in segs {
            let found = if let Ok(n) = seg.parse::<usize>() {
                // The n-th list item below the current position.
                let mut count = 0;
                let mut hit = None;
                for (i, (_, l)) in self.lines.iter().enumerate().skip(from) {
                    let ind = Self::indent(l);
                    let t = l.trim_start();
                    if t.is_empty() || t.starts_with('#') {
                        continue;
                    }
                    if ind < min_indent || (i > from && ind == min_indent && !t.starts_with('-')) {
                        break;
                    }
                    if t.starts_with("- ") || t == "-" {
                        if count == n {
                            hit = Some(i);
                            break;
                        }
                        count += 1;
                    }
                }
                hit
            } else {
                self.lines
                    .iter()
                    .enumerate()
                    .skip(from)
                    .find_map(|(i, (_, l))| {
                        let ind = Self::indent(l);
                        let t = l.trim_start().trim_start_matches("- ");
                        let key = t
                            .split(':')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .trim_matches(['"', '\'']);
                        (ind >= min_indent && t.contains(':') && key == seg).then_some(i)
                    })
            };
            let Some(i) = found else { break };
            let (n, l) = self.lines[i];
            let indent = Self::indent(l);
            let item = seg.parse::<usize>().is_ok();
            // A list item's value starts after "- "; a key ends at its colon.
            let start = if item && l[indent..].starts_with("- ") {
                indent + 2
            } else {
                indent
            };
            let end = if item {
                l.trim_end().len()
            } else {
                l.find(':').unwrap_or(l.len())
            };
            best = (n, utf16_col(l, start), utf16_col(l, end));
            from = i + 1;
            min_indent = indent + 1;
        }
        best
    }
}

fn diag(
    line: u32,
    col: u32,
    end_col: u32,
    severity: Severity,
    source: &'static str,
    message: String,
    key: Option<String>,
) -> Diagnostic {
    Diagnostic {
        line,
        col,
        end_line: line,
        end_col: end_col.max(col + 1),
        severity,
        message,
        source,
        key,
        code: None,
    }
}

fn base_checks(fm: &Value, f: &Fm, out: &mut Vec<Diagnostic>) {
    let Some(map) = fm.as_object() else {
        out.push(diag(
            f.open,
            0,
            3,
            Severity::Error,
            "frontmatter",
            "Frontmatter must be a mapping of `key: value` lines".into(),
            None,
        ));
        return;
    };
    for key in ["tags", "tag", "aliases", "alias"] {
        let Some(v) = map.get(key) else { continue };
        let is_tags = key.starts_with("tag");
        let ok = match v {
            Value::Null | Value::String(_) => true,
            Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    let (line, col, end) = f.locate(&format!("/{key}/{i}"));
                    match item {
                        Value::String(s) if is_tags && s.trim().contains(' ') => out.push(diag(
                            line,
                            col,
                            end,
                            Severity::Warning,
                            "frontmatter",
                            format!("Tags cannot contain spaces: `{s}`"),
                            Some(key.into()),
                        )),
                        // Obsidian ignores empty entries (`- ` with nothing after it).
                        Value::String(_) | Value::Null => {}
                        Value::Number(n) if is_tags => out.push(diag(
                            line,
                            col,
                            end,
                            Severity::Warning,
                            "frontmatter",
                            format!(
                                "`{n}` is a number, which is not a tag; quote it or add a letter"
                            ),
                            Some(key.into()),
                        )),
                        other => out.push(diag(
                            line,
                            col,
                            end,
                            Severity::Error,
                            "frontmatter",
                            format!("`{key}` should list strings, not {other}"),
                            Some(key.into()),
                        )),
                    }
                }
                true
            }
            _ => false,
        };
        if !ok {
            let (line, col, end) = f.locate(&format!("/{key}"));
            out.push(diag(
                line,
                col,
                end,
                Severity::Error,
                "frontmatter",
                format!("`{key}` should be a list of strings"),
                Some(key.into()),
            ));
        }
    }
    for (key, v) in map {
        let Value::String(s) = v else { continue };
        if s.contains("{{") {
            continue;
        }
        let dated = DATE_KEYS.contains(&key.to_lowercase().as_str());
        if DATE_LIKE.is_match(s.trim()) {
            if !parses_as_date(s) {
                let (line, col, end) = f.locate(&format!("/{key}"));
                out.push(diag(
                    line,
                    col,
                    end,
                    Severity::Error,
                    "frontmatter",
                    format!("`{key}`: {s} is not a valid date"),
                    Some(key.clone()),
                ));
            }
        } else if dated && !s.trim().is_empty() && !PERIOD.is_match(s.trim()) {
            let (line, col, end) = f.locate(&format!("/{key}"));
            out.push(diag(
                line,
                col,
                end,
                Severity::Warning,
                "frontmatter",
                format!("`{key}` is not a date (YYYY-MM-DD): {s}"),
                Some(key.clone()),
            ));
        }
    }
}

/// YAML text whose first line is line `first`, parsed, with a problem where it does not read.
fn read_yaml(yaml: &str, first: u32, out: &mut Vec<Diagnostic>) -> Option<Value> {
    match serde_yaml_ng::from_str::<serde_yaml_ng::Value>(yaml) {
        Ok(_) => parse::parse_yaml(yaml).ok(),
        Err(e) => {
            let (line, col) = e
                .location()
                .map(|l| (l.line() as u32, l.column() as u32))
                .unwrap_or((1, 1));
            let line = first + line.saturating_sub(1);
            let msg = e.to_string();
            let msg = msg.split(" at line ").next().unwrap_or(&msg);
            out.push(diag(
                line,
                col.saturating_sub(1),
                col + 2,
                Severity::Error,
                "yaml",
                format!("YAML: {msg}"),
                None,
            ));
            None
        }
    }
}

/// The schema for this metadata, and what it says of it.
fn check_schema(
    schemas: &Schemas,
    cfg: &Config,
    path: &str,
    fm: Option<&Value>,
    tags: &[String],
    f: &Fm,
    out: &mut Vec<Diagnostic>,
) -> Option<Selection> {
    match schemas.select(&cfg.schemas, path, fm, tags) {
        Ok(Some((s, sel))) => {
            let empty = Value::Object(Default::default());
            for p in schema::validate(s, fm.unwrap_or(&empty)) {
                let (line, col, end) = f.locate(&p.pointer);
                out.push(diag(
                    line,
                    col,
                    end,
                    Severity::Error,
                    "schema",
                    p.message,
                    p.key,
                ));
            }
            Some(sel)
        }
        Ok(None) => None,
        Err(msg) => {
            let (line, col, end) = f.locate("/kind");
            out.push(diag(
                line,
                col,
                end,
                Severity::Warning,
                "schema",
                msg,
                Some("kind".into()),
            ));
            None
        }
    }
}

fn undeclared(tag: &str) -> String {
    format!(
        "#{tag}: the namespace `{}` is not declared in {}",
        tagreg::namespace(tag),
        tagreg::PATH
    )
}

/// Tags in metadata whose namespace the registry does not declare.
fn tag_checks(v: &Value, f: &Fm, reg: &TagRegistry, out: &mut Vec<Diagnostic>) {
    for key in ["tags", "tag"] {
        let items: Vec<String> = match v.get(key) {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect(),
            Some(Value::String(s)) => s
                .split([',', ' '])
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
            _ => vec![],
        };
        for tag in items {
            let tag = tag.trim().trim_start_matches('#');
            if tag.is_empty() || tag.contains("{{") || reg.declares(tag) {
                continue;
            }
            // Find the tag's text in the metadata, else point at the key.
            let spot = f.lines.iter().find_map(|(n, l)| {
                let at = l.find(tag)?;
                let before = l[..at].chars().next_back();
                (before.is_none_or(|c| !c.is_alphanumeric() && c != '/'))
                    .then(|| (*n, utf16_col(l, at), utf16_col(l, at + tag.len())))
            });
            let (line, col, end) = spot.unwrap_or_else(|| f.locate(&format!("/{key}")));
            out.push(diag(
                line,
                col,
                end,
                Severity::Warning,
                "tags",
                undeclared(tag),
                Some(key.into()),
            ));
        }
    }
}

/// The sections' `meta` blocks (P26), checked as frontmatter is; a schema is chosen by `kind`
/// alone. A block that is not right under a heading is only code, which is worth saying.
fn section_checks(
    note: &ParsedNote,
    text: &str,
    cfg: &Config,
    schemas: &Schemas,
    tags: Option<&TagRegistry>,
    all_lines: &[&str],
    out: &mut Vec<Diagnostic>,
) {
    for s in &note.sections {
        let (Some((open, _)), Some((a, b))) = (s.block, s.yaml) else {
            continue;
        };
        let yaml = &text[a..b];
        let f = Fm {
            lines: yaml
                .split('\n')
                .enumerate()
                .map(|(i, l)| (open + 1 + i as u32, l.strip_suffix('\r').unwrap_or(l)))
                .collect(),
            open,
        };
        let Some(v) = read_yaml(yaml, open + 1, out) else {
            continue;
        };
        base_checks(&v, &f, out);
        if v.get("kind").is_some() {
            check_schema(schemas, cfg, "", Some(&v), &[], &f, out);
        }
        if let Some(reg) = tags {
            tag_checks(&v, &f, reg, out);
        }
    }
    for &line in &note.stray_meta {
        let len = all_lines
            .get(line as usize)
            .map_or(3, |l| l.encode_utf16().count() as u32);
        out.push(diag(
            line,
            0,
            len,
            Severity::Warning,
            "frontmatter",
            "A `meta` block counts only right under a heading, once for each: here it is only code"
                .into(),
            None,
        ));
    }
}

/// Lint a note's text. `schemas` and `tags` come from the vault (see `Vault::lint`).
pub fn lint(
    path: &str,
    text: &str,
    cfg: &Config,
    schemas: &Schemas,
    tags: Option<&TagRegistry>,
) -> LintResult {
    let mut out = LintResult::default();
    let kind = FileKind::from_path(path);
    if !matches!(kind, FileKind::Markdown | FileKind::Html) {
        return out;
    }
    let note: ParsedNote = if kind == FileKind::Html {
        parse::parse_html(text)
    } else {
        parse::parse_markdown(text)
    };
    let all_lines: Vec<&str> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();

    // Where the frontmatter is.
    let mut fm_text: Option<(&str, u32)> = None; // YAML text and its first line
    let mut open = 0u32;
    if kind == FileKind::Markdown {
        if let Some((ys, ye, _, consumed)) = parse::find_frontmatter(text) {
            let first = text[..ys].matches('\n').count() as u32;
            open = first.saturating_sub(1);
            fm_text = Some((&text[ys..ye], first));
            out.frontmatter_lines = Some((open, consumed.saturating_sub(1)));
        }
    } else if let Some(i) = all_lines
        .iter()
        .position(|l| l.contains("application/yaml") && l.contains("frontmatter"))
    {
        open = i as u32;
        let start = all_lines[..=i]
            .iter()
            .map(|l| l.len() + 1)
            .sum::<usize>()
            .min(text.len());
        if let Some(end) = text[start..].find("</script>") {
            fm_text = Some((&text[start..start + end], i as u32 + 1));
        }
    }
    let fm_lines: Vec<(u32, &str)> = match fm_text {
        Some((t, first)) => t
            .split('\n')
            .enumerate()
            .map(|(i, l)| (first + i as u32, l.strip_suffix('\r').unwrap_or(l)))
            .collect(),
        None => vec![],
    };
    let f = Fm {
        lines: fm_lines,
        open,
    };

    // YAML
    let fm = fm_text.and_then(|(yaml, first)| read_yaml(yaml, first, &mut out.diagnostics));
    if let Some(v) = &fm {
        base_checks(v, &f, &mut out.diagnostics);
    }

    // Schema
    let yaml_ok = fm_text.is_none() || fm.is_some();
    if yaml_ok {
        out.schema = check_schema(
            schemas,
            cfg,
            path,
            fm.as_ref(),
            &note.tags,
            &f,
            &mut out.diagnostics,
        );
    }
    section_checks(
        &note,
        text,
        cfg,
        schemas,
        tags,
        &all_lines,
        &mut out.diagnostics,
    );

    // Tags
    if let Some(reg) = tags {
        for (line, byte, tag) in &note.tag_spans {
            if reg.declares(tag) {
                continue;
            }
            let l = all_lines.get(*line as usize).copied().unwrap_or("");
            let col = utf16_col(l, *byte as usize);
            let end = utf16_col(l, *byte as usize + 1 + tag.len());
            out.diagnostics.push(diag(
                *line,
                col,
                end,
                Severity::Warning,
                "tags",
                undeclared(tag),
                None,
            ));
        }
        if let Some(v) = &fm {
            tag_checks(v, &f, reg, &mut out.diagnostics);
        }
    }
    out.diagnostics.sort_by_key(|d| (d.line, d.col));
    out.frontmatter = fm;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{SchemaRule, SchemasConfig};

    fn setup() -> (tempfile::TempDir, Config, Schemas) {
        let dir = tempfile::tempdir().unwrap();
        let s = dir.path().join(".ox/schemas");
        std::fs::create_dir_all(&s).unwrap();
        std::fs::write(s.join("project.yaml"), "type: object\nrequired: [status, owner]\nproperties:\n  status: {enum: [planned, active, done]}\n  owner: {type: string}\n  links: {type: array, items: {type: string}}\n").unwrap();
        let cfg = Config {
            schemas: SchemasConfig {
                dirs: vec![".ox/schemas".into()],
                rules: vec![SchemaRule {
                    folder: Some("Projects".into()),
                    tag: None,
                    schema: "project".into(),
                }],
            },
            ..Default::default()
        };
        let schemas = Schemas::load(dir.path(), &cfg.schemas);
        (dir, cfg, schemas)
    }

    fn at(r: &LintResult) -> Vec<(u32, u32, &str)> {
        r.diagnostics
            .iter()
            .map(|d| (d.line, d.col, d.message.as_str()))
            .collect()
    }

    #[test]
    fn base_checks_for_open_ended_notes() {
        let (_d, cfg, s) = setup();
        let text = "---\ntags:\n  - daily\n  - 2024\n  - two words\naliases: 3\ndate: 2026-13-45\ncreated: tomorrow\nstarted: 2026-11-27T10:30\nnote: \"{{date}}\"\n---\n# Body\n";
        // Periods and empty list entries are fine.
        let ok = lint(
            "w.md",
            "---\ndate: 2026-W48\nupdated: 2026-11\nscheduled: 2026-Q4\ntags:\n  -\n  - a\n---\n",
            &cfg,
            &s,
            None,
        );
        assert!(ok.diagnostics.is_empty(), "{:?}", ok.diagnostics);
        let bad = lint("w.md", "---\ndate: 2026-W60\n---\n", &cfg, &s, None);
        assert_eq!(bad.diagnostics.len(), 1, "{:?}", bad.diagnostics);
        let r = lint("Daily/x.md", text, &cfg, &s, None);
        let d = at(&r);
        assert!(
            d.contains(&(
                3,
                4,
                "`2024` is a number, which is not a tag; quote it or add a letter"
            )),
            "{d:?}"
        );
        assert!(
            d.contains(&(4, 4, "Tags cannot contain spaces: `two words`")),
            "{d:?}"
        );
        assert!(
            d.contains(&(5, 0, "`aliases` should be a list of strings")),
            "{d:?}"
        );
        assert!(
            d.contains(&(6, 0, "`date`: 2026-13-45 is not a valid date")),
            "{d:?}"
        );
        assert!(
            d.contains(&(7, 0, "`created` is not a date (YYYY-MM-DD): tomorrow")),
            "{d:?}"
        );
        assert_eq!(d.len(), 5, "{d:?}");
        assert!(r.schema.is_none());
        assert_eq!(r.frontmatter_lines, Some((0, 10)));
    }

    #[test]
    fn sections_are_checked_as_frontmatter_is() {
        let (_d, cfg, s) = setup();
        let text = "# A\n\n```meta\nkind: project\nstatus: paused\ndate: 2026-13-45\n```\n\n## B\n```meta\na: [1\n```\ntext\n```meta\nb: 1\n```\n";
        let r = lint("x.md", text, &cfg, &s, None);
        let d = at(&r);
        assert!(
            d.iter()
                .any(|(l, _, m)| *l == 2 && *m == "Missing required key `owner`"),
            "{d:?}"
        );
        assert!(
            d.iter()
                .any(|(l, _, m)| *l == 4 && m.starts_with("`status`")),
            "{d:?}"
        );
        assert!(
            d.contains(&(5, 0, "`date`: 2026-13-45 is not a valid date")),
            "{d:?}"
        );
        assert!(
            d.iter()
                .any(|(l, _, m)| (10..=11).contains(l) && m.starts_with("YAML")),
            "{d:?}"
        );
        assert!(
            d.iter()
                .any(|(l, _, m)| *l == 13 && m.contains("only code")),
            "{d:?}"
        );
        assert_eq!(d.len(), 5, "{d:?}");
        assert!(r.schema.is_none(), "the note itself has no schema");
    }

    #[test]
    fn yaml_errors_have_a_line() {
        let (_d, cfg, s) = setup();
        let r = lint("a.md", "---\ntitle: ok\ntags: [a\n---\n", &cfg, &s, None);
        assert_eq!(r.diagnostics.len(), 1, "{:?}", r.diagnostics);
        assert_eq!(r.diagnostics[0].source, "yaml");
        assert!(
            (2..=3).contains(&r.diagnostics[0].line),
            "{:?}",
            r.diagnostics
        );
    }

    #[test]
    fn schema_problems_point_at_their_keys() {
        let (_d, cfg, s) = setup();
        let text = "---\nstatus: paused\nlinks:\n  - a\n  - 3\n---\n";
        let r = lint("Projects/Grant.md", text, &cfg, &s, None);
        assert_eq!(r.schema.as_ref().unwrap().reason, "folder Projects");
        let d = at(&r);
        assert!(
            d.iter()
                .any(|(l, _, m)| *l == 0 && *m == "Missing required key `owner`"),
            "{d:?}"
        );
        assert!(
            d.iter()
                .any(|(l, c, m)| *l == 1 && *c == 0 && m.starts_with("`status`")),
            "{d:?}"
        );
        assert!(
            d.iter()
                .any(|(l, c, m)| *l == 4 && *c == 4 && m.starts_with("`links/1`")),
            "{d:?}"
        );
        // No frontmatter at all: missing keys still reported, at the top.
        let r = lint("Projects/Empty.md", "# Empty\n", &cfg, &s, None);
        assert_eq!(r.diagnostics.len(), 2, "{:?}", r.diagnostics);
        assert!(r.diagnostics.iter().all(|d| d.line == 0));
        // An unknown kind is a warning on the kind line.
        let r = lint(
            "x.md",
            "---\ntitle: t\nkind: widget@2\n---\n",
            &cfg,
            &s,
            None,
        );
        assert_eq!(
            at(&r),
            vec![(
                2,
                0,
                "No schema for kind `widget@2` (looked in .ox/schemas)"
            )]
        );
    }

    #[test]
    fn undeclared_tag_namespaces_warn() {
        let (_d, cfg, s) = setup();
        let reg = TagRegistry::parse("todo: Tasks\nlab: Research group\n");
        let text = "---\ntags: [daily, todo/x]\n---\nSee #todo/later and #nonsense/x, `#code` too.\n```\n#not-in-code\n```\n";
        let r = lint("a.md", text, &cfg, &s, Some(&reg));
        let d = at(&r);
        assert_eq!(d.len(), 2, "{d:?}");
        assert_eq!(d[0].0, 1);
        assert!(d[0].2.starts_with("#daily: the namespace `daily`"), "{d:?}");
        assert_eq!((d[1].0, d[1].1), (3, 20));
        assert!(d[1].2.starts_with("#nonsense/x"), "{d:?}");
        assert_eq!(r.diagnostics[1].end_col, 31);
        // Columns count UTF-16 units.
        let r = lint("a.md", "é #nonsense\n", &cfg, &s, Some(&reg));
        assert_eq!(r.diagnostics[0].col, 2);
    }

    #[test]
    fn html_frontmatter_is_checked() {
        let (_d, cfg, s) = setup();
        let text = "<html><head>\n<script type=\"application/yaml\" id=\"frontmatter\">\ndate: 2026-02-30\n</script></head></html>";
        let r = lint("r.html", text, &cfg, &s, None);
        assert_eq!(
            at(&r),
            vec![(2, 0, "`date`: 2026-02-30 is not a valid date")]
        );
    }
}
