//! The deadline timeline (the `timeline` plugin): open tasks as bars from their start or
//! scheduled date to their due date, around a centre date. The `timeline` block and the
//! Deadlines view both use this; the UI only draws what it returns.
//!
//! A `timeline` block takes Tasks query lines (filters, `sort by`, `group by` for lanes) plus
//! its own options:
//!
//! ```text
//! window 3 days before, 3 weeks after
//! bar from earliest | start | scheduled
//! show done | show scheduled | show recurrences | hide dependencies | show critical path
//! layout graph
//! later chips 8 | hide later
//! layout calendar | span day | 3 days | 5 days | week | month | list
//! hide events | hide late
//! ```

use crate::config::Config;
use crate::events;
use crate::index::Index;
use crate::taskquery::{self, TaskOut};
use crate::tasks::{Priority, StatusType, next_date};
use chrono::{Duration, NaiveDate};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::LazyLock;

/// `[plugins.timeline]` in `.ox/config.toml`. Keys the UI uses (drag, arrows…) live in the same
/// table and are ignored here.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Days shown before the note's date (or today).
    pub days_before: u32,
    /// Days shown after it.
    pub days_after: u32,
    /// Due within this many days: "soon".
    pub soon_days: u32,
    /// Due within this many days: "this week".
    pub week_days: u32,
    /// Chips for tasks due after the window.
    pub later_chips: u32,
    /// Where bars start: "earliest" (of start and scheduled), "start" or "scheduled".
    pub bar_from: String,
    /// Query lines added to every timeline (e.g. `path does not include Archive`).
    pub query: String,
    // The calendar (P25).
    /// The heading in daily notes under which a task's leading time counts and new events go;
    /// empty: the whole note.
    pub planner_heading: String,
    /// How long something without an end takes, in minutes.
    pub event_minutes: u32,
    /// Where event notes go, and what they are made from.
    pub events_folder: String,
    pub event_template: String,
    /// The note that lists repeating events.
    pub repeating_note: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            days_before: 3,
            days_after: 21,
            soon_days: 3,
            week_days: 7,
            later_chips: 8,
            bar_from: "earliest".into(),
            query: String::new(),
            planner_heading: "Day planner".into(),
            event_minutes: 30,
            events_folder: "Events".into(),
            event_template: String::new(),
            repeating_note: String::new(),
        }
    }
}

impl Settings {
    /// The plugin's settings from the configuration, with an error if they do not parse.
    pub fn from_config(cfg: &Config) -> (Settings, Option<String>) {
        match cfg.plugins.get("timeline") {
            None => (Settings::default(), None),
            Some(v) => match serde_json::from_value(v.clone()) {
                Ok(s) => (s, None),
                Err(e) => (
                    Settings::default(),
                    Some(format!("[plugins.timeline] in .ox/config.toml: {e}")),
                ),
            },
        }
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarFrom {
    #[default]
    Earliest,
    Start,
    Scheduled,
}

impl BarFrom {
    fn parse(s: &str) -> Option<BarFrom> {
        match s.trim() {
            "earliest" | "" => Some(BarFrom::Earliest),
            "start" => Some(BarFrom::Start),
            "scheduled" => Some(BarFrom::Scheduled),
            _ => None,
        }
    }
}

/// Options for one timeline: the plugin settings, then the block's own lines.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Options {
    pub before: i64,
    pub after: i64,
    pub bar_from: BarFrom,
    pub show_done: bool,
    pub show_scheduled: bool,
    pub show_recurrences: bool,
    pub show_dependencies: bool,
    /// Mark the critical path (P20): its bars and arrows.
    pub show_critical: bool,
    /// "timeline", "graph" (the block draws its tasks as a dependency graph, `tasks.graph`) or
    /// "calendar" (`calendar.query`).
    pub layout: String,
    /// The calendar's span: "day", "3", "5", "week", "month" or "list".
    pub span: String,
    pub show_events: bool,
    /// Calendars from elsewhere: whether they are shown, and those left out, by ID or name in
    /// lower case.
    pub show_calendars: bool,
    pub hide_calendars: Vec<String>,
    /// Late tasks and those due soon, under today in the calendar.
    pub show_late: bool,
    pub later_chips: usize,
    pub soon_days: i64,
    pub week_days: i64,
}

impl Options {
    pub fn from_settings(s: &Settings) -> Options {
        Options {
            before: s.days_before as i64,
            after: s.days_after as i64,
            bar_from: BarFrom::parse(&s.bar_from).unwrap_or_default(),
            show_done: false,
            show_scheduled: false,
            show_recurrences: false,
            show_dependencies: true,
            show_critical: false,
            layout: "timeline".into(),
            span: "day".into(),
            show_events: true,
            show_calendars: true,
            hide_calendars: vec![],
            show_late: true,
            later_chips: s.later_chips as usize,
            soon_days: s.soon_days as i64,
            week_days: s.week_days as i64,
        }
    }
}

fn days(n: &str, unit: Option<&str>) -> i64 {
    let n: i64 = n.parse().unwrap_or(0);
    match unit.unwrap_or("d") {
        u if u.starts_with('w') => n * 7,
        _ => n,
    }
}

/// Split a block's source into timeline options and the Tasks query lines that remain.
pub fn parse_options(source: &str, opts: &mut Options) -> (String, Vec<String>) {
    static WINDOW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^window(?:\s+(\d+)\s*(d|days?|w|weeks?)?\s+before)?\s*,?(?:\s*(\d+)\s*(d|days?|w|weeks?)?\s+after)?$").unwrap()
    });
    static CHIPS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^later chips\s+(\d+)$").unwrap());
    let mut query = Vec::new();
    let mut errors = Vec::new();
    for raw in source.lines() {
        let line = raw.trim();
        let low = line.to_lowercase();
        if low.starts_with("window") && !low.starts_with("window ") && low != "window" {
            query.push(raw.to_string());
            continue;
        }
        if low.starts_with("window") {
            match WINDOW.captures(&low) {
                Some(c) if c.get(1).is_some() || c.get(3).is_some() => {
                    if let Some(n) = c.get(1) {
                        opts.before = days(n.as_str(), c.get(2).map(|m| m.as_str()));
                    }
                    if let Some(n) = c.get(3) {
                        opts.after = days(n.as_str(), c.get(4).map(|m| m.as_str()));
                    }
                    if opts.before + opts.after > 3660 {
                        errors.push(format!("{line}: the window is limited to ten years"));
                    }
                }
                _ => errors.push(format!(
                    "{line}: expected e.g. \"window 3 days before, 3 weeks after\""
                )),
            }
            continue;
        }
        if let Some(rest) = low.strip_prefix("bar from ") {
            match BarFrom::parse(rest) {
                Some(b) => opts.bar_from = b,
                None => errors.push(format!("{line}: expected start, scheduled or earliest")),
            }
            continue;
        }
        match low.as_str() {
            "show done" | "show completed" => opts.show_done = true,
            "show scheduled" => opts.show_scheduled = true,
            "show recurrences" => opts.show_recurrences = true,
            "show dependencies" => opts.show_dependencies = true,
            "hide dependencies" => opts.show_dependencies = false,
            "show critical path" => opts.show_critical = true,
            "hide critical path" => opts.show_critical = false,
            "layout graph" => opts.layout = "graph".into(),
            "layout calendar" => opts.layout = "calendar".into(),
            "show events" => opts.show_events = true,
            "hide events" => opts.show_events = false,
            "show calendars" => opts.show_calendars = true,
            "hide calendars" => opts.show_calendars = false,
            l if l.starts_with("hide calendar ") => opts
                .hide_calendars
                .push(l["hide calendar ".len()..].trim().to_string()),
            "show late" => opts.show_late = true,
            "hide late" => opts.show_late = false,
            "span day" | "span 1 day" => opts.span = "day".into(),
            "span 3 days" => opts.span = "3".into(),
            "span 5 days" => opts.span = "5".into(),
            "span week" | "span 7 days" => opts.span = "week".into(),
            "span month" => opts.span = "month".into(),
            "span list" => opts.span = "list".into(),
            l if l.starts_with("span ") => errors.push(format!(
                "{line}: expected day, 3 days, 5 days, week, month or list"
            )),
            "layout timeline" => opts.layout = "timeline".into(),
            "hide later" => opts.later_chips = 0,
            _ => {
                if let Some(c) = CHIPS.captures(&low) {
                    opts.later_chips = c[1].parse().unwrap_or(0);
                } else {
                    query.push(raw.to_string());
                }
            }
        }
    }
    (query.join("\n"), errors)
}

#[derive(Serialize, Clone, Debug)]
pub struct Row {
    /// `path:line`, unique per task.
    pub key: String,
    pub path: String,
    pub line: u32,
    pub raw: String,
    pub description: String,
    pub status: String,
    pub status_type: StatusType,
    pub heading: Option<String>,
    pub priority: Priority,
    pub tags: Vec<String>,
    pub start: Option<NaiveDate>,
    pub scheduled: Option<NaiveDate>,
    /// Those two as written when counted from another date (`due-2d`).
    pub start_rule: Option<String>,
    pub scheduled_rule: Option<String>,
    pub due: Option<NaiveDate>,
    pub done: Option<NaiveDate>,
    pub recurrence: Option<String>,
    /// `[remind:: …]`, for the task editor.
    pub remind: Option<String>,
    /// The bar: from its start (or scheduled) date to its due date. A scheduled-only task is a
    /// point on its scheduled date.
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub scheduled_only: bool,
    /// Days from the reference date to the due (or scheduled) date; negative when late.
    pub days_left: i64,
    /// "over", "today", "soon", "week", "later", or "done".
    pub level: &'static str,
    /// For finished tasks: days finished after the due date (negative: early).
    pub done_late: Option<i64>,
    /// Next dates of a recurring task inside the window.
    pub occurrences: Vec<NaiveDate>,
    pub id: Option<String>,
    pub depends_on: Vec<String>,
    /// Open tasks this one waits for (their descriptions).
    pub blocked_by: Vec<String>,
    /// On a critical path (P20).
    pub critical: bool,
    /// For a card on a Kanban board: the column it is in.
    pub board_lane: Option<String>,
    /// Who it is for, by the names the roster gives them.
    pub assignees: Vec<String>,
    /// The estimate as written, and in hours.
    pub estimate: Option<String>,
    pub hours: Option<f64>,
    /// A task from a source: the source, and the item's ID and link. Its key is
    /// `source:id`, and it has no line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<taskquery::ItemOut>,
    /// The time its line begins with, and the day that is for (P25).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<events::TaskTime>,
}

#[derive(Serialize, Debug)]
pub struct Lane {
    pub name: String,
    pub rows: Vec<Row>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Edge {
    /// Row key of the task that must finish first.
    pub from: String,
    /// Row key of the task that waits.
    pub to: String,
    /// The waiting task starts before the other is due.
    pub conflict: bool,
    /// On a critical path (P20).
    pub critical: bool,
}

#[derive(Serialize, Debug)]
pub struct Output {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub today: NaiveDate,
    /// The date levels and "days left" count from: the note's date in a block, else today.
    pub reference: NaiveDate,
    pub lanes: Vec<Lane>,
    /// Open tasks due after the window (blocks only), soonest first.
    pub later: Vec<Row>,
    pub later_total: usize,
    pub edges: Vec<Edge>,
    pub total: usize,
    pub errors: Vec<String>,
    pub options: Options,
    /// What each layer has in the window, shown or not, so a view can say when one is empty.
    pub layers: Layers,
    /// The sources of tasks from outside the vault, for a view's toggles (P14).
    pub sources: Vec<SourceInfo>,
    /// The calendars from elsewhere, for the same (P25).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub calendars: Vec<CalendarInfo>,
    /// For the calendar: the events of these days, and the open tasks that are late or due soon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<events::Item>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub late: Vec<Row>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub soon: Vec<Row>,
}

/// A calendar from elsewhere, as a view's toggles list it.
#[derive(Serialize, Clone, Debug)]
pub struct CalendarInfo {
    pub id: String,
    pub name: String,
    pub color: String,
}

/// A source a view can show: its name, its title and how many tasks it has.
#[derive(Serialize, Debug, PartialEq)]
pub struct SourceInfo {
    pub name: String,
    pub title: String,
    pub tasks: usize,
    /// Its iterations (sprints), drawn as bands behind the bars.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub iterations: Vec<crate::sources::Iteration>,
}

/// Counts for the layers a timeline can show: finished and scheduled-only tasks, tasks with
/// next dates in the window, and dependency arrows between the tasks shown.
#[derive(Serialize, Debug, Default, PartialEq, Eq)]
pub struct Layers {
    pub done: usize,
    pub scheduled: usize,
    pub recurrences: usize,
    pub dependencies: usize,
    /// Tasks on a critical path.
    pub critical: usize,
    pub events: usize,
    pub late: usize,
}

pub struct Ctx<'a> {
    pub today: NaiveDate,
    /// The note the block is in.
    pub query_path: Option<&'a str>,
    /// That note's date (daily note or frontmatter `date`).
    pub this_date: Option<NaiveDate>,
    pub cfg: &'a Config,
    /// An explicit range (the Deadlines view). Without one the window is centred on
    /// `this_date` (or today) and tasks due after it become "later" chips.
    pub range: Option<(NaiveDate, NaiveDate)>,
    /// The roster and the team's settings (None: the defaults).
    pub team: Option<&'a crate::team::Team>,
    /// For the calendar: with events, times, and tasks that are late or due soon.
    pub calendar: bool,
}

pub(crate) fn level(n: i64, o: &Options) -> &'static str {
    if n < 0 {
        "over"
    } else if n == 0 {
        "today"
    } else if n <= o.soon_days {
        "soon"
    } else if n <= o.week_days {
        "week"
    } else {
        "later"
    }
}

/// Dates of a recurring task after `first`, up to `end` (at most 60).
fn occurrences(rule: &str, first: NaiveDate, end: NaiveDate) -> Vec<NaiveDate> {
    if rule.to_lowercase().contains("when done") {
        return vec![];
    }
    let mut out = Vec::new();
    let mut d = first;
    while out.len() < 60 {
        match next_date(rule, d) {
            Some(n) if n > d && n <= end => {
                out.push(n);
                d = n;
            }
            _ => break,
        }
    }
    out
}

fn row(
    t: &TaskOut,
    o: &Options,
    reference: NaiveDate,
    time: Option<events::TaskTime>,
) -> Option<Row> {
    let task = &t.task;
    let done = t.status_type == StatusType::Done;
    let (from, to, scheduled_only) = match (task.due, task.scheduled) {
        (Some(due), _) => {
            let starts = match o.bar_from {
                BarFrom::Earliest => [task.start, task.scheduled].into_iter().flatten().min(),
                BarFrom::Start => task.start,
                BarFrom::Scheduled => task.scheduled,
            };
            (starts.unwrap_or(due).min(due), due, false)
        }
        (None, Some(s)) if o.show_scheduled && !done => (s, s, true),
        // Planned in a daily note, with a time and no date of its own.
        (None, _) if time.is_some() => {
            let d = time.as_ref().map(|t| t.date)?;
            (d, d, true)
        }
        _ => return None,
    };
    let days_left = (to - reference).num_days();
    Some(Row {
        key: match (&t.source, &t.item) {
            (Some(s), Some(i)) => format!("{s}:{}", i.id),
            _ => format!("{}:{}", t.path, t.line),
        },
        path: t.path.clone(),
        line: t.line,
        raw: t.raw.clone(),
        description: task.description.clone(),
        status: t.status.clone(),
        status_type: t.status_type,
        heading: t.heading.clone(),
        board_lane: None,
        priority: task.priority,
        tags: task.tags.clone(),
        start: task.start,
        scheduled: task.scheduled,
        start_rule: task.start_rule.clone(),
        scheduled_rule: task.scheduled_rule.clone(),
        due: task.due,
        done: task.done,
        recurrence: task.recurrence.clone(),
        remind: task.remind.clone(),
        from,
        to,
        scheduled_only,
        days_left,
        level: if done {
            "done"
        } else if scheduled_only {
            "later"
        } else {
            level(days_left, o)
        },
        done_late: match (done, task.done, task.due) {
            (true, Some(d), Some(due)) => Some((d - due).num_days()),
            _ => None,
        },
        occurrences: vec![],
        id: task.id.clone(),
        depends_on: task.depends_on.clone(),
        blocked_by: vec![],
        critical: false,
        assignees: task.assignees.clone(),
        estimate: task.estimate.clone(),
        hours: t.hours,
        source: t.source.clone(),
        item: t.item.clone(),
        time,
    })
}

/// Build a timeline from a block's source (or the view's filter lines).
/// Whether a note is a Kanban board (frontmatter `kanban-plugin`).
pub fn is_board(index: &Index, path: &str) -> bool {
    index
        .files
        .get(path)
        .and_then(|e| e.note.as_ref())
        .and_then(|n| n.frontmatter.as_ref())
        .is_some_and(|fm| fm.get("kanban-plugin").is_some())
}

/// The time a task's line begins with, and its day, where that counts (events.rs).
fn planned(index: &Index, cfg: &Config, s: &Settings, t: &TaskOut) -> Option<events::TaskTime> {
    // Cheap for the many tasks that begin with a word.
    if !t.task.description.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let note = index.files.get(&t.path)?.note.as_deref()?;
    let item = note.items.iter().find(|i| i.line == t.line)?;
    let daily = crate::daily::date_of(&cfg.daily, &t.path);
    events::planned(item, &t.task, daily, s)
}

pub fn run(index: &Index, source: &str, ctx: &Ctx) -> Output {
    let (settings, settings_error) = Settings::from_config(ctx.cfg);
    let mut opts = Options::from_settings(&settings);
    // The shared lines first, so a block's own options win.
    let (shared_query, shared_errors) = parse_options(&settings.query, &mut opts);
    let (block_query, block_errors) = parse_options(source, &mut opts);
    let mut errors: Vec<String> = settings_error.into_iter().collect();
    errors.extend(
        shared_errors
            .into_iter()
            .map(|e| format!("[plugins.timeline] query: {e}")),
    );
    errors.extend(block_errors);
    let centre = ctx.this_date.unwrap_or(ctx.today);
    let (from, to, reference) = match ctx.range {
        Some((a, b)) => (a.min(b), a.max(b), ctx.today),
        None => (
            centre - Duration::days(opts.before),
            centre + Duration::days(opts.after),
            centre,
        ),
    };
    let mut out = Output {
        from,
        to,
        today: ctx.today,
        reference,
        lanes: vec![],
        later: vec![],
        later_total: 0,
        edges: vec![],
        total: 0,
        errors,
        options: opts.clone(),
        layers: Layers::default(),
        sources: index
            .sources
            .values()
            .map(|s| SourceInfo {
                name: s.name.clone(),
                title: s.title.clone(),
                tasks: s.tasks.len(),
                iterations: s.iterations.clone(),
            })
            .collect(),
        calendars: index
            .calendars
            .iter()
            .map(|c| CalendarInfo {
                id: c.id.clone(),
                name: c.name().to_string(),
                color: c.color().to_string(),
            })
            .collect(),
        events: None,
        late: vec![],
        soon: vec![],
    };
    if !out.errors.is_empty() {
        return out;
    }
    let query = [shared_query.as_str(), block_query.as_str()]
        .into_iter()
        .filter(|q| !q.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let tq = taskquery::run(
        index,
        &query,
        &taskquery::Ctx {
            today: ctx.today,
            query_path: ctx.query_path,
            this_date: ctx.this_date,
            cfg: &ctx.cfg.tasks,
            team: ctx.team,
        },
    );
    if !tq.errors.is_empty() {
        out.errors = tq.errors;
        return out;
    }

    // Who blocks whom, and the critical path, over the whole vault.
    let deps = crate::taskgraph::build(index, &ctx.cfg.tasks);

    let in_window = |a: NaiveDate, b: NaiveDate| b >= from && a <= to;
    let all_layers = Options {
        show_scheduled: true,
        ..opts.clone()
    };
    let mut later: Vec<Row> = Vec::new();
    let mut seen_later: std::collections::HashSet<String> = Default::default();
    let mut seen_late: std::collections::HashSet<String> = Default::default();
    for g in &tq.groups {
        let mut rows: Vec<Row> = Vec::new();
        for t in &g.tasks {
            if matches!(t.status_type, StatusType::Cancelled | StatusType::NonTask) {
                continue;
            }
            // Every row a layer could add is made, to be counted; those whose layer is off go below.
            let time = (ctx.calendar && t.source.is_none())
                .then(|| planned(index, ctx.cfg, &settings, t))
                .flatten();
            let Some(mut r) = row(t, &all_layers, reference, time) else {
                continue;
            };
            let done = r.status_type == StatusType::Done;
            let next_dates: Vec<NaiveDate> = match r.recurrence.as_deref() {
                Some(rule) if !done => occurrences(rule, r.to, to)
                    .into_iter()
                    .filter(|d| *d >= from)
                    .collect(),
                _ => vec![],
            };
            let recurs = !next_dates.is_empty();
            if opts.show_recurrences {
                r.occurrences = next_dates;
            }
            if r.source.is_none()
                && let Some(i) = deps.node(&r.key)
            {
                r.blocked_by = deps
                    .waiting_for(i)
                    .into_iter()
                    .map(|p| deps.nodes[p].task.description.clone())
                    .collect();
                r.critical = deps.is_critical(i);
            }
            if is_board(index, &r.path) {
                r.board_lane = r.heading.clone();
            }
            if ctx.calendar && !done && in_window(ctx.today, ctx.today) {
                let late = r.due.is_some_and(|d| d < ctx.today)
                    || r.scheduled.is_some_and(|d| d < ctx.today)
                        && r.due.is_none_or(|d| d != ctx.today);
                let soon = r
                    .due
                    .is_some_and(|d| d > ctx.today && (d - ctx.today).num_days() <= opts.soon_days);
                if (late || soon) && seen_late.insert(r.key.clone()) {
                    out.layers.late += 1;
                    if opts.show_late {
                        if late { &mut out.late } else { &mut out.soon }.push(r.clone());
                    }
                }
            }
            // The calendar shows a task on each of its days.
            let on_a_day = ctx.calendar
                && [r.scheduled, r.time.as_ref().map(|t| t.date)]
                    .into_iter()
                    .flatten()
                    .any(|d| in_window(d, d));
            let keep = if on_a_day && !done {
                true
            } else if done {
                in_window(r.from, r.to) || r.done.is_some_and(|d| in_window(d, d))
            } else if ctx.range.is_none() {
                // A block: everything due up to the window's end, however late (as in the
                // daily-note script), and chips for what comes after.
                if r.to > to && !r.scheduled_only {
                    if seen_later.insert(r.key.clone()) {
                        later.push(r);
                    }
                    continue;
                }
                r.scheduled_only && in_window(r.from, r.to) || !r.scheduled_only
            } else {
                // The view: what touches the range, counting days late up to today.
                let late_to = if r.to < ctx.today && !r.scheduled_only {
                    ctx.today
                } else {
                    r.to
                };
                in_window(r.from, late_to)
            };
            // The view also shows a task whose next dates fall in the range.
            let by_next_dates = !keep && recurs && ctx.range.is_some();
            if !keep && !by_next_dates {
                continue;
            }
            if done {
                out.layers.done += 1;
            }
            if r.scheduled_only && r.time.is_none() {
                out.layers.scheduled += 1;
            }
            if recurs {
                out.layers.recurrences += 1;
            }
            if (done && !opts.show_done)
                || (r.scheduled_only && !opts.show_scheduled && r.time.is_none())
                || (by_next_dates && !opts.show_recurrences)
            {
                continue;
            }
            rows.push(r);
        }
        if rows.is_empty() {
            continue;
        }
        rows.sort_by(|a, b| {
            a.to.cmp(&b.to)
                .then(b.priority.cmp(&a.priority))
                .then(a.from.cmp(&b.from))
                .then(a.description.cmp(&b.description))
        });
        out.lanes.push(Lane {
            name: g
                .names
                .iter()
                .filter(|n| !n.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(" › "),
            rows,
        });
    }
    let first = |r: &Row| [r.scheduled, r.due].into_iter().flatten().min();
    out.late.sort_by_key(|r| (first(r), r.description.clone()));
    out.soon.sort_by_key(|r| (r.due, r.description.clone()));
    if ctx.calendar {
        let mut all = events::list(index, ctx.cfg, from, to);
        all.retain(|e| {
            e.calendar.as_ref().is_none_or(|c| {
                opts.show_calendars
                    && !opts
                        .hide_calendars
                        .iter()
                        .any(|h| *h == c.id || *h == c.name.to_lowercase())
            })
        });
        let plain: Vec<taskquery::Plain> = all
            .iter()
            .map(|e| taskquery::Plain {
                path: &e.path,
                line: e.line,
                heading: index
                    .files
                    .get(&e.path)
                    .and_then(|f| f.note.as_deref())
                    .and_then(|n| crate::sections::around(n, e.line))
                    .map(|s| s.title.clone()),
                description: &e.title,
                tags: &e.tags,
            })
            .collect();
        let keep = taskquery::keeps(
            index,
            &query,
            &taskquery::Ctx {
                today: ctx.today,
                query_path: ctx.query_path,
                this_date: ctx.this_date,
                cfg: &ctx.cfg.tasks,
                team: ctx.team,
            },
            &plain,
        );
        let kept: Vec<events::Item> = all
            .into_iter()
            .zip(keep)
            .filter_map(|(e, k)| k.then_some(e))
            .collect();
        out.layers.events = kept.len();
        out.events = Some(if opts.show_events { kept } else { vec![] });
    }
    later.sort_by(|a, b| a.to.cmp(&b.to).then(a.description.cmp(&b.description)));
    out.later_total = later.len();
    later.truncate(opts.later_chips);
    out.later = later;

    // Dependency edges between rows that are shown.
    let mut by_key: HashMap<&str, &Row> = HashMap::new();
    for l in &out.lanes {
        for r in &l.rows {
            by_key.entry(r.key.as_str()).or_insert(r);
        }
    }
    let mut edges = Vec::new();
    let mut critical: std::collections::HashSet<&str> = Default::default();
    for l in &out.lanes {
        for r in &l.rows {
            if r.critical {
                critical.insert(r.key.as_str());
            }
            let Some(i) = (r.source.is_none()).then(|| deps.node(&r.key)).flatten() else {
                continue;
            };
            for &p in &deps.before[i] {
                let Some(b) = by_key.get(deps.nodes[p].key.as_str()) else {
                    continue;
                };
                let e = Edge {
                    from: b.key.clone(),
                    to: r.key.clone(),
                    conflict: b.status_type != StatusType::Done && r.from <= b.to,
                    critical: deps.critical_edge(p, i),
                };
                if !edges.contains(&e) {
                    edges.push(e);
                }
            }
        }
    }
    out.layers.dependencies = edges.len();
    out.layers.critical = critical.len();
    if !opts.show_critical {
        for l in &mut out.lanes {
            for r in &mut l.rows {
                r.critical = false;
            }
        }
        for e in &mut edges {
            e.critical = false;
        }
    }
    out.edges = edges;
    let mut keys: Vec<&str> = out
        .lanes
        .iter()
        .flat_map(|l| l.rows.iter().map(|r| r.key.as_str()))
        .collect();
    keys.sort_unstable();
    keys.dedup();
    out.total = keys.len();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{FileEntry, parse_file};

    fn index(files: &[(&str, &str)]) -> Index {
        let mut idx = Index::default();
        for (p, t) in files {
            idx.insert(FileEntry::new(p.to_string(), 0, 0, None, parse_file(p, t)));
        }
        idx
    }
    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn cfg() -> Config {
        let mut c = Config::default();
        c.tasks.format = "dataview".into();
        c
    }

    fn vault() -> Index {
        index(&[
            (
                "Projects/Grant.md",
                "# Grant\n\
                 - [ ] Draft aims #work  [start:: 2026-11-16]  [due:: 2026-11-25]  [id:: aims]\n\
                 - [ ] Budget #work  [scheduled:: 2026-11-24]  [due:: 2026-12-02]  [dependsOn:: aims]  [id:: budget]\n\
                 - [ ] Review #work  [start:: 2026-12-03]  [due:: 2026-12-09]  [dependsOn:: budget]\n\
                 - [ ] Submit #work  [due:: 2027-01-20]\n\
                 - [x] Audit #work  [start:: 2026-11-12]  [due:: 2026-11-20]  [completion:: 2026-11-22]\n\
                 - [-] Dropped  [due:: 2026-11-28]\n",
            ),
            (
                "Daily/2026-11-20.md",
                "- [ ] Passport photos #admin  [due:: 2026-11-10]\n\
                 - [/] Movers #home  [due:: 2026-11-27]  [priority:: high]\n\
                 - [ ] Rent #admin  [due:: 2026-12-01]  [repeat:: every month on the 1st]\n\
                 - [ ] Call insurer  [scheduled:: 2026-11-30]\n\
                 - [ ] Inverted  [start:: 2026-12-05]  [due:: 2026-12-01]\n",
            ),
            ("Projects/Chores.md", "- [ ] dishes  [due:: 2026-11-28]\n"),
        ])
    }

    fn run_at(
        idx: &Index,
        src: &str,
        this: Option<&str>,
        range: Option<(&str, &str)>,
        c: &Config,
    ) -> Output {
        run(
            idx,
            src,
            &Ctx {
                today: d("2026-11-27"),
                query_path: Some("Daily/2026-11-27.md"),
                this_date: this.map(d),
                cfg: c,
                range: range.map(|(a, b)| (d(a), d(b))),
                team: None,
                calendar: false,
            },
        )
    }

    fn names(o: &Output) -> Vec<String> {
        o.lanes
            .iter()
            .flat_map(|l| {
                l.rows
                    .iter()
                    .map(|r| r.description.split(" #").next().unwrap().to_string())
            })
            .collect()
    }

    #[test]
    fn options_split_from_the_query() {
        let mut o = Options::from_settings(&Settings::default());
        let (q, e) = parse_options(
            "not done\nwindow 1 week before, 2 weeks after\nbar from start\nshow done\nlater chips 3\npath does not include Kanban\nhide dependencies",
            &mut o,
        );
        assert!(e.is_empty(), "{e:?}");
        assert_eq!(q, "not done\npath does not include Kanban");
        assert_eq!(
            (
                o.before,
                o.after,
                o.bar_from,
                o.show_done,
                o.later_chips,
                o.show_dependencies
            ),
            (7, 14, BarFrom::Start, true, 3, false)
        );
        let (_, e) = parse_options("window 5 days after", &mut o);
        assert!(e.is_empty() && o.after == 5 && o.before == 7);
        let (_, e) = parse_options("window soon\nbar from yesterday", &mut o);
        assert_eq!(e.len(), 2, "{e:?}");
    }

    #[test]
    fn block_lists_open_tasks_due_in_its_window() {
        let idx = vault();
        let c = cfg();
        let o = run_at(
            &idx,
            "path does not include Projects/Chores.md",
            Some("2026-11-27"),
            None,
            &c,
        );
        assert!(o.errors.is_empty(), "{:?}", o.errors);
        assert_eq!((o.from, o.to), (d("2026-11-24"), d("2026-12-18")));
        // Open tasks due by the window's end, by due date; done, cancelled and undated left out.
        assert_eq!(
            names(&o),
            [
                "Passport photos",
                "Draft aims",
                "Movers",
                "Inverted",
                "Rent",
                "Budget",
                "Review"
            ]
        );
        let rows: Vec<&Row> = o.lanes.iter().flat_map(|l| &l.rows).collect();
        let by = |n: &str| *rows.iter().find(|r| r.description.starts_with(n)).unwrap();
        assert_eq!(
            (by("Passport").level, by("Passport").days_left),
            ("over", -17)
        );
        assert_eq!(by("Movers").level, "today");
        assert_eq!((by("Budget").level, by("Budget").days_left), ("week", 5));
        assert_eq!(by("Rent").level, "week");
        assert_eq!(by("Review").level, "later");
        // Bars start at the earliest of start and scheduled, never after the due date.
        assert_eq!(
            (by("Budget").from, by("Budget").to),
            (d("2026-11-24"), d("2026-12-02"))
        );
        assert_eq!(by("Inverted").from, d("2026-12-01"));
        // Later chips, and dependencies.
        assert_eq!(
            o.later
                .iter()
                .map(|r| r.description.as_str())
                .collect::<Vec<_>>(),
            ["Submit #work"]
        );
        assert_eq!(o.later_total, 1);
        assert_eq!(by("Budget").blocked_by, ["Draft aims #work"]);
        assert!(by("Draft aims").blocked_by.is_empty());
        assert_eq!(o.edges.len(), 2);
        assert!(o.edges.iter().any(|e| e.from == "Projects/Grant.md:1"
            && e.to == "Projects/Grant.md:2"
            && e.conflict));
        assert!(o.edges.iter().any(|e| e.from == "Projects/Grant.md:2"
            && e.to == "Projects/Grant.md:3"
            && !e.conflict));
        // The chores board is excluded by the query line, not by the timeline.
        let all = run_at(&idx, "", Some("2026-11-27"), None, &c);
        assert!(names(&all).contains(&"dishes".to_string()));
    }

    #[test]
    fn levels_count_from_the_notes_date() {
        let idx = vault();
        let c = cfg();
        let o = run_at(&idx, "", Some("2026-11-20"), None, &c);
        let movers = o
            .lanes
            .iter()
            .flat_map(|l| &l.rows)
            .find(|r| r.description.starts_with("Movers"))
            .unwrap();
        assert_eq!((movers.days_left, movers.level), (7, "week"));
        assert_eq!(o.reference, d("2026-11-20"));
    }

    #[test]
    fn view_layers_and_lanes() {
        let idx = vault();
        let mut c = cfg();
        c.plugins.insert(
            "timeline".into(),
            serde_json::json!({ "query": "path does not include Chores", "enabled": true }),
        );
        let o = run_at(
            &idx,
            "show done\nshow scheduled\nshow recurrences\ngroup by filename",
            None,
            Some(("2026-11-16", "2027-02-28")),
            &c,
        );
        assert!(o.errors.is_empty(), "{:?}", o.errors);
        assert_eq!(
            o.lanes.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(),
            ["2026-11-20", "Grant"]
        );
        let rows: Vec<&Row> = o.lanes.iter().flat_map(|l| &l.rows).collect();
        let by = |n: &str| rows.iter().find(|r| r.description.starts_with(n)).copied();
        // Finished in the range, with how late; scheduled-only as a point; the far deadline is
        // a row, not a chip; overdue tasks stay while their lateness reaches into the range.
        let audit = by("Audit").unwrap();
        assert_eq!((audit.level, audit.done_late), ("done", Some(2)));
        let insurer = by("Call insurer").unwrap();
        assert!(insurer.scheduled_only && insurer.from == d("2026-11-30"));
        assert!(by("Submit").is_some() && o.later.is_empty());
        assert!(by("Passport").is_some());
        assert!(by("dishes").is_none());
        assert_eq!(
            by("Rent").unwrap().occurrences,
            [d("2027-01-01"), d("2027-02-01")]
        );
        // A range entirely in the future drops old overdue work.
        let o = run_at(&idx, "", None, Some(("2026-12-20", "2027-01-31")), &c);
        assert_eq!(names(&o), ["Submit"]);
    }

    #[test]
    fn layers_are_hidden_unless_shown_and_counted_either_way() {
        let idx = vault();
        let mut c = cfg();
        c.plugins.insert(
            "timeline".into(),
            serde_json::json!({ "query": "path does not include Chores", "enabled": true }),
        );
        let range = Some(("2026-11-16", "2027-02-28"));
        let shown = run_at(
            &idx,
            "show done\nshow scheduled\nshow recurrences",
            None,
            range,
            &c,
        );
        let hidden = run_at(&idx, "hide dependencies", None, range, &c);
        // Finished (Audit), scheduled only (Call insurer), recurring (Rent), and the two arrows
        // aims → budget → review.
        // The chain is also the critical path of its group.
        let want = Layers {
            done: 1,
            scheduled: 1,
            recurrences: 1,
            dependencies: 2,
            critical: 3,
            ..Default::default()
        };
        assert_eq!((&shown.layers, &hidden.layers), (&want, &want));
        // Marked only when asked for.
        let rows = |o: &Output| {
            o.lanes
                .iter()
                .flat_map(|l| &l.rows)
                .filter(|r| r.critical)
                .count()
        };
        assert_eq!(rows(&shown), 0);
        let marked = run_at(&idx, "show critical path", None, range, &c);
        assert_eq!(rows(&marked), 3);
        assert_eq!(marked.edges.iter().filter(|e| e.critical).count(), 2);
        // A block can ask to be drawn as a graph.
        assert_eq!(
            run_at(&idx, "layout graph", None, range, &c).options.layout,
            "graph"
        );
        let (a, b) = (names(&shown), names(&hidden));
        assert!(a.iter().any(|n| n == "Audit") && a.iter().any(|n| n == "Call insurer"));
        assert!(
            !b.iter().any(|n| n == "Audit" || n == "Call insurer"),
            "finished and scheduled-only tasks need their layers: {b:?}"
        );
        let rent = |o: &Output| {
            o.lanes
                .iter()
                .flat_map(|l| &l.rows)
                .find(|r| r.description.starts_with("Rent"))
                .map(|r| r.occurrences.len())
        };
        assert_eq!((rent(&shown), rent(&hidden)), (Some(2), Some(0)));
        // A block shows finished tasks only when asked to, too.
        let block = |src: &str| names(&run_at(&idx, src, Some("2026-11-21"), None, &c));
        assert!(!block("").iter().any(|n| n == "Audit"));
        assert!(block("show done").iter().any(|n| n == "Audit"));
    }

    #[test]
    fn bad_settings_are_reported() {
        let mut c = cfg();
        c.plugins.insert(
            "timeline".into(),
            serde_json::json!({ "days_after": "lots" }),
        );
        let o = run_at(&vault(), "", None, None, &c);
        assert_eq!(o.errors.len(), 1);
        assert!(o.errors[0].contains("plugins.timeline"), "{:?}", o.errors);
    }

    #[test]
    fn the_calendar_has_times_events_and_what_is_late() {
        let mut cfg = Config::default();
        cfg.daily.folder = "Daily".into();
        let idx = index(&[
            (
                "Daily/2027-01-12.md",
                "- [ ] 08:00 not in the planner\n\n## Day planner\n- [ ] 09:00 - 10:30 Write\n- [ ] 11:00 Call 📅 2027-01-20\n- Dentist #health [startTime:: 14:00]\n",
            ),
            (
                "A.md",
                "- [ ] 10am Plan ⏳ 2027-01-13 📅 2027-01-15\n- [ ] 12:00 no day\n- [ ] late 📅 2027-01-05\n- [ ] slipped ⏳ 2027-01-08\n- [ ] soon 📅 2027-01-14\n- [ ] far 📅 2027-03-01\n- [x] 09:30 done ⏳ 2027-01-12 ✅ 2027-01-12\n",
            ),
        ]);
        let run_c = |source: &str| {
            run(
                &idx,
                source,
                &Ctx {
                    today: "2027-01-12".parse().unwrap(),
                    query_path: None,
                    this_date: None,
                    cfg: &cfg,
                    range: Some(("2027-01-12".parse().unwrap(), "2027-01-13".parse().unwrap())),
                    team: None,
                    calendar: true,
                },
            )
        };
        let out = run_c("not done");
        let timed: Vec<String> = out.lanes[0]
            .rows
            .iter()
            .filter_map(|r| r.time.as_ref())
            .map(|t| format!("{} {} {:?} {}", t.date, t.start, t.end, t.title))
            .collect();
        assert_eq!(timed.len(), 3, "{timed:?}");
        assert!(
            timed.contains(&"2027-01-12 09:00 Some(\"10:30\") Write".to_string()),
            "{timed:?}"
        );
        assert!(
            timed.contains(&"2027-01-12 11:00 None Call".to_string()),
            "{timed:?}"
        );
        assert!(
            timed.contains(&"2027-01-13 10:00 None Plan".to_string()),
            "{timed:?}"
        );
        let names = |v: &[Row]| v.iter().map(|r| r.description.clone()).collect::<Vec<_>>();
        assert_eq!(names(&out.late), ["late", "slipped"]);
        assert_eq!(names(&out.soon), ["soon", "10am Plan"]);
        assert_eq!(out.events.as_ref().unwrap().len(), 1);
        // Filters on text, tags and paths hold for events; the rest leave them alone.
        let events = |q: &str| run_c(q).events.unwrap().len();
        assert_eq!(events("tags include health"), 1);
        assert_eq!(events("tags include work"), 0);
        assert_eq!(events("path includes A.md"), 0);
        assert_eq!(events("priority is high"), 1);
        assert_eq!(
            events("(priority is high) AND (description includes nothing)"),
            0
        );
        assert_eq!(events("NOT (tags include health)"), 0);
        assert_eq!(events("(tags include work) OR (priority is high)"), 1);
        assert_eq!(events("hide events"), 0);
        assert!(run_c("hide late").late.is_empty());
        let o = run_c("layout calendar\nspan 3 days").options;
        assert_eq!((o.layout.as_str(), o.span.as_str()), ("calendar", "3"));
        assert_eq!(run_c("span fortnight").errors.len(), 1);
    }
}
