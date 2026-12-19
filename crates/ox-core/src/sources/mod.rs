//! Sources (proposal 14): tasks that are not lines in notes, such as a GitHub project's items.
//! Each source has a name (`github:an-org/5`, `github:search/Reviews`) and gives its tasks as
//! `ExternalTask`s, which the index holds beside the files. Queries see them only when they ask
//! (`source is github`); edits to them go to their source, which updates its tasks at once and
//! sends the change on (github/).

use crate::config::TasksConfig;
use crate::tasks::{FieldEdits, ListItem, Priority, StatusType, Task};
use crate::vault::Vault;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// An iteration (a sprint) of a source: its title and its days, first and last included.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Iteration {
    pub id: String,
    pub title: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

/// A task from a source.
#[derive(Serialize, Clone, Debug)]
pub struct ExternalTask {
    /// The source's name.
    pub source: String,
    /// The item's ID in its source.
    pub id: String,
    /// Where it is on the web.
    pub url: Option<String>,
    /// When it last changed there (RFC 3339).
    pub updated: Option<String>,
    /// Its status, as the source's own name for it (`In Progress`), and what that means.
    pub status_name: String,
    pub status_type: StatusType,
    pub iteration: Option<Iteration>,
    /// `owner/repo#12` for an issue or pull request; None for a draft.
    pub reference: Option<String>,
    /// The fields Ox reads: the title as the description, dates, priority, assignees (logins),
    /// the estimate, labels as tags, and the source's other fields.
    pub task: Task,
    /// The task as a list item, for the query code; it has no line.
    #[serde(skip)]
    pub item: ListItem,
}

impl ExternalTask {
    /// A task with its list item made from it.
    pub fn new(source: &str, id: &str, mut task: Task, status_type: StatusType) -> ExternalTask {
        task.status = match status_type {
            StatusType::Done => 'x',
            StatusType::Cancelled => '-',
            StatusType::InProgress => '/',
            _ => ' ',
        };
        ExternalTask {
            source: source.to_string(),
            id: id.to_string(),
            url: None,
            updated: None,
            status_name: String::new(),
            status_type,
            iteration: None,
            reference: None,
            item: ListItem {
                line: 0,
                indent: 0,
                parent: None,
                raw: String::new(),
                text: task.description.clone(),
                heading: None,
                task: Some(task.clone()),
            },
            task,
        }
    }

    /// Make the list item match the task again, after a change to it.
    pub fn sync_item(&mut self) {
        self.item.text = self.task.description.clone();
        self.item.task = Some(self.task.clone());
    }
}

/// A source's tasks, as the index holds them.
#[derive(Serialize, Clone, Debug, Default)]
pub struct SourceTasks {
    pub name: String,
    /// What to call it: the project's title, or the search's name.
    pub title: String,
    pub tasks: Vec<ExternalTask>,
    /// Its iterations, in order.
    pub iterations: Vec<Iteration>,
    /// Its status names in the source's order (a project's Status options), for a board.
    pub statuses: Vec<String>,
    /// When it was last read from the source (RFC 3339).
    pub pulled: Option<String>,
}

/// Whether a source name is matched by a name in a query: `any`, the whole name, or its kind
/// (`github` for `github:an-org/5`). `notes` is the vault's own tasks (source None).
pub fn source_matches(source: Option<&str>, wanted: &str) -> bool {
    let w = wanted.trim().to_lowercase();
    match (source, w.as_str()) {
        (_, "any" | "all") => true,
        (None, "notes" | "vault") => true,
        (None, _) => false,
        (Some(_), "notes" | "vault") => false,
        (Some(s), w) => {
            let s = s.to_lowercase();
            s == w || s.strip_prefix(w).is_some_and(|r| r.starts_with(':'))
        }
    }
}

/// One field of an item changed by an edit: what it was and what it is now. Fields are
/// `title`, `status` (a status type: `DONE`), `status_name` (the source's own: `Backlog`),
/// `iteration` (its title), `priority`, `start`, `scheduled`, `due`,
/// `assignees` (a list), `estimate`, and `field:<key>` for the others.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Change {
    pub field: String,
    pub before: Value,
    pub after: Value,
}

/// What a source does with edits to its tasks (github/).
pub trait Source: Send + Sync {
    /// Whether it serves the source of this name.
    fn handles(&self, name: &str) -> bool;
    /// The source's own name for a status type (a project's `Done` option), for a task moving
    /// to it. None: it has none, and the task cannot move there.
    fn status_option(&self, v: &Vault, name: &str, to: StatusType) -> Option<String>;
    /// What one of the source's statuses (a project's `Backlog` option) is, for a task moved
    /// to it by name. None: it has no such status.
    fn status_type_of(&self, _v: &Vault, _name: &str, _option: &str) -> Option<StatusType> {
        None
    }
    /// Whether a field can be changed in this source (an issue search's are mostly read-only).
    fn can_change(&self, _v: &Vault, _name: &str, _field: &str) -> bool {
        true
    }
    /// Send changes to an item on: queue them, to be pushed. Returns how many changes wait.
    fn queue(&self, v: &Vault, name: &str, id: &str, changes: &[Change]) -> Result<usize, String>;
}

/// What an edit to a task from a source did.
#[derive(Serialize, Debug, Default)]
pub struct Edited {
    pub written: bool,
    /// The edits that take it back.
    pub undo: Value,
    /// Changes waiting to be sent, in this source.
    pub pending: usize,
    pub changes: Vec<Change>,
}

fn date_value(d: Option<NaiveDate>) -> Value {
    d.map(|d| json!(d.format("%Y-%m-%d").to_string()))
        .unwrap_or(Value::Null)
}

fn parse_date(field: &str, v: &Option<String>) -> Result<Option<NaiveDate>, String> {
    match v.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(s) => NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .map(Some)
            .map_err(|_| format!("not a date for {field}: {s:?}")),
    }
}

/// Apply edits to a task from a source, as `tasks::set_fields` does to a line. `option` names
/// the source's status for a status type, and `kind` the type of one of its statuses (for
/// `status_name`, a move between statuses by name). Returns what changed.
pub fn apply(
    e: &mut ExternalTask,
    edits: &FieldEdits,
    cfg: &TasksConfig,
    option: &dyn Fn(StatusType) -> Option<String>,
    kind: &dyn Fn(&str) -> Option<StatusType>,
    iterations: &[Iteration],
) -> Result<Vec<Change>, String> {
    let mut out = vec![];
    let mut change = |field: &str, before: Value, after: Value| {
        if before != after {
            out.push(Change {
                field: field.to_string(),
                before,
                after,
            });
        }
    };
    if edits
        .recurrence
        .as_deref()
        .is_some_and(|r| !r.trim().is_empty())
    {
        return Err("a task from a source cannot repeat: give it a note of its own".into());
    }
    if edits.remind.as_ref().is_some_and(|r| r.is_some()) {
        return Err("a reminder needs a task line in a note".into());
    }
    let t = &mut e.task;
    if let Some(d) = &edits.description {
        let d = d.split_whitespace().collect::<Vec<_>>().join(" ");
        if d.is_empty() {
            return Err("the title is empty".into());
        }
        change("title", json!(t.description), json!(d));
        t.description = d;
    }
    if let Some(p) = &edits.priority {
        let p = Priority::parse(p).ok_or_else(|| format!("unknown priority {p:?}"))?;
        change("priority", json!(t.priority.name()), json!(p.name()));
        t.priority = p;
    }
    for (field, value) in [
        ("start", &edits.start),
        ("scheduled", &edits.scheduled),
        ("due", &edits.due),
    ] {
        let Some(value) = value else { continue };
        let d = parse_date(field, value)?;
        let slot = match field {
            "start" => &mut t.start,
            "scheduled" => &mut t.scheduled,
            _ => &mut t.due,
        };
        change(field, date_value(*slot), date_value(d));
        *slot = d;
    }
    if let Some(names) = &edits.assignees {
        let names: Vec<String> = names
            .iter()
            .map(|n| crate::people::bare_name(n))
            .filter(|n| !n.is_empty())
            .collect();
        change("assignees", json!(t.assignees), json!(names));
        t.assignees = names;
    }
    if let Some(v) = &edits.estimate {
        let v = v.as_deref().map(str::trim).filter(|v| !v.is_empty());
        if let Some(v) = v
            && crate::team::parse_hours(v, 8.0).is_none()
        {
            return Err(format!("not an estimate (try 4h, 90m, 1.5d): {v:?}"));
        }
        change("estimate", json!(t.estimate), json!(v));
        t.estimate = v.map(str::to_string);
    }
    if let Some(it) = &edits.iteration {
        let to = match it.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
            None => None,
            Some(name) => Some(
                iterations
                    .iter()
                    .find(|i| i.title.eq_ignore_ascii_case(name) || i.id == name)
                    .cloned()
                    .ok_or_else(|| format!("this source has no iteration {name:?}"))?,
            ),
        };
        let title =
            |i: &Option<Iteration>| i.as_ref().map(|i| json!(i.title)).unwrap_or(Value::Null);
        change("iteration", title(&e.iteration), title(&to));
        e.iteration = to;
    }
    if let Some(fields) = &edits.fields {
        for (k, v) in fields {
            let v = v.as_deref().map(str::trim).filter(|v| !v.is_empty());
            let at = t.fields.iter().position(|f| f.key.eq_ignore_ascii_case(k));
            let before = at.map(|i| json!(t.fields[i].value)).unwrap_or(Value::Null);
            change(&format!("field:{k}"), before, json!(v));
            match (at, v) {
                (Some(i), Some(v)) => t.fields[i].value = v.to_string(),
                (Some(i), None) => {
                    t.fields.remove(i);
                }
                (None, Some(v)) => t.fields.push(crate::tasks::Field {
                    key: k.clone(),
                    value: v.to_string(),
                }),
                (None, None) => {}
            }
        }
    }
    if let Some(name) = edits.status_name.as_deref().map(str::trim) {
        if edits.status.is_some() {
            return Err("give a status or a status name, not both".into());
        }
        if name != e.status_name {
            let to = kind(name).ok_or_else(|| format!("this source has no status {name:?}"))?;
            change("status_name", json!(e.status_name), json!(name));
            e.status_type = to;
            e.status_name = name.to_string();
            t.status = match to {
                StatusType::Done => 'x',
                StatusType::Cancelled => '-',
                StatusType::InProgress => '/',
                _ => ' ',
            };
        }
    }
    if let Some(s) = &edits.status {
        let mut chars = s.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else {
            return Err(format!("a status is one character, not {s:?}"));
        };
        let to = crate::tasks::status_of(cfg, c).0;
        if to != e.status_type {
            let name = option(to).ok_or_else(|| {
                format!("this source has no status for {}", to.name().to_lowercase())
            })?;
            change("status", json!(e.status_type.name()), json!(to.name()));
            e.status_type = to;
            e.status_name = name;
            t.status = c;
        }
    }
    e.sync_item();
    Ok(out)
}

/// The edits that take changes back.
pub fn undo_edits(changes: &[Change]) -> Value {
    edits_from(changes, true)
}

/// Changes as edits (`tasks::FieldEdits`' JSON): to the values they had (`before`), or to
/// the values they were changed to.
pub fn edits_from(changes: &[Change], before: bool) -> Value {
    let mut o = serde_json::Map::new();
    let mut fields = serde_json::Map::new();
    for c in changes {
        let value = if before { &c.before } else { &c.after };
        match c.field.as_str() {
            "title" => {
                o.insert("description".into(), value.clone());
            }
            "status" => {
                let sym = match value.as_str() {
                    Some("DONE") => "x",
                    Some("CANCELLED") => "-",
                    Some("IN_PROGRESS") => "/",
                    _ => " ",
                };
                o.insert("status".into(), json!(sym));
            }
            "assignees" => {
                o.insert("assignees".into(), value.clone());
            }
            "status_name" => {
                o.insert("status_name".into(), value.clone());
            }
            f => match f.strip_prefix("field:") {
                Some(k) => {
                    fields.insert(k.to_string(), value.clone());
                }
                None => {
                    o.insert(f.to_string(), value.clone());
                }
            },
        }
    }
    if !fields.is_empty() {
        o.insert("fields".into(), Value::Object(fields));
    }
    Value::Object(o)
}

/// The status a click moves a task from a source to: done, or back to to do.
pub fn toggled(st: StatusType) -> &'static str {
    if st.is_done() { " " } else { "x" }
}

/// A source kept in memory alone, for tests: edits change the index and wait, never sent.
#[derive(Default)]
pub struct Memory {
    pub queued: parking_lot::Mutex<Vec<(String, Change)>>,
}

impl Source for Memory {
    fn handles(&self, name: &str) -> bool {
        name.starts_with("memory:")
    }
    fn status_option(&self, _v: &Vault, _name: &str, to: StatusType) -> Option<String> {
        match to {
            StatusType::Done => Some("Done".into()),
            StatusType::InProgress => Some("Doing".into()),
            StatusType::Todo => Some("To do".into()),
            _ => None,
        }
    }
    fn queue(
        &self,
        _v: &Vault,
        _name: &str,
        id: &str,
        changes: &[Change],
    ) -> Result<usize, String> {
        let mut q = self.queued.lock();
        q.extend(changes.iter().map(|c| (id.to_string(), c.clone())));
        Ok(q.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_names_match_by_kind_or_whole() {
        assert!(source_matches(None, "notes"));
        assert!(source_matches(None, "any"));
        assert!(!source_matches(None, "github"));
        assert!(source_matches(Some("github:an-org/5"), "github"));
        assert!(source_matches(Some("github:an-org/5"), "GitHub:an-org/5"));
        assert!(!source_matches(Some("github:an-org/5"), "github:an-org/6"));
        assert!(!source_matches(Some("github:an-org/5"), "git"));
        assert!(!source_matches(Some("github:an-org/5"), "notes"));
    }

    fn memory_vault() -> (
        tempfile::TempDir,
        std::sync::Arc<Vault>,
        std::sync::Arc<Memory>,
    ) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("Note.md"), "- [ ] a note's task\n").unwrap();
        let v = Vault::open(d.path()).unwrap();
        let m = std::sync::Arc::new(Memory::default());
        v.add_source(m.clone());
        let t = Task {
            description: "Ship it".into(),
            assignees: vec!["jane".into()],
            ..Default::default()
        };
        let mut e = ExternalTask::new("memory:board", "I1", t, StatusType::Todo);
        e.status_name = "To do".into();
        v.set_source_tasks(
            "memory:board",
            Some(SourceTasks {
                name: "memory:board".into(),
                title: "Board".into(),
                tasks: vec![e],
                ..Default::default()
            }),
        );
        (d, v, m)
    }

    fn item(v: &Vault) -> ExternalTask {
        v.index().sources["memory:board"].tasks[0].clone()
    }

    #[test]
    fn edits_change_the_task_at_once_and_wait_to_be_sent() {
        let (_d, v, m) = memory_vault();
        let call = |method: &str, p: Value| crate::rpc::dispatch(&v, method, p).unwrap();
        let r = call(
            "tasks.set_fields",
            json!({ "source": "memory:board", "id": "I1", "fields": { "due": "2026-12-20", "assignees": ["Joe"], "estimate": "3h", "fields": { "epic": "Login" } } }),
        );
        assert_eq!(r["written"], true);
        assert_eq!(r["pending"], 4);
        let e = item(&v);
        assert_eq!(e.task.due, NaiveDate::from_ymd_opt(2026, 12, 20));
        assert_eq!(e.task.assignees, vec!["Joe"]);
        assert_eq!(e.task.estimate.as_deref(), Some("3h"));
        assert_eq!(
            e.item.task.as_ref().unwrap().estimate.as_deref(),
            Some("3h")
        );
        // The undo takes every field back.
        assert_eq!(
            r["undo"],
            json!({ "due": null, "assignees": ["jane"], "estimate": null, "fields": { "epic": null } })
        );
        call(
            "tasks.set_fields",
            json!({ "source": "memory:board", "id": "I1", "fields": r["undo"] }),
        );
        let e = item(&v);
        assert_eq!(
            (e.task.due, e.task.assignees.clone(), e.task.fields.len()),
            (None, vec!["jane".to_string()], 0)
        );
        // Ticking moves it to the source's done status, and again back.
        let r = call(
            "tasks.toggle",
            json!({ "source": "memory:board", "id": "I1" }),
        );
        assert_eq!(r["changes"][0]["after"], "DONE");
        assert_eq!(
            (item(&v).status_type, item(&v).status_name.as_str()),
            (StatusType::Done, "Done")
        );
        call(
            "tasks.toggle",
            json!({ "source": "memory:board", "id": "I1" }),
        );
        assert_eq!(item(&v).status_type, StatusType::Todo);
        call(
            "tasks.set_date",
            json!({ "source": "memory:board", "id": "I1", "field": "start", "date": "2026-12-01" }),
        );
        assert_eq!(item(&v).task.start, NaiveDate::from_ymd_opt(2026, 12, 1));
        // Nothing changed: nothing written or queued.
        let before = m.queued.lock().len();
        let r = call(
            "tasks.set_fields",
            json!({ "source": "memory:board", "id": "I1", "fields": { "assignees": ["jane"] } }),
        );
        assert_eq!(r["written"], false);
        assert_eq!(m.queued.lock().len(), before);
        // What a source cannot hold is refused, and the task is left as it was.
        for bad in [
            json!({ "recurrence": "every week" }),
            json!({ "remind": "2026-12-01" }),
            json!({ "status": "-" }),
            json!({ "due": "soon" }),
        ] {
            let e = crate::rpc::dispatch(
                &v,
                "tasks.set_fields",
                json!({ "source": "memory:board", "id": "I1", "fields": bad }),
            );
            assert!(e.is_err(), "{bad}");
        }
        assert!(
            crate::rpc::dispatch(
                &v,
                "tasks.toggle",
                json!({ "source": "memory:board", "id": "nope" })
            )
            .is_err()
        );
        assert!(
            crate::rpc::dispatch(
                &v,
                "tasks.toggle",
                json!({ "source": "github:x/1", "id": "I1" })
            )
            .is_err()
        );
        // Queries see it when they ask, and a note's task edits are as before.
        let q = call(
            "tasks.query",
            json!({ "query": "source is memory", "path": null }),
        );
        assert_eq!(q["total"], 1);
        assert_eq!(q["groups"][0]["tasks"][0]["path"], "Board");
        let q = call("tasks.query", json!({ "query": "not done", "path": null }));
        assert_eq!(q["total"], 1);
        assert_eq!(q["groups"][0]["tasks"][0]["path"], "Note.md");
    }
}
