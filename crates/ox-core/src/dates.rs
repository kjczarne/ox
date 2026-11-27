//! Moment.js-style date formats (`YYYY-MM-DD`, `dddd, MMMM Do`), as used by Obsidian's daily
//! notes and templates, so existing settings keep working.

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Lit(String),
    Field(&'static str),
}

/// Tokens longest-first so that `YYYY` wins over `YY`, `MMMM` over `MM`, and so on.
const TOKENS: [&str; 33] = [
    "YYYY", "GGGG", "gggg", "MMMM", "dddd", "DDDD", "MMM", "ddd", "DDD", "YY", "MM", "Do", "DD",
    "dd", "WW", "ww", "HH", "hh", "mm", "ss", "SSS", "M", "D", "d", "W", "w", "H", "h", "m", "s",
    "A", "a", "X",
];

fn tokenize(fmt: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut rest = fmt;
    'outer: while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('[')
            && let Some(end) = r.find(']')
        {
            lit.push_str(&r[..end]);
            rest = &r[end + 1..];
            continue;
        }
        for t in TOKENS {
            if let Some(r) = rest.strip_prefix(t) {
                if !lit.is_empty() {
                    out.push(Tok::Lit(std::mem::take(&mut lit)));
                }
                out.push(Tok::Field(t));
                rest = r;
                continue 'outer;
            }
        }
        if let Some(r) = rest.strip_prefix('Q') {
            if !lit.is_empty() {
                out.push(Tok::Lit(std::mem::take(&mut lit)));
            }
            out.push(Tok::Field("Q"));
            rest = r;
            continue;
        }
        let c = rest.chars().next().unwrap();
        lit.push(c);
        rest = &rest[c.len_utf8()..];
    }
    if !lit.is_empty() {
        out.push(Tok::Lit(lit));
    }
    out
}

fn ordinal(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// Format a date-time with a Moment.js format string.
pub fn format(dt: NaiveDateTime, fmt: &str) -> String {
    let mut out = String::new();
    let wd = dt.weekday().num_days_from_sunday() as usize;
    let iso = dt.iso_week();
    for tok in tokenize(fmt) {
        match tok {
            Tok::Lit(s) => out.push_str(&s),
            Tok::Field(f) => {
                let s = match f {
                    "YYYY" => format!("{:04}", dt.year()),
                    "YY" => format!("{:02}", dt.year().rem_euclid(100)),
                    "GGGG" | "gggg" => format!("{:04}", iso.year()),
                    "MMMM" => MONTHS[dt.month0() as usize].to_string(),
                    "MMM" => MONTHS[dt.month0() as usize][..3].to_string(),
                    "MM" => format!("{:02}", dt.month()),
                    "M" => dt.month().to_string(),
                    "Do" => ordinal(dt.day()),
                    "DD" => format!("{:02}", dt.day()),
                    "D" => dt.day().to_string(),
                    "DDDD" => format!("{:03}", dt.ordinal()),
                    "DDD" => dt.ordinal().to_string(),
                    "dddd" => DAYS[wd].to_string(),
                    "ddd" => DAYS[wd][..3].to_string(),
                    "dd" => DAYS[wd][..2].to_string(),
                    "d" => wd.to_string(),
                    "WW" | "ww" => format!("{:02}", iso.week()),
                    "W" | "w" => iso.week().to_string(),
                    "Q" => (dt.month0() / 3 + 1).to_string(),
                    "HH" => format!("{:02}", dt.hour()),
                    "H" => dt.hour().to_string(),
                    "hh" => format!("{:02}", (dt.hour() + 11) % 12 + 1),
                    "h" => ((dt.hour() + 11) % 12 + 1).to_string(),
                    "mm" => format!("{:02}", dt.minute()),
                    "m" => dt.minute().to_string(),
                    "ss" => format!("{:02}", dt.second()),
                    "s" => dt.second().to_string(),
                    "SSS" => format!("{:03}", dt.nanosecond() / 1_000_000),
                    "A" => (if dt.hour() < 12 { "AM" } else { "PM" }).to_string(),
                    "a" => (if dt.hour() < 12 { "am" } else { "pm" }).to_string(),
                    "X" => dt.and_utc().timestamp().to_string(),
                    _ => String::new(),
                };
                out.push_str(&s);
            }
        }
    }
    out
}

pub fn format_date(d: NaiveDate, fmt: &str) -> String {
    format(d.and_hms_opt(0, 0, 0).unwrap(), fmt)
}

/// Parse a string produced by `format`, returning the date. Time fields are ignored.
pub fn parse_date(s: &str, fmt: &str) -> Option<NaiveDate> {
    let mut re = String::from("^");
    let mut fields = Vec::new();
    for tok in tokenize(fmt) {
        match tok {
            Tok::Lit(l) => re.push_str(&regex::escape(&l)),
            Tok::Field(f) => {
                let pat = match f {
                    "YYYY" | "GGGG" | "gggg" => r"(\d{4})",
                    "YY" | "MM" | "DD" | "WW" | "ww" | "HH" | "hh" | "mm" | "ss" => r"(\d{2})",
                    "M" | "D" | "W" | "w" | "H" | "h" | "m" | "s" => r"(\d{1,2})",
                    "Do" => r"(\d{1,2})(?:st|nd|rd|th)",
                    "DDDD" => r"(\d{3})",
                    "DDD" => r"(\d{1,3})",
                    "SSS" => r"(\d{3})",
                    "MMMM" => {
                        r"(January|February|March|April|May|June|July|August|September|October|November|December)"
                    }
                    "MMM" => r"(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)",
                    "dddd" => r"(Sunday|Monday|Tuesday|Wednesday|Thursday|Friday|Saturday)",
                    "ddd" => r"(Sun|Mon|Tue|Wed|Thu|Fri|Sat)",
                    "dd" => r"(Su|Mo|Tu|We|Th|Fr|Sa)",
                    "d" | "Q" => r"(\d)",
                    "A" => r"(AM|PM)",
                    "a" => r"(am|pm)",
                    "X" => r"(\d+)",
                    _ => r"(.*?)",
                };
                re.push_str(pat);
                fields.push(f);
            }
        }
    }
    re.push('$');
    let re = regex::Regex::new(&re).ok()?;
    let caps = re.captures(s)?;
    let (mut y, mut m, mut d, mut doy) = (None, None, None, None);
    for (i, f) in fields.iter().enumerate() {
        let v = caps.get(i + 1)?.as_str();
        match *f {
            "YYYY" => y = v.parse::<i32>().ok(),
            "YY" => y = v.parse::<i32>().ok().map(|y| 2000 + y),
            "MM" | "M" => m = v.parse::<u32>().ok(),
            "MMMM" | "MMM" => {
                m = MONTHS
                    .iter()
                    .position(|n| n.starts_with(v))
                    .map(|i| i as u32 + 1)
            }
            "DD" | "D" | "Do" => d = v.parse::<u32>().ok(),
            "DDDD" | "DDD" => doy = v.parse::<u32>().ok(),
            "X" => {
                return chrono::DateTime::from_timestamp(v.parse().ok()?, 0)
                    .map(|t| t.date_naive());
            }
            _ => {}
        }
    }
    let y = y?;
    if let Some(doy) = doy {
        return NaiveDate::from_yo_opt(y, doy);
    }
    NaiveDate::from_ymd_opt(y, m?, d.unwrap_or(1))
}

/// Apply an offset like `+1d`, `-2w`, `+3m`, `-1y`.
pub fn add_offset(d: NaiveDate, n: i64, unit: char) -> Option<NaiveDate> {
    match unit {
        'd' => d.checked_add_signed(chrono::Duration::days(n)),
        'w' => d.checked_add_signed(chrono::Duration::weeks(n)),
        'm' => {
            if n >= 0 {
                d.checked_add_months(chrono::Months::new(n as u32))
            } else {
                d.checked_sub_months(chrono::Months::new((-n) as u32))
            }
        }
        'y' => {
            if n >= 0 {
                d.checked_add_months(chrono::Months::new(12 * n as u32))
            } else {
                d.checked_sub_months(chrono::Months::new(12 * (-n) as u32))
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 3)
            .unwrap()
            .and_hms_opt(14, 5, 9)
            .unwrap()
    }

    #[test]
    fn formats() {
        assert_eq!(format(dt(), "YYYY-MM-DD"), "2026-11-03");
        assert_eq!(
            format(dt(), "dddd, MMMM Do YYYY"),
            "Tuesday, November 3rd 2026"
        );
        assert_eq!(format(dt(), "HH:mm"), "14:05");
        assert_eq!(format(dt(), "h:mm A"), "2:05 PM");
        assert_eq!(format(dt(), "[Week] WW"), "Week 45");
        assert_eq!(format(dt(), "YYYY/MM/YYYY-MM-DD"), "2026/11/2026-11-03");
    }

    #[test]
    fn parses() {
        let d = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
        for f in [
            "YYYY-MM-DD",
            "dddd, MMMM Do YYYY",
            "YYYY/MM/YYYY-MM-DD",
            "DD.MM.YY",
            "YYYYMMDD",
        ] {
            assert_eq!(parse_date(&format_date(d, f), f), Some(d), "{f}");
        }
        assert_eq!(parse_date("2026-11-03 extra", "YYYY-MM-DD"), None);
        assert_eq!(parse_date("Pasted image 2025", "YYYY-MM-DD"), None);
    }

    #[test]
    fn offsets() {
        let d = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
        assert_eq!(add_offset(d, 1, 'd'), NaiveDate::from_ymd_opt(2026, 2, 1));
        assert_eq!(add_offset(d, 1, 'm'), NaiveDate::from_ymd_opt(2026, 2, 28));
        assert_eq!(add_offset(d, -1, 'w'), NaiveDate::from_ymd_opt(2026, 1, 24));
    }
}
