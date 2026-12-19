//! Team tasks (proposal 14): estimates in hours, each person's hours a week and time away, and
//! from them each person's load by week and a forecast of when their tasks will be done.
//! `[plugins.team]` holds the defaults; the people are `[people."Name"]` (people.rs).

pub mod plan;

use crate::config::Config;
use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};

/// What queries know of people: the roster and the team's settings.
#[derive(Debug, Clone, Default)]
pub struct Team {
    pub roster: crate::people::Roster,
    pub settings: Settings,
}

impl Team {
    pub fn from_config(cfg: &Config) -> Team {
        Team {
            roster: crate::people::Roster::from_config(cfg),
            settings: Settings::from_config(cfg).0,
        }
    }

    /// An estimate in hours.
    pub fn hours(&self, estimate: &str) -> Option<f64> {
        parse_hours(estimate, self.settings.day_hours)
    }
}

/// `[plugins.team]` in `.ox/config.toml`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Hours a week for someone whose entry gives none.
    pub capacity: String,
    /// Hours in a day, for estimates in days (`1.5d`).
    pub day_hours: f64,
    /// The days people work: `mon tue wed thu fri`, or a range, `mon-fri`.
    pub work_days: String,
    /// What a task without an estimate counts.
    pub default_estimate: String,
    /// A Tasks query whose tasks are mine as well as those assigned to me (the work boards).
    pub my_work: String,
    /// The team the Team tab shows first (empty: everyone).
    pub team: String,
    /// Moving a Kanban card into a list of this name asks who it is for.
    pub delegated: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            capacity: "30h".into(),
            day_hours: 8.0,
            work_days: "mon tue wed thu fri".into(),
            default_estimate: "2h".into(),
            my_work: String::new(),
            team: String::new(),
            delegated: "Delegated".into(),
        }
    }
}

impl Settings {
    /// The settings from the configuration, with an error if they do not parse.
    pub fn from_config(cfg: &Config) -> (Settings, Option<String>) {
        let Some(v) = cfg.plugins.get("team") else {
            return (Settings::default(), None);
        };
        let s: Settings = match serde_json::from_value(v.clone()) {
            Ok(s) => s,
            Err(e) => {
                return (
                    Settings::default(),
                    Some(format!("[plugins.team] in .ox/config.toml: {e}")),
                );
            }
        };
        let err = if !(s.day_hours > 0.0 && s.day_hours <= 24.0) {
            Some("[plugins.team] day_hours: between 0 and 24".to_string())
        } else if parse_hours(&s.capacity, s.day_hours).is_none() {
            Some(format!(
                "[plugins.team] capacity: {:?} is not hours a week, like 30h",
                s.capacity
            ))
        } else if parse_hours(&s.default_estimate, s.day_hours).is_none() {
            Some(format!(
                "[plugins.team] default_estimate: {:?} is not hours, like 2h",
                s.default_estimate
            ))
        } else if parse_work_days(&s.work_days).is_none() {
            Some(format!(
                "[plugins.team] work_days: {:?} is not days, like mon tue wed thu fri",
                s.work_days
            ))
        } else {
            None
        };
        match err {
            Some(e) => (Settings::default(), Some(e)),
            None => (s, None),
        }
    }

    /// The work days, Monday to Friday where the setting does not read.
    pub fn days(&self) -> Vec<Weekday> {
        parse_work_days(&self.work_days).unwrap_or_else(|| {
            vec![
                Weekday::Mon,
                Weekday::Tue,
                Weekday::Wed,
                Weekday::Thu,
                Weekday::Fri,
            ]
        })
    }

    pub fn default_hours(&self) -> f64 {
        parse_hours(&self.default_estimate, self.day_hours).unwrap_or(2.0)
    }

    pub fn capacity_hours(&self) -> f64 {
        parse_hours(&self.capacity, self.day_hours).unwrap_or(30.0)
    }
}

/// Hours from an estimate or a capacity: `90m`, `4h`, `1.5d`, `1d 2h`, or a bare number of
/// hours. A day is `day_hours`. None: not hours.
pub fn parse_hours(s: &str, day_hours: f64) -> Option<f64> {
    let s = s.trim().to_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Ok(n) = s.parse::<f64>() {
        return (n.is_finite() && n >= 0.0).then_some(n);
    }
    let mut total = 0.0;
    let mut any = false;
    let mut rest = s.as_str();
    while !rest.is_empty() {
        rest = rest.trim_start();
        let num_len = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(rest.len());
        if num_len == 0 {
            return None;
        }
        let n: f64 = rest[..num_len].parse().ok()?;
        rest = rest[num_len..].trim_start();
        let unit_len = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let factor = match &rest[..unit_len] {
            "m" | "min" | "mins" | "minute" | "minutes" => 1.0 / 60.0,
            "h" | "hr" | "hrs" | "hour" | "hours" => 1.0,
            "d" | "day" | "days" => day_hours,
            _ => return None,
        };
        total += n * factor;
        any = true;
        rest = &rest[unit_len..];
    }
    any.then_some(total)
}

/// Hours written back as an estimate: `90m`, `4h`, `1.5h`.
pub fn format_hours(h: f64) -> String {
    if h > 0.0 && h < 1.0 {
        return format!("{}m", (h * 60.0).round());
    }
    let r = (h * 100.0).round() / 100.0;
    if r.fract() == 0.0 {
        format!("{}h", r as i64)
    } else {
        format!("{r}h")
    }
}

fn weekday(s: &str) -> Option<Weekday> {
    let s = s.trim().to_lowercase();
    if s.len() < 2 {
        return None;
    }
    [
        ("monday", Weekday::Mon),
        ("tuesday", Weekday::Tue),
        ("wednesday", Weekday::Wed),
        ("thursday", Weekday::Thu),
        ("friday", Weekday::Fri),
        ("saturday", Weekday::Sat),
        ("sunday", Weekday::Sun),
    ]
    .iter()
    .find(|(n, _)| n.starts_with(&s))
    .map(|(_, w)| *w)
}

/// Work days: `mon tue wed thu fri`, `mon,tue`, or a range, `mon-fri`. None: not days.
pub fn parse_work_days(s: &str) -> Option<Vec<Weekday>> {
    let mut out: Vec<Weekday> = vec![];
    for tok in s.split([',', ' ', ';']).filter(|t| !t.trim().is_empty()) {
        match tok.split_once('-') {
            Some((a, b)) => {
                let (a, b) = (weekday(a)?, weekday(b)?);
                let mut d = a;
                loop {
                    if !out.contains(&d) {
                        out.push(d);
                    }
                    if d == b {
                        break;
                    }
                    d = d.succ();
                }
            }
            None => {
                let d = weekday(tok)?;
                if !out.contains(&d) {
                    out.push(d);
                }
            }
        }
    }
    if out.is_empty() {
        return None;
    }
    out.sort_by_key(|d| d.num_days_from_monday());
    Some(out)
}

/// Whether a date is one of the work days.
pub fn is_work_day(d: NaiveDate, days: &[Weekday]) -> bool {
    days.contains(&d.weekday())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_read_as_written() {
        let h = |s| parse_hours(s, 8.0);
        assert_eq!(h("4h"), Some(4.0));
        assert_eq!(h("90m"), Some(1.5));
        assert_eq!(h("1.5d"), Some(12.0));
        assert_eq!(h("1d 2h"), Some(10.0));
        assert_eq!(h("1d2h"), Some(10.0));
        assert_eq!(h("3"), Some(3.0));
        assert_eq!(h(" 2 hours "), Some(2.0));
        assert_eq!(parse_hours("1d", 7.5), Some(7.5));
        for bad in ["", "soon", "4x", "-2", "h", "1d soon"] {
            assert_eq!(h(bad), None, "{bad}");
        }
        assert_eq!(format_hours(4.0), "4h");
        assert_eq!(format_hours(1.5), "1.5h");
        assert_eq!(format_hours(0.5), "30m");
    }

    #[test]
    fn work_days_as_lists_and_ranges() {
        use Weekday::*;
        assert_eq!(
            parse_work_days("mon-fri"),
            Some(vec![Mon, Tue, Wed, Thu, Fri])
        );
        assert_eq!(parse_work_days("Sun, Mon tue"), Some(vec![Mon, Tue, Sun]));
        assert_eq!(parse_work_days("fri-mon"), Some(vec![Mon, Fri, Sat, Sun]));
        assert_eq!(parse_work_days("someday"), None);
        assert_eq!(parse_work_days(""), None);
    }

    #[test]
    fn settings_are_checked() {
        let mut cfg = Config::default();
        assert_eq!(Settings::from_config(&cfg).0, Settings::default());
        cfg.plugins.insert(
            "team".into(),
            serde_json::json!({ "capacity": "32h", "day_hours": 7.5, "work_days": "mon-thu" }),
        );
        let (s, e) = Settings::from_config(&cfg);
        assert!(e.is_none(), "{e:?}");
        assert_eq!(s.capacity_hours(), 32.0);
        assert_eq!(s.days().len(), 4);
        cfg.plugins
            .insert("team".into(), serde_json::json!({ "capacity": "lots" }));
        assert!(Settings::from_config(&cfg).1.is_some());
    }
}
