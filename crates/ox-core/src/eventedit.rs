//! Making and changing events (P25). Each change works out the new text of every note it
//! touches first, then writes them, each against the version it read; if one cannot be written,
//! those already written are put back. The result has what Undo needs.

use crate::daily;
use crate::events::{self, Def, FIELD, Item, Kind, hhmm};
use crate::inbox::insert_under;
use crate::parse::{ParsedNote, parse_markdown};
use crate::sections;
use crate::tasks;
use crate::timeline::Settings;
use crate::vault::{Error, LineEdit, Result, Vault, find_line};
use chrono::{Duration, NaiveDate};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// What a change did.
#[derive(Serialize, Debug, Default, Clone)]
pub struct Done {
    /// Where the event is now.
    pub path: String,
    pub line: u32,
    pub written: bool,
    /// Line edits that put every note back, once `renamed` is undone.
    pub undo: Vec<LineEdit>,
    /// A note made for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    /// An event note whose name began with its old date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub renamed: Option<(String, String)>,
    /// An event note deleted: moved to the trash.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trashed: Option<String>,
}

fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

/// Changes to an event; what is absent stays. `null` or "" takes a value away.
#[derive(Deserialize, Default, Debug, Clone)]
pub struct Fields {
    pub title: Option<String>,
    pub date: Option<NaiveDate>,
    #[serde(default, deserialize_with = "present")]
    pub end_date: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "present")]
    pub start: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub end: Option<Option<String>>,
    pub all_day: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    pub repeat: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub until: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "present")]
    pub remind: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub color: Option<Option<String>>,
    pub notes: Option<bool>,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    This,
    Later,
    #[default]
    All,
}

/// Which event, as the calendar lists it.
#[derive(Deserialize, Debug, Clone)]
pub struct Which {
    pub path: String,
    pub line: u32,
    #[serde(default)]
    pub raw: String,
    pub kind: Kind,
    /// The day of a repeating event the change is about.
    pub day: NaiveDate,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Update {
    #[serde(flatten)]
    pub which: Which,
    #[serde(default)]
    pub scope: Scope,
    #[serde(default)]
    pub set: Fields,
    #[serde(default)]
    pub delete: bool,
}

/// What to make.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum What {
    /// A list item in the day's daily note.
    Event,
    /// A task there, scheduled then.
    Task,
    /// A section there, ready for notes.
    Section,
    /// A list item in the note for repeating events.
    Repeat,
    /// A note in the events folder.
    Note,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Create {
    pub what: What,
    pub title: String,
    pub date: NaiveDate,
    pub end_date: Option<NaiveDate>,
    pub start: Option<String>,
    pub end: Option<String>,
    #[serde(default)]
    pub all_day: bool,
    pub repeat: Option<String>,
    pub remind: Option<String>,
    /// The note for repeating events, when the setting names none.
    pub note: Option<String>,
}

fn invalid(s: impl Into<String>) -> Error {
    Error::Invalid(s.into())
}

fn time(s: &str) -> Result<String> {
    events::parse_time(s)
        .map(hhmm)
        .ok_or_else(|| invalid(format!("not a time (14:00): {s:?}")))
}

fn opt_time(v: &Option<String>) -> Result<Option<String>> {
    v.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(time)
        .transpose()
}

fn text(v: &Option<String>) -> Option<String> {
    v.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn one_line(s: &str) -> Result<String> {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() {
        return Err(invalid("the title is empty"));
    }
    Ok(s)
}

fn field_ok(key: &str, v: &str) -> Result<()> {
    if v.contains([']', ')', '[', '\n']) {
        return Err(invalid(format!("{key} cannot hold brackets: {v:?}")));
    }
    Ok(())
}

fn check_rule(rule: &str, date: NaiveDate) -> Result<()> {
    field_ok("repeat", rule)?;
    if events::next_after(rule, date).is_none() {
        return Err(invalid(format!(
            "not a repeat Ox understands (every week on Tuesday, every month on the first Monday): {rule:?}"
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Several notes at once

struct Draft {
    hash: Option<String>,
    before: String,
    after: String,
}

/// New texts for notes, written together.
struct Drafts<'a> {
    v: &'a Vault,
    notes: BTreeMap<String, Draft>,
}

impl<'a> Drafts<'a> {
    fn new(v: &'a Vault) -> Drafts<'a> {
        Drafts {
            v,
            notes: BTreeMap::new(),
        }
    }

    fn read(&mut self, path: &str) -> Result<String> {
        if let Some(d) = self.notes.get(path) {
            return Ok(d.after.clone());
        }
        let r = self.v.read(path)?;
        self.notes.insert(
            path.to_string(),
            Draft {
                hash: Some(r.hash),
                before: r.content.clone(),
                after: r.content.clone(),
            },
        );
        Ok(r.content)
    }

    fn set(&mut self, path: &str, text: String) {
        match self.notes.get_mut(path) {
            Some(d) => d.after = text,
            None => {
                self.notes.insert(
                    path.to_string(),
                    Draft {
                        hash: None,
                        before: String::new(),
                        after: text,
                    },
                );
            }
        }
    }

    /// The day's daily note, made from its template if there is none.
    fn daily(&mut self, date: NaiveDate) -> Result<String> {
        let (path, _) = self.v.daily_open(date)?;
        self.read(&path)?;
        Ok(path)
    }

    /// Write them all, or none. Returns what undoes it.
    fn commit(&self) -> Result<(bool, Vec<LineEdit>, Option<String>)> {
        let mut undo = vec![];
        let mut created = None;
        let mut done: Vec<(&String, &Draft, String)> = vec![];
        for (path, d) in &self.notes {
            if d.hash.is_some() && d.before == d.after {
                continue;
            }
            let w = match &d.hash {
                Some(h) => self.v.write(path, &d.after, Some(h), false),
                None => self.v.create(path, &d.after),
            };
            match w {
                Ok(w) => done.push((path, d, w.hash)),
                Err(e) => {
                    for (path, d, hash) in done.into_iter().rev() {
                        if d.hash.is_some() {
                            let _ = self.v.write(path, &d.before, Some(&hash), false);
                        } else {
                            let _ = self.v.trash(path);
                        }
                    }
                    return Err(e);
                }
            }
            match d.hash {
                Some(_) => undo.push(diff(path, &d.after, &d.before)),
                None => created = Some(path.clone()),
            }
        }
        Ok((!done.is_empty(), undo, created))
    }

    fn done(&self, path: &str, line: u32) -> Result<Done> {
        let (written, undo, created) = self.commit()?;
        Ok(Done {
            path: path.to_string(),
            line,
            written,
            undo,
            created,
            ..Default::default()
        })
    }
}

/// The edit that makes `from` into `to`: the lines that differ, and one beside them when there
/// would be nothing to find the place by.
fn diff(path: &str, from: &str, to: &str) -> LineEdit {
    let lines = |t: &str| -> Vec<String> {
        t.split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect()
    };
    let (a, b) = (lines(from), lines(to));
    let mut head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    if a.len() - head - tail == 0 {
        if head > 0 {
            head -= 1;
        } else {
            tail = tail.saturating_sub(1);
        }
    }
    LineEdit {
        path: path.to_string(),
        line: head as u32,
        expect: a[head..a.len() - tail].to_vec(),
        new: b[head..b.len() - tail].to_vec(),
    }
}

// ---------------------------------------------------------------------------------------------
// Keys

/// Set (or with `None`, take away) a field of a list item: where it stands, else at the end,
/// before a block ID.
pub fn set_item_field(line: &str, key: &str, value: Option<&str>) -> String {
    static BLOCK_ID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\s\^[A-Za-z0-9-]+\s*$").unwrap());
    let hit = FIELD
        .captures_iter(line)
        .find(|c| c[1].eq_ignore_ascii_case(key))
        .map(|c| (c.get(0).unwrap().range(), c.get(2).unwrap().range()));
    match (hit, value) {
        (Some((_, v)), Some(new)) => format!("{}{new}{}", &line[..v.start], &line[v.end..]),
        (Some((all, _)), None) => {
            let before = line[..all.start].trim_end();
            // Never eat the space after the list marker.
            let gap = if line[all.end..].trim().is_empty() {
                ""
            } else {
                " "
            };
            let rest = line[all.end..].trim_start();
            let out = format!("{before}{gap}{rest}");
            out.trim_end().to_string()
        }
        (None, None) => line.to_string(),
        (None, Some(new)) => {
            let t = line.trim_end();
            let at = BLOCK_ID.find(t).map_or(t.len(), |m| m.start());
            format!("{} [{key}:: {new}]{}", t[..at].trim_end(), &t[at..])
        }
    }
}

fn set_item_title(line: &str, title: &str) -> String {
    let old = events::inline_title(line);
    if old == title {
        return line.to_string();
    }
    if !old.is_empty()
        && let Some(i) = line.find(&old)
    {
        return format!("{}{title}{}", &line[..i], &line[i + old.len()..]);
    }
    // Interleaved with its fields, or none: the title, then the fields.
    static MARK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+").unwrap());
    let at = MARK.find(line).map_or(0, |m| m.end());
    let fields: Vec<&str> = FIELD.find_iter(&line[at..]).map(|m| m.as_str()).collect();
    format!("{}{title} {}", &line[..at], fields.join(" "))
        .trim_end()
        .to_string()
}

fn set_heading_title(line: &str, title: &str) -> String {
    static H: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*#{1,6}\s+)(.*)$").unwrap());
    let Some(c) = H.captures(line) else {
        return title.to_string();
    };
    match crate::pandoc::trailing_attrs(&c[2]) {
        Some((at, _)) => format!("{}{title} {}", &c[1], c[2][at..].trim_start()),
        None => format!("{}{title}", &c[1]),
    }
}

/// `value` for a list item's field.
fn as_field(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => Some(
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", "),
        ),
        other => Some(other.to_string()),
    }
}

/// Change an event's keys where it is written.
fn write_keys(
    text: &str,
    def: &Def,
    title: Option<&str>,
    keys: &[(&str, Value)],
) -> Result<String> {
    match def.kind {
        Kind::Note => {
            let mut t = text.to_string();
            if let Some(title) = title {
                t = crate::yamlw::set_property(
                    &t,
                    "title",
                    Some(&crate::yamlw::from_json(&json!(title))),
                );
            }
            for (k, v) in keys {
                let y = (!v.is_null()).then(|| crate::yamlw::from_json(v));
                t = crate::yamlw::set_property(&t, k, y.as_ref());
            }
            Ok(t)
        }
        Kind::Section => {
            let mut t = sections::set(text, def.line, keys)
                .ok_or_else(|| invalid("the section's metadata does not read as YAML"))?;
            if let Some(title) = title {
                t = edit_line(&t, def.line, |l| set_heading_title(l, title));
            }
            Ok(t)
        }
        Kind::Inline => Ok(edit_line(text, def.line, |l| {
            let mut l = l.to_string();
            if let Some(title) = title {
                l = set_item_title(&l, title);
            }
            for (k, v) in keys {
                l = set_item_field(&l, k, as_field(v).as_deref());
            }
            l
        })),
    }
}

fn edit_line(text: &str, line: u32, f: impl FnOnce(&str) -> String) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    if let Some(l) = lines.get_mut(line as usize) {
        let cr = l.ends_with('\r');
        *l = f(l.trim_end_matches('\r')) + if cr { "\r" } else { "" };
    }
    lines.join("\n")
}

fn insert_after(text: &str, line: u32, new: &str) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let i = (line as usize).min(lines.len() - 1);
    let cr = lines[i].ends_with('\r');
    lines.insert(i + 1, format!("{new}{}", if cr { "\r" } else { "" }));
    lines.join("\n")
}

/// A day, as a key's value.
fn day(d: NaiveDate) -> Value {
    json!(d.format("%Y-%m-%d").to_string())
}

fn day_list(days: &[NaiveDate]) -> Value {
    if days.is_empty() {
        return Value::Null;
    }
    let v: Vec<Value> = days.iter().map(|d| day(*d)).collect();
    Value::Array(v)
}

/// The keys that change for these fields. `first` is the event's first day afterwards.
fn keys_for(def: &Def, set: &Fields, first: NaiveDate) -> Result<Vec<(&'static str, Value)>> {
    let mut keys: Vec<(&'static str, Value)> = vec![];
    // A date the note already gives is not written.
    if first != def.date {
        let from_note = !def.own_date;
        if def.days_of_week {
            // Rewritten by the caller.
        } else if !(from_note && first == def.date) {
            keys.push(("date", day(first)));
        }
    }
    let by = first - def.date;
    match set.end_date {
        Some(None) => {
            if def.end_date.is_some() {
                keys.push(("endDate", Value::Null));
            }
        }
        Some(Some(e)) => {
            if e < first {
                return Err(invalid("an event cannot end before it begins"));
            }
            let e = (e > first).then_some(e);
            if e != def.end_date {
                keys.push(("endDate", e.map_or(Value::Null, day)));
            }
        }
        None => {
            if let Some(e) = def.end_date
                && by != Duration::zero()
            {
                keys.push(("endDate", day(e + by)));
            }
        }
    }
    let start = match &set.start {
        Some(s) => Some(opt_time(s)?),
        None => None,
    };
    let all_day = set.all_day.unwrap_or(match &start {
        Some(s) => s.is_none(),
        None => def.all_day,
    });
    if all_day {
        if def.start.is_some() {
            keys.push(("startTime", Value::Null));
        }
        if def.end.is_some() {
            keys.push(("endTime", Value::Null));
        }
        if !def.all_day {
            keys.push(("allDay", json!(true)));
        }
    } else {
        if def.all_day {
            if start.as_ref().is_none_or(|s| s.is_none()) {
                return Err(invalid("it needs a start time, or to be all day"));
            }
            keys.push(("allDay", Value::Null));
        }
        if let Some(Some(s)) = &start
            && Some(s) != def.start.map(hhmm).as_ref()
        {
            keys.push(("startTime", json!(s)));
        }
        if let Some(e) = &set.end {
            let e = opt_time(e)?;
            if e != def.end.map(hhmm) {
                keys.push(("endTime", e.map_or(Value::Null, |e| json!(e))));
            }
        }
    }
    if let Some(r) = &set.repeat {
        let r = text(r);
        if let Some(r) = &r {
            check_rule(r, first)?;
        }
        if r != def.repeat {
            keys.push(("repeat", r.map_or(Value::Null, |r| json!(r))));
        }
    }
    if let Some(u) = &set.until
        && *u != def.until
    {
        keys.push(("endRecur", u.map_or(Value::Null, day)));
    }
    if let Some(r) = &set.remind {
        let r = text(r);
        if let Some(r) = &r
            && events::remind_at(r, first, def.start).is_none()
        {
            return Err(invalid(format!(
                "not a reminder (start-15m, start-1d 17:00, 2027-01-12 09:00): {r:?}"
            )));
        }
        if r != def.remind {
            keys.push(("remind", r.map_or(Value::Null, |r| json!(r))));
        }
    }
    if let Some(c) = &set.color {
        let c = text(c);
        if let Some(c) = &c {
            field_ok("color", c)?;
        }
        if c != def.color {
            keys.push(("color", c.map_or(Value::Null, |c| json!(c))));
        }
    }
    if let Some(n) = set.notes
        && n != def.notes
    {
        keys.push(("notes", if n { Value::Null } else { json!(false) }));
    }
    Ok(keys)
}

/// Put a note with Full Calendar's `daysOfWeek` into the words Ox writes: `repeat` and `date`.
fn plain_repeat(text: &str, def: &Def) -> String {
    let mut t = text.to_string();
    for k in ["type", "daysOfWeek", "startRecur"] {
        t = crate::yamlw::set_property(&t, k, None);
    }
    for (k, v) in [
        ("repeat", json!(def.repeat.clone().unwrap_or_default())),
        ("date", day(def.date)),
    ] {
        t = crate::yamlw::set_property(&t, k, Some(&crate::yamlw::from_json(&v)));
    }
    t
}

// ---------------------------------------------------------------------------------------------
// Finding

/// The event as it is written now, or a conflict when its line is not there any more.
fn find(v: &Vault, text: &str, w: &Which) -> Result<(ParsedNote, Def)> {
    let note = parse_markdown(text);
    let gone = || Error::Conflict {
        path: w.path.clone(),
        disk_hash: String::new(),
    };
    let line = match w.kind {
        Kind::Note => 0,
        _ => find_line(text, w.line, &w.raw).ok_or_else(gone)?,
    };
    let def = events::defs(&v.config(), &w.path, &note)
        .into_iter()
        .find(|d| d.kind == w.kind && (d.kind == Kind::Note || d.line == line))
        .ok_or_else(gone)?;
    Ok((note, def))
}

/// The event on its day, as the calendar shows it (with its notes).
fn occurrence(v: &Vault, w: &Which, line: u32) -> Option<Item> {
    let cfg = v.config();
    let idx = v.index();
    events::list(&idx, &cfg, w.day, w.day)
        .into_iter()
        .find(|i| i.path == w.path && i.line == line && i.kind == w.kind && i.day == w.day)
}

fn settings(v: &Vault) -> Settings {
    Settings::from_config(&v.config()).0
}

// ---------------------------------------------------------------------------------------------
// Changing

pub fn update(v: &Vault, u: &Update) -> Result<Done> {
    let mut d = Drafts::new(v);
    let w = &u.which;
    let text = d.read(&w.path)?;
    let (_, def) = find(v, &text, w)?;
    if u.delete {
        return delete(v, d, w, &def, u.scope);
    }
    let set = &u.set;
    let title = match &set.title {
        Some(t) => Some(one_line(t)?).filter(|t| *t != def.title),
        None => None,
    };
    if title.is_some() && def.task_line.is_some() {
        return Err(invalid("this is time for a task: change the task's title"));
    }
    let to = set.date.unwrap_or(w.day);
    let repeats = def.repeat.is_some();
    if !repeats {
        return change_once(v, d, w, &def, set, title.as_deref(), to);
    }
    match u.scope {
        Scope::This => change_this(v, d, w, &def, set, title.as_deref(), to),
        Scope::Later if w.day > def.date => change_later(v, d, w, &def, set, title.as_deref(), to),
        _ => {
            let mut text = d.read(&w.path)?;
            let (keys, _) = series_keys(&def, set, w.day, to)?;
            if def.days_of_week {
                text = plain_repeat(&text, &def);
            }
            let next = write_keys(&text, &def, title.as_deref(), &keys)?;
            d.set(&w.path, next);
            d.done(&w.path, def.line)
        }
    }
}

/// The keys to change for the whole series when its day `from` moves to `to`.
fn series_keys(
    def: &Def,
    set: &Fields,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<(Vec<(&'static str, Value)>, NaiveDate)> {
    let rule = def.repeat.clone().unwrap_or_default();
    let mut set = set.clone();
    let mut first = def.date;
    let mut skip = def.skip.clone();
    if from != to {
        let new_rule = events::shift_rule(&rule, from, to);
        let shift = |d: NaiveDate| events::shift_day(d, &rule, &new_rule, from, to);
        first = shift(def.date);
        skip = def.skip.iter().map(|d| shift(*d)).collect();
        if set.repeat.is_none() && new_rule != rule {
            set.repeat = Some(Some(new_rule.clone()));
        }
        if set.until.is_none()
            && let Some(u) = def.until
        {
            set.until = Some(Some(u + (to - from)));
        }
    }
    // The last day of the event that day, as the first one's.
    if let Some(Some(e)) = set.end_date {
        set.end_date = Some(Some(e + (first - to)));
    }
    let mut keys = keys_for(def, &set, first)?;
    if skip != def.skip {
        keys.push(("skipDates", day_list(&skip)));
    }
    Ok((keys, first))
}

/// An event that does not repeat.
fn change_once(
    v: &Vault,
    mut d: Drafts,
    w: &Which,
    def: &Def,
    set: &Fields,
    title: Option<&str>,
    to: NaiveDate,
) -> Result<Done> {
    let now = occurrence(v, w, def.line);
    let notes = now.as_ref().and_then(|i| i.notes.clone());
    let apart = notes.filter(|_| def.kind != Kind::Section);
    let text = d.read(&w.path)?;
    let mut keys = keys_for(def, set, to)?;
    let timed = |k: &(&str, Value)| matches!(k.0, "startTime" | "endTime");
    if let Some(n) = &apart
        && n.times
        && to == def.date
        && let Some(i) = &now
        && (set.start.is_some() || set.end.is_some())
        && set.all_day != Some(true)
    {
        // Its notes say when it was that day, and they win: so that is where it changes.
        let over = overlay(i, set)?;
        let t = d.read(&n.path)?;
        let t = sections::set(&t, n.line, &over)
            .ok_or_else(|| invalid("the metadata of its notes does not read as YAML"))?;
        d.set(&n.path, t);
        keys.retain(|k| !timed(k));
    }
    let base = d.read(&w.path).unwrap_or(text);
    let next = write_keys(&base, def, title, &keys)?;
    let line = def.line;
    d.set(&w.path, next);
    // Its notes stay where they are, and say which day they are for.
    if let Some(n) = &apart
        && to != def.date
        && n.written
    {
        let t = d.read(&n.path)?;
        if let Some(t) = sections::set(&t, n.line, &[("date", day(to))]) {
            d.set(&n.path, t);
        }
    }
    let mut done = d.done(&w.path, line)?;
    // An event note named by its date is named by the new one.
    if def.kind == Kind::Note && to != def.date {
        let old = def.date.format("%Y-%m-%d").to_string();
        let (folder, name) = match w.path.rsplit_once('/') {
            Some((f, n)) => (format!("{f}/"), n),
            None => (String::new(), w.path.as_str()),
        };
        if let Some(rest) = name.strip_prefix(&old) {
            let new = format!("{folder}{}{rest}", to.format("%Y-%m-%d"));
            if !v.root().join(&new).exists() && v.rename(&w.path, &new).is_ok() {
                done.path = new.clone();
                done.renamed = Some((w.path.clone(), new));
            }
        }
    }
    Ok(done)
}

/// The times an event has that day once `set` is applied, for a section's block.
fn overlay(i: &Item, set: &Fields) -> Result<Vec<(&'static str, Value)>> {
    let mut out = vec![];
    let start = match &set.start {
        Some(s) => opt_time(s)?,
        None => i.start.clone(),
    };
    let end = match &set.end {
        Some(e) => opt_time(e)?,
        None => i.end.clone(),
    };
    if let Some(s) = start {
        out.push(("startTime", json!(s)));
    }
    if let Some(e) = end {
        out.push(("endTime", json!(e)));
    }
    Ok(out)
}

/// One day of a repeating event.
fn change_this(
    v: &Vault,
    mut d: Drafts,
    w: &Which,
    def: &Def,
    set: &Fields,
    title: Option<&str>,
    to: NaiveDate,
) -> Result<Done> {
    if set.repeat.is_some() || set.until.is_some() {
        return Err(invalid("one day alone cannot repeat"));
    }
    let i = occurrence(v, w, def.line).ok_or_else(|| invalid("it is not on that day"))?;
    let written = i.notes.clone().filter(|n| n.written || n.times);
    let all_day = set
        .all_day
        .unwrap_or(i.all_day && set.start.as_ref().is_none_or(|s| s.is_none()));
    let only_times = to == w.day && title.is_none() && !all_day && set.end_date.is_none();
    if let Some(n) = &written
        && only_times
        && set.remind.is_none()
        && set.color.is_none()
        && set.notes.is_none()
    {
        let t = d.read(&n.path)?;
        let t = sections::set(&t, n.line, &overlay(&i, set)?)
            .ok_or_else(|| invalid("the metadata of its notes does not read as YAML"))?;
        d.set(&n.path, t);
        return d.done(&n.path, n.line);
    }
    skip_day(&mut d, w, def)?;
    // The day by itself, as it is now with the changes.
    let mut one = Create {
        what: What::Event,
        title: title.unwrap_or(&i.title).to_string(),
        date: to,
        end_date: match set.end_date {
            Some(e) => e,
            None => Some(i.end_date + (to - i.date))
                .filter(|e| *e > to && (all_day || def.end_date.is_some())),
        },
        start: match &set.start {
            Some(s) => opt_time(s)?,
            None => i.start.clone(),
        },
        end: match &set.end {
            Some(e) => opt_time(e)?,
            None => i.end.clone(),
        },
        all_day,
        repeat: None,
        remind: match &set.remind {
            Some(r) => text(r),
            None => def.remind.clone(),
        },
        note: None,
    };
    if all_day {
        one.start = None;
        one.end = None;
    }
    if let Some(n) = &written {
        // Its notes become the event.
        let mut keys: Vec<(&str, Value)> = vec![];
        if to != w.day {
            keys.push(("date", day(to)));
        }
        if let Some(e) = one.end_date {
            keys.push(("endDate", day(e)));
        }
        if all_day {
            keys.push(("startTime", Value::Null));
            keys.push(("endTime", Value::Null));
            keys.push(("allDay", json!(true)));
        } else {
            keys.push(("startTime", json!(one.start)));
            keys.push(("endTime", json!(one.end)));
        }
        if let Some(r) = &one.remind {
            keys.push(("remind", json!(r)));
        }
        let t = d.read(&n.path)?;
        let mut t = sections::set(&t, n.line, &keys)
            .ok_or_else(|| invalid("the metadata of its notes does not read as YAML"))?;
        if let Some(title) = title {
            t = edit_line(&t, n.line, |l| set_heading_title(l, title));
        }
        d.set(&n.path, t);
        return d.done(&n.path, n.line);
    }
    let (path, line) = add_inline(v, &mut d, &one)?;
    d.done(&path, line)
}

fn skip_day(d: &mut Drafts, w: &Which, def: &Def) -> Result<()> {
    let mut skip = def.skip.clone();
    skip.push(w.day);
    skip.sort();
    skip.dedup();
    let mut t = d.read(&w.path)?;
    if def.days_of_week {
        t = plain_repeat(&t, def);
    }
    let t = write_keys(&t, def, None, &[("skipDates", day_list(&skip))])?;
    d.set(&w.path, t);
    Ok(())
}

/// A repeating event from one day on: its line ends the day before, and another goes on.
fn change_later(
    v: &Vault,
    mut d: Drafts,
    w: &Which,
    def: &Def,
    set: &Fields,
    title: Option<&str>,
    to: NaiveDate,
) -> Result<Done> {
    let before = w.day - Duration::days(1);
    // What goes on: the same event, first on this day.
    let mut rest = def.clone();
    rest.date = w.day;
    rest.end_date = def.end_date.map(|e| e + (w.day - def.date));
    rest.skip.retain(|s| *s > w.day);
    let old = d.read(&w.path)?;
    let old = if def.days_of_week {
        plain_repeat(&old, def)
    } else {
        old
    };
    let ended = write_keys(
        &old,
        def,
        None,
        &[
            ("endRecur", day(before)),
            (
                "skipDates",
                day_list(
                    &def.skip
                        .iter()
                        .copied()
                        .filter(|s| *s < w.day)
                        .collect::<Vec<_>>(),
                ),
            ),
        ],
    )?;
    let (mut keys, first) = series_keys(&rest, set, w.day, to)?;
    if !keys.iter().any(|(k, _)| *k == "date") {
        keys.push(("date", day(first)));
    }
    if !keys.iter().any(|(k, _)| *k == "skipDates") && rest.skip != def.skip {
        keys.push(("skipDates", day_list(&rest.skip)));
    }
    if !keys.iter().any(|(k, _)| *k == "endDate")
        && let Some(e) = rest.end_date
    {
        keys.push(("endDate", day(e)));
    }
    match def.kind {
        Kind::Inline => {
            let mut line = def.raw.clone();
            // A block ID stays with the first of the two.
            static ID: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(r"\s\^[A-Za-z0-9-]+\s*$").unwrap());
            line = ID.replace(&line, "").into_owned();
            let one = Def {
                line: 0,
                ..rest.clone()
            };
            let line = write_keys(&line, &one, title, &keys)?;
            // Under the first line, and under what is written below it.
            let at = item_end(&ended, def.line);
            d.set(&w.path, insert_after(&ended, at, &line));
            d.done(&w.path, at + 1)
        }
        Kind::Note | Kind::Section => {
            // A note of its own, with the frontmatter and none of the text.
            let fm = match def.kind {
                Kind::Note => {
                    let end = crate::parse::find_frontmatter(&old).map_or(0, |f| f.2);
                    old[..end].to_string()
                }
                _ => {
                    let note = parse_markdown(&old);
                    let y = sections::at(&note, def.line)
                        .and_then(|s| s.yaml)
                        .map_or("", |(a, b)| &old[a..b]);
                    format!("---\n{y}---\n")
                }
            };
            let as_note = Def {
                kind: Kind::Note,
                line: 0,
                ..rest.clone()
            };
            let title = title.unwrap_or(&def.title);
            let text = write_keys(&fm, &as_note, Some(title), &keys)?;
            let folder = match def.kind {
                Kind::Note => w.path.rsplit_once('/').map(|(f, _)| f.to_string()),
                _ => Some(settings(v).events_folder),
            };
            let path = free_path(v, folder.as_deref().unwrap_or(""), first, title);
            d.set(&w.path, ended);
            d.set(&path, text);
            d.done(&path, 0)
        }
    }
}

/// The last line of a list item: it, or what is indented under it.
fn item_end(text: &str, line: u32) -> u32 {
    let lines: Vec<&str> = text.split('\n').collect();
    let indent = |l: &str| l.len() - l.trim_start().len();
    let own = indent(lines[line as usize]);
    let mut end = line as usize;
    for (i, l) in lines.iter().enumerate().skip(line as usize + 1) {
        if l.trim().is_empty() || indent(l) <= own {
            break;
        }
        end = i;
    }
    end as u32
}

fn delete(v: &Vault, mut d: Drafts, w: &Which, def: &Def, scope: Scope) -> Result<Done> {
    if def.repeat.is_some() {
        match scope {
            Scope::This => {
                skip_day(&mut d, w, def)?;
                return d.done(&w.path, def.line);
            }
            Scope::Later if w.day > def.date => {
                let mut t = d.read(&w.path)?;
                if def.days_of_week {
                    t = plain_repeat(&t, def);
                }
                let t = write_keys(
                    &t,
                    def,
                    None,
                    &[("endRecur", day(w.day - Duration::days(1)))],
                )?;
                d.set(&w.path, t);
                return d.done(&w.path, def.line);
            }
            _ => {}
        }
    }
    match def.kind {
        Kind::Note => {
            let to = v.trash(&w.path)?;
            Ok(Done {
                path: w.path.clone(),
                written: true,
                trashed: Some(to),
                ..Default::default()
            })
        }
        Kind::Section => {
            // The notes stay; it is an event no more.
            let keys: Vec<(&str, Value)> = [
                "date",
                "startTime",
                "endTime",
                "endDate",
                "allDay",
                "repeat",
                "skipDates",
                "endRecur",
                "remind",
            ]
            .into_iter()
            .map(|k| (k, Value::Null))
            .collect();
            let t = d.read(&w.path)?;
            let t = write_keys(&t, def, None, &keys)?;
            d.set(&w.path, t);
            d.done(&w.path, def.line)
        }
        Kind::Inline => {
            let t = d.read(&w.path)?;
            let t = if item_end(&t, def.line) > def.line {
                // Something is written under it: that stays, under a plain list item.
                edit_line(&t, def.line, |l| {
                    events::KEYS
                        .iter()
                        .fold(l.to_string(), |l, k| set_item_field(&l, k, None))
                })
            } else {
                let mut lines: Vec<&str> = t.split('\n').collect();
                lines.remove(def.line as usize);
                lines.join("\n")
            };
            d.set(&w.path, t);
            d.done(&w.path, def.line.saturating_sub(1))
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Making

/// The fields of a new list item, in the order they are read best.
fn item_line(c: &Create, note_day: Option<NaiveDate>) -> Result<String> {
    let mut l = format!("- {}", one_line(&c.title)?);
    let mut add = |k: &str, v: String| l.push_str(&format!(" [{k}:: {v}]"));
    if let Some(r) = text(&c.repeat) {
        check_rule(&r, c.date)?;
        add("repeat", r);
    }
    if note_day != Some(c.date) {
        add("date", c.date.to_string());
    }
    if let Some(e) = c.end_date.filter(|e| *e > c.date) {
        add("endDate", e.to_string());
    }
    match opt_time(&c.start)? {
        Some(s) if !c.all_day => {
            add("startTime", s);
            if let Some(e) = opt_time(&c.end)? {
                add("endTime", e);
            }
        }
        _ => add("allDay", "true".into()),
    }
    if let Some(r) = text(&c.remind) {
        if events::remind_at(&r, c.date, Some(0)).is_none() {
            return Err(invalid(format!("not a reminder (start-15m): {r:?}")));
        }
        add("remind", r);
    }
    Ok(l)
}

/// Where `line` was put in a note.
fn line_of(text: &str, line: &str, before: &str) -> u32 {
    let old = before.split('\n').filter(|l| l.trim_end() == line).count();
    let all: Vec<usize> = text
        .split('\n')
        .enumerate()
        .filter(|(_, l)| l.trim_end() == line)
        .map(|(i, _)| i)
        .collect();
    // The one that is new: where the two texts first differ, or after it.
    let same = text
        .split('\n')
        .zip(before.split('\n'))
        .take_while(|(a, b)| a == b)
        .count();
    if all.len() > old {
        all.iter()
            .copied()
            .find(|i| *i >= same)
            .or(all.last().copied())
            .unwrap_or(0) as u32
    } else {
        same as u32
    }
}

fn add_inline(v: &Vault, d: &mut Drafts, c: &Create) -> Result<(String, u32)> {
    let path = d.daily(c.date)?;
    let line = item_line(c, daily::date_of(&v.config().daily, &path))?;
    let before = d.read(&path)?;
    let next = insert_under(
        &before,
        &settings(v).planner_heading,
        std::slice::from_ref(&line),
    );
    let at = line_of(&next, &line, &before);
    d.set(&path, next);
    Ok((path, at))
}

pub fn create(v: &Vault, c: &Create) -> Result<Done> {
    let mut d = Drafts::new(v);
    let s = settings(v);
    let cfg = v.config();
    if !c.all_day && text(&c.start).is_none() && c.what != What::Task {
        return Err(invalid("an event needs a start time, or to be all day"));
    }
    match c.what {
        What::Event => {
            let (path, line) = add_inline(v, &mut d, c)?;
            d.done(&path, line)
        }
        What::Task => {
            let path = d.daily(c.date)?;
            let mut l = format!("- [ ] {}", one_line(&c.title)?);
            if let Some(st) = opt_time(&c.start)?
                && !c.all_day
            {
                let st = events::parse_time(&st).unwrap_or(0);
                let end = opt_time(&c.end)?.and_then(|e| events::parse_time(&e));
                l = format!(
                    "- [ ] {} {}",
                    events::time_text(st, end),
                    one_line(&c.title)?
                );
            }
            let gf = cfg.tasks.global_filter.trim();
            if !gf.is_empty() && !l.contains(gf) {
                l = format!("{l} {gf}");
            }
            if let Some(r) = text(&c.repeat) {
                check_rule(&r, c.date)?;
                l = tasks::set_recurrence(&l, Some(&r), &cfg.tasks);
            }
            l = tasks::set_date_field(&l, "scheduled", Some(c.date), &cfg.tasks);
            if cfg.tasks.set_created_date {
                l = tasks::set_date_field(&l, "created", Some(Vault::today()), &cfg.tasks);
            }
            let before = d.read(&path)?;
            let next = insert_under(&before, &s.planner_heading, std::slice::from_ref(&l));
            let at = line_of(&next, &l, &before);
            d.set(&path, next);
            d.done(&path, at)
        }
        What::Section => {
            let path = d.daily(c.date)?;
            let before = d.read(&path)?;
            let (next, at) = add_section(v, &path, &before, c.date, &one_line(&c.title)?);
            let mut keys: Vec<(&str, Value)> = vec![];
            if let Some(e) = c.end_date.filter(|e| *e > c.date) {
                keys.push(("endDate", day(e)));
            }
            match opt_time(&c.start)? {
                Some(st) if !c.all_day => {
                    keys.push(("startTime", json!(st)));
                    if let Some(e) = opt_time(&c.end)? {
                        keys.push(("endTime", json!(e)));
                    }
                }
                _ => keys.push(("allDay", json!(true))),
            }
            if let Some(r) = text(&c.repeat) {
                check_rule(&r, c.date)?;
                keys.push(("repeat", json!(r)));
            }
            if let Some(r) = text(&c.remind) {
                keys.push(("remind", json!(r)));
            }
            let next = sections::set(&next, at, &keys).unwrap_or(next);
            d.set(&path, next);
            d.done(&path, at)
        }
        What::Repeat => {
            if text(&c.repeat).is_none() {
                return Err(invalid("say how it repeats (every week on Tuesday)"));
            }
            let note = Some(s.repeating_note.trim().to_string())
                .filter(|n| !n.is_empty())
                .or_else(|| text(&c.note))
                .ok_or_else(|| invalid("which note lists repeating events?"))?;
            let path = if note.ends_with(".md") {
                note
            } else {
                format!("{note}.md")
            };
            let line = item_line(c, None)?;
            let before = if v.root().join(&path).exists() {
                d.read(&path)?
            } else {
                format!(
                    "# {}\n",
                    crate::index::strip_markdown_ext(path.rsplit('/').next().unwrap_or(""))
                )
            };
            let next = insert_under(&before, "", std::slice::from_ref(&line));
            let at = line_of(&next, &line, &before);
            d.set(&path, next);
            d.done(&path, at)
        }
        What::Note => {
            let title = one_line(&c.title)?;
            let path = free_path(v, &s.events_folder, c.date, &title);
            let text = note_text(v, &path, c, &title, "")?;
            d.set(&path, text);
            d.done(&path, 0)
        }
    }
}

/// `Events/2027-01-12 Project meeting.md`, or with a number when there is one.
fn free_path(v: &Vault, folder: &str, date: NaiveDate, title: &str) -> String {
    let name: String = events::plain_name(title)
        .chars()
        .map(|c| {
            if "\\/:*?\"<>|#^[]".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let folder = folder.trim().trim_matches('/');
    let base = if folder.is_empty() {
        format!("{date} {name}")
    } else {
        format!("{folder}/{date} {name}")
    };
    let mut path = format!("{base}.md");
    let mut n = 2;
    while v.root().join(&path).exists() {
        path = format!("{base} {n}.md");
        n += 1;
    }
    path
}

/// An event note: from the template, if one is set, with the event's keys.
fn note_text(v: &Vault, path: &str, c: &Create, title: &str, extra: &str) -> Result<String> {
    let s = settings(v);
    let template = s.event_template.trim();
    let mut t = if template.is_empty() {
        String::new()
    } else {
        let t = v.find_template(template).unwrap_or(template.to_string());
        v.render_template(&t, title, c.date, path, false)?
    };
    let mut keys = vec![("title", json!(title)), ("date", day(c.date))];
    if let Some(e) = c.end_date.filter(|e| *e > c.date) {
        keys.push(("endDate", day(e)));
    }
    match opt_time(&c.start)? {
        Some(st) if !c.all_day => {
            keys.push(("startTime", json!(st)));
            if let Some(e) = opt_time(&c.end)? {
                keys.push(("endTime", json!(e)));
            }
        }
        _ => keys.push(("allDay", json!(true))),
    }
    if let Some(r) = text(&c.repeat) {
        check_rule(&r, c.date)?;
        keys.push(("repeat", json!(r)));
    }
    if let Some(r) = text(&c.remind) {
        keys.push(("remind", json!(r)));
    }
    for (k, val) in keys {
        t = crate::yamlw::set_property(&t, k, Some(&crate::yamlw::from_json(&val)));
    }
    if !extra.is_empty() {
        t = format!("{}\n\n{extra}\n", t.trim_end());
    }
    Ok(t)
}

/// An inline event made into a note of its own, with a link left in its place.
pub fn to_note(v: &Vault, w: &Which) -> Result<Done> {
    let mut d = Drafts::new(v);
    let t = d.read(&w.path)?;
    let (_, def) = find(v, &t, w)?;
    if def.kind != Kind::Inline {
        return Err(invalid("only a list item can be made into an event note"));
    }
    if def.title.is_empty() {
        return Err(invalid("this is time for a task, not an event of its own"));
    }
    let title = events::plain_name(&def.title);
    let c = Create {
        what: What::Note,
        title: title.clone(),
        date: def.date,
        end_date: def.end_date,
        start: def.start.map(hhmm),
        end: def.end.map(hhmm),
        all_day: def.all_day,
        repeat: def.repeat.clone(),
        remind: def.remind.clone(),
        note: None,
    };
    let path = free_path(v, &settings(v).events_folder, def.date, &title);
    let mut text = note_text(v, &path, &c, &title, "")?;
    let mut keys: Vec<(&str, Value)> = vec![];
    if !def.skip.is_empty() {
        keys.push(("skipDates", day_list(&def.skip)));
    }
    if let Some(u) = def.until {
        keys.push(("endRecur", day(u)));
    }
    if let Some(c) = &def.color {
        keys.push(("color", json!(c)));
    }
    if !def.tags.is_empty() {
        keys.push(("tags", json!(def.tags)));
    }
    for (k, val) in keys {
        text = crate::yamlw::set_property(&text, k, Some(&crate::yamlw::from_json(&val)));
    }
    let name = crate::index::strip_markdown_ext(path.rsplit('/').next().unwrap_or(&path));
    let link = format!("[[{name}|{title}]]");
    let t = edit_line(&t, def.line, |l| {
        let l = events::KEYS
            .iter()
            .fold(l.to_string(), |l, k| set_item_field(&l, k, None));
        set_item_title(&l, &link)
    });
    d.set(&w.path, t);
    d.set(&path, text);
    d.done(&path, 0)
}

/// `text` with a heading for a meeting: after the last section that is one of the day's
/// meetings, else at the end. Returns the heading's line too.
fn add_section(v: &Vault, path: &str, text: &str, date: NaiveDate, title: &str) -> (String, u32) {
    let note = parse_markdown(text);
    let titles: Vec<String> = {
        let cfg = v.config();
        let idx = v.index();
        events::list(&idx, &cfg, date, date)
            .iter()
            .filter(|i| i.notes.as_ref().is_some_and(|n| n.path == path))
            .map(|i| events::plain_title(&i.title))
            .collect()
    };
    let last = note
        .sections
        .iter()
        .rfind(|s| s.get("startTime").is_some() || titles.contains(&events::plain_title(&s.title)));
    let eol = if text.contains("\r\n") { "\r" } else { "" };
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let (level, end) = match last {
        Some(s) => (s.level as usize, s.end as usize),
        None => (2, lines.len()),
    };
    // After the last line written there.
    let mut at = end.min(lines.len());
    while at > 0 && lines[at - 1].trim().is_empty() {
        at -= 1;
    }
    let mut add = vec![];
    if at > 0 {
        add.push(eol.to_string());
    }
    add.push(format!("{}{eol}", events::heading(level, title)));
    let line = at + add.len() - 1;
    if at >= lines.len() {
        add.push(String::new());
    }
    lines.splice(at..at, add);
    (lines.join("\n"), line as u32)
}

/// The section for a meeting's notes in that day's daily note, made if there is none.
pub fn take_notes(v: &Vault, w: &Which) -> Result<Done> {
    let mut d = Drafts::new(v);
    let t = d.read(&w.path)?;
    let (_, def) = find(v, &t, w)?;
    if def.kind == Kind::Note && def.repeat.is_none() {
        // An event note is where its notes go.
        return Ok(Done {
            path: w.path.clone(),
            line: 0,
            ..Default::default()
        });
    }
    let i = occurrence(v, w, def.line).ok_or_else(|| invalid("it is not on that day"))?;
    if let Some(n) = i.notes {
        return Ok(Done {
            path: n.path,
            line: n.line,
            ..Default::default()
        });
    }
    if i.title.is_empty() || i.task.is_some() {
        return Err(invalid(
            "this is time for a task: its notes go with the task",
        ));
    }
    let path = d.daily(i.date)?;
    // A daily note just made may have the heading from its template.
    if let Some(n) = occurrence(v, w, def.line).and_then(|i| i.notes) {
        return Ok(Done {
            path: n.path,
            line: n.line,
            written: true,
            ..Default::default()
        });
    }
    let before = d.read(&path)?;
    let (next, line) = add_section(v, &path, &before, i.date, &i.title);
    d.set(&path, next);
    d.done(&path, line)
}

static MEETINGS_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?mi)^[ \t]*\{\{\s*meetings\s*(?::\s*(\d))?\s*\}\}[ \t]*\r?$").unwrap()
});

/// Headings in the day's daily note for its meetings that have none: where `{{meetings}}` was
/// left by Obsidian, else after the last meeting's section, else at the end.
pub fn add_sections(v: &Vault, date: NaiveDate) -> Result<Done> {
    let mut d = Drafts::new(v);
    let path = d.daily(date)?;
    let missing: Vec<Item> = {
        let cfg = v.config();
        let idx = v.index();
        events::meetings(&idx, &cfg, date)
            .into_iter()
            .filter(|i| i.notes.is_none())
            .collect()
    };
    let mut t = d.read(&path)?;
    let mut line = 0;
    if let Some(c) = MEETINGS_LINE.captures(&t) {
        let level = c.get(1).map_or(2, |m| m.as_str().parse().unwrap_or(2));
        let heads: Vec<String> = missing
            .iter()
            .map(|i| events::heading(level, &i.title))
            .collect();
        let at = c.get(0).unwrap().range();
        line = t[..at.start].matches('\n').count() as u32;
        let eol = if t.contains("\r\n") { "\r\n" } else { "\n" };
        t = format!(
            "{}{}{}",
            &t[..at.start],
            heads.join(&format!("{eol}{eol}")),
            &t[at.end..]
        );
    } else {
        for (k, i) in missing.iter().enumerate() {
            let (next, at) = if k == 0 {
                add_section(v, &path, &t, date, &i.title)
            } else {
                // Under the one just added, so they stay in the order of the day.
                let l = events::heading(level_at(&t, line), &i.title);
                let t2 = insert_after(&insert_after(&t, line, ""), line + 1, &l);
                (t2, line + 2)
            };
            t = next;
            line = at;
        }
    }
    d.set(&path, t);
    d.done(&path, line)
}

fn level_at(text: &str, line: u32) -> usize {
    text.split('\n').nth(line as usize).map_or(2, |l| {
        l.trim_start().chars().take_while(|c| *c == '#').count()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, Arc<Vault>) {
        let dir = tempfile::tempdir().unwrap();
        let mut all = vec![(
            ".ox/config.toml",
            "[daily]\nfolder = \"Daily\"\n\n[plugins.timeline]\nrepeating_note = \"Recurring meetings.md\"\n",
        )];
        all.extend(files);
        for (p, t) in all {
            let abs = dir.path().join(p);
            std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
            std::fs::write(abs, t).unwrap();
        }
        let v = Vault::open(dir.path()).unwrap();
        (dir, v)
    }

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn on(v: &Vault, from: &str, to: &str) -> Vec<Item> {
        events::list(&v.index(), &v.config(), d(from), d(to))
    }

    fn which(i: &Item) -> Which {
        Which {
            path: i.path.clone(),
            line: i.line,
            raw: i.raw.clone(),
            kind: i.kind,
            day: i.day,
        }
    }

    fn set(j: Value) -> Fields {
        serde_json::from_value(j).unwrap()
    }

    fn change(v: &Vault, i: &Item, scope: Scope, j: Value) -> Done {
        update(
            v,
            &Update {
                which: which(i),
                scope,
                set: set(j),
                delete: false,
            },
        )
        .unwrap()
    }

    fn read(v: &Vault, p: &str) -> String {
        v.read(p).unwrap().content
    }

    fn undo(v: &Vault, done: &Done) {
        if let Some((from, to)) = &done.renamed {
            v.rename(to, from).unwrap();
        }
        crate::taskdeps::update_many(v, &done.undo).unwrap();
        if let Some(c) = &done.created {
            v.trash(c).unwrap();
        }
    }

    const MEETINGS: &str = "# Recurring meetings\n\n- Weekly sync [repeat:: every week on Tuesday] [date:: 2027-01-05] [startTime:: 14:00] [endTime:: 15:00] ^sync\n  - bring the list\n- Other\n";

    #[test]
    fn an_item_is_moved_where_it_is_and_put_back() {
        let day = "# Tuesday\n\n## Day planner\n\n- Dentist [startTime:: 14:00] [endTime:: 15:00] ^d\n- lunch\n";
        let (_t, v) = vault(&[("Daily/2027-01-12.md", day)]);
        let i = &on(&v, "2027-01-12", "2027-01-12")[0];
        let r = change(
            &v,
            i,
            Scope::All,
            json!({ "start": "15:30", "end": "16:30" }),
        );
        assert_eq!(
            read(&v, &r.path),
            day.replace("14:00", "15:30").replace("15:00", "16:30")
        );
        undo(&v, &r);
        assert_eq!(read(&v, &i.path), day);
        // To another day: it stays in its note and gets a date, before the block ID.
        let r = change(&v, i, Scope::All, json!({ "date": "2027-01-14" }));
        assert_eq!(
            read(&v, &r.path),
            day.replace(" ^d", " [date:: 2027-01-14] ^d")
        );
        assert!(on(&v, "2027-01-12", "2027-01-12").is_empty());
        let i = &on(&v, "2027-01-14", "2027-01-14")[0];
        // All day, and a new title.
        change(
            &v,
            i,
            Scope::All,
            json!({ "all_day": true, "title": "Dentist, again" }),
        );
        assert!(
            read(&v, &r.path)
                .contains("- Dentist, again [date:: 2027-01-14] [allDay:: true] ^d\n- lunch\n"),
            "{}",
            read(&v, &r.path)
        );
        // The line is not there any more: a conflict, and nothing is written.
        let e = update(
            &v,
            &Update {
                which: which(i),
                scope: Scope::All,
                set: set(json!({ "start": "10:00" })),
                delete: false,
            },
        );
        assert!(matches!(e, Err(Error::Conflict { .. })));
    }

    #[test]
    fn one_day_of_a_repeating_event() {
        let (_t, v) = vault(&[
            ("Recurring meetings.md", MEETINGS),
            (
                "Daily/2027-01-12.md",
                "# T\n\n## Weekly sync\n\n- Sam is back\n",
            ),
            ("Daily/2027-01-19.md", "# T\n"),
        ]);
        let all = on(&v, "2027-01-05", "2027-01-26");
        assert_eq!(all.len(), 4);
        assert!(all[1].notes.as_ref().unwrap().written);
        // With notes, and only the times: they go in the section's block.
        let r = change(&v, &all[1], Scope::This, json!({ "end": "15:40" }));
        assert_eq!(
            read(&v, "Daily/2027-01-12.md"),
            "# T\n\n## Weekly sync\n\n```meta\nstartTime: \"14:00\"\nendTime: \"15:40\"\n```\n\n- Sam is back\n"
        );
        assert_eq!(read(&v, "Recurring meetings.md"), MEETINGS);
        assert_eq!(
            on(&v, "2027-01-12", "2027-01-12")[0].end.as_deref(),
            Some("15:40")
        );
        undo(&v, &r);
        assert_eq!(
            read(&v, "Daily/2027-01-12.md"),
            "# T\n\n## Weekly sync\n\n- Sam is back\n"
        );
        // Without: the day is skipped, and a list item in the new day's note stands for it.
        let r = change(
            &v,
            &all[2],
            Scope::This,
            json!({ "date": "2027-01-20", "start": "09:00", "end": "10:00" }),
        );
        assert_eq!(
            read(&v, "Daily/2027-01-20.md"),
            "## Day planner\n- Weekly sync [startTime:: 09:00] [endTime:: 10:00]\n"
        );
        assert!(read(&v, "Recurring meetings.md").contains("[skipDates:: 2027-01-19] ^sync"));
        let days: Vec<String> = on(&v, "2027-01-05", "2027-01-26")
            .iter()
            .map(|i| i.date.to_string())
            .collect();
        assert_eq!(
            days,
            ["2027-01-05", "2027-01-12", "2027-01-20", "2027-01-26"]
        );
        undo(&v, &r);
        assert_eq!(read(&v, "Recurring meetings.md"), MEETINGS);
        // A day with notes moved: its section becomes the event, with the date.
        change(&v, &all[1], Scope::This, json!({ "date": "2027-01-13" }));
        assert!(
            read(&v, "Daily/2027-01-12.md").contains(
                "```meta\ndate: 2027-01-13\nstartTime: \"14:00\"\nendTime: \"15:00\"\n```"
            )
        );
        let i = on(&v, "2027-01-11", "2027-01-15");
        assert_eq!(
            (i.len(), i[0].kind, i[0].date),
            (1, Kind::Section, d("2027-01-13"))
        );
    }

    #[test]
    fn later_days_and_all_of_them() {
        let (_t, v) = vault(&[("Recurring meetings.md", MEETINGS)]);
        let i = &on(&v, "2027-01-19", "2027-01-19")[0];
        let r = change(
            &v,
            i,
            Scope::Later,
            json!({ "date": "2027-01-20", "title": "Team sync" }),
        );
        assert_eq!(
            read(&v, "Recurring meetings.md"),
            "# Recurring meetings\n\n- Weekly sync [repeat:: every week on Tuesday] [date:: 2027-01-05] [startTime:: 14:00] [endTime:: 15:00] [endRecur:: 2027-01-18] ^sync\n  - bring the list\n- Team sync [repeat:: every week on Wednesday] [date:: 2027-01-20] [startTime:: 14:00] [endTime:: 15:00]\n- Other\n"
        );
        assert_eq!(r.line, 4);
        let got: Vec<_> = on(&v, "2027-01-01", "2027-01-31")
            .iter()
            .map(|i| (i.date.to_string(), i.title.clone()))
            .collect();
        assert_eq!(got.len(), 4);
        assert_eq!(got[2], ("2027-01-20".into(), "Team sync".into()));
        undo(&v, &r);
        assert_eq!(read(&v, "Recurring meetings.md"), MEETINGS);
        change(
            &v,
            i,
            Scope::All,
            json!({ "date": "2027-01-21", "start": "10:00", "end": "11:00" }),
        );
        assert!(read(&v, "Recurring meetings.md").contains(
            "- Weekly sync [repeat:: every week on Thursday] [date:: 2027-01-07] [startTime:: 10:00] [endTime:: 11:00] ^sync"
        ));
    }

    #[test]
    fn an_event_note_is_renamed_with_its_date() {
        let note = "---\ntitle: Project meeting\ndate: 2027-01-12\nstartTime: 14:00\nendTime: \"15:00\"\nroom: 4 # upstairs\n---\n\nAgenda\n";
        let (_t, v) = vault(&[
            ("Events/2027-01-12 Project meeting.md", note),
            ("A.md", "See [[2027-01-12 Project meeting]].\n"),
        ]);
        let i = &on(&v, "2027-01-12", "2027-01-12")[0];
        assert_eq!(i.start.as_deref(), Some("14:00"));
        let r = change(&v, i, Scope::All, json!({ "date": "2027-01-13" }));
        assert_eq!(r.path, "Events/2027-01-13 Project meeting.md");
        assert_eq!(
            read(&v, &r.path),
            note.replace("date: 2027-01-12", "date: 2027-01-13")
        );
        assert_eq!(read(&v, "A.md"), "See [[2027-01-13 Project meeting]].\n");
        undo(&v, &r);
        assert_eq!(read(&v, &i.path), note);
        assert_eq!(read(&v, "A.md"), "See [[2027-01-12 Project meeting]].\n");
    }

    #[test]
    fn days_of_week_notes_are_put_in_ox_words_when_a_day_is_skipped() {
        let (_t, v) = vault(&[(
            "Standup.md",
            "---\ntype: recurring\ndaysOfWeek: [M, R]\nstartTime: 09:00\nstartRecur: 2027-01-05\nendRecur: 2027-02-01\n---\n",
        )]);
        let all = on(&v, "2027-01-01", "2027-01-15");
        let days: Vec<String> = all.iter().map(|i| i.date.to_string()).collect();
        assert_eq!(days, ["2027-01-07", "2027-01-11", "2027-01-14"]);
        update(
            &v,
            &Update {
                which: which(&all[1]),
                scope: Scope::This,
                set: Fields::default(),
                delete: true,
            },
        )
        .unwrap();
        assert_eq!(
            read(&v, "Standup.md"),
            "---\nstartTime: 09:00\nendRecur: 2027-02-01\nrepeat: every monday and thursday\ndate: 2027-01-07\nskipDates:\n  - 2027-01-11\n---\n"
        );
        assert_eq!(on(&v, "2027-01-01", "2027-01-15").len(), 2);
    }

    fn make(j: Value) -> Create {
        serde_json::from_value(j).unwrap()
    }

    #[test]
    fn making_each_kind() {
        let (_t, v) = vault(&[(
            "Daily/2027-01-12.md",
            "# T\n\n## Day planner\n- [ ] 09:00 Mail\n\n## Notes\n",
        )]);
        let c = json!({ "what": "event", "title": "Dentist", "date": "2027-01-12", "start": "14:00", "end": "15:00" });
        let r = create(&v, &make(c.clone())).unwrap();
        assert_eq!(
            read(&v, &r.path),
            "# T\n\n## Day planner\n- [ ] 09:00 Mail\n- Dentist [startTime:: 14:00] [endTime:: 15:00]\n\n## Notes\n"
        );
        assert_eq!(r.line, 4);
        undo(&v, &r);
        assert_eq!(
            read(&v, &r.path),
            "# T\n\n## Day planner\n- [ ] 09:00 Mail\n\n## Notes\n"
        );
        let mut t = c.clone();
        t["what"] = json!("task");
        let r = create(&v, &make(t)).unwrap();
        assert!(
            read(&v, &r.path).contains("- [ ] 14:00 - 15:00 Dentist ⏳ 2027-01-12\n"),
            "{}",
            read(&v, &r.path)
        );
        let mut s = c.clone();
        s["what"] = json!("section");
        let r = create(&v, &make(s)).unwrap();
        assert!(
            read(&v, &r.path).ends_with(
                "## Notes\n\n## Dentist\n\n```meta\nstartTime: \"14:00\"\nendTime: \"15:00\"\n```\n"
            ),
            "{}",
            read(&v, &r.path)
        );
        let mut n = c.clone();
        n["what"] = json!("note");
        let r = create(&v, &make(n)).unwrap();
        assert_eq!(r.path, "Events/2027-01-12 Dentist.md");
        assert_eq!(
            read(&v, &r.path),
            "---\ntitle: Dentist\ndate: 2027-01-12\nstartTime: \"14:00\"\nendTime: \"15:00\"\n---\n"
        );
        assert_eq!(r.created.as_deref(), Some(r.path.as_str()));
        let mut n = c.clone();
        n["what"] = json!("repeat");
        assert!(create(&v, &make(n.clone())).is_err());
        n["repeat"] = json!("every week");
        let r = create(&v, &make(n)).unwrap();
        assert_eq!(
            read(&v, &r.path),
            "# Recurring meetings\n\n- Dentist [repeat:: every week] [date:: 2027-01-12] [startTime:: 14:00] [endTime:: 15:00]\n"
        );
    }

    #[test]
    fn an_item_becomes_a_note() {
        let (_t, v) = vault(&[(
            "Daily/2027-01-12.md",
            "- Launch review #work [startTime:: 14:00] [endTime:: 15:00]\n  - agenda\n",
        )]);
        let i = &on(&v, "2027-01-12", "2027-01-12")[0];
        let r = to_note(&v, &which(i)).unwrap();
        assert_eq!(
            read(&v, "Daily/2027-01-12.md"),
            "- [[2027-01-12 Launch review|Launch review]]\n  - agenda\n"
        );
        assert_eq!(
            read(&v, &r.path),
            "---\ntitle: Launch review\ndate: 2027-01-12\nstartTime: \"14:00\"\nendTime: \"15:00\"\ntags:\n  - work\n---\n"
        );
        assert_eq!(on(&v, "2027-01-12", "2027-01-12").len(), 1);
        undo(&v, &r);
        assert_eq!(on(&v, "2027-01-12", "2027-01-12")[0].kind, Kind::Inline);
    }

    #[test]
    fn notes_go_in_the_days_daily_note() {
        let (_t, v) = vault(&[
            ("Recurring meetings.md", MEETINGS),
            (
                "Daily/2027-01-12.md",
                "# T\n\n- Dentist [startTime:: 16:00]\n- Lunch [startTime:: 12:00] [notes:: false]\n\n## Work Log\n\nlog\n",
            ),
        ]);
        let all = on(&v, "2027-01-12", "2027-01-12");
        let sync = all.iter().find(|i| i.title == "Weekly sync").unwrap();
        let r = take_notes(&v, &which(sync)).unwrap();
        assert!(read(&v, &r.path).ends_with("## Work Log\n\nlog\n\n## Weekly sync\n"));
        assert_eq!(r.line, 9);
        // Not marked as having notes until something is written; and not made twice.
        let i = on(&v, "2027-01-12", "2027-01-12");
        let n = i
            .iter()
            .find(|i| i.title == "Weekly sync")
            .unwrap()
            .notes
            .clone()
            .unwrap();
        assert!(!n.written);
        assert!(!take_notes(&v, &which(sync)).unwrap().written);
        // The other meetings' headings, after the last meeting's; lunch wants none.
        add_sections(&v, d("2027-01-12")).unwrap();
        assert!(
            read(&v, &r.path).ends_with("## Weekly sync\n\n## Dentist\n"),
            "{}",
            read(&v, &r.path)
        );
        assert!(!add_sections(&v, d("2027-01-12")).unwrap().written);
        // Where Obsidian left the placeholder.
        std::fs::write(
            v.root().join("Daily/2027-01-19.md"),
            "# T\n\n{{meetings:3}}\n\n## Log\n",
        )
        .unwrap();
        v.rescan();
        add_sections(&v, d("2027-01-19")).unwrap();
        assert_eq!(
            read(&v, "Daily/2027-01-19.md"),
            "# T\n\n### Weekly sync\n\n## Log\n"
        );
    }

    #[test]
    fn deleting() {
        let (_t, v) = vault(&[
            ("Recurring meetings.md", MEETINGS),
            ("Daily/2027-01-12.md", "a\n- X [startTime:: 10:00]\nb\n"),
        ]);
        let del = |i: &Item, scope| {
            update(
                &v,
                &Update {
                    which: which(i),
                    scope,
                    set: Fields::default(),
                    delete: true,
                },
            )
            .unwrap()
        };
        let all = on(&v, "2027-01-12", "2027-01-19");
        let r = del(&all[0], Scope::All);
        assert_eq!(read(&v, "Daily/2027-01-12.md"), "a\nb\n");
        undo(&v, &r);
        assert_eq!(
            read(&v, "Daily/2027-01-12.md"),
            "a\n- X [startTime:: 10:00]\nb\n"
        );
        del(&all[2], Scope::Later);
        assert_eq!(on(&v, "2027-01-13", "2027-03-01").len(), 0);
        del(&on(&v, "2027-01-05", "2027-01-05")[0], Scope::All);
        assert!(
            read(&v, "Recurring meetings.md")
                .contains("\n- Weekly sync ^sync\n  - bring the list\n")
        );
    }

    #[test]
    fn fields_of_a_list_item() {
        assert_eq!(
            set_item_field("- [startTime:: 9:00] x", "startTime", None),
            "- x"
        );
        assert_eq!(
            set_item_field("- a [date:: 2027-01-01] [startTime:: 9:00] b", "date", None),
            "- a [startTime:: 9:00] b"
        );
        assert_eq!(
            set_item_field("- a (startTime:: 9:00)", "starttime", Some("10:00")),
            "- a (startTime:: 10:00)"
        );
        assert_eq!(
            set_item_title("- a [x:: 1] b [startTime:: 9:00]", "c"),
            "- c [startTime:: 9:00]"
        );
        assert_eq!(
            set_heading_title("## A {#id b=c}", "New"),
            "## New {#id b=c}"
        );
    }

    #[test]
    fn a_new_daily_note_has_its_meetings() {
        let (_t, v) = vault(&[
            ("Recurring meetings.md", MEETINGS),
            (
                "Templates/Day.md",
                "# {{date:YYYY-MM-DD}}\n\n{{meetings}}\n\n## Work Log\n",
            ),
            (
                ".ox/config.toml",
                "[daily]\nfolder = \"Daily\"\ntemplate = \"Templates/Day.md\"\n",
            ),
        ]);
        v.daily_open(d("2027-01-12")).unwrap();
        assert_eq!(
            read(&v, "Daily/2027-01-12.md"),
            "# 2027-01-12\n\n## Weekly sync\n\n## Work Log\n"
        );
        v.daily_open(d("2027-01-13")).unwrap();
        assert_eq!(
            read(&v, "Daily/2027-01-13.md"),
            "# 2027-01-13\n\n## Work Log\n"
        );
        // Taking notes the day before there is a daily note finds the template's heading.
        let i = &on(&v, "2027-01-19", "2027-01-19")[0];
        let r = take_notes(&v, &which(i)).unwrap();
        assert_eq!((r.path.as_str(), r.line), ("Daily/2027-01-19.md", 2));
    }
}
