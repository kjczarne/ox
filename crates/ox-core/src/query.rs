//! The `query` block: a Dataview-like query language over the index.
//!
//! ```text
//! TABLE due, file.folder AS "Folder"      -- or LIST [expr], or TASK
//! FROM #project AND "Projects" AND -[[Archive]]
//! WHERE !completed AND due <= this.date + dur(2 weeks)
//! SORT due ASC, file.name
//! GROUP BY file.folder
//! LIMIT 20
//! VIEW                                     -- optional: JavaScript that renders the result
//! ```
//!
//! Rows are notes (TABLE, LIST) or tasks (TASK). Fields: `file.*`, frontmatter keys, inline
//! `key:: value` fields, task fields (`text`, `status`, `completed`, `due`, …) and `this` (the
//! note the query is in; `this.date` is its daily-note or frontmatter date).

use crate::config::Config;
use crate::daily;
use crate::dates;
use crate::index::{FileEntry, FileKind, Index, link_name, parent};
use crate::links;
use crate::taskquery::TaskOut;
use crate::tasks::{ListItem, StatusType, status_of, urgency};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use regex::Regex;
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use serde_json::Value as Json;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Date(NaiveDateTime),
    /// Seconds.
    Dur(i64),
    Link {
        path: String,
        display: Option<String>,
    },
    List(Vec<Value>),
    Obj(BTreeMap<String, Value>),
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Value::Null => s.serialize_none(),
            Value::Bool(b) => s.serialize_bool(*b),
            Value::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    s.serialize_i64(*n as i64)
                } else {
                    s.serialize_f64(*n)
                }
            }
            Value::Str(v) => s.serialize_str(v),
            Value::Date(d) => {
                let mut m = s.serialize_map(Some(1))?;
                let text = if d.time() == chrono::NaiveTime::MIN {
                    d.format("%Y-%m-%d").to_string()
                } else {
                    d.format("%Y-%m-%dT%H:%M").to_string()
                };
                m.serialize_entry("$date", &text)?;
                m.end()
            }
            Value::Dur(secs) => {
                let mut m = s.serialize_map(Some(2))?;
                m.serialize_entry("$dur", &dur_text(*secs))?;
                m.serialize_entry("seconds", secs)?;
                m.end()
            }
            Value::Link { path, display } => {
                let mut m = s.serialize_map(Some(2))?;
                m.serialize_entry("$link", path)?;
                m.serialize_entry(
                    "display",
                    &display
                        .clone()
                        .unwrap_or_else(|| link_name(path).to_string()),
                )?;
                m.end()
            }
            Value::List(items) => {
                let mut seq = s.serialize_seq(Some(items.len()))?;
                for i in items {
                    seq.serialize_element(i)?;
                }
                seq.end()
            }
            Value::Obj(o) => {
                let mut m = s.serialize_map(Some(o.len()))?;
                for (k, v) in o {
                    m.serialize_entry(k, v)?;
                }
                m.end()
            }
        }
    }
}

fn dur_text(secs: i64) -> String {
    let days = secs / 86400;
    if secs % 86400 == 0 {
        if days % 7 == 0 && days != 0 {
            return format!(
                "{} week{}",
                days / 7,
                if days.abs() == 7 { "" } else { "s" }
            );
        }
        return format!("{days} day{}", if days.abs() == 1 { "" } else { "s" });
    }
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    format!("{h}h {m}m")
}

impl Value {
    fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(l) => !l.is_empty(),
            Value::Obj(o) => !o.is_empty(),
            _ => true,
        }
    }

    pub fn to_text(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Num(n) => {
                if n.fract() == 0.0 {
                    format!("{}", *n as i64)
                } else {
                    n.to_string()
                }
            }
            Value::Str(s) => s.clone(),
            Value::Date(d) => {
                if d.time() == chrono::NaiveTime::MIN {
                    d.format("%Y-%m-%d").to_string()
                } else {
                    d.format("%Y-%m-%d %H:%M").to_string()
                }
            }
            Value::Dur(s) => dur_text(*s),
            Value::Link { path, display } => display
                .clone()
                .unwrap_or_else(|| link_name(path).to_string()),
            Value::List(l) => l.iter().map(Value::to_text).collect::<Vec<_>>().join(", "),
            Value::Obj(_) => serde_json::to_string(self).unwrap_or_default(),
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Value::Null => 0,
            Value::Bool(_) => 1,
            Value::Num(_) => 2,
            Value::Dur(_) => 3,
            Value::Date(_) => 4,
            Value::Str(_) => 5,
            Value::Link { .. } => 6,
            Value::List(_) => 7,
            Value::Obj(_) => 8,
        }
    }

    /// Total order for sorting: nulls first, then by type, then by value.
    fn order(&self, other: &Value) -> Ordering {
        match (self, other) {
            (Value::Num(a), Value::Num(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
            (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
            (Value::Str(a), Value::Str(b)) => a.to_lowercase().cmp(&b.to_lowercase()),
            (Value::Date(a), Value::Date(b)) => a.cmp(b),
            (Value::Dur(a), Value::Dur(b)) => a.cmp(b),
            (Value::Link { path: a, .. }, Value::Link { path: b, .. }) => link_name(a)
                .to_lowercase()
                .cmp(&link_name(b).to_lowercase()),
            (Value::List(a), Value::List(b)) => {
                for (x, y) in a.iter().zip(b) {
                    let o = x.order(y);
                    if o != Ordering::Equal {
                        return o;
                    }
                }
                a.len().cmp(&b.len())
            }
            (a, b) => a.rank().cmp(&b.rank()),
        }
    }

    /// Comparison for <, <=, … : None when the values cannot be compared (e.g. with null).
    fn compare(&self, other: &Value) -> Option<Ordering> {
        match (self, other) {
            (Value::Null, _) | (_, Value::Null) => None,
            (Value::Date(_), Value::Str(s)) => parse_date_value(s).and_then(|d| self.compare(&d)),
            (Value::Str(s), Value::Date(_)) => parse_date_value(s).and_then(|d| d.compare(other)),
            (a, b) if a.rank() == b.rank() => Some(a.order(b)),
            _ => None,
        }
    }

    fn equals(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Link { path: a, .. }, Value::Link { path: b, .. }) => a == b,
            (Value::Link { path, .. }, Value::Str(s))
            | (Value::Str(s), Value::Link { path, .. }) => {
                link_name(path).eq_ignore_ascii_case(s) || path == s
            }
            (Value::Null, Value::Null) => true,
            (a, b) => a.compare(b) == Some(Ordering::Equal),
        }
    }
}

fn date_value(d: NaiveDate) -> Value {
    Value::Date(d.and_hms_opt(0, 0, 0).unwrap())
}

fn parse_date_value(s: &str) -> Option<Value> {
    let s = s.trim();
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(date_value(d));
    }
    for f in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok(d) = NaiveDateTime::parse_from_str(s, f) {
            return Some(Value::Date(d));
        }
    }
    None
}

/// "2 weeks", "3d", "1 month 2 days", "12h".
fn parse_duration(s: &str) -> Option<i64> {
    static PART: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"(?i)(-?\d+(?:\.\d+)?)\s*(years?|yrs?|y|months?|mo|weeks?|wks?|w|days?|d|hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)\b").unwrap()
    });
    let mut total = 0f64;
    let mut any = false;
    for cap in PART.captures_iter(s) {
        any = true;
        let n: f64 = cap[1].parse().ok()?;
        let unit = cap[2].to_lowercase();
        let secs = match unit.as_str() {
            u if u.starts_with('y') => 365.0 * 86400.0,
            u if u.starts_with("mo") => 30.0 * 86400.0,
            u if u.starts_with('w') => 7.0 * 86400.0,
            u if u.starts_with('d') => 86400.0,
            u if u.starts_with('h') => 3600.0,
            u if u.starts_with('m') => 60.0,
            _ => 1.0,
        };
        total += n * secs;
    }
    any.then_some(total as i64)
}

/// YAML/JSON frontmatter values become typed values (dates and links are recognised).
pub fn from_json(v: &Json) -> Value {
    match v {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => Value::Num(n.as_f64().unwrap_or(0.0)),
        Json::String(s) => from_text(s),
        Json::Array(a) => Value::List(a.iter().map(from_json).collect()),
        Json::Object(o) => Value::Obj(o.iter().map(|(k, v)| (k.clone(), from_json(v))).collect()),
    }
}

fn from_text(s: &str) -> Value {
    let t = s.trim();
    if let Some(d) = parse_date_value(t) {
        return d;
    }
    if let Some(inner) = t.strip_prefix("[[").and_then(|r| r.strip_suffix("]]")) {
        let (target, display) = match inner.split_once('|') {
            Some((a, b)) => (a, Some(b.to_string())),
            None => (inner, None),
        };
        return Value::Link {
            path: target.to_string(),
            display,
        };
    }
    Value::Str(s.to_string())
}

// ---------------------------------------------------------------------------------------------
// Lexer

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ident(String),
    Str(String),
    Num(f64),
    Link(String),
    Tag(String),
    Op(&'static str),
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            let mut s = String::new();
            i += 1;
            while i < c.len() && c[i] != ch {
                if c[i] == '\\' && i + 1 < c.len() {
                    i += 1;
                    s.push(match c[i] {
                        'n' => '\n',
                        't' => '\t',
                        x => x,
                    });
                } else {
                    s.push(c[i]);
                }
                i += 1;
            }
            if i >= c.len() {
                return Err("unterminated string".into());
            }
            i += 1;
            out.push(Tok::Str(s));
            continue;
        }
        if ch == '[' && c.get(i + 1) == Some(&'[') {
            let start = i + 2;
            let mut j = start;
            while j + 1 < c.len() && !(c[j] == ']' && c[j + 1] == ']') {
                j += 1;
            }
            if j + 1 >= c.len() {
                return Err("unterminated [[link]]".into());
            }
            out.push(Tok::Link(c[start..j].iter().collect()));
            i = j + 2;
            continue;
        }
        if ch == '#'
            && c.get(i + 1)
                .is_some_and(|n| n.is_alphanumeric() || *n == '_')
        {
            let start = i + 1;
            let mut j = start;
            while j < c.len() && (c[j].is_alphanumeric() || "_-/".contains(c[j])) {
                j += 1;
            }
            out.push(Tok::Tag(c[start..j].iter().collect()));
            i = j;
            continue;
        }
        if ch.is_ascii_digit() {
            let start = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            let s: String = c[start..i].iter().collect();
            out.push(Tok::Num(s.parse().map_err(|_| format!("bad number {s}"))?));
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let start = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Ident(c[start..i].iter().collect()));
            continue;
        }
        let two: String = c[i..(i + 2).min(c.len())].iter().collect();
        let op: Option<&'static str> = match two.as_str() {
            "!=" => Some("!="),
            "<=" => Some("<="),
            ">=" => Some(">="),
            "==" => Some("="),
            "&&" => Some("and"),
            "||" => Some("or"),
            _ => None,
        };
        if let Some(op) = op {
            out.push(Tok::Op(op));
            i += 2;
            continue;
        }
        let op: &'static str = match ch {
            '=' => "=",
            '<' => "<",
            '>' => ">",
            '+' => "+",
            '-' => "-",
            '*' => "*",
            '/' => "/",
            '%' => "%",
            '!' => "!",
            '(' => "(",
            ')' => ")",
            '[' => "[",
            ']' => "]",
            ',' => ",",
            '.' => ".",
            _ => return Err(format!("unexpected character '{ch}'")),
        };
        out.push(Tok::Op(op));
        i += 1;
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Parser

#[derive(Clone, Debug)]
enum Expr {
    Lit(Value),
    Field(String),
    Get(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    List(Vec<Expr>),
}

#[derive(Clone, Debug)]
enum Source {
    All,
    Tag(String),
    Folder(String),
    LinksTo(String),
    LinkedFrom(String),
    And(Box<Source>, Box<Source>),
    Or(Box<Source>, Box<Source>),
    Not(Box<Source>),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Table,
    List,
    Task,
}

struct Query {
    kind: Kind,
    without_id: bool,
    fields: Vec<(Expr, String)>,
    from: Source,
    wheres: Vec<Expr>,
    sorts: Vec<(Expr, bool)>,
    group: Option<Expr>,
    limit: Option<usize>,
}

const CLAUSES: [&str; 6] = ["FROM", "WHERE", "SORT", "GROUP", "LIMIT", "FLATTEN"];

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }
    fn is_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(s)) if s.eq_ignore_ascii_case(kw))
    }
    fn is_clause(&self) -> bool {
        CLAUSES.iter().any(|k| self.is_kw(k))
    }
    fn eat_op(&mut self, op: &str) -> bool {
        if self.peek() == Some(&Tok::Op(leak(op))) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn expect_op(&mut self, op: &str) -> Result<(), String> {
        if self.eat_op(op) {
            Ok(())
        } else {
            Err(format!("expected '{op}' near {:?}", self.peek()))
        }
    }

    fn expr(&mut self) -> Result<Expr, String> {
        self.or()
    }
    fn or(&mut self) -> Result<Expr, String> {
        let mut l = self.and()?;
        while self.is_kw("or") || self.peek() == Some(&Tok::Op("or")) {
            self.pos += 1;
            l = Expr::Binary("or", Box::new(l), Box::new(self.and()?));
        }
        Ok(l)
    }
    fn and(&mut self) -> Result<Expr, String> {
        let mut l = self.cmp()?;
        while self.is_kw("and") || self.peek() == Some(&Tok::Op("and")) {
            self.pos += 1;
            l = Expr::Binary("and", Box::new(l), Box::new(self.cmp()?));
        }
        Ok(l)
    }
    fn cmp(&mut self) -> Result<Expr, String> {
        let l = self.add()?;
        for op in ["=", "!=", "<=", ">=", "<", ">"] {
            if self.eat_op(op) {
                return Ok(Expr::Binary(leak(op), Box::new(l), Box::new(self.add()?)));
            }
        }
        Ok(l)
    }
    fn add(&mut self) -> Result<Expr, String> {
        let mut l = self.mul()?;
        loop {
            if self.eat_op("+") {
                l = Expr::Binary("+", Box::new(l), Box::new(self.mul()?));
            } else if self.eat_op("-") {
                l = Expr::Binary("-", Box::new(l), Box::new(self.mul()?));
            } else {
                return Ok(l);
            }
        }
    }
    fn mul(&mut self) -> Result<Expr, String> {
        let mut l = self.unary()?;
        loop {
            let op = if self.eat_op("*") {
                "*"
            } else if self.eat_op("/") {
                "/"
            } else if self.eat_op("%") {
                "%"
            } else {
                return Ok(l);
            };
            l = Expr::Binary(op, Box::new(l), Box::new(self.unary()?));
        }
    }
    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat_op("!")
            || self.is_kw("not") && {
                self.pos += 1;
                true
            }
        {
            return Ok(Expr::Unary("!", Box::new(self.unary()?)));
        }
        if self.eat_op("-") {
            return Ok(Expr::Unary("-", Box::new(self.unary()?)));
        }
        self.postfix()
    }
    fn postfix(&mut self) -> Result<Expr, String> {
        let mut e = self.primary()?;
        loop {
            if self.eat_op(".") {
                match self.next() {
                    Some(Tok::Ident(f)) => e = Expr::Get(Box::new(e), f),
                    t => return Err(format!("expected a field name after '.', found {t:?}")),
                }
            } else if self.eat_op("[") {
                let i = self.expr()?;
                self.expect_op("]")?;
                e = Expr::Index(Box::new(e), Box::new(i));
            } else {
                return Ok(e);
            }
        }
    }
    fn primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(Expr::Lit(Value::Num(n))),
            Some(Tok::Str(s)) => Ok(Expr::Lit(Value::Str(s))),
            Some(Tok::Link(l)) => {
                let (t, d) = match l.split_once('|') {
                    Some((a, b)) => (a.to_string(), Some(b.to_string())),
                    None => (l, None),
                };
                Ok(Expr::Call(
                    "__link".into(),
                    vec![
                        Expr::Lit(Value::Str(t)),
                        Expr::Lit(d.map(Value::Str).unwrap_or(Value::Null)),
                    ],
                ))
            }
            Some(Tok::Tag(t)) => Ok(Expr::Lit(Value::Str(format!("#{t}")))),
            Some(Tok::Op("(")) => {
                let e = self.expr()?;
                self.expect_op(")")?;
                Ok(e)
            }
            Some(Tok::Op("[")) => {
                let mut items = Vec::new();
                if !self.eat_op("]") {
                    loop {
                        items.push(self.expr()?);
                        if self.eat_op("]") {
                            break;
                        }
                        self.expect_op(",")?;
                    }
                }
                Ok(Expr::List(items))
            }
            Some(Tok::Ident(id)) => {
                match id.to_lowercase().as_str() {
                    "true" => return Ok(Expr::Lit(Value::Bool(true))),
                    "false" => return Ok(Expr::Lit(Value::Bool(false))),
                    "null" => return Ok(Expr::Lit(Value::Null)),
                    _ => {}
                }
                if self.eat_op("(") {
                    let name = id.to_lowercase();
                    // date(today), dur(2 weeks): bare words as one string argument.
                    if (name == "date" || name == "dur")
                        && !matches!(self.peek(), Some(Tok::Str(_)))
                    {
                        let start = self.pos;
                        let mut depth = 0;
                        while let Some(t) = self.peek() {
                            if *t == Tok::Op("(") {
                                depth += 1;
                            }
                            if *t == Tok::Op(")") {
                                if depth == 0 {
                                    break;
                                }
                                depth -= 1;
                            }
                            self.pos += 1;
                        }
                        let words = self.toks[start..self.pos].to_vec();
                        self.expect_op(")")?;
                        let simple = words
                            .iter()
                            .all(|t| matches!(t, Tok::Ident(_) | Tok::Num(_) | Tok::Op("-")));
                        if simple
                            && !words.is_empty()
                            && !(words.len() == 1
                                && matches!(&words[0], Tok::Ident(s) if !is_date_word(s)))
                        {
                            let text = words_text(&words);
                            return Ok(Expr::Call(name, vec![Expr::Lit(Value::Str(text))]));
                        }
                        let mut sub = Parser {
                            toks: words,
                            pos: 0,
                        };
                        let arg = sub.expr()?;
                        return Ok(Expr::Call(name, vec![arg]));
                    }
                    let mut args = Vec::new();
                    if !self.eat_op(")") {
                        loop {
                            args.push(self.expr()?);
                            if self.eat_op(")") {
                                break;
                            }
                            self.expect_op(",")?;
                        }
                    }
                    return Ok(Expr::Call(name, args));
                }
                Ok(Expr::Field(id))
            }
            t => Err(format!("unexpected {t:?}")),
        }
    }

    fn source(&mut self) -> Result<Source, String> {
        let mut l = self.source_and()?;
        while self.is_kw("or") {
            self.pos += 1;
            l = Source::Or(Box::new(l), Box::new(self.source_and()?));
        }
        Ok(l)
    }
    fn source_and(&mut self) -> Result<Source, String> {
        let mut l = self.source_term()?;
        while self.is_kw("and") {
            self.pos += 1;
            l = Source::And(Box::new(l), Box::new(self.source_term()?));
        }
        Ok(l)
    }
    fn source_term(&mut self) -> Result<Source, String> {
        if self.eat_op("-") || self.eat_op("!") {
            return Ok(Source::Not(Box::new(self.source_term()?)));
        }
        match self.next() {
            Some(Tok::Tag(t)) => Ok(Source::Tag(t)),
            Some(Tok::Str(f)) => Ok(Source::Folder(f.trim_end_matches('/').to_string())),
            Some(Tok::Link(l)) => Ok(Source::LinksTo(
                l.split('|').next().unwrap_or("").to_string(),
            )),
            Some(Tok::Ident(f)) if f.eq_ignore_ascii_case("outgoing") => {
                self.expect_op("(")?;
                let t = match self.next() {
                    Some(Tok::Link(l)) => l,
                    t => return Err(format!("outgoing() takes a [[link]], found {t:?}")),
                };
                self.expect_op(")")?;
                Ok(Source::LinkedFrom(t))
            }
            Some(Tok::Op("(")) => {
                let s = self.source()?;
                self.expect_op(")")?;
                Ok(s)
            }
            t => Err(format!(
                "FROM expects #tag, \"folder\" or [[note]], found {t:?}"
            )),
        }
    }
}

fn leak(s: &str) -> &'static str {
    for op in [
        "=", "!=", "<=", ">=", "<", ">", "+", "-", "*", "/", "%", "!", "(", ")", "[", "]", ",",
        ".", "and", "or",
    ] {
        if op == s {
            return op;
        }
    }
    "?"
}

fn is_date_word(s: &str) -> bool {
    matches!(
        s.to_lowercase().as_str(),
        "today" | "now" | "tomorrow" | "yesterday" | "sow" | "eow" | "som" | "eom" | "soy" | "eoy"
    )
}

fn words_text(toks: &[Tok]) -> String {
    let mut out = String::new();
    for t in toks {
        match t {
            Tok::Ident(s) => {
                if !out.is_empty() && !out.ends_with('-') {
                    out.push(' ');
                }
                out.push_str(s);
            }
            Tok::Num(n) => {
                if !out.is_empty() && !out.ends_with('-') {
                    out.push(' ');
                }
                out.push_str(&n.to_string());
            }
            Tok::Op("-") => out.push('-'),
            _ => {}
        }
    }
    // Rejoin dates the lexer split: "2026 -11 -26" → "2026-11-26".
    let re = Regex::new(r"^(\d{4}) ?-(\d{1,2}) ?-(\d{1,2})$").unwrap();
    if let Some(c) = re.captures(&out) {
        return format!("{}-{:0>2}-{:0>2}", &c[1], &c[2], &c[3]);
    }
    out
}

fn parse(src: &str) -> Result<(Query, Option<String>), String> {
    // VIEW section: everything after a line that is just "VIEW".
    let mut body = String::new();
    let mut view: Option<String> = None;
    for line in src.lines() {
        if let Some(v) = view.as_mut() {
            v.push_str(line);
            v.push('\n');
        } else if line.trim().eq_ignore_ascii_case("view") {
            view = Some(String::new());
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    let mut p = Parser {
        toks: lex(&body)?,
        pos: 0,
    };
    let kind = match p.next() {
        Some(Tok::Ident(k)) if k.eq_ignore_ascii_case("table") => Kind::Table,
        Some(Tok::Ident(k)) if k.eq_ignore_ascii_case("list") => Kind::List,
        Some(Tok::Ident(k)) if k.eq_ignore_ascii_case("task") => Kind::Task,
        t => {
            return Err(format!(
                "a query starts with TABLE, LIST or TASK, found {t:?}"
            ));
        }
    };
    let mut q = Query {
        kind,
        without_id: false,
        fields: vec![],
        from: Source::All,
        wheres: vec![],
        sorts: vec![],
        group: None,
        limit: None,
    };
    if kind == Kind::Table && p.is_kw("without") {
        p.pos += 1;
        if !p.is_kw("id") {
            return Err("expected WITHOUT ID".into());
        }
        p.pos += 1;
        q.without_id = true;
    }
    if kind != Kind::Task {
        while p.peek().is_some() && !p.is_clause() {
            let start = p.pos;
            let e = p.expr()?;
            let mut name = expr_name(&p.toks[start..p.pos]);
            if p.is_kw("as") {
                p.pos += 1;
                name = match p.next() {
                    Some(Tok::Str(s)) | Some(Tok::Ident(s)) => s,
                    t => return Err(format!("expected a name after AS, found {t:?}")),
                };
            }
            q.fields.push((e, name));
            if !p.eat_op(",") {
                break;
            }
        }
    }
    while let Some(t) = p.peek().cloned() {
        let Tok::Ident(kw) = t else {
            return Err(format!(
                "expected FROM, WHERE, SORT, GROUP BY or LIMIT, found {t:?}"
            ));
        };
        p.pos += 1;
        match kw.to_uppercase().as_str() {
            "FROM" => q.from = p.source()?,
            "WHERE" => q.wheres.push(p.expr()?),
            "SORT" => loop {
                let e = p.expr()?;
                let mut desc = false;
                if let Some(Tok::Ident(d)) = p.peek() {
                    match d.to_uppercase().as_str() {
                        "DESC" | "DESCENDING" => {
                            desc = true;
                            p.pos += 1;
                        }
                        "ASC" | "ASCENDING" => p.pos += 1,
                        _ => {}
                    }
                }
                q.sorts.push((e, desc));
                if !p.eat_op(",") {
                    break;
                }
            },
            "GROUP" => {
                if !p.is_kw("by") {
                    return Err("expected GROUP BY".into());
                }
                p.pos += 1;
                q.group = Some(p.expr()?);
            }
            "LIMIT" => match p.next() {
                Some(Tok::Num(n)) => q.limit = Some(n as usize),
                t => return Err(format!("LIMIT takes a number, found {t:?}")),
            },
            "FLATTEN" => return Err("FLATTEN is not supported".into()),
            other => return Err(format!("unexpected {other}")),
        }
    }
    Ok((q, view))
}

fn expr_name(toks: &[Tok]) -> String {
    let mut s = String::new();
    for t in toks {
        match t {
            Tok::Ident(i) => s.push_str(i),
            Tok::Str(x) => s.push_str(&format!("\"{x}\"")),
            Tok::Num(n) => s.push_str(&n.to_string()),
            Tok::Link(l) => s.push_str(&format!("[[{l}]]")),
            Tok::Tag(t) => s.push_str(&format!("#{t}")),
            Tok::Op(o) => {
                if [".", "(", ")", "[", "]"].contains(o) {
                    s.push_str(o)
                } else {
                    s.push_str(&format!(" {o} "))
                }
            }
        }
    }
    s
}

// ---------------------------------------------------------------------------------------------
// Evaluation

pub struct Ctx<'a> {
    pub index: &'a Index,
    pub cfg: &'a Config,
    pub today: NaiveDate,
    pub now: NaiveDateTime,
    pub this_path: Option<&'a str>,
}

struct Graph {
    inlinks: HashMap<String, Vec<String>>,
}

enum Row<'a> {
    Note(&'a FileEntry),
    Task(&'a FileEntry, &'a ListItem),
}

struct Env<'a> {
    ctx: &'a Ctx<'a>,
    graph: Option<Graph>,
}

fn file_day(cfg: &Config, path: &str) -> Option<NaiveDate> {
    if let Some(d) = daily::date_of(&cfg.daily, path) {
        return Some(d);
    }
    static DAY: std::sync::LazyLock<Regex> =
        std::sync::LazyLock::new(|| Regex::new(r"(\d{4}-\d{2}-\d{2})").unwrap());
    DAY.captures(link_name(path))
        .and_then(|c| NaiveDate::parse_from_str(&c[1], "%Y-%m-%d").ok())
}

fn frontmatter_get(e: &FileEntry, key: &str) -> Option<Value> {
    let note = e.note.as_deref()?;
    if let Some(Json::Object(fm)) = &note.frontmatter {
        let norm = |k: &str| k.to_lowercase().replace([' ', '_'], "-");
        if let Some((_, v)) = fm.iter().find(|(k, _)| norm(k) == norm(key)) {
            return Some(from_json(v));
        }
    }
    note.fields
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| from_text(v))
}

impl<'a> Env<'a> {
    fn inlinks(&mut self, path: &str) -> Vec<Value> {
        if self.graph.is_none() {
            let mut inlinks: HashMap<String, Vec<String>> = HashMap::new();
            for (src, e) in &self.ctx.index.files {
                if let Some(n) = &e.note {
                    let cited = n
                        .cites
                        .iter()
                        .filter_map(|c| self.ctx.index.resolve_cite(&c.key, src));
                    for t in n
                        .links
                        .iter()
                        .filter_map(|l| links::resolve_link(self.ctx.index, l, src))
                        .chain(cited)
                    {
                        let v = inlinks.entry(t).or_default();
                        if !v.contains(src) {
                            v.push(src.clone());
                        }
                    }
                }
            }
            self.graph = Some(Graph { inlinks });
        }
        self.graph
            .as_ref()
            .unwrap()
            .inlinks
            .get(path)
            .map(|v| {
                v.iter()
                    .map(|p| Value::Link {
                        path: p.clone(),
                        display: None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn file_obj(&mut self, e: &FileEntry) -> Value {
        let note = e.note.as_deref();
        let mut m = BTreeMap::new();
        m.insert("name".into(), Value::Str(link_name(&e.path).to_string()));
        m.insert("path".into(), Value::Str(e.path.clone()));
        m.insert("folder".into(), Value::Str(parent(&e.path).to_string()));
        m.insert(
            "ext".into(),
            Value::Str(
                e.path
                    .rsplit_once('.')
                    .map(|(_, x)| x.to_string())
                    .unwrap_or_default(),
            ),
        );
        m.insert(
            "link".into(),
            Value::Link {
                path: e.path.clone(),
                display: None,
            },
        );
        m.insert("size".into(), Value::Num(e.size as f64));
        let mtime = chrono::DateTime::from_timestamp_millis(e.mtime_ms)
            .map(|t| t.with_timezone(&chrono::Local).naive_local());
        m.insert(
            "mtime".into(),
            mtime.map(Value::Date).unwrap_or(Value::Null),
        );
        m.insert(
            "day".into(),
            file_day(self.ctx.cfg, &e.path)
                .map(date_value)
                .unwrap_or(Value::Null),
        );
        m.insert(
            "kind".into(),
            Value::Str(if e.kind == FileKind::Html {
                "html".into()
            } else {
                "markdown".into()
            }),
        );
        if let Some(n) = note {
            m.insert(
                "tags".into(),
                Value::List(n.tags.iter().map(|t| Value::Str(format!("#{t}"))).collect()),
            );
            m.insert(
                "aliases".into(),
                Value::List(n.aliases.iter().map(|a| Value::Str(a.clone())).collect()),
            );
            let mut out: Vec<Value> = Vec::new();
            for l in &n.links {
                if let Some(t) = links::resolve_link(self.ctx.index, l, &e.path) {
                    let v = Value::Link {
                        path: t,
                        display: None,
                    };
                    if !out.contains(&v) {
                        out.push(v);
                    }
                }
            }
            m.insert("outlinks".into(), Value::List(out));
            m.insert(
                "frontmatter".into(),
                n.frontmatter
                    .as_ref()
                    .map(from_json)
                    .unwrap_or(Value::Obj(BTreeMap::new())),
            );
            let tasks = n.items.iter().filter(|i| i.task.is_some()).count();
            m.insert("tasks".into(), Value::Num(tasks as f64));
        }
        m.insert("inlinks".into(), Value::List(self.inlinks(&e.path)));
        Value::Obj(m)
    }

    fn note_field(&mut self, e: &FileEntry, name: &str) -> Value {
        match name {
            "file" => self.file_obj(e),
            "date" => frontmatter_get(e, "date")
                .or_else(|| file_day(self.ctx.cfg, &e.path).map(date_value))
                .unwrap_or(Value::Null),
            _ => frontmatter_get(e, name).unwrap_or(Value::Null),
        }
    }

    fn task_field(&mut self, e: &FileEntry, item: &ListItem, name: &str) -> Value {
        let t = item.task.as_ref().unwrap();
        let (st, sname, _) = status_of(&self.ctx.cfg.tasks, t.status);
        let d = |o: Option<NaiveDate>| o.map(date_value).unwrap_or(Value::Null);
        match name {
            "text" => Value::Str(item.text.clone()),
            "description" => Value::Str(t.description.clone()),
            "status" => Value::Str(t.status.to_string()),
            "statustype" | "status_type" => Value::Str(st.name().into()),
            "statusname" | "status_name" => Value::Str(sname),
            "completed" | "fullycompleted" => Value::Bool(st == StatusType::Done),
            "checked" | "done_" => Value::Bool(st.is_done()),
            "due" => d(t.due),
            "scheduled" => d(t.scheduled),
            "start" => d(t.start),
            "created" => d(t.created),
            "completion" | "done" => d(t.done),
            "cancelled" => d(t.cancelled),
            "priority" => Value::Str(t.priority.name().into()),
            "recurrence" | "repeat" => t.recurrence.clone().map(Value::Str).unwrap_or(Value::Null),
            "tags" => Value::List(t.tags.iter().map(|x| Value::Str(format!("#{x}"))).collect()),
            "line" => Value::Num(item.line as f64),
            "path" => Value::Str(e.path.clone()),
            "section" | "heading" => item.heading.clone().map(Value::Str).unwrap_or(Value::Null),
            "urgency" => Value::Num(urgency(t, self.ctx.today)),
            "link" => Value::Link {
                path: e.path.clone(),
                display: None,
            },
            _ => {
                // [key:: value] fields on the task, then the note's fields.
                static DV: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
                    Regex::new(r"[\[(]([A-Za-z][\w-]*)::\s*([^\])]*?)\s*[\])]").unwrap()
                });
                for c in DV.captures_iter(&item.text) {
                    if c[1].eq_ignore_ascii_case(name) {
                        return from_text(&c[2]);
                    }
                }
                self.note_field(e, name)
            }
        }
    }

    fn field(&mut self, row: &Row, name: &str) -> Value {
        if name == "this" {
            return self.this_obj();
        }
        match row {
            Row::Note(e) => self.note_field(e, name),
            Row::Task(e, item) => self.task_field(e, item, &name.to_lowercase()),
        }
    }

    fn this_obj(&mut self) -> Value {
        let Some(path) = self.ctx.this_path else {
            return Value::Null;
        };
        let Some(e) = self.ctx.index.get(path) else {
            return Value::Null;
        };
        let mut m = BTreeMap::new();
        m.insert("file".into(), self.file_obj(e));
        m.insert("date".into(), self.note_field(e, "date"));
        if let Some(Json::Object(fm)) = e.note.as_ref().and_then(|n| n.frontmatter.clone()) {
            for (k, v) in fm {
                m.entry(k).or_insert_with(|| from_json(&v));
            }
        }
        Value::Obj(m)
    }

    fn eval(&mut self, e: &Expr, row: &Row) -> Result<Value, String> {
        Ok(match e {
            Expr::Lit(v) => v.clone(),
            Expr::Field(name) => self.field(row, name),
            Expr::Get(obj, f) => {
                let o = self.eval(obj, row)?;
                get_member(&o, f, self)
            }
            Expr::Index(obj, i) => {
                let o = self.eval(obj, row)?;
                let i = self.eval(i, row)?;
                match (&o, &i) {
                    (Value::List(l), Value::Num(n)) => {
                        l.get(*n as usize).cloned().unwrap_or(Value::Null)
                    }
                    (_, Value::Str(k)) => get_member(&o, k, self),
                    _ => Value::Null,
                }
            }
            Expr::List(items) => Value::List(
                items
                    .iter()
                    .map(|x| self.eval(x, row))
                    .collect::<Result<_, _>>()?,
            ),
            Expr::Unary(op, x) => {
                let v = self.eval(x, row)?;
                match *op {
                    "!" => Value::Bool(!v.truthy()),
                    _ => match v {
                        Value::Num(n) => Value::Num(-n),
                        Value::Dur(s) => Value::Dur(-s),
                        _ => Value::Null,
                    },
                }
            }
            Expr::Binary(op, a, b) => {
                if *op == "and" {
                    return Ok(Value::Bool(
                        self.eval(a, row)?.truthy() && self.eval(b, row)?.truthy(),
                    ));
                }
                if *op == "or" {
                    return Ok(Value::Bool(
                        self.eval(a, row)?.truthy() || self.eval(b, row)?.truthy(),
                    ));
                }
                let x = self.eval(a, row)?;
                let y = self.eval(b, row)?;
                binary(op, &x, &y)
            }
            Expr::Call(name, args) => {
                let vals: Vec<Value> = args
                    .iter()
                    .map(|a| self.eval(a, row))
                    .collect::<Result<_, _>>()?;
                call(name, &vals, self)?
            }
        })
    }
}

fn get_member(o: &Value, f: &str, env: &mut Env) -> Value {
    match o {
        Value::Obj(m) => m
            .get(f)
            .or_else(|| {
                m.iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(f))
                    .map(|(_, v)| v)
            })
            .cloned()
            .unwrap_or(Value::Null),
        Value::Date(d) => match f {
            "year" => Value::Num(d.year() as f64),
            "month" => Value::Num(d.month() as f64),
            "day" => Value::Num(d.day() as f64),
            "weekday" => Value::Num(d.weekday().number_from_monday() as f64),
            "week" => Value::Num(d.iso_week().week() as f64),
            _ => Value::Null,
        },
        Value::Link { path, .. } => {
            let path = env
                .ctx
                .index
                .resolve(path, env.ctx.this_path.unwrap_or(""))
                .unwrap_or_else(|| path.clone());
            match env.ctx.index.get(&path) {
                Some(e) => {
                    if f == "file" {
                        env.file_obj(e)
                    } else {
                        env.note_field(e, f)
                    }
                }
                None => Value::Null,
            }
        }
        Value::List(l) => Value::List(l.iter().map(|x| get_member(x, f, env)).collect()),
        _ => Value::Null,
    }
}

fn binary(op: &str, x: &Value, y: &Value) -> Value {
    use Value::*;
    match op {
        "=" => Bool(x.equals(y)),
        "!=" => Bool(!x.equals(y)),
        "<" => Bool(x.compare(y) == Some(Ordering::Less)),
        "<=" => Bool(matches!(
            x.compare(y),
            Some(Ordering::Less | Ordering::Equal)
        )),
        ">" => Bool(x.compare(y) == Some(Ordering::Greater)),
        ">=" => Bool(matches!(
            x.compare(y),
            Some(Ordering::Greater | Ordering::Equal)
        )),
        "+" => match (x, y) {
            (Num(a), Num(b)) => Num(a + b),
            (Date(d), Dur(s)) | (Dur(s), Date(d)) => Date(*d + Duration::seconds(*s)),
            (Dur(a), Dur(b)) => Dur(a + b),
            (Str(a), b) => Str(format!("{a}{}", b.to_text())),
            (a, Str(b)) => Str(format!("{}{b}", a.to_text())),
            (List(a), List(b)) => List(a.iter().chain(b).cloned().collect()),
            _ => Null,
        },
        "-" => match (x, y) {
            (Num(a), Num(b)) => Num(a - b),
            (Date(d), Dur(s)) => Date(*d - Duration::seconds(*s)),
            (Date(a), Date(b)) => Dur((*a - *b).num_seconds()),
            (Dur(a), Dur(b)) => Dur(a - b),
            _ => Null,
        },
        "*" => match (x, y) {
            (Num(a), Num(b)) => Num(a * b),
            (Dur(s), Num(n)) | (Num(n), Dur(s)) => Dur((*s as f64 * n) as i64),
            _ => Null,
        },
        "/" => match (x, y) {
            (Num(a), Num(b)) if *b != 0.0 => Num(a / b),
            (Dur(s), Num(n)) if *n != 0.0 => Dur((*s as f64 / n) as i64),
            (Dur(a), Dur(b)) if *b != 0 => Num(*a as f64 / *b as f64),
            _ => Null,
        },
        "%" => match (x, y) {
            (Num(a), Num(b)) if *b != 0.0 => Num(a % b),
            _ => Null,
        },
        _ => Null,
    }
}

fn str_arg(v: &Value) -> String {
    v.to_text()
}

fn call(name: &str, a: &[Value], env: &mut Env) -> Result<Value, String> {
    use Value::*;
    let arg = |i: usize| a.get(i).cloned().unwrap_or(Null);
    let today = env.ctx.today;
    Ok(match name {
        "__link" => {
            let target = str_arg(&arg(0));
            let path = env
                .ctx
                .index
                .resolve(&target, env.ctx.this_path.unwrap_or(""))
                .unwrap_or(target);
            Link {
                path,
                display: match arg(1) {
                    Str(s) => Some(s),
                    _ => None,
                },
            }
        }
        "link" => {
            let target = str_arg(&arg(0));
            let path = env
                .ctx
                .index
                .resolve(&target, env.ctx.this_path.unwrap_or(""))
                .unwrap_or(target);
            Link {
                path,
                display: match arg(1) {
                    Null => None,
                    v => Some(v.to_text()),
                },
            }
        }
        "date" => match arg(0) {
            Date(d) => Date(d),
            Link { path, .. } => env
                .ctx
                .index
                .get(&path)
                .map(|e| env.note_field(e, "date"))
                .unwrap_or(Null),
            v => {
                let s = str_arg(&v).to_lowercase();
                let d = match s.trim() {
                    "today" => Some(today),
                    "tomorrow" => today.succ_opt(),
                    "yesterday" => today.pred_opt(),
                    "now" => return Ok(Date(env.ctx.now)),
                    "sow" => {
                        Some(today - Duration::days(today.weekday().num_days_from_monday() as i64))
                    }
                    "eow" => Some(
                        today + Duration::days(6 - today.weekday().num_days_from_monday() as i64),
                    ),
                    "som" => NaiveDate::from_ymd_opt(today.year(), today.month(), 1),
                    "eom" => NaiveDate::from_ymd_opt(today.year(), today.month(), 1)
                        .and_then(|d| d.checked_add_months(chrono::Months::new(1)))
                        .and_then(|d| d.pred_opt()),
                    "soy" => NaiveDate::from_ymd_opt(today.year(), 1, 1),
                    "eoy" => NaiveDate::from_ymd_opt(today.year(), 12, 31),
                    _ => None,
                };
                match d {
                    Some(d) => date_value(d),
                    None => parse_date_value(&s).unwrap_or(Null),
                }
            }
        },
        "dur" => match arg(0) {
            Dur(s) => Dur(s),
            v => parse_duration(&str_arg(&v)).map(Dur).unwrap_or(Null),
        },
        "number" => match arg(0) {
            Num(n) => Num(n),
            v => str_arg(&v).trim().parse().map(Num).unwrap_or(Null),
        },
        "string" => Str(arg(0).to_text()),
        "length" => match arg(0) {
            List(l) => Num(l.len() as f64),
            Str(s) => Num(s.chars().count() as f64),
            Obj(o) => Num(o.len() as f64),
            Null => Num(0.0),
            _ => Num(1.0),
        },
        "contains" | "icontains" | "econtains" => {
            let ci = name == "icontains";
            let needle = arg(1);
            Bool(match arg(0) {
                List(l) => l.iter().any(|x| match (x, &needle) {
                    (Str(a), Str(b)) if name != "econtains" => {
                        if ci {
                            a.to_lowercase().contains(&b.to_lowercase())
                        } else {
                            a.contains(b.as_str())
                        }
                    }
                    _ => x.equals(&needle),
                }),
                Str(s) => {
                    let n = needle.to_text();
                    if ci {
                        s.to_lowercase().contains(&n.to_lowercase())
                    } else {
                        s.contains(&n)
                    }
                }
                Obj(o) => o.contains_key(&needle.to_text()),
                Link { path, .. } => path.contains(&needle.to_text()),
                _ => false,
            })
        }
        "startswith" => Bool(arg(0).to_text().starts_with(&arg(1).to_text())),
        "endswith" => Bool(arg(0).to_text().ends_with(&arg(1).to_text())),
        "lower" => Str(arg(0).to_text().to_lowercase()),
        "upper" => Str(arg(0).to_text().to_uppercase()),
        "default" => match arg(0) {
            Null => arg(1),
            v => v,
        },
        "choice" => {
            if arg(0).truthy() {
                arg(1)
            } else {
                arg(2)
            }
        }
        "nonnull" => match arg(0) {
            List(l) => List(l.into_iter().filter(|x| *x != Null).collect()),
            v => v,
        },
        "regextest" | "regexmatch" => {
            let re = Regex::new(&arg(0).to_text()).map_err(|e| e.to_string())?;
            let s = arg(1).to_text();
            Bool(if name == "regexmatch" {
                re.find(&s)
                    .is_some_and(|m| m.start() == 0 && m.end() == s.len())
            } else {
                re.is_match(&s)
            })
        }
        "replace" => Str(arg(0)
            .to_text()
            .replace(&arg(1).to_text(), &arg(2).to_text())),
        "split" => List(
            arg(0)
                .to_text()
                .split(&arg(1).to_text())
                .map(|s| Str(s.to_string()))
                .collect(),
        ),
        "join" => match arg(0) {
            List(l) => Str(l
                .iter()
                .map(Value::to_text)
                .collect::<Vec<_>>()
                .join(&match arg(1) {
                    Null => ", ".into(),
                    v => v.to_text(),
                })),
            v => Str(v.to_text()),
        },
        "list" | "array" => List(a.to_vec()),
        "round" => match arg(0) {
            Num(n) => {
                let p = match arg(1) {
                    Num(p) => p as i32,
                    _ => 0,
                };
                let f = 10f64.powi(p);
                Num((n * f).round() / f)
            }
            v => v,
        },
        "min" | "max" => {
            let items: Vec<Value> = if a.len() == 1 {
                match arg(0) {
                    List(l) => l,
                    v => vec![v],
                }
            } else {
                a.to_vec()
            };
            let mut items: Vec<Value> = items.into_iter().filter(|x| *x != Null).collect();
            items.sort_by(|x, y| x.order(y));
            (if name == "min" {
                items.first()
            } else {
                items.last()
            })
            .cloned()
            .unwrap_or(Null)
        }
        "sum" => match arg(0) {
            List(l) => Num(l
                .iter()
                .filter_map(|x| if let Num(n) = x { Some(*n) } else { None })
                .sum()),
            v => v,
        },
        "sort" => match arg(0) {
            List(mut l) => {
                l.sort_by(|x, y| x.order(y));
                List(l)
            }
            v => v,
        },
        "reverse" => match arg(0) {
            List(mut l) => {
                l.reverse();
                List(l)
            }
            v => v,
        },
        "flat" => match arg(0) {
            List(l) => List(
                l.into_iter()
                    .flat_map(|x| if let List(i) = x { i } else { vec![x] })
                    .collect(),
            ),
            v => v,
        },
        "typeof" => Str(match arg(0) {
            Null => "null",
            Bool(_) => "boolean",
            Num(_) => "number",
            Str(_) => "string",
            Date(_) => "date",
            Dur(_) => "duration",
            Link { .. } => "link",
            List(_) => "array",
            Obj(_) => "object",
        }
        .into()),
        "dateformat" => match arg(0) {
            Date(d) => Str(dates::format(d, &luxon_to_moment(&arg(1).to_text()))),
            v => v,
        },
        "striptime" => match arg(0) {
            Date(d) => date_value(d.date()),
            v => v,
        },
        "meta" => arg(0),
        other => return Err(format!("unknown function {other}()")),
    })
}

/// Luxon tokens (Dataview's dateformat) to Moment tokens (Ox's formatter).
fn luxon_to_moment(f: &str) -> String {
    f.replace("yyyy", "YYYY")
        .replace("yy", "YY")
        .replace("dd", "DD")
        .replace("EEEE", "dddd")
        .replace("EEE", "ddd")
        .replace("LLLL", "MMMM")
        .replace("LLL", "MMM")
}

fn in_source(env: &mut Env, s: &Source, e: &FileEntry) -> bool {
    match s {
        Source::All => true,
        Source::Tag(t) => {
            let t = t.to_lowercase();
            e.note.as_ref().is_some_and(|n| {
                n.tags.iter().any(|x| {
                    let x = x.to_lowercase();
                    x == t || x.starts_with(&format!("{t}/"))
                })
            })
        }
        Source::Folder(f) => {
            f.is_empty()
                || e.path == *f
                || e.path.starts_with(&format!("{f}/"))
                || e.path.strip_suffix(".md") == Some(f)
        }
        Source::LinksTo(target) => {
            let from = env.ctx.this_path.unwrap_or("");
            let Some(t) = env.ctx.index.resolve(target, from) else {
                return false;
            };
            e.note.as_ref().is_some_and(|n| {
                n.links.iter().any(|l| {
                    links::resolve_link(env.ctx.index, l, &e.path).as_deref() == Some(t.as_str())
                }) || n.cites.iter().any(|c| {
                    env.ctx.index.resolve_cite(&c.key, &e.path).as_deref() == Some(t.as_str())
                })
            })
        }
        Source::LinkedFrom(src) => {
            let from = env.ctx.this_path.unwrap_or("");
            let Some(s) = env.ctx.index.resolve(src, from) else {
                return false;
            };
            let Some(se) = env.ctx.index.get(&s) else {
                return false;
            };
            se.note.as_ref().is_some_and(|n| {
                n.links.iter().any(|l| {
                    links::resolve_link(env.ctx.index, l, &s).as_deref() == Some(e.path.as_str())
                })
            })
        }
        Source::And(a, b) => in_source(env, a, e) && in_source(env, b, e),
        Source::Or(a, b) => in_source(env, a, e) || in_source(env, b, e),
        Source::Not(a) => !in_source(env, a, e),
    }
}

#[derive(Serialize, Debug)]
pub struct OutRow {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub cells: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<TaskOut>,
}

#[derive(Serialize, Debug)]
pub struct OutGroup {
    pub key: Option<Value>,
    pub rows: Vec<OutRow>,
}

#[derive(Serialize, Debug)]
pub struct Output {
    pub kind: Option<Kind>,
    pub columns: Vec<String>,
    pub groups: Vec<OutGroup>,
    pub count: usize,
    pub errors: Vec<String>,
    pub view: Option<String>,
    /// The query note as a value (for view scripts).
    pub this: Value,
}

fn task_out(cfg: &Config, today: NaiveDate, e: &FileEntry, item: &ListItem) -> TaskOut {
    let t = item.task.clone().unwrap_or_default();
    let (st, sname, _) = status_of(&cfg.tasks, t.status);
    TaskOut {
        path: e.path.clone(),
        line: item.line,
        raw: item.raw.clone(),
        status: t.status.to_string(),
        status_type: st,
        status_name: sname,
        urgency: urgency(&t, today),
        task: t,
        heading: item.heading.clone(),
        children: vec![],
        hours: None,
        source: None,
        item: None,
    }
}

pub fn run(src: &str, ctx: &Ctx) -> Output {
    let mut out = Output {
        kind: None,
        columns: vec![],
        groups: vec![],
        count: 0,
        errors: vec![],
        view: None,
        this: Value::Null,
    };
    let (q, view) = match parse(src) {
        Ok(x) => x,
        Err(e) => {
            out.errors.push(e);
            return out;
        }
    };
    out.kind = Some(q.kind);
    out.view = view;
    let mut env = Env { ctx, graph: None };
    out.this = env.this_obj();
    let entries: Vec<&FileEntry> = ctx
        .index
        .files
        .values()
        .filter(|e| e.kind.is_note())
        .collect();
    let mut rows: Vec<Row> = Vec::new();
    for e in entries {
        if !in_source(&mut env, &q.from, e) {
            continue;
        }
        match q.kind {
            Kind::Task => {
                if let Some(n) = &e.note {
                    for item in n.items.iter().filter(|i| i.task.is_some()) {
                        rows.push(Row::Task(e, item));
                    }
                }
            }
            _ => rows.push(Row::Note(e)),
        }
    }
    let mut kept = Vec::new();
    for r in rows {
        let mut ok = true;
        for w in &q.wheres {
            match env.eval(w, &r) {
                Ok(v) => {
                    if !v.truthy() {
                        ok = false;
                        break;
                    }
                }
                Err(e) => {
                    out.errors.push(e);
                    return out;
                }
            }
        }
        if ok {
            kept.push(r);
        }
    }
    // Sort.
    let mut keyed: Vec<(Vec<Value>, Row)> = Vec::new();
    for r in kept {
        let mut keys = Vec::new();
        for (e, _) in &q.sorts {
            match env.eval(e, &r) {
                Ok(v) => keys.push(v),
                Err(err) => {
                    out.errors.push(err);
                    return out;
                }
            }
        }
        keyed.push((keys, r));
    }
    keyed.sort_by(|(a, ra), (b, rb)| {
        for (i, (_, desc)) in q.sorts.iter().enumerate() {
            let o = a[i].order(&b[i]);
            let o = if *desc { o.reverse() } else { o };
            if o != Ordering::Equal {
                return o;
            }
        }
        let (pa, la) = row_pos(ra);
        let (pb, lb) = row_pos(rb);
        pa.cmp(pb).then(la.cmp(&lb))
    });
    if let Some(n) = q.limit {
        keyed.truncate(n);
    }
    out.count = keyed.len();
    // Columns.
    if q.kind == Kind::Table {
        if !q.without_id {
            out.columns.push(if q.kind == Kind::Task {
                "Task".into()
            } else {
                "File".into()
            });
        }
        out.columns.extend(q.fields.iter().map(|(_, n)| n.clone()));
    } else if q.kind == Kind::List && !q.fields.is_empty() {
        out.columns = vec!["File".into(), q.fields[0].1.clone()];
    }
    let mut groups: Vec<(Option<Value>, Vec<OutRow>)> = Vec::new();
    for (_, r) in keyed {
        let key = match &q.group {
            Some(g) => match env.eval(g, &r) {
                Ok(v) => Some(v),
                Err(e) => {
                    out.errors.push(e);
                    return out;
                }
            },
            None => None,
        };
        let (path, line) = row_pos(&r);
        let mut cells = Vec::new();
        if q.kind != Kind::Task {
            if !q.without_id {
                cells.push(Value::Link {
                    path: path.to_string(),
                    display: None,
                });
            }
            for (e, _) in &q.fields {
                match env.eval(e, &r) {
                    Ok(v) => cells.push(v),
                    Err(err) => {
                        out.errors.push(err);
                        return out;
                    }
                }
            }
        }
        let task = match &r {
            Row::Task(e, item) => Some(task_out(ctx.cfg, ctx.today, e, item)),
            _ => None,
        };
        let row = OutRow {
            path: path.to_string(),
            line: matches!(r, Row::Task(..)).then_some(line),
            cells,
            task,
        };
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(row),
            None => groups.push((key, vec![row])),
        }
    }
    if q.group.is_some() {
        groups.sort_by(|(a, _), (b, _)| {
            a.as_ref()
                .unwrap_or(&Value::Null)
                .order(b.as_ref().unwrap_or(&Value::Null))
        });
    }
    out.groups = groups
        .into_iter()
        .map(|(key, rows)| OutGroup { key, rows })
        .collect();
    out
}

fn row_pos<'a>(r: &'a Row) -> (&'a str, u32) {
    match r {
        Row::Note(e) => (&e.path, 0),
        Row::Task(e, i) => (&e.path, i.line),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{FileEntry, parse_file};

    fn index() -> Index {
        let mut idx = Index::default();
        for (p, t) in [
            (
                "Projects/Alpha.md",
                "---\nstatus: active\ndue: 2026-12-01\ntags: [project]\n---\n# Alpha\nowner:: Chris\n- [ ] write  [due:: 2026-11-28] [project:: alpha]\n- [x] done thing  [completion:: 2026-11-20]\n[[Beta]]",
            ),
            (
                "Projects/Beta.md",
                "---\nstatus: paused\n---\n#project/sub\n- [ ] later  [due:: 2027-01-10]\n[[Alpha]]",
            ),
            ("Daily/2026-11-26.md", "# day\n[[Alpha]]"),
            ("Other.md", "nothing"),
        ] {
            idx.insert(FileEntry::new(p.into(), 0, 0, None, parse_file(p, t)));
        }
        idx
    }

    fn q(src: &str, this: Option<&str>) -> Output {
        let idx = index();
        let mut cfg = Config::default();
        cfg.daily.folder = "Daily".into();
        let today = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let ctx = Ctx {
            index: &idx,
            cfg: &cfg,
            today,
            now: today.and_hms_opt(9, 0, 0).unwrap(),
            this_path: this,
        };
        run(src, &ctx)
    }

    fn cells(o: &Output) -> Vec<Vec<String>> {
        o.groups
            .iter()
            .flat_map(|g| {
                g.rows
                    .iter()
                    .map(|r| r.cells.iter().map(Value::to_text).collect())
            })
            .collect()
    }

    #[test]
    fn tables_and_sources() {
        let o = q("TABLE status, due FROM #project SORT file.name DESC", None);
        assert!(o.errors.is_empty(), "{:?}", o.errors);
        assert_eq!(o.columns, vec!["File", "status", "due"]);
        assert_eq!(
            cells(&o),
            vec![
                vec!["Beta", "paused", ""],
                vec!["Alpha", "active", "2026-12-01"]
            ]
        );
        let o = q("LIST FROM \"Projects\" AND [[Alpha]]", None);
        assert_eq!(cells(&o), vec![vec!["Beta"]]);
        let o = q(
            "TABLE WITHOUT ID file.name AS \"Name\", owner, length(file.inlinks) AS links WHERE file.name = \"Alpha\"",
            None,
        );
        assert_eq!(o.columns, vec!["Name", "owner", "links"]);
        assert_eq!(cells(&o), vec![vec!["Alpha", "Chris", "2"]]);
        let o = q("LIST WHERE file.day = date(2026-11-26)", None);
        assert_eq!(cells(&o), vec![vec!["2026-11-26"]]);
    }

    #[test]
    fn tasks_and_this() {
        let o = q(
            "TASK WHERE !completed AND due <= this.date + dur(1 week) SORT due",
            Some("Daily/2026-11-26.md"),
        );
        assert!(o.errors.is_empty(), "{:?}", o.errors);
        let tasks: Vec<_> = o.groups[0]
            .rows
            .iter()
            .map(|r| r.task.as_ref().unwrap().task.description.clone())
            .collect();
        assert_eq!(tasks, vec!["write [project:: alpha]"]);
        let o = q("TASK WHERE project = \"alpha\"", None);
        assert_eq!(o.count, 1);
        let o = q("TABLE length(rows) GROUP BY status", None);
        assert!(o.errors.is_empty());
        let o = q(
            "TASK WHERE completed\nVIEW\nox.root.textContent = ox.result.count",
            None,
        );
        assert_eq!(o.count, 1);
        assert!(o.view.unwrap().contains("ox.root"));
    }

    #[test]
    fn errors_are_reported() {
        assert!(!q("SELECT * FROM x", None).errors.is_empty());
        assert!(!q("TABLE foo(1)", None).errors.is_empty());
        assert!(!q("LIST WHERE (a", None).errors.is_empty());
    }

    #[test]
    fn values_and_durations() {
        assert_eq!(parse_duration("2 weeks"), Some(14 * 86400));
        assert_eq!(parse_duration("1d 12h"), Some(86400 + 43200));
        let o = q(
            "TABLE WITHOUT ID date(2026-11-26) + dur(3 days), date(today) - date(2026-11-20), 7 / 2 LIMIT 1",
            None,
        );
        assert_eq!(cells(&o), vec![vec!["2026-11-29", "6 days", "3.5"]]);
    }
}
