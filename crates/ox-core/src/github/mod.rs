//! The GitHub source (proposal 14): GitHub Projects and issue searches as tasks beside the
//! vault's own. Each device pulls its own copy into a cache outside the notes and the index
//! holds it as a source's tasks (sources/); edits made in Ox wait in a queue and are pushed,
//! each checked first against the value it was based on, so a change made on GitHub meanwhile
//! is never overwritten silently.
//!
//! Projects are read and changed through GraphQL's `projectV2`, whose shapes are settled;
//! issues (their titles, assignees and state) and searches through REST, searches with
//! conditional requests so an unchanged one costs nothing.
//!
//! `[plugins.github]` holds the projects with the mapping of their fields to Ox's, and the
//! searches; the token and the API's address are this device's own (`config::DEVICE_KEYS`).

mod client;
mod items;
mod sync;
#[cfg(test)]
mod tests;
pub mod writer;

pub use client::{Client, Problem};
pub use items::{
    companions, find_item, from_line, new_item, note_ticket, set_project, set_search, ticket_key,
};
pub use sync::{
    add_item_to_project, cache_dir, create_issue, drop_edit, list_projects, load_cache, new_draft,
    on_config, project_fields, propose, pull, push, push_mine, set_new_item_fields, status,
};

use crate::sources::{Change, ExternalTask, Iteration, SourceTasks};
use crate::tasks::{Field, Priority, StatusType, Task};
use crate::vault::Vault;
use chrono::{Duration, NaiveDate};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// The GitHub API, unless this device sets another (GitHub Enterprise, or a test's).
pub const DEFAULT_API: &str = "https://api.github.com";

/// `[plugins.github]`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Minutes between pulls while Ox is open; 0: only on `github:sync`.
    pub interval: u32,
    pub projects: Vec<ProjectConfig>,
    pub searches: Vec<SearchConfig>,
    /// This device's token (a device key).
    pub token: String,
    /// The API's address (a device key): `https://api.github.com`, or a GitHub Enterprise
    /// server's `https://host/api/v3`.
    pub api: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            interval: 10,
            projects: vec![],
            searches: vec![],
            token: String::new(),
            api: String::new(),
        }
    }
}

/// A project's options mapped to Ox's values: `{ field = "Priority", P0 = "highest", … }`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct OptionMap {
    pub field: String,
    #[serde(flatten)]
    pub values: BTreeMap<String, String>,
}

/// One project, `[[plugins.github.projects]]`, with its fields mapped to Ox's.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ProjectConfig {
    /// A user or an organisation.
    pub owner: String,
    pub number: u64,
    /// The single-select field of statuses.
    pub status: String,
    /// Its options that mean each status type. Options in none of them are "to do".
    pub todo: Vec<String>,
    pub in_progress: Vec<String>,
    pub done: Vec<String>,
    pub cancelled: Vec<String>,
    /// A single-select field of priorities: option → highest, high, medium, low, lowest.
    pub priority: Option<OptionMap>,
    /// A number field of hours, or a single-select field of sizes: option → `4h`, `1d`.
    pub estimate: Option<OptionMap>,
    /// Date fields.
    pub start: String,
    pub due: String,
    pub scheduled: String,
    /// The iteration field.
    pub iteration: String,
    /// Where `github:task-to-item` makes issues (`owner/repo`); empty: drafts.
    pub repository: String,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        ProjectConfig {
            owner: String::new(),
            number: 0,
            status: "Status".into(),
            todo: vec![],
            in_progress: vec!["In Progress".into(), "In progress".into()],
            done: vec!["Done".into()],
            cancelled: vec![],
            priority: None,
            estimate: None,
            start: String::new(),
            due: String::new(),
            scheduled: String::new(),
            iteration: String::new(),
            repository: String::new(),
        }
    }
}

impl ProjectConfig {
    pub fn source(&self) -> String {
        format!("github:{}/{}", self.owner, self.number)
    }

    /// What an option of the status field means.
    pub fn status_type(&self, option: &str) -> StatusType {
        let is = |l: &Vec<String>| l.iter().any(|o| o.eq_ignore_ascii_case(option));
        if is(&self.done) {
            StatusType::Done
        } else if is(&self.cancelled) {
            StatusType::Cancelled
        } else if is(&self.in_progress) {
            StatusType::InProgress
        } else {
            StatusType::Todo
        }
    }

    /// The option a status type is, among the field's options (in their order).
    pub fn option_for(&self, to: StatusType, options: &[String]) -> Option<String> {
        let first_of = |l: &Vec<String>| {
            l.iter()
                .find_map(|o| options.iter().find(|x| x.eq_ignore_ascii_case(o)).cloned())
        };
        match to {
            StatusType::Done => first_of(&self.done),
            StatusType::Cancelled => first_of(&self.cancelled),
            StatusType::InProgress => first_of(&self.in_progress),
            StatusType::Todo => first_of(&self.todo).or_else(|| {
                options
                    .iter()
                    .find(|o| self.status_type(o) == StatusType::Todo)
                    .cloned()
            }),
            StatusType::NonTask => None,
        }
    }

    /// The fields Ox reads as its own (the rest become a task's other fields).
    fn mapped(&self) -> Vec<&str> {
        let mut out = vec![self.status.as_str()];
        for f in [&self.start, &self.due, &self.scheduled, &self.iteration] {
            out.push(f);
        }
        if let Some(p) = &self.priority {
            out.push(&p.field);
        }
        if let Some(e) = &self.estimate {
            out.push(&e.field);
        }
        out.retain(|f| !f.is_empty());
        out
    }
}

/// An issue search, `[[plugins.github.searches]]`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SearchConfig {
    pub name: String,
    /// GitHub's search syntax: `is:open is:pr review-requested:@me`.
    pub query: String,
}

impl SearchConfig {
    pub fn source(&self) -> String {
        format!("github:search/{}", self.name)
    }
}

impl Settings {
    pub fn from_config(cfg: &crate::config::Config) -> (Settings, Option<String>) {
        match cfg.plugins.get("github") {
            None => (Settings::default(), None),
            Some(v) => match serde_json::from_value::<Settings>(v.clone()) {
                Ok(s) => (s, None),
                Err(e) => (
                    Settings::default(),
                    Some(format!("[plugins.github] in .ox/config.toml: {e}")),
                ),
            },
        }
    }

    pub fn api(&self) -> String {
        let a = self.api.trim().trim_end_matches('/');
        if a.is_empty() {
            DEFAULT_API.to_string()
        } else {
            a.to_string()
        }
    }

    pub fn project(&self, source: &str) -> Option<&ProjectConfig> {
        self.projects.iter().find(|p| p.source() == source)
    }

    pub fn search(&self, source: &str) -> Option<&SearchConfig> {
        self.searches.iter().find(|s| s.source() == source)
    }
}

pub fn settings(v: &Vault) -> Settings {
    Settings::from_config(&v.config()).0
}

/// Whether the GitHub plugin is on (`[plugins.github] enabled`; it is off unless switched on).
pub fn enabled(v: &Vault) -> bool {
    v.config()
        .plugins
        .get("github")
        .and_then(|p| p.get("enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------------------------
// A project's fields, as read from GitHub

/// A field of a project: its ID, its kind (`SINGLE_SELECT`, `DATE`, `NUMBER`, `TEXT`,
/// `ITERATION`…), and its options or iterations.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ProjectField {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// Option name → ID, in order.
    pub options: Vec<(String, String)>,
    pub iterations: Vec<Iteration>,
}

/// What a pull learns of a project besides its items: its ID, title and fields.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ProjectMeta {
    pub id: String,
    pub title: String,
    pub url: String,
    pub fields: Vec<ProjectField>,
}

impl ProjectMeta {
    pub fn field(&self, name: &str) -> Option<&ProjectField> {
        self.fields
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))
    }

    /// Read GraphQL's `projectV2 { id title url fields { … } }`.
    pub fn parse(p: &Value) -> ProjectMeta {
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let mut fields = vec![];
        for f in p["fields"]["nodes"].as_array().into_iter().flatten() {
            if f["id"].is_null() {
                continue;
            }
            let options = f["options"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|o| (s(&o["name"]), s(&o["id"])))
                .collect();
            let mut iterations: Vec<Iteration> = ["iterations", "completedIterations"]
                .iter()
                .flat_map(|k| {
                    f["configuration"][k]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                })
                .filter_map(|i| iteration(&i))
                .collect();
            iterations.sort_by_key(|i| i.start);
            fields.push(ProjectField {
                id: s(&f["id"]),
                name: s(&f["name"]),
                kind: s(&f["dataType"]),
                options,
                iterations,
            });
        }
        ProjectMeta {
            id: s(&p["id"]),
            title: s(&p["title"]),
            url: s(&p["url"]),
            fields,
        }
    }
}

/// An iteration from GraphQL: `{ id|iterationId, title, startDate, duration }`.
fn iteration(i: &Value) -> Option<Iteration> {
    let start = NaiveDate::parse_from_str(i["startDate"].as_str()?, "%Y-%m-%d").ok()?;
    let days = i["duration"].as_i64().unwrap_or(14).max(1);
    Some(Iteration {
        id: i["id"]
            .as_str()
            .or_else(|| i["iterationId"].as_str())?
            .to_string(),
        title: i["title"].as_str().unwrap_or("").to_string(),
        start,
        end: start + Duration::days(days - 1),
    })
}

fn date(v: &Value) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(v.as_str()?.get(..10)?, "%Y-%m-%d").ok()
}

fn logins(v: &Value) -> Vec<String> {
    v["nodes"]
        .as_array()
        .or_else(|| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|a| a["login"].as_str().map(str::to_string))
        .collect()
}

fn labels(v: &Value) -> Vec<String> {
    v["nodes"]
        .as_array()
        .or_else(|| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|a| a["name"].as_str())
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join("-"))
        .collect()
}

/// A field value of an item, as text (for other fields) and as the raw value.
fn value_text(v: &Value) -> Option<String> {
    match v["__typename"].as_str()? {
        "ProjectV2ItemFieldTextValue" => v["text"].as_str().map(str::to_string),
        "ProjectV2ItemFieldNumberValue" => v["number"].as_f64().map(|n| {
            if n.fract() == 0.0 {
                format!("{}", n as i64)
            } else {
                n.to_string()
            }
        }),
        "ProjectV2ItemFieldDateValue" => v["date"].as_str().map(str::to_string),
        "ProjectV2ItemFieldSingleSelectValue" => v["name"].as_str().map(str::to_string),
        "ProjectV2ItemFieldIterationValue" => v["title"].as_str().map(str::to_string),
        _ => None,
    }
}

/// A project's item (GraphQL's `ProjectV2Item`) as a task, read through the mapping. None for
/// an archived item, or one without content.
pub fn project_task(p: &ProjectConfig, meta: &ProjectMeta, node: &Value) -> Option<ExternalTask> {
    if node["isArchived"].as_bool() == Some(true) {
        return None;
    }
    let id = node["id"].as_str()?;
    let content = &node["content"];
    let kind = content["__typename"].as_str().unwrap_or("");
    let mut values: HashMap<String, &Value> = HashMap::new();
    for fv in node["fieldValues"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if let Some(name) = fv["field"]["name"].as_str() {
            values.insert(name.to_lowercase(), fv);
        }
    }
    let get = |name: &str| -> Option<&Value> {
        (!name.is_empty())
            .then(|| values.get(&name.to_lowercase()).copied())
            .flatten()
    };
    let mut t = Task {
        description: content["title"]
            .as_str()
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default(),
        assignees: logins(&content["assignees"]),
        tags: labels(&content["labels"]),
        ..Default::default()
    };
    if t.description.is_empty() {
        t.description = "(untitled)".into();
    }
    t.start = get(&p.start).and_then(|v| date(&v["date"]));
    t.due = get(&p.due).and_then(|v| date(&v["date"]));
    t.scheduled = get(&p.scheduled).and_then(|v| date(&v["date"]));
    if let Some(pm) = &p.priority
        && let Some(name) = get(&pm.field).and_then(|v| v["name"].as_str())
    {
        t.priority = pm
            .values
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .and_then(|(_, v)| Priority::parse(v))
            .unwrap_or_default();
    }
    if let Some(em) = &p.estimate
        && let Some(v) = get(&em.field)
    {
        t.estimate = match v["__typename"].as_str() {
            Some("ProjectV2ItemFieldNumberValue") => {
                v["number"].as_f64().map(crate::team::format_hours)
            }
            _ => v["name"].as_str().and_then(|name| {
                em.values
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(name))
                    .map(|(_, h)| h.clone())
            }),
        };
    }
    // Every other field with a value, in the project's order.
    let mapped: Vec<String> = p.mapped().iter().map(|m| m.to_lowercase()).collect();
    for f in &meta.fields {
        let key = f.name.to_lowercase();
        // GitHub's own (Title, Assignees, Labels, Repository…) are read from the content.
        let own = !matches!(
            f.kind.as_str(),
            "TEXT" | "NUMBER" | "DATE" | "SINGLE_SELECT" | "ITERATION"
        );
        if own || mapped.contains(&key) {
            continue;
        }
        if let Some(text) = values.get(&key).and_then(|v| value_text(v)) {
            t.fields.push(Field {
                key: f.name.clone(),
                value: text,
            });
        }
    }
    let status_name = get(&p.status)
        .and_then(|v| v["name"].as_str())
        .unwrap_or("")
        .to_string();
    let status_type = if status_name.is_empty() {
        match content["state"].as_str() {
            Some("CLOSED") | Some("MERGED") => StatusType::Done,
            _ => StatusType::Todo,
        }
    } else {
        p.status_type(&status_name)
    };
    let mut e = ExternalTask::new(&p.source(), id, t, status_type);
    e.status_name = status_name;
    e.updated = node["updatedAt"].as_str().map(str::to_string);
    e.url = content["url"].as_str().map(str::to_string);
    e.reference = match (
        content["repository"]["nameWithOwner"].as_str(),
        content["number"].as_u64(),
    ) {
        (Some(r), Some(n)) if kind != "DraftIssue" => Some(format!("{r}#{n}")),
        _ => None,
    };
    e.iteration = get(&p.iteration).and_then(iteration);
    Some(e)
}

/// The tasks of a project, from its fields and its items' nodes.
pub fn project_tasks(p: &ProjectConfig, meta: &ProjectMeta, items: &[Value]) -> SourceTasks {
    SourceTasks {
        name: p.source(),
        title: if meta.title.is_empty() {
            format!("{}/{}", p.owner, p.number)
        } else {
            meta.title.clone()
        },
        tasks: items
            .iter()
            .filter_map(|n| project_task(p, meta, n))
            .collect(),
        iterations: (!p.iteration.is_empty())
            .then(|| meta.field(&p.iteration).map(|f| f.iterations.clone()))
            .flatten()
            .unwrap_or_default(),
        statuses: meta
            .field(&p.status)
            .map(|f| f.options.iter().map(|(n, _)| n.clone()).collect())
            .unwrap_or_default(),
        pulled: None,
    }
}

/// An issue or pull request from REST's search as a task. Its ID is `owner/repo#N`.
pub fn search_task(s: &SearchConfig, item: &Value) -> Option<ExternalTask> {
    let number = item["number"].as_u64()?;
    let repo = item["repository_url"]
        .as_str()?
        .rsplitn(3, '/')
        .take(2)
        .collect::<Vec<_>>();
    let repo = format!("{}/{}", repo.get(1)?, repo.first()?);
    let reference = format!("{repo}#{number}");
    let t = Task {
        description: item["title"]
            .as_str()
            .unwrap_or("(untitled)")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
        assignees: logins(&item["assignees"]),
        tags: labels(&item["labels"]),
        due: item["milestone"]["due_on"]
            .as_str()
            .and_then(|d| date(&json!(d))),
        ..Default::default()
    };
    let closed = item["state"].as_str() == Some("closed");
    let mut e = ExternalTask::new(
        &s.source(),
        &reference,
        t,
        if closed {
            StatusType::Done
        } else {
            StatusType::Todo
        },
    );
    e.status_name = if closed { "Closed" } else { "Open" }.into();
    e.url = item["html_url"].as_str().map(str::to_string);
    e.updated = item["updated_at"].as_str().map(str::to_string);
    e.reference = Some(reference);
    if item.get("pull_request").is_some_and(|p| !p.is_null()) {
        e.task.fields.push(Field {
            key: "kind".into(),
            value: "pull request".into(),
        });
    }
    Some(e)
}

/// A task's value of a field, as `sources::apply` writes it in a change.
pub fn current_value(e: &ExternalTask, field: &str) -> Value {
    let t = &e.task;
    let d = |x: Option<NaiveDate>| {
        x.map(|d| json!(d.format("%Y-%m-%d").to_string()))
            .unwrap_or(Value::Null)
    };
    match field {
        "title" => json!(t.description),
        "status" => json!(e.status_type.name()),
        "status_name" => json!(e.status_name),
        "iteration" => e
            .iteration
            .as_ref()
            .map(|i| json!(i.title))
            .unwrap_or(Value::Null),
        "priority" => json!(t.priority.name()),
        "start" => d(t.start),
        "due" => d(t.due),
        "scheduled" => d(t.scheduled),
        "assignees" => json!(t.assignees),
        "estimate" => json!(t.estimate),
        f => match f.strip_prefix("field:") {
            Some(k) => t
                .fields
                .iter()
                .find(|x| x.key.eq_ignore_ascii_case(k))
                .map(|x| json!(x.value))
                .unwrap_or(Value::Null),
            None => Value::Null,
        },
    }
}

/// Whether two values of a field are the same (assignees in any order and case).
pub fn same_value(field: &str, a: &Value, b: &Value) -> bool {
    if field == "assignees" {
        let norm = |v: &Value| {
            let mut l: Vec<String> = v
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str())
                .map(|x| x.to_lowercase())
                .collect();
            l.sort();
            l
        };
        return norm(a) == norm(b);
    }
    a == b
}

// ---------------------------------------------------------------------------------------------
// State: the queue of edits, conflicts, and what the last pull said

/// An edit waiting to be pushed: the item, the field, the value it was based on, and the new.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Pending {
    pub id: u64,
    pub source: String,
    pub item: String,
    /// The task's title, for the list of pending edits.
    pub title: String,
    pub field: String,
    pub before: Value,
    pub after: Value,
    /// Why the last push of it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Push it even if GitHub's value is not the one it was based on ("Push mine").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub force: bool,
}

/// An edit not pushed because GitHub's value had changed since it was made.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Conflict {
    pub id: u64,
    pub source: String,
    pub item: String,
    pub title: String,
    pub field: String,
    /// GitHub's value now, and the edit's.
    pub theirs: Value,
    pub mine: Value,
}

#[derive(Default)]
pub(crate) struct Inner {
    /// The cache has been read into the index.
    pub loaded: bool,
    pub pending: Vec<Pending>,
    pub next_id: u64,
    pub conflicts: Vec<Conflict>,
    pub last_pull: Option<std::time::Instant>,
    /// When the last pull that worked was (RFC 3339).
    pub pulled_at: Option<String>,
    pub error: Option<String>,
    pub offline: bool,
    /// What pulls learnt of each project, by source.
    pub projects: HashMap<String, ProjectMeta>,
    /// Whether an owner is an organization or a user.
    pub owner_kind: HashMap<String, &'static str>,
    /// The `gh` program's token, once asked for.
    pub gh_token: Option<String>,
}

/// The GitHub plugin's state in the vault.
#[derive(Default)]
pub struct State {
    pub(crate) inner: Mutex<Inner>,
    /// One pull or push at a time.
    pub(crate) busy: Mutex<()>,
}

/// The source of GitHub's tasks for `sources/`: edits change the index's copy and wait in the
/// queue.
pub struct GithubSource;

impl crate::sources::Source for GithubSource {
    fn handles(&self, name: &str) -> bool {
        name.starts_with("github:")
    }

    fn status_option(&self, v: &Vault, name: &str, to: StatusType) -> Option<String> {
        let s = settings(v);
        if s.search(name).is_some() {
            return match to {
                StatusType::Done => Some("Closed".into()),
                StatusType::Todo => Some("Open".into()),
                _ => None,
            };
        }
        let p = s.project(name)?;
        let options: Vec<String> = v
            .index()
            .sources
            .get(name)
            .map(|t| t.statuses.clone())
            .unwrap_or_default();
        p.option_for(to, &options)
    }

    fn status_type_of(&self, v: &Vault, name: &str, option: &str) -> Option<StatusType> {
        let p = settings(v).project(name).cloned()?;
        let known = v
            .index()
            .sources
            .get(name)
            .is_some_and(|t| t.statuses.iter().any(|s| s.eq_ignore_ascii_case(option)));
        known.then(|| p.status_type(option))
    }

    fn can_change(&self, v: &Vault, name: &str, field: &str) -> bool {
        let s = settings(v);
        if s.search(name).is_some() {
            return matches!(field, "assignees" | "status");
        }
        let Some(p) = s.project(name) else {
            return false;
        };
        match field {
            "title" | "status" | "status_name" | "assignees" => true,
            "priority" => p.priority.is_some(),
            "iteration" => !p.iteration.is_empty(),
            "estimate" => p.estimate.is_some(),
            "start" => !p.start.is_empty(),
            "due" => !p.due.is_empty(),
            "scheduled" => !p.scheduled.is_empty(),
            f => f.strip_prefix("field:").is_some_and(|k| {
                let meta = v.github.inner.lock().projects.get(name).cloned();
                meta.and_then(|m| m.field(k).cloned()).is_some_and(|f| {
                    matches!(
                        f.kind.as_str(),
                        "TEXT" | "NUMBER" | "DATE" | "SINGLE_SELECT"
                    )
                })
            }),
        }
    }

    fn queue(&self, v: &Vault, name: &str, id: &str, changes: &[Change]) -> Result<usize, String> {
        let s = settings(v);
        let title = v
            .index()
            .sources
            .get(name)
            .and_then(|t| t.tasks.iter().find(|e| e.id == id))
            .map(|e| e.task.description.clone())
            .unwrap_or_default();
        if s.search(name).is_some()
            && changes.iter().any(|c| c.field == "status")
            && v.index()
                .sources
                .get(name)
                .and_then(|t| t.tasks.iter().find(|e| e.id == id))
                .is_some_and(|e| e.task.fields.iter().any(|f| f.key == "kind"))
        {
            return Err("a pull request is closed or merged on GitHub, not from Ox".into());
        }
        let mut inner = v.github.inner.lock();
        for c in changes {
            // A second edit of the same field keeps the first one's base.
            if let Some(p) = inner
                .pending
                .iter_mut()
                .find(|p| p.source == name && p.item == id && p.field == c.field)
            {
                p.after = c.after.clone();
                p.error = None;
                continue;
            }
            inner.next_id += 1;
            let pid = inner.next_id;
            inner.pending.push(Pending {
                id: pid,
                source: name.to_string(),
                item: id.to_string(),
                title: title.clone(),
                field: c.field.clone(),
                before: c.before.clone(),
                after: c.after.clone(),
                error: None,
                force: false,
            });
        }
        // An edit taken back before it was pushed is no edit.
        inner
            .pending
            .retain(|p| p.force || !same_value(&p.field, &p.before, &p.after));
        let n = inner.pending.len();
        let list = inner.pending.clone();
        drop(inner);
        sync::save_pending(v, &list);
        Ok(n)
    }
}
