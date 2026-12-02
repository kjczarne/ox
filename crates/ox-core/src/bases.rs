//! Databases in the format of Obsidian Bases: a `.base` file (YAML) with filters, formulas,
//! property display names and views (tables and cards) over every file in the vault.
//!
//! Filters and formulas are expressions in Bases' language, which follows JavaScript:
//! `file.inFolder("Recipes") && rating >= 4`, `!domains.isEmpty()`,
//! `file.mtime > now() - "1 week"`, `price.toFixed(2) + " $"`. Names are note properties
//! (frontmatter), `note.x` or `note["a b"]` the same, `file.x` the file's own properties,
//! `formula.x` a formula and `this` the base itself, or the note it is embedded in.

use crate::dates;
use crate::index::Index;
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value as Json, json};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

// ---------------------------------------------------------------------------------------------
// Values

#[derive(Clone, Debug, PartialEq)]
pub enum V {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    /// A date, and whether it has a time of day.
    Date(NaiveDateTime, bool),
    /// Months and milliseconds (months cannot be counted in milliseconds).
    Dur(i64, i64),
    List(Vec<V>),
    Obj(BTreeMap<String, V>),
    /// A link: the file it resolves to (if any) and its text.
    Link(Option<String>, String),
    File(String),
    /// `this`: a file seen as a note (its properties are reachable by name).
    This(String),
    Url(String),
    Regex(String, String),
    Image(String),
    Html(String),
    Icon(String),
}

impl V {
    fn truthy(&self) -> bool {
        match self {
            V::Null => false,
            V::Bool(b) => *b,
            V::Num(n) => *n != 0.0 && !n.is_nan(),
            V::Str(s) => !s.is_empty(),
            _ => true,
        }
    }

    fn type_name(&self) -> &'static str {
        match self {
            V::Null => "null",
            V::Bool(_) => "boolean",
            V::Num(_) => "number",
            V::Str(_) => "string",
            V::Date(..) => "date",
            V::Dur(..) => "duration",
            V::List(_) => "list",
            V::Obj(_) => "object",
            V::Link(..) => "link",
            V::File(_) | V::This(_) => "file",
            V::Url(_) => "url",
            V::Regex(..) => "regexp",
            V::Image(_) => "image",
            V::Html(_) => "html",
            V::Icon(_) => "icon",
        }
    }

    pub fn to_text(&self) -> String {
        match self {
            V::Null => String::new(),
            V::Bool(b) => b.to_string(),
            V::Num(n) => num_text(*n),
            V::Str(s) | V::Url(s) | V::Image(s) | V::Html(s) | V::Icon(s) => s.clone(),
            V::Date(d, t) => {
                if *t {
                    d.format("%Y-%m-%d %H:%M").to_string()
                } else {
                    d.format("%Y-%m-%d").to_string()
                }
            }
            V::Dur(m, ms) => dur_text(*m, *ms),
            V::List(l) => l.iter().map(V::to_text).collect::<Vec<_>>().join(", "),
            V::Obj(o) => serde_json::to_string(
                &o.iter()
                    .map(|(k, v)| (k.clone(), v.to_text()))
                    .collect::<BTreeMap<_, _>>(),
            )
            .unwrap_or_default(),
            V::Link(p, text) => p.as_deref().map(basename).unwrap_or(text).to_string(),
            V::File(p) | V::This(p) => basename(p).to_string(),
            V::Regex(p, _) => format!("/{p}/"),
        }
    }

    /// How a value is sent to the editor.
    pub fn to_json(&self) -> Json {
        match self {
            V::Null => Json::Null,
            V::Bool(b) => json!(b),
            V::Num(n) => json!(n),
            V::Str(s) => json!(s),
            V::Date(..) => json!({ "$date": self.to_text() }),
            V::Dur(..) => json!(self.to_text()),
            V::List(l) => Json::Array(l.iter().map(V::to_json).collect()),
            V::Obj(o) => Json::Object(o.iter().map(|(k, v)| (k.clone(), v.to_json())).collect()),
            V::Link(Some(p), text) => json!({ "$link": p, "display": link_display(text, p) }),
            V::Link(None, text) => json!({ "$missing": text }),
            V::File(p) | V::This(p) => json!({ "$link": p, "display": basename(p) }),
            V::Url(u) => json!({ "$url": u }),
            V::Image(i) => json!({ "$image": i }),
            V::Html(h) => json!({ "$html": h }),
            V::Icon(i) => json!({ "$icon": i }),
            V::Regex(..) => json!(self.to_text()),
        }
    }
}

fn num_text(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn dur_text(months: i64, ms: i64) -> String {
    let mut parts = vec![];
    if months != 0 {
        parts.push(format!(
            "{months} month{}",
            if months.abs() == 1 { "" } else { "s" }
        ));
    }
    let days = ms / 86_400_000;
    if days != 0 || parts.is_empty() {
        parts.push(format!(
            "{days} day{}",
            if days.abs() == 1 { "" } else { "s" }
        ));
    }
    let rest = (ms % 86_400_000) / 60_000;
    if rest != 0 {
        parts.push(format!("{}h {}m", rest / 60, rest % 60));
    }
    parts.join(" ")
}

fn basename(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

fn link_display(text: &str, path: &str) -> String {
    match text.split_once('|') {
        Some((_, alias)) => alias.to_string(),
        None => basename(path).to_string(),
    }
}

/// A duration string: "1d", "2 weeks", "3M", "4h 30m".
fn parse_duration(s: &str) -> Option<(i64, i64)> {
    static PART: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"(-?\d+(?:\.\d+)?)\s*(years?|y|months?|M|weeks?|w|days?|d|hours?|h|minutes?|m|seconds?|s)\b").unwrap()
    });
    let s = s.trim();
    let (mut months, mut ms) = (0i64, 0f64);
    let mut matched = 0;
    for c in PART.captures_iter(s) {
        matched += c[0].chars().filter(|c| !c.is_whitespace()).count();
        let n: f64 = c[1].parse().ok()?;
        match &c[2] {
            "y" | "year" | "years" => months += (n * 12.0) as i64,
            "M" | "month" | "months" => months += n as i64,
            "w" | "week" | "weeks" => ms += n * 7.0 * 86_400_000.0,
            "d" | "day" | "days" => ms += n * 86_400_000.0,
            "h" | "hour" | "hours" => ms += n * 3_600_000.0,
            "m" | "minute" | "minutes" => ms += n * 60_000.0,
            _ => ms += n * 1000.0,
        }
    }
    // The whole string must be durations ("1d 4h", not "1d and then some").
    let compact: usize = s.chars().filter(|c| !c.is_whitespace()).count();
    (matched > 0 && matched == compact).then_some((months, ms as i64))
}

fn add_dur(d: NaiveDateTime, months: i64, ms: i64) -> NaiveDateTime {
    let base = if months != 0 {
        let total = d.year() as i64 * 12 + d.month0() as i64 + months;
        let (y, m) = (total.div_euclid(12) as i32, total.rem_euclid(12) as u32 + 1);
        let last = (28..=31)
            .rev()
            .find(|day| NaiveDate::from_ymd_opt(y, m, *day).is_some())
            .unwrap_or(28);
        NaiveDate::from_ymd_opt(y, m, d.day().min(last))
            .map(|nd| nd.and_time(d.time()))
            .unwrap_or(d)
    } else {
        d
    };
    base + Duration::milliseconds(ms)
}

/// A date from a string: `2026-11-27`, `2026-11-27 14:30`, `2026-11-27T14:30:00`.
fn parse_date(s: &str) -> Option<V> {
    let s = s.trim();
    if s.len() < 10 || !s.as_bytes()[..4].iter().all(u8::is_ascii_digit) || s.as_bytes()[4] != b'-'
    {
        return None;
    }
    if let Ok(d) = NaiveDate::parse_from_str(&s[..10], "%Y-%m-%d") {
        let rest = s[10..].trim_start_matches(['T', ' ']);
        if rest.is_empty() {
            return Some(V::Date(d.and_time(NaiveTime::MIN), false));
        }
        for f in ["%H:%M:%S%.f", "%H:%M:%S", "%H:%M"] {
            if let Ok(t) = NaiveTime::parse_from_str(rest.trim_end_matches('Z'), f) {
                return Some(V::Date(d.and_time(t), true));
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------
// Expressions

#[derive(Debug, Clone)]
enum E {
    Lit(V),
    Ident(String),
    Member(Box<E>, String),
    Index(Box<E>, Box<E>),
    Call(String, Vec<E>),
    Method(Box<E>, String, Vec<E>),
    Unary(char, Box<E>),
    Bin(String, Box<E>, Box<E>),
    List(Vec<E>),
}

struct Parser<'a> {
    s: &'a [u8],
    src: &'a str,
    i: usize,
}

fn parse_expr(src: &str) -> Result<E, String> {
    let mut p = Parser {
        s: src.as_bytes(),
        src,
        i: 0,
    };
    let e = p.expr(0)?;
    p.ws();
    if p.i < p.s.len() {
        return Err(format!("unexpected {:?} at {}", &src[p.i..], p.i + 1));
    }
    Ok(e)
}

const BINARY: &[(&str, u8)] = &[
    ("||", 1),
    ("&&", 2),
    ("==", 3),
    ("!=", 3),
    ("<=", 4),
    (">=", 4),
    ("<", 4),
    (">", 4),
    ("+", 5),
    ("-", 5),
    ("*", 6),
    ("/", 6),
    ("%", 6),
];

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }

    fn peek_op(&mut self) -> Option<(&'static str, u8)> {
        self.ws();
        let rest = &self.src[self.i..];
        // `and`/`or` read as && and || too.
        if let Some(w) = rest.split(|c: char| !c.is_ascii_alphabetic()).next()
            && (w == "and" || w == "or")
        {
            return Some(if w == "and" { ("&&", 2) } else { ("||", 1) });
        }
        BINARY.iter().find(|(op, _)| rest.starts_with(op)).copied()
    }

    fn expr(&mut self, min: u8) -> Result<E, String> {
        let mut lhs = self.unary()?;
        while let Some((op, prec)) = self.peek_op() {
            if prec <= min {
                break;
            }
            let rest = &self.src[self.i..];
            self.i += if rest.starts_with("and") {
                3
            } else if rest.starts_with("or") {
                2
            } else {
                op.len()
            };
            let rhs = self.expr(prec)?;
            lhs = E::Bin(op.to_string(), Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<E, String> {
        self.ws();
        match self.s.get(self.i) {
            Some(b'!') if self.s.get(self.i + 1) != Some(&b'=') => {
                self.i += 1;
                Ok(E::Unary('!', Box::new(self.unary()?)))
            }
            Some(b'-') => {
                self.i += 1;
                Ok(E::Unary('-', Box::new(self.unary()?)))
            }
            _ => self.postfix(),
        }
    }

    fn postfix(&mut self) -> Result<E, String> {
        let mut e = self.primary()?;
        loop {
            self.ws();
            match self.s.get(self.i) {
                Some(b'.') => {
                    self.i += 1;
                    let name = self
                        .ident()
                        .ok_or_else(|| format!("expected a name after . at {}", self.i + 1))?;
                    self.ws();
                    if self.s.get(self.i) == Some(&b'(') {
                        let args = self.args()?;
                        e = E::Method(Box::new(e), name, args);
                    } else {
                        e = E::Member(Box::new(e), name);
                    }
                }
                Some(b'[') => {
                    self.i += 1;
                    let ix = self.expr(0)?;
                    self.expect(b']')?;
                    e = E::Index(Box::new(e), Box::new(ix));
                }
                _ => return Ok(e),
            }
        }
    }

    fn args(&mut self) -> Result<Vec<E>, String> {
        self.expect(b'(')?;
        let mut out = vec![];
        self.ws();
        if self.s.get(self.i) == Some(&b')') {
            self.i += 1;
            return Ok(out);
        }
        loop {
            out.push(self.expr(0)?);
            self.ws();
            match self.s.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b')') => {
                    self.i += 1;
                    return Ok(out);
                }
                _ => return Err(format!("expected , or ) at {}", self.i + 1)),
            }
        }
    }

    fn expect(&mut self, c: u8) -> Result<(), String> {
        self.ws();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected {} at {}", c as char, self.i + 1))
        }
    }

    fn ident(&mut self) -> Option<String> {
        self.ws();
        let start = self.i;
        while self.i < self.s.len()
            && (self.s[self.i].is_ascii_alphanumeric()
                || self.s[self.i] == b'_'
                || self.s[self.i] == b'$'
                || self.s[self.i] >= 0x80)
        {
            self.i += 1;
        }
        (self.i > start && !self.s[start].is_ascii_digit())
            .then(|| self.src[start..self.i].to_string())
    }

    fn primary(&mut self) -> Result<E, String> {
        self.ws();
        let Some(&c) = self.s.get(self.i) else {
            return Err("unexpected end".into());
        };
        match c {
            b'(' => {
                self.i += 1;
                let e = self.expr(0)?;
                self.expect(b')')?;
                Ok(e)
            }
            b'[' => {
                self.i += 1;
                let mut items = vec![];
                self.ws();
                if self.s.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(E::List(items));
                }
                loop {
                    items.push(self.expr(0)?);
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(E::List(items));
                        }
                        _ => return Err(format!("expected , or ] at {}", self.i + 1)),
                    }
                }
            }
            b'"' | b'\'' => {
                self.i += 1;
                let mut out = String::new();
                let start = self.i;
                let mut chars = self.src[start..].char_indices();
                while let Some((k, ch)) = chars.next() {
                    if ch == c as char {
                        self.i = start + k + 1;
                        return Ok(E::Lit(V::Str(out)));
                    }
                    if ch == '\\' {
                        if let Some((_, n)) = chars.next() {
                            out.push(match n {
                                'n' => '\n',
                                't' => '\t',
                                o => o,
                            });
                        }
                    } else {
                        out.push(ch);
                    }
                }
                Err("unterminated string".into())
            }
            b'/' => {
                // A regular expression where a value is expected.
                let start = self.i + 1;
                let mut j = start;
                while j < self.s.len() && self.s[j] != b'/' {
                    if self.s[j] == b'\\' {
                        j += 1;
                    }
                    j += 1;
                }
                if j >= self.s.len() {
                    return Err("unterminated regular expression".into());
                }
                let pattern = self.src[start..j].to_string();
                j += 1;
                let fs = j;
                while j < self.s.len() && self.s[j].is_ascii_alphabetic() {
                    j += 1;
                }
                self.i = j;
                Ok(E::Lit(V::Regex(pattern, self.src[fs..j].to_string())))
            }
            b'0'..=b'9' | b'.' => {
                let start = self.i;
                while self.i < self.s.len()
                    && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.')
                {
                    self.i += 1;
                }
                self.src[start..self.i]
                    .parse::<f64>()
                    .map(|n| E::Lit(V::Num(n)))
                    .map_err(|e| e.to_string())
            }
            _ => {
                let name = self.ident().ok_or_else(|| {
                    format!("unexpected {:?} at {}", &self.src[self.i..], self.i + 1)
                })?;
                match name.as_str() {
                    "true" => return Ok(E::Lit(V::Bool(true))),
                    "false" => return Ok(E::Lit(V::Bool(false))),
                    "null" => return Ok(E::Lit(V::Null)),
                    _ => {}
                }
                self.ws();
                if self.s.get(self.i) == Some(&b'(') {
                    Ok(E::Call(name, self.args()?))
                } else {
                    Ok(E::Ident(name))
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Evaluation

/// What evaluation needs: the index, the formulas, and the file the base is shown for.
pub struct Ctx<'a> {
    pub index: &'a Index,
    pub root: &'a Path,
    pub this: Option<String>,
    formulas: HashMap<String, Result<E, String>>,
    backlinks: RefCell<Option<HashMap<String, Vec<String>>>>,
    now: NaiveDateTime,
}

/// One file being evaluated, with formula results cached and cycles caught.
struct Row<'a> {
    path: &'a str,
    formula_cache: RefCell<HashMap<String, V>>,
    in_progress: RefCell<HashSet<String>>,
    vars: RefCell<Vec<(String, V)>>,
}

impl<'a> Ctx<'a> {
    pub fn new(
        index: &'a Index,
        root: &'a Path,
        this: Option<String>,
        formulas: &BTreeMap<String, String>,
    ) -> Self {
        Ctx {
            index,
            root,
            this,
            formulas: formulas
                .iter()
                .map(|(k, v)| (k.clone(), parse_expr(v)))
                .collect(),
            backlinks: RefCell::new(None),
            now: Local::now().naive_local(),
        }
    }

    fn frontmatter(&self, path: &str) -> Option<&Map<String, Json>> {
        self.index
            .files
            .get(path)?
            .note
            .as_ref()?
            .frontmatter
            .as_ref()?
            .as_object()
    }

    fn prop(&self, path: &str, key: &str) -> V {
        let Some(fm) = self.frontmatter(path) else {
            return V::Null;
        };
        // Exact key, else a case-insensitive match (Obsidian property names ignore case).
        let v = fm.get(key).or_else(|| {
            fm.iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v)
        });
        v.map(|v| self.value_of(v, path)).unwrap_or(V::Null)
    }

    /// A frontmatter value: links, dates and URLs become values of their kind.
    fn value_of(&self, v: &Json, from: &str) -> V {
        match v {
            Json::Null => V::Null,
            Json::Bool(b) => V::Bool(*b),
            Json::Number(n) => V::Num(n.as_f64().unwrap_or(0.0)),
            Json::String(s) => {
                let t = s.trim();
                if let Some(inner) = t.strip_prefix("[[").and_then(|x| x.strip_suffix("]]")) {
                    return self.link(inner, from);
                }
                if t.starts_with("http://") || t.starts_with("https://") {
                    return V::Url(t.to_string());
                }
                parse_date(t).unwrap_or_else(|| V::Str(s.clone()))
            }
            // `order: [[DKM O000069]]` without quotes is YAML for a list in a list: a link,
            // as Obsidian reads it.
            Json::Array(a)
                if a.len() == 1
                    && matches!(&a[0], Json::Array(b) if b.len() == 1 && b[0].is_string()) =>
            {
                self.link(a[0][0].as_str().unwrap_or(""), from)
            }
            Json::Array(a) => V::List(a.iter().map(|x| self.value_of(x, from)).collect()),
            Json::Object(o) => V::Obj(
                o.iter()
                    .map(|(k, x)| (k.clone(), self.value_of(x, from)))
                    .collect(),
            ),
        }
    }

    fn link(&self, inner: &str, from: &str) -> V {
        let target = inner.split(['|', '#']).next().unwrap_or("").trim();
        V::Link(self.index.resolve(target, from), inner.to_string())
    }

    fn file_member(&self, path: &str, name: &str) -> Result<V, String> {
        let entry = self.index.files.get(path);
        let file_name = path.rsplit('/').next().unwrap_or(path);
        Ok(match name {
            "name" => V::Str(file_name.to_string()),
            "basename" => V::Str(
                file_name
                    .rsplit_once('.')
                    .map(|(b, _)| b)
                    .unwrap_or(file_name)
                    .to_string(),
            ),
            "path" => V::Str(path.to_string()),
            "folder" => V::Str(
                path.rsplit_once('/')
                    .map(|(f, _)| f)
                    .unwrap_or("")
                    .to_string(),
            ),
            "ext" => V::Str(
                file_name
                    .rsplit_once('.')
                    .map(|(_, e)| e)
                    .unwrap_or("")
                    .to_string(),
            ),
            "size" => V::Num(entry.map(|e| e.size as f64).unwrap_or(0.0)),
            "mtime" => entry
                .and_then(|e| chrono::DateTime::from_timestamp_millis(e.mtime_ms))
                .map(|d| V::Date(d.with_timezone(&Local).naive_local(), true))
                .unwrap_or(V::Null),
            "ctime" => std::fs::metadata(self.root.join(path))
                .and_then(|m| m.created())
                .ok()
                .map(|t| V::Date(chrono::DateTime::<Local>::from(t).naive_local(), true))
                .unwrap_or(V::Null),
            "tags" => V::List(
                entry
                    .and_then(|e| e.note.as_ref())
                    .map(|n| n.tags.iter().map(|t| V::Str(format!("#{t}"))).collect())
                    .unwrap_or_default(),
            ),
            "links" | "embeds" => V::List(
                entry
                    .and_then(|e| e.note.as_ref())
                    .map(|n| {
                        n.links
                            .iter()
                            .filter(|l| (name == "embeds") == l.embed && !l.target.is_empty())
                            .map(|l| V::Link(self.index.resolve(&l.target, path), l.target.clone()))
                            .collect()
                    })
                    .unwrap_or_default(),
            ),
            "backlinks" => {
                if self.backlinks.borrow().is_none() {
                    let mut map: HashMap<String, Vec<String>> = HashMap::new();
                    for (p, e) in &self.index.files {
                        for l in e.note.iter().flat_map(|n| n.links.iter()) {
                            if let Some(t) = self.index.resolve(&l.target, p)
                                && t != *p
                            {
                                let v = map.entry(t).or_default();
                                if v.last() != Some(p) {
                                    v.push(p.clone());
                                }
                            }
                        }
                    }
                    *self.backlinks.borrow_mut() = Some(map);
                }
                V::List(
                    self.backlinks
                        .borrow()
                        .as_ref()
                        .unwrap()
                        .get(path)
                        .map(|v| v.iter().map(|p| V::File(p.clone())).collect())
                        .unwrap_or_default(),
                )
            }
            "properties" => V::Obj(
                self.frontmatter(path)
                    .map(|fm| {
                        fm.iter()
                            .map(|(k, v)| (k.clone(), self.value_of(v, path)))
                            .collect()
                    })
                    .unwrap_or_default(),
            ),
            "file" => V::File(path.to_string()),
            _ => return Err(format!("files have no property {name}")),
        })
    }

    fn path_of(&self, v: &V) -> Option<String> {
        match v {
            V::File(p) | V::This(p) => Some(p.clone()),
            V::Link(p, _) => p.clone(),
            V::Str(s) => self
                .index
                .resolve(s.trim_start_matches("[[").trim_end_matches("]]"), ""),
            _ => None,
        }
    }

    fn eval(&self, row: &Row, e: &E) -> Result<V, String> {
        match e {
            E::Lit(v) => Ok(v.clone()),
            E::List(items) => Ok(V::List(
                items
                    .iter()
                    .map(|x| self.eval(row, x))
                    .collect::<Result<_, _>>()?,
            )),
            E::Ident(name) => {
                if let Some((_, v)) = row.vars.borrow().iter().rev().find(|(n, _)| n == name) {
                    return Ok(v.clone());
                }
                Ok(match name.as_str() {
                    "file" => V::File(row.path.to_string()),
                    "this" => self.this.clone().map(V::This).unwrap_or(V::Null),
                    "note" => V::Obj(
                        self.frontmatter(row.path)
                            .map(|fm| {
                                fm.iter()
                                    .map(|(k, v)| (k.clone(), self.value_of(v, row.path)))
                                    .collect()
                            })
                            .unwrap_or_default(),
                    ),
                    "formula" => V::Obj(BTreeMap::new()),
                    _ => self.prop(row.path, name),
                })
            }
            E::Member(obj, name) => {
                // formula.x, and note.x without building the whole object.
                if let E::Ident(base) = &**obj
                    && !row.vars.borrow().iter().any(|(n, _)| n == base)
                {
                    match base.as_str() {
                        "formula" => return self.formula(row, name),
                        "note" => return Ok(self.prop(row.path, name)),
                        _ => {}
                    }
                }
                let o = self.eval(row, obj)?;
                self.member(&o, name)
            }
            E::Index(obj, ix) => {
                if let E::Ident(base) = &**obj
                    && base == "note"
                    && let V::Str(k) = self.eval(row, ix)?
                {
                    return Ok(self.prop(row.path, &k));
                }
                let o = self.eval(row, obj)?;
                let i = self.eval(row, ix)?;
                Ok(match (o, i) {
                    (V::List(l), V::Num(n)) => l.get(n as usize).cloned().unwrap_or(V::Null),
                    (V::Obj(m), V::Str(k)) => m.get(&k).cloned().unwrap_or(V::Null),
                    (V::Str(s), V::Num(n)) => s
                        .chars()
                        .nth(n as usize)
                        .map(|c| V::Str(c.to_string()))
                        .unwrap_or(V::Null),
                    (V::This(p) | V::File(p), V::Str(k)) => self.prop(&p, &k),
                    _ => V::Null,
                })
            }
            E::Unary('!', x) => Ok(V::Bool(!self.eval(row, x)?.truthy())),
            E::Unary(_, x) => match self.eval(row, x)? {
                V::Num(n) => Ok(V::Num(-n)),
                V::Dur(m, ms) => Ok(V::Dur(-m, -ms)),
                v => Err(format!("cannot negate a {}", v.type_name())),
            },
            E::Bin(op, a, b) => {
                if op == "&&" {
                    let l = self.eval(row, a)?;
                    return if l.truthy() { self.eval(row, b) } else { Ok(l) };
                }
                if op == "||" {
                    let l = self.eval(row, a)?;
                    return if l.truthy() { Ok(l) } else { self.eval(row, b) };
                }
                let l = self.eval(row, a)?;
                let r = self.eval(row, b)?;
                self.binary(op, l, r)
            }
            E::Call(name, args) => self.call(row, name, args),
            E::Method(obj, name, args) => {
                let o = self.eval(row, obj)?;
                self.method(row, o, name, args)
            }
        }
    }

    fn formula(&self, row: &Row, name: &str) -> Result<V, String> {
        if let Some(v) = row.formula_cache.borrow().get(name) {
            return Ok(v.clone());
        }
        let Some(f) = self.formulas.get(name) else {
            return Err(format!("there is no formula {name}"));
        };
        let e = f.as_ref().map_err(|e| format!("formula {name}: {e}"))?;
        if !row.in_progress.borrow_mut().insert(name.to_string()) {
            return Err(format!("formula {name} refers to itself"));
        }
        let v = self.eval(row, e);
        row.in_progress.borrow_mut().remove(name);
        let v = v?;
        row.formula_cache
            .borrow_mut()
            .insert(name.to_string(), v.clone());
        Ok(v)
    }

    fn member(&self, o: &V, name: &str) -> Result<V, String> {
        Ok(match (o, name) {
            (V::File(p), n) => self.file_member(p, n)?,
            (V::This(p), "file") => V::File(p.clone()),
            (V::This(p), n) => match self.file_member(p, n) {
                Ok(v) => v,
                Err(_) => self.prop(p, n),
            },
            (V::Link(Some(p), _), n) if n != "length" => self.file_member(p, n).unwrap_or(V::Null),
            (V::Obj(m), n) => m.get(n).cloned().unwrap_or(V::Null),
            (V::Str(s), "length") => V::Num(s.chars().count() as f64),
            (V::List(l), "length") => V::Num(l.len() as f64),
            (V::Date(d, _), f) => V::Num(match f {
                "year" => d.year() as f64,
                "month" => d.month() as f64,
                "day" => d.day() as f64,
                "hour" => d.hour() as f64,
                "minute" => d.minute() as f64,
                "second" => d.second() as f64,
                "millisecond" => (d.and_utc().timestamp_subsec_millis()) as f64,
                _ => return Err(format!("dates have no field {f}")),
            }),
            (V::Null, _) => V::Null,
            (v, n) => return Err(format!("{} has no property {n}", v.type_name())),
        })
    }

    fn binary(&self, op: &str, l: V, r: V) -> Result<V, String> {
        Ok(match op {
            "==" => V::Bool(self.equal(&l, &r)),
            "!=" => V::Bool(!self.equal(&l, &r)),
            "<" | ">" | "<=" | ">=" => {
                let o = match (&l, &r) {
                    (V::Null, _) | (_, V::Null) => return Ok(V::Bool(false)),
                    (V::Num(_), V::Num(_))
                    | (V::Date(..), V::Date(..))
                    | (V::Str(_), V::Str(_)) => compare(&l, &r),
                    (V::Date(..), V::Str(s)) => compare(&l, &parse_date(s).unwrap_or(V::Null)),
                    (V::Str(s), V::Date(..)) => compare(&parse_date(s).unwrap_or(V::Null), &r),
                    _ => compare(&V::Num(to_num(&l)), &V::Num(to_num(&r))),
                };
                V::Bool(match op {
                    "<" => o == Ordering::Less,
                    ">" => o == Ordering::Greater,
                    "<=" => o != Ordering::Greater,
                    _ => o != Ordering::Less,
                })
            }
            "+" => match (l, r) {
                (V::Date(d, t), V::Str(s)) => match parse_duration(&s) {
                    Some((m, ms)) => V::Date(add_dur(d, m, ms), t || ms % 86_400_000 != 0),
                    None => V::Str(V::Date(d, t).to_text() + &s),
                },
                (V::Date(d, t), V::Dur(m, ms)) => {
                    V::Date(add_dur(d, m, ms), t || ms % 86_400_000 != 0)
                }
                (V::Dur(a, b), V::Dur(c, d)) => V::Dur(a + c, b + d),
                (V::Num(a), V::Num(b)) => V::Num(a + b),
                (V::List(mut a), V::List(b)) => {
                    a.extend(b);
                    V::List(a)
                }
                (V::Null, V::Num(b)) => V::Num(b),
                (V::Num(a), V::Null) => V::Num(a),
                (l, r) => V::Str(l.to_text() + &r.to_text()),
            },
            "-" => match (l, r) {
                (V::Date(d, t), V::Str(s)) => {
                    let (m, ms) =
                        parse_duration(&s).ok_or_else(|| format!("{s:?} is not a duration"))?;
                    V::Date(add_dur(d, -m, -ms), t || ms % 86_400_000 != 0)
                }
                (V::Date(d, t), V::Dur(m, ms)) => V::Date(add_dur(d, -m, -ms), t),
                (V::Date(a, _), V::Date(b, _)) => V::Dur(0, (a - b).num_milliseconds()),
                (V::Dur(a, b), V::Dur(c, d)) => V::Dur(a - c, b - d),
                (l, r) => V::Num(to_num(&l) - to_num(&r)),
            },
            "*" => match (l, r) {
                (V::Dur(m, ms), V::Num(n)) => V::Dur((m as f64 * n) as i64, (ms as f64 * n) as i64),
                (l, r) => V::Num(to_num(&l) * to_num(&r)),
            },
            "/" => match (l, r) {
                (V::Dur(_, ms), V::Num(n)) => V::Dur(0, (ms as f64 / n) as i64),
                (l, r) => V::Num(to_num(&l) / to_num(&r)),
            },
            "%" => V::Num(to_num(&l) % to_num(&r)),
            _ => return Err(format!("unknown operator {op}")),
        })
    }

    fn equal(&self, a: &V, b: &V) -> bool {
        match (a, b) {
            (V::Null, V::Null) => true,
            (V::Null, V::Str(s)) | (V::Str(s), V::Null) => s.is_empty(),
            (V::Num(x), V::Num(y)) => x == y,
            (V::Str(x), V::Str(y)) => x == y,
            (V::Date(x, _), V::Date(y, _)) => x == y,
            (V::Date(..), V::Str(s)) | (V::Str(s), V::Date(..)) => parse_date(s)
                .is_some_and(|d| self.equal(&d, if matches!(a, V::Date(..)) { a } else { b })),
            (V::Link(None, t), V::Str(s)) | (V::Str(s), V::Link(None, t)) => t == s,
            (V::Link(..) | V::File(_) | V::This(_), _)
            | (_, V::Link(..) | V::File(_) | V::This(_)) => {
                match (self.path_of(a), self.path_of(b)) {
                    (Some(x), Some(y)) => x == y,
                    _ => matches!((a, b), (V::Link(None, x), V::Link(None, y)) if x == y),
                }
            }
            (V::List(x), V::List(y)) => {
                x.len() == y.len() && x.iter().zip(y).all(|(p, q)| self.equal(p, q))
            }
            (V::Bool(x), V::Bool(y)) => x == y,
            _ => a == b,
        }
    }

    fn contains(&self, hay: &V, needle: &V) -> bool {
        match hay {
            V::Str(s) | V::Url(s) => s.contains(&needle.to_text()),
            V::List(l) => l.iter().any(|x| self.equal(x, needle)),
            V::Link(_, t) => t.contains(&needle.to_text()),
            _ => false,
        }
    }

    fn call(&self, row: &Row, name: &str, args: &[E]) -> Result<V, String> {
        let arg = |i: usize| -> Result<V, String> {
            args.get(i)
                .map(|a| self.eval(row, a))
                .unwrap_or(Ok(V::Null))
        };
        Ok(match name {
            "if" => {
                if arg(0)?.truthy() {
                    arg(1)?
                } else {
                    arg(2)?
                }
            }
            "now" => V::Date(self.now, true),
            "today" => V::Date(self.now.date().and_time(NaiveTime::MIN), false),
            "date" => match arg(0)? {
                V::Str(s) => parse_date(&s).ok_or_else(|| format!("{s:?} is not a date"))?,
                d @ V::Date(..) => d,
                v => return Err(format!("date() needs a string, not a {}", v.type_name())),
            },
            "duration" => {
                let s = arg(0)?.to_text();
                let (m, ms) =
                    parse_duration(&s).ok_or_else(|| format!("{s:?} is not a duration"))?;
                V::Dur(m, ms)
            }
            "number" => match arg(0)? {
                V::Date(d, _) => V::Num(d.and_utc().timestamp_millis() as f64),
                V::Bool(b) => V::Num(if b { 1.0 } else { 0.0 }),
                V::Num(n) => V::Num(n),
                V::Str(s) => V::Num(
                    s.trim()
                        .parse()
                        .map_err(|_| format!("{s:?} is not a number"))?,
                ),
                v => return Err(format!("number() cannot read a {}", v.type_name())),
            },
            "list" => match arg(0)? {
                l @ V::List(_) => l,
                V::Null => V::List(vec![]),
                v => V::List(vec![v]),
            },
            "link" => {
                let target = arg(0)?;
                let display = arg(1)?;
                match target {
                    V::Str(s) if s.starts_with("http://") || s.starts_with("https://") => V::Url(s),
                    V::Str(s) => {
                        let inner = s
                            .trim_start_matches("[[")
                            .trim_end_matches("]]")
                            .to_string();
                        let text = if display == V::Null {
                            inner.clone()
                        } else {
                            format!("{}|{}", inner, display.to_text())
                        };
                        V::Link(
                            self.index
                                .resolve(inner.split('|').next().unwrap_or(""), row.path),
                            text,
                        )
                    }
                    f @ (V::File(_) | V::This(_)) => {
                        let p = self.path_of(&f).unwrap_or_default();
                        V::Link(
                            Some(p.clone()),
                            if display == V::Null {
                                basename(&p).to_string()
                            } else {
                                format!("{}|{}", basename(&p), display.to_text())
                            },
                        )
                    }
                    l => l,
                }
            }
            "file" => match arg(0)? {
                v @ (V::File(_) | V::This(_) | V::Link(..) | V::Str(_)) => {
                    self.path_of(&v).map(V::File).unwrap_or(V::Null)
                }
                _ => V::Null,
            },
            "image" => V::Image(arg(0)?.to_text()),
            "icon" => V::Icon(arg(0)?.to_text()),
            "html" => V::Html(arg(0)?.to_text()),
            "escapeHTML" => V::Str(
                arg(0)?
                    .to_text()
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
                    .replace('"', "&quot;"),
            ),
            "max" | "min" => {
                let nums: Vec<f64> = args
                    .iter()
                    .map(|a| self.eval(row, a).map(|v| to_num(&v)))
                    .collect::<Result<_, _>>()?;
                let it = nums.into_iter().filter(|n| !n.is_nan());
                V::Num(if name == "max" {
                    it.fold(f64::NEG_INFINITY, f64::max)
                } else {
                    it.fold(f64::INFINITY, f64::min)
                })
            }
            "random" => V::Num(rand_unit()),
            _ => return Err(format!("unknown function {name}()")),
        })
    }

    fn method(&self, row: &Row, o: V, name: &str, args: &[E]) -> Result<V, String> {
        let arg = |i: usize| -> Result<V, String> {
            args.get(i)
                .map(|a| self.eval(row, a))
                .unwrap_or(Ok(V::Null))
        };
        let all = || -> Result<Vec<V>, String> { args.iter().map(|a| self.eval(row, a)).collect() };
        // Methods every value has.
        match name {
            "isTruthy" => return Ok(V::Bool(o.truthy())),
            "isType" => return Ok(V::Bool(o.type_name() == arg(0)?.to_text())),
            "toString" => return Ok(V::Str(o.to_text())),
            "isEmpty" => {
                return Ok(V::Bool(match &o {
                    V::Null => true,
                    V::Str(s) => s.is_empty(),
                    V::List(l) => l.is_empty(),
                    V::Obj(m) => m.is_empty(),
                    _ => false,
                }));
            }
            _ => {}
        }
        Ok(match (o, name) {
            // Files (and `this`, and links to files).
            (
                f @ (V::File(_) | V::This(_) | V::Link(Some(_), _)),
                "hasTag" | "hasLink" | "hasProperty" | "inFolder" | "asLink" | "asFile" | "linksTo",
            ) => {
                let p = self.path_of(&f).unwrap_or_default();
                match name {
                    "hasTag" => {
                        let tags: Vec<String> = self
                            .index
                            .files
                            .get(&p)
                            .and_then(|e| e.note.as_ref())
                            .map(|n| n.tags.iter().map(|t| t.to_lowercase()).collect())
                            .unwrap_or_default();
                        let wanted: Vec<String> = all()?
                            .iter()
                            .map(|v| v.to_text().trim_start_matches('#').to_lowercase())
                            .collect();
                        V::Bool(wanted.iter().any(|w| {
                            tags.iter()
                                .any(|t| t == w || t.starts_with(&format!("{w}/")))
                        }))
                    }
                    "hasLink" | "linksTo" => {
                        let other = self.path_of(&arg(0)?);
                        let links = self
                            .index
                            .files
                            .get(&p)
                            .and_then(|e| e.note.as_ref())
                            .map(|n| n.links.clone())
                            .unwrap_or_default();
                        V::Bool(other.is_some_and(|o| {
                            links.iter().any(|l| {
                                self.index.resolve(&l.target, &p).as_deref() == Some(o.as_str())
                            })
                        }))
                    }
                    "hasProperty" => {
                        let key = arg(0)?.to_text();
                        V::Bool(self.frontmatter(&p).is_some_and(|fm| fm.contains_key(&key)))
                    }
                    "inFolder" => {
                        let folder = arg(0)?.to_text();
                        let folder = folder.trim_matches('/');
                        V::Bool(folder.is_empty() || p.starts_with(&format!("{folder}/")))
                    }
                    "asLink" => {
                        let d = arg(0)?;
                        V::Link(
                            Some(p.clone()),
                            if d == V::Null {
                                basename(&p).to_string()
                            } else {
                                format!("{}|{}", basename(&p), d.to_text())
                            },
                        )
                    }
                    _ => V::File(p),
                }
            }
            // Strings (and URLs, and link text).
            (V::Str(s) | V::Url(s), m) => self.string_method(&s, m, &all()?)?,
            (V::Link(None, t), m)
                if matches!(m, "contains" | "startsWith" | "endsWith" | "lower") =>
            {
                self.string_method(&t, m, &all()?)?
            }
            // Numbers.
            (V::Num(n), m) => match m {
                "abs" => V::Num(n.abs()),
                "ceil" => V::Num(n.ceil()),
                "floor" => V::Num(n.floor()),
                "round" => {
                    let d = to_num(&arg(0)?);
                    let f = 10f64.powi(if d.is_nan() { 0 } else { d as i32 });
                    V::Num((n * f).round() / f)
                }
                "toFixed" => V::Str(format!("{:.*}", to_num(&arg(0)?).max(0.0) as usize, n)),
                _ => return Err(format!("numbers have no method {m}()")),
            },
            // Dates.
            (V::Date(d, _), m) => match m {
                "date" => V::Date(d.date().and_time(NaiveTime::MIN), false),
                "time" => V::Str(d.format("%H:%M:%S").to_string()),
                "format" => V::Str(dates::format(d, &arg(0)?.to_text())),
                "relative" => V::Str(relative(d, self.now)),
                _ => return Err(format!("dates have no method {m}()")),
            },
            // Lists.
            (V::List(l), m) => match m {
                "contains" => V::Bool(self.contains(&V::List(l), &arg(0)?)),
                "containsAll" => {
                    let wanted = all()?;
                    V::Bool(wanted.iter().all(|w| l.iter().any(|x| self.equal(x, w))))
                }
                "containsAny" => {
                    let wanted = all()?;
                    V::Bool(wanted.iter().any(|w| l.iter().any(|x| self.equal(x, w))))
                }
                "join" => V::Str(
                    l.iter()
                        .map(V::to_text)
                        .collect::<Vec<_>>()
                        .join(&arg(0)?.to_text()),
                ),
                "flat" => V::List(
                    l.into_iter()
                        .flat_map(|x| if let V::List(i) = x { i } else { vec![x] })
                        .collect(),
                ),
                "reverse" => V::List(l.into_iter().rev().collect()),
                "sort" => {
                    let mut l = l;
                    l.sort_by(compare);
                    V::List(l)
                }
                "unique" => {
                    let mut out: Vec<V> = vec![];
                    for x in l {
                        if !out.iter().any(|y| self.equal(y, &x)) {
                            out.push(x);
                        }
                    }
                    V::List(out)
                }
                "slice" => {
                    let (a, b) = (to_num(&arg(0)?), arg(1)?);
                    let len = l.len() as i64;
                    let fix = |i: f64| -> usize {
                        (if i < 0.0 {
                            (len + i as i64).max(0)
                        } else {
                            (i as i64).min(len)
                        }) as usize
                    };
                    let (a, b) = (
                        fix(if a.is_nan() { 0.0 } else { a }),
                        if b == V::Null {
                            l.len()
                        } else {
                            fix(to_num(&b))
                        },
                    );
                    V::List(l.get(a..b.max(a)).map(<[V]>::to_vec).unwrap_or_default())
                }
                "filter" | "map" => {
                    let Some(body) = args.first() else {
                        return Err(format!("{m}() needs an expression"));
                    };
                    let mut out = vec![];
                    for (i, x) in l.into_iter().enumerate() {
                        row.vars.borrow_mut().push(("value".into(), x.clone()));
                        row.vars
                            .borrow_mut()
                            .push(("index".into(), V::Num(i as f64)));
                        let r = self.eval(row, body);
                        let n = row.vars.borrow().len();
                        row.vars.borrow_mut().truncate(n - 2);
                        let r = r?;
                        if m == "map" {
                            out.push(r);
                        } else if r.truthy() {
                            out.push(x);
                        }
                    }
                    V::List(out)
                }
                "reduce" => {
                    let Some(body) = args.first() else {
                        return Err("reduce() needs an expression".into());
                    };
                    let mut acc = arg(1)?;
                    for (i, x) in l.into_iter().enumerate() {
                        let pushed = 3;
                        row.vars.borrow_mut().extend([
                            ("value".into(), x),
                            ("index".into(), V::Num(i as f64)),
                            ("acc".into(), acc.clone()),
                        ]);
                        let r = self.eval(row, body);
                        let n = row.vars.borrow().len();
                        row.vars.borrow_mut().truncate(n - pushed);
                        acc = r?;
                    }
                    acc
                }
                _ => return Err(format!("lists have no method {m}()")),
            },
            (V::Obj(o), "keys") => V::List(o.keys().map(|k| V::Str(k.clone())).collect()),
            (V::Obj(o), "values") => V::List(o.into_values().collect()),
            (V::Regex(p, f), "matches") => V::Bool(regex_of(&p, &f)?.is_match(&arg(0)?.to_text())),
            // Missing values: methods on nothing give nothing (or false).
            (V::Null, m) => match m {
                "contains" | "containsAll" | "containsAny" | "startsWith" | "endsWith"
                | "hasTag" | "hasLink" | "inFolder" => V::Bool(false),
                _ => V::Null,
            },
            (v, m) => return Err(format!("{} has no method {m}()", v.type_name())),
        })
    }

    fn string_method(&self, s: &str, m: &str, a: &[V]) -> Result<V, String> {
        let a0 = a.first().cloned().unwrap_or(V::Null);
        Ok(match m {
            "contains" => V::Bool(s.contains(&a0.to_text())),
            "containsAll" => V::Bool(a.iter().all(|x| s.contains(&x.to_text()))),
            "containsAny" => V::Bool(a.iter().any(|x| s.contains(&x.to_text()))),
            "startsWith" => V::Bool(s.starts_with(&a0.to_text())),
            "endsWith" => V::Bool(s.ends_with(&a0.to_text())),
            "lower" => V::Str(s.to_lowercase()),
            "upper" => V::Str(s.to_uppercase()),
            "trim" => V::Str(s.trim().to_string()),
            "title" => V::Str(
                s.split(' ')
                    .map(|w| {
                        let mut c = w.chars();
                        c.next()
                            .map(|f| {
                                f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()
                            })
                            .unwrap_or_default()
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            "reverse" => V::Str(s.chars().rev().collect()),
            "repeat" => V::Str(s.repeat(to_num(&a0).max(0.0) as usize)),
            "slice" => {
                let chars: Vec<char> = s.chars().collect();
                let len = chars.len() as i64;
                let fix = |i: f64| -> usize {
                    (if i < 0.0 {
                        (len + i as i64).max(0)
                    } else {
                        (i as i64).min(len)
                    }) as usize
                };
                let start = if to_num(&a0).is_nan() {
                    0
                } else {
                    fix(to_num(&a0))
                };
                let end = a.get(1).map(|x| fix(to_num(x))).unwrap_or(chars.len());
                V::Str(
                    chars
                        .get(start..end.max(start))
                        .map(|c| c.iter().collect())
                        .unwrap_or_default(),
                )
            }
            "split" => {
                let parts: Vec<V> = match &a0 {
                    V::Regex(p, f) => regex_of(p, f)?
                        .split(s)
                        .map(|x| V::Str(x.to_string()))
                        .collect(),
                    sep => s
                        .split(&sep.to_text())
                        .map(|x| V::Str(x.to_string()))
                        .collect(),
                };
                match a.get(1) {
                    Some(n) => V::List(
                        parts
                            .into_iter()
                            .take(to_num(n).max(0.0) as usize)
                            .collect(),
                    ),
                    None => V::List(parts),
                }
            }
            "replace" => {
                let with = a.get(1).map(V::to_text).unwrap_or_default();
                match &a0 {
                    V::Regex(p, f) => {
                        let re = regex_of(p, f)?;
                        if f.contains('g') {
                            re.replace_all(s, with.as_str()).into_owned()
                        } else {
                            re.replace(s, with.as_str()).into_owned()
                        }
                    }
                    pat => s.replace(&pat.to_text(), &with),
                }
                .into()
            }
            _ => return Err(format!("strings have no method {m}()")),
        })
    }
}

impl From<String> for V {
    fn from(s: String) -> Self {
        V::Str(s)
    }
}

fn regex_of(p: &str, flags: &str) -> Result<Regex, String> {
    let mut pattern = String::new();
    if flags.contains('i') {
        pattern.push_str("(?i)");
    }
    if flags.contains('m') {
        pattern.push_str("(?m)");
    }
    pattern.push_str(p);
    Regex::new(&pattern).map_err(|e| e.to_string())
}

fn relative(d: NaiveDateTime, now: NaiveDateTime) -> String {
    let days = (d.date() - now.date()).num_days();
    match days {
        0 => "today".into(),
        1 => "tomorrow".into(),
        -1 => "yesterday".into(),
        n if n > 0 => format!("in {n} days"),
        n => format!("{} days ago", -n),
    }
}

fn rand_unit() -> f64 {
    use std::hash::{BuildHasher, RandomState};
    (RandomState::new().hash_one(std::time::Instant::now()) % 1_000_000) as f64 / 1_000_000.0
}

fn to_num(v: &V) -> f64 {
    match v {
        V::Num(n) => *n,
        V::Bool(b) => *b as i32 as f64,
        V::Str(s) => s.trim().parse().unwrap_or(f64::NAN),
        V::Date(d, _) => d.and_utc().timestamp_millis() as f64,
        V::Dur(m, ms) => (*m * 30 * 86_400_000 + ms) as f64,
        V::Null => 0.0,
        V::List(l) => l.len() as f64,
        _ => f64::NAN,
    }
}

/// Order for sorting: empty values last, then numbers, dates, text (case-insensitive).
fn compare(a: &V, b: &V) -> Ordering {
    let rank = |v: &V| match v {
        V::Null => 9,
        V::Str(s) if s.is_empty() => 9,
        V::List(l) if l.is_empty() => 9,
        V::Num(_) => 0,
        V::Date(..) => 1,
        V::Bool(_) => 2,
        _ => 3,
    };
    match (a, b) {
        (V::Num(x), V::Num(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (V::Date(x, _), V::Date(y, _)) => x.cmp(y),
        (V::Bool(x), V::Bool(y)) => x.cmp(y),
        _ => rank(a)
            .cmp(&rank(b))
            .then_with(|| natural(&a.to_text(), &b.to_text())),
    }
}

/// Text order with numbers in text compared as numbers ("Order 9" before "Order 10").
fn natural(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let n: String = std::iter::from_fn(|| x.next_if(|c| c.is_ascii_digit())).collect();
                let m: String = std::iter::from_fn(|| y.next_if(|c| c.is_ascii_digit())).collect();
                let o = n
                    .trim_start_matches('0')
                    .len()
                    .cmp(&m.trim_start_matches('0').len())
                    .then_with(|| n.trim_start_matches('0').cmp(m.trim_start_matches('0')));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Bases and views

/// A property as a view names it: `file.name`, `note.status` (or `status`), `formula.ppu`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Prop {
    File(String),
    Note(String),
    Formula(String),
}

impl Prop {
    pub fn parse(s: &str) -> Prop {
        let s = s.trim();
        if let Some(r) = s.strip_prefix("file.") {
            Prop::File(r.to_string())
        } else if let Some(r) = s.strip_prefix("formula.") {
            Prop::Formula(r.to_string())
        } else {
            Prop::Note(s.strip_prefix("note.").unwrap_or(s).to_string())
        }
    }

    /// The canonical ID: `file.name`, `note.status`, `formula.ppu`.
    pub fn id(&self) -> String {
        match self {
            Prop::File(n) => format!("file.{n}"),
            Prop::Note(n) => format!("note.{n}"),
            Prop::Formula(n) => format!("formula.{n}"),
        }
    }

    fn default_name(&self) -> String {
        match self {
            Prop::File(n) if n == "name" => "file name".into(),
            Prop::File(n) => format!("file {n}"),
            Prop::Note(n) | Prop::Formula(n) => n.clone(),
        }
    }
}

#[derive(Serialize, Debug)]
pub struct Column {
    pub id: String,
    /// The property as the view names it (`file.name`, `status`, `formula.age`), for sorting
    /// and grouping by it.
    pub key: String,
    pub name: String,
    pub width: Option<f64>,
    /// How a value is edited in the table: "text", "number", "checkbox", "date", "datetime" or
    /// "list"; none for file properties and formulas.
    pub edit: Option<&'static str>,
}

#[derive(Serialize, Debug)]
pub struct OutRow {
    pub path: String,
    pub cells: Vec<Json>,
    /// Cards: the cover image (a vault path or a URL).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct Group {
    pub key: Json,
    pub rows: Vec<OutRow>,
}

#[derive(Serialize, Debug)]
pub struct ViewInfo {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Serialize, Debug, Default)]
pub struct Output {
    pub views: Vec<ViewInfo>,
    /// The view shown (an index into `views`).
    pub view: usize,
    #[serde(rename = "type")]
    pub kind: String,
    pub columns: Vec<Column>,
    pub groups: Vec<Group>,
    pub total: usize,
    pub errors: Vec<String>,
    /// The view's own settings (card size, image fit…), as written.
    pub options: Json,
}

fn yaml_to_json(src: &str) -> Result<Json, String> {
    if src.trim().is_empty() {
        return Ok(json!({}));
    }
    let v: serde_yaml_ng::Value = serde_yaml_ng::from_str(src).map_err(|e| e.to_string())?;
    serde_json::to_value(v).map_err(|e| e.to_string())
}

/// A filter: an expression, or `and`/`or`/`not` over a list of filters.
fn filter_ok(
    ctx: &Ctx,
    row: &Row,
    f: &Json,
    errors: &mut Vec<String>,
    cache: &mut HashMap<String, Result<E, String>>,
) -> bool {
    match f {
        Json::Null => true,
        Json::String(s) => {
            let e = cache.entry(s.clone()).or_insert_with(|| parse_expr(s));
            match e {
                Ok(e) => match ctx.eval(row, e) {
                    Ok(v) => v.truthy(),
                    Err(err) => {
                        let msg = format!("filter `{s}`: {err}");
                        if !errors.contains(&msg) {
                            errors.push(msg);
                        }
                        false
                    }
                },
                Err(err) => {
                    let msg = format!("filter `{s}`: {err}");
                    if !errors.contains(&msg) {
                        errors.push(msg);
                    }
                    false
                }
            }
        }
        Json::Bool(b) => *b,
        Json::Object(o) => {
            let list = |k: &str| {
                o.get(k)
                    .and_then(Json::as_array)
                    .cloned()
                    .unwrap_or_default()
            };
            if o.contains_key("and") {
                return list("and")
                    .iter()
                    .all(|x| filter_ok(ctx, row, x, errors, cache));
            }
            if o.contains_key("or") {
                return list("or")
                    .iter()
                    .any(|x| filter_ok(ctx, row, x, errors, cache));
            }
            if o.contains_key("not") {
                return !list("not")
                    .iter()
                    .any(|x| filter_ok(ctx, row, x, errors, cache));
            }
            true
        }
        Json::Array(a) => a.iter().all(|x| filter_ok(ctx, row, x, errors, cache)),
        _ => true,
    }
}

/// A file that passed the filters: its path, cells, group key, sort keys and image.
type Pending<'a> = (&'a str, Vec<V>, Option<V>, Vec<V>, Option<String>);

/// Evaluate one view of a base. `this` is the base file, or the note a base is embedded in.
pub fn run(
    index: &Index,
    root: &Path,
    source: &str,
    this: Option<&str>,
    view: Option<&str>,
) -> Output {
    let mut out = Output::default();
    let base = match yaml_to_json(source) {
        Ok(b) => b,
        Err(e) => {
            out.errors.push(format!("The base is not valid YAML: {e}"));
            return out;
        }
    };
    let views: Vec<Json> = base["views"].as_array().cloned().unwrap_or_default();
    let views = if views.is_empty() {
        vec![json!({ "type": "table", "name": "Table" })]
    } else {
        views
    };
    out.views = views
        .iter()
        .enumerate()
        .map(|(i, v)| ViewInfo {
            name: v["name"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("View {}", i + 1)),
            kind: v["type"].as_str().unwrap_or("table").to_string(),
        })
        .collect();
    out.view = view
        .and_then(|n| out.views.iter().position(|v| v.name == n))
        .unwrap_or(0);
    let spec = &views[out.view];
    out.kind = out.views[out.view].kind.clone();
    if !matches!(out.kind.as_str(), "table" | "cards") {
        out.errors.push(format!(
            "Ox shows tables and cards; this view is a {} view, shown as a table.",
            out.kind
        ));
        out.kind = "table".into();
    }
    out.options = spec.clone();

    let formulas: BTreeMap<String, String> = base["formulas"]
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        v.as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| v.to_string()),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let ctx = Ctx::new(index, root, this.map(str::to_string), &formulas);
    let display: HashMap<String, String> = base["properties"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| {
                    Some((Prop::parse(k).id(), v["displayName"].as_str()?.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();

    let mut keys: Vec<String> = spec["order"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Json::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if keys.is_empty() {
        keys.push("file.name".into());
    }
    let order: Vec<Prop> = keys.iter().map(|k| Prop::parse(k)).collect();
    let sizes: HashMap<String, f64> = spec["columnSize"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| Some((Prop::parse(k).id(), v.as_f64()?)))
                .collect()
        })
        .unwrap_or_default();
    let types = property_types(root);
    out.columns = order
        .iter()
        .zip(&keys)
        .map(|(p, k)| Column {
            id: p.id(),
            key: k.clone(),
            name: display
                .get(&p.id())
                .cloned()
                .unwrap_or_else(|| p.default_name()),
            width: sizes.get(&p.id()).copied(),
            edit: match p {
                Prop::Note(n) => Some(
                    types
                        .iter()
                        .find(|(t, _)| t.eq_ignore_ascii_case(n))
                        .map(|(_, t)| *t)
                        .unwrap_or(""),
                ),
                _ => None,
            },
        })
        .collect();

    // Which files: every file in the vault that passes the base's and the view's filters.
    let mut cache: HashMap<String, Result<E, String>> = HashMap::new();
    let mut rows: Vec<Pending> = vec![];
    let sorts: Vec<(Prop, bool)> = spec["sort"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    Some((
                        Prop::parse(s["property"].as_str()?),
                        s["direction"]
                            .as_str()
                            .unwrap_or("ASC")
                            .eq_ignore_ascii_case("DESC"),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let group_by = spec["groupBy"]["property"].as_str().map(Prop::parse);
    let image = spec["image"].as_str().map(Prop::parse);
    let mut errors = vec![];
    for path in index.files.keys() {
        let row = Row {
            path: path.as_str(),
            formula_cache: RefCell::new(HashMap::new()),
            in_progress: RefCell::new(HashSet::new()),
            vars: RefCell::new(vec![]),
        };
        if !filter_ok(&ctx, &row, &base["filters"], &mut errors, &mut cache)
            || !filter_ok(&ctx, &row, &spec["filters"], &mut errors, &mut cache)
        {
            continue;
        }
        let mut value = |p: &Prop| -> V {
            let r = match p {
                Prop::File(n) => ctx.file_member(path, n),
                Prop::Note(n) => Ok(ctx.prop(path, n)),
                Prop::Formula(n) => ctx.formula(&row, n),
            };
            r.unwrap_or_else(|e| {
                let msg = format!("{}: {e}", p.id());
                if !errors.contains(&msg) {
                    errors.push(msg);
                }
                V::Null
            })
        };
        let cells: Vec<V> = order.iter().map(&mut value).collect();
        let key = group_by.as_ref().map(&mut value);
        let sort_keys: Vec<V> = sorts.iter().map(|(p, _)| value(p)).collect();
        let img = image
            .as_ref()
            .map(&mut value)
            .and_then(|v| image_of(&ctx, &v, path));
        rows.push((path.as_str(), cells, key, sort_keys, img));
    }
    out.errors.extend(errors);
    // Columns without a declared type are edited as their values look.
    for (i, col) in out.columns.iter_mut().enumerate() {
        if col.edit == Some("") {
            let sample = rows
                .iter()
                .map(|r| &r.1[i])
                .find(|v| !matches!(v, V::Null) && !matches!(v, V::Str(s) if s.is_empty()));
            col.edit = Some(match sample {
                Some(V::Bool(_)) => "checkbox",
                Some(V::Num(_)) => "number",
                Some(V::Date(_, true)) => "datetime",
                Some(V::Date(_, false)) => "date",
                Some(V::List(_)) => "list",
                _ => "text",
            });
        }
    }
    rows.sort_by(|a, b| {
        for (i, (_, desc)) in sorts.iter().enumerate() {
            let o = compare(&a.3[i], &b.3[i]);
            let o = if *desc && !matches!(o, Ordering::Equal) {
                // Empty values stay last either way.
                let empty = |v: &V| matches!(v, V::Null) || matches!(v, V::Str(s) if s.is_empty());
                if empty(&a.3[i]) || empty(&b.3[i]) {
                    o
                } else {
                    o.reverse()
                }
            } else {
                o
            };
            if o != Ordering::Equal {
                return o;
            }
        }
        natural(a.0, b.0)
    });
    out.total = rows.len();
    if let Some(limit) = spec["limit"].as_u64() {
        rows.truncate(limit as usize);
    }
    let to_row = |(path, cells, _, _, img): Pending| OutRow {
        path: path.to_string(),
        cells: cells.iter().map(V::to_json).collect(),
        image: img,
    };
    match group_by {
        None => out.groups.push(Group {
            key: Json::Null,
            rows: rows.into_iter().map(to_row).collect(),
        }),
        Some(_) => {
            let desc = spec["groupBy"]["direction"]
                .as_str()
                .is_some_and(|d| d.eq_ignore_ascii_case("DESC"));
            let mut groups: Vec<(V, Vec<OutRow>)> = vec![];
            for r in rows {
                let k = r.2.clone().unwrap_or(V::Null);
                match groups.iter_mut().find(|(g, _)| ctx.equal(g, &k)) {
                    Some((_, list)) => list.push(to_row(r)),
                    None => groups.push((k, vec![to_row(r)])),
                }
            }
            groups.sort_by(|a, b| {
                if desc {
                    compare(&b.0, &a.0)
                } else {
                    compare(&a.0, &b.0)
                }
            });
            if let Some(order) = spec["groupOrder"].as_array() {
                let wanted: Vec<V> = order
                    .iter()
                    .map(|x| ctx.value_of(x, this.unwrap_or("")))
                    .collect();
                groups.retain(|(k, _)| wanted.iter().any(|w| ctx.equal(w, k)));
                groups.sort_by_key(|(k, _)| wanted.iter().position(|w| ctx.equal(w, k)));
            }
            out.groups = groups
                .into_iter()
                .map(|(k, rows)| Group {
                    key: k.to_json(),
                    rows,
                })
                .collect();
        }
    }
    out
}

/// Property types from Obsidian's `.obsidian/types.json` (how its Properties panel edits each).
fn property_types(root: &Path) -> Vec<(String, &'static str)> {
    let Ok(text) = std::fs::read_to_string(root.join(".obsidian/types.json")) else {
        return vec![];
    };
    let Ok(j) = serde_json::from_str::<Json>(&text) else {
        return vec![];
    };
    let map = j.get("types").unwrap_or(&j);
    map.as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| {
                    let t = match v.as_str()? {
                        "checkbox" => "checkbox",
                        "number" => "number",
                        "date" => "date",
                        "datetime" => "datetime",
                        "multitext" | "tags" | "aliases" => "list",
                        _ => "text",
                    };
                    Some((k.clone(), t))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Change keys of one view (`sort`, `groupBy`…; null removes a key) and return the base's new
/// YAML, written the way Obsidian writes it.
pub fn update_view(
    source: &str,
    view: Option<&str>,
    set: &Map<String, Json>,
) -> Result<String, String> {
    use serde_yaml_ng::{Mapping, Value as Y};
    let mut doc: Y = if source.trim().is_empty() {
        Y::Mapping(Mapping::new())
    } else {
        serde_yaml_ng::from_str(source).map_err(|e| format!("The base is not valid YAML: {e}"))?
    };
    let root = doc
        .as_mapping_mut()
        .ok_or("The base is not a YAML mapping")?;
    let views = root
        .entry(Y::String("views".into()))
        .or_insert_with(|| Y::Sequence(vec![]));
    let list = views.as_sequence_mut().ok_or("views is not a list")?;
    if list.is_empty() {
        let mut m = Mapping::new();
        m.insert(Y::String("type".into()), Y::String("table".into()));
        m.insert(Y::String("name".into()), Y::String("Table".into()));
        list.push(Y::Mapping(m));
    }
    let i = view
        .and_then(|n| {
            list.iter()
                .position(|v| v.get("name").and_then(Y::as_str) == Some(n))
        })
        .unwrap_or(0);
    let v = list[i]
        .as_mapping_mut()
        .ok_or("the view is not a mapping")?;
    // Keys in the order Obsidian writes them: `sort` before `groupBy`, `property` before
    // `direction`.
    let mut keys: Vec<&String> = set.keys().collect();
    keys.sort_by_key(|k| match k.as_str() {
        "sort" => 0,
        "groupBy" => 1,
        _ => 2,
    });
    for k in keys {
        let val = &set[k.as_str()];
        if val.is_null() {
            v.remove(k.as_str());
        } else {
            v.insert(Y::String(k.clone()), ordered_yaml(val));
        }
    }
    Ok(crate::yamlw::emit(&doc))
}

fn ordered_yaml(v: &Json) -> serde_yaml_ng::Value {
    use serde_yaml_ng::{Mapping, Value as Y};
    match v {
        Json::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort_by_key(|k| match k.as_str() {
                "property" => 0,
                "direction" => 1,
                _ => 2,
            });
            let mut m = Mapping::new();
            for k in keys {
                m.insert(Y::String(k.clone()), ordered_yaml(&o[k.as_str()]));
            }
            Y::Mapping(m)
        }
        Json::Array(a) => Y::Sequence(a.iter().map(ordered_yaml).collect()),
        other => crate::yamlw::from_json(other),
    }
}

/// A card's image: a vault file (by link or path) or a URL.
fn image_of(ctx: &Ctx, v: &V, from: &str) -> Option<String> {
    match v {
        V::Link(Some(p), _) | V::File(p) => Some(p.clone()),
        V::Url(u) => Some(u.clone()),
        V::Image(s) | V::Str(s) => {
            let s = s.trim();
            if s.is_empty() {
                return None;
            }
            if s.starts_with("http://") || s.starts_with("https://") {
                return Some(s.to_string());
            }
            ctx.index.resolve(
                s.trim_start_matches("![[")
                    .trim_start_matches("[[")
                    .trim_end_matches("]]"),
                from,
            )
        }
        V::List(l) => l.first().and_then(|x| image_of(ctx, x, from)),
        _ => None,
    }
}

/// The note properties used in the notes of a folder, most common first (for a new base).
pub fn properties_in(index: &Index, folder: &str) -> Vec<String> {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for (path, e) in &index.files {
        if !folder.is_empty() && !path.starts_with(&format!("{folder}/")) {
            continue;
        }
        if let Some(fm) = e
            .note
            .as_ref()
            .and_then(|n| n.frontmatter.as_ref())
            .and_then(Json::as_object)
        {
            for k in fm.keys() {
                *count.entry(k.clone()).or_default() += 1;
            }
        }
    }
    let mut v: Vec<(String, usize)> = count.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.into_iter().map(|(k, _)| k).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Vault;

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

    fn recipes() -> (tempfile::TempDir, std::sync::Arc<Vault>) {
        vault(&[
            (
                "Recipes/Pancakes.md",
                "---\nCourse: Breakfast\nRating: 4\nPrep-time(min): 10\ntags: [sweet]\nmade: 2026-11-20\n---\n# Pancakes\nSee [[Waffles]].\n",
            ),
            (
                "Recipes/Waffles.md",
                "---\nCourse: Breakfast\nRating: 5\nPrep-time(min): 25\nmade: 2026-10-01\nchef: [[Ann Lee]]\n---\n",
            ),
            (
                "Recipes/Stew.md",
                "---\nCourse: Dinner\nRating: 3\nPrep-time(min): 90\nauthor: \"[[Ann Lee]]\"\n---\n",
            ),
            ("Recipes/Recipes.md", "Index"),
            ("Recipes/photo.png", "PNG"),
            ("People/Ann Lee.md", "# Ann"),
        ])
    }

    fn eval_on(v: &Vault, path: &str, expr: &str) -> Result<V, String> {
        let idx = v.index();
        let ctx = Ctx::new(
            &idx,
            v.root(),
            Some("Recipes/R.base".into()),
            &BTreeMap::new(),
        );
        assert!(idx.files.contains_key(path));
        let row = Row {
            path,
            formula_cache: Default::default(),
            in_progress: Default::default(),
            vars: Default::default(),
        };
        ctx.eval(&row, &parse_expr(expr)?)
    }

    #[test]
    fn expressions() {
        let (_d, v) = recipes();
        let e = |x: &str| eval_on(&v, "Recipes/Pancakes.md", x).unwrap();
        assert_eq!(e("file.name"), V::Str("Pancakes.md".into()));
        assert_eq!(e("file.basename"), V::Str("Pancakes".into()));
        assert_eq!(
            e("file.inFolder(\"Recipes\") && file.ext == \"md\""),
            V::Bool(true)
        );
        assert_eq!(e("Rating >= 4 and Course == 'Breakfast'"), V::Bool(true));
        assert_eq!(e("note[\"Prep-time(min)\"] * 2"), V::Num(20.0));
        assert_eq!(e("!Course.isEmpty()"), V::Bool(true));
        assert_eq!(e("missing.isEmpty()"), V::Bool(true));
        assert_eq!(e("Course.contains(\"Break\")"), V::Bool(true));
        assert_eq!(e("file.hasTag(\"sweet\")"), V::Bool(true));
        assert_eq!(e("file.hasLink(\"Waffles\")"), V::Bool(true));
        assert_eq!(e("file.folder == this.file.folder"), V::Bool(true));
        assert_eq!(
            e("(made + \"1M\").format(\"YYYY-MM-DD\")"),
            V::Str("2026-12-20".into())
        );
        assert_eq!(e("made < date(\"2026-12-01\")"), V::Bool(true));
        assert_eq!(
            e("[1, 2, 3].map(value * 2).reduce(acc + value, 0)"),
            V::Num(12.0)
        );
        assert_eq!(
            e("[3, 1, 2].filter(value > 1).sort()"),
            V::List(vec![V::Num(2.0), V::Num(3.0)])
        );
        assert_eq!(
            e("Rating.toFixed(1) + \" stars\""),
            V::Str("4.0 stars".into())
        );
        assert_eq!(
            e("if(Rating > 4, \"great\", \"fine\")"),
            V::Str("fine".into())
        );
        assert_eq!(e("/^pan/i.matches(file.basename)"), V::Bool(true));
        assert_eq!(e("\"a-b-c\".replace(/-/g, \"+\")"), V::Str("a+b+c".into()));
        assert_eq!(
            eval_on(&v, "Recipes/Waffles.md", "chef.toString()").unwrap(),
            V::Str("Ann Lee".into()),
            "an unquoted link in YAML"
        );
        let stew = eval_on(&v, "Recipes/Stew.md", "author == link(\"Ann Lee\")").unwrap();
        assert_eq!(stew, V::Bool(true));
        assert!(eval_on(&v, "Recipes/Stew.md", "nope()").is_err());
        assert!(parse_expr("a +").is_err());
    }

    #[test]
    fn a_table_view() {
        let (_d, v) = recipes();
        let idx = v.index();
        let src = "filters:\n  and:\n    - file.inFolder(\"Recipes\")\n    - file.ext == \"md\"\n    - file.basename != \"Recipes\"\nformulas:\n  quick: 'note[\"Prep-time(min)\"] < 30'\nproperties:\n  note.Course:\n    displayName: Meal\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - Course\n      - Rating\n      - formula.quick\n    sort:\n      - property: Rating\n        direction: DESC\n    columnSize:\n      note.Course: 120\n  - type: cards\n    name: By course\n    groupBy:\n      property: Course\n      direction: ASC\n    limit: 2\n";
        let o = run(&idx, v.root(), src, Some("Recipes/R.base"), None);
        assert!(o.errors.is_empty(), "{:?}", o.errors);
        assert_eq!(o.views.len(), 2);
        assert_eq!(
            o.columns
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>(),
            ["file name", "Meal", "Rating", "quick"]
        );
        assert_eq!(o.columns[1].width, Some(120.0));
        let rows = &o.groups[0].rows;
        assert_eq!(
            rows.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(),
            [
                "Recipes/Waffles.md",
                "Recipes/Pancakes.md",
                "Recipes/Stew.md"
            ]
        );
        assert_eq!(rows[0].cells[0], json!("Waffles.md"));
        assert_eq!(rows[0].cells[3], json!(true));
        let o = run(
            &idx,
            v.root(),
            src,
            Some("Recipes/R.base"),
            Some("By course"),
        );
        assert_eq!(o.kind, "cards");
        assert_eq!(o.total, 3);
        // Unsorted, files come by path: the limit keeps Pancakes and Stew.
        assert_eq!(
            o.groups
                .iter()
                .map(|g| (g.key.clone(), g.rows.len()))
                .collect::<Vec<_>>(),
            [(json!("Breakfast"), 1), (json!("Dinner"), 1)]
        );
    }

    #[test]
    fn frozen_columns_are_written_into_the_view_and_taken_out() {
        let src = "views:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - year\n    columnSize:\n      note.year: 90\n  - type: cards\n    name: Cards\n";
        let mut set = Map::new();
        set.insert("frozenColumns".into(), json!(["file.name", "year"]));
        let out = update_view(src, Some("Table"), &set).unwrap();
        assert_eq!(
            out,
            "views:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - year\n    columnSize:\n      note.year: 90\n    frozenColumns:\n      - file.name\n      - year\n  - type: cards\n    name: Cards\n"
        );
        let mut clear = Map::new();
        clear.insert("frozenColumns".into(), Json::Null);
        assert_eq!(update_view(&out, Some("Table"), &clear).unwrap(), src);
    }

    #[test]
    fn views_change_and_keep_their_layout() {
        let src = "filters:\n  and:\n    - file.inFolder(\"Books\")\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - year\n  - type: cards\n    name: Cards\n";
        let mut set = Map::new();
        set.insert(
            "sort".into(),
            json!([{ "property": "year", "direction": "DESC" }]),
        );
        set.insert(
            "groupBy".into(),
            json!({ "property": "author", "direction": "ASC" }),
        );
        let out = update_view(src, Some("Table"), &set).unwrap();
        assert_eq!(
            out,
            "filters:\n  and:\n    - file.inFolder(\"Books\")\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - year\n    sort:\n      - property: year\n        direction: DESC\n    groupBy:\n      property: author\n      direction: ASC\n  - type: cards\n    name: Cards\n"
        );
        let mut clear = Map::new();
        clear.insert("groupBy".into(), Json::Null);
        clear.insert("sort".into(), json!([]));
        let back = update_view(&out, Some("Table"), &clear).unwrap();
        assert!(
            back.contains("    sort: []\n") && !back.contains("groupBy"),
            "{back}"
        );
        let (_d, v) = recipes();
        let idx = v.index();
        let o = run(
            &idx,
            v.root(),
            "views:\n  - type: table\n    name: T\n    order: [file.name, Course, Rating, made, tags, formula.x]\nformulas:\n  x: '1'\n",
            None,
            None,
        );
        let edits: Vec<_> = o.columns.iter().map(|c| c.edit).collect();
        assert_eq!(
            edits,
            [
                None,
                Some("text"),
                Some("number"),
                Some("date"),
                Some("list"),
                None
            ]
        );
        assert_eq!(o.columns[1].key, "Course");
    }

    #[test]
    fn errors_are_reported() {
        let (_d, v) = recipes();
        let idx = v.index();
        let o = run(&idx, v.root(), "filters: 'file.nope(1)'\n", None, None);
        assert!(o.errors[0].contains("file.nope(1)"), "{:?}", o.errors);
        assert_eq!(o.total, 0);
        let o = run(&idx, v.root(), "views: [", None, None);
        assert!(o.errors[0].starts_with("The base is not valid YAML"));
        assert_eq!(
            properties_in(&idx, "Recipes")[..2],
            ["Course".to_string(), "Prep-time(min)".to_string()]
        );
    }

    #[test]
    fn durations_and_dates() {
        assert_eq!(parse_duration("1d"), Some((0, 86_400_000)));
        assert_eq!(parse_duration("2 weeks"), Some((0, 14 * 86_400_000)));
        assert_eq!(parse_duration("1M"), Some((1, 0)));
        assert_eq!(parse_duration("1y"), Some((12, 0)));
        assert_eq!(parse_duration("banana"), None);
        let d = NaiveDate::from_ymd_opt(2026, 1, 31)
            .unwrap()
            .and_time(NaiveTime::MIN);
        assert_eq!(
            add_dur(d, 1, 0).date(),
            NaiveDate::from_ymd_opt(2026, 2, 28).unwrap()
        );
        assert_eq!(natural("Order 9", "Order 10"), Ordering::Less);
    }
}
