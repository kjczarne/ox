//! Changing tasks and their links across notes, pushing waiting tasks along, and the data of the
//! graph views (P20): `tasks.link`, `tasks.reschedule`, `tasks.update_many` and `tasks.graph`.
//!
//! A change may write several notes: the task's own line, an ID on a task it now waits for,
//! `dependsOn` on the tasks that wait for it, and the dates of waiting tasks a push moves. Every
//! line is found before anything is written (`Vault::stage_lines`), a change that would make a
//! loop is refused, and the result carries the edits that put every line back.

use crate::config::TasksConfig;
use crate::index::Index;
use crate::taskgraph::{self, PushMode, TaskGraph};
use crate::tasks::{
    FieldEdits, StatusType, Task, next_occurrence_id, parse_task_line, set_dates, set_depends_on,
    set_task_id, status_of, valid_task_id,
};
use crate::vault::{Error, LineChange, LineEdit, Result, Vault};
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet, VecDeque};

/// A change to one task (`tasks.link`; `tasks.reschedule` gives only dates).
#[derive(Deserialize, Default, Debug)]
pub struct Change {
    pub path: String,
    pub line: u32,
    pub raw: String,
    /// Its own fields, as `tasks.set_fields` takes them (an `id` here renames it).
    #[serde(default)]
    pub fields: FieldEdits,
    /// What it waits for: tasks by `path:line`, or IDs kept as they are. Absent: unchanged.
    #[serde(default)]
    pub waits_for: Option<Vec<String>>,
    /// What waits for it: tasks by `path:line`. Absent: unchanged.
    #[serde(default)]
    pub blocks: Option<Vec<String>>,
    /// How tasks waiting for it move if it moves later (absent: they do not).
    #[serde(default)]
    pub push: Option<PushMode>,
    /// Work it out without writing.
    #[serde(default)]
    pub dry_run: bool,
}

/// A waiting task a push moves.
#[derive(Serialize, Debug, PartialEq)]
pub struct Moved {
    pub key: String,
    pub path: String,
    pub description: String,
    pub days: i64,
}

#[derive(Serialize, Debug)]
pub struct Outcome {
    /// The task's own line: where it is now, and what it reads (two lines when a recurring
    /// task was completed).
    pub path: String,
    pub line: u32,
    pub lines: Vec<String>,
    /// Every line that changes, the task's own first.
    pub changes: Vec<LineChange>,
    pub moved: Vec<Moved>,
    /// Other tasks changed for links: given an ID, linked, unlinked or renamed (`path:line`).
    pub linked: Vec<String>,
    /// The edits that put every line back (`tasks.update_many`).
    pub undo: Vec<LineEdit>,
    pub written: bool,
}

/// A task's line in the index.
fn task_at(index: &Index, path: &str, line: u32) -> Option<(String, Task)> {
    let note = index.files.get(path)?.note.as_deref()?;
    let item = note.items.iter().find(|i| i.line == line)?;
    Some((item.raw.clone(), item.task.clone()?))
}

/// `path:line` → its parts. IDs cannot hold a `:`, so a key is never taken for one.
fn split_key(s: &str) -> Option<(&str, u32)> {
    let (p, l) = s.rsplit_once(':')?;
    Some((p, l.parse().ok()?))
}

fn invalid(s: impl Into<String>) -> Error {
    Error::Invalid(s.into())
}

/// Another task's line being changed.
struct Pending {
    path: String,
    line: u32,
    raw: String,
    text: String,
}

fn pend<'a>(
    v: &Vault,
    pending: &'a mut BTreeMap<String, Pending>,
    index: &Index,
    key: &str,
) -> Result<&'a mut Pending> {
    if !pending.contains_key(key) {
        let (path, line) = split_key(key).ok_or_else(|| invalid(format!("not a task: {key:?}")))?;
        let (raw, task) =
            task_at(index, path, line).ok_or_else(|| invalid(format!("no task at {key}")))?;
        // The index can lag a write made a moment ago (a push just before): the line as it is
        // on disk, when it is the same task.
        let raw = v
            .read(path)
            .ok()
            .and_then(|r| {
                r.content
                    .split('\n')
                    .nth(line as usize)
                    .map(|l| l.trim_end_matches('\r').to_string())
            })
            .filter(|l| {
                parse_task_line(l)
                    .is_some_and(|t| t.id == task.id && t.depends_on == task.depends_on)
            })
            .unwrap_or(raw);
        pending.insert(
            key.to_string(),
            Pending {
                path: path.to_string(),
                line,
                text: raw.clone(),
                raw,
            },
        );
    }
    Ok(pending.get_mut(key).expect("just added"))
}

fn deps_of(line: &str) -> Vec<String> {
    parse_task_line(line)
        .map(|t| t.depends_on)
        .unwrap_or_default()
}

fn end_of(t: &Task) -> Option<NaiveDate> {
    t.due.or(t.scheduled).or(t.start)
}

/// Give the next occurrence of a completed recurring task an ID no task has (`wr-2`, or the
/// next free number).
fn renumber_occurrence(
    lines: &mut [String],
    id: Option<&str>,
    taken: &dyn Fn(&str) -> bool,
    cfg: &TasksConfig,
) {
    let Some(id) = id else { return };
    if lines.len() != 2 {
        return;
    }
    let first = next_occurrence_id(id, &|_| false);
    let free = next_occurrence_id(id, taken);
    if first == free {
        return;
    }
    for l in lines.iter_mut() {
        if parse_task_line(l).and_then(|t| t.id).as_deref() == Some(first.as_str()) {
            *l = set_task_id(l, Some(&free), cfg);
        }
    }
}

/// The lines of a toggled or edited task, with its next occurrence's ID made free in the vault.
pub fn fix_occurrence_ids(v: &Vault, original: &str, lines: &mut [String]) {
    if lines.len() != 2 {
        return;
    }
    let Some(id) = parse_task_line(original).and_then(|t| t.id) else {
        return;
    };
    let graph = v.task_graph();
    renumber_occurrence(lines, Some(&id), &|c| graph.has_id(c), &v.config().tasks);
}

/// Work out a change, and write it unless it is a dry run.
pub fn change(v: &Vault, c: &Change) -> Result<Outcome> {
    let cfg = v.config();
    let tc = &cfg.tasks;
    let today = Vault::today();
    let graph = v.task_graph();
    let task = parse_task_line(&c.raw).ok_or_else(|| invalid("not a task line"))?;
    let me = format!("{}:{}", c.path, c.line);
    let mut pending: BTreeMap<String, Pending> = BTreeMap::new();
    let mut made: HashSet<String> = HashSet::new();
    let mut fields = c.fields.clone();

    let (mine, staged_first) = {
        let index = v.index();
        let old_id = task.id.clone();
        let mut my_id: Option<String> = match &c.fields.id {
            Some(x) => x
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from),
            None => old_id.clone(),
        };
        if let Some(id) = &my_id
            && Some(id) != old_id.as_ref()
        {
            if !valid_task_id(id) {
                return Err(invalid(format!(
                    "an ID is letters, digits, _ and - only, not {id:?}"
                )));
            }
            if let Some(&h) = graph
                .holders(id)
                .iter()
                .find(|&&h| graph.nodes[h].key != me)
            {
                return Err(invalid(format!(
                    "The ID \"{id}\" is already used by \"{}\" in {}",
                    graph.nodes[h].task.description.trim(),
                    graph.nodes[h].path
                )));
            }
        }

        // What it waits for.
        if let Some(list) = &c.waits_for {
            let mut ids: Vec<String> = vec![];
            for entry in list.iter().map(|e| e.trim()).filter(|e| !e.is_empty()) {
                let id = if split_key(entry).is_some() {
                    if entry == me {
                        return Err(invalid("A task cannot wait for itself"));
                    }
                    let p = pend(v, &mut pending, &index, entry)?;
                    match parse_task_line(&p.text).and_then(|t| t.id) {
                        Some(id) => id,
                        None => {
                            let id = taskgraph::new_id(&|x| graph.has_id(x) || made.contains(x));
                            made.insert(id.clone());
                            p.text = set_task_id(&p.text, Some(&id), tc);
                            id
                        }
                    }
                } else if valid_task_id(entry) {
                    entry.to_string()
                } else {
                    return Err(invalid(format!("not a task or an ID: {entry:?}")));
                };
                if Some(&id) == my_id.as_ref() {
                    return Err(invalid("A task cannot wait for itself"));
                }
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            fields.depends_on = Some(ids);
        }

        // What waits for it: unlink those taken off, link those added, rename for the rest.
        let waiting_now: Vec<String> = match &old_id {
            Some(id) => graph
                .nodes
                .iter()
                .filter(|n| n.key != me && n.task.depends_on.iter().any(|d| d == id))
                .map(|n| n.key.clone())
                .collect(),
            None => vec![],
        };
        let mut will_wait: Vec<String> = match &c.blocks {
            Some(list) => list
                .iter()
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty())
                .collect(),
            None => waiting_now.clone(),
        };
        will_wait.dedup();
        for k in &will_wait {
            if k == &me {
                return Err(invalid("A task cannot block itself"));
            }
            if split_key(k).is_none() {
                return Err(invalid(format!("not a task: {k:?}")));
            }
        }
        if matches!(c.fields.id, Some(None)) && !will_wait.is_empty() {
            return Err(invalid(
                "Tasks wait for this one by its ID: take them off Blocks first",
            ));
        }
        if my_id.is_none() && !will_wait.is_empty() {
            let id = taskgraph::new_id(&|x| graph.has_id(x) || made.contains(x));
            made.insert(id.clone());
            my_id = Some(id);
        }
        if my_id != old_id {
            fields.id = Some(my_id.clone());
        }
        for k in &waiting_now {
            let old = old_id.as_deref().expect("they wait for its ID");
            let stays = will_wait.contains(k);
            let p = pend(v, &mut pending, &index, k)?;
            let mut deps: Vec<String> = deps_of(&p.text)
                .into_iter()
                .filter_map(|d| match (d == old, stays) {
                    (false, _) => Some(d),
                    (true, true) => my_id.clone(),
                    (true, false) => None,
                })
                .collect();
            let mut seen = HashSet::new();
            deps.retain(|d| seen.insert(d.clone()));
            p.text = set_depends_on(&p.text, &deps, tc);
        }
        if let Some(id) = &my_id {
            for k in will_wait.iter().filter(|k| !waiting_now.contains(k)) {
                let p = pend(v, &mut pending, &index, k)?;
                let mut deps = deps_of(&p.text);
                if !deps.contains(id) {
                    deps.push(id.clone());
                }
                p.text = set_depends_on(&p.text, &deps, tc);
            }
        }

        let mut mine =
            crate::tasks::set_fields(&c.raw, &fields, today, tc).map_err(Error::Invalid)?;
        renumber_occurrence(
            &mut mine,
            my_id.as_deref(),
            &|x| graph.has_id(x) || made.contains(x),
            tc,
        );

        // Dates and other fields alone change no link, so make no loop: the graph as it is
        // serves for the push.
        let relinks = c.waits_for.is_some()
            || c.blocks.is_some()
            || fields.id.is_some()
            || fields.depends_on.is_some();
        if !relinks {
            (mine, None)
        } else {
            // The notes as they would be, to look for a loop the change makes.
            let edits = edits_of(&c.path, c.line, &c.raw, &mine, &pending);
            let staged = v.stage_lines(&edits)?;
            let texts: Vec<(String, crate::parse::ParsedNote)> = staged
                .files
                .iter()
                .filter(|f| f.after != f.before)
                .map(|f| (f.path.clone(), crate::parse::parse_markdown(&f.after)))
                .collect();
            let refs: Vec<(&str, &crate::parse::ParsedNote)> =
                texts.iter().map(|(p, n)| (p.as_str(), n)).collect();
            let after = taskgraph::build_with(&index, tc, &refs);
            let before: HashSet<&str> = graph
                .problems
                .iter()
                .filter(|p| matches!(p.kind, "loop" | "self"))
                .map(|p| p.message.as_str())
                .collect();
            if let Some(p) = after
                .problems
                .iter()
                .find(|p| matches!(p.kind, "loop" | "self") && !before.contains(p.message.as_str()))
            {
                return Err(invalid(format!("{}: not saved", p.message)));
            }
            (mine, Some(after))
        }
    };
    let linked: Vec<String> = pending
        .iter()
        .filter(|(_, p)| p.text != p.raw)
        .map(|(k, _)| k.clone())
        .collect();

    // Push the tasks waiting for it, on the graph as it will be.
    let mut moved = vec![];
    let mode = c.push.unwrap_or(PushMode::Off);
    let after: &TaskGraph = staged_first.as_ref().unwrap_or(&graph);
    if mode != PushMode::Off
        && mine.len() == 1
        && let Some(new) = parse_task_line(&mine[0])
        && let (Some(old_end), Some(new_end)) = (end_of(&task), end_of(&new))
        && let Some(i) = after.node(&me)
    {
        let index = v.index();
        for m in after.push(i, old_end, new_end, mode) {
            let node = &after.nodes[m.node];
            let p = match pending.get_mut(&node.key) {
                Some(p) => p,
                None => pend(v, &mut pending, &index, &node.key)?,
            };
            if let Some(t) = parse_task_line(&p.text) {
                // Together, so that a date counted from another (`due-2d`) stays so.
                let dates: Vec<_> = [
                    ("start", t.start),
                    ("scheduled", t.scheduled),
                    ("due", t.due),
                ]
                .into_iter()
                .filter_map(|(field, date)| {
                    let d = date? + Duration::days(m.days);
                    Some((field, Some(d.format("%Y-%m-%d").to_string())))
                })
                .collect();
                p.text = set_dates(&p.text, &dates, tc);
            }
            moved.push(Moved {
                key: node.key.clone(),
                path: node.path.clone(),
                description: node.task.description.trim().to_string(),
                days: m.days,
            });
        }
    }

    let edits = edits_of(&c.path, c.line, &c.raw, &mine, &pending);
    let staged = v.stage_lines(&edits)?;
    if !c.dry_run {
        v.commit_lines(&staged)?;
    }
    let first = staged.changes[0].clone();
    let changes: Vec<LineChange> = staged
        .changes
        .into_iter()
        .filter(|ch| ch.lines != ch.before)
        .collect();
    Ok(Outcome {
        path: first.path,
        line: first.line,
        lines: first.lines,
        undo: changes.iter().rev().map(LineChange::undo).collect(),
        changes,
        moved,
        linked,
        written: !c.dry_run,
    })
}

/// The task's own edit first, then the other tasks' that change.
fn edits_of(
    path: &str,
    line: u32,
    raw: &str,
    mine: &[String],
    pending: &BTreeMap<String, Pending>,
) -> Vec<LineEdit> {
    let mut edits = vec![LineEdit {
        path: path.to_string(),
        line,
        expect: vec![raw.to_string()],
        new: mine.to_vec(),
    }];
    edits.extend(
        pending
            .values()
            .filter(|p| p.text != p.raw)
            .map(|p| LineEdit {
                path: p.path.clone(),
                line: p.line,
                expect: vec![p.raw.clone()],
                new: vec![p.text.clone()],
            }),
    );
    edits
}

/// Write several line edits at once (an Undo of a change).
pub fn update_many(v: &Vault, edits: &[LineEdit]) -> Result<Vec<LineChange>> {
    let staged = v.stage_lines(edits)?;
    v.commit_lines(&staged)?;
    Ok(staged.changes)
}

// ---------------------------------------------------------------------------------------------
// The graph views

#[derive(Deserialize, Default, Debug)]
pub struct GraphP {
    /// A task (the task editor), by `path:line`, and its line, to find it if it moved.
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub raw: Option<String>,
    /// A query (the Deadlines tab, a `timeline` block): Tasks lines and timeline options.
    #[serde(default)]
    pub source: Option<String>,
    /// The note a block is in.
    #[serde(default)]
    pub path: Option<String>,
    /// A task to focus on in a query's graph.
    #[serde(default)]
    pub focus: Option<String>,
    /// Levels before and after (absent: `[tasks] graph_depth_before` and `…_after`; 0: all).
    #[serde(default)]
    pub before: Option<usize>,
    #[serde(default)]
    pub after: Option<usize>,
}

#[derive(Serialize, Debug)]
pub struct GraphNode {
    pub key: String,
    pub path: String,
    pub line: u32,
    pub raw: String,
    pub heading: Option<String>,
    pub status_type: StatusType,
    #[serde(flatten)]
    pub task: Task,
    /// "over", "today", "soon", "week", "later" or "done" (as on the timeline); "none" without
    /// dates.
    pub level: &'static str,
    pub days_left: Option<i64>,
    pub blocked: bool,
    pub critical: bool,
    pub in_loop: bool,
    /// Outside the query, drawn so no chain is cut short.
    pub outside: bool,
    pub problems: Vec<String>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    /// The waiting task starts on or before the day the other is due.
    pub conflict: bool,
    /// The prerequisite is finished.
    pub done: bool,
    pub critical: bool,
    pub in_loop: bool,
}

#[derive(Serialize, Debug, Default)]
pub struct GraphOut {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    /// The task picked out: the editor's, or the one in focus.
    pub focus: Option<String>,
    /// Tasks the query found that have no dependencies, so are not drawn.
    pub hidden: usize,
    pub before: usize,
    pub after: usize,
    pub show_critical: bool,
    pub errors: Vec<String>,
}

pub fn graph(v: &Vault, p: &GraphP) -> GraphOut {
    let cfg = v.config();
    let tc = &cfg.tasks;
    let today = Vault::today();
    let g = v.task_graph();
    let team = v.team();
    // Before the index is locked: `note_date` reads it too.
    let this_date = p.path.as_deref().and_then(|x| v.note_date(x));
    let index = v.index();
    let before = p.before.unwrap_or(tc.graph_depth_before as usize);
    let after = p.after.unwrap_or(tc.graph_depth_after as usize);
    let (settings, _) = crate::timeline::Settings::from_config(&cfg);
    let mut opts = crate::timeline::Options::from_settings(&settings);
    let mut out = GraphOut {
        before,
        after,
        ..Default::default()
    };
    let mut matched: Option<HashSet<String>> = None;
    let mut picked: Vec<usize> = vec![];
    let mut lone: Option<GraphNode> = None;
    if let Some(key) = &p.key {
        // The task editor's task, and its neighbours.
        // By its line; when lines moved and another task is there now, by what it reads.
        let by_raw = || {
            let (path, _) = split_key(key)?;
            let raw = p.raw.as_deref()?;
            g.nodes.iter().position(|n| n.path == path && n.raw == raw)
        };
        let found = match g.node(key) {
            Some(i) if p.raw.as_deref().is_some_and(|r| r != g.nodes[i].raw) => {
                by_raw().or(Some(i))
            }
            Some(i) => Some(i),
            None => by_raw(),
        };
        match found {
            Some(i) => {
                picked = g.around(i, before, after);
                out.focus = Some(g.nodes[i].key.clone());
            }
            None => {
                if let Some((path, line)) = split_key(key)
                    && let Some((raw, task)) = task_at(&index, path, line)
                {
                    lone = Some(GraphNode {
                        key: key.clone(),
                        path: path.to_string(),
                        line,
                        raw,
                        heading: None,
                        status_type: status_of(tc, task.status).0,
                        level: "none",
                        days_left: None,
                        blocked: false,
                        critical: false,
                        in_loop: false,
                        outside: false,
                        problems: vec![],
                        task,
                    });
                    out.focus = Some(key.clone());
                }
            }
        }
    } else {
        // A query's graph: the tasks it finds that have dependencies, with whole chains.
        let (shared, mut errors) = crate::timeline::parse_options(&settings.query, &mut opts);
        let (own, more) =
            crate::timeline::parse_options(p.source.as_deref().unwrap_or(""), &mut opts);
        errors.extend(more);
        let query = [shared.as_str(), own.as_str()]
            .into_iter()
            .filter(|q| !q.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let tq = crate::taskquery::run(
            &index,
            &query,
            &crate::taskquery::Ctx {
                today,
                query_path: p.path.as_deref(),
                this_date,
                cfg: tc,
                team: Some(&team),
            },
        );
        errors.extend(tq.errors);
        if !errors.is_empty() {
            out.errors = errors;
            return out;
        }
        let show_done = opts.show_done;
        let allowed = |i: usize| g.nodes[i].open() || show_done;
        let keys: HashSet<String> = tq
            .groups
            .iter()
            .flat_map(|gr| &gr.tasks)
            .filter(|t| t.source.is_none())
            .filter(|t| show_done || !t.status_type.is_done())
            .map(|t| format!("{}:{}", t.path, t.line))
            .collect();
        let linked = |i: usize| g.before[i].iter().chain(&g.after[i]).any(|&j| allowed(j));
        let seeds: Vec<usize> = keys
            .iter()
            .filter_map(|k| g.node(k))
            .filter(|&i| allowed(i) && linked(i))
            .collect();
        out.hidden = keys.len() - seeds.len();
        let focus = p.focus.as_deref().and_then(|f| g.node(f));
        if let Some(f) = focus {
            picked = g
                .around(f, before, after)
                .into_iter()
                .filter(|&i| i == f || allowed(i))
                .collect();
            out.focus = Some(g.nodes[f].key.clone());
        } else {
            let mut seen: HashSet<usize> = seeds.iter().copied().collect();
            let mut q: VecDeque<usize> = seeds.iter().copied().collect();
            while let Some(i) = q.pop_front() {
                picked.push(i);
                for &j in g.before[i].iter().chain(&g.after[i]) {
                    if allowed(j) && seen.insert(j) {
                        q.push_back(j);
                    }
                }
            }
            picked.sort_unstable();
        }
        matched = Some(keys);
    }
    out.show_critical = opts.show_critical;
    let problems = |key: &str| -> Vec<String> {
        g.problems
            .iter()
            .filter(|x| x.key == key)
            .map(|x| x.message.clone())
            .collect()
    };
    let node = |i: usize| {
        let n = &g.nodes[i];
        let done = !n.open();
        let days_left = n.end().map(|e| (e - today).num_days());
        GraphNode {
            key: n.key.clone(),
            path: n.path.clone(),
            line: n.line,
            raw: n.raw.clone(),
            heading: n.heading.clone(),
            status_type: n.status_type,
            task: n.task.clone(),
            level: match (done, days_left) {
                (true, _) => "done",
                (false, Some(d)) => crate::timeline::level(d, &opts),
                (false, None) => "none",
            },
            days_left,
            blocked: g.blocked(i),
            critical: g.is_critical(i),
            in_loop: g.in_loop(i),
            outside: matched.as_ref().is_some_and(|m| !m.contains(&n.key)),
            problems: problems(&n.key),
        }
    };
    let set: HashSet<usize> = picked.iter().copied().collect();
    out.nodes = picked.iter().map(|&i| node(i)).collect();
    out.nodes.extend(lone);
    for &w in &picked {
        for &p in &g.before[w] {
            if !set.contains(&p) {
                continue;
            }
            let (a, b) = (&g.nodes[p], &g.nodes[w]);
            out.edges.push(GraphEdge {
                from: a.key.clone(),
                to: b.key.clone(),
                conflict: a.open() && matches!((b.from(), a.end()), (Some(f), Some(e)) if f <= e),
                done: !a.open(),
                critical: g.critical_edge(p, w),
                in_loop: g.in_loop(p) && g.in_loop(w),
            });
        }
    }
    out
}

/// How a push setting reads (`[tasks] push_waiting`), as a mode.
pub fn push_setting(cfg: &TasksConfig) -> PushMode {
    PushMode::parse(&cfg.push_waiting).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Arc;

    fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, Arc<Vault>) {
        let dir = tempfile::tempdir().unwrap();
        for (p, t) in files {
            let abs = dir.path().join(p);
            fs::create_dir_all(abs.parent().unwrap()).unwrap();
            fs::write(abs, t).unwrap();
        }
        let v = Vault::open(dir.path()).unwrap();
        (dir, v)
    }

    fn read(d: &tempfile::TempDir, p: &str) -> String {
        fs::read_to_string(d.path().join(p)).unwrap()
    }

    fn line(d: &tempfile::TempDir, p: &str, n: usize) -> String {
        read(d, p).lines().nth(n).unwrap().to_string()
    }

    fn change_of(path: &str, line: u32, raw: &str) -> Change {
        Change {
            path: path.into(),
            line,
            raw: raw.into(),
            ..Default::default()
        }
    }

    #[test]
    fn nudging_twice_before_the_index_catches_up() {
        let a = "- [ ] alpha  [start:: 2099-01-01]  [due:: 2099-01-05]  [id:: alpha]";
        let (d, v) = vault(&[(
            "Plan.md",
            &format!("# Plan\n{a}\n- [ ] beta  [due:: 2099-01-09]  [dependsOn:: alpha]\n"),
        )]);
        let mut c = change_of("Plan.md", 1, a);
        c.fields.due = Some(Some("2099-01-06".into()));
        c.push = Some(PushMode::UseSlack);
        let r = change(&v, &c).unwrap();
        assert_eq!(r.lines, vec![line(&d, "Plan.md", 1)]);
        let mut c2 = change_of("Plan.md", r.line, &r.lines[0]);
        c2.fields.due = Some(Some("2099-01-07".into()));
        c2.push = Some(PushMode::UseSlack);
        let r2 = change(&v, &c2).unwrap();
        assert!(
            line(&d, "Plan.md", 1).contains("[due:: 2099-01-07]"),
            "{r2:?}"
        );

        // Pushing twice: the second push finds the waiting task where the first left it.
        let a = "- [ ] alpha  [due:: 2099-02-05]  [id:: a2]";
        let b = "- [ ] beta  [start:: 2099-02-06]  [due:: 2099-02-08]  [dependsOn:: a2]";
        let (d, v) = vault(&[("P.md", &format!("{a}\n{b}\n"))]);
        let mut c = change_of("P.md", 0, a);
        c.fields.due = Some(Some("2099-02-06".into()));
        c.push = Some(PushMode::UseSlack);
        let r = change(&v, &c).unwrap();
        assert_eq!(r.moved.len(), 1);
        assert!(line(&d, "P.md", 1).contains("[start:: 2099-02-07]"));
        let mut c2 = change_of("P.md", 0, &r.lines[0]);
        c2.fields.due = Some(Some("2099-02-07".into()));
        c2.push = Some(PushMode::UseSlack);
        let r2 = change(&v, &c2).unwrap();
        assert_eq!(r2.moved.len(), 1, "{r2:?}");
        assert_eq!(
            line(&d, "P.md", 1),
            "- [ ] beta  [start:: 2099-02-08]  [due:: 2099-02-10]  [dependsOn:: a2]"
        );
    }

    #[test]
    fn waiting_for_a_task_gives_it_an_id_and_undo_puts_both_back() {
        let (d, v) = vault(&[
            ("A.md", "# A\n- [ ] Write the report\n"),
            ("B.md", "- [ ] Gather the data 📅 2026-12-04\n"),
        ]);
        let before = (read(&d, "A.md"), read(&d, "B.md"));
        let mut c = change_of("A.md", 1, "- [ ] Write the report");
        c.waits_for = Some(vec!["B.md:0".into()]);
        let out = change(&v, &c).unwrap();
        let b = parse_task_line(&line(&d, "B.md", 0)).unwrap();
        let id = b.id.clone().expect("B got an ID");
        assert_eq!(id.len(), 6);
        assert_eq!(
            line(&d, "A.md", 1),
            format!("- [ ] Write the report ⛔ {id}")
        );
        assert_eq!(out.linked, ["B.md:0"]);
        assert_eq!(out.changes.len(), 2);
        update_many(&v, &out.undo).unwrap();
        assert_eq!((read(&d, "A.md"), read(&d, "B.md")), before);
    }

    #[test]
    fn blocking_tasks_links_each_of_them() {
        let (d, v) = vault(&[(
            "Plan.md",
            "- [ ] Budget 📅 2026-12-08\n- [ ] Review\n- [ ] Letter  [due:: 2026-12-10]\n",
        )]);
        let mut c = change_of("Plan.md", 0, "- [ ] Budget 📅 2026-12-08");
        c.blocks = Some(vec!["Plan.md:1".into(), "Plan.md:2".into()]);
        change(&v, &c).unwrap();
        let id = parse_task_line(&line(&d, "Plan.md", 0))
            .unwrap()
            .id
            .unwrap();
        assert_eq!(line(&d, "Plan.md", 1), format!("- [ ] Review ⛔ {id}"));
        assert_eq!(
            line(&d, "Plan.md", 2),
            format!("- [ ] Letter  [due:: 2026-12-10]  [dependsOn:: {id}]")
        );
        // Taking one off Blocks unlinks it, and leaves the other.
        let raw = line(&d, "Plan.md", 0);
        let mut c = change_of("Plan.md", 0, &raw);
        c.blocks = Some(vec!["Plan.md:2".into()]);
        change(&v, &c).unwrap();
        assert_eq!(line(&d, "Plan.md", 1), "- [ ] Review");
        assert!(line(&d, "Plan.md", 2).ends_with(&format!("[dependsOn:: {id}]")));
    }

    #[test]
    fn renaming_an_id_rewrites_what_names_it() {
        let (d, v) = vault(&[
            ("A.md", "- [ ] Aims 🆔 a\n"),
            ("B.md", "- [ ] Budget ⛔ a,x\n- [x] Old ⛔ a\n"),
        ]);
        let mut c = change_of("A.md", 0, "- [ ] Aims 🆔 a");
        c.fields.id = Some(Some("aims".into()));
        change(&v, &c).unwrap();
        assert_eq!(line(&d, "A.md", 0), "- [ ] Aims 🆔 aims");
        assert_eq!(line(&d, "B.md", 0), "- [ ] Budget ⛔ aims,x");
        assert_eq!(line(&d, "B.md", 1), "- [x] Old ⛔ aims");
        // An ID another task has is refused.
        let (_d2, v2) = vault(&[("A.md", "- [ ] One 🆔 one\n- [ ] Two 🆔 two\n")]);
        let mut c = change_of("A.md", 0, "- [ ] One 🆔 one");
        c.fields.id = Some(Some("two".into()));
        assert!(
            change(&v2, &c)
                .unwrap_err()
                .to_string()
                .contains("already used")
        );
    }

    #[test]
    fn a_change_that_makes_a_loop_is_refused() {
        let (d, v) = vault(&[("Plan.md", "- [ ] A 🆔 a\n- [ ] B 🆔 b ⛔ a\n")]);
        let before = read(&d, "Plan.md");
        let mut c = change_of("Plan.md", 0, "- [ ] A 🆔 a");
        c.waits_for = Some(vec!["Plan.md:1".into()]);
        let e = change(&v, &c).unwrap_err().to_string();
        assert!(e.contains("In a loop: "), "{e}");
        assert_eq!(read(&d, "Plan.md"), before);
    }

    const PUSH: &[(&str, &str)] = &[
        ("A.md", "- [ ] Budget 🆔 b 📅 2026-12-08\n"),
        (
            "B.md",
            "- [ ] Letter ⛔ b 🛫 2026-12-09 📅 2026-12-10\n- [ ] Review 🆔 r ⛔ b 🛫 2026-12-12 📅 2026-12-14\n- [ ] Sign-off ⛔ r 🛫 2026-12-16 📅 2026-12-16\n",
        ),
    ];

    fn reschedule(v: &Vault, due: &str, mode: PushMode, dry_run: bool) -> Outcome {
        let mut c = change_of("A.md", 0, "- [ ] Budget 🆔 b 📅 2026-12-08");
        c.fields.due = Some(Some(due.into()));
        c.push = Some(mode);
        c.dry_run = dry_run;
        change(v, &c).unwrap()
    }

    #[test]
    fn a_push_uses_up_the_slack() {
        let (d, v) = vault(PUSH);
        let out = reschedule(&v, "2026-12-12", PushMode::UseSlack, false);
        let moved: Vec<(&str, i64)> = out
            .moved
            .iter()
            .map(|m| (m.description.as_str(), m.days))
            .collect();
        // Letter must start the 13th (4 days); Review the 13th (1); Sign-off then has room.
        assert_eq!(moved, [("Letter", 4), ("Review", 1)]);
        assert_eq!(
            line(&d, "B.md", 0),
            "- [ ] Letter ⛔ b 🛫 2026-12-13 📅 2026-12-14"
        );
        assert_eq!(
            line(&d, "B.md", 1),
            "- [ ] Review 🆔 r ⛔ b 🛫 2026-12-13 📅 2026-12-15"
        );
        assert_eq!(
            line(&d, "B.md", 2),
            "- [ ] Sign-off ⛔ r 🛫 2026-12-16 📅 2026-12-16"
        );
        update_many(&v, &out.undo).unwrap();
        assert_eq!(read(&d, "B.md"), PUSH[1].1);
        assert_eq!(read(&d, "A.md"), PUSH[0].1);
    }

    #[test]
    fn a_push_keeps_dates_counted_from_another() {
        let (d, v) = vault(&[
            PUSH[0],
            ("B.md", "- [ ] Letter ⛔ b 🛫 due-1d 📅 2026-12-10\n"),
        ]);
        reschedule(&v, "2026-12-12", PushMode::UseSlack, false);
        assert_eq!(
            line(&d, "B.md", 0),
            "- [ ] Letter ⛔ b 🛫 due-1d 📅 2026-12-14"
        );
    }

    #[test]
    fn a_push_keeps_the_gaps() {
        let (d, v) = vault(PUSH);
        let out = reschedule(&v, "2026-12-10", PushMode::KeepGaps, false);
        assert_eq!(out.moved.len(), 3);
        assert_eq!(
            line(&d, "B.md", 2),
            "- [ ] Sign-off ⛔ r 🛫 2026-12-18 📅 2026-12-18"
        );
    }

    #[test]
    fn a_dry_run_writes_nothing_and_earlier_pulls_nothing() {
        let (d, v) = vault(PUSH);
        let out = reschedule(&v, "2026-12-12", PushMode::UseSlack, true);
        assert_eq!(out.moved.len(), 2);
        assert!(!out.written);
        assert_eq!(read(&d, "B.md"), PUSH[1].1);
        assert_eq!(read(&d, "A.md"), PUSH[0].1);
        let out = reschedule(&v, "2026-12-01", PushMode::KeepGaps, false);
        assert!(out.moved.is_empty());
        assert_eq!(read(&d, "B.md"), PUSH[1].1);
    }

    #[test]
    fn a_line_that_changed_on_disk_stops_the_whole_change() {
        let (d, v) = vault(PUSH);
        fs::write(
            d.path().join("B.md"),
            "- [ ] Letter, edited ⛔ b 🛫 2026-12-09 📅 2026-12-10\n",
        )
        .unwrap();
        let mut c = change_of("A.md", 0, "- [ ] Budget 🆔 b 📅 2026-12-08");
        c.fields.due = Some(Some("2026-12-12".into()));
        c.push = Some(PushMode::UseSlack);
        // The index has not seen the edit yet: the line it knows is gone.
        assert!(matches!(change(&v, &c), Err(Error::Conflict { .. })));
        assert_eq!(read(&d, "A.md"), PUSH[0].1);
    }

    #[test]
    fn the_editor_graph_and_the_tabs_graph() {
        let (_d, v) = vault(&[
            (
                "Plan.md",
                "- [ ] Aims 🆔 a 📅 2026-12-02\n- [ ] Budget 🆔 b ⛔ a 📅 2026-12-08\n- [ ] Review ⛔ b 📅 2026-12-14\n- [ ] Alone 📅 2026-12-03\n",
            ),
            ("Other.md", "- [ ] Elsewhere ⛔ a #other\n"),
        ]);
        let g = graph(
            &v,
            &GraphP {
                key: Some("Plan.md:1".into()),
                ..Default::default()
            },
        );
        let mut names: Vec<&str> = g
            .nodes
            .iter()
            .map(|n| n.task.description.as_str())
            .collect();
        names.sort();
        assert_eq!(names, ["Aims", "Budget", "Review"]);
        assert_eq!(g.focus.as_deref(), Some("Plan.md:1"));
        assert_eq!(g.edges.len(), 2);
        // The tab: what a filter finds, with whole chains, faded outside it.
        let t = graph(
            &v,
            &GraphP {
                source: Some("path includes Plan".into()),
                ..Default::default()
            },
        );
        let outside: Vec<&str> = t
            .nodes
            .iter()
            .filter(|n| n.outside)
            .map(|n| n.task.description.as_str())
            .collect();
        assert_eq!(outside, ["Elsewhere #other"]);
        assert_eq!(t.nodes.len(), 4);
        assert_eq!(t.hidden, 1);
        // Focused, one level each way.
        let f = graph(
            &v,
            &GraphP {
                source: Some(String::new()),
                focus: Some("Plan.md:2".into()),
                ..Default::default()
            },
        );
        assert_eq!(f.nodes.len(), 2);
        // A task with no links is drawn alone.
        let lone = graph(
            &v,
            &GraphP {
                key: Some("Plan.md:3".into()),
                ..Default::default()
            },
        );
        assert_eq!(lone.nodes.len(), 1);
        assert!(lone.edges.is_empty());
    }

    #[test]
    fn the_next_occurrence_gets_a_free_number() {
        let (d, v) = vault(&[(
            "W.md",
            "- [ ] Weekly 🆔 wr 🔁 every week 📅 2026-12-07\n- [ ] Not this one 🆔 wr-2\n",
        )]);
        crate::rpc::dispatch(
            &v,
            "tasks.toggle",
            serde_json::json!({ "path": "W.md", "line": 0, "raw": "- [ ] Weekly 🆔 wr 🔁 every week 📅 2026-12-07" }),
        )
        .unwrap();
        let ids: Vec<String> = read(&d, "W.md")
            .lines()
            .filter_map(|l| parse_task_line(l)?.id)
            .collect();
        assert_eq!(ids, ["wr-3", "wr", "wr-2"]);
    }
}
