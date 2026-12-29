//! Templates with logic: [MiniJinja](https://github.com/mitsuhiko/minijinja) (Jinja2 syntax)
//! for templates that opt in with `ox-template: jinja` in their frontmatter. The key is
//! removed from the output; templates without it keep the placeholders of `template.rs`.
//!
//! A Jinja template reaches only what is passed in here: the new note's names and dates, the
//! answers to its questions, and the vault through [`Lookup`] (notes, tasks and queries, read
//! as the editor's blocks read them). It loads other templates (`include`, `import`,
//! `extends`) only from the templates folder and `.ox/templates/`.
//!
//! Questions (`prompt()`, `choose()`, and the clipboard) need the editor, so an interactive
//! render that meets an unanswered one returns the questions instead of text; the editor asks
//! them and renders again with the answers, until no new question comes up. Rendering on its
//! own (a new daily note), a question takes its default.
//!
//! Obsidian placeholders that are not valid Jinja (`{{date:YYYY}}`, `{{date+1d}}`,
//! `{{prompt:Who?|me}}`, `{{cursor}}`) are translated first, so a template can be upgraded by
//! adding the key and nothing else.

use crate::dates;
use crate::index::{link_name, parent};
use crate::template::{Ctx, Inputs, Output, Question};
use chrono::{NaiveDate, NaiveDateTime};
use minijinja::syntax::SyntaxConfig;
use minijinja::value::{Enumerator, Kwargs, Object, ObjectRepr, Value};
use minijinja::{AutoEscape, Environment, Error, ErrorKind, UndefinedBehavior};
use parking_lot::Mutex;
use regex::{Captures, Regex};
use serde_json::Value as J;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, LazyLock, OnceLock};

/// What a template can read of the vault.
pub trait Lookup: Send + Sync {
    /// Another template, by name (for `include` and the like): its path and text.
    fn template(&self, name: &str) -> Option<(String, String)>;
    /// The note a link target names, as a link in `from` would resolve it.
    fn resolve(&self, target: &str, from: &str) -> Option<String>;
    /// A note's title, frontmatter, headings, tags and aliases; None if there is no such note.
    fn meta(&self, path: &str) -> Option<J>;
    fn text(&self, path: &str) -> Option<String>;
    /// Notes in a folder (and below it) and/or with a tag (or a tag below it), by path.
    fn files(&self, folder: Option<&str>, tag: Option<&str>) -> Vec<String>;
    /// A Tasks query, run from `from`: the `tasks.query` result.
    fn tasks(&self, query: &str, from: &str) -> Result<J, String>;
    /// The events of a day (P25), in order: `title`, `start`, `end`, `all_day`, `notes` (it
    /// wants some), `tags`, `path`, `line`, `date` and `end_date` (its first and last day).
    fn events(&self, day: NaiveDate) -> Vec<J>;
    /// The hours of a work log that names none.
    fn working_day(&self) -> crate::template::WorkingDay {
        Default::default()
    }
    /// A query in the query language, run from `from`: the `query.run` result.
    fn query(&self, query: &str, from: &str) -> Result<J, String>;
    /// A wikilink to a note.
    fn link(&self, path: &str) -> String {
        format!("[[{}]]", link_name(path))
    }
}

/// Instructions a template may run (a guard against loops over too much).
const FUEL: u64 = 5_000_000;
/// Where `cursor()` was, removed from the text.
const CURSOR: &str = "\u{E000}ox-cursor\u{E000}";

static OPT_IN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)^ox-template\s*:\s*["']?jinja["']?\s*(?:#.*)?$"#).unwrap());

struct KeyLine {
    start: usize,
    end: usize,
    /// The end of the frontmatter's closing line (without its newline).
    close_end: usize,
    /// The key is all the frontmatter holds.
    only: bool,
}

fn key_line(text: &str) -> Option<KeyLine> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let mut pos = first.len();
    let mut key = None;
    let mut others = false;
    for l in lines {
        let body = l.trim_end_matches(['\n', '\r']);
        let t = body.trim_end();
        if t == "---" || t == "..." {
            let (start, end) = key?;
            return Some(KeyLine {
                start,
                end,
                close_end: pos + body.len(),
                only: !others,
            });
        }
        if key.is_none() && OPT_IN.is_match(t) {
            key = Some((pos, pos + body.len()));
        } else if !t.is_empty() {
            others = true;
        }
        pos += l.len();
    }
    None
}

/// Whether a template opts in to Jinja.
pub fn opts_in(text: &str) -> bool {
    key_line(text).is_some()
}

/// A template's text made ready for MiniJinja: the opt-in key turned into a comment (so line
/// numbers in errors stay right; a frontmatter holding only the key goes altogether) and the
/// Obsidian placeholders translated.
pub fn prepare(text: &str) -> String {
    let Some(k) = key_line(text) else {
        return translate(text);
    };
    let (a, b) = if k.only {
        (0, k.close_end)
    } else {
        (k.start, k.end)
    };
    translate(&format!(
        "{}{{#{}#}}{}",
        &text[..a],
        &text[a..b],
        &text[b..]
    ))
}

static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\{\{\s*(date|time|title|yesterday|tomorrow|folder|path|filename)\s*(?:([+-])\s*(\d+)\s*([dwmy]))?\s*(?::([^}\n]*))?\}\}",
    )
    .unwrap()
});

static INTERACTIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\{\{\s*(cursor|selection|clipboard|prompt)\s*(?::([^}|\n]*)(?:\|([^}\n]*))?)?\}\}",
    )
    .unwrap()
});

static RAW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\{%-?\s*raw\s*-?%\}.*?\{%-?\s*endraw\s*-?%\}").unwrap());

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Obsidian placeholders as Jinja: `{{date+1d:YYYY}}` → `{{ date("YYYY", "+1d") }}`. Text in
/// `{% raw %}` blocks is left alone.
pub fn translate(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut last = 0;
    for m in RAW.find_iter(src) {
        out.push_str(&translate_part(&src[last..m.start()]));
        out.push_str(m.as_str());
        last = m.end();
    }
    out.push_str(&translate_part(&src[last..]));
    out
}

fn translate_part(s: &str) -> String {
    let s = &crate::template::WORKLOG.replace_all(s, |c: &Captures| {
        let spec = c.get(1).map_or("", |m| m.as_str().trim());
        format!("{{{{ worklog({}) }}}}", quote(spec))
    });
    let s = crate::template::MEETINGS.replace_all(s, |c: &Captures| {
        format!(
            "{{{{ meetings({}) }}}}",
            c.get(1).map_or("2", |m| m.as_str())
        )
    });
    let s = PLACEHOLDER.replace_all(&s, |c: &Captures| {
        let name = c[1].to_ascii_lowercase();
        let mut offset = match name.as_str() {
            "yesterday" => "-1d".to_string(),
            "tomorrow" => "+1d".to_string(),
            _ => String::new(),
        };
        if let (Some(sign), Some(n), Some(unit)) = (c.get(2), c.get(3), c.get(4)) {
            offset.push_str(&format!(
                "{}{}{}",
                sign.as_str(),
                n.as_str(),
                unit.as_str().to_ascii_lowercase()
            ));
        }
        let fmt = c
            .get(5)
            .map(|m| m.as_str().trim())
            .filter(|s| !s.is_empty());
        let func = match name.as_str() {
            "date" | "yesterday" | "tomorrow" => "date",
            "time" => "time",
            other => return format!("{{{{ {other} }}}}"),
        };
        let args = match (fmt, offset.is_empty()) {
            (None, true) => String::new(),
            (Some(f), true) => quote(f),
            (None, false) => format!("offset={}", quote(&offset)),
            (Some(f), false) => format!("{}, {}", quote(f), quote(&offset)),
        };
        format!("{{{{ {func}({args}) }}}}")
    });
    INTERACTIVE
        .replace_all(&s, |c: &Captures| {
            match c[1].to_ascii_lowercase().as_str() {
                "cursor" => "{{ cursor() }}".to_string(),
                "prompt" => {
                    let q = c.get(2).map(|m| m.as_str().trim()).unwrap_or("");
                    match c.get(3) {
                        Some(d) => format!(
                            "{{{{ prompt({}, {}) }}}}",
                            quote(q),
                            quote(d.as_str().trim())
                        ),
                        None => format!("{{{{ prompt({}) }}}}", quote(q)),
                    }
                }
                other => format!("{{{{ {other} }}}}"),
            }
        })
        .into_owned()
}

// ---------------------------------------------------------------------------------------------
// Values

/// A JSON value from the core as a template value: links become wikilinks, and dates and
/// durations their text.
fn from_json(j: &J) -> Value {
    match j {
        J::Null => Value::from(()),
        J::Bool(b) => Value::from(*b),
        J::Number(n) => match n.as_i64() {
            Some(i) => Value::from(i),
            None => Value::from(n.as_f64().unwrap_or(0.0)),
        },
        J::String(s) => Value::from(s.as_str()),
        J::Array(a) => a.iter().map(from_json).collect(),
        J::Object(o) => {
            if let Some(p) = o.get("$link").and_then(J::as_str) {
                let name = link_name(p);
                return Value::from(match o.get("display").and_then(J::as_str) {
                    Some(d) if d != name => format!("[[{name}|{d}]]"),
                    _ => format!("[[{name}]]"),
                });
            }
            for k in ["$date", "$dur"] {
                if let Some(s) = o.get(k).and_then(J::as_str) {
                    return Value::from(s);
                }
            }
            Value::from_pairs(o.iter().map(|(k, v)| (k.as_str(), from_json(v))))
        }
    }
}

/// A note, read from the vault when a template looks at it.
struct Note {
    path: String,
    lookup: Arc<dyn Lookup>,
    meta: OnceLock<Option<J>>,
}

impl fmt::Debug for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Note({})", self.path)
    }
}

const NOTE_KEYS: &[&str] = &[
    "path",
    "name",
    "link",
    "folder",
    "title",
    "frontmatter",
    "headings",
    "tags",
    "aliases",
    "text",
    "exists",
];

impl Note {
    fn value(path: String, lookup: &Arc<dyn Lookup>) -> Value {
        Value::from_object(Note {
            path,
            lookup: lookup.clone(),
            meta: OnceLock::new(),
        })
    }

    fn meta(&self) -> Option<&J> {
        self.meta
            .get_or_init(|| self.lookup.meta(&self.path))
            .as_ref()
    }

    fn field(&self, key: &str) -> Option<&J> {
        self.meta()?.get(key).filter(|v| !v.is_null())
    }
}

impl Object for Note {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Map
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        let key = key.as_str()?;
        Some(match key {
            "path" => Value::from(self.path.as_str()),
            "name" => Value::from(link_name(&self.path)),
            "link" => Value::from(self.lookup.link(&self.path)),
            "folder" => Value::from(parent(&self.path)),
            "title" => self
                .field("title")
                .map(from_json)
                .unwrap_or_else(|| Value::from(link_name(&self.path))),
            "frontmatter" => self
                .field("frontmatter")
                .map(from_json)
                .unwrap_or_else(|| Value::from_pairs(Vec::<(&str, Value)>::new())),
            "headings" | "tags" | "aliases" => self
                .field(key)
                .map(from_json)
                .unwrap_or_else(|| Value::from(Vec::<Value>::new())),
            "text" => Value::from(self.lookup.text(&self.path).unwrap_or_default()),
            "exists" => Value::from(self.meta().is_some()),
            // Anything else is a frontmatter field: `note("Alpha").status`.
            other => from_json(self.field("frontmatter")?.get(other)?),
        })
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::Str(NOTE_KEYS)
    }

    fn is_true(self: &Arc<Self>) -> bool {
        self.meta().is_some()
    }

    fn render(self: &Arc<Self>, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.lookup.link(&self.path))
    }
}

/// The clipboard, read only when a template uses it: using it asks the editor for it.
struct Clipboard(Arc<Mutex<Asked>>);

impl fmt::Debug for Clipboard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("clipboard")
    }
}

impl Object for Clipboard {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn is_true(self: &Arc<Self>) -> bool {
        self.0.lock().want_clipboard();
        false
    }

    fn render(self: &Arc<Self>, _f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.lock().want_clipboard();
        Ok(())
    }
}

#[derive(Default)]
struct Asked {
    questions: Vec<Question>,
    cursor: bool,
}

impl Asked {
    /// The answer to a question: the one given, else (asking it) its default. A question asked
    /// again is the same question, with the first one's default.
    fn answer(&mut self, answers: &HashMap<String, String>, q: Question) -> String {
        if let Some(a) = answers.get(&q.key) {
            return a.clone();
        }
        if let Some(seen) = self.questions.iter().find(|x| x.key == q.key) {
            return seen.default.clone();
        }
        let d = q.default.clone();
        self.questions.push(q);
        d
    }

    fn ask(&mut self, q: Question) {
        if !self.questions.iter().any(|x| x.key == q.key) {
            self.questions.push(q);
        }
    }

    fn want_clipboard(&mut self) {
        self.ask(Question {
            key: "clipboard".into(),
            kind: "clipboard",
            question: String::new(),
            default: String::new(),
            options: vec![],
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Dates

fn bad(msg: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidOperation, msg.into())
}

/// Apply offsets such as `+1d`, `-2w` or `+1m-1d` to a date.
fn shift(date: NaiveDate, offset: Option<&str>) -> Result<NaiveDate, Error> {
    let Some(off) = offset else {
        return Ok(date);
    };
    let s: String = off.chars().filter(|c| !c.is_whitespace()).collect();
    let mut d = date;
    let mut rest = s.as_str();
    while !rest.is_empty() {
        let (neg, r) = match rest.as_bytes()[0] {
            b'+' => (false, &rest[1..]),
            b'-' => (true, &rest[1..]),
            _ => (false, rest),
        };
        let digits = r.chars().take_while(char::is_ascii_digit).count();
        let unit = r[digits..].chars().next().map(|c| c.to_ascii_lowercase());
        let (Ok(n), Some(unit @ ('d' | 'w' | 'm' | 'y'))) = (r[..digits].parse::<i64>(), unit)
        else {
            return Err(bad(format!(
                "bad date offset {off:?}: use days, weeks, months or years, like \"+1d\" or \"-2w\""
            )));
        };
        d = dates::add_offset(d, if neg { -n } else { n }, unit)
            .ok_or_else(|| bad(format!("date offset {off:?} is out of range")))?;
        rest = &r[digits + 1..];
    }
    Ok(d)
}

/// A date (or date and time) written as text: `2026-11-26`, `2026-11-26T09:30`, `2026-11-26 09:30`.
fn parse_when(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim();
    let d = NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok()?;
    let rest = s[10..].trim_start_matches(['T', ' ']);
    if rest.is_empty() {
        return d.and_hms_opt(0, 0, 0);
    }
    let t = chrono::NaiveTime::parse_from_str(rest.get(..5)?, "%H:%M").ok()?;
    Some(d.and_time(t))
}

/// An argument given by position or by name.
fn arg(pos: Option<String>, kw: &Kwargs, name: &str) -> Result<Option<String>, Error> {
    match pos {
        Some(v) => Ok(Some(v)),
        None => kw.get::<Option<String>>(name),
    }
}

// ---------------------------------------------------------------------------------------------
// Rendering

fn describe(e: &Error, main: &str) -> String {
    let name = e.name().unwrap_or(main);
    let what = match (e.kind(), e.detail()) {
        (ErrorKind::OutOfFuel, _) => "the template ran too long (a loop over too much?)".into(),
        // These say what they are: "filter uper is unknown", "template "Header" does not exist".
        (
            ErrorKind::InvalidOperation
            | ErrorKind::UnknownFilter
            | ErrorKind::UnknownTest
            | ErrorKind::UnknownFunction
            | ErrorKind::UnknownMethod
            | ErrorKind::TemplateNotFound,
            Some(d),
        ) => d.to_string(),
        (k, Some(d)) => format!("{k}: {d}"),
        (k, None) => k.to_string(),
    };
    match e.line() {
        Some(l) => format!("{name}, line {l}: {what}"),
        None => format!("{name}: {what}"),
    }
}

/// Render a Jinja template. `name` is its vault path (for errors), `text` its text as it is
/// on disk.
pub fn render(
    name: &str,
    text: &str,
    ctx: &Ctx,
    inputs: &Inputs,
    lookup: Arc<dyn Lookup>,
) -> Result<Output, String> {
    let asked = Arc::new(Mutex::new(Asked::default()));
    let interactive = ctx.interactive;
    let date = ctx.date;
    let now = ctx.now;
    let date_format = ctx.date_format.to_string();
    let time_format = ctx.time_format.to_string();
    let here = ctx.path.to_string();

    let mut env = Environment::new();
    env.set_undefined_behavior(UndefinedBehavior::Chainable);
    // A line holding only a block tag leaves no blank line, and the file's last newline stays.
    env.set_syntax(
        SyntaxConfig::builder()
            .trim_blocks(true)
            .lstrip_blocks(true)
            .keep_trailing_newline(true)
            .build()
            .expect("the default delimiters are valid"),
    );
    env.set_auto_escape_callback(|_| AutoEscape::None);
    // A missing value prints as nothing, not "None", in a note.
    env.set_formatter(|out, state, value| {
        if value.is_none() {
            return Ok(());
        }
        minijinja::escape_formatter(out, state, value)
    });
    env.set_fuel(Some(FUEL));
    {
        let lookup = lookup.clone();
        env.set_loader(move |name| Ok(lookup.template(name).map(|(_, t)| prepare(&t))));
    }

    {
        let f = date_format.clone();
        env.add_function(
            "date",
            move |format: Option<String>, offset: Option<String>, kw: Kwargs| {
                let format = arg(format, &kw, "format")?;
                let offset = arg(offset, &kw, "offset")?;
                kw.assert_all_used()?;
                let d = shift(date, offset.as_deref())?;
                Ok::<_, Error>(dates::format(
                    d.and_time(now.time()),
                    format.as_deref().unwrap_or(&f),
                ))
            },
        );
        let f = time_format.clone();
        env.add_function(
            "time",
            move |format: Option<String>, offset: Option<String>, kw: Kwargs| {
                let format = arg(format, &kw, "format")?;
                let offset = arg(offset, &kw, "offset")?;
                kw.assert_all_used()?;
                let d = shift(date, offset.as_deref())?;
                Ok::<_, Error>(dates::format(
                    d.and_time(now.time()),
                    format.as_deref().unwrap_or(&f),
                ))
            },
        );
        let f = date_format.clone();
        env.add_filter(
            "date",
            move |value: Value, format: Option<String>, offset: Option<String>, kw: Kwargs| {
                let format = arg(format, &kw, "format")?;
                let offset = arg(offset, &kw, "offset")?;
                kw.assert_all_used()?;
                if value.is_undefined() || value.is_none() {
                    return Ok(String::new());
                }
                let s = value.to_string();
                let when =
                    parse_when(&s).ok_or_else(|| bad(format!("date: {s:?} is not a date")))?;
                let d = shift(when.date(), offset.as_deref())?;
                Ok::<_, Error>(dates::format(
                    d.and_time(when.time()),
                    format.as_deref().unwrap_or(&f),
                ))
            },
        );
    }

    {
        let asked = asked.clone();
        let answers = inputs.answers.clone();
        env.add_function(
            "prompt",
            move |question: Option<String>, default: Option<String>, kw: Kwargs| {
                let question = arg(question, &kw, "question")?.unwrap_or_default();
                let default = arg(default, &kw, "default")?.unwrap_or_default();
                kw.assert_all_used()?;
                Ok::<_, Error>(asked.lock().answer(
                    &answers,
                    Question {
                        key: question.trim().to_string(),
                        kind: "prompt",
                        question,
                        default,
                        options: vec![],
                    },
                ))
            },
        );
    }
    {
        let asked = asked.clone();
        let answers = inputs.answers.clone();
        env.add_function(
            "choose",
            move |options: Vec<Value>,
                  default: Option<String>,
                  question: Option<String>,
                  kw: Kwargs| {
                let default = arg(default, &kw, "default")?;
                let question = arg(question, &kw, "question")?.unwrap_or_default();
                kw.assert_all_used()?;
                let options: Vec<String> = options
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| v.to_string())
                    })
                    .collect();
                let default = default
                    .or_else(|| options.first().cloned())
                    .unwrap_or_default();
                if options.is_empty() {
                    return Ok::<_, Error>(default);
                }
                let key = if question.trim().is_empty() {
                    format!("choose:{}", options.join("|"))
                } else {
                    question.trim().to_string()
                };
                Ok(asked.lock().answer(
                    &answers,
                    Question {
                        key,
                        kind: "choose",
                        question,
                        default,
                        options,
                    },
                ))
            },
        );
    }
    {
        let asked = asked.clone();
        env.add_function("cursor", move || {
            let mut a = asked.lock();
            if !interactive || a.cursor {
                return String::new();
            }
            a.cursor = true;
            CURSOR.to_string()
        });
    }

    {
        let lookup = lookup.clone();
        let here = here.clone();
        env.add_function("note", move |target: Value| {
            let raw = target.to_string();
            let t = raw.trim().trim_start_matches("[[").trim_end_matches("]]");
            let t = t.split(['|', '#']).next().unwrap_or("");
            lookup
                .resolve(t, &here)
                .map(|p| Note::value(p, &lookup))
                .unwrap_or(Value::UNDEFINED)
        });
    }
    {
        let lookup = lookup.clone();
        env.add_function(
            "files",
            move |folder: Option<String>, tag: Option<String>, kw: Kwargs| {
                let folder = arg(folder, &kw, "folder")?;
                let tag = arg(tag, &kw, "tag")?;
                kw.assert_all_used()?;
                let folder = folder.as_deref().map(|f| f.trim_matches('/'));
                let tag = tag.as_deref().map(|t| t.trim_start_matches('#'));
                Ok::<_, Error>(
                    lookup
                        .files(folder, tag)
                        .into_iter()
                        .map(|p| Note::value(p, &lookup))
                        .collect::<Vec<_>>(),
                )
            },
        );
    }
    {
        let lookup = lookup.clone();
        let here = here.clone();
        env.add_function("tasks", move |query: String| {
            let out = lookup
                .tasks(&query, &here)
                .map_err(|e| bad(format!("tasks(): {e}")))?;
            check_errors("tasks()", &out)?;
            let mut list = Vec::new();
            for g in out["groups"].as_array().into_iter().flatten() {
                for t in g["tasks"].as_array().into_iter().flatten() {
                    list.push(with_note(t, &lookup));
                }
            }
            Ok::<_, Error>(list)
        });
    }
    {
        let lookup = lookup.clone();
        let day = ctx.date;
        env.add_function(
            "events",
            move |date: Option<String>, offset: Option<String>, kw: Kwargs| {
                let date = arg(date, &kw, "date")?;
                let offset = arg(offset, &kw, "offset")?;
                kw.assert_all_used()?;
                let day = match date {
                    Some(d) => parse_when(&d)
                        .ok_or_else(|| bad(format!("events(): not a date: {d:?}")))?
                        .date(),
                    None => day,
                };
                let day = shift(day, offset.as_deref())?;
                Ok::<_, Error>(
                    lookup
                        .events(day)
                        .iter()
                        .map(|e| with_note(e, &lookup))
                        .collect::<Vec<_>>(),
                )
            },
        );
    }
    {
        let lookup = lookup.clone();
        let day = ctx.date;
        env.add_function("meetings", move |level: Option<usize>| {
            crate::template::meetings(&lookup.events(day), level.unwrap_or(2))
        });
    }
    {
        let lookup = lookup.clone();
        let day = ctx.date;
        env.add_function("worklog", move |spec: Option<String>, kw: Kwargs| {
            let gaps: Option<bool> = kw.get("gaps")?;
            kw.assert_all_used()?;
            let spec = spec.unwrap_or_default();
            let mut w =
                crate::template::Worklog::parse(&spec, lookup.working_day()).map_err(bad)?;
            w.gaps = gaps.unwrap_or(w.gaps);
            Ok::<_, Error>(w.write(&lookup.events(day), day))
        });
    }
    {
        let lookup = lookup.clone();
        let here = here.clone();
        env.add_function("query", move |query: String| {
            let out = lookup
                .query(&query, &here)
                .map_err(|e| bad(format!("query(): {e}")))?;
            check_errors("query()", &out)?;
            let columns: Vec<String> = out["columns"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_str().map(str::to_string))
                .collect();
            let mut rows = Vec::new();
            for g in out["groups"].as_array().into_iter().flatten() {
                for r in g["rows"].as_array().into_iter().flatten() {
                    let path = r["path"].as_str().unwrap_or("").to_string();
                    let cells: Vec<Value> = r["cells"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(from_json)
                        .collect();
                    let mut pairs: Vec<(String, Value)> = vec![
                        ("path".into(), Value::from(path.as_str())),
                        ("file".into(), Note::value(path.clone(), &lookup)),
                        ("link".into(), Value::from(lookup.link(&path))),
                        ("line".into(), from_json(&r["line"])),
                        ("group".into(), from_json(&g["key"])),
                    ];
                    if !r["task"].is_null() {
                        pairs.push(("task".into(), with_note(&r["task"], &lookup)));
                    }
                    for (c, v) in columns.iter().zip(&cells) {
                        pairs.push((c.clone(), v.clone()));
                    }
                    pairs.push(("cells".into(), Value::from(cells)));
                    rows.push(Value::from_pairs(pairs));
                }
            }
            Ok::<_, Error>(rows)
        });
    }

    let folder = parent(&here).to_string();
    let file = here.rsplit('/').next().unwrap_or("");
    let filename = crate::index::strip_markdown_ext(file).to_string();
    let selection = inputs.selection.clone().unwrap_or_default();
    let clipboard = match (&inputs.clipboard, interactive) {
        (Some(c), _) => Value::from(c.as_str()),
        (None, true) => Value::from_object(Clipboard(asked.clone())),
        (None, false) => Value::from(""),
    };
    let mut vars: Vec<(String, Value)> = inputs
        .extra
        .iter()
        .map(|(k, v)| (k.clone(), from_json(v)))
        .collect();
    vars.extend(
        [
            ("title", Value::from(ctx.title)),
            ("path", Value::from(here.as_str())),
            ("folder", Value::from(folder)),
            ("filename", Value::from(filename)),
            ("today", Value::from(now.format("%Y-%m-%d").to_string())),
            ("now", Value::from(now.format("%Y-%m-%dT%H:%M").to_string())),
            ("selection", Value::from(selection)),
            ("clipboard", clipboard),
            ("this", Note::value(here.clone(), &lookup)),
        ]
        .map(|(k, v)| (k.to_string(), v)),
    );
    let vars = Value::from_pairs(vars);

    let rendered = env
        .template_from_named_str(name, &prepare(text))
        .and_then(|t| t.render(vars));
    let text = crate::template::drop_nothing(&rendered.map_err(|e| describe(&e, name))?);
    let asked = std::mem::take(&mut *asked.lock());
    if interactive && !asked.questions.is_empty() {
        return Ok(Output {
            engine: "jinja",
            text: None,
            cursor: None,
            questions: asked.questions,
        });
    }
    let (text, cursor) = match text.find(CURSOR) {
        Some(at) => (
            text.replace(CURSOR, ""),
            Some(text[..at].encode_utf16().count()),
        ),
        None => (text, None),
    };
    Ok(Output {
        engine: "jinja",
        text: Some(text),
        cursor,
        questions: vec![],
    })
}

fn check_errors(what: &str, out: &J) -> Result<(), Error> {
    let errs: Vec<&str> = out["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(J::as_str)
        .collect();
    if errs.is_empty() {
        Ok(())
    } else {
        Err(bad(format!("{what}: {}", errs.join("; "))))
    }
}

/// A task or row from the core, with its note: `link` and `note` added.
fn with_note(t: &J, lookup: &Arc<dyn Lookup>) -> Value {
    let path = t["path"].as_str().unwrap_or("").to_string();
    let mut pairs: Vec<(String, Value)> = t
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.clone(), from_json(v)))
        .collect();
    // An event of a calendar elsewhere is in no note.
    if path.starts_with(crate::calendars::PREFIX) {
        pairs.push(("link".into(), Value::from("")));
        return Value::from_pairs(pairs);
    }
    pairs.push(("link".into(), Value::from(lookup.link(&path))));
    pairs.push(("note".into(), Note::value(path, lookup)));
    Value::from_pairs(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Default)]
    struct Fake {
        templates: HashMap<String, String>,
        notes: HashMap<String, (J, String)>,
    }

    impl Lookup for Fake {
        fn template(&self, name: &str) -> Option<(String, String)> {
            let n = name.strip_suffix(".md").unwrap_or(name);
            self.templates
                .get(n)
                .map(|t| (format!("Templates/{n}.md"), t.clone()))
        }
        fn resolve(&self, target: &str, _from: &str) -> Option<String> {
            let t = target.trim_end_matches(".md");
            self.notes
                .keys()
                .find(|p| p.trim_end_matches(".md") == t || link_name(p) == t)
                .cloned()
        }
        fn meta(&self, path: &str) -> Option<J> {
            self.notes.get(path).map(|(m, _)| m.clone())
        }
        fn text(&self, path: &str) -> Option<String> {
            self.notes.get(path).map(|(_, t)| t.clone())
        }
        fn files(&self, folder: Option<&str>, tag: Option<&str>) -> Vec<String> {
            let mut v: Vec<String> = self
                .notes
                .iter()
                .filter(|(p, _)| folder.is_none_or(|f| p.starts_with(&format!("{f}/"))))
                .filter(|(_, (m, _))| {
                    tag.is_none_or(|t| {
                        m["tags"]
                            .as_array()
                            .is_some_and(|a| a.iter().any(|x| x == t))
                    })
                })
                .map(|(p, _)| p.clone())
                .collect();
            v.sort();
            v
        }
        fn tasks(&self, query: &str, _from: &str) -> Result<J, String> {
            if query.contains("nonsense") {
                return Ok(json!({ "groups": [], "errors": ["do not understand: nonsense"] }));
            }
            Ok(json!({ "groups": [{ "names": [], "tasks": [
                { "path": "Projects/Alpha.md", "line": 3, "description": "Write the report", "due": "2026-11-26", "status": " " },
                { "path": "Projects/Beta.md", "line": 1, "description": "Call Bob", "due": null, "status": " " },
            ]}], "errors": [] }))
        }
        fn events(&self, day: NaiveDate) -> Vec<J> {
            if day.format("%u").to_string() != "2" {
                return vec![];
            }
            vec![
                json!({ "path": "Projects/Alpha.md", "line": 3, "title": "Weekly sync", "start": "14:00", "end": "15:00", "all_day": false, "notes": true, "tags": [] }),
                json!({ "path": "Projects/Alpha.md", "line": 4, "title": "Lunch", "start": "12:00", "end": null, "all_day": false, "notes": false, "tags": [] }),
                json!({ "path": "Projects/Alpha.md", "line": 5, "title": "Fair", "start": null, "end": null, "all_day": true, "notes": true, "tags": [] }),
            ]
        }
        fn query(&self, _query: &str, _from: &str) -> Result<J, String> {
            Ok(
                json!({ "columns": ["Status", "Due"], "groups": [{ "key": null, "rows": [
                { "path": "Projects/Alpha.md", "cells": ["active", { "$date": "2026-12-01" }] },
                { "path": "Projects/Beta.md", "cells": [{ "$link": "People/Bob.md", "display": "Bob" }, null] },
            ]}], "errors": [] }),
            )
        }
    }

    fn fake() -> Arc<dyn Lookup> {
        let mut f = Fake::default();
        f.templates
            .insert("Header".into(), "## {{ title }} ({{date:YYYY}})\n".into());
        f.notes.insert(
            "Projects/Alpha.md".into(),
            (
                json!({ "title": "Alpha", "frontmatter": { "status": "active", "owner": "Ann" }, "tags": ["project"],
                         "headings": [{ "level": 1, "text": "Alpha", "line": 4 }, { "level": 2, "text": "Plan", "line": 6 }] }),
                "# Alpha\n".into(),
            ),
        );
        f.notes.insert(
            "Projects/Beta.md".into(),
            (
                json!({ "title": null, "frontmatter": null, "tags": [] }),
                String::new(),
            ),
        );
        Arc::new(f)
    }

    fn ctx(interactive: bool) -> Ctx<'static> {
        let date = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        Ctx {
            title: "Gamma",
            date,
            now: date.and_hms_opt(9, 30, 0).unwrap(),
            date_format: "YYYY-MM-DD",
            time_format: "HH:mm",
            path: "Projects/Alpha.md",
            interactive,
        }
    }

    fn run(t: &str, interactive: bool, inputs: &Inputs) -> Result<Output, String> {
        render("Templates/T.md", t, &ctx(interactive), inputs, fake())
    }

    fn text(t: &str) -> String {
        run(t, false, &Inputs::default()).unwrap().text.unwrap()
    }

    #[test]
    fn the_key_opts_in_and_leaves_no_trace() {
        assert!(opts_in("---\nox-template: jinja\n---\nx"));
        assert!(opts_in(
            "---\ntags: [a]\nox-template: \"Jinja\"  # logic\n---\nx"
        ));
        assert!(!opts_in("---\n  ox-template: jinja\n---\n"));
        assert!(!opts_in("ox-template: jinja\n"));
        assert!(!opts_in("---\nox-template: plain\n---\n"));
        // Only the key: the frontmatter goes; with other keys, only the key's line.
        assert_eq!(
            text("---\nox-template: jinja\n---\n# {{ title }}\n"),
            "# Gamma\n"
        );
        assert_eq!(
            text("---\ntags: [daily]\nox-template: jinja\ndate: {{date}}\n---\n# {{ title }}\n"),
            "---\ntags: [daily]\ndate: 2026-11-26\n---\n# Gamma\n"
        );
        assert_eq!(
            text("---\r\nox-template: jinja\r\nx: 1\r\n---\r\nA\r\n"),
            "---\r\nx: 1\r\n---\r\nA\r\n"
        );
    }

    #[test]
    fn obsidian_placeholders_still_work() {
        let t = "{{title}} {{date}} {{time}} {{date:dddd}} {{date+1d}} {{date - 1w:MM/DD}} {{ DATE+1m:YYYY-MM }} {{yesterday}} {{tomorrow:D MMM}} {{folder}} {{path}} {{filename}} {{prompt:Who?|Ann}} [{{cursor}}] {{other}} <% tp.x %>";
        assert_eq!(
            text(t),
            "Gamma 2026-11-26 09:30 Thursday 2026-11-27 11/19 2026-12 2026-11-25 27 Nov Projects Projects/Alpha.md Alpha Ann []  <% tp.x %>"
        );
        assert_eq!(
            translate("{{date+1d:YYYY \"Q\"}} {{prompt:Who?}} {% raw %}{{date}}{% endraw %}"),
            "{{ date(\"YYYY \\\"Q\\\"\", \"+1d\") }} {{ prompt(\"Who?\") }} {% raw %}{{date}}{% endraw %}"
        );
    }

    #[test]
    fn logic_dates_and_whitespace() {
        let t = "{% set n = 3 %}\n{% if n > 2 %}\n- many\n{% endif %}\n{% for i in range(n) %}\n{{ i }},\n{% endfor %}\n{{ date(\"YYYY-MM-DD\", \"+1m-1d\") }} {{ date(offset=\"+1w\") }} {{ time(\"HH\") }}\n{{ \"2026-12-25\" | date(\"dddd\") }} {{ \"2026-12-25T18:05\" | date(\"HH:mm\", \"+1d\") }} [{{ none | date }}]\n{{ today }} {{ now }}\n";
        assert_eq!(
            text(t),
            "- many\n0,\n1,\n2,\n2026-12-25 2026-12-03 09\nFriday 18:05 []\n2026-11-26 2026-11-26T09:30\n"
        );
        let e = run(
            "A\n{{ date(offset=\"tomorrow\") }}",
            false,
            &Inputs::default(),
        )
        .unwrap_err();
        assert!(
            e.starts_with("Templates/T.md, line 2: bad date offset"),
            "{e}"
        );
    }

    #[test]
    fn includes_come_from_the_templates() {
        assert_eq!(
            text("{% include \"Header\" %}body"),
            "## Gamma (2026)\nbody"
        );
        let e = run("x\n{% include \"../secret\" %}", false, &Inputs::default()).unwrap_err();
        assert_eq!(
            e,
            "Templates/T.md, line 2: tried to include non-existing template '../secret'"
        );
    }

    #[test]
    fn notes_files_tasks_and_queries() {
        assert_eq!(
            text(
                "{{ note(\"Projects/Alpha\").frontmatter.status }} {{ note(\"[[Alpha|A]]\") }} {{ note(\"Projects/Alpha\").owner }} [{{ note(\"Nope\").frontmatter.status }}] {{ note(\"Nope\") is defined }} {{ note(\"Projects/Beta\").title }}"
            ),
            "active [[Alpha]] Ann [] False Beta"
        );
        assert_eq!(
            text(
                "{% for n in files(\"Projects\") %}{{ n.link }} {% endfor %}| {% for n in files(tag=\"project\") %}{{ n.name }}{% endfor %}"
            ),
            "[[Alpha]] [[Beta]] | Alpha"
        );
        // `this` is the note the template is for.
        assert_eq!(
            text(
                "{% for h in this.headings %}{{ \"  \" * (h.level - 1) }}- [[{{ this.name }}#{{ h.text }}|{{ h.text }}]]\n{% endfor %}"
            ),
            "- [[Alpha#Alpha|Alpha]]\n  - [[Alpha#Plan|Plan]]\n"
        );
        assert_eq!(
            text(
                "{% for t in tasks(\"not done\") %}- {{ t.link }} {{ t.description }} {{ t.due | date(\"D MMM\") }} {{ t.note.frontmatter.status }}\n{% endfor %}"
            ),
            "- [[Alpha]] Write the report 26 Nov active\n- [[Beta]] Call Bob  \n"
        );
        assert_eq!(
            text(
                "{% for r in query(\"TABLE status, due FROM #project\") %}{{ r.link }}: {{ r.Status }} {{ r.Due }} {{ r.cells | length }}\n{% endfor %}"
            ),
            "[[Alpha]]: active 2026-12-01 2\n[[Beta]]: [[Bob]]  2\n"
        );
        let e = run("{{ tasks(\"nonsense\") }}", false, &Inputs::default()).unwrap_err();
        assert_eq!(
            e,
            "Templates/T.md, line 1: tasks(): do not understand: nonsense"
        );
    }

    #[test]
    fn questions_come_back_until_answered() {
        let t = "{% set kind = choose([\"Bug\", \"Idea\"], question=\"Kind?\") %}{{ kind }}: {{ prompt(\"Title?\", \"untitled\") }}{% if kind == \"Bug\" %} / {{ prompt(\"Steps?\") }}{% endif %} {{ prompt(\"Title?\") }}";
        // On its own, each takes its default (the first option for a choice).
        assert_eq!(text(t), "Bug: untitled /  untitled");
        let mut inputs = Inputs::default();
        let o = run(t, true, &inputs).unwrap();
        assert!(o.text.is_none());
        let keys: Vec<_> = o
            .questions
            .iter()
            .map(|q| (q.key.as_str(), q.kind))
            .collect();
        assert_eq!(
            keys,
            [
                ("Kind?", "choose"),
                ("Title?", "prompt"),
                ("Steps?", "prompt")
            ]
        );
        assert_eq!(o.questions[0].options, ["Bug", "Idea"]);
        assert_eq!(o.questions[1].default, "untitled");
        // An answer that takes another branch asks nothing new.
        inputs.answers.insert("Kind?".into(), "Idea".into());
        inputs.answers.insert("Title?".into(), "Dark mode".into());
        let o = run(t, true, &inputs).unwrap();
        assert_eq!(o.text.as_deref(), Some("Idea: Dark mode Dark mode"));
    }

    #[test]
    fn clipboard_selection_and_cursor() {
        let t = "{{ selection }}|{{ cursor() }}|{{ clipboard }}|{{cursor}}";
        let o = run(t, true, &Inputs::default()).unwrap();
        assert_eq!(o.questions.len(), 1);
        assert_eq!(o.questions[0].kind, "clipboard");
        // Not asked for when not used.
        let o = run("{{ cursor() }}", true, &Inputs::default()).unwrap();
        assert_eq!((o.text.as_deref(), o.cursor), (Some(""), Some(0)));
        let inputs = Inputs {
            selection: Some("sél".into()),
            clipboard: Some("clip".into()),
            ..Default::default()
        };
        let o = run(t, true, &inputs).unwrap();
        assert_eq!(o.text.as_deref(), Some("sél||clip|"));
        assert_eq!(o.cursor, Some(4));
        assert_eq!(text(t), "|||");
    }

    #[test]
    fn errors_name_the_template_and_line() {
        let e = run(
            "---\nox-template: jinja\n---\n# A\n{% if %}",
            false,
            &Inputs::default(),
        )
        .unwrap_err();
        assert!(e.starts_with("Templates/T.md, line 5: syntax error"), "{e}");
        let e = run("{{ title | nosuch }}", false, &Inputs::default()).unwrap_err();
        assert_eq!(e, "Templates/T.md, line 1: filter nosuch is unknown");
        let e = run(
            "{% for i in range(10000) %}{% for j in range(10000) %}{% endfor %}{% endfor %}",
            false,
            &Inputs::default(),
        )
        .unwrap_err();
        assert_eq!(
            e,
            "Templates/T.md, line 1: the template ran too long (a loop over too much?)"
        );
    }

    #[test]
    fn events_and_meetings_of_the_day() {
        let day = ctx(false).date;
        let tuesday = (0..7)
            .map(|n| day + chrono::Duration::days(n))
            .find(|d| d.format("%u").to_string() == "2")
            .unwrap();
        let at = format!("events(\"{tuesday}\")");
        assert_eq!(
            text(&format!(
                "{{% for e in {at} if e.notes and not e.all_day %}}{{{{ e.start }}}}–{{{{ e.end }}}} {{{{ e.title }}}} {{{{ e.link }}}}{{% endfor %}}"
            )),
            "14:00–15:00 Weekly sync [[Alpha]]"
        );
        assert_eq!(
            translate("{{meetings}} {{ meetings:3 }}"),
            "{{ meetings(2) }} {{ meetings(3) }}"
        );
        let mut c = ctx(false);
        c.date = tuesday;
        let t = |c: &Ctx, s: &str| {
            render("T.md", s, c, &Inputs::default(), fake())
                .unwrap()
                .text
                .unwrap()
        };
        assert_eq!(
            t(&c, "a\n\n{{meetings:3}}\n\nb"),
            "a\n\n### Weekly sync\n\nb"
        );
        let log = "- 12:00 - 12:30 - Lunch\n- ... - ... - ...\n- 14:00 - 15:00 - Weekly sync";
        for s in [
            "{{worklog:gaps}}",
            "---\nox-template: jinja\n---\n{{worklog: gaps}}",
            "---\nox-template: jinja\n---\n{{ worklog(\"11:00-15:00\", gaps=true) }}",
        ] {
            assert_eq!(t(&c, s).trim(), log, "{s}");
        }
        // One that is not understood stays, as others do.
        let plain = |s: &str| {
            crate::template::render_with("T.md", s, &c, &Inputs::default(), fake)
                .unwrap()
                .text
                .unwrap()
        };
        assert_eq!(plain("{{worklog:never}}"), "{{worklog:never}}");
        assert_eq!(plain("{{worklog:gaps}}"), log);
        c.date = tuesday + chrono::Duration::days(1);
        assert_eq!(t(&c, "a\n\n{{worklog}}\n\nb"), "a\n\nb");
        assert_eq!(t(&c, "a\n\n{{meetings}}\n\nb"), "a\n\nb");
    }
}
