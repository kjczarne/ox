//! Events (P25): what the calendar shows beside tasks. Three forms are read, all with Full
//! Calendar's names for the keys:
//!
//! - a list item without a checkbox: `- Dentist [date:: 2027-01-12] [startTime:: 14:00]`;
//! - a note whose frontmatter has them;
//! - a section of a note whose `meta` block has them (P26, sections.rs).
//!
//! A date alone never makes an event: it needs a start time, or `allDay: true`. An event may
//! repeat (`repeat`, in the words tasks use), always counted from its first day. A section of a
//! day's daily note with the same title as an event of that day is that event's notes.
//!
//! This file reads; `eventedit.rs` writes.

use crate::config::Config;
use crate::index::Index;
use crate::parse::{ListEvent, ParsedNote};
use crate::sections::Section;
use crate::tasks;
use crate::timeline::Settings;
use chrono::{Datelike, Duration, Months, NaiveDate, NaiveDateTime, Weekday};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A list item.
    Inline,
    Note,
    Section,
    /// From a calendar elsewhere, which Ox only reads (calendars/).
    Calendar,
}

/// An event as it is written, once however often it repeats.
#[derive(Clone, Debug)]
pub struct Def {
    pub kind: Kind,
    /// The list item's or heading's line; 0 for a note.
    pub line: u32,
    /// That line as it reads ("" for a note).
    pub raw: String,
    /// As Markdown, without its fields. Empty for a sitting of a task.
    pub title: String,
    /// Its first day: its own, else the note's. `own_date` says which.
    pub date: NaiveDate,
    pub own_date: bool,
    pub end_date: Option<NaiveDate>,
    /// Minutes from midnight.
    pub start: Option<u32>,
    pub end: Option<u32>,
    pub all_day: bool,
    pub repeat: Option<String>,
    /// A note that repeats in Full Calendar's own keys (`daysOfWeek`, `rrule`), read here in
    /// Ox's words: a change to its days writes it in those.
    pub foreign: bool,
    /// Full Calendar's `rrule`, when Ox has no words for it (`repeat` is then the rule as it is).
    pub rrule: Option<String>,
    pub skip: Vec<NaiveDate>,
    pub until: Option<NaiveDate>,
    pub remind: Option<String>,
    pub color: Option<String>,
    pub location: Option<String>,
    /// A note made from a calendar's event: the event's UID, and the day of its rule.
    pub ics: Option<(String, Option<NaiveDate>)>,
    /// `notes:: false`: it needs no notes, so `{{meetings}}` leaves it out.
    pub notes: bool,
    pub tags: Vec<String>,
    /// The task a list item is under, when it has no title of its own.
    pub task_line: Option<u32>,
    pub warning: Option<String>,
}

/// The section that holds the notes of an event on one day.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Notes {
    pub path: String,
    pub line: u32,
    pub raw: String,
    /// Something is written in it.
    pub written: bool,
    /// Its `meta` block sets the times for that day.
    pub times: bool,
}

/// The task an event is a sitting of.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Sitting {
    pub line: u32,
    pub raw: String,
    pub done: bool,
}

/// Where an event comes from that is not in the vault.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FromCalendar {
    pub id: String,
    pub name: String,
    pub uid: String,
    /// For one that repeats, the day its rule gave it.
    pub of_day: Option<NaiveDate>,
    pub url: Option<String>,
    pub description: Option<String>,
}

/// An event on one of its days.
#[derive(Serialize, Clone, Debug)]
pub struct Item {
    /// `path:line@day`, unique for each day of each event.
    pub key: String,
    pub path: String,
    pub line: u32,
    pub raw: String,
    pub kind: Kind,
    pub title: String,
    /// Its day by the rule: what a change to one day of a repeating event names.
    pub day: NaiveDate,
    pub date: NaiveDate,
    pub end_date: NaiveDate,
    /// `HH:MM`. No end: the default length.
    pub start: Option<String>,
    pub end: Option<String>,
    pub all_day: bool,
    pub repeat: Option<String>,
    /// The first and last day of a repeating event.
    pub first: NaiveDate,
    pub until: Option<NaiveDate>,
    pub remind: Option<String>,
    pub color: Option<String>,
    pub location: Option<String>,
    pub wants_notes: bool,
    pub tags: Vec<String>,
    pub notes: Option<Notes>,
    pub task: Option<Sitting>,
    pub warning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calendar: Option<FromCalendar>,
}

// ---------------------------------------------------------------------------------------------
// Values

pub fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim().get(..10)?, "%Y-%m-%d").ok()
}

/// `14:00`, `9:05:00`, `2:30 pm`, `9am`, as minutes from midnight.
pub fn parse_time(s: &str) -> Option<u32> {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(\d{1,2})(?::(\d{2})(?::\d{2})?)?\s*(am|pm)?$").unwrap()
    });
    let c = RE.captures(s.trim())?;
    let (mut h, m): (u32, u32) = (
        c[1].parse().ok()?,
        c.get(2).map_or(Some(0), |m| m.as_str().parse().ok())?,
    );
    match c.get(3).map(|x| x.as_str().to_lowercase()) {
        Some(x) => {
            if !(1..=12).contains(&h) {
                return None;
            }
            h = h % 12 + if x == "pm" { 12 } else { 0 };
        }
        // A bare number is not a time.
        None if c.get(2).is_none() => return None,
        None => {}
    }
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub fn hhmm(m: u32) -> String {
    format!("{:02}:{:02}", m / 60 % 24, m % 60)
}

/// A time in YAML: text, or the number that `14:00` without quotes is in YAML 1.1.
fn yaml_time(v: &Value) -> Option<u32> {
    match v {
        Value::String(s) => parse_time(s),
        Value::Number(n) => n.as_u64().map(|n| n as u32).filter(|n| *n < 24 * 60),
        _ => None,
    }
}

fn yaml_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn yaml_true(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => s.trim().eq_ignore_ascii_case("true"),
        _ => false,
    }
}

fn dates_of(s: &str) -> Vec<NaiveDate> {
    s.split([',', ' ', ';']).filter_map(parse_date).collect()
}

/// A title as shown, for comparing: links by the text they show, no tags, no emphasis, one case.
pub fn plain_title(s: &str) -> String {
    plain_name(s).to_lowercase()
}

/// A title as shown, for a file's name.
pub fn plain_name(s: &str) -> String {
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"!?\[\[(?:[^\]|]*\|)?([^\]|]*)\]\]").unwrap());
    static MD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"!?\[([^\]]*)\]\([^)]*\)").unwrap());
    let s = LINK.replace_all(s, "$1");
    let s = MD.replace_all(&s, "$1");
    without_tags(&s)
        .replace(['*', '`', '~', '='], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A title for a heading: as written, without its tags.
pub fn without_tags(s: &str) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(^|\s)#[^\s#\[\](),;]*[^\s\d#\[\](),;][^\s#\[\](),;]*").unwrap()
    });
    TAG.replace_all(s, "$1")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The times a task begins with (Day Planner's form: `09:00 - 10:30 Write`), and where the rest
/// of the text starts.
pub fn leading_time(text: &str) -> Option<(u32, Option<u32>, usize)> {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        const T: &str = r"\d{1,2}:\d{2}(?:\s*[ap]m)?|\d{1,2}\s*[ap]m";
        Regex::new(&format!(r"(?i)^\s*({T})(?:\s*[-–—]\s*({T}))?(?:\s+|$)")).unwrap()
    });
    let c = RE.captures(text)?;
    let start = parse_time(&c[1])?;
    let end = match c.get(2) {
        Some(m) => Some(parse_time(m.as_str())?),
        None => None,
    };
    Some((start, end, c[0].len()))
}

/// `09:00 - 10:30`, as it is written at the start of a task.
pub fn time_text(start: u32, end: Option<u32>) -> String {
    match end {
        Some(e) => format!("{} - {}", hhmm(start), hhmm(e)),
        None => hhmm(start),
    }
}

/// When a task with a time is planned.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TaskTime {
    pub date: NaiveDate,
    pub start: String,
    pub end: Option<String>,
    /// The task's description without the time.
    pub title: String,
}

/// The time a task's line begins with, where it counts: with a scheduled date, or in a daily
/// note under the planner heading (or anywhere in it, without one).
pub fn planned(
    item: &tasks::ListItem,
    task: &tasks::Task,
    daily: Option<NaiveDate>,
    s: &Settings,
) -> Option<TaskTime> {
    let (start, end, at) = leading_time(&task.description)?;
    let want = s.planner_heading.trim().trim_start_matches('#').trim();
    let under = want.is_empty()
        || item
            .heading
            .as_deref()
            .is_some_and(|h| h.trim().eq_ignore_ascii_case(want));
    let date = task.scheduled.or(daily.filter(|_| under))?;
    Some(TaskTime {
        date,
        start: hhmm(start),
        end: end.map(hhmm),
        title: task.description[at..].to_string(),
    })
}

// ---------------------------------------------------------------------------------------------
// Reading

pub(crate) static FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\[(]([A-Za-z][\w-]*)::\s*((?:\[\[[^\]]*\]\]|[^\])\[])*?)\s*[\])]").unwrap()
});
static LIST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+").unwrap());
static BLOCK_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)\^[A-Za-z0-9-]+\s*$").unwrap());
pub(crate) static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)#([^\s#\[\](),;]+)").unwrap());

/// The keys that make up an event, which are not part of its title.
pub(crate) const KEYS: [&str; 14] = [
    "date",
    "starttime",
    "endtime",
    "enddate",
    "allday",
    "repeat",
    "skipdates",
    "endrecur",
    "remind",
    "color",
    "location",
    "notes",
    "type",
    "completed",
];

/// Whether a list item could be an event: looked at for every line, so it is quick.
pub fn may_be_event(text: &str) -> bool {
    text.contains("::") && {
        let l = text.to_ascii_lowercase();
        l.contains("starttime::") || l.contains("allday::")
    }
}

struct Fields<'a>(&'a dyn Fn(&str) -> Option<Value>);

impl Fields<'_> {
    fn time(&self, k: &str) -> Option<u32> {
        (self.0)(k).as_ref().and_then(yaml_time)
    }
    fn date(&self, k: &str) -> Option<NaiveDate> {
        (self.0)(k)?.as_str().and_then(parse_date)
    }
    fn text(&self, k: &str) -> Option<String> {
        (self.0)(k).as_ref().and_then(yaml_text)
    }
    fn dates(&self, k: &str) -> Vec<NaiveDate> {
        match (self.0)(k) {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|v| v.as_str().and_then(parse_date))
                .collect(),
            Some(Value::String(s)) => dates_of(&s),
            _ => vec![],
        }
    }

    /// The event these make, unless there is no time and no day.
    fn def(&self, kind: Kind, day: Option<NaiveDate>) -> Option<Def> {
        let start = self.time("startTime");
        let all_day = (self.0)("allDay").as_ref().is_some_and(yaml_true);
        if start.is_none() && !all_day {
            return None;
        }
        let own = self.date("date");
        let date = own.or(day)?;
        Some(Def {
            kind,
            line: 0,
            raw: String::new(),
            title: String::new(),
            date,
            own_date: own.is_some(),
            end_date: self.date("endDate").filter(|e| *e >= date),
            start: start.filter(|_| !all_day),
            end: self.time("endTime").filter(|_| !all_day),
            all_day,
            repeat: self.text("repeat"),
            foreign: false,
            rrule: None,
            location: self.text("location"),
            ics: self.text("icsUid").map(|uid| (uid, self.date("icsDay"))),
            skip: self.dates("skipDates"),
            until: self.date("endRecur"),
            remind: self.text("remind"),
            color: self.text("color"),
            notes: !(self.0)("notes").is_some_and(|v| {
                v == Value::Bool(false)
                    || v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("false"))
            }),
            tags: vec![],
            task_line: None,
            warning: None,
        })
    }
}

fn from_json(v: Option<&Value>, key: &str) -> Option<Value> {
    v?.as_object()?
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.clone())
}

fn check_repeat(d: &mut Def) {
    if let Some(r) = &d.repeat
        && d.rrule.is_none()
        && next_after(r, d.date).is_none()
    {
        d.warning = Some(format!("Ox does not understand this repeat: {r}"));
        d.repeat = None;
    }
}

/// A list item's text without the marker, its event fields and its block ID.
pub fn inline_title(raw: &str) -> String {
    let body = LIST.find(raw).map_or(raw, |m| &raw[m.end()..]);
    let s = FIELD.replace_all(body, |c: &regex::Captures| {
        if KEYS.contains(&c[1].to_ascii_lowercase().as_str()) {
            String::new()
        } else {
            c[0].to_string()
        }
    });
    BLOCK_ID
        .replace(&s, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn inline(e: &ListEvent, day: Option<NaiveDate>) -> Option<Def> {
    let mut found: Vec<(String, String)> = vec![];
    for c in FIELD.captures_iter(&e.raw) {
        found.push((c[1].to_string(), c[2].trim().to_string()));
    }
    let get = |k: &str| {
        found
            .iter()
            .find(|(x, _)| x.eq_ignore_ascii_case(k))
            .map(|(_, v)| Value::String(v.clone()))
    };
    let mut d = Fields(&get).def(Kind::Inline, day)?;
    d.line = e.line;
    d.raw = e.raw.clone();
    d.title = inline_title(&e.raw);
    d.tags = tags_in(&d.title);
    if d.title.is_empty() {
        d.task_line = e.task;
    }
    check_repeat(&mut d);
    Some(d)
}

fn tags_in(s: &str) -> Vec<String> {
    TAG.captures_iter(s).map(|c| c[1].to_string()).collect()
}

const DAY_LETTERS: [(char, &str); 7] = [
    ('M', "monday"),
    ('T', "tuesday"),
    ('W', "wednesday"),
    ('R', "thursday"),
    ('F', "friday"),
    ('S', "saturday"),
    ('U', "sunday"),
];

/// A note's name as a title, without the date it begins with.
pub fn name_title(path: &str) -> String {
    static DATE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2}[\s_-]*").unwrap());
    let name = crate::index::strip_markdown_ext(path.rsplit('/').next().unwrap_or(path));
    let t = DATE.replace(name, "");
    if t.trim().is_empty() {
        name.to_string()
    } else {
        t.trim().to_string()
    }
}

fn of_note(path: &str, note: &ParsedNote) -> Option<Def> {
    let fm = note.frontmatter.as_ref()?;
    let get = |k: &str| from_json(Some(fm), k);
    let f = Fields(&get);
    let kind = f.text("type").unwrap_or_default();
    // A note with a `startDate` or `daysOfWeek` has its first day there.
    let base = match kind.as_str() {
        "recurring" => Some(
            f.date("startRecur")
                .unwrap_or_else(|| NaiveDate::from_ymd_opt(2000, 1, 1).unwrap()),
        ),
        "rrule" => f.date("startDate"),
        _ => None,
    };
    let mut d = f.def(Kind::Note, base)?;
    d.title = f.text("title").unwrap_or_else(|| name_title(path));
    d.tags = note.tags.clone();
    if kind == "recurring" {
        let days = match get("daysOfWeek") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|v| v.as_str()?.trim().chars().next())
                .collect(),
            Some(Value::String(s)) => s.chars().collect(),
            _ => Vec::new(),
        };
        let names: Vec<&str> = DAY_LETTERS
            .iter()
            .filter(|(c, _)| days.iter().any(|x| x.eq_ignore_ascii_case(c)))
            .map(|(_, n)| *n)
            .collect();
        if !names.is_empty() && d.repeat.is_none() {
            let rule = format!("every {}", names.join(" and "));
            d.date = tasks::next_date(&rule, d.date.pred_opt()?)?;
            d.repeat = Some(rule);
            d.foreign = true;
        }
    } else if kind == "rrule" && d.repeat.is_none() {
        let rule = f.text("rrule").unwrap_or_default();
        if let Some(w) = crate::calendars::words(&rule, d.date) {
            d.date = w.first;
            d.until = d.until.or(w.until);
            d.repeat = Some(w.repeat);
            d.foreign = true;
        } else if let Some(first) =
            crate::calendars::days_of(&rule, d.date, d.date, d.date + Duration::days(366 * 8))
                .and_then(|l| l.first().copied())
        {
            d.date = first;
            d.repeat = Some(rule.clone());
            d.rrule = Some(rule);
        } else {
            d.warning = Some(format!(
                "Only its first day is shown: Ox cannot work out this rrule: {rule}"
            ));
        }
    }
    check_repeat(&mut d);
    Some(d)
}

/// The event a section is by itself, whatever it matches.
fn of_section(s: &Section, day: Option<NaiveDate>) -> Option<Def> {
    let get = |k: &str| from_json(s.meta.as_ref(), k);
    let mut d = Fields(&get).def(Kind::Section, day)?;
    d.line = s.line;
    d.raw = s.raw.clone();
    d.title = s.title.clone();
    d.tags = tags_in(&s.title);
    if let Some(m) = &s.meta {
        for t in ["tags", "tag"] {
            match from_json(Some(m), t) {
                Some(Value::Array(a)) => d
                    .tags
                    .extend(a.iter().filter_map(|v| v.as_str().map(str::to_string))),
                Some(Value::String(v)) => d.tags.extend(v.split([',', ' ']).map(str::to_string)),
                _ => {}
            }
        }
    }
    check_repeat(&mut d);
    Some(d)
}

/// The day a note stands for: a daily note's, else its frontmatter's `date`.
pub fn note_day(cfg: &Config, path: &str, note: &ParsedNote) -> Option<NaiveDate> {
    crate::daily::date_of(&cfg.daily, path).or_else(|| {
        note.frontmatter
            .as_ref()?
            .get("date")?
            .as_str()
            .and_then(parse_date)
    })
}

/// Every event written in a note.
pub fn defs(cfg: &Config, path: &str, note: &ParsedNote) -> Vec<Def> {
    let day = note_day(cfg, path, note);
    let mut out: Vec<Def> = of_note(path, note).into_iter().collect();
    out.extend(note.events.iter().filter_map(|e| inline(e, day)));
    out.extend(note.sections.iter().filter_map(|s| of_section(s, day)));
    out
}

// ---------------------------------------------------------------------------------------------
// Repeats

fn add_months(d: NaiveDate, n: u32) -> Option<NaiveDate> {
    d.checked_add_months(Months::new(n))
}

/// How many months a rule without a named day steps by (`every 2 months` → 2, `every year` →
/// 12): those are counted from the first day each time, so the 31st does not become the 28th.
fn plain_months(rule: &str) -> Option<u32> {
    static RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^every\s+(?:(\w+)\s+)?(month|year)s?$").unwrap());
    let c = RE.captures(rule.trim())?;
    // The words for numbers are next_date's; ask it how far it steps from the first of a month.
    let a = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap();
    let b = tasks::next_date(&c[0], a)?;
    Some((b.year() - a.year()) as u32 * 12 + b.month() - a.month())
}

/// The days an event is on that touch `from..=to`, by its rule, without those it skips.
pub fn days(d: &Def, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    let span = d.end_date.map_or(0, |e| (e - d.date).num_days())
        + i64::from(d.end.is_some_and(|e| d.start.is_some_and(|s| e < s)));
    let first_wanted = from - Duration::days(span);
    let until = d.until.map_or(to, |u| u.min(to));
    let Some(rule) = &d.repeat else {
        if d.date >= first_wanted && d.date <= to {
            return vec![d.date];
        }
        return vec![];
    };
    let mut out = match &d.rrule {
        Some(_) if first_wanted > until => vec![],
        Some(r) => crate::calendars::days_of(r, d.date, first_wanted, until).unwrap_or_default(),
        None => rule_days(rule, d.date, first_wanted, until),
    };
    out.retain(|x| !d.skip.contains(x));
    out
}

/// The days between two that a rule gives, counted from its first day.
pub(crate) fn rule_days(
    rule: &str,
    first: NaiveDate,
    from: NaiveDate,
    until: NaiveDate,
) -> Vec<NaiveDate> {
    let mut out = vec![];
    let mut add = |x: NaiveDate| {
        if x >= from && x <= until {
            out.push(x);
        }
    };
    if let Some(n) = plain_months(rule) {
        for k in 0..4000u32 {
            match add_months(first, n * k) {
                Some(x) if x <= until => add(x),
                _ => break,
            }
        }
        return out;
    }
    let mut at = first;
    add(at);
    for _ in 0..20_000 {
        match next_after(rule, at) {
            Some(next) if next <= until => {
                add(next);
                at = next;
            }
            _ => break,
        }
    }
    out
}

/// The next day of a rule. A month without a fifth Friday is stepped over.
pub fn next_after(rule: &str, day: NaiveDate) -> Option<NaiveDate> {
    let mut at = day;
    for _ in 0..12 {
        match tasks::next_date(rule, at) {
            Some(n) if n > day => return Some(n),
            _ => at = at.with_day(1).and_then(|x| add_months(x, 1))?,
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------
// The events of some days

fn item(path: &str, d: &Def, day: NaiveDate) -> Item {
    let span = d.end_date.map_or(0, |e| (e - d.date).num_days());
    let over = d
        .end
        .is_some_and(|e| d.start.is_some_and(|s| e <= s && span == 0 && e != s));
    Item {
        key: format!("{path}:{}@{day}", d.line),
        path: path.to_string(),
        line: d.line,
        raw: d.raw.clone(),
        kind: d.kind,
        title: d.title.clone(),
        day,
        date: day,
        end_date: day + Duration::days(span + i64::from(over)),
        start: d.start.map(hhmm),
        end: d.end.filter(|e| Some(*e) != d.start || span > 0).map(hhmm),
        all_day: d.all_day,
        repeat: d.repeat.clone(),
        first: d.date,
        until: d.until,
        remind: d.remind.clone(),
        color: d.color.clone(),
        location: d.location.clone(),
        wants_notes: d.notes,
        tags: d.tags.clone(),
        notes: None,
        task: None,
        warning: d.warning.clone(),
        calendar: None,
    }
}

/// The events on the days `from..=to`, each with its notes in the day's daily note, in order.
pub fn list(index: &Index, cfg: &Config, from: NaiveDate, to: NaiveDate) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    // Sections of daily notes, which may be the notes of an event on their day.
    let mut sections: Vec<(NaiveDate, &str, &Section)> = vec![];
    // Notes made from a calendar's events: the event is shown once, by the calendar, which knows
    // when it was moved; the note is its notes. One that is gone from there is the note's own.
    let mut made: Vec<(Def, &str)> = vec![];
    for (path, entry) in &index.files {
        let Some(note) = entry.note.as_deref() else {
            continue;
        };
        let has_meta = note.sections.iter().any(|s| s.meta.is_some());
        let daily = crate::daily::date_of(&cfg.daily, path);
        if note.events.is_empty() && note.frontmatter.is_none() && !has_meta && daily.is_none() {
            continue;
        }
        let day = daily.or_else(|| note_day(cfg, path, note));
        if let Some(d) = of_note(path, note) {
            if let Some((uid, on)) = &d.ics
                && index.calendars.iter().any(|c| c.holds(uid, *on))
            {
                made.push((d, path));
            } else {
                out.extend(days(&d, from, to).into_iter().map(|x| item(path, &d, x)));
            }
        }
        for e in &note.events {
            let Some(mut d) = inline(e, day) else {
                continue;
            };
            let mut sitting = None;
            if let Some(line) = d.task_line
                && let Some(it) = note.items.iter().find(|i| i.line == line)
                && let Some(t) = &it.task
            {
                let text = &t.description;
                d.title = text[leading_time(text).map_or(0, |x| x.2)..].to_string();
                d.tags = t.tags.clone();
                d.notes = false;
                sitting = Some(Sitting {
                    line,
                    raw: it.raw.clone(),
                    done: tasks::status_of(&cfg.tasks, t.status).0.is_done(),
                });
            }
            for x in days(&d, from, to) {
                let mut i = item(path, &d, x);
                i.task = sitting.clone();
                out.push(i);
            }
        }
        for s in &note.sections {
            match daily {
                Some(day) => {
                    let day = from_json(s.meta.as_ref(), "date")
                        .and_then(|v| v.as_str().and_then(parse_date))
                        .unwrap_or(day);
                    sections.push((day, path, s));
                }
                None => {
                    if let Some(d) = of_section(s, day) {
                        for x in days(&d, from, to) {
                            let mut i = item(path, &d, x);
                            i.notes = Some(notes_of(path, s));
                            out.push(i);
                        }
                    }
                }
            }
        }
    }
    for c in &index.calendars {
        for mut i in c.items(from, to) {
            let of_day = i.calendar.as_ref().and_then(|c| c.of_day);
            let mine = made.iter().find(|(d, _)| {
                d.ics
                    .as_ref()
                    .is_some_and(|(uid, on)| *uid == i.raw && (on.is_none() || *on == of_day))
            });
            if let Some((d, path)) = mine {
                i.remind = d.remind.clone();
                i.notes = Some(Notes {
                    path: path.to_string(),
                    line: 0,
                    raw: String::new(),
                    written: true,
                    times: false,
                });
            }
            out.push(i);
        }
    }
    // Two events with one title on a day go with the sections in order, by time.
    out.sort_by(order);
    for (day, path, s) in sections {
        if day >= from && day <= to {
            let title = plain_title(&match_title(s));
            let hit = out.iter_mut().find(|i| {
                i.day == day
                    && i.notes.is_none()
                    && i.task.is_none()
                    && !title.is_empty()
                    && plain_title(&i.title) == title
            });
            if let Some(i) = hit {
                let get = |k: &str| from_json(s.meta.as_ref(), k);
                let f = Fields(&get);
                let mut n = notes_of(path, s);
                if let Some(start) = f.time("startTime") {
                    n.times = true;
                    let end = f.time("endTime").or_else(|| {
                        // Only the start moved: as long as it was.
                        let a = i.start.as_deref().and_then(parse_time)?;
                        let b = i.end.as_deref().and_then(parse_time)?;
                        Some((start + (b + 1440 - a) % 1440) % 1440)
                    });
                    i.start = Some(hhmm(start));
                    i.end = end.map(hhmm);
                    i.all_day = false;
                    i.end_date = i.date + Duration::days(i64::from(end.is_some_and(|e| e < start)));
                }
                i.notes = Some(n);
                continue;
            }
        }
        if let Some(d) = of_section(s, Some(day)) {
            for x in days(&d, from, to) {
                let mut i = item(path, &d, x);
                i.notes = Some(notes_of(path, s));
                out.push(i);
            }
        }
    }
    out.sort_by(order);
    out
}

fn order(a: &Item, b: &Item) -> std::cmp::Ordering {
    (
        a.date,
        a.start.as_deref().unwrap_or(""),
        &a.end,
        &a.path,
        a.line,
    )
        .cmp(&(
            b.date,
            b.start.as_deref().unwrap_or(""),
            &b.end,
            &b.path,
            b.line,
        ))
}

/// What a section is matched by: the event it names, else its title.
fn match_title(s: &Section) -> String {
    s.get("event")
        .and_then(yaml_text)
        .unwrap_or_else(|| s.title.clone())
}

fn notes_of(path: &str, s: &Section) -> Notes {
    Notes {
        path: path.to_string(),
        line: s.line,
        raw: s.raw.clone(),
        written: s.has_text,
        times: false,
    }
}

/// The day's meetings, for a new daily note and `events()`: events with a time that want notes.
pub fn meetings(index: &Index, cfg: &Config, day: NaiveDate) -> Vec<Item> {
    list(index, cfg, day, day)
        .into_iter()
        .filter(|i| i.day == day && !i.all_day && i.wants_notes && i.task.is_none())
        .collect()
}

/// A meeting as a heading.
pub fn heading(level: usize, title: &str) -> String {
    format!("{} {}", "#".repeat(level.clamp(1, 6)), without_tags(title))
}

/// Sections of a daily note that name an event (`event:`) which that day does not have.
pub fn lint_note(
    index: &Index,
    cfg: &Config,
    path: &str,
    note: &ParsedNote,
) -> Vec<crate::lint::Diagnostic> {
    let named: Vec<&Section> = note
        .sections
        .iter()
        .filter(|s| s.get("event").and_then(yaml_text).is_some())
        .collect();
    let bad = |s: &Section, message: String, severity| crate::lint::Diagnostic {
        line: s.line,
        col: 0,
        end_line: s.line,
        end_col: s.raw.encode_utf16().count() as u32,
        severity,
        source: "calendar",
        code: None,
        message,
        key: None,
    };
    let mut out = vec![];
    for s in named {
        let day = s
            .get("date")
            .and_then(|v| v.as_str().and_then(parse_date))
            .or_else(|| crate::daily::date_of(&cfg.daily, path));
        let event = match_title(s);
        if s.get("startTime").is_some() || s.get("allDay").is_some_and(yaml_true) {
            continue;
        }
        let there = day.is_some_and(|day| {
            list(index, cfg, day, day)
                .iter()
                .any(|i| plain_title(&i.title) == plain_title(&event))
        });
        if !there {
            out.push(bad(
                s,
                match day {
                    Some(d) => format!("No event called “{event}” on {d}"),
                    None => {
                        format!("`event: {event}` counts only in a daily note, and this is not one")
                    }
                },
                crate::lint::Severity::Warning,
            ));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Reminders

/// When a reminder for an event comes, as reminders are written: a date, or a date and a time.
/// `start-15m`, `start-1h`, `start-1d`, `start-1d 17:00`, `start`, or a date and time as on a
/// task.
pub fn remind_at(remind: &str, date: NaiveDate, start: Option<u32>) -> Option<String> {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(?:start|date)?\s*(?:([+-])\s*(\d{1,4})\s*(m|min|mins|minutes?|h|hours?|d|days?|w|weeks?))?(?:\s+(?:at\s+)?(\d{1,2}:\d{2}))?$",
        )
        .unwrap()
    });
    let s = remind.trim();
    if s.is_empty() {
        return None;
    }
    let Some(c) = RE.captures(s) else {
        return tasks::parse_remind(s).filter(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    };
    let n: i64 = c.get(2).map_or(Some(0), |m| m.as_str().parse().ok())?;
    let n = if c.get(1).is_some_and(|x| x.as_str() == "-") {
        -n
    } else {
        n
    };
    let unit = c.get(3).map_or("m".into(), |x| x.as_str().to_lowercase());
    let by = match unit.chars().next()? {
        'm' => Duration::minutes(n),
        'h' => Duration::hours(n),
        'd' => Duration::days(n),
        _ => Duration::weeks(n),
    };
    let whole_days = matches!(unit.chars().next()?, 'd' | 'w') || n == 0;
    if let Some(t) = c.get(4) {
        let t = parse_time(t.as_str())?;
        return Some(format!("{} {}", (date + by).format("%Y-%m-%d"), hhmm(t)));
    }
    match start {
        // An all-day event has no hour to count from: the day alone, at the usual time.
        None if whole_days => Some((date + by).format("%Y-%m-%d").to_string()),
        _ => {
            let at = at(date, start.unwrap_or(0)) + by;
            Some(at.format("%Y-%m-%d %H:%M").to_string())
        }
    }
}

fn at(date: NaiveDate, minutes: u32) -> NaiveDateTime {
    date.and_hms_opt(minutes / 60 % 24, minutes % 60, 0)
        .unwrap()
}

/// Reminders of the events of the coming days that are not over.
pub fn reminders(
    index: &Index,
    cfg: &Config,
    now: NaiveDateTime,
) -> Vec<crate::reminders::Reminder> {
    let today = now.date();
    let mut out = vec![];
    // Far enough ahead for a reminder a few weeks before.
    for i in list(
        index,
        cfg,
        today - Duration::days(1),
        today + Duration::days(35),
    ) {
        let Some(r) = &i.remind else { continue };
        let start = i.start.as_deref().and_then(parse_time);
        let ends = match (i.end.as_deref().and_then(parse_time), start) {
            (Some(e), _) => at(i.end_date, e),
            (None, Some(s)) => at(i.end_date, s) + Duration::minutes(30),
            _ => at(i.end_date, 0) + Duration::days(1),
        };
        if ends < now {
            continue;
        }
        let Some(when) = remind_at(r, i.date, start) else {
            continue;
        };
        out.push(crate::reminders::Reminder {
            // A calendar's event is reminded of by the note made from it.
            path: match &i.notes {
                Some(n) if i.kind == Kind::Calendar => n.path.clone(),
                _ => i.path.clone(),
            },
            line: i.line,
            raw: i.raw.clone(),
            description: i.title.clone(),
            status: " ".into(),
            remind: when,
            rule: Some(r.clone()),
            due: None,
            scheduled: None,
            start: Some(i.date),
            priority: "none",
            recurrence: i.repeat.clone(),
            event: Some(crate::reminders::EventTime {
                date: i.date,
                start: i.start.clone(),
                end: i.end.clone(),
            }),
        });
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Moving a repeat

const WEEKDAY_NAMES: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

fn weekday_name(w: Weekday) -> String {
    let n = WEEKDAY_NAMES[w.num_days_from_monday() as usize];
    format!("{}{}", n[..1].to_uppercase(), &n[1..])
}

fn is_weekday_word(w: &str, d: Weekday) -> bool {
    let w = w.trim_end_matches(',').to_lowercase();
    let n = WEEKDAY_NAMES[d.num_days_from_monday() as usize];
    n == w || (w.len() >= 3 && n.starts_with(&w))
}

fn ordinal(n: u32) -> String {
    let s = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{s}")
}

/// A rule for an event whose day `from` moves to `to`: `every week on Tuesday` moved to a
/// Wednesday is `every week on Wednesday`. Rules that name no day stay as they are.
pub fn shift_rule(rule: &str, from: NaiveDate, to: NaiveDate) -> String {
    if from == to {
        return rule.to_string();
    }
    let words: Vec<&str> = rule.split_whitespace().collect();
    let monthly = words.iter().any(|w| w.to_lowercase().starts_with("month"));
    let named = words.iter().any(|w| is_weekday_word(w, from.weekday()));
    if monthly {
        let Some(on) = words.iter().position(|w| w.eq_ignore_ascii_case("on")) else {
            return rule.to_string();
        };
        let head = words[..on].join(" ");
        if named {
            const NTH: [&str; 5] = ["first", "second", "third", "fourth", "fifth"];
            let last = words.iter().any(|w| w.eq_ignore_ascii_case("last"));
            let ends = (to + Duration::days(7)).month() != to.month();
            let nth = if (last && ends) || to.day() > 28 {
                "last"
            } else {
                NTH[(to.day() as usize - 1) / 7]
            };
            return format!("{head} on the {nth} {}", weekday_name(to.weekday()));
        }
        return format!("{head} on the {}", ordinal(to.day()));
    }
    if !named || from.weekday() == to.weekday() {
        return rule.to_string();
    }
    let there = words.iter().any(|w| is_weekday_word(w, to.weekday()));
    if there {
        return rule.to_string();
    }
    words
        .iter()
        .map(|w| {
            if is_weekday_word(w, from.weekday()) {
                let name = weekday_name(to.weekday());
                let name = if w.starts_with(|c: char| c.is_lowercase()) {
                    name.to_lowercase()
                } else {
                    name
                };
                format!("{name}{}", if w.ends_with(',') { "," } else { "" })
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Where a day of the series goes when `from` moves to `to`, under the new rule: for its first
/// day and the days it skips.
pub fn shift_day(
    day: NaiveDate,
    rule: &str,
    new_rule: &str,
    from: NaiveDate,
    to: NaiveDate,
) -> NaiveDate {
    let moved = day + (to - from);
    let words: Vec<String> = rule.split_whitespace().map(str::to_lowercase).collect();
    if words.iter().any(|w| w.starts_with("month")) && words.iter().any(|w| w == "on") {
        // That month's day by the new rule: the next one after the end of the month before.
        let step = plain_months(
            &new_rule[..new_rule
                .to_lowercase()
                .find(" on ")
                .unwrap_or(new_rule.len())],
        )
        .unwrap_or(1);
        return moved
            .with_day(1)
            .and_then(|m| m.checked_sub_months(Months::new(step)))
            .and_then(|m| tasks::next_date(new_rule, m))
            .unwrap_or(moved);
    }
    let days = WEEKDAY_NAMES
        .iter()
        .filter(|n| {
            words.iter().any(|w| {
                w.trim_end_matches(',').len() >= 3 && n.starts_with(w.trim_end_matches(','))
            })
        })
        .count();
    // A rule for several weekdays: only the one that moved does.
    if days > 1 && day.weekday() != from.weekday() {
        return day;
    }
    moved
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

    fn cfg() -> Config {
        let mut c = Config::default();
        c.daily.folder = "Daily".into();
        c
    }

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn show(files: &[(&str, &str)], from: &str, to: &str) -> Vec<String> {
        list(&index(files), &cfg(), d(from), d(to))
            .iter()
            .map(|i| {
                let t = match (&i.start, &i.end) {
                    (Some(a), Some(b)) => format!("{a}-{b}"),
                    (Some(a), None) => a.clone(),
                    _ => "all day".into(),
                };
                let to = if i.end_date > i.date {
                    format!("..{}", i.end_date)
                } else {
                    String::new()
                };
                format!("{}{to} {t} {}", i.date, i.title)
            })
            .collect()
    }

    #[test]
    fn what_is_an_event() {
        let files = [
            (
                "Daily/2027-01-12.md",
                "- Dentist [startTime:: 14:00] [endTime:: 15:00]\n- no time [date:: 2027-01-12]\n- [ ] a task [startTime:: 9:00]\n- Fair #work [allDay:: true] [endDate:: 2027-01-14] ^x\n- off [allDay:: false]\n```\n- code [startTime:: 9:00]\n```\n- Night (startTime:: 11pm) (endTime:: 1:00)\n\n## Review\n\n```meta\nstartTime: 16:00\n```\n",
            ),
            (
                "A.md",
                "- no day [startTime:: 9:00]\n- Call [date:: 2027-01-13] [startTime:: 9:00] [endTime:: 9:00]\n",
            ),
            (
                "Events/2027-01-12 Kick-off.md",
                "---\ndate: 2027-01-12\nstartTime: 600\n---\n",
            ),
            ("Only a date.md", "---\ndate: 2027-01-12\n---\n"),
            (
                "Minutes.md",
                "---\ndate: 2027-01-12\n---\n## Board {startTime=08:00 endTime=08:30}\n",
            ),
        ];
        assert_eq!(
            show(&files, "2027-01-12", "2027-01-13"),
            [
                "2027-01-12..2027-01-14 all day Fair #work",
                "2027-01-12 08:00-08:30 Board",
                "2027-01-12 10:00 Kick-off",
                "2027-01-12 14:00-15:00 Dentist",
                "2027-01-12 16:00 Review",
                "2027-01-12..2027-01-13 23:00-01:00 Night",
                "2027-01-13 09:00 Call",
            ]
        );
        // One that began before still touches the day.
        assert_eq!(show(&files, "2027-01-14", "2027-01-14").len(), 1);
        assert_eq!(show(&files, "2027-01-13", "2027-01-13").len(), 3);
    }

    #[test]
    fn repeats_count_from_the_first_day() {
        let on = |rule: &str, first: &str, from: &str, to: &str| -> Vec<String> {
            let line = format!("- x [repeat:: {rule}] [date:: {first}] [startTime:: 9:00]\n");
            list(&index(&[("A.md", &line)]), &cfg(), d(from), d(to))
                .iter()
                .map(|i| i.date.to_string())
                .collect()
        };
        assert_eq!(
            on("every month", "2027-01-31", "2027-02-01", "2027-05-31"),
            ["2027-02-28", "2027-03-31", "2027-04-30", "2027-05-31"]
        );
        assert_eq!(
            on(
                "every 2 weeks on Tuesday",
                "2027-01-05",
                "2027-01-01",
                "2027-02-10"
            ),
            ["2027-01-05", "2027-01-19", "2027-02-02"]
        );
        assert_eq!(
            on(
                "every month on the fifth Friday",
                "2027-01-29",
                "2027-01-01",
                "2027-07-31"
            ),
            ["2027-01-29", "2027-04-30", "2027-07-30"]
        );
        assert_eq!(
            on("every year", "2024-02-29", "2027-01-01", "2028-12-31"),
            ["2027-02-28", "2028-02-29"]
        );
        assert_eq!(
            on("every day", "2000-01-01", "2027-01-01", "2027-01-02").len(),
            2
        );
        let line = "- x [repeat:: every week] [date:: 2027-01-05] [startTime:: 9:00] [skipDates:: 2027-01-12, 2027-01-26] [endRecur:: 2027-02-02]\n";
        assert_eq!(show(&[("A.md", line)], "2027-01-01", "2027-03-01").len(), 3);
        // One Ox does not understand is on its first day, and says so.
        let l = list(
            &index(&[(
                "A.md",
                "- x [repeat:: now and then] [date:: 2027-01-05] [startTime:: 9:00]\n",
            )]),
            &cfg(),
            d("2027-01-01"),
            d("2027-12-31"),
        );
        assert!(l.len() == 1 && l[0].warning.is_some());
    }

    #[test]
    fn sections_with_the_title_of_an_event_are_its_notes() {
        let files = [
            (
                "Recurring meetings.md",
                "- Weekly sync #work [repeat:: every week] [date:: 2027-01-05] [startTime:: 14:00] [endTime:: 15:00]\n- 1:1 [[People/Sam|Sam]] [repeat:: every week] [date:: 2027-01-05] [startTime:: 10:00]\n- 1:1 Sam [repeat:: every week] [date:: 2027-01-05] [startTime:: 16:00]\n",
            ),
            (
                "Daily/2027-01-12.md",
                "## 1:1 sam\nmorning\n## weekly SYNC\n```meta\nstartTime: 14:30\n```\n## 1:1 Sam\n\n## Standup {event=\"Nothing\"}\nx\n",
            ),
            (
                "Daily/2027-01-19.md",
                "## Weekly sync: the budget {event=\"Weekly sync\"}\nx\n",
            ),
            ("Other.md", "## Weekly sync\nx\n"),
        ];
        let l = list(&index(&files), &cfg(), d("2027-01-12"), d("2027-01-19"));
        let got: Vec<_> = l
            .iter()
            .map(|i| {
                (
                    i.start.clone().unwrap(),
                    i.notes.as_ref().map(|n| (n.line, n.written)),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("10:00".into(), Some((0, true))),
                ("14:30".into(), Some((2, false))),
                ("16:00".into(), Some((6, false))),
                ("10:00".into(), None),
                ("14:00".into(), Some((0, true))),
                ("16:00".into(), None),
            ]
        );
        // As long as it was, from the start that day.
        assert_eq!(l[1].end.as_deref(), Some("15:30"));
        // One that names an event the day does not have is marked.
        let idx = index(&files);
        let n = |p: &str| lint_note(&idx, &cfg(), p, idx.files[p].note.as_ref().unwrap());
        assert_eq!(n("Daily/2027-01-12.md").len(), 1);
        assert_eq!(n("Daily/2027-01-12.md")[0].line, 8);
        assert!(n("Daily/2027-01-19.md").is_empty());
    }

    #[test]
    fn times_for_a_task() {
        let text = "- [ ] 09:00 Write the report 📅 2027-01-15\n  - [date:: 2027-01-12] [startTime:: 09:00] [endTime:: 10:30]\n  - Call Sam [date:: 2027-01-12] [startTime:: 11:00]\n";
        let l = list(
            &index(&[("A.md", text)]),
            &cfg(),
            d("2027-01-12"),
            d("2027-01-12"),
        );
        assert_eq!(l[0].title, "Write the report");
        assert_eq!(l[0].task.as_ref().unwrap().line, 0);
        assert!(l[1].title == "Call Sam" && l[1].task.is_none());
        assert_eq!(
            leading_time("09:00 - 10:30 Write"),
            Some((540, Some(630), 14))
        );
        assert_eq!(leading_time("9am–1:15pm x"), Some((540, Some(795), 13)));
        assert_eq!(leading_time("10 boxes"), None);
        assert_eq!(leading_time("25:00 x"), None);
        assert_eq!(leading_time("9:00x"), None);
    }

    #[test]
    fn reminders_count_from_the_start() {
        let at = |r: &str| remind_at(r, d("2027-01-12"), Some(14 * 60));
        assert_eq!(at("start-15m").as_deref(), Some("2027-01-12 13:45"));
        assert_eq!(at("start - 2 hours").as_deref(), Some("2027-01-12 12:00"));
        assert_eq!(at("start").as_deref(), Some("2027-01-12 14:00"));
        assert_eq!(at("start-1d 17:00").as_deref(), Some("2027-01-11 17:00"));
        assert_eq!(at("start-1d").as_deref(), Some("2027-01-11 14:00"));
        assert_eq!(at("2027-01-10 09:00").as_deref(), Some("2027-01-10 09:00"));
        assert_eq!(at("due-1d"), None);
        assert_eq!(at("soon"), None);
        assert_eq!(
            remind_at("start-1d", d("2027-01-12"), None).as_deref(),
            Some("2027-01-11")
        );
        let idx = index(&[(
            "A.md",
            "- Sync [repeat:: every week] [date:: 2027-01-05] [startTime:: 14:00] [endTime:: 15:00] [remind:: start-15m]\n",
        )]);
        let now = d("2027-01-12").and_hms_opt(14, 30, 0).unwrap();
        let r = reminders(&idx, &cfg(), now);
        assert_eq!(r[0].remind, "2027-01-12 13:45", "still going on");
        assert_eq!(r[1].remind, "2027-01-19 13:45");
        let r = reminders(&idx, &cfg(), now + Duration::hours(1));
        assert_eq!(r[0].remind, "2027-01-19 13:45");
    }

    #[test]
    fn a_rule_moves_with_its_day() {
        let s = |r: &str, a: &str, b: &str| shift_rule(r, d(a), d(b));
        assert_eq!(
            s("every week on Tuesday", "2027-01-12", "2027-01-13"),
            "every week on Wednesday"
        );
        assert_eq!(
            s("every monday and thursday", "2027-01-11", "2027-01-12"),
            "every tuesday and thursday"
        );
        assert_eq!(s("every week", "2027-01-12", "2027-01-13"), "every week");
        assert_eq!(
            s(
                "every month on the first Monday",
                "2027-01-04",
                "2027-01-12"
            ),
            "every month on the second Tuesday"
        );
        assert_eq!(
            s("every month on the last Friday", "2027-01-29", "2027-01-28"),
            "every month on the last Thursday"
        );
        assert_eq!(
            s("every month on the 15th", "2027-01-15", "2027-01-21"),
            "every month on the 21st"
        );
        assert_eq!(
            shift_day(
                d("2027-03-01"),
                "every month on the first Monday",
                "every month on the second Tuesday",
                d("2027-01-04"),
                d("2027-01-12")
            ),
            d("2027-03-09")
        );
    }

    #[test]
    fn titles_are_compared_as_shown() {
        assert_eq!(
            plain_title("**Weekly**  [[Teams/Core|core]] sync #work"),
            "weekly core sync"
        );
        assert_eq!(plain_title("[x](y.md) [[Sam]]"), "x sam");
        assert_eq!(without_tags("Issue #12 #work/a"), "Issue #12");
    }
}
