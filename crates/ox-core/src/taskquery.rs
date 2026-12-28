//! The `tasks` query block, compatible with the Obsidian Tasks plugin's query language:
//! filters (`not done`, `due on or before in 2 weeks`, `path includes …`, `tags include …`,
//! boolean combinations), `sort by`, `group by`, `limit`, `show tree`, `hide …`, presets and
//! `{{query.file.*}}` placeholders. Unsupported statements are reported, not ignored.

use crate::config::TasksConfig;
use crate::dates;
use crate::index::{Index, link_name, parent};
use crate::parse::ParsedNote;
use crate::sources::{ExternalTask, Iteration, source_matches};
use crate::tasks::{ListItem, Priority, StatusType, Task, status_of, urgency};
use crate::team::Team;
use chrono::{Datelike, Duration, Months, NaiveDate, Weekday};
use regex::Regex;
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

pub struct Ctx<'a> {
    pub today: NaiveDate,
    /// The note the query is in (for placeholders and `this.date`).
    pub query_path: Option<&'a str>,
    /// The query note's date: its daily-note date or frontmatter `date`.
    pub this_date: Option<NaiveDate>,
    pub cfg: &'a TasksConfig,
    /// The roster and the team's settings, for assignees and estimates (None: the defaults).
    pub team: Option<&'a Team>,
}

#[derive(Serialize, Clone, Debug)]
pub struct ChildOut {
    pub line: u32,
    pub raw: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_type: Option<StatusType>,
    pub children: Vec<ChildOut>,
}

#[derive(Serialize, Clone, Debug)]
pub struct TaskOut {
    pub path: String,
    pub line: u32,
    pub raw: String,
    pub status: String,
    pub status_type: StatusType,
    pub status_name: String,
    #[serde(flatten)]
    pub task: Task,
    pub heading: Option<String>,
    pub urgency: f64,
    pub children: Vec<ChildOut>,
    /// The estimate in hours.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hours: Option<f64>,
    /// The source of a task from outside the vault (None: a note's). Its `path` is then the
    /// source's title, and it has no line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemOut>,
}

/// What a task from a source adds: the item's ID and where it is.
#[derive(Serialize, Clone, Debug)]
pub struct ItemOut {
    pub id: String,
    pub url: Option<String>,
    pub updated: Option<String>,
    /// `owner/repo#12`; None for a draft.
    pub reference: Option<String>,
    pub iteration: Option<Iteration>,
}

impl ItemOut {
    pub fn of(e: &ExternalTask) -> ItemOut {
        ItemOut {
            id: e.id.clone(),
            url: e.url.clone(),
            updated: e.updated.clone(),
            reference: e.reference.clone(),
            iteration: e.iteration.clone(),
        }
    }
}

#[derive(Serialize, Debug)]
pub struct Group {
    pub names: Vec<String>,
    pub tasks: Vec<TaskOut>,
}

#[derive(Serialize, Debug, Default)]
pub struct Output {
    pub groups: Vec<Group>,
    pub total: usize,
    pub errors: Vec<String>,
    /// Elements to hide when rendering: "due date", "backlink", "edit button", …
    pub hide: Vec<String>,
    pub tree: bool,
    pub short: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explain: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// Dates

const UNITS: [(&str, i64); 4] = [("day", 1), ("week", 7), ("month", 30), ("year", 365)];

fn number(s: &str) -> Option<i64> {
    const WORDS: [&str; 13] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    s.parse()
        .ok()
        .or_else(|| WORDS.iter().position(|w| *w == s).map(|p| p as i64))
        .or_else(|| matches!(s, "a" | "an").then_some(1))
}

fn add_units(d: NaiveDate, n: i64, unit: &str) -> Option<NaiveDate> {
    let unit = unit.trim_end_matches('s');
    match unit {
        "day" => d.checked_add_signed(Duration::days(n)),
        "week" => d.checked_add_signed(Duration::weeks(n)),
        "month" => dates::add_offset(d, n, 'm'),
        "year" => dates::add_offset(d, n, 'y'),
        _ => None,
    }
}

fn week_start(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

fn period(d: NaiveDate, unit: &str) -> Option<(NaiveDate, NaiveDate)> {
    match unit.trim_end_matches('s') {
        "week" => {
            let s = week_start(d);
            Some((s, s + Duration::days(6)))
        }
        "month" => {
            let s = NaiveDate::from_ymd_opt(d.year(), d.month(), 1)?;
            Some((s, s.checked_add_months(Months::new(1))?.pred_opt()?))
        }
        "quarter" => {
            let m = (d.month0() / 3) * 3 + 1;
            let s = NaiveDate::from_ymd_opt(d.year(), m, 1)?;
            Some((s, s.checked_add_months(Months::new(3))?.pred_opt()?))
        }
        "year" => Some((
            NaiveDate::from_ymd_opt(d.year(), 1, 1)?,
            NaiveDate::from_ymd_opt(d.year(), 12, 31)?,
        )),
        _ => None,
    }
}

fn weekday(s: &str) -> Option<Weekday> {
    s.parse::<Weekday>().ok()
}

/// A date or date range: `2026-11-26`, `2026-11-01 2026-11-30`, `today`, `in 2 weeks`,
/// `3 days ago`, `next week`, `this month`, `next monday`, `this.date`.
pub fn date_range(expr: &str, ctx: &Ctx) -> Option<(NaiveDate, NaiveDate)> {
    let s = expr.trim().to_lowercase();
    let today = ctx.today;
    let single = |d: NaiveDate| Some((d, d));
    if let Ok(d) = NaiveDate::parse_from_str(&s, "%Y-%m-%d") {
        return single(d);
    }
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() == 2
        && let (Ok(a), Ok(b)) = (
            NaiveDate::parse_from_str(parts[0], "%Y-%m-%d"),
            NaiveDate::parse_from_str(parts[1], "%Y-%m-%d"),
        )
    {
        return Some((a.min(b), a.max(b)));
    }
    match s.as_str() {
        "today" => return single(today),
        "tomorrow" => return single(today.succ_opt()?),
        "yesterday" => return single(today.pred_opt()?),
        "this.date" | "this date" => return single(ctx.this_date.unwrap_or(today)),
        _ => {}
    }
    match parts.as_slice() {
        ["in", n, unit] => add_units(today, number(n)?, unit).and_then(single),
        [n, unit, "ago"] => add_units(today, -number(n)?, unit).and_then(single),
        [n, unit, "from", "now"] => add_units(today, number(n)?, unit).and_then(single),
        [which @ ("this" | "next" | "last"), unit] => {
            if let Some(wd) = weekday(unit) {
                let mut d = today;
                let step = if *which == "last" { -1 } else { 1 };
                loop {
                    d = d.checked_add_signed(Duration::days(step))?;
                    if d.weekday() == wd {
                        return single(d);
                    }
                }
            }
            let shift = match *which {
                "next" => 1,
                "last" => -1,
                _ => 0,
            };
            let base = match unit.trim_end_matches('s') {
                "week" => today.checked_add_signed(Duration::weeks(shift))?,
                "month" => dates::add_offset(today, shift, 'm')?,
                "quarter" => dates::add_offset(today, 3 * shift, 'm')?,
                "year" => dates::add_offset(today, shift, 'y')?,
                _ => return None,
            };
            period(base, unit)
        }
        [one] if weekday(one).is_some() => {
            let wd = weekday(one)?;
            let mut d = today;
            while d.weekday() != wd {
                d = d.succ_opt()?;
            }
            single(d)
        }
        _ => {
            let _ = UNITS;
            None
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Statements

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DateField {
    Due,
    Scheduled,
    Start,
    Done,
    Created,
    Cancelled,
    Happens,
}

impl DateField {
    fn parse(s: &str) -> Option<DateField> {
        Some(match s {
            "due" => DateField::Due,
            "scheduled" => DateField::Scheduled,
            "start" | "starts" => DateField::Start,
            "done" => DateField::Done,
            "created" => DateField::Created,
            "cancelled" => DateField::Cancelled,
            "happens" => DateField::Happens,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            DateField::Due => "due",
            DateField::Scheduled => "scheduled",
            DateField::Start => "start",
            DateField::Done => "done",
            DateField::Created => "created",
            DateField::Cancelled => "cancelled",
            DateField::Happens => "happens",
        }
    }

    fn values(self, t: &Task) -> Vec<NaiveDate> {
        match self {
            DateField::Due => t.due.into_iter().collect(),
            DateField::Scheduled => t.scheduled.into_iter().collect(),
            DateField::Start => t.start.into_iter().collect(),
            DateField::Done => t.done.into_iter().collect(),
            DateField::Created => t.created.into_iter().collect(),
            DateField::Cancelled => t.cancelled.into_iter().collect(),
            DateField::Happens => [t.start, t.scheduled, t.due]
                .into_iter()
                .flatten()
                .collect(),
        }
    }

    fn first(self, t: &Task) -> Option<NaiveDate> {
        self.values(t).into_iter().min()
    }
}

#[derive(Clone, Copy, Debug)]
enum DateOp {
    On,
    Before,
    After,
    OnOrBefore,
    OnOrAfter,
}

#[derive(Clone, Debug)]
enum TextMatch {
    Includes(String),
    Excludes(String),
    Regex(Regex),
    NotRegex(Regex),
}

impl TextMatch {
    fn test(&self, s: &str) -> bool {
        match self {
            TextMatch::Includes(v) => s.to_lowercase().contains(v),
            TextMatch::Excludes(v) => !s.to_lowercase().contains(v),
            TextMatch::Regex(r) => r.is_match(s),
            TextMatch::NotRegex(r) => !r.is_match(s),
        }
    }
}

#[derive(Clone, Debug)]
enum Filter {
    Done(bool),
    Date(DateField, DateOp, NaiveDate, NaiveDate),
    HasDate(DateField, bool),
    Never,
    Text(&'static str, TextMatch),
    Tags(TextMatch),
    PriorityIs(Ordering, Priority, bool),
    Recurring(bool),
    /// `has reminder` / `no reminder`: a `[remind:: …]` field (Ox's own).
    Reminder(bool),
    Blocked(bool),
    Blocking(bool),
    /// On a critical path (P20).
    Critical(bool),
    StatusType(StatusType, bool),
    Symbol(char, bool),
    SameFolder(bool),
    /// `assignee is <name>` (a resolved name), `has assignee` (None).
    Assignee(Option<String>, bool),
    AssigneeText(TextMatch),
    /// `assignee in team <team>`: someone in that team (`[people."Name"] team`).
    AssigneeTeam(String),
    /// `estimate above|below <hours>` (above: Greater), `has estimate` (None).
    Estimate(Option<(Ordering, f64)>, bool),
    /// `field <key> is <value>`, `has field <key>` (None).
    Field(String, Option<String>, bool),
    FieldText(String, TextMatch),
    /// `source is notes|github|<source>|any`.
    Source(String, bool),
    SourceText(TextMatch),
    ExcludeSubItems,
    And(Box<Filter>, Box<Filter>),
    Or(Box<Filter>, Box<Filter>),
    Xor(Box<Filter>, Box<Filter>),
    Not(Box<Filter>),
}

#[derive(Clone, Debug)]
enum Key {
    Date(DateField),
    Priority,
    Urgency,
    Status,
    StatusType,
    StatusName,
    Path,
    Filename,
    Folder,
    Root,
    Description,
    Heading,
    Backlink,
    Tags,
    Recurring,
    Recurrence,
    Id,
    Assignee,
    Estimate,
    Source,
    Field(String),
}

impl Key {
    fn parse(s: &str) -> Option<Key> {
        Some(match s {
            "priority" => Key::Priority,
            "urgency" => Key::Urgency,
            "status" => Key::Status,
            "status.type" => Key::StatusType,
            "status.name" => Key::StatusName,
            "path" => Key::Path,
            "filename" => Key::Filename,
            "folder" => Key::Folder,
            "root" => Key::Root,
            "description" => Key::Description,
            "heading" => Key::Heading,
            "backlink" => Key::Backlink,
            "tag" | "tags" => Key::Tags,
            "recurring" => Key::Recurring,
            "recurrence" => Key::Recurrence,
            "id" => Key::Id,
            "assignee" | "assignees" => Key::Assignee,
            "estimate" => Key::Estimate,
            "source" => Key::Source,
            other => match other.strip_prefix("field ") {
                Some(k) if !k.trim().is_empty() => Key::Field(k.trim().to_string()),
                _ => Key::Date(DateField::parse(other)?),
            },
        })
    }
}

#[derive(Default)]
struct Query {
    filters: Vec<Filter>,
    sorts: Vec<(Key, bool)>,
    groups: Vec<(Key, bool)>,
    limit: Option<usize>,
    limit_groups: Option<usize>,
    hide: Vec<String>,
    tree: bool,
    short: bool,
    explain: bool,
    exclude_sub_items: bool,
    /// A filter says which sources to look in; without one, only notes.
    names_source: bool,
}

const HIDEABLE: [&str; 25] = [
    "assignee",
    "estimate",
    "fields",
    "source",
    "due date",
    "scheduled date",
    "start date",
    "created date",
    "done date",
    "cancelled date",
    "priority",
    "recurrence rule",
    "reminder",
    "backlink",
    "backlinks",
    "edit button",
    "postpone button",
    "task count",
    "tags",
    "urgency",
    "id",
    "depends on",
    "on completion",
    "tree",
    "toolbar",
];

fn text_value(v: &str) -> String {
    v.trim().to_lowercase()
}

fn regex_value(v: &str) -> Result<Regex, String> {
    let v = v.trim();
    let (pat, flags) = match v
        .strip_prefix('/')
        .and_then(|r| r.rfind('/').map(|i| (&r[..i], &r[i + 1..])))
    {
        Some((p, f)) => (p, f),
        None => (v, ""),
    };
    let pat = if flags.contains('i') {
        format!("(?i){pat}")
    } else {
        pat.to_string()
    };
    Regex::new(&pat).map_err(|e| format!("invalid regex {v}: {e}"))
}

fn text_match(op: &str, v: &str) -> Result<TextMatch, String> {
    Ok(match op {
        "includes" | "include" => TextMatch::Includes(text_value(v)),
        "does not include" | "do not include" => TextMatch::Excludes(text_value(v)),
        "regex matches" => TextMatch::Regex(regex_value(v)?),
        "regex does not match" => TextMatch::NotRegex(regex_value(v)?),
        _ => return Err(format!("unknown operator {op}")),
    })
}

fn split_bool(s: &str) -> Result<Vec<String>, String> {
    // Tokens: operands in (), [], {} or "", and the words AND, OR, XOR, NOT.
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        let close = match c {
            '(' => Some(')'),
            '[' => Some(']'),
            '{' => Some('}'),
            '"' => Some('"'),
            _ => None,
        };
        if let Some(close) = close {
            let mut depth = 0;
            let mut j = i;
            loop {
                if j >= chars.len() {
                    return Err(format!("unbalanced {c} in: {s}"));
                }
                if chars[j] == c && c != '"' {
                    depth += 1;
                } else if chars[j] == close && (c != '"' || j > i) {
                    if c == '"' {
                        break;
                    }
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                j += 1;
            }
            out.push(format!("({})", chars[i + 1..j].iter().collect::<String>()));
            i = j + 1;
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_whitespace() && !"([{\"".contains(chars[i]) {
                i += 1;
            }
            out.push(chars[start..i].iter().collect::<String>().to_uppercase());
        }
    }
    Ok(out)
}

struct BoolParser<'a> {
    toks: Vec<String>,
    pos: usize,
    ctx: &'a Ctx<'a>,
}

impl BoolParser<'_> {
    fn peek(&self) -> Option<&str> {
        self.toks.get(self.pos).map(String::as_str)
    }
    fn or(&mut self) -> Result<Filter, String> {
        let mut l = self.xor()?;
        while self.peek() == Some("OR") {
            self.pos += 1;
            l = Filter::Or(Box::new(l), Box::new(self.xor()?));
        }
        Ok(l)
    }
    fn xor(&mut self) -> Result<Filter, String> {
        let mut l = self.and()?;
        while self.peek() == Some("XOR") {
            self.pos += 1;
            l = Filter::Xor(Box::new(l), Box::new(self.and()?));
        }
        Ok(l)
    }
    fn and(&mut self) -> Result<Filter, String> {
        let mut l = self.not()?;
        while self.peek() == Some("AND") {
            self.pos += 1;
            if self.peek() == Some("NOT") {
                self.pos += 1;
                l = Filter::And(Box::new(l), Box::new(Filter::Not(Box::new(self.not()?))));
            } else {
                l = Filter::And(Box::new(l), Box::new(self.not()?));
            }
        }
        Ok(l)
    }
    fn not(&mut self) -> Result<Filter, String> {
        if self.peek() == Some("NOT") {
            self.pos += 1;
            return Ok(Filter::Not(Box::new(self.not()?)));
        }
        let tok = self
            .toks
            .get(self.pos)
            .cloned()
            .ok_or("expected a filter in ( )")?;
        self.pos += 1;
        let inner = tok
            .strip_prefix('(')
            .and_then(|t| t.strip_suffix(')'))
            .ok_or_else(|| format!("expected a filter in ( ), found {tok}"))?;
        parse_filter(inner, self.ctx)
    }
}

fn parse_filter(line: &str, ctx: &Ctx) -> Result<Filter, String> {
    let l = line.trim();
    let lower = l.to_lowercase();
    let is_bool = l.starts_with(['(', '"', '[', '{'])
        || lower.starts_with("not (")
        || lower.starts_with("not \"");
    if is_bool {
        let toks = split_bool(l)?;
        // A single parenthesised filter is just that filter.
        let mut p = BoolParser { toks, pos: 0, ctx };
        let f = p.or()?;
        if p.pos != p.toks.len() {
            return Err(format!("could not parse boolean query: {l}"));
        }
        return Ok(f);
    }
    static DATE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"^(due|scheduled|starts?|done|created|cancelled|happens)(?: date)?(?:\s+(on or before|on or after|before|after|on|in))?\s+(.+)$").unwrap()
    });
    static TEXT: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"^(path|filename|folder|root|description|heading|status\.name|recurrence|id)\s+(includes|does not include|regex matches|regex does not match)\s+(.*)$").unwrap()
    });
    static TAGS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"^tags?\s+(includes?|do not include|does not include|regex matches|regex does not match)\s+(.*)$").unwrap()
    });
    static FUNC: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(
            r#"^filter by function\s+task\.status\.symbol\s*(===|!==|==|!=)\s*['"](.)['"]\s*;?$"#,
        )
        .unwrap()
    });
    match lower.as_str() {
        "done" => return Ok(Filter::Done(true)),
        "not done" => return Ok(Filter::Done(false)),
        "is recurring" => return Ok(Filter::Recurring(true)),
        "is not recurring" => return Ok(Filter::Recurring(false)),
        "has reminder" => return Ok(Filter::Reminder(true)),
        "no reminder" => return Ok(Filter::Reminder(false)),
        "is blocked" => return Ok(Filter::Blocked(true)),
        "is not blocked" => return Ok(Filter::Blocked(false)),
        "is blocking" => return Ok(Filter::Blocking(true)),
        "is not blocking" => return Ok(Filter::Blocking(false)),
        "is critical" => return Ok(Filter::Critical(true)),
        "is not critical" => return Ok(Filter::Critical(false)),
        "exclude sub-items" => return Ok(Filter::ExcludeSubItems),
        _ => {}
    }
    if let Some(rest) = lower
        .strip_prefix("has ")
        .and_then(|r| r.strip_suffix(" date"))
        && let Some(f) = DateField::parse(rest)
    {
        return Ok(Filter::HasDate(f, true));
    }
    if let Some(rest) = lower
        .strip_prefix("no ")
        .and_then(|r| r.strip_suffix(" date"))
        && let Some(f) = DateField::parse(rest)
    {
        return Ok(Filter::HasDate(f, false));
    }
    if lower.ends_with(" date is invalid") {
        return Ok(Filter::Never);
    }
    if let Some(cap) = DATE.captures(&lower) {
        let field = DateField::parse(&cap[1]).unwrap();
        let op = match cap.get(2).map(|m| m.as_str()) {
            Some("before") => DateOp::Before,
            Some("after") => DateOp::After,
            Some("on or before") => DateOp::OnOrBefore,
            Some("on or after") => DateOp::OnOrAfter,
            _ => DateOp::On,
        };
        let (a, b) = date_range(&cap[3], ctx)
            .ok_or_else(|| format!("could not interpret the date \"{}\" in: {l}", &cap[3]))?;
        return Ok(Filter::Date(field, op, a, b));
    }
    if let Some(cap) = TEXT.captures(&lower) {
        let field: &'static str = match &cap[1] {
            "path" => "path",
            "filename" => "filename",
            "folder" => "folder",
            "root" => "root",
            "description" => "description",
            "heading" => "heading",
            "status.name" => "status.name",
            "recurrence" => "recurrence",
            _ => "id",
        };
        // Use the original case for regexes.
        let value = &l[l.len() - cap[3].len()..];
        return Ok(Filter::Text(field, text_match(&cap[2], value)?));
    }
    if let Some(cap) = TAGS.captures(&lower) {
        let value = &l[l.len() - cap[2].len()..];
        let op = match &cap[1] {
            "include" | "includes" => "includes",
            "do not include" | "does not include" => "does not include",
            o => o,
        };
        return Ok(Filter::Tags(text_match(op, value)?));
    }
    if let Some(f) = parse_team_filter(l, &lower, ctx)? {
        return Ok(f);
    }
    if let Some(rest) = lower.strip_prefix("priority is ") {
        let words: Vec<&str> = rest.split_whitespace().collect();
        let (ord, neg, p) = match words.as_slice() {
            ["above", p] => (Ordering::Greater, false, p),
            ["below", p] => (Ordering::Less, false, p),
            ["not", p] => (Ordering::Equal, true, p),
            [p] => (Ordering::Equal, false, p),
            _ => return Err(format!("do not understand priority filter: {l}")),
        };
        let p = Priority::parse(p).ok_or_else(|| format!("unknown priority in: {l}"))?;
        return Ok(Filter::PriorityIs(ord, p, neg));
    }
    if let Some(rest) = lower.strip_prefix("status.type is ") {
        let (neg, t) = match rest.strip_prefix("not ") {
            Some(t) => (true, t),
            None => (false, rest),
        };
        return Ok(Filter::StatusType(StatusType::parse(t), !neg));
    }
    if let Some(cap) = FUNC.captures(l) {
        let eq = cap[1].starts_with('=');
        return Ok(Filter::Symbol(cap[2].chars().next().unwrap(), eq));
    }
    if lower.starts_with("filter by function") {
        let compact: String = lower.split_whitespace().collect::<Vec<_>>().join(" ");
        if compact.contains("task.file.folder === query.file.folder") {
            return Ok(Filter::SameFolder(true));
        }
        return Err(format!("JavaScript filters are not supported in Ox: {l}"));
    }
    Err(format!("do not understand query: {l}"))
}

/// Ox's own statements for team tasks (P14): assignees, estimates, other fields, and
/// sources. None: not one of them.
fn parse_team_filter(l: &str, lower: &str, ctx: &Ctx) -> Result<Option<Filter>, String> {
    let default_team = Team::default();
    let team = ctx.team.unwrap_or(&default_team);
    // The original text after a prefix of `lower` (names and values keep their case).
    let orig = |rest: &str| l[l.len() - rest.len()..].trim().to_string();
    match lower {
        "has assignee" => return Ok(Some(Filter::Assignee(None, true))),
        "no assignee" => return Ok(Some(Filter::Assignee(None, false))),
        "has estimate" => return Ok(Some(Filter::Estimate(None, true))),
        "no estimate" => return Ok(Some(Filter::Estimate(None, false))),
        _ => {}
    }
    if let Some(rest) = lower.strip_prefix("assignee ") {
        let rest = rest.trim_start();
        if let Some(name) = rest.strip_prefix("is not ") {
            let n = team.roster.resolve(&orig(name));
            return Ok(Some(Filter::Assignee(Some(n), false)));
        }
        if let Some(t) = rest.strip_prefix("in team ") {
            return Ok(Some(Filter::AssigneeTeam(t.trim().to_string())));
        }
        if let Some(name) = rest.strip_prefix("is ") {
            let n = team.roster.resolve(&orig(name));
            return Ok(Some(Filter::Assignee(Some(n), true)));
        }
        for op in [
            "includes",
            "does not include",
            "regex matches",
            "regex does not match",
        ] {
            if let Some(v) = rest.strip_prefix(op) {
                return Ok(Some(Filter::AssigneeText(text_match(op, &orig(v))?)));
            }
        }
        return Err(format!(
            "do not understand assignee filter (try assignee is me, assignee includes jane): {l}"
        ));
    }
    if let Some(rest) = lower.strip_prefix("estimate ") {
        let (ord, v) = if let Some(v) = rest.trim_start().strip_prefix("above ") {
            (Ordering::Greater, v)
        } else if let Some(v) = rest.trim_start().strip_prefix("below ") {
            (Ordering::Less, v)
        } else {
            return Err(format!(
                "do not understand estimate filter (try estimate above 4h): {l}"
            ));
        };
        let h = team
            .hours(v)
            .ok_or_else(|| format!("not hours (try 4h, 90m, 1d) in: {l}"))?;
        return Ok(Some(Filter::Estimate(Some((ord, h)), true)));
    }
    for (prefix, want) in [("has field ", true), ("no field ", false)] {
        if let Some(k) = lower.strip_prefix(prefix) {
            let k = k.trim();
            if k.is_empty() || k.contains(char::is_whitespace) {
                return Err(format!("expected a field's key in: {l}"));
            }
            return Ok(Some(Filter::Field(k.to_string(), None, want)));
        }
    }
    if let Some(rest) = lower.strip_prefix("field ") {
        let rest = rest.trim_start();
        let (key, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let after = after.trim_start();
        if let Some(v) = after.strip_prefix("is not ") {
            return Ok(Some(Filter::Field(key.into(), Some(orig(v)), false)));
        }
        if let Some(v) = after.strip_prefix("is ") {
            return Ok(Some(Filter::Field(key.into(), Some(orig(v)), true)));
        }
        for op in [
            "includes",
            "does not include",
            "regex matches",
            "regex does not match",
        ] {
            if let Some(v) = after.strip_prefix(op) {
                return Ok(Some(Filter::FieldText(
                    key.into(),
                    text_match(op, &orig(v))?,
                )));
            }
        }
        return Err(format!(
            "do not understand field filter (try field project is Atlas): {l}"
        ));
    }
    if let Some(rest) = lower.strip_prefix("source ") {
        let rest = rest.trim_start();
        if let Some(v) = rest.strip_prefix("is not ") {
            return Ok(Some(Filter::Source(v.trim().to_string(), false)));
        }
        if let Some(v) = rest.strip_prefix("is ") {
            return Ok(Some(Filter::Source(v.trim().to_string(), true)));
        }
        for op in [
            "includes",
            "does not include",
            "regex matches",
            "regex does not match",
        ] {
            if let Some(v) = rest.strip_prefix(op) {
                return Ok(Some(Filter::SourceText(text_match(op, &orig(v))?)));
            }
        }
        return Err(format!(
            "do not understand source filter (try source is github, source is any): {l}"
        ));
    }
    Ok(None)
}

/// Whether a filter says which sources to look in.
fn names_source(f: &Filter) -> bool {
    match f {
        Filter::Source(..) | Filter::SourceText(_) => true,
        Filter::And(a, b) | Filter::Or(a, b) | Filter::Xor(a, b) => {
            names_source(a) || names_source(b)
        }
        Filter::Not(a) => names_source(a),
        _ => false,
    }
}

fn placeholders(line: &str, ctx: &Ctx) -> Result<String, String> {
    if !line.contains("{{") {
        return Ok(line.to_string());
    }
    let Some(path) = ctx.query_path else {
        return Err(format!("{line}: query placeholders need the query's note"));
    };
    let folder = parent(path);
    let folder_slash = if folder.is_empty() {
        "/".to_string()
    } else {
        format!("{folder}/")
    };
    let root = path
        .split_once('/')
        .map(|(r, _)| format!("{r}/"))
        .unwrap_or_else(|| "/".to_string());
    let filename = path.rsplit('/').next().unwrap_or(path);
    let mut out = line.to_string();
    for (k, v) in [
        (
            "query.file.pathWithoutExtension",
            crate::index::strip_markdown_ext(path).to_string(),
        ),
        ("query.file.path", path.to_string()),
        (
            "query.file.filenameWithoutExtension",
            link_name(path).to_string(),
        ),
        ("query.file.filename", filename.to_string()),
        ("query.file.folder", folder_slash),
        ("query.file.root", root),
    ] {
        out = out
            .replace(&format!("{{{{{k}}}}}"), &v)
            .replace(&format!("{{{{ {k} }}}}"), &v);
    }
    if out.contains("{{") {
        return Err(format!("unknown placeholder in: {line}"));
    }
    Ok(out)
}

fn expand_lines(
    source: &str,
    ctx: &Ctx,
    depth: usize,
    out: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    let mut pending = String::new();
    for raw in source.lines() {
        let line = raw.trim_end();
        if let Some(cont) = line.strip_suffix('\\') {
            pending.push_str(cont);
            pending.push(' ');
            continue;
        }
        let full = format!("{pending}{line}");
        pending.clear();
        let t = full.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let t = match placeholders(t, ctx) {
            Ok(t) => t,
            Err(e) => {
                errors.push(e);
                continue;
            }
        };
        if let Some(name) = t.strip_prefix("preset ") {
            match ctx.cfg.presets.get(name.trim()) {
                Some(text) if depth < 5 => expand_lines(text, ctx, depth + 1, out, errors),
                Some(_) => errors.push(format!("preset {name} nests too deeply")),
                None => errors.push(format!("unknown preset: {name}")),
            }
            continue;
        }
        out.push(t);
    }
}

fn parse_query(source: &str, ctx: &Ctx) -> (Query, Vec<String>) {
    let mut lines = Vec::new();
    let mut errors = Vec::new();
    if !source
        .lines()
        .any(|l| l.trim().eq_ignore_ascii_case("ignore global query"))
    {
        expand_lines(&ctx.cfg.global_query, ctx, 0, &mut lines, &mut errors);
    }
    expand_lines(source, ctx, 0, &mut lines, &mut errors);
    let mut q = Query::default();
    for line in lines {
        let lower = line.to_lowercase();
        let lower = lower.trim();
        if let Some(rest) = lower.strip_prefix("sort by ") {
            let (key, rev) = match rest.strip_suffix(" reverse") {
                Some(k) => (k, true),
                None => (rest, false),
            };
            if key == "random" {
                continue;
            }
            match Key::parse(key.trim()) {
                Some(k) => q.sorts.push((k, rev)),
                None => errors.push(format!("cannot sort by {key}")),
            }
        } else if let Some(rest) = lower.strip_prefix("group by ") {
            let (key, rev) = match rest.strip_suffix(" reverse") {
                Some(k) => (k, true),
                None => (rest, false),
            };
            match Key::parse(key.trim()) {
                Some(Key::Urgency) | None => errors.push(format!("cannot group by {key}")),
                Some(k) => q.groups.push((k, rev)),
            }
        } else if let Some(rest) = lower.strip_prefix("limit groups ") {
            match rest
                .trim_start_matches("to ")
                .split_whitespace()
                .next()
                .and_then(|n| n.parse().ok())
            {
                Some(n) => q.limit_groups = Some(n),
                None => errors.push(format!("bad limit: {line}")),
            }
        } else if let Some(rest) = lower.strip_prefix("limit ") {
            match rest
                .trim_start_matches("to ")
                .split_whitespace()
                .next()
                .and_then(|n| n.parse().ok())
            {
                Some(n) => q.limit = Some(n),
                None => errors.push(format!("bad limit: {line}")),
            }
        } else if lower == "show tree" {
            q.tree = true;
        } else if lower == "short mode" || lower == "short" {
            q.short = true;
        } else if lower == "full mode" || lower == "full" {
            q.short = false;
        } else if lower == "explain" {
            q.explain = true;
        } else if lower == "ignore global query" {
        } else if let Some(what) = lower.strip_prefix("hide ") {
            let what = what.trim();
            if HIDEABLE.contains(&what) {
                q.hide.push(if what == "backlinks" {
                    "backlink".into()
                } else {
                    what.to_string()
                });
            } else {
                errors.push(format!("do not understand hide option: {what}"));
            }
        } else if let Some(what) = lower.strip_prefix("show ") {
            let what = what.trim();
            if HIDEABLE.contains(&what) {
                q.hide.retain(|h| h != what);
                if what == "tree" {
                    q.tree = true;
                }
            } else {
                errors.push(format!("do not understand show option: {what}"));
            }
        } else {
            match parse_filter(&line, ctx) {
                Ok(Filter::ExcludeSubItems) => q.exclude_sub_items = true,
                Ok(f) => {
                    q.names_source |= names_source(&f);
                    q.filters.push(f)
                }
                Err(e) => errors.push(e),
            }
        }
    }
    (q, errors)
}

// ---------------------------------------------------------------------------------------------
// Evaluation

struct TaskRef<'a> {
    path: &'a str,
    item: &'a ListItem,
    task: &'a Task,
    /// The note it is in (None: a task from a source).
    note: Option<&'a ParsedNote>,
    ext: Option<&'a ExternalTask>,
    status: StatusType,
    status_name: String,
    urgency: f64,
    /// Who it is for, by the names the roster gives them: the task's own, else its note's.
    assignees: Vec<String>,
    hours: Option<f64>,
}

impl TaskRef<'_> {
    fn source(&self) -> Option<&str> {
        self.ext.map(|e| e.source.as_str())
    }

    fn field(&self, key: &str) -> Option<&str> {
        self.task
            .fields
            .iter()
            .find(|f| f.key.eq_ignore_ascii_case(key))
            .map(|f| f.value.as_str())
    }
}

/// A note's assignees, from frontmatter `assignee:` or `assignees:` (a name or a list).
fn note_assignees(note: &ParsedNote) -> Vec<String> {
    let Some(fm) = note.frontmatter.as_ref() else {
        return vec![];
    };
    let v = fm.get("assignees").or_else(|| fm.get("assignee"));
    match v {
        Some(serde_json::Value::String(s)) => crate::tasks::split_names(s),
        Some(serde_json::Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str())
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        _ => vec![],
    }
}

/// The names the roster gives a task's assignees, each once.
fn resolve_all(team: &Team, names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for n in names {
        let r = team.roster.resolve(n);
        if !r.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&r)) {
            out.push(r);
        }
    }
    out
}

/// What filters need to know about other tasks. As in the Tasks plugin, only open tasks block
/// or are blocked: `not_done_ids` are the IDs of open tasks, and `waited_on` the IDs that open
/// tasks wait for.
struct Facts<'a> {
    not_done_ids: HashSet<String>,
    waited_on: HashSet<String>,
    /// `path:line` of the tasks on a critical path, worked out when a filter asks.
    critical: std::cell::OnceCell<HashSet<String>>,
    index: &'a Index,
    cfg: &'a TasksConfig,
}

fn folder_of(path: &str) -> String {
    let f = parent(path);
    if f.is_empty() {
        "/".into()
    } else {
        format!("{f}/")
    }
}

fn root_of(path: &str) -> String {
    path.split_once('/')
        .map(|(r, _)| format!("{r}/"))
        .unwrap_or_else(|| "/".into())
}

fn matches(f: &Filter, t: &TaskRef, ctx: &Ctx, facts: &Facts) -> bool {
    match f {
        Filter::Done(want) => t.status.is_done() == *want,
        Filter::Date(field, op, a, b) => {
            let vals = field.values(t.task);
            vals.iter().any(|d| match op {
                DateOp::On => d >= a && d <= b,
                DateOp::Before => d < a,
                DateOp::After => d > b,
                DateOp::OnOrBefore => d <= b,
                DateOp::OnOrAfter => d >= a,
            })
        }
        Filter::HasDate(field, want) => !field.values(t.task).is_empty() == *want,
        Filter::Never => false,
        Filter::Text(field, m) => {
            let v: String = match *field {
                "path" => t.path.to_string(),
                "filename" => t.path.rsplit('/').next().unwrap_or(t.path).to_string(),
                "folder" => folder_of(t.path),
                "root" => root_of(t.path),
                "description" => t.task.description.clone(),
                "heading" => t.item.heading.clone().unwrap_or_default(),
                "status.name" => t.status_name.clone(),
                "recurrence" => t.task.recurrence.clone().unwrap_or_default(),
                _ => t.task.id.clone().unwrap_or_default(),
            };
            m.test(&v)
        }
        Filter::Tags(m) => match m {
            TextMatch::Excludes(v) | TextMatch::Includes(v) => {
                let v = v.trim_start_matches('#');
                let any = t.task.tags.iter().any(|tag| tag.to_lowercase().contains(v));
                if matches!(m, TextMatch::Includes(_)) {
                    any
                } else {
                    !any
                }
            }
            TextMatch::Regex(r) => t.task.tags.iter().any(|tag| r.is_match(&format!("#{tag}"))),
            TextMatch::NotRegex(r) => !t.task.tags.iter().any(|tag| r.is_match(&format!("#{tag}"))),
        },
        Filter::PriorityIs(ord, p, neg) => {
            let r = t.task.priority.cmp(p) == *ord;
            if *neg { !r } else { r }
        }
        Filter::Recurring(want) => t.task.recurrence.is_some() == *want,
        Filter::Reminder(want) => t.task.remind.is_some() == *want,
        Filter::Blocked(want) => {
            let blocked = !t.status.is_done()
                && t.task
                    .depends_on
                    .iter()
                    .any(|id| facts.not_done_ids.contains(id));
            blocked == *want
        }
        Filter::Blocking(want) => {
            let blocking = !t.status.is_done()
                && t.task
                    .id
                    .as_ref()
                    .is_some_and(|id| facts.waited_on.contains(id));
            blocking == *want
        }
        Filter::Critical(want) => {
            let set = facts.critical.get_or_init(|| {
                let g = crate::taskgraph::build(facts.index, facts.cfg);
                (0..g.nodes.len())
                    .filter(|&i| g.is_critical(i))
                    .map(|i| g.nodes[i].key.clone())
                    .collect()
            });
            let on = t.ext.is_none() && set.contains(&format!("{}:{}", t.path, t.item.line));
            on == *want
        }
        Filter::StatusType(st, want) => (t.status == *st) == *want,
        Filter::Symbol(c, want) => (t.task.status == *c) == *want,
        Filter::SameFolder(want) => {
            t.note.is_some() && (ctx.query_path.map(parent) == Some(parent(t.path))) == *want
        }
        Filter::Assignee(None, want) => !t.assignees.is_empty() == *want,
        Filter::Assignee(Some(n), want) => {
            t.assignees.iter().any(|a| a.eq_ignore_ascii_case(n)) == *want
        }
        Filter::AssigneeText(m) => match m {
            TextMatch::Includes(_) | TextMatch::Regex(_) => t.assignees.iter().any(|a| m.test(a)),
            _ => t.assignees.iter().all(|a| m.test(a)),
        },
        Filter::AssigneeTeam(name) => {
            let default_team = Team::default();
            let team = ctx.team.unwrap_or(&default_team);
            t.assignees.iter().any(|a| {
                team.roster
                    .find(a)
                    .is_some_and(|m| m.team.eq_ignore_ascii_case(name))
            })
        }
        Filter::Estimate(None, want) => t.hours.is_some() == *want,
        Filter::Estimate(Some((ord, h)), _) => {
            t.hours.is_some_and(|x| x.partial_cmp(h) == Some(*ord))
        }
        Filter::Field(k, None, want) => t.field(k).is_some() == *want,
        Filter::Field(k, Some(v), want) => {
            t.field(k)
                .is_some_and(|x| x.trim().eq_ignore_ascii_case(v.trim()))
                == *want
        }
        Filter::FieldText(k, m) => m.test(t.field(k).unwrap_or("")),
        Filter::Source(name, want) => source_matches(t.source(), name) == *want,
        Filter::SourceText(m) => m.test(t.source().unwrap_or("notes")),
        Filter::ExcludeSubItems => t.item.parent.is_none(),
        Filter::And(a, b) => matches(a, t, ctx, facts) && matches(b, t, ctx, facts),
        Filter::Or(a, b) => matches(a, t, ctx, facts) || matches(b, t, ctx, facts),
        Filter::Xor(a, b) => matches(a, t, ctx, facts) != matches(b, t, ctx, facts),
        Filter::Not(a) => !matches(a, t, ctx, facts),
    }
}

/// Something that is no task, for `keeps`: an event.
pub struct Plain<'a> {
    pub path: &'a str,
    pub line: u32,
    pub heading: Option<String>,
    pub description: &'a str,
    pub tags: &'a [String],
}

/// What a filter says of something that is no task: `None` for what only a task can answer
/// (its status, priority, dates).
fn says(f: &Filter, t: &TaskRef, ctx: &Ctx, facts: &Facts) -> Option<bool> {
    match f {
        Filter::Text("path" | "filename" | "folder" | "root" | "description" | "heading", _)
        | Filter::Tags(_)
        | Filter::SameFolder(_)
        | Filter::Never => Some(matches(f, t, ctx, facts)),
        Filter::And(a, b) => match (says(a, t, ctx, facts), says(b, t, ctx, facts)) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (None, x) | (x, None) => x,
            _ => Some(true),
        },
        Filter::Or(a, b) => match (says(a, t, ctx, facts), says(b, t, ctx, facts)) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (None, _) | (_, None) => None,
            _ => Some(false),
        },
        Filter::Xor(a, b) => Some(says(a, t, ctx, facts)? != says(b, t, ctx, facts)?),
        Filter::Not(a) => says(a, t, ctx, facts).map(|x| !x),
        _ => None,
    }
}

/// Which of these a query's filters keep (P25). Lines only a task can answer leave them alone.
pub fn keeps(index: &Index, source: &str, ctx: &Ctx, items: &[Plain]) -> Vec<bool> {
    let (q, _) = parse_query(source, ctx);
    let facts = Facts {
        not_done_ids: Default::default(),
        waited_on: Default::default(),
        critical: Default::default(),
        index,
        cfg: ctx.cfg,
    };
    items
        .iter()
        .map(|p| {
            let task = Task {
                status: ' ',
                description: p.description.to_string(),
                tags: p.tags.to_vec(),
                ..Default::default()
            };
            let item = ListItem {
                line: p.line,
                indent: 0,
                parent: None,
                raw: String::new(),
                text: String::new(),
                heading: p.heading.clone(),
                task: None,
            };
            let t = TaskRef {
                path: p.path,
                item: &item,
                task: &task,
                note: index.files.get(p.path).and_then(|e| e.note.as_deref()),
                ext: None,
                status: StatusType::Todo,
                status_name: String::new(),
                urgency: 0.0,
                assignees: vec![],
                hours: None,
            };
            q.filters
                .iter()
                .all(|f| says(f, &t, ctx, &facts) != Some(false))
        })
        .collect()
}

fn cmp_opt<T: Ord>(a: Option<T>, b: Option<T>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn status_rank(s: StatusType) -> u8 {
    if s.is_done() { 2 } else { 1 }
}

fn compare(key: &Key, a: &TaskRef, b: &TaskRef) -> Ordering {
    match key {
        Key::Date(f) => cmp_opt(f.first(a.task), f.first(b.task)),
        Key::Priority => b.task.priority.cmp(&a.task.priority),
        Key::Urgency => b.urgency.partial_cmp(&a.urgency).unwrap_or(Ordering::Equal),
        Key::Status => status_rank(a.status).cmp(&status_rank(b.status)),
        Key::StatusType => a.status.name().cmp(b.status.name()),
        Key::StatusName => a.status_name.cmp(&b.status_name),
        Key::Path => a.path.cmp(b.path),
        Key::Filename => link_name(a.path)
            .to_lowercase()
            .cmp(&link_name(b.path).to_lowercase()),
        Key::Folder => parent(a.path).cmp(parent(b.path)),
        Key::Root => root_of(a.path).cmp(&root_of(b.path)),
        Key::Description => a
            .task
            .description
            .to_lowercase()
            .cmp(&b.task.description.to_lowercase()),
        Key::Heading => cmp_opt(a.item.heading.as_ref(), b.item.heading.as_ref()),
        Key::Backlink => a
            .path
            .cmp(b.path)
            .then_with(|| a.item.heading.cmp(&b.item.heading)),
        Key::Tags => cmp_opt(a.task.tags.first(), b.task.tags.first()),
        Key::Recurring => b
            .task
            .recurrence
            .is_some()
            .cmp(&a.task.recurrence.is_some()),
        Key::Recurrence => a.task.recurrence.cmp(&b.task.recurrence),
        Key::Id => a.task.id.cmp(&b.task.id),
        Key::Assignee => cmp_opt(
            a.assignees.first().map(|x| x.to_lowercase()),
            b.assignees.first().map(|x| x.to_lowercase()),
        ),
        Key::Estimate => match (a.hours, b.hours) {
            (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
            (x, y) => cmp_opt(x.map(|_| 0), y.map(|_| 0)),
        },
        Key::Source => a.source().unwrap_or("").cmp(b.source().unwrap_or("")),
        Key::Field(k) => cmp_opt(
            a.field(k).map(str::to_lowercase),
            b.field(k).map(str::to_lowercase),
        ),
    }
}

/// Group names with a sort key: (sort key, display name).
fn group_names(key: &Key, t: &TaskRef) -> Vec<(String, String)> {
    let one = |k: String, n: String| vec![(k, n)];
    match key {
        Key::Date(f) => match f.first(t.task) {
            Some(d) => one(format!("0{d}"), dates::format_date(d, "YYYY-MM-DD dddd")),
            None => one("9".into(), format!("No {} date", f.name())),
        },
        Key::Priority => {
            let p = t.task.priority;
            let name = match p {
                Priority::None => "Normal priority".to_string(),
                p => format!(
                    "{}{} priority",
                    p.name()[..1].to_uppercase(),
                    &p.name()[1..]
                ),
            };
            one(format!("{}", 9 - p as u8), name)
        }
        Key::Status | Key::StatusType => one(
            format!("{}", status_rank(t.status)),
            t.status.name().to_string(),
        ),
        Key::StatusName => one(t.status_name.clone(), t.status_name.clone()),
        Key::Path => {
            let p = crate::index::strip_markdown_ext(t.path).to_string();
            one(p.to_lowercase(), p)
        }
        Key::Filename => one(
            link_name(t.path).to_lowercase(),
            link_name(t.path).to_string(),
        ),
        Key::Folder => one(folder_of(t.path), folder_of(t.path)),
        Key::Root => one(root_of(t.path), root_of(t.path)),
        Key::Heading => match &t.item.heading {
            Some(h) => one(format!("0{}", h.to_lowercase()), h.clone()),
            None => one("9".into(), "(No heading)".into()),
        },
        Key::Backlink => {
            let n = match &t.item.heading {
                Some(h) if h != link_name(t.path) => format!("{} > {h}", link_name(t.path)),
                _ => link_name(t.path).to_string(),
            };
            one(n.to_lowercase(), n)
        }
        Key::Tags => {
            if t.task.tags.is_empty() {
                one("9".into(), "(No tags)".into())
            } else {
                t.task
                    .tags
                    .iter()
                    .map(|tag| (format!("0{}", tag.to_lowercase()), format!("#{tag}")))
                    .collect()
            }
        }
        Key::Recurring => {
            if t.task.recurrence.is_some() {
                one("0".into(), "Recurring".into())
            } else {
                one("1".into(), "Not Recurring".into())
            }
        }
        Key::Recurrence => match &t.task.recurrence {
            Some(r) => one(format!("0{r}"), r.clone()),
            None => one("9".into(), "None".into()),
        },
        Key::Description | Key::Urgency => one(String::new(), String::new()),
        Key::Id => match &t.task.id {
            Some(i) => one(format!("0{i}"), i.clone()),
            None => one("9".into(), "No id".into()),
        },
        // A task with two assignees appears under each, as one with two tags does.
        Key::Assignee => {
            if t.assignees.is_empty() {
                one("9".into(), "(No assignee)".into())
            } else {
                t.assignees
                    .iter()
                    .map(|a| (format!("0{}", a.to_lowercase()), a.clone()))
                    .collect()
            }
        }
        Key::Estimate => match t.hours {
            Some(h) => one(format!("0{:012.3}", h), crate::team::format_hours(h)),
            None => one("9".into(), "(No estimate)".into()),
        },
        Key::Source => match t.ext {
            Some(e) => one(format!("1{}", e.source.to_lowercase()), t.path.to_string()),
            None => one("0".into(), "Notes".into()),
        },
        Key::Field(k) => match t.field(k) {
            Some(v) => one(format!("0{}", v.to_lowercase()), v.to_string()),
            None => one("9".into(), format!("(No {k})")),
        },
    }
}

fn children_of(note: &ParsedNote, line: u32, cfg: &TasksConfig) -> Vec<ChildOut> {
    note.items
        .iter()
        .filter(|i| i.parent == Some(line))
        .map(|i| ChildOut {
            line: i.line,
            raw: i.raw.clone(),
            text: i.text.clone(),
            status: i.task.as_ref().map(|t| t.status.to_string()),
            status_type: i.task.as_ref().map(|t| status_of(cfg, t.status).0),
            children: children_of(note, i.line, cfg),
        })
        .collect()
}

fn is_ancestor(note: &ParsedNote, ancestor: u32, mut line: u32) -> bool {
    let parents: HashMap<u32, Option<u32>> =
        note.items.iter().map(|i| (i.line, i.parent)).collect();
    while let Some(Some(p)) = parents.get(&line) {
        if *p == ancestor {
            return true;
        }
        line = *p;
    }
    false
}

/// Run a `tasks` query over the index.
pub fn run(index: &Index, source: &str, ctx: &Ctx) -> Output {
    run_over(index, source, ctx, false)
}

/// Run a query over the tasks in notes and, with `sources`, every source's as well (as if it
/// named them): for the Team tab's load and forecast (team.rs).
pub fn run_over(index: &Index, source: &str, ctx: &Ctx, sources: bool) -> Output {
    let (mut q, errors) = parse_query(source, ctx);
    q.names_source |= sources;
    let mut out = Output {
        errors,
        hide: q.hide.clone(),
        tree: q.tree,
        short: q.short,
        ..Default::default()
    };
    if !out.errors.is_empty() {
        return out;
    }
    let gf = ctx.cfg.global_filter.trim();
    let default_team = Team::default();
    let team = ctx.team.unwrap_or(&default_team);
    let mut all: Vec<TaskRef> = Vec::new();
    for (path, entry) in &index.files {
        let Some(note) = entry.note.as_deref() else {
            continue;
        };
        let mut from_note: Option<Vec<String>> = None;
        for item in &note.items {
            let Some(task) = &item.task else { continue };
            if !gf.is_empty() && !item.raw.contains(gf) {
                continue;
            }
            let (status, status_name, _) = status_of(ctx.cfg, task.status);
            let assignees = if task.assignees.is_empty() {
                from_note
                    .get_or_insert_with(|| resolve_all(team, &note_assignees(note)))
                    .clone()
            } else {
                resolve_all(team, &task.assignees)
            };
            all.push(TaskRef {
                path,
                item,
                task,
                note: Some(note),
                ext: None,
                status,
                status_name,
                urgency: urgency(task, ctx.today),
                assignees,
                hours: task.estimate.as_deref().and_then(|e| team.hours(e)),
            });
        }
    }
    // Tasks from sources, for a query that asks for them (`source is …`).
    if q.names_source {
        for src in index.sources.values() {
            for e in &src.tasks {
                all.push(TaskRef {
                    path: &src.title,
                    item: &e.item,
                    task: &e.task,
                    note: None,
                    ext: Some(e),
                    status: e.status_type,
                    status_name: e.status_name.clone(),
                    urgency: urgency(&e.task, ctx.today),
                    assignees: resolve_all(team, &e.task.assignees),
                    hours: e.task.estimate.as_deref().and_then(|x| team.hours(x)),
                });
            }
        }
    }
    let facts = Facts {
        not_done_ids: all
            .iter()
            .filter(|t| !t.status.is_done())
            .filter_map(|t| t.task.id.clone())
            .collect(),
        waited_on: all
            .iter()
            .filter(|t| !t.status.is_done())
            .flat_map(|t| t.task.depends_on.iter().cloned())
            .collect(),
        critical: Default::default(),
        index,
        cfg: ctx.cfg,
    };
    let mut hits: Vec<TaskRef> = all
        .into_iter()
        .filter(|t| !(q.exclude_sub_items && t.item.parent.is_some()))
        .filter(|t| q.names_source || t.ext.is_none())
        .filter(|t| q.filters.iter().all(|f| matches(f, t, ctx, &facts)))
        .collect();
    let defaults = [
        Key::Status,
        Key::Urgency,
        Key::Date(DateField::Due),
        Key::Priority,
        Key::Path,
    ];
    hits.sort_by(|a, b| {
        for (k, rev) in &q.sorts {
            let o = compare(k, a, b);
            let o = if *rev { o.reverse() } else { o };
            if o != Ordering::Equal {
                return o;
            }
        }
        for k in &defaults {
            let o = compare(k, a, b);
            if o != Ordering::Equal {
                return o;
            }
        }
        a.item.line.cmp(&b.item.line)
    });
    if let Some(n) = q.limit {
        hits.truncate(n);
    }
    out.total = hits.len();
    // Group (a task with several tags appears under each).
    let mut groups: BTreeMap<Vec<String>, (Vec<String>, Vec<&TaskRef>)> = BTreeMap::new();
    for t in &hits {
        let mut keys: Vec<(Vec<String>, Vec<String>)> = vec![(vec![], vec![])];
        for (k, rev) in &q.groups {
            let names = group_names(k, t);
            keys = keys
                .into_iter()
                .flat_map(|(ks, ns)| {
                    names.iter().map(move |(sk, n)| {
                        let mut ks = ks.clone();
                        // Reverse order by inverting the sort key's characters.
                        ks.push(if *rev {
                            sk.chars()
                                .map(|c| char::from_u32(0x10FFFF - c as u32).unwrap_or(c))
                                .collect()
                        } else {
                            sk.clone()
                        });
                        let mut ns = ns.clone();
                        ns.push(n.clone());
                        (ks, ns)
                    })
                })
                .collect();
        }
        for (ks, ns) in keys {
            let mut full = ks.clone();
            full.extend(ns.iter().cloned());
            groups.entry(full).or_insert_with(|| (ns, vec![])).1.push(t);
        }
    }
    for (_, (names, tasks)) in groups {
        let lines: HashSet<(&str, u32)> = tasks
            .iter()
            .filter(|t| t.note.is_some())
            .map(|t| (t.path, t.item.line))
            .collect();
        let mut list: Vec<TaskOut> = Vec::new();
        for t in tasks {
            if q.tree
                && let Some(note) = t.note
                && lines.iter().any(|(p, l)| {
                    *p == t.path && *l != t.item.line && is_ancestor(note, *l, t.item.line)
                })
            {
                continue;
            }
            if let Some(n) = q.limit_groups
                && list.len() >= n
            {
                break;
            }
            list.push(TaskOut {
                path: t.path.to_string(),
                line: t.item.line,
                raw: t.item.raw.clone(),
                status: t.task.status.to_string(),
                status_type: t.status,
                status_name: t.status_name.clone(),
                task: Task {
                    assignees: t.assignees.clone(),
                    ..t.task.clone()
                },
                heading: t.item.heading.clone(),
                urgency: t.urgency,
                children: match t.note {
                    Some(note) if q.tree => children_of(note, t.item.line, ctx.cfg),
                    _ => vec![],
                },
                hours: t.hours,
                source: t.ext.map(|e| e.source.clone()),
                item: t.ext.map(ItemOut::of),
            });
        }
        out.groups.push(Group { names, tasks: list });
    }
    if q.explain {
        out.explain = Some(
            source
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{FileEntry, parse_file};

    fn index(files: &[(&str, &str)]) -> Index {
        let mut idx = Index::default();
        for (p, t) in files {
            idx.insert(FileEntry::new(p.to_string(), 0, 0, None, parse_file(p, t)));
        }
        idx
    }

    fn run_q(idx: &Index, q: &str, path: Option<&str>) -> Output {
        let cfg = TasksConfig::default();
        let today = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        run(
            idx,
            q,
            &Ctx {
                today,
                query_path: path,
                this_date: None,
                cfg: &cfg,
                team: None,
            },
        )
    }

    #[test]
    fn blocked_and_blocking_follow_the_tasks_plugin() {
        let idx = index(&[(
            "Plan.md",
            "- [ ] open A 🆔 a\n- [ ] waits for A ⛔ a\n- [x] done, waits for A ⛔ a\n- [x] done B 🆔 b\n- [ ] waits for done B ⛔ b\n- [ ] C 🆔 c\n- [x] only a done task waits for C ⛔ c\n",
        )]);
        let q = |f: &str| descs(&run_q(&idx, f, None)).concat();
        assert_eq!(q("is blocked"), ["waits for A"]);
        assert_eq!(q("is blocking"), ["open A"]);
        assert!(q("is not blocked").contains(&"done, waits for A".to_string()));
        assert!(q("is not blocking").contains(&"C".to_string()));
    }

    #[test]
    fn is_critical_filters_the_critical_path() {
        let idx = index(&[(
            "Plan.md",
            "- [ ] first 🆔 f 📅 2026-12-01\n- [ ] side ⛔ f 📅 2026-12-03\n- [ ] last ⛔ f 📅 2026-12-09\n- [ ] alone 📅 2026-12-02\n",
        )]);
        let q = |f: &str| descs(&run_q(&idx, f, None)).concat();
        let mut on = q("is critical");
        on.sort();
        assert_eq!(on, ["first", "last"]);
        assert!(q("is not critical").contains(&"alone".to_string()));
    }

    fn descs(o: &Output) -> Vec<Vec<String>> {
        o.groups
            .iter()
            .map(|g| g.tasks.iter().map(|t| t.task.description.clone()).collect())
            .collect()
    }

    fn vault() -> Index {
        index(&[
            (
                "Daily/2026-11-26.md",
                "# Day\n- [ ] sched today  [scheduled:: 2026-11-26] [priority:: low]\n- [ ] sched later  [scheduled:: 2026-12-10]\n- [x] done one  [scheduled:: 2026-11-20]\n- [/] in progress  [scheduled:: 2026-11-01] [priority:: high]\n",
            ),
            (
                "Projects/Chores.md",
                "## Chores\n- [ ] dishes  [scheduled:: 2026-11-25]\n- [ ] vacuum #todo/later/home  [due:: 2026-12-01]\n",
            ),
            (
                "Projects/P.md",
                "## Plan\n- [ ] parent task #todo/later/moving  [due:: 2026-11-30] [priority:: high]\n    - note under it\n    - [ ] child task  [due:: 2026-12-02]\n- [ ] far away  [due:: 2027-01-01]\n- [?] question #todo/cs101\n- [-] cancelled  [due:: 2026-11-01]\n",
            ),
        ])
    }

    #[test]
    fn daily_template_queries() {
        let idx = vault();
        let q1 = "scheduled on or before 2026-11-26\nnot done\npreset hide_date_fields\npath does not include Projects/Chores.md\nsort by priority\nshow tree";
        let o = run_q(&idx, q1, Some("Daily/2026-11-26.md"));
        assert!(o.errors.is_empty(), "{:?}", o.errors);
        assert_eq!(descs(&o), vec![vec!["in progress", "sched today"]]);
        assert!(o.hide.contains(&"due date".to_string()) && o.tree);

        let q2 = "not done\ndue on or before in 2 weeks\npath does not include Projects/Chores.md\ngroup by due\nsort by priority\npreset hide_date_fields\nshow tree";
        let o = run_q(&idx, q2, None);
        assert_eq!(
            o.groups
                .iter()
                .map(|g| g.names[0].clone())
                .collect::<Vec<_>>(),
            vec!["2026-11-30 Monday", "2026-12-02 Wednesday"]
        );
        // The child task is due on another day, so it has its own group (its parent is not there).
        assert_eq!(
            descs(&o),
            vec![vec!["parent task #todo/later/moving"], vec!["child task"]]
        );
        let kids: Vec<_> = o.groups[0].tasks[0]
            .children
            .iter()
            .map(|c| c.text.clone())
            .collect();
        assert_eq!(
            kids,
            vec!["note under it", "child task  [due:: 2026-12-02]"]
        );

        let q3 = "scheduled on or before 2026-11-26\nnot done\npath includes Projects/Chores.md";
        assert_eq!(descs(&run_q(&idx, q3, None)), vec![vec!["dishes"]]);

        let q4 = "not done\npreset hide_date_fields\ntags include todo/later\nsort by priority\ngroup by tags\nshow tree";
        let o = run_q(&idx, q4, None);
        let names: Vec<_> = o.groups.iter().map(|g| g.names[0].clone()).collect();
        assert_eq!(names, vec!["#todo/later/home", "#todo/later/moving"]);
    }

    #[test]
    fn filters_booleans_and_errors() {
        let idx = vault();
        let o = run_q(&idx, "(due before 2026-12-01) AND NOT (done)", None);
        assert_eq!(descs(&o), vec![vec!["parent task #todo/later/moving"]]);
        let o = run_q(&idx, "filter by function task.status.symbol === '?'", None);
        assert_eq!(descs(&o), vec![vec!["question #todo/cs101"]]);
        let o = run_q(&idx, "done", None);
        assert_eq!(o.total, 2); // done and cancelled
        let o = run_q(&idx, "not done\npriority is high\nexclude sub-items", None);
        assert_eq!(o.total, 2);
        let o = run_q(
            &idx,
            "path includes {{query.file.path}}",
            Some("Projects/P.md"),
        );
        assert_eq!(o.total, 5);
        let o = run_q(
            &idx,
            "due before soonish\nfrobnicate\nfilter by function task.x > 1",
            None,
        );
        assert_eq!(o.errors.len(), 3);
        let o = run_q(&idx, "not done\nlimit 2\nsort by due", None);
        assert_eq!(o.total, 2);
    }

    #[test]
    fn reminder_filters_and_hiding() {
        let idx = index(&[(
            "R.md",
            "- [ ] Call [remind:: 2026-12-09 08:30]\n- [ ] Write\n- [ ] Draft [remind:: {{date}}]\n",
        )]);
        let o = run_q(&idx, "has reminder", None);
        assert_eq!(descs(&o), vec![vec!["Call"]]);
        assert_eq!(
            o.groups[0].tasks[0].task.remind.as_deref(),
            Some("2026-12-09 08:30")
        );
        let o = run_q(&idx, "no reminder", None);
        assert_eq!(o.total, 2);
        let o = run_q(&idx, "has reminder\nhide reminder", None);
        assert_eq!(
            (o.errors.len(), o.hide.clone()),
            (0, vec!["reminder".to_string()])
        );
    }

    #[test]
    fn date_expressions() {
        let cfg = TasksConfig::default();
        let today = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let this = NaiveDate::from_ymd_opt(2026, 1, 5);
        let ctx = Ctx {
            today,
            query_path: None,
            this_date: this,
            cfg: &cfg,
            team: None,
        };
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert_eq!(
            date_range("in 2 weeks", &ctx),
            Some((d("2026-12-10"), d("2026-12-10")))
        );
        assert_eq!(
            date_range("in two weeks", &ctx),
            Some((d("2026-12-10"), d("2026-12-10")))
        );
        assert_eq!(
            date_range("3 days ago", &ctx),
            Some((d("2026-11-23"), d("2026-11-23")))
        );
        assert_eq!(
            date_range("next week", &ctx),
            Some((d("2026-11-30"), d("2026-12-06")))
        );
        assert_eq!(
            date_range("this month", &ctx),
            Some((d("2026-11-01"), d("2026-11-30")))
        );
        assert_eq!(
            date_range("next monday", &ctx),
            Some((d("2026-11-30"), d("2026-11-30")))
        );
        assert_eq!(
            date_range("this.date", &ctx),
            Some((d("2026-01-05"), d("2026-01-05")))
        );
        assert_eq!(
            date_range("2026-11-01 2026-11-03", &ctx),
            Some((d("2026-11-01"), d("2026-11-03")))
        );
    }

    fn team_index() -> Index {
        let mut idx = index(&[
            (
                "Work.md",
                "- [ ] Draft [assignee:: jane] [estimate:: 4h] [project:: Atlas]\n\
                 - [ ] Review [assignee:: Jane Doe, joe] [estimate:: 1d]\n\
                 - [ ] Loose end\n\
                 - [ ] Mine [assignee:: me] [estimate:: 30m] [project:: Beacon]\n",
            ),
            (
                "Handover.md",
                "---\nassignee: \"[[Joe Bloggs]]\"\n---\n- [ ] Pack the boxes\n- [ ] Ship [assignee:: Jane]\n",
            ),
        ]);
        let mut t = crate::tasks::Task {
            description: "Fix the login page".into(),
            assignees: vec!["janedoe".into()],
            estimate: Some("2h".into()),
            ..Default::default()
        };
        t.due = NaiveDate::from_ymd_opt(2026, 11, 30);
        let e = ExternalTask::new("github:an-org/5", "PVTI_1", t, StatusType::InProgress);
        idx.sources.insert(
            "github:an-org/5".into(),
            std::sync::Arc::new(crate::sources::SourceTasks {
                name: "github:an-org/5".into(),
                title: "Roadmap".into(),
                tasks: vec![e],
                ..Default::default()
            }),
        );
        idx
    }

    fn team() -> Team {
        let cfg: crate::config::Config = toml::from_str(
            "[people.\"Jane Doe\"]\naliases = [\"Jane\"]\ngithub = \"janedoe\"\nteam = \"Platform\"\n\n\
             [people.\"Joe Bloggs\"]\naliases = [\"joe\"]\n",
        )
        .unwrap();
        let mut t = Team::from_config(&cfg);
        t.roster = t.roster.with_me("Joe Bloggs");
        t
    }

    fn run_t(idx: &Index, q: &str) -> Output {
        let cfg = TasksConfig::default();
        let team = team();
        run(
            idx,
            q,
            &Ctx {
                today: NaiveDate::from_ymd_opt(2026, 11, 26).unwrap(),
                query_path: None,
                this_date: None,
                cfg: &cfg,
                team: Some(&team),
            },
        )
    }

    fn tdescs(o: &Output) -> Vec<String> {
        assert!(o.errors.is_empty(), "{:?}", o.errors);
        o.groups
            .iter()
            .flat_map(|g| g.tasks.iter().map(|t| t.task.description.clone()))
            .collect()
    }

    #[test]
    fn assignees_resolve_through_the_roster() {
        let idx = team_index();
        let mut d = tdescs(&run_t(&idx, "assignee is Jane Doe\nsort by description"));
        d.sort();
        assert_eq!(d, vec!["Draft [project:: Atlas]", "Review", "Ship"]);
        // `me`, an alias, and the note's frontmatter for a task with none of its own.
        let mut d = tdescs(&run_t(&idx, "assignee is me"));
        d.sort();
        assert_eq!(
            d,
            vec!["Mine [project:: Beacon]", "Pack the boxes", "Review"]
        );
        assert_eq!(tdescs(&run_t(&idx, "no assignee")), vec!["Loose end"]);
        assert_eq!(tdescs(&run_t(&idx, "assignee in team platform")).len(), 3);
        assert_eq!(
            tdescs(&run_t(
                &idx,
                "assignee includes bloggs\nassignee is not jane"
            ))
            .len(),
            2
        );
        // Names come out as the roster has them; a task with two is in both groups.
        let o = run_t(&idx, "has assignee\ngroup by assignee");
        let names: Vec<_> = o
            .groups
            .iter()
            .map(|g| (g.names[0].clone(), g.tasks.len()))
            .collect();
        assert_eq!(
            names,
            vec![("Jane Doe".into(), 3), ("Joe Bloggs".into(), 3)]
        );
        let review = &o.groups[0]
            .tasks
            .iter()
            .find(|t| t.task.description == "Review")
            .unwrap();
        assert_eq!(review.task.assignees, vec!["Jane Doe", "Joe Bloggs"]);
    }

    #[test]
    fn estimates_and_fields() {
        let idx = team_index();
        assert_eq!(tdescs(&run_t(&idx, "estimate above 4h")), vec!["Review"]);
        assert_eq!(
            tdescs(&run_t(&idx, "estimate below 1h")),
            vec!["Mine [project:: Beacon]"]
        );
        assert_eq!(tdescs(&run_t(&idx, "no estimate")).len(), 3);
        let o = run_t(&idx, "has estimate\nsort by estimate reverse");
        assert_eq!(o.groups[0].tasks[0].hours, Some(8.0));
        assert_eq!(tdescs(&o)[0], "Review");
        assert_eq!(
            tdescs(&run_t(&idx, "field project is atlas")),
            vec!["Draft [project:: Atlas]"]
        );
        assert_eq!(tdescs(&run_t(&idx, "has field project")).len(), 2);
        assert_eq!(tdescs(&run_t(&idx, "no field project")).len(), 4);
        assert_eq!(tdescs(&run_t(&idx, "field project includes eac")).len(), 1);
        let o = run_t(&idx, "has field project\ngroup by field project");
        assert_eq!(
            o.groups
                .iter()
                .map(|g| g.names[0].as_str())
                .collect::<Vec<_>>(),
            ["Atlas", "Beacon"]
        );
        assert!(!run_t(&idx, "estimate above soon").errors.is_empty());
        assert!(!run_t(&idx, "assignee was jane").errors.is_empty());
    }

    #[test]
    fn sources_only_when_asked() {
        let idx = team_index();
        // Without a source statement: notes only, so existing blocks are unchanged.
        assert!(
            !tdescs(&run_t(&idx, "assignee is jane")).contains(&"Fix the login page".to_string())
        );
        assert_eq!(
            tdescs(&run_t(&idx, "source is github")),
            vec!["Fix the login page"]
        );
        assert_eq!(
            tdescs(&run_t(&idx, "source is github:an-org/5")),
            vec!["Fix the login page"]
        );
        assert_eq!(tdescs(&run_t(&idx, "source is notes")).len(), 6);
        assert_eq!(tdescs(&run_t(&idx, "source is any")).len(), 7);
        assert_eq!(tdescs(&run_t(&idx, "source is not notes")).len(), 1);
        assert_eq!(
            tdescs(&run_t(
                &idx,
                "(source is github) OR (path includes Handover)"
            ))
            .len(),
            3
        );
        // The login resolves to the person; the item says where it is.
        let o = run_t(&idx, "source is any\nassignee is Jane Doe\ngroup by source");
        assert_eq!(
            o.groups
                .iter()
                .map(|g| g.names[0].as_str())
                .collect::<Vec<_>>(),
            ["Notes", "Roadmap"]
        );
        let t = &o.groups[1].tasks[0];
        assert_eq!(
            (t.path.as_str(), t.source.as_deref(), t.status_type),
            ("Roadmap", Some("github:an-org/5"), StatusType::InProgress)
        );
        assert_eq!(t.item.as_ref().unwrap().id, "PVTI_1");
        assert_eq!(t.task.assignees, vec!["Jane Doe"]);
        assert_eq!(t.hours, Some(2.0));
    }
}
