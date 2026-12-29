//! Reading iCalendar (RFC 5545): the events of a file, on any days, in this device's time.
//!
//! A time is in UTC, in a named zone, or in no zone ("floating", as in Ox's own events). A zone
//! goes by its IANA name; else by the file's own `VTIMEZONE`, which is how Outlook's "W. Europe
//! Standard Time" is understood without a table of Windows' names. A repeating event is worked
//! out in its own zone and each of its days then converted, so it stays at 14:00 there when the
//! clocks change here.

use super::rules;
use chrono::{
    DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone,
    Timelike, Utc,
};
use chrono_tz::Tz;
use parking_lot::Mutex;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// Components inside one another deeper than this are no calendar.
const DEEPEST: usize = 8;
/// No event is longer (a mistake in a file must not run out of the calendar).
const LONGEST: i64 = 3660;
/// The days worked out around those asked for, so that moving on does not start again.
const AROUND: i64 = 62;

// ---------------------------------------------------------------------------------------------
// Lines and components

struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

impl Prop {
    fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Default)]
struct Component {
    name: String,
    props: Vec<Prop>,
    inner: Vec<Component>,
}

impl Component {
    fn prop(&self, name: &str) -> Option<&Prop> {
        self.props.iter().find(|p| p.name == name)
    }
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Prop> {
        self.props.iter().filter(move |p| p.name == name)
    }
    /// A text value, unescaped and on one line. Empty is none.
    fn text(&self, name: &str) -> Option<String> {
        let t = unescape(&self.prop(name)?.value);
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        (!t.is_empty()).then_some(t)
    }
}

/// Lines as they were before they were folded.
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in text.trim_start_matches('\u{feff}').split('\n') {
        let l = l.strip_suffix('\r').unwrap_or(l);
        match (l.strip_prefix([' ', '\t']), out.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => out.push(l.to_string()),
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(x) => out.push(x),
                None => {}
            },
            c => out.push(c),
        }
    }
    out
}

/// `NAME;PARAM=value;PARAM="a: b":value`.
fn prop(line: &str) -> Option<Prop> {
    let mut quoted = false;
    let mut ends = vec![];
    let mut colon = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => ends.push(i),
            ':' if !quoted => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon?;
    let mut at = 0;
    let mut pieces = vec![];
    for e in ends.into_iter().chain([colon]) {
        pieces.push(&line[at..e]);
        at = e + 1;
    }
    Some(Prop {
        name: pieces[0].trim().to_ascii_uppercase(),
        params: pieces[1..]
            .iter()
            .filter_map(|p| p.split_once('='))
            .map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string()))
            .collect(),
        value: line[colon + 1..].to_string(),
    })
}

/// The calendars of a file. One can hold several, one after the other.
fn components(text: &str) -> Result<Vec<Component>, String> {
    let mut stack: Vec<Component> = vec![];
    let mut out = vec![];
    for line in unfold(text) {
        let Some(p) = prop(&line) else { continue };
        match p.name.as_str() {
            "BEGIN" => {
                if stack.len() >= DEEPEST {
                    return Err("it is not a calendar Ox can read".into());
                }
                stack.push(Component {
                    name: p.value.trim().to_ascii_uppercase(),
                    ..Default::default()
                });
            }
            "END" => {
                if let Some(c) = stack.pop() {
                    match stack.last_mut() {
                        Some(outer) => outer.inner.push(c),
                        None => out.push(c),
                    }
                }
            }
            _ => {
                if let Some(c) = stack.last_mut() {
                    c.props.push(p);
                }
            }
        }
    }
    // Cut short: what there is of it would pass for the whole calendar.
    if !stack.is_empty() {
        return Err("the calendar is cut short".into());
    }
    out.retain(|c| c.name == "VCALENDAR");
    if out.is_empty() {
        let page = text.trim_start().starts_with('<');
        return Err(if page {
            "it is a web page, not a calendar: the address of its ICS format is needed".into()
        } else {
            "it is not a calendar (.ics)".into()
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Time zones

/// This device's zone, or one given (tests).
pub type Here = Option<Tz>;

fn to_here(here: Here, utc: NaiveDateTime) -> NaiveDateTime {
    match here {
        None => Local.from_utc_datetime(&utc).naive_local(),
        Some(tz) => tz.from_utc_datetime(&utc).naive_local(),
    }
}

/// How far this device's clock is from UTC now: other than before, it is in another zone.
fn offset_now(here: Here) -> i32 {
    match here {
        None => Local::now().offset().local_minus_utc(),
        Some(tz) => Utc::now()
            .with_timezone(&tz)
            .offset()
            .fix()
            .local_minus_utc(),
    }
}

/// A zone a file describes itself.
#[derive(Debug, PartialEq)]
struct Own {
    /// When the clocks change, by the clock before, and what they are from UTC afterwards.
    changes: Vec<(NaiveDateTime, i32)>,
    /// Before the first of them.
    before: i32,
}

impl Own {
    fn offset(&self, at: NaiveDateTime) -> i32 {
        let n = self.changes.partition_point(|c| c.0 <= at);
        if n == 0 {
            self.before
        } else {
            self.changes[n - 1].1
        }
    }
}

/// `+0100`, `-053000`, in seconds.
fn utc_offset(s: &str) -> Option<i32> {
    let s = s.trim();
    let (sign, n) = match s.split_at_checked(1)? {
        ("-", r) => (-1, r),
        ("+", r) => (1, r),
        _ => (1, s),
    };
    let at = |i: usize| n.get(i..i + 2).and_then(|x| x.parse::<i32>().ok());
    Some(sign * (at(0)? * 3600 + at(2)? * 60 + at(4).unwrap_or(0)))
}

fn own_zone(c: &Component) -> Option<Own> {
    let mut changes = vec![];
    let mut first: Option<(NaiveDateTime, i32)> = None;
    let years = (
        NaiveDate::from_ymd_opt(1970, 1, 1)?.and_time(NaiveTime::MIN),
        NaiveDate::from_ymd_opt(Utc::now().year() + 20, 1, 1)?.and_time(NaiveTime::MIN),
    );
    for o in &c.inner {
        let to = utc_offset(&o.prop("TZOFFSETTO")?.value)?;
        let from = o
            .prop("TZOFFSETFROM")
            .and_then(|p| utc_offset(&p.value))
            .unwrap_or(to);
        let start = rules::stamp(&o.prop("DTSTART")?.value)?.0;
        if first.is_none_or(|f| start < f.0) {
            first = Some((start, from));
        }
        changes.push((start, to));
        if let Some(r) = o.prop("RRULE") {
            // Outlook's begin in 1601. Their rules say the month and the day, so they can as
            // well begin later.
            let from_day = if start < years.0 {
                start.with_year(1970).unwrap_or(years.0)
            } else {
                start
            };
            changes.extend(
                rules::times(&r.value, from_day, years.0, years.1)
                    .into_iter()
                    .flatten()
                    .map(|t| (t, to)),
            );
        }
        for r in o.all("RDATE") {
            changes.extend(
                r.value
                    .split(',')
                    .filter_map(|d| Some((rules::stamp(d)?.0, to))),
            );
        }
    }
    changes.sort();
    changes.dedup();
    Some(Own {
        changes,
        before: first?.1,
    })
}

#[derive(Clone, Debug)]
enum Zone {
    /// The time wherever you are, as in Ox's own events.
    Floating,
    Utc,
    Named(Tz),
    Own(Arc<Own>),
}

impl Zone {
    fn to_utc(&self, at: NaiveDateTime) -> NaiveDateTime {
        match self {
            Zone::Floating | Zone::Utc => at,
            Zone::Own(o) => at - Duration::seconds(o.offset(at) as i64),
            Zone::Named(tz) => tz
                .from_local_datetime(&at)
                .earliest()
                // An hour that a clock change skips: the one after it.
                .or_else(|| {
                    tz.from_local_datetime(&(at + Duration::hours(1)))
                        .earliest()
                })
                .map_or(at, |d| d.naive_utc()),
        }
    }

    /// A time in UTC by this zone's clock.
    fn to_local(&self, utc: NaiveDateTime) -> NaiveDateTime {
        match self {
            Zone::Floating | Zone::Utc => utc,
            Zone::Named(tz) => tz.from_utc_datetime(&utc).naive_local(),
            Zone::Own(o) => {
                let near = utc + Duration::seconds(o.offset(utc) as i64);
                utc + Duration::seconds(o.offset(near) as i64)
            }
        }
    }
}

struct Zones {
    own: HashMap<String, Arc<Own>>,
    /// Zones named that are neither known nor described.
    unknown: BTreeSet<String>,
}

impl Zones {
    fn get(&mut self, name: &str) -> Zone {
        if let Ok(tz) = name.parse::<Tz>() {
            return Zone::Named(tz);
        }
        if let Some(o) = self.own.get(name) {
            return Zone::Own(o.clone());
        }
        // `/mozilla.org/20050126_1/Europe/Berlin`.
        for (i, _) in name.match_indices('/') {
            if let Ok(tz) = name[i + 1..].parse::<Tz>() {
                return Zone::Named(tz);
            }
        }
        self.unknown.insert(name.to_string());
        Zone::Floating
    }
}

// ---------------------------------------------------------------------------------------------
// Events

/// A time as a file has it.
#[derive(Clone, Debug)]
struct When {
    at: NaiveDateTime,
    /// A day, without a time.
    day: bool,
    zone: Zone,
}

impl When {
    fn here(&self, here: Here) -> NaiveDateTime {
        match self.zone {
            _ if self.day => self.at,
            Zone::Floating => self.at,
            _ => to_here(here, self.zone.to_utc(self.at)),
        }
    }
}

fn whens(p: &Prop, z: &mut Zones) -> Vec<When> {
    let zone = p.param("TZID").map(|n| z.get(n));
    p.value
        .split(',')
        .filter_map(|v| {
            // `RDATE;VALUE=PERIOD`: from its start.
            let (at, day, utc) = rules::stamp(v.split('/').next()?)?;
            Some(When {
                at,
                day,
                zone: match &zone {
                    _ if utc => Zone::Utc,
                    Some(z) => z.clone(),
                    None => Zone::Floating,
                },
            })
        })
        .collect()
}

/// `P1D`, `PT1H30M`, `-PT15M`, `P2W`.
fn duration(s: &str) -> Option<Duration> {
    let s = s.trim().to_ascii_uppercase();
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r.to_string()),
        None => (false, s.trim_start_matches('+').to_string()),
    };
    let mut n = 0i64;
    let mut total = 0i64;
    for c in s.strip_prefix('P')?.chars() {
        let unit = match c {
            '0'..='9' => {
                n = n.checked_mul(10)?.checked_add(c as i64 - '0' as i64)?;
                continue;
            }
            'T' => continue,
            'W' => 604_800,
            'D' => 86_400,
            'H' => 3_600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(unit)?)?;
        n = 0;
    }
    Duration::try_seconds(if neg { -total } else { total })
}

/// An event as the file has it, once however often it repeats.
#[derive(Debug)]
pub struct Event {
    pub uid: String,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub url: Option<String>,
    /// In Ox's words, or as much as can be said.
    pub repeat: Option<String>,
    sequence: i64,
    cancelled: bool,
    start: When,
    /// How long it is. A day alone is a day.
    long: Duration,
    rule: Option<String>,
    more: Vec<When>,
    except: Vec<When>,
    /// It stands for this day of the event with the same UID.
    instead: Option<When>,
}

fn event(c: &Component, z: &mut Zones) -> Option<Event> {
    let start = whens(c.prop("DTSTART")?, z).into_iter().next()?;
    let end = c.prop("DTEND").and_then(|p| whens(p, z).into_iter().next());
    let long = match end {
        Some(e) if e.day || start.day => e.at.date() - start.at.date(),
        Some(e) => e.zone.to_utc(e.at) - start.zone.to_utc(start.at),
        None => c
            .prop("DURATION")
            .and_then(|p| duration(&p.value))
            .unwrap_or_default(),
    };
    let long = if start.day {
        long.max(Duration::days(1))
    } else {
        long.max(Duration::zero())
    };
    let long = long.min(Duration::days(LONGEST));
    let title = c.text("SUMMARY").unwrap_or_else(|| "(no title)".into());
    let rule = c.prop("RRULE").and_then(|p| {
        let zone = start.zone.clone();
        rules::with_until(&p.value, |utc| zone.to_local(utc))
    });
    let link = |s: &String| s.starts_with("https://") || s.starts_with("http://");
    Some(Event {
        uid: c
            .text("UID")
            .unwrap_or_else(|| format!("{title} {}", start.at)),
        repeat: rule.as_ref().map(|r| {
            rules::words(r, start.at.date())
                .map_or_else(|| "as its calendar says".into(), |w| w.repeat)
        }),
        title,
        description: c
            .prop("DESCRIPTION")
            .map(|p| unescape(&p.value).trim().to_string())
            .filter(|d| !d.is_empty()),
        location: c.text("LOCATION"),
        url: c.text("URL").filter(link),
        sequence: c
            .prop("SEQUENCE")
            .and_then(|p| p.value.trim().parse().ok())
            .unwrap_or(0),
        cancelled: c
            .prop("STATUS")
            .is_some_and(|p| p.value.trim().eq_ignore_ascii_case("cancelled")),
        long,
        rule,
        more: c.all("RDATE").flat_map(|p| whens(p, z)).collect(),
        except: c.all("EXDATE").flat_map(|p| whens(p, z)).collect(),
        instead: c
            .prop("RECURRENCE-ID")
            .and_then(|p| whens(p, z).into_iter().next()),
        start,
    })
}

/// An event on one of its days, in this device's time.
#[derive(Clone, Debug, PartialEq)]
pub struct Occurrence {
    /// Which of the feed's events.
    pub event: usize,
    /// The day its rule gave it, for one that repeats: it can have been moved to another.
    pub of_day: Option<NaiveDate>,
    pub start: NaiveDateTime,
    /// The end of an all-day event is the midnight after its last day.
    pub end: NaiveDateTime,
    pub all_day: bool,
}

impl Occurrence {
    /// The last day it is on.
    pub fn last_day(&self) -> NaiveDate {
        if self.all_day {
            self.end.date() - Duration::days(1)
        } else {
            self.end.date()
        }
    }
    pub fn minutes(t: NaiveDateTime) -> u32 {
        t.hour() * 60 + t.minute()
    }
}

struct Worked {
    from: NaiveDate,
    to: NaiveDate,
    offset: i32,
    list: Arc<Vec<Occurrence>>,
}

/// The events of an `.ics` file.
pub struct Feed {
    /// The calendar's own name for itself.
    pub name: Option<String>,
    pub events: Vec<Event>,
    pub unknown_zones: Vec<String>,
    here: Here,
    worked: Mutex<Option<Worked>>,
}

impl Feed {
    pub fn parse(text: &str, here: Here) -> Result<Feed, String> {
        let calendars = components(text)?;
        let mut events: Vec<Event> = vec![];
        let mut unknown = BTreeSet::new();
        for cal in &calendars {
            let mut zones = Zones {
                own: cal
                    .inner
                    .iter()
                    .filter(|c| c.name == "VTIMEZONE")
                    .filter_map(|c| Some((c.prop("TZID")?.value.clone(), Arc::new(own_zone(c)?))))
                    .collect(),
                unknown: BTreeSet::new(),
            };
            for c in cal.inner.iter().filter(|c| c.name == "VEVENT") {
                events.extend(event(c, &mut zones));
            }
            unknown.extend(zones.unknown);
        }
        // The same one twice: its latest version.
        let mut best: HashMap<(String, Option<NaiveDateTime>), usize> = HashMap::new();
        for (n, e) in events.iter().enumerate() {
            let key = (
                e.uid.clone(),
                e.instead.as_ref().map(|i| i.zone.to_utc(i.at)),
            );
            let b = best.entry(key).or_insert(n);
            if e.sequence >= events[*b].sequence {
                *b = n;
            }
        }
        let keep: HashSet<usize> = best.into_values().collect();
        let mut n = 0;
        events.retain(|_| {
            n += 1;
            keep.contains(&(n - 1))
        });
        Ok(Feed {
            name: calendars.iter().find_map(|c| c.text("X-WR-CALNAME")),
            events,
            unknown_zones: unknown.into_iter().collect(),
            here,
            worked: Mutex::new(None),
        })
    }

    /// The events on the days `from..=to`.
    pub fn on(&self, from: NaiveDate, to: NaiveDate) -> Vec<Occurrence> {
        let offset = offset_now(self.here);
        let mut worked = self.worked.lock();
        let list = match &*worked {
            Some(w) if w.from <= from && w.to >= to && w.offset == offset => w.list.clone(),
            _ => {
                let (a, b) = (from - Duration::days(AROUND), to + Duration::days(AROUND));
                let list = Arc::new(self.work_out(a, b));
                *worked = Some(Worked {
                    from: a,
                    to: b,
                    offset,
                    list: list.clone(),
                });
                list
            }
        };
        drop(worked);
        list.iter()
            .filter(|o| o.start.date() <= to && o.last_day() >= from)
            .cloned()
            .collect()
    }

    /// Whether an event is there still, on that day of its rule if it repeats.
    pub fn holds(&self, uid: &str, day: Option<NaiveDate>) -> bool {
        let mine = |e: &&Event| e.uid == uid && !e.cancelled;
        match day {
            None => self.events.iter().any(|e| mine(&e)),
            Some(d) => {
                self.events.iter().any(|e| {
                    mine(&e)
                        && e.instead
                            .as_ref()
                            .is_some_and(|i| i.here(self.here).date() == d)
                }) || self
                    .on(d, d)
                    .iter()
                    .any(|o| o.of_day == Some(d) && self.events[o.event].uid == uid)
            }
        }
    }

    fn work_out(&self, from: NaiveDate, to: NaiveDate) -> Vec<Occurrence> {
        let mut out = vec![];
        // The days that have an event of their own in place of the rule's.
        let mut instead: HashMap<&str, Vec<&When>> = HashMap::new();
        for e in &self.events {
            if let Some(i) = &e.instead {
                instead.entry(&e.uid).or_default().push(i);
            }
        }
        for (n, e) in self.events.iter().enumerate() {
            if e.cancelled {
                continue;
            }
            if let Some(i) = &e.instead {
                let day = i.here(self.here).date();
                self.add(&mut out, (n, e), e.start.at, Some(day), from, to);
                continue;
            }
            let repeats = e.rule.is_some() || !e.more.is_empty();
            if !repeats {
                self.add(&mut out, (n, e), e.start.at, None, from, to);
                continue;
            }
            // Wide enough for any zone, and for one that began earlier and is still on.
            let a = from.and_time(NaiveTime::MIN) - e.long - Duration::days(2);
            let b = to.and_time(NaiveTime::MIN) + Duration::days(3);
            // The first day counts, whether the rule gives it or not.
            let mut times: BTreeSet<NaiveDateTime> = BTreeSet::from([e.start.at]);
            if let Some(r) = &e.rule {
                times.extend(rules::times(r, e.start.at, a, b).into_iter().flatten());
            }
            let zone = &e.start.zone;
            times.extend(e.more.iter().map(|w| match w.zone {
                _ if w.day => w.at.date().and_time(e.start.at.time()),
                Zone::Floating => w.at,
                _ => zone.to_local(w.zone.to_utc(w.at)),
            }));
            let gone: Vec<&When> = e
                .except
                .iter()
                .chain(instead.get(e.uid.as_str()).into_iter().flatten().copied())
                .collect();
            let days: HashSet<NaiveDate> = gone
                .iter()
                .filter(|w| w.day || e.start.day)
                .map(|w| w.at.date())
                .collect();
            let instants: HashSet<NaiveDateTime> = gone
                .iter()
                .filter(|w| !w.day)
                .map(|w| match w.zone {
                    // Written without the zone it is in: the event's.
                    Zone::Floating => zone.to_utc(w.at),
                    _ => w.zone.to_utc(w.at),
                })
                .collect();
            for t in times {
                if t < a || t > b || days.contains(&t.date()) || instants.contains(&zone.to_utc(t))
                {
                    continue;
                }
                let day = When {
                    at: t,
                    ..e.start.clone()
                }
                .here(self.here)
                .date();
                self.add(&mut out, (n, e), t, Some(day), from, to);
            }
        }
        out.sort_by_key(|o| (o.start, o.event));
        out
    }

    fn add(
        &self,
        out: &mut Vec<Occurrence>,
        (n, e): (usize, &Event),
        at: NaiveDateTime,
        of_day: Option<NaiveDate>,
        from: NaiveDate,
        to: NaiveDate,
    ) {
        let when = |at| When {
            at,
            ..e.start.clone()
        };
        let start = when(at).here(self.here);
        let end = match e.start.zone {
            _ if e.start.day => start + e.long,
            Zone::Floating => start + e.long,
            _ => to_here(self.here, e.start.zone.to_utc(at) + e.long),
        };
        let o = Occurrence {
            event: n,
            of_day,
            start,
            end,
            all_day: e.start.day,
        };
        if start.date() <= to && o.last_day() >= from {
            out.push(o);
        }
    }

    /// Each event once, for an import: its first day, its rule in this device's time, the days
    /// left out, and those that stand in place of one as events of their own.
    pub fn defs(&self) -> Vec<Import> {
        let mut out = vec![];
        for (n, e) in self.events.iter().enumerate() {
            if e.cancelled {
                continue;
            }
            let mut one = vec![];
            let far = (NaiveDate::MIN, NaiveDate::MAX);
            self.add(&mut one, (n, e), e.start.at, None, far.0, far.1);
            let Some(o) = one.pop() else { continue };
            // The rule's days are by its own zone's clock: near midnight they can be others here.
            let shift = o.start.date() - e.start.at.date();
            let local = |w: &When| {
                if w.day {
                    w.at.date() + shift
                } else if matches!(w.zone, Zone::Floating) {
                    When {
                        at: w.at,
                        ..e.start.clone()
                    }
                    .here(self.here)
                    .date()
                } else {
                    w.here(self.here).date()
                }
            };
            let mut skip: Vec<NaiveDate> = vec![];
            if e.instead.is_none() && e.rule.is_some() {
                skip.extend(e.except.iter().map(local));
                skip.extend(
                    self.events
                        .iter()
                        .filter(|x| x.uid == e.uid)
                        .filter_map(|x| x.instead.as_ref())
                        .map(local),
                );
                skip.sort();
                skip.dedup();
            }
            // Its dates by hand are events of their own.
            for w in e.more.iter().filter(|_| e.instead.is_none()) {
                let mut one = vec![];
                let at = match w.zone {
                    _ if w.day => w.at.date().and_time(e.start.at.time()),
                    Zone::Floating => w.at,
                    _ => e.start.zone.to_local(w.zone.to_utc(w.at)),
                };
                self.add(&mut one, (n, e), at, None, far.0, far.1);
                out.extend(one.into_iter().map(|at| Import {
                    event: n,
                    at,
                    rule: None,
                    skip: vec![],
                    shifted: false,
                }));
            }
            out.push(Import {
                event: n,
                at: o,
                rule: e.rule.clone().filter(|_| e.instead.is_none()),
                skip,
                shifted: shift != Duration::zero(),
            });
        }
        out.sort_by_key(|i| (i.at.start, i.event));
        out
    }
}

/// An event to import.
pub struct Import {
    pub event: usize,
    pub at: Occurrence,
    pub rule: Option<String>,
    pub skip: Vec<NaiveDate>,
    /// Here its days are not the ones its rule names.
    pub shifted: bool,
}

/// This device's zone by name, if its name can be found and its clock agrees.
pub fn device_zone() -> Option<Tz> {
    let env = std::env::var("TZ")
        .ok()
        .and_then(|z| z.trim_start_matches(':').parse::<Tz>().ok());
    let tz = env.or_else(|| iana_time_zone::get_timezone().ok()?.parse().ok())?;
    let now: DateTime<Utc> = Utc::now();
    // In half a year too: two zones can agree in winter alone.
    [now, now + Duration::days(182)]
        .iter()
        .all(|t| {
            t.with_timezone(&tz).offset().fix().local_minus_utc()
                == t.with_timezone(&Local).offset().local_minus_utc()
        })
        .then_some(tz)
}
