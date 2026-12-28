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
//!
//! A template with `ox-template: jinja` in its frontmatter is rendered by MiniJinja instead,
//! with conditions, loops, includes and lookups into the vault (see `jinja.rs`).

use crate::dates;
use crate::jinja;
use chrono::{NaiveDate, NaiveDateTime};
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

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

/// Something a Jinja template asks the person using it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Question {
    /// What its answer goes back under, in [`Inputs::answers`].
    pub key: String,
    /// `prompt`, `choose` (one of `options`) or `clipboard` (the editor reads the clipboard).
    pub kind: &'static str,
    pub question: String,
    pub default: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

/// What the editor knows when a person uses a template.
#[derive(Deserialize, Default, Clone, Debug)]
pub struct Inputs {
    /// Answers to questions, by key.
    #[serde(default)]
    pub answers: HashMap<String, String>,
    pub selection: Option<String>,
    /// The clipboard's text, once a template has asked for it.
    pub clipboard: Option<String>,
    /// More variables for Jinja templates (`ref`, the reference of a literature note).
    #[serde(skip)]
    pub extra: HashMap<String, serde_json::Value>,
}

#[derive(Serialize, Debug)]
pub struct Output {
    /// `plain` (placeholders; the editor fills in the interactive ones) or `jinja`.
    pub engine: &'static str,
    /// The text, unless there are questions to answer first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Where the cursor goes (Jinja templates), in UTF-16 code units into `text`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<Question>,
}

/// Render a template with the engine it asks for: MiniJinja when its frontmatter says
/// `ox-template: jinja`, placeholders otherwise. `name` is its path (for errors); `lookup`
/// gives a Jinja template the vault.
pub fn render_with(
    name: &str,
    text: &str,
    ctx: &Ctx,
    inputs: &Inputs,
    lookup: impl Fn() -> Arc<dyn jinja::Lookup>,
) -> Result<Output, String> {
    if jinja::opts_in(text) {
        return jinja::render(name, text, ctx, inputs, lookup());
    }
    let mut out = render(text, ctx);
    if MEETINGS.is_match(&out) {
        let events = lookup().events(ctx.date);
        out = MEETINGS
            .replace_all(&out, |c: &Captures| {
                let level = c.get(1).and_then(|m| m.as_str().parse().ok()).unwrap_or(2);
                meetings(&events, level)
            })
            .into_owned();
        out = drop_nothing(&out);
    }
    Ok(Output {
        engine: "plain",
        text: Some(out),
        cursor: None,
        questions: vec![],
    })
}

/// `{{meetings}}`, or `{{meetings:3}}` for headings of level 3 (P25).
pub(crate) static MEETINGS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\{\{\s*meetings\s*(?::\s*(\d)\s*)?\}\}").unwrap());

/// What stands for no meetings, until `drop_nothing` takes its line out.
const NOTHING: &str = "\u{E000}ox-nothing\u{E000}";

/// A heading for each of the day's meetings: its events with a time that want notes.
pub(crate) fn meetings(events: &[serde_json::Value], level: usize) -> String {
    let heads: Vec<String> = events
        .iter()
        .filter(|e| e["all_day"] == false && e["notes"] == true)
        .map(|e| crate::events::heading(level, e["title"].as_str().unwrap_or("")))
        .collect();
    if heads.is_empty() {
        NOTHING.to_string()
    } else {
        heads.join("\n\n")
    }
}

/// On a day without meetings, `{{meetings}}` goes with its line, and one of the blank lines
/// around it.
pub(crate) fn drop_nothing(text: &str) -> String {
    if !text.contains(NOTHING) {
        return text.to_string();
    }
    let mut out: Vec<&str> = vec![];
    let mut dropped = false;
    for l in text.split('\n') {
        if l.contains(NOTHING) && l.replace(NOTHING, "").trim().is_empty() {
            dropped = true;
            continue;
        }
        if std::mem::take(&mut dropped)
            && l.trim().is_empty()
            && out.last().is_none_or(|p| p.trim().is_empty())
        {
            continue;
        }
        out.push(l);
    }
    out.join("\n").replace(NOTHING, "")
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
            "filename" => crate::index::strip_markdown_ext(file).to_string(),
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

/// A plain template's interactive placeholders filled in without the editor (for agents): a
/// `{{prompt:Question|default}}` by its answer (keyed by the question), else its default when
/// `defaults`, else it is asked; `{{clipboard}}` by the answer keyed `clipboard` (asked the
/// same way); `{{selection}}` and `{{cursor}}` by nothing. Returns the text, or the questions
/// to answer first.
pub fn fill_interactive(
    text: &str,
    answers: &HashMap<String, String>,
    defaults: bool,
) -> Result<String, Vec<Question>> {
    let mut asked: Vec<Question> = vec![];
    let mut ask = |q: Question| {
        if !asked.iter().any(|x| x.key == q.key) {
            asked.push(q);
        }
    };
    let out = INTERACTIVE.replace_all(text, |c: &Captures| {
        let what = c[1].to_ascii_lowercase();
        match what.as_str() {
            "prompt" => {
                let question = c
                    .get(2)
                    .map(|m| m.as_str().trim())
                    .unwrap_or("")
                    .to_string();
                let default = c
                    .get(3)
                    .map(|m| m.as_str().trim())
                    .unwrap_or("")
                    .to_string();
                if let Some(a) = answers.get(&question) {
                    return a.clone();
                }
                if !defaults {
                    ask(Question {
                        key: question.clone(),
                        kind: "prompt",
                        question,
                        default: default.clone(),
                        options: vec![],
                    });
                }
                default
            }
            "clipboard" => {
                if let Some(a) = answers.get("clipboard") {
                    return a.clone();
                }
                if !defaults {
                    ask(Question {
                        key: "clipboard".into(),
                        kind: "clipboard",
                        question: String::new(),
                        default: String::new(),
                        options: vec![],
                    });
                }
                String::new()
            }
            _ => String::new(),
        }
    });
    if asked.is_empty() {
        Ok(out.into_owned())
    } else {
        Err(asked)
    }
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

    #[test]
    fn interactive_placeholders_filled_without_the_editor() {
        let t = "A {{cursor}} B {{prompt:Who?|nobody}} C {{prompt: Why? }} D {{selection}} {{clipboard}}";
        // Unanswered: asked, once each, with their defaults.
        let q = fill_interactive(t, &HashMap::new(), false).unwrap_err();
        assert_eq!(
            q.iter()
                .map(|q| (q.key.as_str(), q.kind, q.default.as_str()))
                .collect::<Vec<_>>(),
            [
                ("Who?", "prompt", "nobody"),
                ("Why?", "prompt", ""),
                ("clipboard", "clipboard", "")
            ]
        );
        // Answered by key, the rest by their defaults.
        let answers: HashMap<String, String> = [("Why?".to_string(), "Because".to_string())].into();
        assert_eq!(
            fill_interactive(t, &answers, true).unwrap(),
            "A  B nobody C Because D  "
        );
        let all: HashMap<String, String> = [
            ("Who?".to_string(), "Ana".to_string()),
            ("Why?".to_string(), "So".to_string()),
            ("clipboard".to_string(), "pasted".to_string()),
        ]
        .into();
        assert_eq!(
            fill_interactive(t, &all, false).unwrap(),
            "A  B Ana C So D  pasted"
        );
    }

    #[test]
    fn a_day_without_meetings_loses_the_line() {
        let none = meetings(&[], 2);
        let d = |t: &str| drop_nothing(&t.replace("MM", &none));
        assert_eq!(d("# T\n\nMM\n\n## Log\n"), "# T\n\n## Log\n");
        assert_eq!(d("# T\nMM\n## Log\n"), "# T\n## Log\n");
        assert_eq!(d("Today: MM."), "Today: .");
    }
}
