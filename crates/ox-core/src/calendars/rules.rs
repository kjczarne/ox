//! Recurrence rules: the days an `RRULE` gives (the `rrule` crate), and an `RRULE` in the words
//! Ox repeats events by, and back. A translation is only used when both give the same days for
//! years ahead, so one that Ox's words cannot say exactly is never taken for one they can.

use super::Words;
use crate::events::rule_days;
use crate::tasks;
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use rrule::{RRule, RRuleSet, Tz, Unvalidated};
use std::collections::BTreeMap;

const DAYS: [(&str, Weekday, &str); 7] = [
    ("MO", Weekday::Mon, "Monday"),
    ("TU", Weekday::Tue, "Tuesday"),
    ("WE", Weekday::Wed, "Wednesday"),
    ("TH", Weekday::Thu, "Thursday"),
    ("FR", Weekday::Fri, "Friday"),
    ("SA", Weekday::Sat, "Saturday"),
    ("SU", Weekday::Sun, "Sunday"),
];
const NTH: [&str; 5] = ["first", "second", "third", "fourth", "fifth"];
/// How far ahead a translation is compared.
const COMPARED: i64 = 366 * 9;

/// A rule's text without its property name; the last line, if there are more (Full Calendar can
/// write `DTSTART` before it).
fn bare(rule: &str) -> Option<String> {
    let l = rule
        .lines()
        .map(str::trim)
        .find(|l| l.to_ascii_uppercase().contains("FREQ="))?;
    let up = l.to_ascii_uppercase();
    let l = up.strip_prefix("RRULE:").unwrap_or(&up);
    // A calendar has no use for these, and working them out would take for ever.
    (!l.contains("SECONDLY") && !l.contains("MINUTELY")).then(|| l.to_string())
}

fn parts(rule: &str) -> BTreeMap<String, String> {
    rule.split(';')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// `20270112T140000Z`, `20270112T140000` or `20270112`: when, whether it is a day alone, and
/// whether it is in UTC.
pub fn stamp(s: &str) -> Option<(NaiveDateTime, bool, bool)> {
    let s = s.trim();
    let utc = s.ends_with(['Z', 'z']);
    let t = s.trim_end_matches(['Z', 'z']);
    if let Ok(d) = NaiveDate::parse_from_str(t, "%Y%m%d") {
        return Some((d.and_time(NaiveTime::MIN), true, false));
    }
    let at = NaiveDateTime::parse_from_str(&t.to_ascii_uppercase(), "%Y%m%dT%H%M%S").ok()?;
    Some((at, false, utc))
}

/// The same rule, ending when `f` says its `UNTIL` is in the event's own time.
pub fn with_until(rule: &str, f: impl Fn(NaiveDateTime) -> NaiveDateTime) -> Option<String> {
    let rule = bare(rule)?;
    let out: Vec<String> = rule
        .split(';')
        .filter(|p| !p.is_empty())
        .map(|p| match p.strip_prefix("UNTIL=").and_then(stamp) {
            Some((at, day, utc)) => {
                let at = if day {
                    at + Duration::days(1) - Duration::seconds(1)
                } else if utc {
                    f(at)
                } else {
                    at
                };
                format!("UNTIL={}Z", at.format("%Y%m%dT%H%M%S"))
            }
            None => p.to_string(),
        })
        .collect();
    Some(out.join(";"))
}

fn plain(at: NaiveDateTime) -> DateTime<Tz> {
    at.and_utc().with_timezone(&Tz::UTC)
}

/// When a rule takes place between two times. All of it is in the event's own time, which is
/// passed off as UTC, so clock changes do not come into it. `None`: not a rule it can work out.
pub fn times(
    rule: &str,
    start: NaiveDateTime,
    from: NaiveDateTime,
    to: NaiveDateTime,
) -> Option<Vec<NaiveDateTime>> {
    let rule = with_until(rule, |x| x)?;
    let rule: RRule<Unvalidated> = rule.parse().ok()?;
    let rule = rule.validate(plain(start)).ok()?;
    let set = RRuleSet::new(plain(start))
        .rrule(rule)
        .after(plain(from))
        .before(plain(to));
    Some(
        set.all(u16::MAX)
            .dates
            .iter()
            .map(|d| d.naive_utc())
            .collect(),
    )
}

/// The days of a rule that counts from `start`, between two days.
pub fn days_of(
    rule: &str,
    start: NaiveDate,
    from: NaiveDate,
    to: NaiveDate,
) -> Option<Vec<NaiveDate>> {
    let mut d: Vec<NaiveDate> = times(
        rule,
        start.and_time(NaiveTime::MIN),
        from.and_time(NaiveTime::MIN),
        to.and_time(NaiveTime::MIN),
    )?
    .into_iter()
    .map(|t| t.date())
    .collect();
    d.dedup();
    Some(d)
}

fn every(n: u32, unit: &str) -> String {
    if n == 1 {
        format!("every {unit}")
    } else {
        format!("every {n} {unit}s")
    }
}

fn day_name(code: &str) -> Option<&'static str> {
    DAYS.iter().find(|d| d.0 == code).map(|d| d.2)
}

/// What a rule might be in Ox's words; to be compared.
fn say(p: &BTreeMap<String, String>, start: NaiveDate) -> Option<String> {
    let get = |k: &str| p.get(k).map(String::as_str);
    if p.keys().any(|k| {
        ![
            "FREQ",
            "INTERVAL",
            "BYDAY",
            "BYMONTHDAY",
            "BYMONTH",
            "BYSETPOS",
            "UNTIL",
            "COUNT",
            "WKST",
        ]
        .contains(&k.as_str())
    }) {
        return None;
    }
    let n: u32 = get("INTERVAL").map_or(Some(1), |v| v.parse().ok())?;
    let by_day: Vec<&str> = get("BYDAY").map_or(vec![], |v| v.split(',').collect());
    let weekdays = by_day.len() == 5 && !by_day.contains(&"SA") && !by_day.contains(&"SU");
    match get("FREQ")? {
        "DAILY" if weekdays && n == 1 => Some("every weekday".into()),
        "DAILY" if by_day.is_empty() => Some(every(n, "day")),
        "WEEKLY" if weekdays && n == 1 => Some("every weekday".into()),
        "WEEKLY" => {
            let mut names: Vec<&str> = by_day.iter().map(|d| day_name(d)).collect::<Option<_>>()?;
            if names.is_empty() {
                names.push(DAYS[start.weekday().num_days_from_monday() as usize].2);
            }
            Some(format!("{} on {}", every(n, "week"), names.join(" and ")))
        }
        "MONTHLY" => {
            let unit = every(n, "month");
            match (by_day.as_slice(), get("BYMONTHDAY")) {
                ([], None) => Some(unit),
                ([], Some("-1")) => Some(format!("{unit} on the last")),
                ([], Some(d)) => {
                    let d: u32 = d.parse().ok()?;
                    let th = match d {
                        1 | 21 | 31 => "st",
                        2 | 22 => "nd",
                        3 | 23 => "rd",
                        _ => "th",
                    };
                    Some(format!("{unit} on the {d}{th}"))
                }
                ([d], None) => {
                    // `2TU`, or `TU` with `BYSETPOS=2`.
                    let (nth, code) = d.split_at_checked(d.len().checked_sub(2)?)?;
                    let nth: i32 = match nth {
                        "" => get("BYSETPOS")?,
                        x => x,
                    }
                    .parse()
                    .ok()?;
                    let nth = match nth {
                        -1 => "last",
                        1..=5 => NTH[nth as usize - 1],
                        _ => return None,
                    };
                    Some(format!("{unit} on the {nth} {}", day_name(code)?))
                }
                _ => None,
            }
        }
        "YEARLY" if by_day.is_empty() => Some(every(n, "year")),
        _ => None,
    }
}

/// An `RRULE` in Ox's words, when they say exactly the same.
pub fn words(rule: &str, start: NaiveDate) -> Option<Words> {
    let rule = bare(rule)?;
    let p = parts(&rule);
    let far = start + Duration::days(COMPARED);
    let theirs = days_of(&rule, start, start, far)?;
    let first = *theirs.first()?;
    let until = if p.contains_key("COUNT") {
        // To its last day, however far off that is.
        Some(*days_of(&rule, start, start, start + Duration::days(366 * 200))?.last()?)
    } else {
        p.get("UNTIL").and_then(|u| stamp(u)).map(|u| u.0.date())
    };
    let repeat = say(&p, start)?;
    let ours = rule_days(&repeat, first, first, until.map_or(far, |u| u.min(far)));
    (ours == theirs).then_some(Words {
        repeat,
        first,
        until,
    })
}

/// Ox's words as an `RRULE` for an event first on `first`, when one says exactly the same.
pub fn rule_of(repeat: &str, first: NaiveDate) -> Option<String> {
    let low = repeat.trim().to_lowercase();
    let mut w = low.split_whitespace().skip(1).peekable();
    let mut n = 1;
    if let Some(k) = w.peek().and_then(|x| tasks::number(x)) {
        n = k.max(1);
        w.next();
    }
    let unit = w.next()?.trim_end_matches(',').to_string();
    let rest: Vec<&str> = w.filter(|x| !matches!(*x, "on" | "the" | "and")).collect();
    let code = |d: Weekday| DAYS[d.num_days_from_monday() as usize].0;
    let codes = |l: &[&str]| -> Vec<&str> {
        l.iter()
            .filter_map(|x| tasks::weekday(x))
            .map(code)
            .collect()
    };
    let every = if n > 1 {
        format!(";INTERVAL={n}")
    } else {
        String::new()
    };
    // The 31st is the last day of a shorter month, in Ox.
    let month_day = |d: u32| {
        if d <= 28 {
            format!("BYMONTHDAY={d}")
        } else {
            let l: Vec<String> = (28..=d).map(|x| x.to_string()).collect();
            format!("BYMONTHDAY={};BYSETPOS=-1", l.join(","))
        }
    };
    let rule = match unit.as_str() {
        "day" | "days" => format!("FREQ=DAILY{every}"),
        "weekday" | "weekdays" => "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR".into(),
        "week" | "weeks" => {
            let mut d = codes(&rest);
            if d.is_empty() {
                d.push(code(first.weekday()));
            }
            format!("FREQ=WEEKLY{every};BYDAY={}", d.join(","))
        }
        "month" | "months" => {
            let nth = rest.first().and_then(|x| tasks::ordinal(x));
            let wd = rest.get(1).and_then(|x| tasks::weekday(x));
            let by = match (nth, wd) {
                (Some(k), Some(d)) => format!("BYDAY={k}{}", code(d)),
                (Some(-1), None) => "BYMONTHDAY=-1".into(),
                (Some(k), None) => month_day(k.clamp(1, 31) as u32),
                _ => month_day(first.day()),
            };
            format!("FREQ=MONTHLY{every};{by}")
        }
        "year" | "years" => format!("FREQ=YEARLY{every}"),
        _ => {
            let mut all = vec![unit.as_str()];
            all.extend(&rest);
            format!("FREQ=WEEKLY;BYDAY={}", codes(&all).join(","))
        }
    };
    let far = first + Duration::days(COMPARED);
    let same = days_of(&rule, first, first, far)? == rule_days(repeat, first, first, far);
    same.then_some(rule)
}
