//! Task dependencies (P20): the vault's tasks linked by `id` and `dependsOn`, built once for
//! each version of the index (`Vault::task_graph`). Queries, the timeline, the forecast, the
//! checks, pushing, the critical path and the graph views all read it.
//!
//! An edge runs from a prerequisite to the task waiting for it. A `dependsOn` naming an ID that
//! several tasks share links to all of them, as in the Tasks plugin. Only tasks with an ID or a
//! `dependsOn` are nodes: no other task can be waited for.

use crate::config::TasksConfig;
use crate::index::Index;
use crate::lint::{Diagnostic, Severity};
use crate::parse::ParsedNote;
use crate::tasks::{StatusType, Task, status_of};
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Serialize, Clone, Debug)]
pub struct Node {
    /// `path:line`, as the timeline's rows have.
    pub key: String,
    pub path: String,
    pub line: u32,
    pub raw: String,
    pub heading: Option<String>,
    pub status_type: StatusType,
    #[serde(flatten)]
    pub task: Task,
}

impl Node {
    pub fn open(&self) -> bool {
        !self.status_type.is_done()
    }
    /// Where it starts: the earlier of its start and scheduled dates, else its due date.
    pub fn from(&self) -> Option<NaiveDate> {
        [self.task.start, self.task.scheduled]
            .into_iter()
            .flatten()
            .min()
            .or(self.task.due)
    }
    /// Where it ends: its due date, else its scheduled date, else its start.
    pub fn end(&self) -> Option<NaiveDate> {
        self.task.due.or(self.task.scheduled).or(self.task.start)
    }
}

/// Something wrong with a task's links, on its line.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Problem {
    /// "unknown_id", "shared_id", "self" or "loop".
    pub kind: &'static str,
    pub key: String,
    pub path: String,
    pub line: u32,
    /// The ID it is about.
    pub id: String,
    pub message: String,
}

/// How a task that moves later takes the tasks waiting for it along (`[tasks] push_waiting`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PushMode {
    /// Nothing else moves.
    Off,
    /// Every open task further down the chain moves by as many days, so the gaps stay.
    KeepGaps,
    /// A waiting task moves only as far as it must, to start the day after what it waits for.
    #[default]
    UseSlack,
}

impl PushMode {
    pub fn parse(s: &str) -> Option<PushMode> {
        match s.trim() {
            "off" | "" => Some(PushMode::Off),
            "keep_gaps" => Some(PushMode::KeepGaps),
            "use_slack" => Some(PushMode::UseSlack),
            _ => None,
        }
    }
}

/// A task a push moves, and by how many days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub node: usize,
    pub days: i64,
}

#[derive(Default)]
pub struct TaskGraph {
    pub nodes: Vec<Node>,
    by_key: HashMap<String, usize>,
    by_id: HashMap<String, Vec<usize>>,
    /// What each task waits for.
    pub before: Vec<Vec<usize>>,
    /// What waits for each task.
    pub after: Vec<Vec<usize>>,
    pub problems: Vec<Problem>,
    in_loop: Vec<bool>,
    critical: Vec<bool>,
    critical_edges: HashSet<(usize, usize)>,
}

/// The graph of the vault's tasks, as indexed.
pub fn build(index: &Index, cfg: &TasksConfig) -> TaskGraph {
    build_with(index, cfg, &[])
}

/// The graph with some notes as given rather than as indexed: a note being edited, or the notes
/// a change is about to write.
pub fn build_with(
    index: &Index,
    cfg: &TasksConfig,
    overrides: &[(&str, &ParsedNote)],
) -> TaskGraph {
    let mut notes: Vec<(&str, &ParsedNote)> = index
        .files
        .iter()
        .filter(|(p, _)| !overrides.iter().any(|(o, _)| o == p))
        .filter_map(|(p, e)| e.note.as_deref().map(|n| (p.as_str(), n)))
        .collect();
    notes.extend(overrides.iter().copied());
    notes.sort_by(|a, b| a.0.cmp(b.0));
    let gf = cfg.global_filter.trim();
    let mut g = TaskGraph::default();
    for (path, note) in notes {
        for item in &note.items {
            let Some(task) = &item.task else { continue };
            if task.id.is_none() && task.depends_on.is_empty() {
                continue;
            }
            if !gf.is_empty() && !item.raw.contains(gf) {
                continue;
            }
            g.nodes.push(Node {
                key: format!("{path}:{}", item.line),
                path: path.to_string(),
                line: item.line,
                raw: item.raw.clone(),
                heading: item.heading.clone(),
                status_type: status_of(cfg, task.status).0,
                task: task.clone(),
            });
        }
    }
    g.link();
    g
}

/// A short form of a description, for messages.
fn short(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > 40 {
        format!("{}…", s.chars().take(39).collect::<String>())
    } else {
        s
    }
}

/// Strongly connected components of a directed graph (Tarjan's, without recursion).
fn components(next: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = next.len();
    let mut index = vec![usize::MAX; n];
    let mut low = vec![0; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut out = Vec::new();
    let mut counter = 0;
    for root in 0..n {
        if index[root] != usize::MAX {
            continue;
        }
        // (node, position in its list of successors)
        let mut work = vec![(root, 0usize)];
        index[root] = counter;
        low[root] = counter;
        counter += 1;
        stack.push(root);
        on_stack[root] = true;
        while let Some(&mut (v, ref mut at)) = work.last_mut() {
            if let Some(&w) = next[v].get(*at) {
                *at += 1;
                if index[w] == usize::MAX {
                    index[w] = counter;
                    low[w] = counter;
                    counter += 1;
                    stack.push(w);
                    on_stack[w] = true;
                    work.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
                continue;
            }
            work.pop();
            if let Some(&(u, _)) = work.last() {
                low[u] = low[u].min(low[v]);
            }
            if low[v] == index[v] {
                let mut c = Vec::new();
                while let Some(w) = stack.pop() {
                    on_stack[w] = false;
                    c.push(w);
                    if w == v {
                        break;
                    }
                }
                out.push(c);
            }
        }
    }
    out
}

impl TaskGraph {
    fn link(&mut self) {
        let n = self.nodes.len();
        for (i, node) in self.nodes.iter().enumerate() {
            self.by_key.insert(node.key.clone(), i);
            if let Some(id) = &node.task.id {
                self.by_id.entry(id.clone()).or_default().push(i);
            }
        }
        self.before = vec![vec![]; n];
        self.after = vec![vec![]; n];
        let mut problems = Vec::new();
        for w in 0..n {
            let mut seen = HashSet::new();
            for id in self.nodes[w].task.depends_on.clone() {
                if !seen.insert(id.clone()) {
                    continue;
                }
                let Some(holders) = self.by_id.get(&id) else {
                    problems.push(self.problem(
                        w,
                        "unknown_id",
                        &id,
                        format!("No task has the ID \"{id}\""),
                    ));
                    continue;
                };
                for &p in holders {
                    if p == w {
                        problems.push(self.problem(
                            w,
                            "self",
                            &id,
                            "This task waits for itself".into(),
                        ));
                    } else if !self.before[w].contains(&p) {
                        self.before[w].push(p);
                        self.after[p].push(w);
                    }
                }
            }
        }
        let mut shared: Vec<(&String, Vec<usize>)> = self
            .by_id
            .iter()
            .map(|(id, hs)| {
                (
                    id,
                    hs.iter()
                        .copied()
                        .filter(|&h| self.nodes[h].open())
                        .collect::<Vec<_>>(),
                )
            })
            .filter(|(_, open)| open.len() > 1)
            .collect();
        shared.sort();
        for (id, holders) in shared {
            for &h in &holders {
                let others: Vec<String> = holders
                    .iter()
                    .filter(|&&o| o != h)
                    .map(|&o| format!("{} (line {})", self.nodes[o].path, self.nodes[o].line + 1))
                    .collect();
                problems.push(self.problem(
                    h,
                    "shared_id",
                    id,
                    format!("The ID \"{id}\" is also on {}", others.join(", ")),
                ));
            }
        }
        self.in_loop = vec![false; n];
        for c in components(&self.after) {
            if c.len() < 2 || !c.iter().any(|&i| self.nodes[i].open()) {
                continue;
            }
            for &i in &c {
                self.in_loop[i] = true;
            }
            for &i in &c {
                let path = self.cycle_through(i, &c);
                let names: Vec<String> = path
                    .iter()
                    .map(|&j| short(&self.nodes[j].task.description))
                    .collect();
                let id = self.nodes[i].task.id.clone().unwrap_or_default();
                problems.push(self.problem(
                    i,
                    "loop",
                    &id,
                    format!("In a loop: {}", names.join(" → ")),
                ));
            }
        }
        problems.sort_by(|a, b| (&a.path, a.line, a.kind).cmp(&(&b.path, b.line, b.kind)));
        self.problems = problems;
        self.find_critical();
    }

    fn problem(&self, i: usize, kind: &'static str, id: &str, message: String) -> Problem {
        let n = &self.nodes[i];
        Problem {
            kind,
            key: n.key.clone(),
            path: n.path.clone(),
            line: n.line,
            id: id.to_string(),
            message,
        }
    }

    /// A way round a loop from `start` back to itself, through the tasks in `within`.
    fn cycle_through(&self, start: usize, within: &[usize]) -> Vec<usize> {
        let inside: HashSet<usize> = within.iter().copied().collect();
        let mut prev: HashMap<usize, usize> = HashMap::new();
        let mut q = VecDeque::from([start]);
        while let Some(v) = q.pop_front() {
            for &w in &self.after[v] {
                if !inside.contains(&w) {
                    continue;
                }
                if w == start {
                    let mut chain = vec![];
                    let mut cur = v;
                    while cur != start {
                        chain.push(cur);
                        cur = prev[&cur];
                    }
                    chain.reverse();
                    let mut path = vec![start];
                    path.extend(chain);
                    path.push(start);
                    return path;
                }
                if let std::collections::hash_map::Entry::Vacant(e) = prev.entry(w) {
                    e.insert(v);
                    q.push_back(w);
                }
            }
        }
        vec![start]
    }

    /// The critical path of each group of linked open tasks: from the task that ends last, back
    /// through the prerequisite that ends last, to a task that waits for nothing open.
    fn find_critical(&mut self) {
        let n = self.nodes.len();
        self.critical = vec![false; n];
        let ok: Vec<bool> = (0..n)
            .map(|i| self.nodes[i].open() && !self.in_loop[i])
            .collect();
        let mut indeg: Vec<usize> = (0..n)
            .map(|w| self.before[w].iter().filter(|&&p| ok[p]).count())
            .collect();
        let mut q: VecDeque<usize> = (0..n).filter(|&i| ok[i] && indeg[i] == 0).collect();
        let mut end: Vec<Option<NaiveDate>> = vec![None; n];
        let mut depth = vec![0usize; n];
        while let Some(v) = q.pop_front() {
            let prereqs = self.before[v].iter().filter(|&&p| ok[p]);
            end[v] = self.nodes[v]
                .end()
                .or_else(|| prereqs.clone().filter_map(|&p| end[p]).max());
            depth[v] = prereqs.map(|&p| depth[p] + 1).max().unwrap_or(0);
            for &w in &self.after[v] {
                if ok[w] {
                    indeg[w] -= 1;
                    if indeg[w] == 0 {
                        q.push_back(w);
                    }
                }
            }
        }
        // Groups of open tasks joined by links.
        let mut group = vec![usize::MAX; n];
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for s in 0..n {
            if !ok[s] || group[s] != usize::MAX {
                continue;
            }
            let g = groups.len();
            let mut members = vec![];
            let mut q = VecDeque::from([s]);
            group[s] = g;
            while let Some(v) = q.pop_front() {
                members.push(v);
                for &w in self.before[v].iter().chain(&self.after[v]) {
                    if ok[w] && group[w] == usize::MAX {
                        group[w] = g;
                        q.push_back(w);
                    }
                }
            }
            groups.push(members);
        }
        let rank = |i: usize| (end[i], depth[i], std::cmp::Reverse(i));
        for members in groups.into_iter().filter(|m| m.len() > 1) {
            let mut cur = *members.iter().max_by_key(|&&i| rank(i)).unwrap();
            loop {
                self.critical[cur] = true;
                let Some(&p) = self.before[cur]
                    .iter()
                    .filter(|&&p| ok[p])
                    .max_by_key(|&&p| rank(p))
                else {
                    break;
                };
                self.critical_edges.insert((p, cur));
                cur = p;
            }
        }
    }

    pub fn node(&self, key: &str) -> Option<usize> {
        self.by_key.get(key).copied()
    }

    /// The tasks with an ID.
    pub fn holders(&self, id: &str) -> &[usize] {
        self.by_id.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn has_id(&self, id: &str) -> bool {
        self.by_id.contains_key(id)
    }

    /// Open, and waiting for an open task.
    pub fn blocked(&self, i: usize) -> bool {
        self.nodes[i].open() && self.before[i].iter().any(|&p| self.nodes[p].open())
    }

    /// Open, and an open task waits for it.
    pub fn blocking(&self, i: usize) -> bool {
        self.nodes[i].open() && self.after[i].iter().any(|&w| self.nodes[w].open())
    }

    /// The open tasks an open task waits for.
    pub fn waiting_for(&self, i: usize) -> Vec<usize> {
        if !self.nodes[i].open() {
            return vec![];
        }
        self.before[i]
            .iter()
            .copied()
            .filter(|&p| self.nodes[p].open())
            .collect()
    }

    pub fn in_loop(&self, i: usize) -> bool {
        self.in_loop[i]
    }

    pub fn is_critical(&self, i: usize) -> bool {
        self.critical[i]
    }

    pub fn critical_edge(&self, from: usize, to: usize) -> bool {
        self.critical_edges.contains(&(from, to))
    }

    /// A task and its neighbours: `before` levels of what it waits for and `after` levels of
    /// what waits for it (0: every level).
    pub fn around(&self, i: usize, before: usize, after: usize) -> Vec<usize> {
        let mut out = vec![i];
        let mut seen = HashSet::from([i]);
        for (next, limit) in [(&self.before, before), (&self.after, after)] {
            let mut frontier = vec![i];
            let mut level = 0;
            while !frontier.is_empty() && (limit == 0 || level < limit) {
                let mut more = vec![];
                for v in frontier {
                    for &w in &next[v] {
                        if seen.insert(w) {
                            out.push(w);
                            more.push(w);
                        }
                    }
                }
                frontier = more;
                level += 1;
            }
        }
        out
    }

    /// A new ID: six lowercase letters and digits, used by no task.
    pub fn new_id(&self) -> String {
        new_id(&|c| self.has_id(c))
    }

    /// The tasks a push moves when task `moved`, which ended on `old_end`, is to end on
    /// `new_end` (P20, 3.7). The graph may already hold the moved task's new dates. Nothing
    /// moves when it ends no later than before. Finished tasks, tasks with no dates and tasks in
    /// a loop are left alone, and so is what waits for them.
    pub fn push(
        &self,
        moved: usize,
        old_end: NaiveDate,
        new_end: NaiveDate,
        mode: PushMode,
    ) -> Vec<Move> {
        if mode == PushMode::Off || new_end <= old_end {
            return vec![];
        }
        let movable =
            |w: usize| self.nodes[w].open() && !self.in_loop[w] && self.nodes[w].from().is_some();
        let mut reach = HashSet::from([moved]);
        let mut q = VecDeque::from([moved]);
        while let Some(p) = q.pop_front() {
            for &w in &self.after[p] {
                if movable(w) && reach.insert(w) {
                    q.push_back(w);
                }
            }
        }
        // In order, so a task is worked out after everything it waits for.
        let mut indeg: HashMap<usize, usize> = reach
            .iter()
            .map(|&w| {
                (
                    w,
                    self.before[w].iter().filter(|p| reach.contains(p)).count(),
                )
            })
            .collect();
        let mut q = VecDeque::from([moved]);
        // How far each moved task moves, and where it ends then.
        let mut shift: HashMap<usize, i64> =
            HashMap::from([(moved, (new_end - old_end).num_days())]);
        let mut ends: HashMap<usize, NaiveDate> = HashMap::from([(moved, new_end)]);
        let mut out = vec![];
        while let Some(v) = q.pop_front() {
            if v != moved {
                let pushed: Vec<usize> = self.before[v]
                    .iter()
                    .copied()
                    .filter(|p| shift.contains_key(p))
                    .collect();
                let s = match mode {
                    PushMode::KeepGaps => pushed.iter().map(|p| shift[p]).max().unwrap_or(0),
                    _ => pushed
                        .iter()
                        .filter_map(|p| ends.get(p))
                        .max()
                        .zip(self.nodes[v].from())
                        .map(|(req, from)| (*req + Duration::days(1) - from).num_days().max(0))
                        .unwrap_or(0),
                };
                if s > 0 {
                    shift.insert(v, s);
                    if let Some(e) = self.nodes[v].end() {
                        ends.insert(v, e + Duration::days(s));
                    }
                    out.push(Move { node: v, days: s });
                }
            }
            for &w in &self.after[v] {
                if let Some(d) = indeg.get_mut(&w) {
                    *d -= 1;
                    if *d == 0 {
                        q.push_back(w);
                    }
                }
            }
        }
        out
    }

    /// The problems on one note's lines, as diagnostics for the editor.
    pub fn diagnostics(&self, path: &str) -> Vec<Diagnostic> {
        self.problems
            .iter()
            .filter(|p| p.path == path)
            .map(|p| {
                let raw = self
                    .node(&p.key)
                    .map(|i| self.nodes[i].raw.as_str())
                    .unwrap_or("");
                let (col, end) = span(raw, p.kind, &p.id);
                Diagnostic {
                    line: p.line,
                    col,
                    end_line: p.line,
                    end_col: end,
                    severity: Severity::Warning,
                    message: p.message.clone(),
                    source: "tasks",
                    key: None,
                    code: None,
                }
            })
            .collect()
    }
}

/// Where a problem's ID is on its line, in UTF-16 columns: in the `dependsOn` field for an
/// unknown ID or a task waiting for itself, else in the ID field. The whole line when the ID
/// cannot be found.
fn span(raw: &str, kind: &str, id: &str) -> (u32, u32) {
    let marks: &[&str] = if matches!(kind, "unknown_id" | "self") {
        &["⛔", "dependsOn::", "dependson::"]
    } else {
        &["🆔", "id::"]
    };
    let u16 = |b: usize| raw[..b].encode_utf16().count() as u32;
    for m in marks {
        if let Some(at) = raw.find(m)
            && !id.is_empty()
            && let Some(rel) = raw[at..].find(id)
        {
            let start = at + rel;
            return (u16(start), u16(start + id.len()));
        }
    }
    let first = raw.len() - raw.trim_start().len();
    (u16(first), u16(raw.len()))
}

/// A new ID of six lowercase letters and digits that `taken` does not know.
pub fn new_id(taken: &dyn Fn(&str) -> bool) -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    loop {
        let bytes = uuid::Uuid::new_v4();
        let id: String = bytes.as_bytes()[..6]
            .iter()
            .map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char)
            .collect();
        if !taken(&id) {
            return id;
        }
    }
}

/// The problems on a note's task lines as it is now (perhaps not yet saved), against the rest
/// of the vault as indexed.
pub fn lint_note(
    index: &Index,
    cfg: &TasksConfig,
    path: &str,
    note: &ParsedNote,
) -> Vec<Diagnostic> {
    if !note.items.iter().any(|i| {
        i.task
            .as_ref()
            .is_some_and(|t| t.id.is_some() || !t.depends_on.is_empty())
    }) {
        return vec![];
    }
    build_with(index, cfg, &[(path, note)]).diagnostics(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_markdown;

    fn graph(notes: &[(&str, &str)]) -> TaskGraph {
        let parsed: Vec<(String, ParsedNote)> = notes
            .iter()
            .map(|(p, t)| (p.to_string(), parse_markdown(t)))
            .collect();
        let refs: Vec<(&str, &ParsedNote)> = parsed.iter().map(|(p, n)| (p.as_str(), n)).collect();
        build_with(&Index::default(), &TasksConfig::default(), &refs)
    }

    fn by(g: &TaskGraph, desc: &str) -> usize {
        g.nodes
            .iter()
            .position(|n| n.task.description == desc)
            .unwrap()
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    const PLAN: &str = "# Plan
- [ ] Aims 🆔 aims 📅 2026-12-02
- [ ] Data 🆔 data 📅 2026-12-04
- [ ] Budget 🆔 budget ⛔ aims,data 🛫 2026-12-05 📅 2026-12-08
- [ ] Review 🆔 review ⛔ budget 🛫 2026-12-12 📅 2026-12-14
- [ ] Letter ⛔ budget 🛫 2026-12-09 📅 2026-12-10
- [x] Old 🆔 old ✅ 2026-11-01
- [ ] After old ⛔ old 📅 2026-12-20
";

    #[test]
    fn links_run_both_ways_and_many_to_many() {
        let g = graph(&[("Plan.md", PLAN)]);
        let budget = by(&g, "Budget");
        let names = |v: &[usize]| {
            v.iter()
                .map(|&i| g.nodes[i].task.description.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&g.before[budget]), ["Aims", "Data"]);
        assert_eq!(names(&g.after[budget]), ["Review", "Letter"]);
        assert!(g.blocked(budget));
        assert!(g.blocking(budget));
        // A task that only a finished task holds up is not blocked.
        assert!(!g.blocked(by(&g, "After old")));
        // A finished task is never blocking.
        assert!(!g.blocking(by(&g, "Old")));
        assert!(g.problems.is_empty(), "{:?}", g.problems);
    }

    #[test]
    fn problems_are_found() {
        let g = graph(&[
            (
                "A.md",
                "- [ ] One 🆔 x ⛔ nobody\n- [ ] Two 🆔 x\n- [ ] Self 🆔 me ⛔ me\n",
            ),
            (
                "B.md",
                "- [ ] P 🆔 p ⛔ q\n- [ ] Q 🆔 q ⛔ p\n- [x] Done twice 🆔 x\n",
            ),
        ]);
        let kinds: Vec<(&str, &str, u32)> = g
            .problems
            .iter()
            .map(|p| (p.kind, p.path.as_str(), p.line))
            .collect();
        assert_eq!(
            kinds,
            [
                ("shared_id", "A.md", 0),
                ("unknown_id", "A.md", 0),
                ("shared_id", "A.md", 1),
                ("self", "A.md", 2),
                ("loop", "B.md", 0),
                ("loop", "B.md", 1),
            ]
        );
        let lp = g.problems.iter().find(|p| p.kind == "loop").unwrap();
        assert_eq!(lp.message, "In a loop: P → Q → P");
        let diags = g.diagnostics("A.md");
        let unknown = diags.iter().find(|d| d.message.contains("nobody")).unwrap();
        // The ID itself is marked: "- [ ] One 🆔 x ⛔ " is 17 UTF-16 units (🆔 takes two).
        assert_eq!((unknown.col, unknown.end_col), (17, 23));
    }

    #[test]
    fn the_critical_path_follows_what_ends_last() {
        let g = graph(&[("Plan.md", PLAN)]);
        let crit: Vec<&str> = (0..g.nodes.len())
            .filter(|&i| g.is_critical(i))
            .map(|i| g.nodes[i].task.description.as_str())
            .collect();
        // Review ends last; Budget before it; of Aims and Data, Data ends later.
        assert_eq!(crit, ["Data", "Budget", "Review"]);
        assert!(g.critical_edge(by(&g, "Budget"), by(&g, "Review")));
        assert!(!g.critical_edge(by(&g, "Budget"), by(&g, "Letter")));
        // A pair on its own (a finished prerequisite) is no group of open tasks.
        assert!(!g.is_critical(by(&g, "After old")));
    }

    #[test]
    fn neighbours_to_a_depth() {
        let g = graph(&[("Plan.md", PLAN)]);
        let names = |v: Vec<usize>| {
            let mut n: Vec<String> = v
                .iter()
                .map(|&i| g.nodes[i].task.description.clone())
                .collect();
            n.sort();
            n
        };
        assert_eq!(
            names(g.around(by(&g, "Review"), 1, 1)),
            ["Budget", "Review"]
        );
        assert_eq!(
            names(g.around(by(&g, "Review"), 0, 1)),
            ["Aims", "Budget", "Data", "Review"]
        );
        assert_eq!(
            names(g.around(by(&g, "Aims"), 1, 2)),
            ["Aims", "Budget", "Letter", "Review"]
        );
    }

    #[test]
    fn pushes_use_up_the_slack_or_keep_the_gaps() {
        let g = graph(&[("Plan.md", PLAN)]);
        let budget = by(&g, "Budget");
        let moves = |mode, end: &str| {
            let mut m: Vec<(String, i64)> = g
                .push(budget, d("2026-12-08"), d(end), mode)
                .into_iter()
                .map(|m| (g.nodes[m.node].task.description.clone(), m.days))
                .collect();
            m.sort();
            m
        };
        // Due the 8th; Letter starts the 9th, Review the 12th.
        assert_eq!(
            moves(PushMode::UseSlack, "2026-12-09"),
            [("Letter".to_string(), 1)]
        );
        assert_eq!(
            moves(PushMode::UseSlack, "2026-12-12"),
            [("Letter".into(), 4), ("Review".into(), 1)]
        );
        assert_eq!(
            moves(PushMode::KeepGaps, "2026-12-09"),
            [("Letter".into(), 1), ("Review".into(), 1)]
        );
        assert!(moves(PushMode::Off, "2026-12-12").is_empty());
        // Earlier pulls nothing.
        assert!(moves(PushMode::KeepGaps, "2026-12-07").is_empty());
    }

    #[test]
    fn a_push_goes_down_the_chain_and_takes_the_latest() {
        let g = graph(&[(
            "C.md",
            "- [ ] A 🆔 a 📅 2026-12-01
- [ ] B 🆔 b ⛔ a 🛫 2026-12-02 📅 2026-12-03
- [ ] C 🆔 c 📅 2026-12-10
- [ ] D 🆔 dd ⛔ b,c 🛫 2026-12-11 📅 2026-12-12
- [ ] E ⛔ dd
",
        )]);
        let m: Vec<(String, i64)> = g
            .push(
                by(&g, "A"),
                d("2026-12-01"),
                d("2026-12-09"),
                PushMode::UseSlack,
            )
            .into_iter()
            .map(|m| (g.nodes[m.node].task.description.clone(), m.days))
            .collect();
        // B moves 8 days (to start the 10th, due the 11th); D then needs the 12th: 1 day. E has
        // no dates and stays.
        assert_eq!(m, [("B".to_string(), 8), ("D".to_string(), 1)]);
    }

    #[test]
    fn new_ids_are_six_letters_and_digits() {
        let id = new_id(&|_| false);
        assert_eq!(id.len(), 6);
        assert!(
            id.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        );
    }
}
