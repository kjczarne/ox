//! Entries' dates (OX-151): RFC 3339 dates and times, with seconds and an offset, such as
//! `2026-11-20T14:30:00-05:00`, and the instants they name, to put entries in order.

use regex::Regex;
use std::sync::LazyLock;

static DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})(\.([0-9]+))?(Z|([+-])([0-9]{2}):([0-9]{2}))$",
    )
    .unwrap()
});

struct Parts {
    y: i64,
    mo: u32,
    d: u32,
    h: u32,
    mi: u32,
    s: u32,
    nanos: u32,
    offset: i64,
}

fn parts(s: &str) -> Option<Parts> {
    let c = DATE.captures(s)?;
    let n = |i: usize| c.get(i).map_or(Some(0), |m| m.as_str().parse::<u32>().ok());
    let (y, mo, d, h, mi, sec) = (n(1)?, n(2)?, n(3)?, n(4)?, n(5)?, n(6)?);
    let (oh, om) = (n(11)?, n(12)?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match mo {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=days).contains(&d) || h > 23 || mi > 59 || sec > 60 || oh > 23 || om > 59 {
        return None;
    }
    let nanos = c.get(8).map_or(0, |m| {
        let f: String = m
            .as_str()
            .chars()
            .chain(std::iter::repeat('0'))
            .take(9)
            .collect();
        f.parse().unwrap_or(0)
    });
    let sign = if c.get(10).map(|m| m.as_str()) == Some("-") {
        -1
    } else {
        1
    };
    Some(Parts {
        y: y as i64,
        mo,
        d,
        h,
        mi,
        s: sec,
        nanos,
        offset: sign * (oh as i64 * 3600 + om as i64 * 60),
    })
}

/// Whether `s` is an entry's `date`: an RFC 3339 date and time, with seconds and an offset.
pub fn is_date(s: &str) -> bool {
    parts(s).is_some()
}

/// Days from 1970-01-01 to a date of the proleptic Gregorian calendar.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The instant a date names: seconds since 1970 in UTC, and nanoseconds.
pub fn instant(s: &str) -> Option<(i64, u32)> {
    let p = parts(s)?;
    let secs = days_from_civil(p.y, p.mo, p.d) * 86_400
        + (p.h as i64) * 3600
        + (p.mi as i64) * 60
        + p.s as i64
        - p.offset;
    Some((secs, p.nanos))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ox_151_dates_are_rfc_3339_with_an_offset() {
        for ok in [
            "2026-11-20T14:30:00-05:00",
            "2026-11-20T14:30:00.123Z",
            "2024-02-29T00:00:00+00:00",
            "2026-12-31T23:59:60+14:00",
        ] {
            assert!(is_date(ok), "{ok}");
        }
        for bad in [
            "2026-11-20",
            "2026-11-20T14:30-05:00",
            "2025-02-29T00:00:00Z",
            "2026-11-20 14:30:00Z",
            "2026-13-01T00:00:00Z",
            "2026-11-20T24:00:00Z",
            "2026-11-20T14:30:00",
        ] {
            assert!(!is_date(bad), "{bad}");
        }
    }

    #[test]
    fn ox_155_dates_name_instants_whatever_their_offset() {
        assert_eq!(instant("1970-01-01T00:00:00Z"), Some((0, 0)));
        assert_eq!(instant("2000-03-01T00:00:00Z"), Some((951_868_800, 0)));
        assert_eq!(
            instant("2026-11-20T14:30:00-05:00"),
            instant("2026-11-20T19:30:00Z")
        );
        assert_eq!(
            instant("2026-11-20T19:30:00.25+00:00"),
            Some((instant("2026-11-20T19:30:00Z").unwrap().0, 250_000_000))
        );
        assert!(instant("2026-11-20T09:00:00+01:00") < instant("2026-11-20T08:30:00Z"));
        assert_eq!(instant("1969-12-31T23:59:59Z"), Some((-1, 0)));
    }
}
