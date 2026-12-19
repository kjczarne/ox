//! Pulls into the cache and the index, pushes from the queue, and the calls behind the plugin's
//! commands (adding a project, new items).

use super::{
    Client, Conflict, Pending, Problem, ProjectConfig, ProjectMeta, SearchConfig, Settings,
    current_value, project_tasks, same_value, search_task, settings,
};
use crate::sources::{ExternalTask, SourceTasks};
use crate::vault::Vault;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const FIELDS: &str = "fields(first: 100) { nodes { __typename \
    ... on ProjectV2Field { id name dataType } \
    ... on ProjectV2SingleSelectField { id name dataType options { id name } } \
    ... on ProjectV2IterationField { id name dataType configuration { \
        iterations { id title startDate duration } \
        completedIterations { id title startDate duration } } } } }";

const ITEM: &str = "id type isArchived updatedAt \
    fieldValues(first: 50) { nodes { __typename \
      ... on ProjectV2ItemFieldTextValue { text field { ... on ProjectV2FieldCommon { name } } } \
      ... on ProjectV2ItemFieldNumberValue { number field { ... on ProjectV2FieldCommon { name } } } \
      ... on ProjectV2ItemFieldDateValue { date field { ... on ProjectV2FieldCommon { name } } } \
      ... on ProjectV2ItemFieldSingleSelectValue { name optionId field { ... on ProjectV2FieldCommon { name } } } \
      ... on ProjectV2ItemFieldIterationValue { title iterationId startDate duration field { ... on ProjectV2FieldCommon { name } } } } } \
    content { __typename \
      ... on DraftIssue { id title assignees(first: 20) { nodes { login } } } \
      ... on Issue { id number title url state repository { nameWithOwner } assignees(first: 20) { nodes { login } } labels(first: 30) { nodes { name } } } \
      ... on PullRequest { id number title url state repository { nameWithOwner } assignees(first: 20) { nodes { login } } labels(first: 30) { nodes { name } } } }";

// ---------------------------------------------------------------------------------------------
// The cache: one file per project or search, and the queue

/// Where this device keeps GitHub's data: its own folder (the Android app's), else
/// `.ox/github/` (a machine file, never committed; Syncthing should ignore it).
pub fn cache_dir(v: &Vault) -> PathBuf {
    match v.device_dir() {
        Some(d) => d.join("github"),
        None => v.root().join(".ox/github"),
    }
}

pub(crate) fn cache_file(v: &Vault, source: &str) -> PathBuf {
    let name: String = source
        .trim_start_matches("github:")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    cache_dir(v).join(format!("{name}.json"))
}

fn write_json(path: &PathBuf, v: &Value) {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, v.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

fn read_json(path: &PathBuf) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

pub(crate) fn save_pending(v: &Vault, list: &[Pending]) {
    write_json(&cache_dir(v).join("pending.json"), &json!(list));
}

/// Put the queue's edits back on tasks just read (from the cache or a pull), so they show
/// until they are pushed.
fn replay(v: &Vault, tasks: &mut SourceTasks) {
    let pending = v.github.inner.lock().pending.clone();
    for p in pending.iter().filter(|p| p.source == tasks.name) {
        let Some(e) = tasks.tasks.iter_mut().find(|e| e.id == p.item) else {
            continue;
        };
        let edits = crate::sources::edits_from(
            &[crate::sources::Change {
                field: p.field.clone(),
                before: p.before.clone(),
                after: p.after.clone(),
            }],
            false,
        );
        if let Ok(edits) = serde_json::from_value::<crate::tasks::FieldEdits>(edits) {
            let statuses = tasks.statuses.clone();
            let iterations = tasks.iterations.clone();
            let s = settings(v);
            let project = s.project(&p.source);
            let _ = crate::sources::apply(
                e,
                &edits,
                &v.config().tasks,
                &|st| match project {
                    Some(pc) => pc.option_for(st, &statuses),
                    None => Some(if st.is_done() { "Closed" } else { "Open" }.into()),
                },
                &|o| {
                    let known = statuses.iter().any(|x| x.eq_ignore_ascii_case(o));
                    project.filter(|_| known).map(|pc| pc.status_type(o))
                },
                &iterations,
            );
        }
    }
}

/// Read the cache into the index, once: the projects and searches in the settings, as they
/// were last pulled, with the edits still waiting on top.
pub fn load_cache(v: &Vault) {
    if !super::enabled(v) {
        return;
    }
    {
        let mut inner = v.github.inner.lock();
        if inner.loaded {
            return;
        }
        inner.loaded = true;
        if let Some(list) = read_json(&cache_dir(v).join("pending.json"))
            .and_then(|j| serde_json::from_value::<Vec<Pending>>(j).ok())
        {
            inner.next_id = list.iter().map(|p| p.id).max().unwrap_or(0);
            inner.pending = list;
        }
    }
    let s = settings(v);
    for p in &s.projects {
        let Some(j) = read_json(&cache_file(v, &p.source())) else {
            continue;
        };
        let meta: ProjectMeta = serde_json::from_value(j["meta"].clone()).unwrap_or_default();
        let items = j["items"].as_array().cloned().unwrap_or_default();
        let mut tasks = project_tasks(p, &meta, &items);
        tasks.pulled = j["pulled"].as_str().map(str::to_string);
        v.github.inner.lock().projects.insert(p.source(), meta);
        replay(v, &mut tasks);
        v.set_source_tasks(&p.source(), Some(tasks));
    }
    for q in &s.searches {
        let Some(j) = read_json(&cache_file(v, &q.source())) else {
            continue;
        };
        let mut tasks = search_tasks(q, &j);
        replay(v, &mut tasks);
        v.set_source_tasks(&q.source(), Some(tasks));
    }
}

fn search_tasks(q: &SearchConfig, j: &Value) -> SourceTasks {
    SourceTasks {
        name: q.source(),
        title: q.name.clone(),
        tasks: j["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| search_task(q, i))
            .collect(),
        iterations: vec![],
        statuses: vec!["Open".into(), "Closed".into()],
        pulled: j["pulled"].as_str().map(str::to_string),
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// After the settings change: the plugin switched off takes its tasks out of the index, and
/// switched on reads its cache.
pub fn on_config(v: &Vault) {
    if super::enabled(v) {
        load_cache(v);
        return;
    }
    let names: Vec<String> = v
        .index()
        .sources
        .keys()
        .filter(|k| k.starts_with("github:"))
        .cloned()
        .collect();
    {
        let mut inner = v.github.inner.lock();
        if !inner.loaded && names.is_empty() {
            return;
        }
        inner.loaded = false;
        inner.pending.clear();
        inner.conflicts.clear();
    }
    for n in names {
        v.set_source_tasks(&n, None);
    }
}

// ---------------------------------------------------------------------------------------------
// Pulls

/// Whether an owner is an organization or a user (asked once).
fn owner_field(v: &Vault, c: &Client, owner: &str) -> Result<&'static str, Problem> {
    if let Some(k) = v.github.inner.lock().owner_kind.get(owner) {
        return Ok(k);
    }
    let d = c.graphql(
        "query($o: String!) { repositoryOwner(login: $o) { __typename } }",
        json!({ "o": owner }),
    )?;
    let kind = match d["repositoryOwner"]["__typename"].as_str() {
        Some("Organization") => "organization",
        Some("User") => "user",
        _ => {
            return Err(Problem::new(
                "not_found",
                format!("GitHub has no user or organization called {owner}"),
            ));
        }
    };
    v.github
        .inner
        .lock()
        .owner_kind
        .insert(owner.to_string(), kind);
    Ok(kind)
}

/// A project's fields, and every item, page by page.
fn read_project(
    v: &Vault,
    c: &Client,
    p: &ProjectConfig,
) -> Result<(ProjectMeta, Vec<Value>), Problem> {
    let kind = owner_field(v, c, &p.owner)?;
    let q = format!(
        "query($o: String!, $n: Int!, $after: String) {{ {kind}(login: $o) {{ projectV2(number: $n) {{ \
         id title url {FIELDS} items(first: 100, after: $after) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ {ITEM} }} }} }} }} }}"
    );
    let mut items = vec![];
    let mut after = Value::Null;
    let mut meta = None;
    for _ in 0..100 {
        let d = c.graphql(&q, json!({ "o": p.owner, "n": p.number, "after": after }))?;
        let proj = &d[kind]["projectV2"];
        if proj.is_null() {
            return Err(Problem::new(
                "not_found",
                format!("{} has no project {}", p.owner, p.number),
            ));
        }
        if meta.is_none() {
            meta = Some(ProjectMeta::parse(proj));
        }
        items.extend(
            proj["items"]["nodes"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
        );
        let page = &proj["items"]["pageInfo"];
        if page["hasNextPage"].as_bool() != Some(true) {
            break;
        }
        after = page["endCursor"].clone();
    }
    Ok((meta.unwrap_or_default(), items))
}

/// One item of a project, as GitHub has it now.
fn read_item(c: &Client, id: &str) -> Result<Option<Value>, Problem> {
    let q = format!("query($id: ID!) {{ node(id: $id) {{ ... on ProjectV2Item {{ {ITEM} }} }} }}");
    match c.graphql(&q, json!({ "id": id })) {
        Ok(d) => Ok((!d["node"].is_null()).then(|| d["node"].clone())),
        Err(p) if p.kind == "not_found" => Ok(None),
        Err(p) => Err(p),
    }
}

fn pull_search(v: &Vault, c: &Client, q: &SearchConfig) -> Result<(), Problem> {
    let file = cache_file(v, &q.source());
    let old = read_json(&file);
    let etag = old
        .as_ref()
        .and_then(|j| j["etag"].as_str().map(str::to_string));
    let path = format!("/search/issues?q={}&per_page=100", urlencode(&q.query));
    let (status, tag, body) = c.rest("GET", &path, None, etag.as_deref())?;
    let mut j = match (status, old) {
        (304, Some(o)) => o,
        _ => json!({ "items": body["items"], "etag": tag }),
    };
    j["pulled"] = json!(now());
    write_json(&file, &j);
    let mut tasks = search_tasks(q, &j);
    replay(v, &mut tasks);
    v.set_source_tasks(&q.source(), Some(tasks));
    Ok(())
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Pull every project and search into the cache and the index. Without `force`, not within a
/// minute of the last pull. Sources no longer in the settings leave the index.
pub fn pull(v: &Vault, force: bool) -> Result<Value, Problem> {
    load_cache(v);
    let _busy = v.github.busy.lock();
    let recent = v
        .github
        .inner
        .lock()
        .last_pull
        .is_some_and(|t| t.elapsed() < Duration::from_secs(60));
    if recent && !force {
        return Ok(status(v));
    }
    let s = settings(v);
    // Sources gone from the settings.
    let names: Vec<String> = s
        .projects
        .iter()
        .map(|p| p.source())
        .chain(s.searches.iter().map(|q| q.source()))
        .collect();
    let stale: Vec<String> = v
        .index()
        .sources
        .keys()
        .filter(|k| k.starts_with("github:") && !names.contains(k))
        .cloned()
        .collect();
    for k in stale {
        v.set_source_tasks(&k, None);
    }
    if names.is_empty() {
        return Ok(status(v));
    }
    let c = Client::new(v, &s).inspect_err(|e| fail(v, e))?;
    let mut errors = vec![];
    for p in &s.projects {
        match read_project(v, &c, p) {
            Ok((meta, items)) => {
                let pulled = now();
                write_json(
                    &cache_file(v, &p.source()),
                    &json!({ "meta": meta, "items": items, "pulled": pulled }),
                );
                let mut tasks = project_tasks(p, &meta, &items);
                tasks.pulled = Some(pulled);
                v.github.inner.lock().projects.insert(p.source(), meta);
                replay(v, &mut tasks);
                v.set_source_tasks(&p.source(), Some(tasks));
            }
            Err(e) if fatal(&e) => {
                fail(v, &e);
                return Err(e);
            }
            Err(e) => errors.push(format!("{}/{}: {e}", p.owner, p.number)),
        }
    }
    for q in &s.searches {
        match pull_search(v, &c, q) {
            Ok(()) => {}
            Err(e) if fatal(&e) => {
                fail(v, &e);
                return Err(e);
            }
            Err(e) => errors.push(format!("{}: {e}", q.name)),
        }
    }
    {
        let mut inner = v.github.inner.lock();
        inner.last_pull = Some(Instant::now());
        inner.offline = false;
        inner.error = (!errors.is_empty()).then(|| errors.join("\n"));
        if errors.is_empty() {
            inner.pulled_at = Some(now());
        }
    }
    v.sources_changed("github:", pending_count(v));
    Ok(status(v))
}

/// A problem that stops a whole pull or push: GitHub out of reach, or the token refused.
fn fatal(e: &Problem) -> bool {
    matches!(e.kind, "offline" | "token")
}

fn fail(v: &Vault, e: &Problem) {
    let mut inner = v.github.inner.lock();
    inner.offline = e.kind == "offline";
    inner.error = Some(e.message.clone());
}

fn pending_count(v: &Vault) -> usize {
    v.github.inner.lock().pending.len()
}

/// What the plugin shows: when the last pull was, the queue, conflicts, and what went wrong.
pub fn status(v: &Vault) -> Value {
    let s = settings(v);
    let inner = v.github.inner.lock();
    let idx = v.index();
    let sources: Vec<Value> = s
        .projects
        .iter()
        .map(|p| (p.source(), "project"))
        .chain(s.searches.iter().map(|q| (q.source(), "search")))
        .map(|(name, kind)| {
            let t = idx.sources.get(&name);
            json!({
                "name": name,
                "kind": kind,
                "title": t.map(|t| t.title.clone()).unwrap_or_else(|| name.trim_start_matches("github:").to_string()),
                "items": t.map(|t| t.tasks.len()),
                "pulled": t.and_then(|t| t.pulled.clone()),
                "statuses": t.map(|t| t.statuses.clone()).unwrap_or_default(),
                "iterations": t.map(|t| t.iterations.clone()).unwrap_or_default(),
                "url": inner.projects.get(&name).map(|m| m.url.clone()),
            })
        })
        .collect();
    json!({
        "sources": sources,
        "pending": inner.pending,
        "conflicts": inner.conflicts,
        "pulled": inner.pulled_at,
        "error": inner.error,
        "offline": inner.offline,
        "token": if !s.token.trim().is_empty() { "settings" } else if inner.gh_token.is_some() { "gh" } else { "" },
        "interval": s.interval,
    })
}

// ---------------------------------------------------------------------------------------------
// Pushes

/// A person's GitHub login: their roster entry's `github`, else the name as it is.
fn login_of(v: &Vault, name: &str) -> Result<String, String> {
    let team = v.team();
    if let Some(m) = team.roster.find(name)
        && !m.github.is_empty()
    {
        return Ok(m.github.clone());
    }
    let bare = crate::people::bare_name(name);
    if bare.contains(char::is_whitespace) {
        return Err(format!(
            "{bare} has no GitHub login: add it under Settings → People"
        ));
    }
    Ok(bare)
}

fn logins_of(v: &Vault, names: &Value) -> Result<Vec<String>, String> {
    names
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_str())
        .map(|n| login_of(v, n))
        .collect()
}

/// `owner/repo#N` → (`owner/repo`, N).
fn split_ref(r: &str) -> Option<(&str, u64)> {
    let (repo, n) = r.rsplit_once('#')?;
    Some((repo, n.parse().ok()?))
}

/// Send one edit of a project's item. `node` is the item as GitHub has it now.
fn send_project(
    v: &Vault,
    c: &Client,
    p: &ProjectConfig,
    meta: &ProjectMeta,
    node: &Value,
    e: &Pending,
) -> Result<(), String> {
    let content = &node["content"];
    let draft = content["__typename"] == "DraftIssue";
    let reference = content["repository"]["nameWithOwner"]
        .as_str()
        .zip(content["number"].as_u64());
    let set = |field: &str, value: Option<Value>| -> Result<(), String> {
        let f = meta
            .field(field)
            .ok_or_else(|| format!("the project has no field {field}"))?;
        let r = match value {
            Some(val) => c.graphql(
                "mutation($p: ID!, $i: ID!, $f: ID!, $v: ProjectV2FieldValue!) { \
                 updateProjectV2ItemFieldValue(input: { projectId: $p, itemId: $i, fieldId: $f, value: $v }) { projectV2Item { id } } }",
                json!({ "p": meta.id, "i": e.item, "f": f.id, "v": val }),
            ),
            None => c.graphql(
                "mutation($p: ID!, $i: ID!, $f: ID!) { \
                 clearProjectV2ItemFieldValue(input: { projectId: $p, itemId: $i, fieldId: $f }) { projectV2Item { id } } }",
                json!({ "p": meta.id, "i": e.item, "f": f.id }),
            ),
        };
        r.map(|_| ()).map_err(|p| p.message)
    };
    let option = |field: &str, name: &str| -> Result<Value, String> {
        let f = meta
            .field(field)
            .ok_or_else(|| format!("the project has no field {field}"))?;
        f.options
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, id)| json!({ "singleSelectOptionId": id }))
            .ok_or_else(|| format!("{field} has no option {name}"))
    };
    let after = &e.after;
    match e.field.as_str() {
        "title" => {
            let title = after.as_str().unwrap_or("");
            if draft {
                c.graphql(
                    "mutation($d: ID!, $t: String!) { updateProjectV2DraftIssue(input: { draftIssueId: $d, title: $t }) { draftIssue { id } } }",
                    json!({ "d": content["id"], "t": title }),
                )
                .map_err(|p| p.message)?;
            } else if let Some((repo, n)) = reference {
                c.rest(
                    "PATCH",
                    &format!("/repos/{repo}/issues/{n}"),
                    Some(&json!({ "title": title })),
                    None,
                )
                .map_err(|p| p.message)?;
            }
            Ok(())
        }
        "assignees" => {
            let logins = logins_of(v, after)?;
            if draft {
                let mut ids = vec![];
                for l in &logins {
                    let d = c
                        .graphql(
                            "query($l: String!) { user(login: $l) { id } }",
                            json!({ "l": l }),
                        )
                        .map_err(|p| p.message)?;
                    ids.push(
                        d["user"]["id"]
                            .as_str()
                            .ok_or_else(|| format!("GitHub has no user {l}"))?
                            .to_string(),
                    );
                }
                c.graphql(
                    "mutation($d: ID!, $a: [ID!]) { updateProjectV2DraftIssue(input: { draftIssueId: $d, assigneeIds: $a }) { draftIssue { id } } }",
                    json!({ "d": content["id"], "a": ids }),
                )
                .map_err(|p| p.message)?;
            } else if let Some((repo, n)) = reference {
                c.rest(
                    "PATCH",
                    &format!("/repos/{repo}/issues/{n}"),
                    Some(&json!({ "assignees": logins })),
                    None,
                )
                .map_err(|p| p.message)?;
            }
            Ok(())
        }
        "status" => {
            let st = crate::tasks::StatusType::parse(after.as_str().unwrap_or("TODO"));
            let options: Vec<String> = meta
                .field(&p.status)
                .map(|f| f.options.iter().map(|(n, _)| n.clone()).collect())
                .unwrap_or_default();
            let name = p
                .option_for(st, &options)
                .ok_or_else(|| format!("{} has no option for {}", p.status, st.name()))?;
            set(&p.status, Some(option(&p.status, &name)?))
        }
        "iteration" => {
            let Some(title) = after.as_str() else {
                return set(&p.iteration, None);
            };
            let f = meta
                .field(&p.iteration)
                .ok_or_else(|| format!("the project has no field {}", p.iteration))?;
            let it = f
                .iterations
                .iter()
                .find(|i| i.title.eq_ignore_ascii_case(title))
                .ok_or_else(|| format!("{} has no iteration {title}", p.iteration))?;
            set(&p.iteration, Some(json!({ "iterationId": it.id })))
        }
        "status_name" => {
            let name = after.as_str().unwrap_or("");
            set(&p.status, Some(option(&p.status, name)?))
        }
        "priority" => {
            let pm = p.priority.as_ref().ok_or("no priority field is mapped")?;
            let want = after.as_str().unwrap_or("none");
            let name = pm
                .values
                .iter()
                .find(|(_, v)| v.eq_ignore_ascii_case(want))
                .map(|(k, _)| k.clone());
            match name {
                Some(n) => set(&pm.field, Some(option(&pm.field, &n)?)),
                None if want == "none" => set(&pm.field, None),
                None => Err(format!("no option of {} is {want}", pm.field)),
            }
        }
        "start" | "due" | "scheduled" => {
            let field = match e.field.as_str() {
                "start" => &p.start,
                "due" => &p.due,
                _ => &p.scheduled,
            };
            set(field, after.as_str().map(|d| json!({ "date": d })))
        }
        "estimate" => {
            let em = p.estimate.as_ref().ok_or("no estimate field is mapped")?;
            let f = meta
                .field(&em.field)
                .ok_or_else(|| format!("the project has no field {}", em.field))?;
            let day = v.team().settings.day_hours;
            let Some(hours) = after
                .as_str()
                .and_then(|s| crate::team::parse_hours(s, day))
            else {
                return set(&em.field, None);
            };
            if f.kind == "NUMBER" {
                return set(&em.field, Some(json!({ "number": hours })));
            }
            // A size: the option whose hours are nearest.
            let best = em
                .values
                .iter()
                .filter_map(|(k, h)| {
                    crate::team::parse_hours(h, day).map(|x| (k, (x - hours).abs()))
                })
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(k, _)| k.clone())
                .ok_or_else(|| format!("{} has no sizes mapped to hours", em.field))?;
            set(&em.field, Some(option(&em.field, &best)?))
        }
        f => {
            let key = f
                .strip_prefix("field:")
                .ok_or_else(|| format!("no field {f}"))?;
            let field = meta
                .field(key)
                .ok_or_else(|| format!("the project has no field {key}"))?;
            let Some(val) = after.as_str() else {
                return set(&field.name, None);
            };
            let value = match field.kind.as_str() {
                "TEXT" => json!({ "text": val }),
                "NUMBER" => {
                    json!({ "number": val.parse::<f64>().map_err(|_| format!("{key} takes a number"))? })
                }
                "DATE" => json!({ "date": val }),
                "SINGLE_SELECT" => option(&field.name, val)?,
                k => return Err(format!("{key} ({k}) cannot be changed from Ox")),
            };
            set(&field.name, Some(value))
        }
    }
}

/// Send one edit of an issue from a search: its assignees, or closing and reopening it.
fn send_search(v: &Vault, c: &Client, e: &Pending) -> Result<(), String> {
    let (repo, n) = split_ref(&e.item).ok_or("not an issue")?;
    let body = match e.field.as_str() {
        "assignees" => json!({ "assignees": logins_of(v, &e.after)? }),
        "status" => {
            let done =
                crate::tasks::StatusType::parse(e.after.as_str().unwrap_or("TODO")).is_done();
            json!({ "state": if done { "closed" } else { "open" } })
        }
        f => return Err(format!("{f} cannot be changed in an issue search")),
    };
    c.rest(
        "PATCH",
        &format!("/repos/{repo}/issues/{n}"),
        Some(&body),
        None,
    )
    .map(|_| ())
    .map_err(|p| p.message)
}

/// An issue from a search as GitHub has it now.
fn read_issue(c: &Client, q: &SearchConfig, id: &str) -> Result<Option<ExternalTask>, Problem> {
    let Some((repo, n)) = split_ref(id) else {
        return Ok(None);
    };
    match c.rest("GET", &format!("/repos/{repo}/issues/{n}"), None, None) {
        Ok((_, _, mut j)) => {
            if j["repository_url"].is_null() {
                j["repository_url"] = json!(format!("https://api.github.com/repos/{repo}"));
            }
            Ok(search_task(q, &j))
        }
        Err(p) if p.kind == "not_found" => Ok(None),
        Err(p) => Err(p),
    }
}

/// Push the queue, oldest first. Each edit is checked first: if GitHub's value is no longer
/// the one it was based on, GitHub's stays and the edit becomes a conflict (unless it is
/// pushed with "Push mine"). An edit GitHub refuses stays, with its error, to push again or
/// drop; when GitHub cannot be reached, the queue waits for the next pull that works.
pub fn push(v: &Vault) -> Result<Value, Problem> {
    load_cache(v);
    let _busy = v.github.busy.lock();
    let queue = v.github.inner.lock().pending.clone();
    if queue.is_empty() {
        return Ok(status(v));
    }
    let s = settings(v);
    let c = Client::new(v, &s).inspect_err(|e| fail(v, e))?;
    let mut done: Vec<u64> = vec![];
    let mut failed: Vec<(u64, String)> = vec![];
    let mut conflicts: Vec<Conflict> = vec![];
    let mut offline: Option<Problem> = None;
    for e in &queue {
        let r: Result<(), Problem> = (|| {
            if let Some(p) = s.project(&e.source) {
                let node = read_item(&c, &e.item)?.ok_or_else(|| {
                    Problem::new("not_found", "the item is gone from the project")
                })?;
                let meta = {
                    let known = v.github.inner.lock().projects.get(&e.source).cloned();
                    match known {
                        Some(m) if !m.id.is_empty() => m,
                        _ => {
                            let (m, _) = read_project(v, &c, p)?;
                            v.github
                                .inner
                                .lock()
                                .projects
                                .insert(e.source.clone(), m.clone());
                            m
                        }
                    }
                };
                let theirs = super::project_task(p, &meta, &node)
                    .map(|t| current_value(&t, &e.field))
                    .unwrap_or(Value::Null);
                if same_value(&e.field, &theirs, &e.after) {
                    return Ok(());
                }
                if !e.force && !same_value(&e.field, &theirs, &e.before) {
                    conflicts.push(conflict(e, theirs));
                    return Ok(());
                }
                send_project(v, &c, p, &meta, &node, e).map_err(|m| Problem::new("http", m))
            } else if let Some(q) = s.search(&e.source) {
                let now = read_issue(&c, q, &e.item)?
                    .ok_or_else(|| Problem::new("not_found", "the issue is gone"))?;
                let theirs = current_value(&now, &e.field);
                if same_value(&e.field, &theirs, &e.after) {
                    return Ok(());
                }
                if !e.force && !same_value(&e.field, &theirs, &e.before) {
                    conflicts.push(conflict(e, theirs));
                    return Ok(());
                }
                send_search(v, &c, e).map_err(|m| Problem::new("http", m))
            } else {
                Err(Problem::new(
                    "not_found",
                    "its project or search is no longer in the settings",
                ))
            }
        })();
        match r {
            Ok(()) => done.push(e.id),
            Err(p) if fatal(&p) => {
                fail(v, &p);
                offline = Some(p);
                break;
            }
            Err(p) => failed.push((e.id, p.message)),
        }
    }
    let conflict_ids: Vec<u64> = conflicts.iter().map(|c| c.id).collect();
    let list = {
        let mut inner = v.github.inner.lock();
        inner
            .pending
            .retain(|p| !done.contains(&p.id) && !conflict_ids.contains(&p.id));
        for (id, msg) in &failed {
            if let Some(p) = inner.pending.iter_mut().find(|p| p.id == *id) {
                p.error = Some(msg.clone());
            }
        }
        for c in &conflicts {
            inner
                .conflicts
                .retain(|x| !(x.item == c.item && x.field == c.field));
        }
        inner.conflicts.extend(conflicts.iter().cloned());
        if failed.is_empty() && done.len() + conflict_ids.len() == queue.len() {
            inner.offline = false;
        }
        inner.pending.clone()
    };
    save_pending(v, &list);
    // A conflict's item shows GitHub's value again: read it now.
    if !conflicts.is_empty() {
        refresh_items(
            v,
            &c,
            &s,
            conflicts
                .iter()
                .map(|c| (c.source.as_str(), c.item.as_str())),
        );
    }
    v.sources_changed("github:", list.len());
    match offline {
        Some(p) => Err(p),
        None => Ok(status(v)),
    }
}

fn conflict(e: &Pending, theirs: Value) -> Conflict {
    Conflict {
        id: e.id,
        source: e.source.clone(),
        item: e.item.clone(),
        title: e.title.clone(),
        field: e.field.clone(),
        theirs,
        mine: e.after.clone(),
    }
}

/// Read some items again, and put GitHub's values in the index.
fn refresh_items<'a>(
    v: &Vault,
    c: &Client,
    s: &Settings,
    items: impl Iterator<Item = (&'a str, &'a str)>,
) {
    for (source, id) in items {
        let fresh = if let Some(p) = s.project(source) {
            let meta = v
                .github
                .inner
                .lock()
                .projects
                .get(source)
                .cloned()
                .unwrap_or_default();
            read_item(c, id)
                .ok()
                .flatten()
                .and_then(|n| super::project_task(p, &meta, &n))
        } else if let Some(q) = s.search(source) {
            read_issue(c, q, id).ok().flatten()
        } else {
            None
        };
        let Some(fresh) = fresh else { continue };
        let current = v.index().sources.get(source).cloned();
        if let Some(t) = current {
            let mut t = (*t).clone();
            match t.tasks.iter_mut().find(|e| e.id == id) {
                Some(e) => *e = fresh,
                None => t.tasks.push(fresh),
            }
            replay(v, &mut t);
            v.set_source_tasks(source, Some(t));
        }
    }
}

/// Read one item again (a new one, too) into the index.
pub(crate) fn refresh(v: &Vault, source: &str, id: &str) {
    let s = settings(v);
    if let Ok(c) = Client::new(v, &s) {
        refresh_items(v, &c, &s, std::iter::once((source, id)));
    }
}

/// "Push mine": queue a conflict's edit again, to be pushed whatever GitHub has.
pub fn push_mine(v: &Vault, id: u64) -> Result<(), String> {
    let c = {
        let mut inner = v.github.inner.lock();
        let i = inner
            .conflicts
            .iter()
            .position(|c| c.id == id)
            .ok_or("no such conflict")?;
        inner.conflicts.remove(i)
    };
    let mut inner = v.github.inner.lock();
    inner.pending.push(Pending {
        id: c.id,
        source: c.source,
        item: c.item,
        title: c.title,
        field: c.field,
        before: c.theirs,
        after: c.mine,
        error: None,
        force: true,
    });
    let list = inner.pending.clone();
    drop(inner);
    save_pending(v, &list);
    Ok(())
}

/// Drop a waiting edit (or a conflict). The task shows GitHub's value after the next pull.
pub fn drop_edit(v: &Vault, id: u64) -> bool {
    let mut inner = v.github.inner.lock();
    let before = inner.pending.len() + inner.conflicts.len();
    inner.pending.retain(|p| p.id != id);
    inner.conflicts.retain(|c| c.id != id);
    let changed = inner.pending.len() + inner.conflicts.len() != before;
    let list = inner.pending.clone();
    inner.last_pull = None;
    drop(inner);
    save_pending(v, &list);
    changed
}

// ---------------------------------------------------------------------------------------------
// Adding projects and items

/// An owner's open projects: `[{ number, title, url }]`.
pub fn list_projects(v: &Vault, owner: &str) -> Result<Value, Problem> {
    let s = settings(v);
    let c = Client::new(v, &s)?;
    let kind = owner_field(v, &c, owner)?;
    let d = c.graphql(
        &format!(
            "query($o: String!) {{ {kind}(login: $o) {{ projectsV2(first: 50) {{ nodes {{ number title url closed }} }} }} }}"
        ),
        json!({ "o": owner }),
    )?;
    let list: Vec<Value> = d[kind]["projectsV2"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["closed"].as_bool() != Some(true))
        .cloned()
        .collect();
    Ok(json!(list))
}

/// A project's fields, and a mapping to propose from their names and kinds.
pub fn project_fields(v: &Vault, owner: &str, number: u64) -> Result<Value, Problem> {
    let s = settings(v);
    let c = Client::new(v, &s)?;
    let kind = owner_field(v, &c, owner)?;
    let d = c.graphql(
        &format!("query($o: String!, $n: Int!) {{ {kind}(login: $o) {{ projectV2(number: $n) {{ id title url {FIELDS} }} }} }}"),
        json!({ "o": owner, "n": number }),
    )?;
    let proj = &d[kind]["projectV2"];
    if proj.is_null() {
        return Err(Problem::new(
            "not_found",
            format!("{owner} has no project {number}"),
        ));
    }
    let meta = ProjectMeta::parse(proj);
    Ok(json!({ "meta": meta, "proposed": propose(owner, number, &meta) }))
}

/// A mapping from a project's fields: Status by name, a priority field of P0…P3 or High…Low,
/// a number or size field for estimates, start and due date fields, the iteration field.
pub fn propose(owner: &str, number: u64, meta: &ProjectMeta) -> ProjectConfig {
    let mut p = ProjectConfig {
        owner: owner.to_string(),
        number,
        ..Default::default()
    };
    let named = |words: &[&str], kind: &str| {
        meta.fields
            .iter()
            .find(|f| f.kind == kind && words.iter().any(|w| f.name.to_lowercase().contains(w)))
            .map(|f| f.name.clone())
    };
    if let Some(f) = meta
        .fields
        .iter()
        .find(|f| f.kind == "SINGLE_SELECT" && f.name.eq_ignore_ascii_case("status"))
    {
        p.status = f.name.clone();
        let names: Vec<&String> = f.options.iter().map(|(n, _)| n).collect();
        let pick = |words: &[&str]| -> Vec<String> {
            names
                .iter()
                .filter(|n| words.iter().any(|w| n.to_lowercase().contains(w)))
                .map(|n| n.to_string())
                .collect()
        };
        p.done = pick(&["done", "complete", "closed", "shipped", "released"]);
        p.in_progress = pick(&["progress", "doing", "review", "active"]);
        p.cancelled = pick(&["won't", "wont", "cancel", "drop"]);
    }
    if let Some(f) = meta
        .fields
        .iter()
        .find(|f| f.kind == "SINGLE_SELECT" && f.name.to_lowercase().contains("priority"))
    {
        let mut values = std::collections::BTreeMap::new();
        let n = f.options.len();
        for (i, (name, _)) in f.options.iter().enumerate() {
            let l = name.to_lowercase();
            let level = if l.contains("urgent") || l.contains("critical") || l == "p0" {
                "highest"
            } else if l.contains("high") || l == "p1" {
                "high"
            } else if l.contains("med") || l == "p2" {
                "medium"
            } else if l.contains("low") || l == "p3" || l == "p4" {
                "low"
            } else {
                // By position: the first options are the most urgent.
                ["highest", "high", "medium", "low", "lowest"][(i * 5 / n.max(1)).min(4)]
            };
            values.insert(name.clone(), level.to_string());
        }
        p.priority = Some(super::OptionMap {
            field: f.name.clone(),
            values,
        });
    }
    if let Some(name) = named(&["estimate", "hours", "effort"], "NUMBER") {
        p.estimate = Some(super::OptionMap {
            field: name,
            values: Default::default(),
        });
    } else if let Some(f) = meta.fields.iter().find(|f| {
        f.kind == "SINGLE_SELECT"
            && ["size", "estimate", "effort"]
                .iter()
                .any(|w| f.name.to_lowercase().contains(w))
    }) {
        let sizes = [
            ("xs", "1h"),
            ("s", "2h"),
            ("m", "4h"),
            ("l", "1d"),
            ("xl", "3d"),
        ];
        let mut values = std::collections::BTreeMap::new();
        for (name, _) in &f.options {
            let l = name.to_lowercase();
            if let Some((_, h)) = sizes.iter().find(|(k, _)| *k == l) {
                values.insert(name.clone(), h.to_string());
            } else if let Some(h) = crate::team::parse_hours(&l, 8.0) {
                values.insert(name.clone(), crate::team::format_hours(h));
            }
        }
        p.estimate = Some(super::OptionMap {
            field: f.name.clone(),
            values,
        });
    }
    p.start = named(&["start"], "DATE").unwrap_or_default();
    p.due = named(&["due", "target", "end", "deadline"], "DATE").unwrap_or_default();
    p.iteration = meta
        .fields
        .iter()
        .find(|f| f.kind == "ITERATION")
        .map(|f| f.name.clone())
        .unwrap_or_default();
    p
}

/// The project's ID, read if a pull has not learnt it yet.
fn project_meta(
    v: &Vault,
    c: &Client,
    source: &str,
) -> Result<(ProjectConfig, ProjectMeta), Problem> {
    let s = settings(v);
    let p = s
        .project(source)
        .cloned()
        .ok_or_else(|| Problem::new("not_found", format!("no project {source} in the settings")))?;
    let known = v.github.inner.lock().projects.get(source).cloned();
    let meta = match known {
        Some(m) if !m.id.is_empty() => m,
        _ => {
            let (m, _) = read_project(v, c, &p)?;
            v.github
                .inner
                .lock()
                .projects
                .insert(source.to_string(), m.clone());
            m
        }
    };
    Ok((p, meta))
}

/// Make a draft in a project. Returns the new item's ID.
pub fn new_draft(v: &Vault, source: &str, title: &str) -> Result<String, Problem> {
    let s = settings(v);
    let c = Client::new(v, &s)?;
    let (_, meta) = project_meta(v, &c, source)?;
    let d = c.graphql(
        "mutation($p: ID!, $t: String!) { addProjectV2DraftIssue(input: { projectId: $p, title: $t }) { projectItem { id } } }",
        json!({ "p": meta.id, "t": title }),
    )?;
    d["addProjectV2DraftIssue"]["projectItem"]["id"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| Problem::new("http", "GitHub made no draft"))
}

/// Open an issue in a repository. Returns its node ID and number.
pub fn create_issue(
    v: &Vault,
    repo: &str,
    title: &str,
    assignees: &[String],
) -> Result<(String, u64), Problem> {
    let s = settings(v);
    let c = Client::new(v, &s)?;
    let logins: Vec<String> = assignees
        .iter()
        .map(|n| login_of(v, n))
        .collect::<Result<_, _>>()
        .map_err(|m| Problem::new("http", m))?;
    let (_, _, j) = c.rest(
        "POST",
        &format!("/repos/{repo}/issues"),
        Some(&json!({ "title": title, "assignees": logins })),
        None,
    )?;
    match (j["node_id"].as_str(), j["number"].as_u64()) {
        (Some(id), Some(n)) => Ok((id.to_string(), n)),
        _ => Err(Problem::new("http", "GitHub opened no issue")),
    }
}

/// Add an issue (by its node ID) to a project. Returns the item's ID.
pub fn add_item_to_project(v: &Vault, source: &str, content: &str) -> Result<String, Problem> {
    let s = settings(v);
    let c = Client::new(v, &s)?;
    let (_, meta) = project_meta(v, &c, source)?;
    let d = c.graphql(
        "mutation($p: ID!, $c: ID!) { addProjectV2ItemById(input: { projectId: $p, contentId: $c }) { item { id } } }",
        json!({ "p": meta.id, "c": content }),
    )?;
    d["addProjectV2ItemById"]["item"]["id"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| Problem::new("http", "GitHub added no item"))
}

/// A new item's fields, set at once (not through the queue: there is nothing to check them
/// against): dates, priority, estimate and assignees, from a task line.
pub fn set_new_item_fields(
    v: &Vault,
    source: &str,
    item: &str,
    changes: &[crate::sources::Change],
) -> Result<(), Problem> {
    let s = settings(v);
    let c = Client::new(v, &s)?;
    let (p, meta) = project_meta(v, &c, source)?;
    let node = read_item(&c, item)?
        .ok_or_else(|| Problem::new("not_found", "the new item is not there"))?;
    let mut errors = vec![];
    for ch in changes {
        let e = Pending {
            id: 0,
            source: source.to_string(),
            item: item.to_string(),
            title: String::new(),
            field: ch.field.clone(),
            before: Value::Null,
            after: ch.after.clone(),
            error: None,
            force: true,
        };
        if let Err(m) = send_project(v, &c, &p, &meta, &node, &e) {
            errors.push(format!("{}: {m}", ch.field));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(Problem::new("http", errors.join("; ")))
    }
}
