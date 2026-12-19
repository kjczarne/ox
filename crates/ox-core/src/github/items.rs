//! What the plugin's commands change: projects and searches in the settings, new items, and
//! notes tied to items through `gh_ticket`.

use super::{
    Problem, ProjectConfig, SearchConfig, add_item_to_project, create_issue, new_draft, settings,
    writer,
};
use crate::sources::{Change, ExternalTask};
use crate::tasks::FieldEdits;
use crate::vault::Vault;
use serde_json::{Value, json};

fn write_settings(
    v: &Vault,
    f: impl FnOnce(Option<&str>) -> Result<String, String>,
) -> Result<(), Problem> {
    let path = ".ox/config.toml";
    let current = std::fs::read_to_string(v.root().join(path)).ok();
    let text = f(current.as_deref()).map_err(|m| Problem::new("invalid", m))?;
    v.write(path, &text, None, true)
        .map_err(|e| Problem::new("invalid", e.to_string()))?;
    v.reload_config();
    Ok(())
}

/// A source leaves: its tasks, its cache and its waiting edits.
fn forget(v: &Vault, source: &str) {
    v.set_source_tasks(source, None);
    let _ = std::fs::remove_file(super::sync::cache_file(v, source));
    let list = {
        let mut inner = v.github.inner.lock();
        inner.pending.retain(|p| p.source != source);
        inner.conflicts.retain(|c| c.source != source);
        inner.projects.remove(source);
        inner.pending.clone()
    };
    super::sync::save_pending(v, &list);
}

/// Add a project or change its mapping (`project`), or take it out (None).
pub fn set_project(
    v: &Vault,
    owner: &str,
    number: u64,
    project: Option<&ProjectConfig>,
) -> Result<Value, Problem> {
    let source = ProjectConfig {
        owner: owner.to_string(),
        number,
        ..Default::default()
    }
    .source();
    write_settings(v, |cur| writer::with_project(cur, owner, number, project))?;
    match project {
        None => forget(v, &source),
        // The mapping is read again from the cache at once; a pull follows.
        Some(p) => {
            let cached = std::fs::read_to_string(super::sync::cache_file(v, &source))
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok());
            if let Some(j) = cached {
                let meta: super::ProjectMeta =
                    serde_json::from_value(j["meta"].clone()).unwrap_or_default();
                let items = j["items"].as_array().cloned().unwrap_or_default();
                let mut tasks = super::project_tasks(p, &meta, &items);
                tasks.pulled = j["pulled"].as_str().map(str::to_string);
                v.set_source_tasks(&source, Some(tasks));
            }
            v.github.inner.lock().last_pull = None;
        }
    }
    Ok(super::status(v))
}

/// Add a search, change it (found by `name`, its name before any rename), or take it out.
pub fn set_search(v: &Vault, name: &str, search: Option<&SearchConfig>) -> Result<Value, Problem> {
    let old = SearchConfig {
        name: name.to_string(),
        ..Default::default()
    }
    .source();
    write_settings(v, |cur| writer::with_search(cur, name, search))?;
    let changed = search.is_none_or(|s| s.source() != old || settings(v).search(&old).is_none());
    if changed {
        forget(v, &old);
    }
    if search.is_some() {
        // A changed query is a new search: pull it again, not conditionally.
        let _ = std::fs::remove_file(super::sync::cache_file(v, &old));
        v.github.inner.lock().last_pull = None;
    }
    Ok(super::status(v))
}

/// Make an item in a project: an issue in `repository` (else the project's), added to the
/// project, or a draft when neither names one. The edits' dates, priority, estimate and
/// assignees are set on it. Returns `{ id, reference, url, skipped }`.
pub fn new_item(
    v: &Vault,
    source: &str,
    title: &str,
    repository: Option<&str>,
    draft: bool,
    edits: &FieldEdits,
) -> Result<Value, Problem> {
    let s = settings(v);
    let p = s
        .project(source)
        .cloned()
        .ok_or_else(|| Problem::new("not_found", format!("no project {source} in the settings")))?;
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err(Problem::new("invalid", "the item needs a title"));
    }
    let repo = if draft {
        String::new()
    } else {
        repository
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .unwrap_or(p.repository.trim())
            .to_string()
    };
    if !repo.is_empty() && repo.split('/').filter(|x| !x.is_empty()).count() != 2 {
        return Err(Problem::new(
            "invalid",
            format!("{repo:?} is not owner/repository"),
        ));
    }
    let assignees = edits.assignees.clone().unwrap_or_default();
    let (id, reference) = if repo.is_empty() {
        (new_draft(v, source, &title)?, None)
    } else {
        let (node, number) = create_issue(v, &repo, &title, &assignees)?;
        (
            add_item_to_project(v, source, &node)?,
            Some(format!("{repo}#{number}")),
        )
    };
    // The rest, as changes from nothing.
    let mut changes = vec![];
    let mut skipped = vec![];
    let mut add = |field: &str, after: Value, mapped: bool| {
        if after.is_null() {
            return;
        }
        if mapped {
            changes.push(Change {
                field: field.into(),
                before: Value::Null,
                after,
            });
        } else {
            skipped.push(field.to_string());
        }
    };
    if let Some(pr) = edits.priority.as_deref().filter(|x| *x != "none") {
        let name = crate::tasks::Priority::parse(pr).map(|x| x.name());
        add("priority", json!(name), p.priority.is_some());
    }
    for (f, d, slot) in [
        ("start", &edits.start, &p.start),
        ("due", &edits.due, &p.due),
        ("scheduled", &edits.scheduled, &p.scheduled),
    ] {
        if let Some(Some(d)) = d.as_ref().map(|x| x.as_deref().filter(|x| !x.is_empty())) {
            add(f, json!(d), !slot.is_empty());
        }
    }
    if let Some(Some(e)) = &edits.estimate {
        add("estimate", json!(e), p.estimate.is_some());
    }
    if repo.is_empty() && !assignees.is_empty() {
        add("assignees", json!(assignees), true);
    }
    let errors = match super::set_new_item_fields(v, source, &id, &changes) {
        Ok(()) => None,
        Err(e) => Some(e.message),
    };
    // So it shows at once.
    super::sync::refresh(v, source, &id);
    let url = v.index().sources.get(source).and_then(|t| {
        t.tasks
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.url.clone())
    });
    Ok(json!({
        "id": id,
        "reference": reference,
        "url": url,
        "skipped": skipped,
        "error": errors,
    }))
}

/// A task line as a new item's title and fields: its description (without `[key:: value]`
/// fields), its dates, priority, estimate and assignees.
pub fn from_line(line: &str) -> Option<(String, FieldEdits)> {
    let t = crate::tasks::parse_task_line(line)?;
    let fields = regex::Regex::new(r"\s*[\[(][A-Za-z][\w-]*::[^\])]*[\])]").expect("regex");
    let title = fields.replace_all(&t.description, "");
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let d = |x: Option<chrono::NaiveDate>| x.map(|d| Some(d.format("%Y-%m-%d").to_string()));
    let edits = FieldEdits {
        priority: Some(t.priority.name().to_string()),
        start: d(t.start),
        due: d(t.due),
        scheduled: d(t.scheduled),
        estimate: t.estimate.clone().map(Some),
        assignees: (!t.assignees.is_empty()).then(|| t.assignees.clone()),
        ..Default::default()
    };
    Some((title, edits))
}

/// A `gh_ticket` as a key to compare: `owner/repo#N` (from a URL of an issue or pull request,
/// lower case), or a project item's ID as it is.
pub fn ticket_key(t: &str) -> Option<String> {
    let t = t.trim().trim_matches(|c| c == '<' || c == '>').trim();
    if t.starts_with("PVTI_") {
        return Some(t.to_string());
    }
    let t = t.split(['?', '#']).collect::<Vec<_>>();
    // A URL: https://host/owner/repo/issues/N (or pull/N).
    if let Some(rest) = t[0].split_once("://").map(|(_, r)| r) {
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() >= 5 && matches!(parts[3], "issues" | "pull") {
            let n: u64 = parts[4].parse().ok()?;
            return Some(format!("{}/{}#{n}", parts[1], parts[2]).to_lowercase());
        }
        return None;
    }
    // owner/repo#N.
    let n: u64 = t.get(1)?.parse().ok()?;
    let repo = t[0];
    (repo.split('/').filter(|x| !x.is_empty()).count() == 2)
        .then(|| format!("{repo}#{n}").to_lowercase())
}

/// The item a ticket names, from any project or search in the index (a project's first).
pub fn find_item(v: &Vault, ticket: &str) -> Option<ExternalTask> {
    let key = ticket_key(ticket)?;
    let idx = v.index();
    let mut found: Option<&ExternalTask> = None;
    for (name, t) in idx.sources.iter().filter(|(k, _)| k.starts_with("github:")) {
        for e in &t.tasks {
            let hit = e.id == key
                || e.reference
                    .as_deref()
                    .is_some_and(|r| r.to_lowercase() == key);
            if hit && (found.is_none() || !name.starts_with("github:search/")) {
                found = Some(e);
            }
        }
    }
    found.cloned()
}

/// Notes and tasks tied to an item: `gh_ticket` in a note's frontmatter, or
/// `[gh_ticket:: …]` on a task line. `[{ path, line?, text }]`.
pub fn companions(v: &Vault, ticket: &str) -> Vec<Value> {
    let Some(key) = ticket_key(ticket) else {
        return vec![];
    };
    let is = |s: &str| ticket_key(s).as_deref() == Some(key.as_str());
    let idx = v.index();
    let mut out = vec![];
    for f in idx.files.values() {
        let Some(n) = &f.note else { continue };
        if let Some(fm) = &n.frontmatter {
            let hit = match &fm["gh_ticket"] {
                Value::String(s) => is(s),
                Value::Array(l) => l.iter().filter_map(Value::as_str).any(is),
                _ => false,
            };
            if hit {
                out.push(json!({ "path": f.path, "text": n.title.clone().unwrap_or_else(|| f.path.clone()) }));
            }
        }
        for it in &n.items {
            let Some(t) = &it.task else { continue };
            if t.fields
                .iter()
                .any(|x| x.key.eq_ignore_ascii_case("gh_ticket") && is(&x.value))
            {
                out.push(json!({ "path": f.path, "line": it.line, "text": t.description }));
            }
        }
    }
    out
}

/// The ticket of a note: its frontmatter's `gh_ticket` (the first, if a list).
pub fn note_ticket(v: &Vault, path: &str) -> Option<String> {
    let idx = v.index();
    let fm = idx.files.get(path)?.note.as_ref()?.frontmatter.clone()?;
    match &fm["gh_ticket"] {
        Value::String(s) => Some(s.clone()),
        Value::Array(l) => l.first().and_then(Value::as_str).map(str::to_string),
        _ => None,
    }
}
