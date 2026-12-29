//! `.ics` files: importing their events into the vault, and exporting the vault's events.

use super::ics::{Feed, Import, Occurrence, device_zone};
use super::{rules, words};
use crate::eventedit::{self, Incoming};
use crate::events::{self, Item, Kind, hhmm, rule_days};
use crate::vault::{Error, Result, Vault};
use chrono::{
    DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, Offset,
    TimeZone, Utc,
};
use chrono_tz::Tz;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};

const PRODID: &str = "PRODID:-//Ox//Ox notes//EN";
/// How far ahead days are written out one by one, where no rule says them.
const AHEAD: i64 = 366 * 2;

// ---------------------------------------------------------------------------------------------
// Import

#[derive(Deserialize)]
pub struct ImportP {
    text: String,
    /// The note for them, a line each. None: a note for each, in the events folder.
    #[serde(default)]
    note: Option<String>,
    /// Only say what there is.
    #[serde(default)]
    dry_run: bool,
}

/// An event of a file as Ox writes it; several when only its days can say how it repeats.
fn incoming(feed: &Feed, i: &Import) -> Vec<Incoming> {
    let e = &feed.events[i.event];
    let o = &i.at;
    let one = |shift: Duration| {
        let last = o.last_day() + shift;
        let date = o.start.date() + shift;
        let at = |t| hhmm(Occurrence::minutes(t));
        // Over midnight goes without saying; a day alone or more is said.
        let long = o.all_day || o.end - o.start >= Duration::days(1);
        Incoming {
            title: e.title.clone(),
            date,
            end_date: (long && last > date).then_some(last),
            start: (!o.all_day).then(|| at(o.start)),
            end: (!o.all_day && o.end > o.start).then(|| at(o.end)),
            location: e.location.clone(),
            ..Default::default()
        }
    };
    let first = one(Duration::zero());
    let Some(rule) = &i.rule else {
        return vec![first];
    };
    // By its own zone's clock the days can be others: the rule is in those.
    let there = if i.shifted {
        let at = [-1, 1].map(|n| first.date + Duration::days(n));
        // The day the rule counts from is the one that shares its weekday with the file's.
        *at.iter()
            .find(|d| {
                rules::days_of(rule, **d, **d, **d + Duration::days(AHEAD))
                    .is_some_and(|l| l.first() == Some(d))
            })
            .unwrap_or(&first.date)
    } else {
        first.date
    };
    let shift = first.date - there;
    let skipped = |d: &NaiveDate| i.skip.contains(d);
    if let Some(w) = words(rule, there) {
        let repeat = events::shift_rule(&w.repeat, there, first.date);
        let far = there + Duration::days(AHEAD);
        let day = w.first + shift;
        let until = w.until.map(|u| u + shift);
        let to = until.map_or(far, |u| u.min(far));
        let theirs = rules::days_of(rule, there, there, to - shift).unwrap_or_default();
        let ours = rule_days(&repeat, day, day, to);
        let same =
            ours.len() == theirs.len() && ours.iter().zip(&theirs).all(|(a, b)| *a == *b + shift);
        if same && w.first == there {
            return vec![Incoming {
                repeat: Some(repeat),
                until,
                skip: i.skip.clone(),
                ..first
            }];
        }
    } else if !i.shifted
        && let Some(l) = rules::days_of(rule, there, there, there + Duration::days(366 * 8))
        && l.first() == Some(&there)
    {
        return vec![Incoming {
            rrule: Some(rule.clone()),
            skip: i.skip.clone(),
            ..first
        }];
    }
    let to = Vault::today().max(there) + Duration::days(AHEAD);
    let mut days: BTreeSet<NaiveDate> = rules::days_of(rule, there, there, to)
        .into_iter()
        .flatten()
        .map(|d| d + shift)
        .collect();
    days.insert(first.date);
    days.iter()
        .filter(|d| !skipped(d))
        .map(|d| one(*d - first.date))
        .collect()
}

type Known = HashSet<(String, NaiveDate, Option<String>)>;

/// What makes two events the same one: the title, the first day and the time.
fn known(v: &Vault) -> Known {
    let cfg = v.config();
    let idx = v.index();
    idx.files
        .iter()
        .filter_map(|(p, e)| Some((p, e.note.as_deref()?)))
        .flat_map(|(p, n)| events::defs(&cfg, p, n))
        .map(|d| (events::plain_title(&d.title), d.date, d.start.map(hhmm)))
        .collect()
}

pub fn import(v: &Vault, p: ImportP) -> Result<Value> {
    let here = *v.calendars.here.lock();
    let feed = Feed::parse(&p.text, here).map_err(Error::Invalid)?;
    let have = known(v);
    let mut seen = Known::new();
    let mut new = vec![];
    let mut there = 0;
    for i in feed.defs().iter().flat_map(|d| incoming(&feed, d)) {
        // As it would read back: brackets in a title are written as others.
        let title = i
            .title
            .replace('[', "(")
            .replace(']', ")")
            .replace("::", ":");
        let key = (events::plain_title(&title), i.date, i.start.clone());
        if have.contains(&key) {
            there += 1;
        } else if seen.insert(key) {
            new.push(i);
        }
    }
    let counts = json!({
        "name": feed.name,
        "events": new.len(),
        "there": there,
        "unknown_zones": feed.unknown_zones,
        "sample": new.iter().take(6).map(|i| json!({
            "title": i.title, "date": i.date, "start": i.start, "repeat": i.repeat.as_ref().or(i.rrule.as_ref()),
        })).collect::<Vec<_>>(),
        // These are notes in either case.
        "need_notes": new.iter().filter(|i| i.rrule.is_some()).count(),
    });
    if p.dry_run {
        return Ok(counts);
    }
    let note = p.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let done = eventedit::import(v, &new, note)?;
    let mut j = serde_json::to_value(done).map_err(|e| Error::Invalid(e.to_string()))?;
    j["counts"] = counts;
    Ok(j)
}

// ---------------------------------------------------------------------------------------------
// Export

#[derive(Deserialize)]
pub struct ExportP {
    /// This note's events alone.
    #[serde(default)]
    path: Option<String>,
    /// As the Export plugin has it; empty: Downloads.
    #[serde(default)]
    folder: String,
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

/// Lines of no more than 75 bytes, as the format wants them.
struct Out(String);

impl Out {
    fn line(&mut self, l: &str) {
        let mut room = 75;
        for c in l.chars() {
            if c.len_utf8() > room {
                self.0.push_str("\r\n ");
                room = 74;
            }
            room -= c.len_utf8();
            self.0.push(c);
        }
        self.0.push_str("\r\n");
    }
}

/// The nth such weekday of its month (-1: the last), as rules name it.
fn nth_weekday(d: NaiveDate) -> String {
    let code =
        ["MO", "TU", "WE", "TH", "FR", "SA", "SU"][d.weekday().num_days_from_monday() as usize];
    if (d + Duration::days(7)).month() != d.month() {
        format!("-1{code}")
    } else {
        format!("{}{code}", (d.day() - 1) / 7 + 1)
    }
}

fn offset_text(s: i32) -> String {
    let a = s.abs();
    let sign = if s < 0 { '-' } else { '+' };
    format!("{sign}{:02}{:02}", a / 3600, a / 60 % 60)
}

/// A zone as its clocks change this year, which is what others need for days to come.
fn write_zone(out: &mut Out, tz: Tz) {
    let year = Vault::today().year();
    let at = |t: NaiveDateTime| tz.offset_from_utc_datetime(&t).fix().local_minus_utc();
    let new_year = |y| {
        NaiveDate::from_ymd_opt(y, 1, 1)
            .unwrap()
            .and_time(NaiveTime::MIN)
    };
    let mut changes = vec![];
    let mut t = new_year(year);
    while t < new_year(year + 1) {
        let next = t + Duration::hours(1);
        if at(t) != at(next) {
            changes.push((next + Duration::seconds(at(t) as i64), at(t), at(next)));
        }
        t = next;
    }
    out.line("BEGIN:VTIMEZONE");
    out.line(&format!("TZID:{}", tz.name()));
    // Clocks that change in no regular way (or never) are given as they are now.
    if changes.len() != 2 {
        let now = at(Utc::now().naive_utc());
        changes = vec![(new_year(1970), now, now)];
    }
    for (t, from, to) in &changes {
        let kind = if to > from { "DAYLIGHT" } else { "STANDARD" };
        out.line(&format!("BEGIN:{kind}"));
        out.line(&format!("DTSTART:{}", t.format("%Y%m%dT%H%M%S")));
        out.line(&format!("TZOFFSETFROM:{}", offset_text(*from)));
        out.line(&format!("TZOFFSETTO:{}", offset_text(*to)));
        if from != to {
            out.line(&format!(
                "RRULE:FREQ=YEARLY;BYMONTH={};BYDAY={}",
                t.month(),
                nth_weekday(t.date())
            ));
        }
        out.line(&format!("END:{kind}"));
    }
    out.line("END:VTIMEZONE");
}

/// A local time in UTC: other programs would read one without a zone by their own.
fn in_utc(here: Option<Tz>, at: NaiveDateTime) -> String {
    fn first<T: TimeZone>(r: LocalResult<DateTime<T>>) -> Option<NaiveDateTime> {
        r.earliest().map(|d| d.naive_utc())
    }
    let utc = |t: NaiveDateTime| match here {
        Some(tz) => first(tz.from_local_datetime(&t)),
        None => first(Local.from_local_datetime(&t)),
    };
    let u = utc(at)
        .or_else(|| utc(at + Duration::hours(1)))
        .unwrap_or(at);
    u.format("%Y%m%dT%H%M%SZ").to_string()
}

struct Writer {
    out: Out,
    /// The device's zone, if it has a name; times that repeat are in it.
    zone: Option<Tz>,
    here: Option<Tz>,
    minutes: u32,
    now: String,
}

impl Writer {
    fn time(&self, date: NaiveDate, minutes: u32) -> NaiveDateTime {
        date.and_time(NaiveTime::MIN) + Duration::minutes(minutes as i64)
    }

    fn at(&mut self, key: &str, t: NaiveDateTime, repeats: bool) {
        let plain = t.format("%Y%m%dT%H%M%S");
        let l = match self.zone {
            // The clock's time stays the same when the clocks change.
            Some(tz) if repeats => format!("{key};TZID={}:{plain}", tz.name()),
            None if repeats => format!("{key}:{plain}"),
            _ => format!("{key}:{}", in_utc(self.here, t)),
        };
        self.out.line(&l);
    }

    /// One event. `days`: how it repeats, and the days left out; `of`: the day of a repeating
    /// one that this stands for, with its time then.
    fn event(
        &mut self,
        uid: &str,
        i: &Item,
        days: Option<(&str, &[NaiveDate])>,
        of: Option<NaiveDateTime>,
    ) {
        let repeats = days.is_some() || of.is_some();
        self.out.line("BEGIN:VEVENT");
        self.out.line(&format!("UID:{uid}"));
        let now = self.now.clone();
        self.out.line(&format!("DTSTAMP:{now}"));
        let title = events::plain_name(&i.title);
        self.out.line(&format!("SUMMARY:{}", escape(&title)));
        let start = i.start.as_deref().and_then(events::parse_time);
        let first = match start.filter(|_| !i.all_day) {
            None => {
                let day = |d: NaiveDate| d.format("%Y%m%d").to_string();
                self.out
                    .line(&format!("DTSTART;VALUE=DATE:{}", day(i.date)));
                let end = i.end_date + Duration::days(1);
                self.out.line(&format!("DTEND;VALUE=DATE:{}", day(end)));
                None
            }
            Some(s) => {
                let a = self.time(i.date, s);
                let z = match i.end.as_deref().and_then(events::parse_time) {
                    Some(e) => self.time(i.end_date, e),
                    None => a + Duration::minutes(self.minutes as i64),
                };
                self.at("DTSTART", a, repeats);
                self.at("DTEND", z, repeats);
                Some(s)
            }
        };
        if let Some(of) = of {
            self.at("RECURRENCE-ID", of, true);
        }
        if let Some((rule, skip)) = days {
            self.out.line(rule);
            for d in skip {
                match first {
                    Some(s) => {
                        let t = self.time(*d, s);
                        self.at("EXDATE", t, true);
                    }
                    None => self
                        .out
                        .line(&format!("EXDATE;VALUE=DATE:{}", d.format("%Y%m%d"))),
                }
            }
        }
        if let Some(l) = &i.location {
            self.out.line(&format!("LOCATION:{}", escape(l)));
        }
        if !i.tags.is_empty() {
            let tags: Vec<String> = i.tags.iter().map(|t| escape(t)).collect();
            self.out.line(&format!("CATEGORIES:{}", tags.join(",")));
        }
        self.out.line("END:VEVENT");
    }
}

/// The vault's own events, or one note's, as an `.ics` file's text; and how many.
pub(super) fn write(v: &Vault, only: Option<&str>) -> (String, usize) {
    let cfg = v.config();
    let here = *v.calendars.here.lock();
    let today = Vault::today();
    let far = today + Duration::days(366 * 5);
    let began = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let idx = v.index();
    let mut w = Writer {
        out: Out(String::new()),
        zone: here.or_else(device_zone),
        here,
        minutes: crate::timeline::Settings::from_config(&cfg).0.event_minutes,
        now: Utc::now().format("%Y%m%dT%H%M%SZ").to_string(),
    };
    // Each repeating event with its days, so that it is written once.
    let mut series: BTreeMap<(String, u32), Vec<Item>> = BTreeMap::new();
    let mut once = vec![];
    for i in events::list(&idx, &cfg, began, far) {
        if i.kind == Kind::Calendar || only.is_some_and(|p| p != i.path) {
            continue;
        }
        if i.repeat.is_some() {
            series.entry((i.path.clone(), i.line)).or_default().push(i);
        } else {
            once.push(i);
        }
    }
    let uid = |i: &Item, first: NaiveDate| {
        // The same each time, so that importing a newer export replaces what was imported.
        let of = format!("{}\n{}\n{first}\n{:?}", i.path, i.title, i.start);
        format!("{:032x}@ox", xxhash_rust::xxh3::xxh3_128(of.as_bytes()))
    };
    w.out.line("BEGIN:VCALENDAR");
    w.out.line("VERSION:2.0");
    w.out.line(PRODID);
    if let Some(tz) = w.zone.filter(|_| !series.is_empty()) {
        write_zone(&mut w.out, tz);
    }
    let count = series.len() + once.len();
    let mut used: HashSet<String> = HashSet::new();
    let mut fresh = |base: String| {
        let mut u = base.clone();
        let mut n = 2;
        while !used.insert(u.clone()) {
            u = format!("{n}-{base}");
            n += 1;
        }
        u
    };
    for i in &once {
        let u = fresh(uid(i, i.first));
        w.event(&u, i, None, None);
    }
    for ((path, line), days) in &series {
        let note = idx.files.get(path).and_then(|e| e.note.as_deref());
        let Some(def) = note.and_then(|n| {
            events::defs(&cfg, path, n)
                .into_iter()
                .find(|d| d.line == *line && d.repeat.is_some())
        }) else {
            continue;
        };
        // As it is by its line, whatever its notes say of a day.
        let mut i = days[0].clone();
        let span = def.end_date.map_or(Duration::zero(), |e| e - def.date);
        i.start = def.start.map(hhmm);
        i.end = def.end.map(hhmm);
        i.all_day = def.all_day;
        i.date = def.date;
        i.end_date = def.date + span;
        if def.end.is_some() && def.end <= def.start && span == Duration::zero() {
            i.end_date += Duration::days(1);
        }
        let repeat = def.repeat.as_deref().unwrap_or("");
        let start = def.start.unwrap_or(0);
        let rule = match &def.rrule {
            Some(r) => rules::with_until(r, |x| x),
            None => rules::rule_of(repeat, def.date),
        };
        let text = match rule {
            Some(r) => {
                // A rule ends by the clock in UTC, or on a day if it has no time.
                let own = r.contains("UNTIL=") || r.contains("COUNT=");
                match def.until.filter(|_| !own) {
                    Some(u) if def.all_day => format!("RRULE:{r};UNTIL={}", u.format("%Y%m%d")),
                    Some(u) => format!("RRULE:{r};UNTIL={}", in_utc(here, w.time(u, start))),
                    None => format!("RRULE:{r}"),
                }
            }
            None => {
                let to = def
                    .until
                    .map_or(today + Duration::days(AHEAD), |u| u.min(far));
                let l: Vec<String> = rule_days(repeat, def.date, def.date, to)
                    .iter()
                    .map(|d| {
                        if def.all_day {
                            d.format("%Y%m%d").to_string()
                        } else {
                            w.time(*d, start).format("%Y%m%dT%H%M%S").to_string()
                        }
                    })
                    .collect();
                let zone = w
                    .zone
                    .map_or(String::new(), |z| format!(";TZID={}", z.name()));
                if def.all_day {
                    format!("RDATE;VALUE=DATE:{}", l.join(","))
                } else {
                    format!("RDATE{zone}:{}", l.join(","))
                }
            }
        };
        let u = fresh(uid(&i, def.date));
        w.event(&u, &i, Some((&text, &def.skip)), None);
        // A day whose notes give it other times.
        for d in days
            .iter()
            .filter(|d| d.notes.as_ref().is_some_and(|n| n.times))
        {
            let of = w.time(d.day, start);
            w.event(&u, d, None, Some(of));
        }
    }
    w.out.line("END:VCALENDAR");
    (w.out.0, count)
}

pub fn export(v: &Vault, p: ExportP) -> Result<Value> {
    let (text, count) = write(v, p.path.as_deref());
    if count == 0 {
        return Err(Error::Invalid(match p.path {
            Some(p) => format!("{p} has no events"),
            None => "the vault has no events of its own".into(),
        }));
    }
    let dir = crate::export::expand_folder(&p.folder);
    if !dir.is_absolute() {
        return Err(Error::Invalid(format!(
            "the export folder must be a full path, not {:?}",
            p.folder
        )));
    }
    std::fs::create_dir_all(&dir)?;
    let name: String = match &p.path {
        Some(p) => crate::index::note_stem(p).to_string(),
        None => format!("{} calendar", v.name()),
    }
    .chars()
    .map(|c| if r#"/\:*?"<>|"#.contains(c) { '-' } else { c })
    .collect();
    // An export made before gives way to the new one; a file of another program's does not.
    let ours = |f: &std::path::Path| {
        !f.exists() || std::fs::read_to_string(f).is_ok_and(|t| t.contains(PRODID))
    };
    let mut file = dir.join(format!("{name}.ics"));
    let mut n = 2;
    while !ours(&file) {
        file = dir.join(format!("{name} {n}.ics"));
        n += 1;
    }
    std::fs::write(&file, text)?;
    Ok(json!({ "path": file, "events": count }))
}
