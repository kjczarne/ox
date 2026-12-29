//! Tasks: list items with a checkbox, in the Obsidian Tasks plugin's syntax. Both field
//! formats are read: emoji (`📅 2026-12-01`) and Dataview (`[due:: 2026-12-01]`). Edits
//! (toggle, reschedule) write fields back in the format the line already uses.

use crate::config::TasksConfig;
use chrono::{Datelike, Duration, Months, NaiveDate, Weekday};
use regex::Regex;
use serde::{Serialize, Serializer};
use std::sync::LazyLock;

#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Lowest,
    Low,
    #[default]
    None,
    Medium,
    High,
    Highest,
}

impl Priority {
    pub fn parse(s: &str) -> Option<Priority> {
        Some(match s.trim().to_lowercase().as_str() {
            "highest" => Priority::Highest,
            "high" => Priority::High,
            "medium" => Priority::Medium,
            "none" | "normal" | "" => Priority::None,
            "low" => Priority::Low,
            "lowest" => Priority::Lowest,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Priority::Highest => "highest",
            Priority::High => "high",
            Priority::Medium => "medium",
            Priority::None => "none",
            Priority::Low => "low",
            Priority::Lowest => "lowest",
        }
    }

    pub fn emoji(self) -> &'static str {
        match self {
            Priority::Highest => "🔺",
            Priority::High => "⏫",
            Priority::Medium => "🔼",
            Priority::None => "",
            Priority::Low => "🔽",
            Priority::Lowest => "⏬",
        }
    }

    /// Urgency contribution, as in the Tasks plugin.
    fn urgency(self) -> f64 {
        match self {
            Priority::Highest => 9.0,
            Priority::High => 6.0,
            Priority::Medium => 3.9,
            Priority::None => 1.95,
            Priority::Low => 0.0,
            Priority::Lowest => -1.8,
        }
    }
}

#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TaskFormat {
    #[default]
    None,
    Emoji,
    Dataview,
}

fn ser_char<S: Serializer>(c: &char, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&c.to_string())
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Task {
    #[serde(serialize_with = "ser_char")]
    pub status: char,
    pub description: String,
    pub due: Option<NaiveDate>,
    pub scheduled: Option<NaiveDate>,
    pub start: Option<NaiveDate>,
    /// The scheduled and start dates as written (but tidied) when they are counted from another
    /// of the task's dates (`due-2d`). `scheduled` and `start` hold the days worked out, or
    /// `None` when the task lacks the date named.
    pub scheduled_rule: Option<String>,
    pub start_rule: Option<String>,
    pub created: Option<NaiveDate>,
    pub done: Option<NaiveDate>,
    pub cancelled: Option<NaiveDate>,
    pub priority: Priority,
    pub recurrence: Option<String>,
    /// When to be reminded (`[remind:: …]`), as written but tidied: a date (`2026-12-10`), a
    /// date and a time (`2026-12-10 14:30`), or a time relative to one of the task's own dates
    /// (`due-2d`, `scheduled-1w 17:00`, `start`).
    pub remind: Option<String>,
    /// When that reminder comes, as `YYYY-MM-DD` or `YYYY-MM-DD HH:MM`: a relative one worked
    /// out from the task's date, which it follows when the date moves. `None` without the date.
    pub remind_at: Option<String>,
    pub tags: Vec<String>,
    pub id: Option<String>,
    pub depends_on: Vec<String>,
    pub block_id: Option<String>,
    pub format: TaskFormat,
    /// Who the task is for (`[assignee:: Jane, Joe]`, or `assignees`), as written; links are
    /// allowed (`[[Jane Doe]]`). Ox's own field: it does not make the line Dataview-format.
    pub assignees: Vec<String>,
    /// How long it will take (`[estimate:: 4h]`), as written: `90m`, `4h`, `1.5d`, `1d 2h`.
    pub estimate: Option<String>,
    /// Every other `[key:: value]` on the line, in order (`project`, `gh_ticket`…). They stay in
    /// the description as well, so edits leave them where they are.
    pub fields: Vec<Field>,
}

/// A `[key:: value]` field Ox does not read itself.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub key: String,
    pub value: String,
}

/// Split a list of names (`Jane, [[Joe Bloggs]]`), keeping links whole.
pub fn split_names(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            ',' | ';' if depth <= 0 => {
                if !cur.trim().is_empty() {
                    out.push(cur.trim().to_string());
                }
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// A list item that is a task, or sits under one (for `show tree`).
#[derive(Serialize, Clone, Debug)]
pub struct ListItem {
    pub line: u32,
    pub indent: u32,
    /// Line of the parent list item.
    pub parent: Option<u32>,
    /// The whole line as it is in the file.
    pub raw: String,
    /// Text after the list marker (and checkbox).
    pub text: String,
    pub heading: Option<String>,
    pub task: Option<Task>,
}

static TASK_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\s*(?:>\s*)*)([-*+]|\d+[.)])(\s+)\[(.)\](?:\s+(.*?))?\s*$").unwrap()
});
static LIST_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*(?:>\s*)*)([-*+]|\d+[.)])(?:\s+(.*?))?\s*$").unwrap());
/// A Dataview field, `[key:: value]` or `(key:: value)`; its value may hold links
/// (`[assignee:: [[Jane Doe]]]`).
static DV_FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\[(]([A-Za-z][\w-]*)::\s*((?:\[\[[^\]]*\]\]|[^\])\[])*?)\s*[\])]").unwrap()
});
static BLOCK_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s\^([A-Za-z0-9-]+)\s*$").unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|\s)#([^\s#\[\](),;]+)").unwrap());

const EMOJI_DATES: [(&str, &str); 9] = [
    ("📅", "due"),
    ("📆", "due"),
    ("🗓", "due"),
    ("⏳", "scheduled"),
    ("⌛", "scheduled"),
    ("🛫", "start"),
    ("➕", "created"),
    ("✅", "done"),
    ("❌", "cancelled"),
];
const EMOJI_MARKS: &str = "📅📆🗓⏳⌛🛫➕✅❌🔁🔺⏫🔼🔽⏬🆔⛔🏁";

/// Indentation width of a prefix (tabs count as 4 columns).
fn width(prefix: &str) -> u32 {
    prefix.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

fn hour_minute(h: &str, m: &str) -> Option<(u32, u32)> {
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// A reminder relative to one of the task's dates: which date, the days from it (before is
/// negative), and the time, if one is given.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RelativeRemind {
    anchor: &'static str,
    days: i64,
    time: Option<(u32, u32)>,
}

/// `due-2d`, `due - 2 days`, `scheduled+1w`, `start`, `due-1d 17:00`, `due at 9:05`.
fn parse_relative_remind(s: &str) -> Option<RelativeRemind> {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(due|scheduled|start)(?:\s*([+-])\s*(\d{1,4})\s*(d|days?|w|weeks?))?(?:\s+(?:at\s+)?(\d{1,2}):(\d{2}))?$",
        )
        .unwrap()
    });
    let cap = RE.captures(s.trim())?;
    let anchor = match cap[1].to_lowercase().as_str() {
        "due" => "due",
        "scheduled" => "scheduled",
        _ => "start",
    };
    let days = match (cap.get(2), cap.get(3), cap.get(4)) {
        (Some(sign), Some(n), Some(unit)) => {
            let n: i64 = n.as_str().parse().ok()?;
            let n = if unit.as_str().to_lowercase().starts_with('w') {
                n * 7
            } else {
                n
            };
            if sign.as_str() == "-" { -n } else { n }
        }
        _ => 0,
    };
    let time = match (cap.get(5), cap.get(6)) {
        (Some(h), Some(m)) => Some(hour_minute(h.as_str(), m.as_str())?),
        _ => None,
    };
    Some(RelativeRemind { anchor, days, time })
}

impl RelativeRemind {
    /// Written back tidied: `due-2d`, `due+14d 17:00`, `start`.
    fn text(&self) -> String {
        let offset = match self.days {
            0 => String::new(),
            n if n < 0 => format!("{n}d"),
            n => format!("+{n}d"),
        };
        let time = self
            .time
            .map(|(h, m)| format!(" {h:02}:{m:02}"))
            .unwrap_or_default();
        format!("{}{offset}{time}", self.anchor)
    }
}

/// A scheduled or start date counted from another of the task's dates (`due-2d`, `start+1w`),
/// tidied. `None` for any other field, for a rule naming the field itself, and for one with a
/// time.
pub fn parse_date_rule(field: &str, s: &str) -> Option<String> {
    let r = parse_relative_remind(s)?;
    (matches!(field, "scheduled" | "start") && r.anchor != field && r.time.is_none())
        .then(|| r.text())
}

/// Work out the scheduled and start dates written as rules. One may be counted from the other,
/// so this goes round twice; two counted from each other stay without a date.
fn resolve_date_rules(t: &mut Task) {
    let day = |rule: &Option<String>, t: &Task| {
        let at = remind_at(rule.as_deref()?, t.due, t.scheduled, t.start)?;
        parse_date(&at)
    };
    for _ in 0..2 {
        if t.scheduled_rule.is_some() {
            t.scheduled = day(&t.scheduled_rule, t);
        }
        if t.start_rule.is_some() {
            t.start = day(&t.start_rule, t);
        }
    }
}

/// A date after its emoji, or a rule, which there needs its offset (`🛫 due-2d`, `🛫 due+0d`):
/// a bare word after an emoji is text.
const EMOJI_DATE_VALUE: &str =
    r"(?:\d{4}-\d{2}-\d{2}|(?i:due|scheduled|start)\s*[+-]\s*\d{1,4}\s*(?i:days?|d|weeks?|w)\b)";

/// A reminder's value: a date, or a date and a time (`2026-12-10 14:30`, `2026-12-10T9:05`,
/// seconds ignored), as `YYYY-MM-DD` or `YYYY-MM-DD HH:MM`; or a time relative to the task's
/// due, scheduled or start date (`due-2d`, `scheduled 17:00`), tidied (`due - 2 days` is
/// `due-2d`, a week is 7 days).
pub fn parse_remind(s: &str) -> Option<String> {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(\d{4}-\d{2}-\d{2})(?:[ T]+(\d{1,2}):(\d{2})(?::\d{2})?)?$").unwrap()
    });
    let Some(cap) = RE.captures(s.trim()) else {
        return parse_relative_remind(s).map(|r| r.text());
    };
    let date = parse_date(&cap[1])?.format("%Y-%m-%d");
    match (cap.get(2), cap.get(3)) {
        (Some(h), Some(m)) => {
            let (h, m) = hour_minute(h.as_str(), m.as_str())?;
            Some(format!("{date} {h:02}:{m:02}"))
        }
        _ => Some(date.to_string()),
    }
}

/// When a reminder comes, as `YYYY-MM-DD` or `YYYY-MM-DD HH:MM`: a date or a date and time as
/// it is, a relative one from the task's date (`None` if the task has no such date).
pub fn remind_at(
    remind: &str,
    due: Option<NaiveDate>,
    scheduled: Option<NaiveDate>,
    start: Option<NaiveDate>,
) -> Option<String> {
    let Some(r) = parse_relative_remind(remind) else {
        return Some(remind.to_string());
    };
    let date = match r.anchor {
        "due" => due,
        "scheduled" => scheduled,
        _ => start,
    }?
    .checked_add_signed(Duration::days(r.days))?;
    let date = date.format("%Y-%m-%d");
    Some(match r.time {
        Some((h, m)) => format!("{date} {h:02}:{m:02}"),
        None => date.to_string(),
    })
}

/// A reminder moved by some days, keeping its time.
fn shift_remind(remind: &str, by: Duration) -> Option<String> {
    let (date, time) = remind.split_at(remind.find(' ').unwrap_or(remind.len()));
    let d = parse_date(date)?.checked_add_signed(by)?;
    Some(format!("{}{time}", d.format("%Y-%m-%d")))
}

/// Parse the text after `[c] ` into fields and a description.
pub fn parse_fields(status: char, body: &str) -> Task {
    let mut t = Task {
        status,
        ..Default::default()
    };
    let mut desc = body.to_string();
    // Dataview inline fields.
    let mut dv = false;
    let mut any_field = false;
    let mut kept = String::new();
    let mut last = 0;
    for cap in DV_FIELD.captures_iter(body) {
        let m = cap.get(0).unwrap();
        let key = cap[1].to_lowercase();
        let val = cap[2].trim();
        // A scheduled or start date counted from another date. Ox's own form, so like a reminder
        // it does not make the line a Dataview-format task.
        if let Some(rule) = parse_date_rule(&key, val) {
            if key == "start" {
                t.start_rule = Some(rule);
            } else {
                t.scheduled_rule = Some(rule);
            }
            any_field = true;
            kept.push_str(&body[last..m.start()]);
            last = m.end();
            continue;
        }
        let known = match key.as_str() {
            "due" => parse_date(val).map(|d| t.due = Some(d)).is_some(),
            "scheduled" => parse_date(val).map(|d| t.scheduled = Some(d)).is_some(),
            "start" => parse_date(val).map(|d| t.start = Some(d)).is_some(),
            "created" => parse_date(val).map(|d| t.created = Some(d)).is_some(),
            "completion" => parse_date(val).map(|d| t.done = Some(d)).is_some(),
            "cancelled" => parse_date(val).map(|d| t.cancelled = Some(d)).is_some(),
            "priority" => Priority::parse(val).map(|p| t.priority = p).is_some(),
            "repeat" => {
                t.recurrence = Some(val.to_string());
                true
            }
            "id" => {
                t.id = Some(val.to_string());
                true
            }
            "dependson" => {
                t.depends_on = val
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                true
            }
            "oncompletion" => true,
            // Ox's own fields, which the Tasks plugin keeps as text: they do not make the line
            // a Dataview-format task. One that does not read, or comes twice, stays as text.
            "remind" | "assignee" | "assignees" | "estimate" => {
                let ok = match key.as_str() {
                    "remind" if t.remind.is_none() => {
                        t.remind = parse_remind(val);
                        t.remind.is_some()
                    }
                    "estimate" if t.estimate.is_none() => {
                        let ok = crate::team::parse_hours(val, 8.0).is_some();
                        if ok {
                            t.estimate = Some(val.to_string());
                        }
                        ok
                    }
                    "assignee" | "assignees" if t.assignees.is_empty() => {
                        t.assignees = split_names(val);
                        true
                    }
                    _ => false,
                };
                if ok {
                    kept.push_str(&body[last..m.start()]);
                    last = m.end();
                    any_field = true;
                } else {
                    t.fields.push(Field {
                        key: cap[1].to_string(),
                        value: val.to_string(),
                    });
                }
                continue;
            }
            _ => {
                t.fields.push(Field {
                    key: cap[1].to_string(),
                    value: val.to_string(),
                });
                false
            }
        };
        if known {
            dv = true;
            any_field = true;
            kept.push_str(&body[last..m.start()]);
            last = m.end();
        }
    }
    if any_field {
        kept.push_str(&body[last..]);
        desc = kept;
    }
    if dv {
        t.format = TaskFormat::Dataview;
    }
    // Emoji fields.
    if desc.chars().any(|c| EMOJI_MARKS.contains(c)) {
        let mut emoji = false;
        for (mark, field) in EMOJI_DATES {
            let re = Regex::new(&format!(r"{mark}\u{{FE0F}}?\s*({EMOJI_DATE_VALUE})")).unwrap();
            if let Some(cap) = re.captures(&desc.clone()) {
                let d = parse_date(&cap[1]);
                if !cap[1].starts_with(|c: char| c.is_ascii_digit()) {
                    match (field, parse_date_rule(field, &cap[1])) {
                        ("start", Some(r)) => t.start_rule = Some(r),
                        ("scheduled", Some(r)) => t.scheduled_rule = Some(r),
                        // Not a date this field takes: it stays as text.
                        _ => continue,
                    }
                }
                match field {
                    "due" => t.due = d,
                    "scheduled" => t.scheduled = d,
                    "start" => t.start = d,
                    "created" => t.created = d,
                    "done" => t.done = d,
                    _ => t.cancelled = d,
                }
                desc = re.replace(&desc, "").into_owned();
                emoji = true;
            }
        }
        for p in [
            Priority::Highest,
            Priority::High,
            Priority::Medium,
            Priority::Low,
            Priority::Lowest,
        ] {
            if desc.contains(p.emoji()) {
                t.priority = p;
                desc = desc.replacen(p.emoji(), "", 1).replace('\u{FE0F}', "");
                emoji = true;
            }
        }
        static RECUR: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"🔁\u{FE0F}?\s*([^📅📆🗓⏳⌛🛫➕✅❌🔺⏫🔼🔽⏬🆔⛔🏁#^]*)").unwrap()
        });
        if let Some(cap) = RECUR.captures(&desc.clone()) {
            t.recurrence = Some(cap[1].trim().to_string());
            desc = RECUR.replace(&desc, "").into_owned();
            emoji = true;
        }
        static ID: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"🆔\u{FE0F}?\s*([\w-]+)").unwrap());
        if let Some(cap) = ID.captures(&desc.clone()) {
            t.id = Some(cap[1].to_string());
            desc = ID.replace(&desc, "").into_owned();
            emoji = true;
        }
        static DEP: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"⛔\u{FE0F}?\s*([\w-]+(?:\s*,\s*[\w-]+)*)").unwrap());
        if let Some(cap) = DEP.captures(&desc.clone()) {
            t.depends_on = cap[1]
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            desc = DEP.replace(&desc, "").into_owned();
            emoji = true;
        }
        static ONC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"🏁\s*\w+").unwrap());
        desc = ONC.replace(&desc, "").into_owned();
        if emoji && t.format == TaskFormat::None {
            t.format = TaskFormat::Emoji;
        }
    }
    // The Kanban plugin's card date, `@{2026-12-01}` (and time, `@@{10:00}`): a due date
    // when the card has none of its own.
    static KANBAN_DATE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?:^|\s)@\{(\d{4}-\d{2}-\d{2})\}").unwrap());
    static KANBAN_TIME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?:^|\s)@@\{\d{1,2}:\d{2}\}").unwrap());
    if desc.contains("@{") {
        if let Some(cap) = KANBAN_DATE.captures(&desc.clone()) {
            if t.due.is_none() {
                t.due = parse_date(&cap[1]);
            }
            desc = KANBAN_DATE.replace(&desc, " ").into_owned();
        }
        desc = KANBAN_TIME.replace(&desc, " ").into_owned();
    }
    if let Some(cap) = BLOCK_ID.captures(&desc.clone()) {
        t.block_id = Some(cap[1].to_string());
        desc = BLOCK_ID.replace(&desc, "").into_owned();
    }
    for cap in TAG.captures_iter(&desc) {
        let tag = cap[1].trim_end_matches(['.', ',', ':', '!', '?']);
        if !tag.is_empty() && !tag.chars().all(|c| c.is_ascii_digit()) {
            t.tags.push(tag.to_string());
        }
    }
    t.description = desc.split_whitespace().collect::<Vec<_>>().join(" ");
    resolve_date_rules(&mut t);
    t.remind_at = t
        .remind
        .as_deref()
        .and_then(|r| remind_at(r, t.due, t.scheduled, t.start));
    t
}

/// Parse one line as a task. Returns (prefix up to and including `[c]`, status, body).
pub fn split_task_line(line: &str) -> Option<(usize, char, &str)> {
    let cap = TASK_LINE.captures(line)?;
    let status = cap[4].chars().next()?;
    let prefix_end = cap.get(4).unwrap().end() + 1;
    let body = cap.get(5).map(|m| m.as_str()).unwrap_or("");
    Some((prefix_end, status, body))
}

pub fn parse_task_line(line: &str) -> Option<Task> {
    let (_, status, body) = split_task_line(line)?;
    Some(parse_fields(status, body))
}

/// Tracks list structure while the Markdown parser walks lines.
#[derive(Default)]
pub struct ListTracker {
    stack: Vec<(u32, u32, bool)>, // (indent, line, task-or-under-task)
    heading: Option<String>,
    pub items: Vec<ListItem>,
    pub events: Vec<crate::parse::ListEvent>,
}

impl ListTracker {
    pub fn heading(&mut self, text: &str) {
        self.heading = Some(text.to_string());
        self.stack.clear();
    }

    pub fn line(&mut self, n: u32, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        if let Some(cap) = LIST_LINE.captures(line) {
            let indent = width(&cap[1].replace('>', ""));
            while self.stack.last().is_some_and(|&(i, _, _)| i >= indent) {
                self.stack.pop();
            }
            let parent = self.stack.last().map(|&(_, l, _)| l);
            let under_task = self.stack.last().is_some_and(|&(_, _, t)| t);
            let task = split_task_line(line).map(|(_, s, body)| parse_fields(s, body));
            let is_task = task.is_some();
            if !is_task && crate::events::may_be_event(line) {
                let task = parent.filter(|p| {
                    self.items
                        .iter()
                        .rev()
                        .any(|i| i.line == *p && i.task.is_some())
                });
                self.events.push(crate::parse::ListEvent {
                    line: n,
                    raw: line.to_string(),
                    task,
                });
            }
            if is_task || under_task {
                let text = match split_task_line(line) {
                    Some((_, _, body)) => body.to_string(),
                    None => cap
                        .get(3)
                        .map(|m| m.as_str().to_string())
                        .unwrap_or_default(),
                };
                self.items.push(ListItem {
                    line: n,
                    indent,
                    parent,
                    raw: line.to_string(),
                    text,
                    heading: self.heading.clone(),
                    task,
                });
            }
            self.stack.push((indent, n, is_task || under_task));
        } else {
            let indent = width(&line[..line.len() - line.trim_start().len()]);
            if indent == 0 && !line.trim_start().starts_with('>') {
                self.stack.clear();
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Statuses

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StatusType {
    Todo,
    InProgress,
    Done,
    Cancelled,
    NonTask,
}

impl StatusType {
    pub fn parse(s: &str) -> StatusType {
        match s.to_uppercase().replace(' ', "_").as_str() {
            "DONE" => StatusType::Done,
            "IN_PROGRESS" => StatusType::InProgress,
            "CANCELLED" => StatusType::Cancelled,
            "NON_TASK" => StatusType::NonTask,
            _ => StatusType::Todo,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            StatusType::Todo => "TODO",
            StatusType::InProgress => "IN_PROGRESS",
            StatusType::Done => "DONE",
            StatusType::Cancelled => "CANCELLED",
            StatusType::NonTask => "NON_TASK",
        }
    }

    pub fn is_done(self) -> bool {
        matches!(
            self,
            StatusType::Done | StatusType::Cancelled | StatusType::NonTask
        )
    }
}

pub fn status_of(cfg: &TasksConfig, symbol: char) -> (StatusType, String, char) {
    let s = symbol.to_string();
    if let Some(st) = cfg.statuses.iter().find(|st| st.symbol == s) {
        let next = st.next.chars().next().unwrap_or('x');
        return (StatusType::parse(&st.kind), st.name.clone(), next);
    }
    match symbol {
        'x' | 'X' => (StatusType::Done, "Done".into(), ' '),
        '/' => (StatusType::InProgress, "In Progress".into(), 'x'),
        '-' => (StatusType::Cancelled, "Cancelled".into(), ' '),
        ' ' => (StatusType::Todo, "Todo".into(), 'x'),
        _ => (StatusType::Todo, "Todo".into(), 'x'),
    }
}

/// Urgency score, as defined by the Tasks plugin.
pub fn urgency(t: &Task, today: NaiveDate) -> f64 {
    let mut u = t.priority.urgency();
    if let Some(due) = t.due {
        let overdue = (today - due).num_days() as f64;
        let factor = if overdue >= 7.0 {
            1.0
        } else if overdue >= -14.0 {
            (overdue + 14.0) * 0.8 / 21.0 + 0.2
        } else {
            0.2
        };
        u += 12.0 * factor;
    }
    if t.scheduled.is_some_and(|s| s <= today) {
        u += 5.0;
    }
    if t.start.is_some_and(|s| s > today) {
        u -= 3.0;
    }
    (u * 1000.0).round() / 1000.0
}

// ---------------------------------------------------------------------------------------------
// Recurrence

const WEEKDAYS: [(&str, Weekday); 7] = [
    ("monday", Weekday::Mon),
    ("tuesday", Weekday::Tue),
    ("wednesday", Weekday::Wed),
    ("thursday", Weekday::Thu),
    ("friday", Weekday::Fri),
    ("saturday", Weekday::Sat),
    ("sunday", Weekday::Sun),
];

pub(crate) fn weekday(s: &str) -> Option<Weekday> {
    let s = s.trim().trim_end_matches(',').to_lowercase();
    WEEKDAYS
        .iter()
        .find(|(n, _)| *n == s || (s.len() >= 3 && n.starts_with(&s)))
        .map(|(_, w)| *w)
}

pub(crate) fn number(s: &str) -> Option<u32> {
    const WORDS: [&str; 13] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    s.parse()
        .ok()
        .or_else(|| WORDS.iter().position(|w| *w == s).map(|p| p as u32))
        .or_else(|| (s == "a" || s == "an").then_some(1))
}

pub(crate) fn ordinal(s: &str) -> Option<i32> {
    let s = s.to_lowercase();
    Some(match s.as_str() {
        "first" => 1,
        "second" => 2,
        "third" => 3,
        "fourth" => 4,
        "fifth" => 5,
        "last" => -1,
        _ => s
            .trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .parse()
            .ok()?,
    })
}

fn last_day(y: i32, m: u32) -> u32 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    NaiveDate::from_ymd_opt(ny, nm, 1)
        .unwrap()
        .pred_opt()
        .unwrap()
        .day()
}

fn nth_weekday(y: i32, m: u32, n: i32, wd: Weekday) -> Option<NaiveDate> {
    if n > 0 {
        NaiveDate::from_weekday_of_month_opt(y, m, wd, n as u8)
    } else {
        let mut d = NaiveDate::from_ymd_opt(y, m, last_day(y, m))?;
        while d.weekday() != wd {
            d = d.pred_opt()?;
        }
        Some(d)
    }
}

/// The next date of a recurrence rule after `reference` (e.g. "every 2 weeks on Monday",
/// "every month on the last Friday", "every weekday").
pub fn next_date(rule: &str, reference: NaiveDate) -> Option<NaiveDate> {
    let rule = rule.trim().to_lowercase().replace(" when done", "");
    let words: Vec<&str> = rule.split_whitespace().collect();
    if words.first() != Some(&"every") {
        return None;
    }
    let mut i = 1;
    let mut n = 1u32;
    if let Some(k) = words
        .get(i)
        .and_then(|w| number(w))
        .filter(|_| words.len() > 2)
    {
        n = k.max(1);
        i += 1;
    }
    let unit = *words.get(i)?;
    let rest: Vec<&str> = words[i + 1..].to_vec();
    match unit.trim_end_matches(',') {
        "day" | "days" => reference.checked_add_signed(Duration::days(n as i64)),
        "weekday" | "weekdays" => {
            let mut d = reference.succ_opt()?;
            while matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
                d = d.succ_opt()?;
            }
            Some(d)
        }
        "week" | "weeks" => {
            let days: Vec<Weekday> = rest.iter().filter_map(|w| weekday(w)).collect();
            if days.is_empty() {
                return reference.checked_add_signed(Duration::weeks(n as i64));
            }
            let mut d = reference.succ_opt()?;
            for _ in 0..(7 * n + 7) {
                if days.contains(&d.weekday()) {
                    // Crossing into a new week skips n-1 weeks.
                    if n > 1 && d.iso_week() != reference.iso_week() {
                        d = d.checked_add_signed(Duration::weeks((n - 1) as i64))?;
                    }
                    return Some(d);
                }
                d = d.succ_opt()?;
            }
            None
        }
        "month" | "months" => {
            let base = NaiveDate::from_ymd_opt(reference.year(), reference.month(), 1)?
                .checked_add_months(Months::new(n))?;
            let (y, m) = (base.year(), base.month());
            // "on the 15th", "on the last", "on the second tuesday", "on the last friday"
            let on: Vec<&str> = rest
                .iter()
                .copied()
                .filter(|w| *w != "on" && *w != "the")
                .collect();
            match (
                on.first().and_then(|w| ordinal(w)),
                on.get(1).and_then(|w| weekday(w)),
            ) {
                (Some(k), Some(wd)) => nth_weekday(y, m, k, wd),
                (Some(-1), None) => NaiveDate::from_ymd_opt(y, m, last_day(y, m)),
                (Some(k), None) => NaiveDate::from_ymd_opt(y, m, (k as u32).min(last_day(y, m))),
                _ => reference.checked_add_months(Months::new(n)),
            }
        }
        "year" | "years" => reference.checked_add_months(Months::new(12 * n)),
        _ => {
            // "every monday", "every monday and thursday"
            let days: Vec<Weekday> = words[1..].iter().filter_map(|w| weekday(w)).collect();
            if days.is_empty() {
                return None;
            }
            let mut d = reference.succ_opt()?;
            for _ in 0..7 {
                if days.contains(&d.weekday()) {
                    return Some(d);
                }
                d = d.succ_opt()?;
            }
            None
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Edits

fn line_format(task: &Task, cfg: &TasksConfig) -> TaskFormat {
    match task.format {
        TaskFormat::None => {
            if cfg.format == "emoji" {
                TaskFormat::Emoji
            } else {
                TaskFormat::Dataview
            }
        }
        f => f,
    }
}

fn dv_key(field: &str) -> &str {
    match field {
        "done" => "completion",
        f => f,
    }
}

fn emoji_for(field: &str) -> &'static str {
    match field {
        "due" => "📅",
        "scheduled" => "⏳",
        "start" => "🛫",
        "created" => "➕",
        "done" => "✅",
        "cancelled" => "❌",
        _ => "",
    }
}

/// Set, replace or remove a date field on a task line, keeping its format.
pub fn set_date_field(
    line: &str,
    field: &str,
    date: Option<NaiveDate>,
    cfg: &TasksConfig,
) -> String {
    let value = date.map(|d| d.format("%Y-%m-%d").to_string());
    set_date_value(line, field, value.as_deref(), cfg)
}

/// The same, with the value as text: a date, or a rule from `parse_date_rule`.
fn set_date_value(line: &str, field: &str, value: Option<&str>, cfg: &TasksConfig) -> String {
    let Some(task) = parse_task_line(line) else {
        return line.to_string();
    };
    let fmt = line_format(&task, cfg);
    let key = dv_key(field);
    let marks: &[&str] = match field {
        "due" => &["📅", "📆", "🗓"],
        "scheduled" => &["⏳", "⌛"],
        f => std::slice::from_ref(match f {
            "start" => &"🛫",
            "created" => &"➕",
            "done" => &"✅",
            _ => &"❌",
        }),
    };
    // A Kanban card's `@{date}` is its due date: change or remove it where it is.
    static KANBAN_DUE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(\s?)@\{\d{4}-\d{2}-\d{2}\}").unwrap());
    if field == "due" && KANBAN_DUE.is_match(line) {
        return match value {
            Some(v) => KANBAN_DUE
                .replace(line, format!("${{1}}@{{{v}}}"))
                .into_owned(),
            None => KANBAN_DUE.replace(line, "").trim_end().to_string(),
        };
    }
    // After an emoji a rule always has its offset, to read back as one.
    let emoji_value = |v: &str| match v {
        "due" | "scheduled" | "start" => format!("{v}+0d"),
        v => v.to_string(),
    };
    // Change an existing value where it stands, so edits keep the line's layout.
    if let Some(value) = value {
        let dv = Regex::new(&format!(r"([\[(]{key}::\s*)[^\])]*?(\s*[\])])")).unwrap();
        if dv.is_match(line) {
            return dv
                .replace(line, format!("${{1}}{value}${{2}}"))
                .into_owned();
        }
        for m in marks {
            let re = Regex::new(&format!(r"({m}\u{{FE0F}}?\s*){EMOJI_DATE_VALUE}")).unwrap();
            if re.is_match(line) {
                return re
                    .replace(line, format!("${{1}}{}", emoji_value(value)))
                    .into_owned();
            }
        }
    }
    // Remove an existing value in either format.
    let dv = Regex::new(&format!(r"\s*[\[(]{key}::\s*[^\])]*[\])]")).unwrap();
    let mut out = dv.replace_all(line, "").into_owned();
    for m in marks {
        let re = Regex::new(&format!(r"\s*{m}\u{{FE0F}}?\s*{EMOJI_DATE_VALUE}")).unwrap();
        out = re.replace_all(&out, "").into_owned();
    }
    let Some(value) = value else {
        return out.trim_end().to_string();
    };
    let addition = match fmt {
        TaskFormat::Emoji => format!(" {} {}", emoji_for(field), emoji_value(value)),
        _ => format!("  [{key}:: {value}]"),
    };
    // Keep a trailing block ID last.
    let trimmed = out.trim_end().to_string();
    match BLOCK_ID.find(&trimmed) {
        Some(m) => format!(
            "{}{addition}{}",
            &trimmed[..m.start()],
            &trimmed[m.start()..]
        ),
        None => format!("{trimmed}{addition}"),
    }
}

/// Set or remove several of a task's start, scheduled and due dates at once; values are dates or
/// rules. A date counted from another (`due-2d`) that comes out right once the others are
/// written stays as it is, so moving a whole task keeps its rules. Set alone, a date replaces
/// the rule.
pub fn set_dates(line: &str, changes: &[(&str, Option<String>)], cfg: &TasksConfig) -> String {
    let Some(task) = parse_task_line(line) else {
        return line.to_string();
    };
    let current = |t: &Task, field: &str| match field {
        "start" => (t.start, t.start_rule.clone()),
        "scheduled" => (t.scheduled, t.scheduled_rule.clone()),
        _ => (t.due, None),
    };
    // Plain dates first, then rules, one counted from another rule last.
    let mut order: Vec<_> = changes.iter().collect();
    order.sort_by_key(|(field, _)| match current(&task, field).1 {
        None => 0,
        Some(r) => {
            let on_rule = (r.starts_with("start") && task.start_rule.is_some())
                || (r.starts_with("scheduled") && task.scheduled_rule.is_some());
            1 + i32::from(on_rule)
        }
    });
    let mut out = line.to_string();
    for (field, value) in order {
        let (date, rule) = parse_task_line(&out)
            .map(|t| current(&t, field))
            .unwrap_or_default();
        let date = date.map(|d| d.format("%Y-%m-%d").to_string());
        let same = match &rule {
            None => *value == date,
            Some(_) => *value == rule || (changes.len() > 1 && value.is_some() && *value == date),
        };
        if !same {
            out = set_date_value(&out, field, value.as_deref(), cfg);
        }
    }
    out
}

fn set_status(line: &str, symbol: char) -> String {
    match split_task_line(line) {
        Some((prefix_end, _, _)) => {
            let open = line[..prefix_end].rfind('[').unwrap();
            format!("{}[{}]{}", &line[..open], symbol, &line[prefix_end..])
        }
        None => line.to_string(),
    }
}

/// The lines that replace a task line when its checkbox is clicked: the toggled task, and for
/// a recurring task that gets done, its next occurrence (above it, unless configured below).
pub fn toggle_line(line: &str, today: NaiveDate, cfg: &TasksConfig) -> Vec<String> {
    let Some(task) = parse_task_line(line) else {
        return vec![line.to_string()];
    };
    let (_, _, next_symbol) = status_of(cfg, task.status);
    set_status_line(line, next_symbol, today, cfg)
}

/// The lines that replace a task line when its status changes to `symbol`, as a click would
/// change it: done and cancelled dates, and the next occurrence of a recurring task.
pub fn set_status_line(
    line: &str,
    symbol: char,
    today: NaiveDate,
    cfg: &TasksConfig,
) -> Vec<String> {
    let Some(task) = parse_task_line(line) else {
        return vec![line.to_string()];
    };
    let next_symbol = symbol;
    let (next_type, _, _) = status_of(cfg, next_symbol);
    let mut toggled = set_status(line, next_symbol);
    match next_type {
        StatusType::Done => {
            if cfg.set_done_date {
                toggled = set_date_field(&toggled, "done", Some(today), cfg);
            }
        }
        StatusType::Cancelled => {
            if cfg.set_cancelled_date {
                toggled = set_date_field(&toggled, "cancelled", Some(today), cfg);
            }
        }
        _ => {
            toggled = set_date_field(&toggled, "done", None, cfg);
            toggled = set_date_field(&toggled, "cancelled", None, cfg);
        }
    }
    if next_type != StatusType::Done {
        return vec![toggled];
    }
    let Some(rule) = task.recurrence.as_deref() else {
        return vec![toggled];
    };
    let when_done = rule.to_lowercase().contains("when done");
    let reference = if when_done {
        Some(today)
    } else {
        task.due.or(task.scheduled).or(task.start)
    };
    let Some(reference) = reference else {
        return vec![toggled];
    };
    let Some(next) = next_date(rule, reference) else {
        return vec![toggled];
    };
    let shift = next - reference;
    let mut new_line = set_status(line, ' ');
    new_line = set_date_field(&new_line, "done", None, cfg);
    new_line = set_date_field(&new_line, "cancelled", None, cfg);
    // A date counted from another (`due-2d`) stays as written: it follows that date. When it is
    // the one the recurrence goes by, the date it is counted from moves by as much as it does.
    let by_rule = task.due.is_none()
        && match task.scheduled {
            Some(_) => task.scheduled_rule.is_some(),
            None => task.start_rule.is_some(),
        };
    for (field, d, rule) in [
        ("due", task.due, None),
        ("scheduled", task.scheduled, task.scheduled_rule.as_ref()),
        ("start", task.start, task.start_rule.as_ref()),
    ] {
        if let Some(d) = d
            && rule.is_none()
        {
            let main = task.due.or(task.scheduled).or(task.start);
            let to = if let (true, true, Some(m)) = (when_done, by_rule, main) {
                d.checked_add_signed(next - m)
            } else if when_done && Some(d) == main {
                today.checked_add_signed(shift)
            } else {
                d.checked_add_signed(shift)
            };
            new_line = set_date_field(&new_line, field, to, cfg);
        }
    }
    // A reminder keeps its distance from the task's date (due, else scheduled, else start), and
    // moves as that date does. With no dates (`when done`), it moves itself to today plus the
    // interval. One relative to the task's date (`due-2d`) stays as written: it follows the new
    // date by itself.
    if let Some(r) = &task.remind
        && parse_relative_remind(r).is_none()
    {
        let from = task
            .due
            .or(task.scheduled)
            .or(task.start)
            .or_else(|| parse_date(&r[..10]));
        if let Some(a) = from
            && let Some(b) = (if when_done { today } else { a }).checked_add_signed(shift)
            && let Some(r) = shift_remind(r, b - a)
        {
            new_line = set_remind(&new_line, Some(&r), cfg);
        }
    }
    if cfg.set_created_date {
        new_line = set_date_field(&new_line, "created", Some(today), cfg);
    }
    // A block ID must stay unique: the new occurrence does not inherit it.
    if let Some(m) = BLOCK_ID.find(&new_line.clone()) {
        new_line.replace_range(m.start()..m.end(), "");
    }
    // Nor its task ID: it gets the occurrence's number (`wr` → `wr-2` → `wr-3`), so what waits
    // for the finished one is free. The RPC moves it on if that ID is taken.
    if let Some(id) = &task.id {
        new_line = set_task_id(&new_line, Some(&next_occurrence_id(id, &|_| false)), cfg);
    }
    if cfg.recurrence_on_next_line {
        vec![toggled, new_line]
    } else {
        vec![new_line, toggled]
    }
}

/// Whether a task ID is made of what the Tasks plugin allows: letters, digits, `_` and `-`.
pub fn valid_task_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The ID of a recurring task's next occurrence: `wr` → `wr-2`, `wr-2` → `wr-3`, moved on past
/// any number `taken` says is in use.
pub fn next_occurrence_id(id: &str, taken: &dyn Fn(&str) -> bool) -> String {
    static NUMBERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+)-(\d+)$").unwrap());
    let (base, mut n) = match NUMBERED.captures(id) {
        Some(c) => (c[1].to_string(), c[2].parse::<u64>().unwrap_or(1) + 1),
        None => (id.to_string(), 2),
    };
    loop {
        let candidate = format!("{base}-{n}");
        if !taken(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

static ID_DV: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)([\[(]id::\s*)[^\])]*?(\s*[\])])").unwrap());
static ID_DV_ALL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*[\[(]id::\s*[^\])]*[\])]").unwrap());
static ID_EMOJI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(🆔\u{FE0F}?\s*)[\w-]+").unwrap());
static ID_EMOJI_ALL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*🆔\u{FE0F}?\s*[\w-]+").unwrap());
static DEP_DV: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)([\[(]dependsOn::\s*)[^\])]*?(\s*[\])])").unwrap());
static DEP_DV_ALL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*[\[(]dependsOn::\s*[^\])]*[\])]").unwrap());
static DEP_EMOJI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(⛔\u{FE0F}?\s*)[\w-]+(?:\s*,\s*[\w-]+)*").unwrap());
static DEP_EMOJI_ALL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*⛔\u{FE0F}?\s*[\w-]+(?:\s*,\s*[\w-]+)*").unwrap());

/// Set, replace or remove one of the dependency fields, in whichever syntax the line has it,
/// else in the line's format. A field the line has is changed where it stands.
fn set_dep_field(
    line: &str,
    value: Option<&str>,
    cfg: &TasksConfig,
    (dv, dv_all, emoji, emoji_all): (&Regex, &Regex, &Regex, &Regex),
    (dv_key, mark): (&str, &str),
) -> String {
    let Some(task) = parse_task_line(line) else {
        return line.to_string();
    };
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) if dv.is_match(line) => dv.replace(line, format!("${{1}}{v}${{2}}")).into_owned(),
        Some(v) if emoji.is_match(line) => emoji.replace(line, format!("${{1}}{v}")).into_owned(),
        Some(v) => match line_format(&task, cfg) {
            TaskFormat::Emoji => append_field(line, &format!(" {mark} {v}")),
            _ => append_field(line, &format!("  [{dv_key}:: {v}]")),
        },
        None => {
            let out = dv_all.replace_all(line, "");
            emoji_all.replace_all(&out, "").trim_end().to_string()
        }
    }
}

/// Set, replace or remove a task's ID (`🆔 a1` or `[id:: a1]`).
pub fn set_task_id(line: &str, id: Option<&str>, cfg: &TasksConfig) -> String {
    set_dep_field(
        line,
        id,
        cfg,
        (&ID_DV, &ID_DV_ALL, &ID_EMOJI, &ID_EMOJI_ALL),
        ("id", "🆔"),
    )
}

/// Set or remove the IDs a task waits for (`⛔ a1,b2` or `[dependsOn:: a1,b2]`), written with
/// commas and no spaces, as the Tasks plugin writes them.
pub fn set_depends_on(line: &str, ids: &[String], cfg: &TasksConfig) -> String {
    let joined = ids
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(",");
    set_dep_field(
        line,
        Some(joined.as_str()).filter(|s| !s.is_empty()),
        cfg,
        (&DEP_DV, &DEP_DV_ALL, &DEP_EMOJI, &DEP_EMOJI_ALL),
        ("dependsOn", "⛔"),
    )
}

/// Put `addition` at the end of a line, before a trailing block ID.
fn append_field(line: &str, addition: &str) -> String {
    let trimmed = line.trim_end();
    match BLOCK_ID.find(trimmed) {
        Some(m) => format!(
            "{}{addition}{}",
            &trimmed[..m.start()],
            &trimmed[m.start()..]
        ),
        None => format!("{trimmed}{addition}"),
    }
}

/// Set or remove a task's priority, keeping its format.
pub fn set_priority(line: &str, p: Priority, cfg: &TasksConfig) -> String {
    let Some(task) = parse_task_line(line) else {
        return line.to_string();
    };
    static DV: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\s*[\[(]priority::\s*[^\])]*[\])]").unwrap());
    static EMOJI: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("\\s*[🔺⏫🔼🔽⏬]\u{FE0F}?").unwrap());
    let out = DV.replace_all(line, "");
    let out = EMOJI.replace_all(&out, "").trim_end().to_string();
    if p == Priority::None {
        return out;
    }
    match line_format(&task, cfg) {
        TaskFormat::Emoji => append_field(&out, &format!(" {}", p.emoji())),
        _ => append_field(&out, &format!("  [priority:: {}]", p.name())),
    }
}

/// Set or remove a task's recurrence rule, keeping its format.
pub fn set_recurrence(line: &str, rule: Option<&str>, cfg: &TasksConfig) -> String {
    let Some(task) = parse_task_line(line) else {
        return line.to_string();
    };
    static DV: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\s*[\[(]repeat::\s*[^\])]*[\])]").unwrap());
    static EMOJI: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\s*🔁\u{FE0F}?\s*[^📅📆🗓⏳⌛🛫➕✅❌🔺⏫🔼🔽⏬🆔⛔🏁#^\[]*").unwrap()
    });
    let out = DV.replace_all(line, "");
    // The rule runs up to the next field, so put back the space that preceded that field.
    let out = EMOJI.replace_all(&out, " ").trim_end().to_string();
    let Some(rule) = rule.map(str::trim).filter(|r| !r.is_empty()) else {
        return out;
    };
    match line_format(&task, cfg) {
        TaskFormat::Emoji => append_field(&out, &format!(" 🔁 {rule}")),
        _ => append_field(&out, &format!("  [repeat:: {rule}]")),
    }
}

static REMIND_FIELD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)([\[(]remind::\s*)[^\])]*?(\s*[\])])").unwrap());

/// Set, replace or remove a task's reminder (`[remind:: …]`). A reminder it has is changed
/// where it stands; a new one goes at the end, before a block ID.
pub fn set_remind(line: &str, value: Option<&str>, cfg: &TasksConfig) -> String {
    let Some(task) = parse_task_line(line) else {
        return line.to_string();
    };
    static WITH_SPACE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\s*[\[(]remind::\s*[^\])]*[\])]").unwrap());
    match value {
        Some(v) if REMIND_FIELD.is_match(line) => REMIND_FIELD
            .replace(line, format!("${{1}}{v}${{2}}"))
            .into_owned(),
        Some(v) => match line_format(&task, cfg) {
            TaskFormat::Emoji => append_field(line, &format!(" [remind:: {v}]")),
            _ => append_field(line, &format!("  [remind:: {v}]")),
        },
        None if WITH_SPACE.is_match(line) => {
            WITH_SPACE.replace_all(line, "").trim_end().to_string()
        }
        None => line.to_string(),
    }
}

/// Replace a task's description (the text without its fields), leaving the fields alone.
pub fn set_description(line: &str, desc: &str) -> String {
    let Some((prefix_end, status, body)) = split_task_line(line) else {
        return line.to_string();
    };
    let desc = desc.split_whitespace().collect::<Vec<_>>().join(" ");
    let old = parse_fields(status, body).description;
    if old == desc {
        return line.to_string();
    }
    let body_at = line.len() - body.len();
    if !old.is_empty()
        && let Some(i) = body.find(&old)
    {
        let at = body_at + i;
        return format!("{}{desc}{}", &line[..at], &line[at + old.len()..]);
    }
    // The description is interleaved with fields: take its words out, put the new one first.
    let mut rest = String::new();
    let mut pos = 0;
    for word in old.split_whitespace() {
        if let Some(i) = body[pos..].find(word) {
            rest.push_str(&body[pos..pos + i]);
            pos += i + word.len();
        }
    }
    rest.push_str(&body[pos..]);
    let rest = rest.trim();
    let sep = if rest.is_empty() { "" } else { " " };
    format!("{} {desc}{sep}{rest}", &line[..prefix_end])
}

fn present<'de, D: serde::Deserializer<'de>, T: serde::Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// Changes to a task's fields. Absent fields stay as they are; for dates, `null` or "" removes
/// the date, and `start` and `scheduled` also take one counted from another date (`due-2d`). `recurrence: ""` removes the rule; `priority: "none"` removes the priority.
#[derive(serde::Deserialize, Default, Debug, Clone)]
pub struct FieldEdits {
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    /// A source's own status by name (a project's `Backlog`), for tasks from sources.
    #[serde(default)]
    pub status_name: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub recurrence: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub start: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub scheduled: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub due: Option<Option<String>>,
    /// `YYYY-MM-DD` or `YYYY-MM-DD HH:MM`; `null` or "" removes the reminder.
    #[serde(default, deserialize_with = "present")]
    pub remind: Option<Option<String>>,
    /// Who the task is for (`[assignee:: …]`); an empty list removes the field.
    #[serde(default)]
    pub assignees: Option<Vec<String>>,
    /// `4h`, `90m`, `1.5d`; `null` or "" removes the estimate.
    #[serde(default, deserialize_with = "present")]
    pub estimate: Option<Option<String>>,
    /// Other `[key:: value]` fields by key: a value sets one, `null` or "" removes it.
    #[serde(default)]
    pub fields: Option<std::collections::BTreeMap<String, Option<String>>>,
    /// A source's iteration by title (`null` or "" takes it out of one): tasks from sources.
    #[serde(default, deserialize_with = "present")]
    pub iteration: Option<Option<String>>,
    /// The task's ID (`🆔` or `[id:: …]`); `null` or "" removes it.
    #[serde(default, deserialize_with = "present")]
    pub id: Option<Option<String>>,
    /// The IDs it waits for (`⛔` or `[dependsOn:: …]`); an empty list removes the field.
    #[serde(default)]
    pub depends_on: Option<Vec<String>>,
    /// The time the line begins with (`09:00 - 10:30`, or `09:00`), for its scheduled day (P25);
    /// `null` or "" removes it.
    #[serde(default, deserialize_with = "present")]
    pub time: Option<Option<String>>,
}

impl FieldEdits {
    /// Whether nothing would change.
    pub fn is_empty(&self) -> bool {
        self.description.is_none()
            && self.status.is_none()
            && self.status_name.is_none()
            && self.priority.is_none()
            && self.recurrence.is_none()
            && self.start.is_none()
            && self.scheduled.is_none()
            && self.due.is_none()
            && self.remind.is_none()
            && self.assignees.is_none()
            && self.estimate.is_none()
            && self.fields.as_ref().is_none_or(|f| f.is_empty())
            && self.iteration.is_none()
            && self.id.is_none()
            && self.depends_on.is_none()
            && self.time.is_none()
    }
}

/// Fields `set_field` does not write, since Ox reads them as something else.
const OWN_KEYS: [&str; 15] = [
    "due",
    "scheduled",
    "start",
    "created",
    "completion",
    "cancelled",
    "priority",
    "repeat",
    "id",
    "dependson",
    "oncompletion",
    "remind",
    "assignee",
    "assignees",
    "estimate",
];

/// A value that a field can hold and read back: no `]` or `)` outside links, no line breaks.
fn field_value_ok(v: &str) -> bool {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[[^\]]*\]\]").unwrap());
    let bare = LINK.replace_all(v, "");
    !bare.contains([']', ')', '[', '\n', '\r'])
}

/// Set, replace or remove a `[key:: value]` field (any of `keys`, without regard to case). A
/// field the line has is changed where it stands, and others of the same key are removed; a
/// new one goes at the end, before a block ID.
pub fn set_field(line: &str, keys: &[&str], value: Option<&str>, cfg: &TasksConfig) -> String {
    let Some(task) = parse_task_line(line) else {
        return line.to_string();
    };
    let alt = keys
        .iter()
        .map(|k| regex::escape(k))
        .collect::<Vec<_>>()
        .join("|");
    let re = Regex::new(&format!(
        r"(?i)(\s*)([\[(](?:{alt})::\s*)((?:\[\[[^\]]*\]\]|[^\])\[])*?)(\s*[\])])"
    ))
    .unwrap();
    let value = value.map(str::trim).filter(|v| !v.is_empty());
    match value {
        Some(v) if re.is_match(line) => {
            let mut first = true;
            re.replace_all(line, |c: &regex::Captures| {
                if std::mem::take(&mut first) {
                    format!("{}{}{v}{}", &c[1], &c[2], &c[4])
                } else {
                    String::new()
                }
            })
            .into_owned()
        }
        Some(v) => match line_format(&task, cfg) {
            TaskFormat::Emoji => append_field(line, &format!(" [{}:: {v}]", keys[0])),
            _ => append_field(line, &format!("  [{}:: {v}]", keys[0])),
        },
        None => re.replace_all(line, "").trim_end().to_string(),
    }
}

/// Set, replace or remove the time a task's line begins with (Day Planner's form).
pub fn set_time(line: &str, time: Option<&str>) -> String {
    let Some((_, _, body)) = split_task_line(line) else {
        return line.to_string();
    };
    let at = body.as_ptr() as usize - line.as_ptr() as usize;
    let rest = &body[crate::events::leading_time(body).map_or(0, |t| t.2)..];
    let tail = &line[at + body.len()..];
    match time {
        Some(t) => format!("{}{t} {rest}{tail}", &line[..at]),
        None => format!("{}{rest}{tail}", &line[..at]),
    }
    .trim_end()
    .to_string()
}

/// Apply several field changes to a task line, keeping its format. A status change to done
/// can add the next occurrence of a recurring task, so this returns one or two lines.
pub fn set_fields(
    line: &str,
    e: &FieldEdits,
    today: NaiveDate,
    cfg: &TasksConfig,
) -> Result<Vec<String>, String> {
    let Some(task) = parse_task_line(line) else {
        return Err("not a task line".into());
    };
    if e.status_name.is_some() {
        return Err("a status name is for tasks from sources; a line takes a status".into());
    }
    if e.iteration.is_some() {
        return Err("an iteration is for tasks from sources".into());
    }
    let mut l = line.to_string();
    if let Some(d) = &e.description {
        if d.trim().is_empty() {
            return Err("the description is empty".into());
        }
        l = set_description(&l, d);
    }
    if let Some(value) = &e.time {
        let v = value.as_deref().map(str::trim).filter(|v| !v.is_empty());
        let time = match v {
            None => None,
            Some(v) => Some(
                crate::events::leading_time(v)
                    .filter(|t| t.2 == v.len())
                    .map(|(a, b, _)| crate::events::time_text(a, b))
                    .ok_or_else(|| format!("not a time (try 09:00 or 09:00 - 10:30): {v:?}"))?,
            ),
        };
        l = set_time(&l, time.as_deref());
    }
    if let Some(p) = &e.priority {
        let p = Priority::parse(p).ok_or_else(|| format!("unknown priority {p:?}"))?;
        if p != task.priority {
            l = set_priority(&l, p, cfg);
        }
    }
    if let Some(r) = &e.recurrence {
        let r = r.trim();
        if Some(r) != task.recurrence.as_deref().map(str::trim)
            && !(r.is_empty() && task.recurrence.is_none())
        {
            l = set_recurrence(&l, Some(r), cfg);
        }
    }
    let mut dates = vec![];
    for (field, value) in [
        ("start", &e.start),
        ("scheduled", &e.scheduled),
        ("due", &e.due),
    ] {
        let Some(value) = value else { continue };
        let value = match value.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(s) => Some(
                parse_date(s)
                    .map(|d| d.format("%Y-%m-%d").to_string())
                    .or_else(|| parse_date_rule(field, s))
                    .ok_or_else(|| format!("not a date for {field}: {s:?}"))?,
            ),
        };
        dates.push((field, value));
    }
    l = set_dates(&l, &dates, cfg);
    if let Some(value) = &e.remind {
        let r = match value.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(s) => Some(
                parse_remind(s).ok_or_else(|| {
                    format!(
                        "not a date, a date and time, or a time from the task's date (due-2d) to remind: {s:?}"
                    )
                })?,
            ),
        };
        if r != task.remind || r.is_none() {
            l = set_remind(&l, r.as_deref(), cfg);
        }
    }
    if let Some(names) = &e.assignees {
        let names: Vec<String> = names
            .iter()
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect();
        if let Some(bad) = names
            .iter()
            .find(|n| !field_value_ok(n) || (!n.starts_with("[[") && n.contains([',', ';'])))
        {
            return Err(format!("not a name for an assignee: {bad:?}"));
        }
        if names != task.assignees {
            let joined = names.join(", ");
            l = set_field(&l, &["assignee", "assignees"], Some(&joined), cfg);
        }
    }
    if let Some(value) = &e.estimate {
        let v = value.as_deref().map(str::trim).filter(|v| !v.is_empty());
        if let Some(v) = v
            && crate::team::parse_hours(v, 8.0).is_none()
        {
            return Err(format!("not an estimate (try 4h, 90m, 1.5d): {v:?}"));
        }
        if v != task.estimate.as_deref() {
            l = set_field(&l, &["estimate"], v, cfg);
        }
    }
    if let Some(id) = &e.id {
        let id = id.as_deref().map(str::trim).filter(|v| !v.is_empty());
        if let Some(bad) = id.filter(|i| !valid_task_id(i)) {
            return Err(format!(
                "an ID is letters, digits, _ and - only, not {bad:?}"
            ));
        }
        if id != task.id.as_deref() {
            l = set_task_id(&l, id, cfg);
        }
    }
    if let Some(ids) = &e.depends_on {
        let ids: Vec<String> = ids
            .iter()
            .map(|i| i.trim().to_string())
            .filter(|i| !i.is_empty())
            .collect();
        if let Some(bad) = ids.iter().find(|i| !valid_task_id(i)) {
            return Err(format!(
                "an ID is letters, digits, _ and - only, not {bad:?}"
            ));
        }
        if ids != task.depends_on {
            l = set_depends_on(&l, &ids, cfg);
        }
    }
    if let Some(fields) = &e.fields {
        static KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z][\w-]*$").unwrap());
        for (k, v) in fields {
            if !KEY.is_match(k) || OWN_KEYS.contains(&k.to_lowercase().as_str()) {
                return Err(format!("not a field Ox can set this way: {k:?}"));
            }
            let v = v.as_deref().map(str::trim).filter(|v| !v.is_empty());
            if let Some(v) = v
                && !field_value_ok(v)
            {
                return Err(format!(
                    "{k}: a value cannot hold ] or ) outside a link: {v:?}"
                ));
            }
            let current = task
                .fields
                .iter()
                .find(|f| f.key.eq_ignore_ascii_case(k))
                .map(|f| f.value.as_str());
            if v != current {
                l = set_field(&l, &[k.as_str()], v, cfg);
            }
        }
    }
    if let Some(s) = &e.status {
        let mut chars = s.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else {
            return Err(format!("a status is one character, not {s:?}"));
        };
        if c != task.status {
            return Ok(set_status_line(&l, c, today, cfg));
        }
    }
    Ok(vec![l])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependency_fields_are_written_in_the_lines_format() {
        let cfg = TasksConfig::default();
        let emoji = "- [ ] Draft the budget ⛔ aims 📅 2026-12-09";
        assert_eq!(
            set_task_id(emoji, Some("budget"), &cfg),
            "- [ ] Draft the budget ⛔ aims 📅 2026-12-09 🆔 budget"
        );
        assert_eq!(
            set_depends_on(emoji, &["aims".into(), "plan".into()], &cfg),
            "- [ ] Draft the budget ⛔ aims,plan 📅 2026-12-09"
        );
        assert_eq!(
            set_depends_on(emoji, &[], &cfg),
            "- [ ] Draft the budget 📅 2026-12-09"
        );
        let with_id = "- [ ] Draft 🆔 old 📅 2026-12-09";
        assert_eq!(
            set_task_id(with_id, Some("new"), &cfg),
            "- [ ] Draft 🆔 new 📅 2026-12-09"
        );
        assert_eq!(
            set_task_id(with_id, None, &cfg),
            "- [ ] Draft 📅 2026-12-09"
        );
        let dv = "- [ ] Review  [due:: 2026-12-09]  [dependsOn:: budget]";
        assert_eq!(
            set_task_id(dv, Some("review"), &cfg),
            "- [ ] Review  [due:: 2026-12-09]  [dependsOn:: budget]  [id:: review]"
        );
        assert_eq!(
            set_depends_on(dv, &["budget".into(), "aims".into()], &cfg),
            "- [ ] Review  [due:: 2026-12-09]  [dependsOn:: budget,aims]"
        );
        assert_eq!(
            set_depends_on(dv, &[], &cfg),
            "- [ ] Review  [due:: 2026-12-09]"
        );
        // A line with no format yet takes the vault's.
        let dv_cfg = TasksConfig {
            format: "dataview".into(),
            ..TasksConfig::default()
        };
        assert_eq!(
            set_task_id("- [ ] Plain", Some("p1"), &dv_cfg),
            "- [ ] Plain  [id:: p1]"
        );
        let emoji_cfg = TasksConfig {
            format: "emoji".into(),
            ..TasksConfig::default()
        };
        assert_eq!(
            set_depends_on("- [ ] Plain", &["p1".into()], &emoji_cfg),
            "- [ ] Plain ⛔ p1"
        );
        // A block ID stays last.
        assert_eq!(
            set_task_id("- [ ] Card ^blk", Some("c1"), &dv_cfg),
            "- [ ] Card  [id:: c1] ^blk"
        );
    }

    #[test]
    fn dependencies_read_with_spaces_after_commas() {
        let t = parse_task_line("- [ ] Ship ⛔ aims, budget 📅 2026-12-09").unwrap();
        assert_eq!(t.depends_on, ["aims", "budget"]);
        assert_eq!(t.description, "Ship");
        let t = parse_task_line("- [ ] Ship  [dependsOn:: aims, budget]").unwrap();
        assert_eq!(t.depends_on, ["aims", "budget"]);
    }

    #[test]
    fn next_occurrences_are_numbered() {
        assert_eq!(next_occurrence_id("wr", &|_| false), "wr-2");
        assert_eq!(next_occurrence_id("wr-2", &|_| false), "wr-3");
        assert_eq!(
            next_occurrence_id("wr", &|c| c == "wr-2" || c == "wr-3"),
            "wr-4"
        );
        let cfg = TasksConfig::default();
        let today = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let lines = set_status_line(
            "- [ ] Weekly report 🔁 every week 📅 2026-12-07 🆔 wr ⛔ data",
            'x',
            today,
            &cfg,
        );
        assert_eq!(lines.len(), 2);
        let next = parse_task_line(&lines[0]).unwrap();
        let done = parse_task_line(&lines[1]).unwrap();
        assert_eq!(next.id.as_deref(), Some("wr-2"));
        assert_eq!(next.depends_on, ["data"]);
        assert_eq!(done.id.as_deref(), Some("wr"));
        assert_eq!(done.status, 'x');
    }

    #[test]
    fn set_fields_sets_the_id_and_dependencies() {
        let cfg = TasksConfig::default();
        let today = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let e = FieldEdits {
            id: Some(Some("t1".into())),
            depends_on: Some(vec!["a".into(), " b ".into()]),
            ..Default::default()
        };
        assert_eq!(
            set_fields("- [ ] Task 📅 2026-12-09", &e, today, &cfg).unwrap(),
            ["- [ ] Task 📅 2026-12-09 🆔 t1 ⛔ a,b"]
        );
        let bad = FieldEdits {
            id: Some(Some("no spaces".into())),
            ..Default::default()
        };
        assert!(set_fields("- [ ] Task", &bad, today, &cfg).is_err());
        let unchanged = FieldEdits {
            depends_on: Some(vec!["a".into()]),
            ..Default::default()
        };
        assert_eq!(
            set_fields("- [ ] T ⛔ a", &unchanged, today, &cfg).unwrap(),
            ["- [ ] T ⛔ a"]
        );
    }

    #[test]
    fn kanban_card_dates() {
        let t = parse_task_line("- [ ] Ship the poster @{2026-12-01} @@{14:30} #conf").unwrap();
        assert_eq!(t.due, NaiveDate::from_ymd_opt(2026, 12, 1));
        assert_eq!(t.description, "Ship the poster #conf");
        // A Tasks due date wins over the card date.
        let t = parse_task_line("- [ ] A @{2026-12-01} 📅 2026-12-05").unwrap();
        assert_eq!(t.due, NaiveDate::from_ymd_opt(2026, 12, 5));
        let cfg = TasksConfig::default();
        let line = "- [ ] Ship the poster @{2026-12-01} #conf";
        assert_eq!(
            set_date_field(line, "due", NaiveDate::from_ymd_opt(2026, 12, 3), &cfg),
            "- [ ] Ship the poster @{2026-12-03} #conf"
        );
        assert_eq!(
            set_date_field(line, "due", None, &cfg),
            "- [ ] Ship the poster #conf"
        );
        // Not an e-mail address or a mention.
        assert_eq!(parse_task_line("- [ ] mail a@{x}").unwrap().due, None);
    }

    fn cfg(format: &str) -> TasksConfig {
        TasksConfig {
            format: format.into(),
            ..Default::default()
        }
    }
    fn d(s: &str) -> NaiveDate {
        parse_date(s).unwrap()
    }

    #[test]
    fn parses_dataview_tasks() {
        let t = parse_task_line("- [ ] [[Passport Renewal]] #todo/later/travel  [start:: 2026-11-09]  [scheduled:: 2026-11-02]  [due:: 2026-11-30] [project:: x] ^abc").unwrap();
        assert_eq!(t.status, ' ');
        assert_eq!(
            (t.start, t.scheduled, t.due),
            (
                Some(d("2026-11-09")),
                Some(d("2026-11-02")),
                Some(d("2026-11-30"))
            )
        );
        assert_eq!(
            t.description,
            "[[Passport Renewal]] #todo/later/travel [project:: x]"
        );
        assert_eq!(t.tags, vec!["todo/later/travel"]);
        assert_eq!(t.block_id.as_deref(), Some("abc"));
        assert_eq!(t.format, TaskFormat::Dataview);
        let t =
            parse_task_line("  * [x] thing  [completion:: 2025-07-21] [priority:: high]").unwrap();
        assert_eq!(
            (t.status, t.done, t.priority),
            ('x', Some(d("2025-07-21")), Priority::High)
        );
    }

    #[test]
    fn parses_emoji_tasks() {
        let t = parse_task_line(
            "- [ ] Pay rent ⏫ 🔁 every month on the 1st 📅 2026-12-01 ⏳ 2026-11-28 #home",
        )
        .unwrap();
        assert_eq!(t.priority, Priority::High);
        assert_eq!(t.recurrence.as_deref(), Some("every month on the 1st"));
        assert_eq!(
            (t.due, t.scheduled),
            (Some(d("2026-12-01")), Some(d("2026-11-28")))
        );
        assert_eq!(t.description, "Pay rent #home");
        assert_eq!(t.format, TaskFormat::Emoji);
        assert!(parse_task_line("- [] not a task").is_none());
        assert!(parse_task_line("text - [ ] no").is_none());
        assert_eq!(parse_task_line("1. [/] numbered").unwrap().status, '/');
        assert_eq!(
            parse_task_line("> - [ ] in a callout").unwrap().description,
            "in a callout"
        );
    }

    #[test]
    fn list_tree() {
        let mut lt = ListTracker::default();
        let lines = [
            "# H",
            "- [ ] parent",
            "    - child note",
            "    - [ ] child task",
            "        - grandchild",
            "- plain",
            "    - not stored",
            "text",
            "- [x] other",
        ];
        for (i, l) in lines.iter().enumerate() {
            if let Some(h) = l.strip_prefix("# ") {
                lt.heading(h);
            } else {
                lt.line(i as u32, l);
            }
        }
        let got: Vec<_> = lt
            .items
            .iter()
            .map(|i| (i.line, i.parent, i.task.is_some()))
            .collect();
        assert_eq!(
            got,
            vec![
                (1, None, true),
                (2, Some(1), false),
                (3, Some(1), true),
                (4, Some(3), false),
                (8, None, true)
            ]
        );
        assert_eq!(lt.items[0].heading.as_deref(), Some("H"));
    }

    #[test]
    fn recurrence_rules() {
        let r = d("2026-11-26"); // a Thursday
        assert_eq!(next_date("every day", r), Some(d("2026-11-27")));
        assert_eq!(next_date("every 3 days", r), Some(d("2026-11-29")));
        assert_eq!(
            next_date("every weekday", r.succ_opt().unwrap()),
            Some(d("2026-11-30"))
        );
        assert_eq!(next_date("every week", r), Some(d("2026-12-03")));
        assert_eq!(next_date("every week on Monday", r), Some(d("2026-11-30")));
        assert_eq!(
            next_date("every monday and thursday", r),
            Some(d("2026-11-30"))
        );
        assert_eq!(
            next_date("every 2 weeks on Monday", r),
            Some(d("2026-12-07"))
        );
        assert_eq!(
            next_date("every month", d("2026-01-31")),
            Some(d("2026-02-28"))
        );
        assert_eq!(
            next_date("every month on the 1st", r),
            Some(d("2026-12-01"))
        );
        assert_eq!(
            next_date("every month on the last", r),
            Some(d("2026-12-31"))
        );
        assert_eq!(
            next_date("every month on the last friday", r),
            Some(d("2026-12-25"))
        );
        assert_eq!(
            next_date("every month on the second tuesday", r),
            Some(d("2026-12-08"))
        );
        assert_eq!(next_date("every year", r), Some(d("2027-11-26")));
        assert_eq!(
            next_date("every two weeks when done", r),
            Some(d("2026-12-10"))
        );
        assert_eq!(next_date("sometimes", r), None);
    }

    #[test]
    fn toggles_with_dates_and_recurrence() {
        let today = d("2026-11-26");
        let c = cfg("dataview");
        assert_eq!(
            toggle_line("- [ ] a  [due:: 2026-11-20] ^id1", today, &c),
            vec!["- [x] a  [due:: 2026-11-20]  [completion:: 2026-11-26] ^id1"]
        );
        assert_eq!(
            toggle_line("- [x] a  [completion:: 2026-11-26]", today, &c),
            vec!["- [ ] a"]
        );
        assert_eq!(
            toggle_line(
                "- [ ] pay ⏫ 🔁 every week 📅 2026-11-20",
                today,
                &cfg("dataview")
            ),
            vec![
                "- [ ] pay ⏫ 🔁 every week 📅 2026-11-27",
                "- [x] pay ⏫ 🔁 every week 📅 2026-11-20 ✅ 2026-11-26"
            ]
        );
        assert_eq!(
            toggle_line(
                "- [ ] water  [repeat:: every 3 days when done]  [scheduled:: 2026-11-01]",
                today,
                &c
            ),
            vec![
                "- [ ] water  [repeat:: every 3 days when done]  [scheduled:: 2026-11-29]",
                "- [x] water  [repeat:: every 3 days when done]  [scheduled:: 2026-11-01]  [completion:: 2026-11-26]"
            ]
        );
        // A plain task uses the configured format.
        assert_eq!(
            toggle_line("- [ ] plain", today, &cfg("emoji")),
            vec!["- [x] plain ✅ 2026-11-26"]
        );
        assert_eq!(
            toggle_line("- [/] doing", today, &c),
            vec!["- [x] doing  [completion:: 2026-11-26]"]
        );
        assert_eq!(
            set_date_field("- [ ] a ^b", "due", Some(today), &c),
            "- [ ] a  [due:: 2026-11-26] ^b"
        );
        assert_eq!(
            set_date_field("- [ ] a 📅 2026-01-01", "due", Some(today), &c),
            "- [ ] a 📅 2026-11-26"
        );
        assert_eq!(
            set_date_field("- [ ] a  [due:: 2026-01-01] x", "due", None, &c),
            "- [ ] a x"
        );
    }

    #[test]
    fn urgency_matches_tasks() {
        let today = d("2026-11-26");
        let t = Task {
            due: Some(today),
            priority: Priority::High,
            ..Default::default()
        };
        // due today: 12 * (14 * 0.8 / 21 + 0.2) = 8.8, plus high 6.0
        assert_eq!(urgency(&t, today), 14.8);
        let t = Task {
            scheduled: Some(today),
            ..Default::default()
        };
        assert_eq!(urgency(&t, today), 6.95);
    }

    #[test]
    fn set_fields_keeps_the_format() {
        let today = d("2026-11-27");
        let c = cfg("dataview");
        let edits = |json: &str| -> FieldEdits { serde_json::from_str(json).unwrap() };
        // Dataview: change due, add start, raise priority; other text untouched.
        let line = "  - [ ] Budget justification #work/grant  [scheduled:: 2026-11-24]  [due:: 2026-12-02] ^b1";
        let out = set_fields(
            line,
            &edits(r#"{"due":"2026-12-04","start":"2026-11-23","priority":"high"}"#),
            today,
            &c,
        )
        .unwrap();
        assert_eq!(
            out,
            vec![
                "  - [ ] Budget justification #work/grant  [scheduled:: 2026-11-24]  [due:: 2026-12-04]  [priority:: high]  [start:: 2026-11-23] ^b1"
            ]
        );
        let t = parse_task_line(&out[0]).unwrap();
        assert_eq!(
            (t.due, t.start, t.priority),
            (Some(d("2026-12-04")), Some(d("2026-11-23")), Priority::High)
        );
        // Removing a date with null, and nothing else changes.
        let out = set_fields(
            line,
            &edits(r#"{"scheduled":null,"due":"2026-12-02"}"#),
            today,
            &c,
        )
        .unwrap();
        assert_eq!(
            out,
            vec!["  - [ ] Budget justification #work/grant  [due:: 2026-12-02] ^b1"]
        );
        // Emoji lines stay emoji.
        let line = "- [ ] Pay rent 🔁 every month 📅 2026-12-01";
        let out = set_fields(line, &edits(r#"{"due":"2026-12-03","priority":"highest","recurrence":"every month on the 1st"}"#), today, &c).unwrap();
        let t = parse_task_line(&out[0]).unwrap();
        assert_eq!(t.description, "Pay rent");
        assert_eq!(t.due, Some(d("2026-12-03")));
        assert_eq!(t.priority, Priority::Highest);
        assert_eq!(t.recurrence.as_deref(), Some("every month on the 1st"));
        assert!(!out[0].contains("[due::"), "{}", out[0]);
        // Description edits leave the fields alone.
        let line = "- [ ] Book movers #todo/later/moving  [due:: 2026-11-27]";
        let out = set_fields(
            line,
            &edits(r#"{"description":"Book the movers #todo/later/moving"}"#),
            today,
            &c,
        )
        .unwrap();
        assert_eq!(
            out,
            vec!["- [ ] Book the movers #todo/later/moving  [due:: 2026-11-27]"]
        );
        // Completing a recurring task adds the next occurrence.
        let line = "- [ ] Pay rent  [due:: 2026-12-01]  [repeat:: every month]";
        let out = set_fields(line, &edits(r#"{"status":"x"}"#), today, &c).unwrap();
        assert_eq!(out.len(), 2);
        assert!(
            out[0].contains("[due:: 2027-01-01]") && out[0].starts_with("- [ ]"),
            "{out:?}"
        );
        assert!(
            out[1].starts_with("- [x]") && out[1].contains("[completion:: 2026-11-27]"),
            "{out:?}"
        );
        // Bad input is refused.
        assert!(set_fields(line, &edits(r#"{"due":"soon"}"#), today, &c).is_err());
        assert!(set_fields("plain text", &edits("{}"), today, &c).is_err());
    }

    #[test]
    fn reminders_are_read_set_and_move_with_recurring_tasks() {
        let cfg = TasksConfig {
            set_done_date: true,
            set_created_date: false,
            recurrence_on_next_line: false,
            ..Default::default()
        };
        // Read: a date, or a date and a time, in a fixed form; taken out of the description.
        let t = parse_task_line("- [ ] Pay rent 📅 2026-12-10 [remind:: 2026-12-09 9:05] #home")
            .unwrap();
        assert_eq!(t.remind.as_deref(), Some("2026-12-09 09:05"));
        assert_eq!(t.description, "Pay rent #home");
        // Ox's own field leaves an emoji-format line in that format.
        assert_eq!(t.format, TaskFormat::Emoji);
        let t = parse_task_line("- [ ] Call (remind:: 2026-12-09T14:30:00)").unwrap();
        assert_eq!(t.remind.as_deref(), Some("2026-12-09 14:30"));
        assert_eq!(t.format, TaskFormat::None);
        let t = parse_task_line("- [ ] Call [Remind:: 2026-12-09]  [due:: 2026-12-10]").unwrap();
        assert_eq!(t.remind.as_deref(), Some("2026-12-09"));
        assert_eq!(t.format, TaskFormat::Dataview);
        // A template's placeholder not filled in is no reminder, and stays as text.
        let t = parse_task_line("- [ ] Call [remind:: {{date}}]").unwrap();
        assert_eq!(t.remind, None);
        assert_eq!(t.description, "Call [remind:: {{date}}]");
        assert_eq!(parse_remind("2026-12-09 24:00"), None);
        assert_eq!(parse_remind("2026-02-30"), None);
        assert_eq!(parse_remind(" 2026-12-09 "), Some("2026-12-09".into()));

        // Set at the end (before a block ID), change where it stands, remove.
        let line = "- [ ] Pay rent 📅 2026-12-10 ^rent";
        let set = set_remind(line, Some("2026-12-09 09:00"), &cfg);
        assert_eq!(
            set,
            "- [ ] Pay rent 📅 2026-12-10 [remind:: 2026-12-09 09:00] ^rent"
        );
        assert_eq!(
            set_remind(&set, Some("2026-12-09 18:00"), &cfg),
            "- [ ] Pay rent 📅 2026-12-10 [remind:: 2026-12-09 18:00] ^rent"
        );
        assert_eq!(set_remind(&set, None, &cfg), line);
        assert_eq!(set_remind(line, None, &cfg), line);
        assert_eq!(
            set_remind("- [ ] Pay  [due:: 2026-12-10]", Some("2026-12-09"), &cfg),
            "- [ ] Pay  [due:: 2026-12-10]  [remind:: 2026-12-09]"
        );

        // Through set_fields: checked, and a placeholder is replaced where it stands.
        let today = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let edits = |v: Option<&str>| FieldEdits {
            remind: Some(v.map(str::to_string)),
            ..Default::default()
        };
        assert_eq!(
            set_fields(
                "- [ ] Call [remind:: {{date}}] #work",
                &edits(Some("2026-12-08 9:30")),
                today,
                &cfg
            )
            .unwrap(),
            vec!["- [ ] Call [remind:: 2026-12-08 09:30] #work"]
        );
        assert!(set_fields("- [ ] Call", &edits(Some("soon")), today, &cfg).is_err());
        assert_eq!(
            set_fields(
                "- [ ] Call [remind:: 2026-12-08]",
                &edits(None),
                today,
                &cfg
            )
            .unwrap(),
            vec!["- [ ] Call"]
        );
        assert_eq!(
            set_fields("- [ ] Call", &edits(None), today, &cfg).unwrap(),
            vec!["- [ ] Call"]
        );

        // A recurring task's next occurrence: the reminder keeps its distance from the date.
        let lines = set_status_line(
            "- [ ] Pay rent 🔁 every month 📅 2026-12-10 [remind:: 2026-12-09 09:00]",
            'x',
            today,
            &cfg,
        );
        assert_eq!(
            lines,
            vec![
                "- [ ] Pay rent 🔁 every month 📅 2027-01-10 [remind:: 2027-01-09 09:00]",
                "- [x] Pay rent 🔁 every month 📅 2026-12-10 [remind:: 2026-12-09 09:00] ✅ 2026-12-07",
            ]
        );
        // `when done`: from today.
        let lines = set_status_line(
            "- [ ] Water 🔁 every week when done 📅 2026-12-01 [remind:: 2026-11-30]",
            'x',
            today,
            &cfg,
        );
        assert_eq!(
            lines[0],
            "- [ ] Water 🔁 every week when done 📅 2026-12-14 [remind:: 2026-12-13]"
        );
        // No dates but the reminder: it is the date that moves.
        let lines = set_status_line(
            "- [ ] Stretch 🔁 every day when done [remind:: 2026-12-01 18:00]",
            'x',
            today,
            &cfg,
        );
        assert_eq!(
            lines[0],
            "- [ ] Stretch 🔁 every day when done [remind:: 2026-12-08 18:00]"
        );
    }

    #[test]
    fn reminders_relative_to_the_tasks_date() {
        let cfg = TasksConfig {
            set_done_date: true,
            set_created_date: false,
            recurrence_on_next_line: false,
            ..Default::default()
        };
        // Read, tidied, and worked out from the date it names.
        let t = parse_task_line("- [ ] Renew passport 📅 2026-12-20 [remind:: due-2d]").unwrap();
        assert_eq!(t.remind.as_deref(), Some("due-2d"));
        assert_eq!(t.remind_at.as_deref(), Some("2026-12-18"));
        assert_eq!(t.description, "Renew passport");
        let t = parse_task_line(
            "- [ ] Pack [scheduled:: 2026-12-20]  [remind:: Scheduled - 1 week 17:30]",
        )
        .unwrap();
        assert_eq!(t.remind.as_deref(), Some("scheduled-7d 17:30"));
        assert_eq!(t.remind_at.as_deref(), Some("2026-12-13 17:30"));
        let t = parse_task_line("- [ ] Start 🛫 2026-12-20 [remind:: start at 8:05]").unwrap();
        assert_eq!(t.remind.as_deref(), Some("start 08:05"));
        assert_eq!(t.remind_at.as_deref(), Some("2026-12-20 08:05"));
        assert_eq!(parse_remind("due+3days"), Some("due+3d".into()));
        assert_eq!(parse_remind("due-0d"), Some("due".into()));
        // An absolute one is its own time.
        let t = parse_task_line("- [ ] Pay 📅 2026-12-20 [remind:: 2026-12-19 9:00]").unwrap();
        assert_eq!(t.remind_at.as_deref(), Some("2026-12-19 09:00"));
        // Without the date it names, it is kept but never comes.
        let t = parse_task_line("- [ ] Pay 📅 2026-12-20 [remind:: scheduled-1d]").unwrap();
        assert_eq!(t.remind.as_deref(), Some("scheduled-1d"));
        assert_eq!(t.remind_at, None);
        // Not a reminder: stays as text.
        for bad in ["due-2h", "due-2", "done-1d", "due-1d 25:00", "due 2d"] {
            assert_eq!(parse_remind(bad), None, "{bad}");
        }

        // Set through set_fields, as the task editor and `reminders:set` do.
        let today = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let edits = FieldEdits {
            remind: Some(Some("due - 2 days".into())),
            ..Default::default()
        };
        assert_eq!(
            set_fields("- [ ] Renew passport 📅 2026-12-20", &edits, today, &cfg).unwrap(),
            vec!["- [ ] Renew passport 📅 2026-12-20 [remind:: due-2d]"]
        );

        // A recurring task: the next occurrence keeps the rule, and so is reminded two days
        // before its own due date. With no date at all, nothing moves and nothing breaks.
        let lines = set_status_line(
            "- [ ] Pay rent 🔁 every month 📅 2026-12-10 [remind:: due-2d 09:00]",
            'x',
            today,
            &cfg,
        );
        assert_eq!(
            lines[0],
            "- [ ] Pay rent 🔁 every month 📅 2027-01-10 [remind:: due-2d 09:00]"
        );
        assert_eq!(
            parse_task_line(&lines[0]).unwrap().remind_at.as_deref(),
            Some("2027-01-08 09:00")
        );
        let lines = set_status_line(
            "- [ ] Water 🔁 every week when done 📅 2026-12-01 [remind:: due-1d]",
            'x',
            today,
            &cfg,
        );
        assert_eq!(
            lines[0],
            "- [ ] Water 🔁 every week when done 📅 2026-12-14 [remind:: due-1d]"
        );
        let lines = set_status_line(
            "- [ ] Stretch 🔁 every day when done [remind:: due]",
            'x',
            today,
            &cfg,
        );
        assert_eq!(
            lines[0],
            "- [ ] Stretch 🔁 every day when done [remind:: due]"
        );
    }

    #[test]
    fn scheduled_and_start_relative_to_another_date() {
        let cfg = TasksConfig {
            set_done_date: true,
            set_created_date: false,
            recurrence_on_next_line: false,
            ..Default::default()
        };
        let read = |l: &str| parse_task_line(l).unwrap();
        // Dataview, with a chain, and a reminder counted from a date that is itself counted.
        let t = read(
            "- [ ] Pack [start:: scheduled - 1 week] [scheduled:: due-2d] [due:: 2026-12-20] [remind:: scheduled-1d]",
        );
        assert_eq!(t.scheduled, Some(d("2026-12-18")));
        assert_eq!(t.start, Some(d("2026-12-11")));
        assert_eq!(t.start_rule.as_deref(), Some("scheduled-7d"));
        assert_eq!(t.remind_at.as_deref(), Some("2026-12-17"));
        assert_eq!(t.description, "Pack");
        // Emoji, and the Dataview form on an emoji line, which stays one.
        let t = read("- [ ] Pack 🛫 due-2d ⏳ due - 1 day 📅 2026-12-20 #trip");
        assert_eq!(t.start, Some(d("2026-12-18")));
        assert_eq!(t.scheduled, Some(d("2026-12-19")));
        assert_eq!(t.description, "Pack #trip");
        let t = read("- [ ] Pack 📅 2026-12-20 [start:: due]");
        assert_eq!(t.start, Some(d("2026-12-20")));
        assert_eq!(t.format, TaskFormat::Emoji);
        // Without the date named, or counted from each other: kept, with no date.
        let t = read("- [ ] Pack [start:: due-2d]");
        assert_eq!((t.start, t.start_rule.as_deref()), (None, Some("due-2d")));
        let t = read("- [ ] Pack [start:: scheduled-1d] [scheduled:: start+1d]");
        assert_eq!((t.start, t.scheduled), (None, None));
        // Not a rule for that field: text.
        for bad in [
            "[start:: start-1d]",
            "[start:: due-1d 09:00]",
            "[due:: start+1d]",
            "🛫 due soon",
            "🛫 start-1d",
        ] {
            let t = read(&format!("- [ ] Pack {bad}"));
            assert_eq!((t.start, t.start_rule, t.due), (None, None, None), "{bad}");
            assert_eq!(t.description, format!("Pack {bad}"));
        }

        let today = d("2026-12-07");
        let set = |l: &str, e: serde_json::Value| {
            set_fields(l, &serde_json::from_value(e).unwrap(), today, &cfg).unwrap()[0].clone()
        };
        let line = "- [ ] Pack 📅 2026-12-20 [start:: due-2d]";
        // The due date alone: the start follows. The whole task moved: the rule stays.
        let moved = "- [ ] Pack 📅 2026-12-23 [start:: due-2d]";
        assert_eq!(set(line, serde_json::json!({ "due": "2026-12-23" })), moved);
        assert_eq!(
            set(
                line,
                serde_json::json!({ "start": "2026-12-21", "due": "2026-12-23" })
            ),
            moved
        );
        // Set alone, a date replaces the rule, the day it stood for included.
        assert_eq!(
            set(line, serde_json::json!({ "start": "2026-12-18" })),
            "- [ ] Pack 📅 2026-12-20 [start:: 2026-12-18]"
        );
        assert_eq!(
            set(line, serde_json::json!({ "start": null })),
            "- [ ] Pack 📅 2026-12-20"
        );
        assert_eq!(
            set(
                "- [ ] Pack [start:: due-2d]",
                serde_json::json!({ "start": "" })
            ),
            "- [ ] Pack"
        );
        // Written in the line's format, and read back.
        assert_eq!(
            set(
                "- [ ] Pack 📅 2026-12-20",
                serde_json::json!({ "start": "due - 2 days", "scheduled": "due" })
            ),
            "- [ ] Pack 📅 2026-12-20 🛫 due-2d ⏳ due+0d"
        );
        assert_eq!(
            set(
                "- [ ] Pack 🛫 due-2d 📅 2026-12-20",
                serde_json::json!({ "start": "due-1w" })
            ),
            "- [ ] Pack 🛫 due-7d 📅 2026-12-20"
        );
        let own = FieldEdits {
            start: Some(Some("start-1d".into())),
            ..Default::default()
        };
        assert!(set_fields(line, &own, today, &cfg).is_err());

        // Recurring tasks keep the rule, `when done` too, and when the recurrence goes by it.
        for (before, after) in [
            (
                "- [ ] Rent 🔁 every month ⏳ due-3d 📅 2026-12-10",
                "- [ ] Rent 🔁 every month ⏳ due-3d 📅 2027-01-10",
            ),
            (
                "- [ ] Water 🔁 every week when done 🛫 due-1d 📅 2026-12-01",
                "- [ ] Water 🔁 every week when done 🛫 due-1d 📅 2026-12-14",
            ),
            (
                "- [ ] Air 🔁 every week when done 🛫 2026-12-01 ⏳ start+2d",
                "- [ ] Air 🔁 every week when done 🛫 2026-12-12 ⏳ start+2d",
            ),
        ] {
            assert_eq!(set_status_line(before, 'x', today, &cfg)[0], after);
        }
    }

    #[test]
    fn assignees_estimates_and_other_fields() {
        let t = parse_task_line(
            "- [ ] Draft the brief [assignee:: Jane, [[Joe Bloggs]]] [estimate:: 1d 2h] [project:: Atlas] 📅 2026-12-01",
        )
        .unwrap();
        assert_eq!(t.assignees, vec!["Jane", "[[Joe Bloggs]]"]);
        assert_eq!(t.estimate.as_deref(), Some("1d 2h"));
        assert_eq!(
            t.fields,
            vec![Field {
                key: "project".into(),
                value: "Atlas".into()
            }]
        );
        // Ox's fields leave the description; others stay in it, and the line stays emoji-format.
        assert_eq!(t.description, "Draft the brief [project:: Atlas]");
        assert_eq!(t.format, TaskFormat::Emoji);
        // An estimate that does not read, and a second assignee field, stay as text and fields.
        let t =
            parse_task_line("- [ ] A [estimate:: soon] [assignee:: X] [assignees:: Y]").unwrap();
        assert_eq!(t.estimate, None);
        assert_eq!(t.assignees, vec!["X"]);
        assert_eq!(t.description, "A [estimate:: soon] [assignees:: Y]");
        assert_eq!(t.fields.len(), 2);
        assert_eq!(t.format, TaskFormat::None);
        assert_eq!(split_names("a; b ,, [[c, d]]"), vec!["a", "b", "[[c, d]]"]);
    }

    #[test]
    fn setting_assignees_estimates_and_fields_keeps_the_line() {
        let today = d("2026-12-01");
        let set = |line: &str, json: &str, format: &str| {
            let e: FieldEdits = serde_json::from_str(json).unwrap();
            set_fields(line, &e, today, &cfg(format)).map(|v| v.join("\n"))
        };
        // New fields go at the end, before a block ID, in the line's spacing.
        assert_eq!(
            set(
                "- [ ] A 📅 2026-12-03 ^b1",
                r#"{"assignees":["Jane"],"estimate":"4h"}"#,
                "emoji"
            )
            .unwrap(),
            "- [ ] A 📅 2026-12-03 [assignee:: Jane] [estimate:: 4h] ^b1"
        );
        assert_eq!(
            set(
                "- [ ] A [due:: 2026-12-03]",
                r#"{"assignees":["Jane","Joe"]}"#,
                "dataview"
            )
            .unwrap(),
            "- [ ] A [due:: 2026-12-03]  [assignee:: Jane, Joe]"
        );
        // Changed where they stand, links and all; `assignees` is the same field.
        let line = "- [ ] A [assignees:: [[Jane Doe]]] [estimate:: 2h] [project:: x] ⏫";
        assert_eq!(
            set(
                line,
                r#"{"assignees":["Joe"],"estimate":"1.5d","fields":{"project":"y"}}"#,
                "emoji"
            )
            .unwrap(),
            "- [ ] A [assignees:: Joe] [estimate:: 1.5d] [project:: y] ⏫"
        );
        // Removed with null, "" or an empty list.
        assert_eq!(
            set(
                line,
                r#"{"assignees":[],"estimate":null,"fields":{"project":""}}"#,
                "emoji"
            )
            .unwrap(),
            "- [ ] A ⏫"
        );
        // A new field of any key.
        assert_eq!(
            set(
                "- [ ] A",
                r#"{"fields":{"gh_ticket":"an-org/app#12"}}"#,
                "dataview"
            )
            .unwrap(),
            "- [ ] A  [gh_ticket:: an-org/app#12]"
        );
        // Values that would not read back, and keys Ox reads as something else, are refused.
        for bad in [
            r#"{"estimate":"soon"}"#,
            r#"{"assignees":["a]b"]}"#,
            r#"{"assignees":["a, b"]}"#,
            r#"{"fields":{"due":"2026-12-01"}}"#,
            r#"{"fields":{"x":"a)b"}}"#,
            r#"{"fields":{"bad key":"v"}}"#,
        ] {
            assert!(set("- [ ] A", bad, "emoji").is_err(), "{bad}");
        }
        // Unchanged values leave the line alone.
        assert_eq!(
            set(
                line,
                r#"{"estimate":"2h","assignees":["[[Jane Doe]]"]}"#,
                "emoji"
            )
            .unwrap(),
            line
        );
    }

    #[test]
    fn the_time_a_line_begins_with() {
        let cfg = TasksConfig::default();
        let set = |line: &str, j: serde_json::Value| {
            let e: FieldEdits = serde_json::from_value(j).unwrap();
            set_fields(line, &e, "2027-01-12".parse().unwrap(), &cfg).map(|l| l[0].clone())
        };
        let l = "  - [ ] Write 📅 2027-01-15 ^a";
        let t = set(
            l,
            serde_json::json!({ "time": "9:00-10:30", "scheduled": "2027-01-12" }),
        )
        .unwrap();
        assert_eq!(
            t,
            "  - [ ] 09:00 - 10:30 Write 📅 2027-01-15 ⏳ 2027-01-12 ^a"
        );
        assert_eq!(
            set(&t, serde_json::json!({ "time": "11:00" })).unwrap(),
            t.replace("09:00 - 10:30", "11:00")
        );
        assert_eq!(
            set(&t, serde_json::json!({ "time": null, "scheduled": null })).unwrap(),
            l
        );
        assert_eq!(
            set(
                &t,
                serde_json::json!({ "description": "Read", "time": "11:00" })
            )
            .unwrap(),
            t.replace("09:00 - 10:30 Write", "11:00 Read")
        );
        assert!(set(l, serde_json::json!({ "time": "soon" })).is_err());
    }
}
