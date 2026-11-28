//! Templates: `{{title}}`, `{{date}}`, `{{time}}`, with optional Moment.js formats
//! (`{{date:dddd, MMMM Do}}`) and date arithmetic (`{{date+1d}}`, `{{date-2w:YYYY-MM-DD}}`);
//! `{{yesterday}}` and `{{tomorrow}}` (as in Periodic Notes); `{{folder}}`, `{{path}}` and
//! `{{filename}}` of the new note.
//!
//! Interactive placeholders are filled in by the editor when a person inserts a template:
//! `{{cursor}}` (where the cursor goes), `{{selection}}`, `{{clipboard}}` and
//! `{{prompt:Question}}` or `{{prompt:Question|default}}`. When Ox renders a template on its
//! own (a new daily note), the cursor marker is removed, a prompt takes its default and the
//! others are left empty.
//!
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
    /// The new note's vault path ("" when not known).
    pub path: &'a str,
    /// Leave the interactive placeholders for the editor to fill in.
    pub interactive: bool,
}

static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\{\{\s*(date|time|title|yesterday|tomorrow|folder|path|filename)\s*(?:([+-])\s*(\d+)\s*([dwmy]))?\s*(?::([^}]*))?\}\}",
    )
    .unwrap()
});

static INTERACTIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\{\{\s*(cursor|selection|clipboard|prompt)\s*(?::([^}|]*)(?:\|([^}]*))?)?\}\}")
        .unwrap()
});

pub fn render(text: &str, ctx: &Ctx) -> String {
    let out = PLACEHOLDER.replace_all(text, |c: &Captures| {
        let name = c[1].to_ascii_lowercase();
        let fmt = c
            .get(5)
            .map(|m| m.as_str().trim())
            .filter(|s| !s.is_empty());
        let mut date = ctx.date;
        match name.as_str() {
            "yesterday" => date = date.pred_opt().unwrap_or(date),
            "tomorrow" => date = date.succ_opt().unwrap_or(date),
            _ => {}
        }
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
        let file = ctx.path.rsplit('/').next().unwrap_or("");
        match name.as_str() {
            "title" => ctx.title.to_string(),
            "date" | "yesterday" | "tomorrow" => dates::format(dt, fmt.unwrap_or(ctx.date_format)),
            "time" => dates::format(dt, fmt.unwrap_or(ctx.time_format)),
            "folder" => ctx
                .path
                .rsplit_once('/')
                .map(|(f, _)| f)
                .unwrap_or("")
                .to_string(),
            "path" => ctx.path.to_string(),
            "filename" => file.strip_suffix(".md").unwrap_or(file).to_string(),
            _ => c[0].to_string(),
        }
    });
    if ctx.interactive {
        return out.into_owned();
    }
    INTERACTIVE
        .replace_all(&out, |c: &Captures| {
            if c[1].eq_ignore_ascii_case("prompt") {
                c.get(3)
                    .map(|m| m.as_str().trim().to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            }
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(interactive: bool) -> Ctx<'static> {
        let date = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        Ctx {
            title: "2026-11-26",
            date,
            now: date.and_hms_opt(9, 30, 0).unwrap(),
            date_format: "YYYY-MM-DD",
            time_format: "HH:mm",
            path: "Daily/2026-11-26.md",
            interactive,
        }
    }

    #[test]
    fn placeholders() {
        let t = "---\ndate: {{date}}\n---\n# {{title}}\n{{time}} {{date:dddd}} {{date+1d}} {{date - 1w:MM/DD}} {{ DATE+1m:YYYY-MM }} {{other}} <% tp.x %>";
        assert_eq!(
            render(t, &ctx(false)),
            "---\ndate: 2026-11-26\n---\n# 2026-11-26\n09:30 Thursday 2026-11-27 11/19 2026-12 {{other}} <% tp.x %>"
        );
    }

    #[test]
    fn neighbours_and_paths() {
        let t = "[[{{yesterday}}]] [[{{tomorrow:YYYY-MM-DD}}]] {{folder}} {{path}} {{filename}}";
        assert_eq!(
            render(t, &ctx(false)),
            "[[2026-11-25]] [[2026-11-27]] Daily Daily/2026-11-26.md 2026-11-26"
        );
    }

    #[test]
    fn interactive_placeholders() {
        let t =
            "A {{cursor}} B {{prompt:Who?|nobody}} C {{prompt:Why?}} D {{selection}} {{clipboard}}";
        assert_eq!(render(t, &ctx(true)), t);
        assert_eq!(render(t, &ctx(false)), "A  B nobody C  D  ");
    }
}
