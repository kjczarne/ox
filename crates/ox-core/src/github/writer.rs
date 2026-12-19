//! Writing `[[plugins.github.projects]]` and `[[plugins.github.searches]]` in
//! `.ox/config.toml`: one entry added, replaced or taken out, the rest of the file as it was.

use super::{ProjectConfig, SearchConfig};
use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table, value};

fn strings(l: &[String]) -> toml_edit::Array {
    l.iter().map(String::as_str).collect()
}

/// A project as a table, with only what it sets.
pub fn project_table(p: &ProjectConfig) -> Table {
    let d = ProjectConfig::default();
    let mut t = Table::new();
    t.insert("owner", value(p.owner.as_str()));
    t.insert("number", value(p.number as i64));
    if p.status != d.status {
        t.insert("status", value(p.status.as_str()));
    }
    for (k, l, def) in [
        ("todo", &p.todo, &d.todo),
        ("in_progress", &p.in_progress, &d.in_progress),
        ("done", &p.done, &d.done),
        ("cancelled", &p.cancelled, &d.cancelled),
    ] {
        if l != def {
            t.insert(k, value(strings(l)));
        }
    }
    for (k, m) in [("priority", &p.priority), ("estimate", &p.estimate)] {
        if let Some(m) = m {
            let mut it = InlineTable::new();
            it.insert("field", m.field.as_str().into());
            for (o, v) in &m.values {
                it.insert(o, v.as_str().into());
            }
            t.insert(k, value(it));
        }
    }
    for (k, f) in [
        ("start", &p.start),
        ("due", &p.due),
        ("scheduled", &p.scheduled),
        ("iteration", &p.iteration),
        ("repository", &p.repository),
    ] {
        if !f.is_empty() {
            t.insert(k, value(f.as_str()));
        }
    }
    t
}

fn search_table(s: &SearchConfig) -> Table {
    let mut t = Table::new();
    t.insert("name", value(s.name.as_str()));
    t.insert("query", value(s.query.as_str()));
    t
}

/// The settings file with an entry of `list` replaced (or added, or taken out when `entry` is
/// None). `matches` finds the entry.
fn with_entry(
    current: Option<&str>,
    list: &str,
    matches: &dyn Fn(&Table) -> bool,
    entry: Option<Table>,
) -> Result<String, String> {
    let mut doc: DocumentMut = current
        .unwrap_or("")
        .parse()
        .map_err(|e| format!(".ox/config.toml: {e}"))?;
    let plugins = doc
        .entry("plugins")
        .or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        })
        .as_table_mut()
        .ok_or("plugins is not a table in .ox/config.toml")?;
    let gh = plugins
        .entry("github")
        .or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        })
        .as_table_mut()
        .ok_or("plugins.github is not a table in .ox/config.toml")?;
    let mut items = match gh.remove(list) {
        Some(Item::ArrayOfTables(a)) => a,
        Some(Item::Value(toml_edit::Value::Array(a))) => {
            // Written inline by hand: as tables from now on.
            let mut out = ArrayOfTables::new();
            for v in a.iter() {
                if let Some(t) = v.as_inline_table() {
                    out.push(t.clone().into_table());
                }
            }
            out
        }
        None => ArrayOfTables::new(),
        Some(_) => {
            return Err(format!(
                "plugins.github.{list} is not a list in .ox/config.toml"
            ));
        }
    };
    let at = items.iter().position(matches);
    match (at, entry) {
        (Some(i), Some(t)) => {
            let slot = items.get_mut(i).expect("found");
            // Keys the writer does not know (and comments) stay.
            let known: Vec<String> = slot.iter().map(|(k, _)| k.to_string()).collect();
            for k in known {
                if !t.contains_key(&k) && KNOWN.contains(&k.as_str()) {
                    slot.remove(&k);
                }
            }
            for (k, v) in t.iter() {
                slot.insert(k, v.clone());
            }
        }
        (None, Some(t)) => items.push(t),
        (Some(i), None) => {
            items.remove(i);
        }
        (None, None) => {}
    }
    if items.is_empty() {
        gh.remove(list);
    } else {
        gh.insert(list, Item::ArrayOfTables(items));
    }
    let out = doc.to_string();
    toml::from_str::<toml::Table>(&out).map_err(|e| e.to_string())?;
    Ok(out)
}

const KNOWN: &[&str] = &[
    "owner",
    "number",
    "status",
    "todo",
    "in_progress",
    "done",
    "cancelled",
    "priority",
    "estimate",
    "start",
    "due",
    "scheduled",
    "iteration",
    "repository",
    "name",
    "query",
];

/// The settings file with a project's entry set (None: taken out).
pub fn with_project(
    current: Option<&str>,
    owner: &str,
    number: u64,
    project: Option<&ProjectConfig>,
) -> Result<String, String> {
    if let Some(p) = project {
        if p.owner.trim().is_empty() || p.number == 0 {
            return Err("a project needs its owner and number".into());
        }
        if p.status.trim().is_empty() {
            return Err("a project needs its field of statuses".into());
        }
    }
    let matches = |t: &Table| {
        t.get("owner").and_then(|i| i.as_str()) == Some(owner)
            && t.get("number").and_then(|i| i.as_integer()) == Some(number as i64)
    };
    with_entry(current, "projects", &matches, project.map(project_table))
}

/// The settings file with a search set (None: taken out), found by its name before any
/// rename.
pub fn with_search(
    current: Option<&str>,
    name: &str,
    search: Option<&SearchConfig>,
) -> Result<String, String> {
    if let Some(s) = search {
        if s.name.trim().is_empty() || s.name.contains('/') {
            return Err("a search needs a name, without /".into());
        }
        if s.query.trim().is_empty() {
            return Err("a search needs a query".into());
        }
    }
    let matches = |t: &Table| t.get("name").and_then(|i| i.as_str()) == Some(name);
    with_entry(current, "searches", &matches, search.map(search_table))
}
