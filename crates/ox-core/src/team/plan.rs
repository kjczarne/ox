//! Each person's capacity, load and forecast (P14, 3.5): pure functions of the tasks,
//! the roster and the dates, so they are tested with fixed days.
//!
//! - **Capacity:** a person's weekly hours spread over the work days; none on days away.
//! - **Load:** each open task's hours (its estimate, else the default) spread evenly over the
//!   work days from its start to its end (its due date, else its iteration's end); a late task
//!   puts them on today; a task with no end counts in the backlog; a shared task splits its
//!   hours between its people.
//! - **Forecast:** a person's open tasks by priority, then urgency, then due date, filling each
//!   day's capacity from today; a task waits for its start date and for the tasks it depends
//!   on. The day its hours run out is its forecast finish; after its due date, it is at risk.

use super::{Team, is_work_day, parse_hours};
use crate::people::Member;
use crate::taskquery::TaskOut;
use chrono::{Datelike, Duration, NaiveDate};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// How far ahead a forecast looks for capacity.
const HORIZON_DAYS: i64 = 3 * 366;

/// A task as load and forecast see it.
#[derive(Debug, Clone)]
pub struct Work {
    /// `path:line`, or `source:id` for a task from a source.
    pub key: String,
    pub task: TaskOut,
    /// Who it counts for, by the roster's names.
    pub people: Vec<String>,
    /// Its whole estimate in hours, or the default.
    pub hours: f64,
    pub estimated: bool,
}

impl Work {
    pub fn new(team: &Team, task: TaskOut, people: Vec<String>) -> Work {
        let estimate = task.hours.or_else(|| {
            task.task
                .estimate
                .as_deref()
                .and_then(|e| parse_hours(e, team.settings.day_hours))
        });
        Work {
            key: key_of(&task),
            hours: estimate.unwrap_or_else(|| team.settings.default_hours()),
            estimated: estimate.is_some(),
            people,
            task,
        }
    }

    /// Each person's part.
    fn share(&self) -> f64 {
        self.hours / self.people.len().max(1) as f64
    }

    fn due(&self) -> Option<NaiveDate> {
        self.task.task.due
    }

    /// When it ends: its due date, else its iteration's last day.
    fn end(&self) -> Option<NaiveDate> {
        self.task.task.due.or_else(|| {
            self.task
                .item
                .as_ref()
                .and_then(|i| i.iteration.as_ref().map(|i| i.end))
        })
    }

    /// When it starts: its start date, else its scheduled date.
    fn start(&self) -> Option<NaiveDate> {
        self.task.task.start.or(self.task.task.scheduled)
    }
}

pub fn key_of(t: &TaskOut) -> String {
    match (&t.source, &t.item) {
        (Some(s), Some(i)) => format!("{s}:{}", i.id),
        _ => format!("{}:{}", t.path, t.line),
    }
}

/// Someone's hours a week and days away; the team's default for anyone not in the roster.
#[derive(Debug, Clone)]
pub struct Person {
    pub name: String,
    pub team: String,
    pub week_hours: f64,
    pub away: Vec<(NaiveDate, NaiveDate)>,
}

impl Person {
    pub fn of(team: &Team, m: &Member) -> Person {
        Person {
            name: m.name.clone(),
            team: m.team.clone(),
            week_hours: parse_hours(&m.capacity, team.settings.day_hours)
                .unwrap_or_else(|| team.settings.capacity_hours()),
            away: m.away.clone(),
        }
    }

    pub fn named(team: &Team, name: &str) -> Person {
        match team.roster.find(name) {
            Some(m) => Person::of(team, m),
            None => Person {
                name: name.to_string(),
                team: String::new(),
                week_hours: team.settings.capacity_hours(),
                away: vec![],
            },
        }
    }

    /// Their hours on a day.
    pub fn capacity(&self, team: &Team, day: NaiveDate) -> f64 {
        let days = team.settings.days();
        if !is_work_day(day, &days) || self.away.iter().any(|(a, b)| *a <= day && day <= *b) {
            return 0.0;
        }
        self.week_hours / days.len().max(1) as f64
    }
}

/// The days a task's hours are spread over, for its load: the work days from its start (never
/// before today) to its end. A late task: today. No end: none (the backlog).
fn spread_days(team: &Team, w: &Work, today: NaiveDate) -> Option<Vec<NaiveDate>> {
    let end = w.end()?;
    if end < today {
        return Some(vec![today]);
    }
    let start = w.start().map_or(today, |s| s.max(today)).min(end);
    let days = team.settings.days();
    let mut out = vec![];
    let mut d = start;
    while d <= end && out.len() < 3700 {
        if is_work_day(d, &days) {
            out.push(d);
        }
        d += Duration::days(1);
    }
    if out.is_empty() {
        // Only days off between them: on its start.
        out.push(start);
    }
    Some(out)
}

/// A column of the load: a week, or an iteration.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Column {
    pub title: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

/// Weeks from the Monday of `from`'s week.
pub fn weeks(from: NaiveDate, n: usize) -> Vec<Column> {
    let monday = from - Duration::days(from.weekday().num_days_from_monday() as i64);
    (0..n.clamp(1, 104))
        .map(|i| {
            let start = monday + Duration::weeks(i as i64);
            Column {
                title: format!("{}", start.format("%b %-d")),
                start,
                end: start + Duration::days(6),
            }
        })
        .collect()
}

/// One person's (or nobody's) cell in a column.
#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct Cell {
    pub capacity: f64,
    pub load: f64,
    /// Tasks counted here without an estimate (with the default).
    pub unestimated: usize,
    /// The keys of the tasks with hours here.
    pub tasks: Vec<String>,
}

#[derive(Serialize, Debug, Clone)]
pub struct Row {
    pub name: String,
    pub team: String,
    pub me: bool,
    pub cells: Vec<Cell>,
    /// Hours of tasks with no end, and their keys.
    pub backlog: f64,
    pub backlog_tasks: Vec<String>,
}

#[derive(Serialize, Debug, Clone)]
pub struct Load {
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
    /// Tasks in scope that nobody has, by column (no capacity).
    pub unassigned: Row,
}

fn round(h: f64) -> f64 {
    (h * 100.0).round() / 100.0
}

/// Each person's load in each column; `people` in order, and the tasks in scope (nobody's
/// tasks in the unassigned row).
pub fn load(
    team: &Team,
    people: &[Person],
    work: &[Work],
    columns: &[Column],
    today: NaiveDate,
) -> Load {
    let mut rows: Vec<Row> = people
        .iter()
        .map(|p| Row {
            name: p.name.clone(),
            team: p.team.clone(),
            me: !team.roster.me.is_empty() && p.name.eq_ignore_ascii_case(&team.roster.me),
            cells: columns
                .iter()
                .map(|c| {
                    // From today: the days gone are not there to plan in (and load never
                    // falls on them).
                    let mut cap = 0.0;
                    let mut d = c.start.max(today);
                    while d <= c.end {
                        cap += p.capacity(team, d);
                        d += Duration::days(1);
                    }
                    Cell {
                        capacity: round(cap),
                        ..Default::default()
                    }
                })
                .collect(),
            backlog: 0.0,
            backlog_tasks: vec![],
        })
        .collect();
    let mut nobody = Row {
        name: String::new(),
        team: String::new(),
        me: false,
        cells: vec![Cell::default(); columns.len()],
        backlog: 0.0,
        backlog_tasks: vec![],
    };
    for w in work {
        let days = spread_days(team, w, today);
        let targets: Vec<usize> = w
            .people
            .iter()
            .filter_map(|n| rows.iter().position(|r| r.name.eq_ignore_ascii_case(n)))
            .collect();
        let add = |row: &mut Row, hours: f64| match &days {
            None => {
                row.backlog += hours;
                row.backlog_tasks.push(w.key.clone());
            }
            Some(days) => {
                let per_day = hours / days.len() as f64;
                for (ci, c) in columns.iter().enumerate() {
                    let n = days
                        .iter()
                        .filter(|d| c.start <= **d && **d <= c.end)
                        .count();
                    if n == 0 {
                        continue;
                    }
                    let cell = &mut row.cells[ci];
                    cell.load += per_day * n as f64;
                    if !w.estimated {
                        cell.unestimated += 1;
                    }
                    cell.tasks.push(w.key.clone());
                }
            }
        };
        if w.people.is_empty() {
            add(&mut nobody, w.hours);
        } else {
            for i in targets {
                add(&mut rows[i], w.share());
            }
        }
    }
    for r in rows.iter_mut().chain(std::iter::once(&mut nobody)) {
        r.backlog = round(r.backlog);
        for c in &mut r.cells {
            c.load = round(c.load);
        }
    }
    Load {
        columns: columns.to_vec(),
        rows,
        unassigned: nobody,
    }
}

/// A task in someone's forecast.
#[derive(Serialize, Debug, Clone)]
pub struct Forecast {
    pub key: String,
    pub task: TaskOut,
    /// Their part of it, in hours.
    pub hours: f64,
    pub estimated: bool,
    /// The day its hours run out (None: not within the horizon, or waiting forever).
    pub finish: Option<NaiveDate>,
    /// Its forecast finish is after its due date (or there is none, and it has a due date).
    pub at_risk: bool,
    /// The keys of tasks in the forecast it waits for, whoever has them.
    pub waits_for: Vec<String>,
    /// Those tasks, with whose they are (P20).
    pub waits_on: Vec<WaitOn>,
    /// Why it may not be planned: "in a loop", or "waits for an unplanned task".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
}

/// A task a forecast task waits for, and the people it is for.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct WaitOn {
    pub key: String,
    pub people: Vec<String>,
}

/// The order a person's tasks are worked in: priority (highest first), then urgency, then due
/// date (none last), then where they are.
pub fn rank(work: &mut [&Work]) {
    work.sort_by(|a, b| {
        b.task
            .task
            .priority
            .cmp(&a.task.task.priority)
            .then(
                b.task
                    .urgency
                    .partial_cmp(&a.task.urgency)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
            .then(match (a.due(), b.due()) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
            .then(a.key.cmp(&b.key))
    });
}

/// What a task waits for in a forecast.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Wait {
    /// A task in the forecast: its finish.
    Work(usize),
    /// A task nobody in the forecast has: the day after its due date.
    Until(NaiveDate),
}

/// What each task waits for, and why one may never be planned. With the dependency graph,
/// across everyone's tasks and the vault's unassigned ones (P20); without it, by IDs among the
/// tasks someone in `people` has.
fn waits(
    work: &[Work],
    people: &[Person],
    deps: Option<&crate::taskgraph::TaskGraph>,
) -> (Vec<Vec<Wait>>, Vec<Option<&'static str>>) {
    let planned = |w: &Work| {
        w.people
            .iter()
            .any(|n| people.iter().any(|p| p.name.eq_ignore_ascii_case(n)))
    };
    let by_key: HashMap<&str, usize> = work
        .iter()
        .enumerate()
        .map(|(i, w)| (w.key.as_str(), i))
        .collect();
    let mut out = vec![vec![]; work.len()];
    let mut notes = vec![None; work.len()];
    for (i, w) in work.iter().enumerate() {
        match deps.and_then(|g| g.node(&w.key).map(|n| (g, n))) {
            Some((g, n)) => {
                if g.in_loop(n) {
                    notes[i] = Some("in a loop");
                    continue;
                }
                for &p in &g.before[n] {
                    let pre = &g.nodes[p];
                    if !pre.open() {
                        continue;
                    }
                    match by_key.get(pre.key.as_str()) {
                        Some(&j) if j != i && planned(&work[j]) => out[i].push(Wait::Work(j)),
                        _ => match pre.end() {
                            Some(d) => out[i].push(Wait::Until(d)),
                            None => notes[i] = Some("waits for an unplanned task"),
                        },
                    }
                }
            }
            None if deps.is_none() => {
                for d in &w.task.task.depends_on {
                    for (j, o) in work.iter().enumerate() {
                        if j != i && planned(o) && o.task.task.id.as_deref() == Some(d.as_str()) {
                            out[i].push(Wait::Work(j));
                        }
                    }
                }
            }
            None => {}
        }
    }
    (out, notes)
}

/// A person's tasks in the order they would be worked, each with the day it would be done.
/// Only their own tasks are planned, and dependencies among them followed.
pub fn forecast(team: &Team, person: &Person, work: &[Work], today: NaiveDate) -> Vec<Forecast> {
    forecast_all(team, std::slice::from_ref(person), work, None, today)
        .pop()
        .unwrap_or_default()
}

/// Everyone's forecast at once (P20), one list for each person, in their order: each works
/// their own tasks by rank, day by day, and a task waits for its start date and for everything
/// it depends on, whoever has it. A shared task is done when its last part is.
pub fn forecast_all(
    team: &Team,
    people: &[Person],
    work: &[Work],
    deps: Option<&crate::taskgraph::TaskGraph>,
    today: NaiveDate,
) -> Vec<Vec<Forecast>> {
    let (waits, notes) = waits(work, people, deps);
    let has = |w: &Work, p: &Person| w.people.iter().any(|n| n.eq_ignore_ascii_case(&p.name));
    // Each person's queue, ranked.
    let queues: Vec<Vec<usize>> = people
        .iter()
        .map(|p| {
            let mut mine: Vec<&Work> = work.iter().filter(|w| has(w, p)).collect();
            rank(&mut mine);
            mine.iter()
                .map(|w| {
                    work.iter()
                        .position(|x| std::ptr::eq(x, *w))
                        .expect("from work")
                })
                .collect()
        })
        .collect();
    // Each part (task, person) still to do, and when each is done.
    let mut left: HashMap<(usize, usize), f64> = HashMap::new();
    for (pi, q) in queues.iter().enumerate() {
        for &i in q {
            left.insert((i, pi), work[i].share());
        }
    }
    let mut part_done: HashMap<(usize, usize), NaiveDate> = HashMap::new();
    let mut done: Vec<Option<NaiveDate>> = vec![None; work.len()];
    let parts: Vec<usize> = (0..work.len())
        .map(|i| queues.iter().filter(|q| q.contains(&i)).count())
        .collect();
    let mut open = left.len();
    let mut day = today;
    let last = today + Duration::days(HORIZON_DAYS);
    while open > 0 && day <= last {
        for (pi, person) in people.iter().enumerate() {
            let mut cap = person.capacity(team, day);
            loop {
                let ready = queues[pi].iter().copied().find(|&i| {
                    !part_done.contains_key(&(i, pi))
                        && notes[i] != Some("in a loop")
                        && work[i].start().is_none_or(|s| s <= day)
                        && waits[i].iter().all(|w| match *w {
                            Wait::Work(j) => done[j].is_some_and(|f| f <= day),
                            Wait::Until(d) => d < day,
                        })
                });
                let Some(i) = ready else { break };
                let l = left.get_mut(&(i, pi)).expect("a part");
                if *l > 1e-9 {
                    if cap <= 1e-9 {
                        break;
                    }
                    let take = cap.min(*l);
                    *l -= take;
                    cap -= take;
                }
                if *l <= 1e-9 {
                    part_done.insert((i, pi), day);
                    open -= 1;
                    let finished = (0..people.len())
                        .filter(|&q| part_done.contains_key(&(i, q)))
                        .count();
                    if finished == parts[i] {
                        done[i] = Some(day);
                    }
                }
            }
        }
        day += Duration::days(1);
    }
    queues
        .iter()
        .enumerate()
        .map(|(pi, q)| {
            q.iter()
                .map(|&i| {
                    let w = &work[i];
                    let finish = part_done.get(&(i, pi)).copied();
                    let on: Vec<usize> = waits[i]
                        .iter()
                        .filter_map(|x| match x {
                            Wait::Work(j) => Some(*j),
                            Wait::Until(_) => None,
                        })
                        .collect();
                    Forecast {
                        key: w.key.clone(),
                        task: w.task.clone(),
                        hours: round(w.share()),
                        estimated: w.estimated,
                        finish,
                        at_risk: match (finish, w.due()) {
                            (Some(f), Some(d)) => f > d,
                            (None, Some(_)) => true,
                            _ => notes[i] == Some("in a loop"),
                        },
                        waits_for: on.iter().map(|&j| work[j].key.clone()).collect(),
                        waits_on: on
                            .iter()
                            .map(|&j| WaitOn {
                                key: work[j].key.clone(),
                                people: work[j].people.clone(),
                            })
                            .collect(),
                        note: notes[i],
                    }
                })
                .collect()
        })
        .collect()
}

/// Each person's free hours in the week of `day`: capacity less load (for the assign picker).
pub fn free_hours(
    team: &Team,
    people: &[Person],
    work: &[Work],
    day: NaiveDate,
) -> BTreeMap<String, f64> {
    let cols = weeks(day, 1);
    let l = load(team, people, work, &cols, day);
    l.rows
        .into_iter()
        .map(|r| {
            let c = &r.cells[0];
            (r.name, round(c.capacity - c.load))
        })
        .collect()
}

/// What the Team tab plans over: the people of a team (everyone, with anyone else tasks name,
/// when `team` is empty), their open tasks from notes and sources, the tasks of `my_work` as
/// mine, and the sources' tasks that nobody has. With `source`, only that source's tasks.
pub fn scope(
    v: &crate::vault::Vault,
    team_name: &str,
    source: Option<&str>,
    today: NaiveDate,
) -> (Vec<Person>, Vec<Work>) {
    let team = v.team();
    let cfg = v.config();
    let idx = v.index();
    let ctx = crate::taskquery::Ctx {
        today,
        query_path: None,
        this_date: None,
        cfg: &cfg.tasks,
        team: Some(&team),
    };
    let flat = |o: crate::taskquery::Output| {
        o.groups
            .into_iter()
            .flat_map(|g| g.tasks)
            .collect::<Vec<_>>()
    };
    let mut tasks = flat(crate::taskquery::run_over(&idx, "not done", &ctx, true));
    if let Some(src) = source {
        tasks.retain(|t| t.source.as_deref() == Some(src));
    }
    let me = team.roster.me.clone();
    let mine: std::collections::HashSet<String> =
        if team.settings.my_work.trim().is_empty() || me.is_empty() {
            Default::default()
        } else {
            flat(crate::taskquery::run(
                &idx,
                &format!("not done\n{}", team.settings.my_work),
                &ctx,
            ))
            .iter()
            .map(key_of)
            .collect()
        };
    let everyone = team_name.trim().is_empty();
    let mut people: Vec<Person> = team
        .roster
        .team(team_name)
        .into_iter()
        .map(|m| Person::of(&team, m))
        .collect();
    let mut work = vec![];
    for t in tasks {
        let key = key_of(&t);
        let mut names: Vec<String> = t.task.assignees.clone();
        if names.is_empty() && mine.contains(&key) {
            names.push(me.clone());
        }
        if names.is_empty() {
            // Nobody's: the sources' (a note's own todo list is not the team's).
            if t.source.is_some() {
                work.push(Work::new(&team, t, vec![]));
            }
            continue;
        }
        if everyone {
            for n in &names {
                if !people.iter().any(|p| p.name.eq_ignore_ascii_case(n)) {
                    people.push(Person::named(&team, n));
                }
            }
        }
        let names: Vec<String> = names
            .into_iter()
            .filter(|n| people.iter().any(|p| p.name.eq_ignore_ascii_case(n)))
            .collect();
        if !names.is_empty() {
            work.push(Work::new(&team, t, names));
        }
    }
    // Grouped by team, in the order teams first appear; then as the roster has them.
    let teams = team.roster.teams();
    let rank = |p: &Person| {
        teams
            .iter()
            .position(|t| t.eq_ignore_ascii_case(&p.team))
            .unwrap_or(teams.len())
    };
    people.sort_by_key(|p| rank(p));
    (people, work)
}

/// The iterations of a source from `from` on (the one under way first), as columns.
pub fn iteration_columns(
    v: &crate::vault::Vault,
    source: &str,
    from: NaiveDate,
    n: usize,
) -> Vec<Column> {
    v.index()
        .sources
        .get(source)
        .map(|t| {
            t.iterations
                .iter()
                .filter(|i| i.end >= from)
                .take(n.max(1))
                .map(|i| Column {
                    title: i.title.clone(),
                    start: i.start,
                    end: i.end,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::Roster;
    use crate::tasks::{Priority, StatusType, Task};
    use crate::team::Settings;

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn team() -> Team {
        let cfg: crate::config::Config = toml::from_str(
            r#"
[people."Ann"]
capacity = "20h"
team = "Apps"
away = ["2026-12-24..2026-12-31"]
[people."Bo"]
team = "Apps"
[plugins.team]
capacity = "30h"
default_estimate = "2h"
"#,
        )
        .unwrap();
        Team {
            roster: Roster::from_config(&cfg),
            settings: Settings::from_config(&cfg).0,
        }
    }

    struct T {
        name: &'static str,
        estimate: Option<&'static str>,
        due: Option<&'static str>,
        start: Option<&'static str>,
        priority: Priority,
        id: Option<&'static str>,
        depends: &'static [&'static str],
    }

    const T0: T = T {
        name: "",
        estimate: None,
        due: None,
        start: None,
        priority: Priority::None,
        id: None,
        depends: &[],
    };

    fn work(team: &Team, t: T, people: &[&str], today: NaiveDate) -> Work {
        let task = Task {
            description: t.name.to_string(),
            estimate: t.estimate.map(str::to_string),
            due: t.due.map(day),
            start: t.start.map(day),
            priority: t.priority,
            id: t.id.map(str::to_string),
            depends_on: t.depends.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        let out = TaskOut {
            path: "Plan.md".into(),
            line: t
                .name
                .bytes()
                .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)),
            raw: String::new(),
            status: " ".into(),
            status_type: StatusType::Todo,
            status_name: "Todo".into(),
            urgency: crate::tasks::urgency(&task, today),
            task,
            heading: None,
            children: vec![],
            hours: None,
            source: None,
            item: None,
        };
        Work::new(team, out, people.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn the_scope_is_a_teams_people_my_work_and_nobodys_items() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::create_dir_all(root.join(".ox")).unwrap();
        std::fs::write(
            root.join(".ox/config.toml"),
            "[people.\"Ann\"]\nteam = \"Apps\"\naliases = [\"ann-gh\"]\n[people.\"Bo\"]\nteam = \"Ops\"\n[plugins.team]\nmy_work = \"path includes Boards\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("Boards")).unwrap();
        std::fs::write(
            root.join("Plan.md"),
            "- [ ] Ann's [assignee:: Ann] [estimate:: 3h]\n- [ ] Bo's [assignee:: Bo]\n- [ ] Both [assignees:: Ann, Bo]\n- [ ] A stranger's [assignee:: Cy]\n- [ ] Nobody's own todo\n- [x] Done [assignee:: Ann]\n",
        )
        .unwrap();
        std::fs::write(root.join("Boards/Work.md"), "- [ ] On my board\n").unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(root)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .output()
                .unwrap()
        };
        git(&["init", "-q"]);
        git(&["config", "user.name", "Ann"]);
        git(&["config", "user.email", "ann@example.com"]);
        let v = crate::vault::Vault::open(root).unwrap();
        v.add_source(std::sync::Arc::new(crate::sources::Memory::default()));
        let item = |id: &str, who: &[&str]| {
            let t = Task {
                description: format!("Item {id}"),
                assignees: who.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            };
            crate::sources::ExternalTask::new("memory:board", id, t, StatusType::Todo)
        };
        v.set_source_tasks(
            "memory:board",
            Some(crate::sources::SourceTasks {
                name: "memory:board".into(),
                title: "Board".into(),
                tasks: vec![item("1", &["ann-gh"]), item("2", &[])],
                ..Default::default()
            }),
        );
        let today = day("2026-12-16");
        let names = |people: &[Person]| people.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        let descs = |work: &[Work]| {
            let mut l: Vec<(String, Vec<String>)> = work
                .iter()
                .map(|w| (w.task.task.description.clone(), w.people.clone()))
                .collect();
            l.sort();
            l
        };
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // A team: its people; my board's tasks are mine; the source's item nobody has.
        let (people, work) = scope(&v, "Apps", None, today);
        assert_eq!(names(&people), ["Ann"]);
        assert_eq!(
            descs(&work),
            [
                ("Ann's".to_string(), s(&["Ann"])),
                ("Both".to_string(), s(&["Ann"])),
                ("Item 1".to_string(), s(&["Ann"])),
                ("Item 2".to_string(), vec![]),
                ("On my board".to_string(), s(&["Ann"])),
            ]
        );
        assert_eq!(
            work.iter()
                .find(|w| w.task.task.description == "Ann's")
                .unwrap()
                .hours,
            3.0
        );
        // Everyone: the roster by team, then anyone a task names.
        let (people, work) = scope(&v, "", None, today);
        assert_eq!(names(&people), ["Ann", "Bo", "Cy"]);
        assert_eq!(work.len(), 7);
        // One source.
        let (_, work) = scope(&v, "", Some("memory:board"), today);
        assert_eq!(work.len(), 2);
        // Through the RPCs.
        use serde_json::json;
        let r =
            crate::rpc::dispatch(&v, "team.load", json!({ "team": "Apps", "weeks": 2 })).unwrap();
        assert_eq!(
            (r["by"].as_str(), r["rows"][0]["name"].as_str()),
            (Some("weeks"), Some("Ann"))
        );
        assert_eq!(r["columns"].as_array().unwrap().len(), 2);
        assert_eq!(r["tasks"]["Plan.md:0"]["plan_hours"], 3.0);
        assert_eq!(r["me"], "Ann");
        let r = crate::rpc::dispatch(&v, "team.forecasts", json!({})).unwrap();
        assert!(r["finishes"]["Plan.md:0"]["finish"].is_string(), "{r}");
        let r = crate::rpc::dispatch(&v, "team.forecast", json!({ "person": "ann-gh" })).unwrap();
        assert_eq!(r["person"], "Ann");
        assert_eq!(r["tasks"].as_array().unwrap().len(), 4);
        let r = crate::rpc::dispatch(&v, "team.free", json!({})).unwrap();
        assert!(r["free"]["Bo"].as_f64().unwrap() <= 30.0);
    }

    #[test]
    fn capacity_is_weekly_hours_over_work_days_and_none_away() {
        let t = team();
        let ann = Person::named(&t, "Ann");
        let bo = Person::named(&t, "Bo");
        let stranger = Person::named(&t, "Cy");
        // 2026-12-21 is a Monday.
        assert_eq!(ann.capacity(&t, day("2026-12-21")), 4.0);
        assert_eq!(bo.capacity(&t, day("2026-12-21")), 6.0);
        assert_eq!(stranger.capacity(&t, day("2026-12-21")), 6.0);
        assert_eq!(ann.capacity(&t, day("2026-12-26")), 0.0, "a Saturday");
        assert_eq!(ann.capacity(&t, day("2026-12-24")), 0.0, "away");
        assert_eq!(bo.capacity(&t, day("2026-12-24")), 6.0);
    }

    #[test]
    fn load_spreads_hours_over_the_days_to_the_end() {
        let t = team();
        let today = day("2026-12-16"); // a Wednesday
        let people = [Person::named(&t, "Ann"), Person::named(&t, "Bo")];
        let w = vec![
            // Wed to the next Tuesday: 5 work days, 2h a day; 3 days this week, 2 the next.
            work(
                &t,
                T {
                    name: "spread",
                    estimate: Some("10h"),
                    due: Some("2026-12-22"),
                    ..T0
                },
                &["Ann"],
                today,
            ),
            // Late: all on today.
            work(
                &t,
                T {
                    name: "late",
                    estimate: Some("3h"),
                    due: Some("2026-12-01"),
                    ..T0
                },
                &["Ann"],
                today,
            ),
            // No end: the backlog. No estimate: the default, counted as unestimated.
            work(
                &t,
                T {
                    name: "someday",
                    ..T0
                },
                &["Ann"],
                today,
            ),
            // Shared: half each.
            work(
                &t,
                T {
                    name: "shared",
                    estimate: Some("4h"),
                    due: Some("2026-12-18"),
                    start: Some("2026-12-18"),
                    ..T0
                },
                &["Ann", "Bo"],
                today,
            ),
            // Nobody's.
            work(
                &t,
                T {
                    name: "nobody",
                    estimate: Some("1d"),
                    due: Some("2026-12-17"),
                    ..T0
                },
                &[],
                today,
            ),
            // Starts next week, before today never counts.
            work(
                &t,
                T {
                    name: "next",
                    due: Some("2026-12-23"),
                    start: Some("2026-12-21"),
                    ..T0
                },
                &["Bo"],
                today,
            ),
        ];
        let cols = weeks(today, 2);
        assert_eq!(
            (cols[0].start, cols[1].start),
            (day("2026-12-14"), day("2026-12-21"))
        );
        let l = load(&t, &people, &w, &cols, today);
        let ann = &l.rows[0];
        assert_eq!(ann.cells[0].capacity, 12.0, "from today, a Wednesday");
        assert_eq!(ann.cells[1].capacity, 12.0, "away from Thursday");
        assert_eq!(ann.cells[0].load, 6.0 + 3.0 + 2.0);
        assert_eq!(ann.cells[1].load, 4.0);
        assert_eq!(ann.cells[0].unestimated, 0);
        assert_eq!((ann.backlog, ann.backlog_tasks.len()), (2.0, 1));
        let bo = &l.rows[1];
        assert_eq!(bo.cells[0].load, 2.0);
        assert_eq!((bo.cells[1].load, bo.cells[1].unestimated), (2.0, 1));
        assert_eq!(l.unassigned.cells[0].load, 8.0);
        let free = free_hours(&t, &people, &w, today);
        assert_eq!(free["Ann"], 1.0);
        assert_eq!(free["Bo"], 16.0);
    }

    #[test]
    fn the_forecast_waits_for_colleagues_and_unassigned_tasks() {
        let t = team();
        let today = day("2026-12-21"); // a Monday: Ann has 4h a day, Bo 6h
        let text = "- [ ] Data 🆔 data [estimate:: 8h] [assignee:: Bo]
- [ ] Report ⛔ data [estimate:: 4h] [assignee:: Ann]
- [ ] Sign 🆔 sign 📅 2026-12-22
- [ ] Send ⛔ sign [estimate:: 1h] [assignee:: Ann]
- [ ] P 🆔 p ⛔ q [assignee:: Ann]
- [ ] Q 🆔 q ⛔ p [assignee:: Bo]
";
        let note = crate::parse::parse_markdown(text);
        let deps = crate::taskgraph::build_with(
            &crate::index::Index::default(),
            &crate::config::TasksConfig::default(),
            &[("Plan.md", &note)],
        );
        let work: Vec<Work> = note
            .items
            .iter()
            .filter_map(|it| {
                let task = it.task.clone()?;
                if task.assignees.is_empty() {
                    return None;
                }
                let people = task.assignees.clone();
                let out = TaskOut {
                    path: "Plan.md".into(),
                    line: it.line,
                    raw: it.raw.clone(),
                    status: " ".into(),
                    status_type: StatusType::Todo,
                    status_name: "Todo".into(),
                    urgency: crate::tasks::urgency(&task, today),
                    task,
                    heading: None,
                    children: vec![],
                    hours: None,
                    source: None,
                    item: None,
                };
                Some(Work::new(&t, out, people))
            })
            .collect();
        let people = [Person::named(&t, "Ann"), Person::named(&t, "Bo")];
        let f = forecast_all(&t, &people, &work, Some(&deps), today);
        let of = |n: &str| f[0].iter().find(|x| x.task.task.description == n).unwrap();
        // Bo finishes Data on Tuesday (6h + 2h); Ann's Report waits for it and takes Wednesday.
        let report = of("Report");
        assert_eq!(report.finish, Some(day("2026-12-23")));
        assert_eq!(
            report.waits_on,
            [WaitOn {
                key: "Plan.md:0".into(),
                people: vec!["Bo".into()]
            }]
        );
        // Send waits for Sign, which nobody has, until after its due date; Ann is then busy, then away.
        let send = of("Send");
        assert!(send.waits_for.is_empty());
        assert_eq!(send.finish, Some(day("2027-01-01")));
        // A loop is never planned, and says why.
        let p = of("P");
        assert_eq!(
            (p.finish, p.at_risk, p.note),
            (None, true, Some("in a loop"))
        );
        // Alone, Ann's Report would not wait for Bo.
        let alone = forecast(&t, &people[0], &work, today);
        assert_eq!(
            alone
                .iter()
                .find(|x| x.task.task.description == "Report")
                .unwrap()
                .finish,
            Some(day("2026-12-21"))
        );
    }

    #[test]
    fn the_forecast_fills_each_day_in_order() {
        let t = team();
        let today = day("2026-12-21"); // a Monday; Ann has 4h a day, away from Thursday
        let ann = Person::named(&t, "Ann");
        let w = vec![
            work(
                &t,
                T {
                    name: "low",
                    estimate: Some("4h"),
                    priority: Priority::Low,
                    due: Some("2026-12-24"),
                    ..T0
                },
                &["Ann"],
                today,
            ),
            work(
                &t,
                T {
                    name: "urgent",
                    estimate: Some("6h"),
                    priority: Priority::High,
                    due: Some("2026-12-22"),
                    ..T0
                },
                &["Ann"],
                today,
            ),
            // Waits for its start date.
            work(
                &t,
                T {
                    name: "later",
                    estimate: Some("2h"),
                    priority: Priority::Highest,
                    start: Some("2026-12-23"),
                    ..T0
                },
                &["Ann"],
                today,
            ),
            // Waits for "urgent"'s part of the plan.
            work(
                &t,
                T {
                    name: "after",
                    estimate: Some("2h"),
                    priority: Priority::High,
                    id: Some("b"),
                    depends: &["a"],
                    due: Some("2026-12-23"),
                    ..T0
                },
                &["Ann"],
                today,
            ),
            work(
                &t,
                T {
                    name: "dep",
                    estimate: Some("1h"),
                    priority: Priority::Medium,
                    id: Some("a"),
                    ..T0
                },
                &["Ann"],
                today,
            ),
            // Not Ann's.
            work(
                &t,
                T {
                    name: "bo's",
                    estimate: Some("40h"),
                    ..T0
                },
                &["Bo"],
                today,
            ),
        ];
        let f = forecast(&t, &ann, &w, today);
        let got: Vec<(&str, Option<String>, bool)> = f
            .iter()
            .map(|x| {
                (
                    x.task.task.description.as_str(),
                    x.finish.map(|d| d.to_string()),
                    x.at_risk,
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                // Ranked: priority, then urgency, then due.
                ("later", Some("2026-12-23".into()), false),
                ("urgent", Some("2026-12-22".into()), false),
                ("after", Some("2026-12-23".into()), false),
                ("dep", Some("2026-12-22".into()), false),
                // 1h on the 23rd, then the days away, then the Friday after: at risk.
                ("low", Some("2027-01-01".into()), true),
            ]
        );
        assert_eq!(f[2].waits_for, [f[3].key.clone()]);
        // Nothing to give: nothing finishes, and a due date is at risk.
        let idle = Person {
            week_hours: 0.0,
            ..Person::named(&t, "Ann")
        };
        let f = forecast(&t, &idle, &w, today);
        assert!(f.iter().all(|x| x.finish.is_none()));
        assert!(
            f.iter()
                .find(|x| x.task.task.description == "urgent")
                .unwrap()
                .at_risk
        );
    }
}
