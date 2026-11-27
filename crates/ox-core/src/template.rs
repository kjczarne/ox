//! Templates: `{{title}}`, `{{date}}`, `{{time}}`, with optional Moment.js formats
//! (`{{date:dddd, MMMM Do}}`) and date arithmetic (`{{date+1d}}`, `{{date-2w:YYYY-MM-DD}}`).
//! Unknown placeholders (and Templater's `<% … %>`) are left as they are.

use crate::dates;
use chrono::{NaiveDate, NaiveDateTime};
use regex::{Captures, Regex};
use std::sync::LazyLock;

pub struct Ctx<'a> {
    pub title: &'a str,
    /// The note's date: today for ordinary notes, the day for daily notes.
    pub date: NaiveDate,
    pub now: NaiveDateTime,
    pub date_format: &'a str,
    pub time_format: &'a str,
}

static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\{\{\s*(date|time|title)\s*(?:([+-])\s*(\d+)\s*([dwmy]))?\s*(?::([^}]*))?\}\}")
        .unwrap()
});

pub fn render(text: &str, ctx: &Ctx) -> String {
    PLACEHOLDER
        .replace_all(text, |c: &Captures| {
            let name = c[1].to_ascii_lowercase();
            let fmt = c
                .get(5)
                .map(|m| m.as_str().trim())
                .filter(|s| !s.is_empty());
            let mut date = ctx.date;
            if let (Some(sign), Some(n), Some(unit)) = (c.get(2), c.get(3), c.get(4)) {
                let n: i64 = n.as_str().parse().unwrap_or(0);
                let n = if sign.as_str() == "-" { -n } else { n };
                date = dates::add_offset(
                    date,
                    n,
                    unit.as_str().chars().next().unwrap().to_ascii_lowercase(),
                )
                .unwrap_or(date);
            }
            let dt = date.and_time(ctx.now.time());
            match name.as_str() {
                "title" => ctx.title.to_string(),
                "date" => dates::format(dt, fmt.unwrap_or(ctx.date_format)),
                "time" => dates::format(dt, fmt.unwrap_or(ctx.time_format)),
                _ => c[0].to_string(),
            }
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let ctx = Ctx {
            title: "2026-11-26",
            date,
            now: date.and_hms_opt(9, 30, 0).unwrap(),
            date_format: "YYYY-MM-DD",
            time_format: "HH:mm",
        };
        let t = "---\ndate: {{date}}\n---\n# {{title}}\n{{time}} {{date:dddd}} {{date+1d}} {{date - 1w:MM/DD}} {{ DATE+1m:YYYY-MM }} {{other}} <% tp.x %>";
        assert_eq!(
            render(t, &ctx),
            "---\ndate: 2026-11-26\n---\n# 2026-11-26\n09:30 Thursday 2026-11-27 11/19 2026-12 {{other}} <% tp.x %>"
        );
    }
}
