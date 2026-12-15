//! Making records (OX-159, Hydrox's FR-20): a new record of a kind, an entity derived from
//! another, an entry sealed, and an entry that supersedes a sealed one. Each gives the text in
//! canonical form and where it goes; the caller writes it through its save path, where the
//! gate checks it like any other write. Nothing here reads or writes files.

use crate::Logbook;
use crate::canon;
use crate::frontmatter;
use crate::gate;
use crate::id;
use crate::kinds::{Kind, RecordType};
use crate::record::Record;
use crate::yaml;
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// A record made: its ID, its path relative to the logbook, and its text.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub id: String,
    pub path: String,
    pub text: String,
}

/// What a new record is to hold, besides what is generated.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Fields {
    /// The kind: `name@N`, or a name for its latest version. For a derived entity, empty
    /// means the parent's kind.
    pub kind: String,
    pub label: Option<String>,
    /// An entry's `date`, RFC 3339; the time it is made when not given.
    pub date: Option<String>,
    /// More keys of the frontmatter. A key may be a dotted path into a mapping
    /// (`identity.batch`).
    pub set: Map<String, Value>,
    /// The Markdown after the frontmatter; a heading with the label when not given.
    pub body: Option<String>,
}

/// `recorded_by` for a person.
pub fn person(user: &str) -> Value {
    json!({"type": "human", "user": user})
}

/// `recorded_by` for an agent acting for a person.
pub fn agent(agent: &str, model: &str, on_behalf_of: &str) -> Value {
    json!({"type": "agent", "agent": agent, "model": model, "on_behalf_of": on_behalf_of})
}

/// A value given on a command line: YAML, read strictly (`4.2`, `true`, `[a, b]`,
/// `{ref: LOT-…, role: sample}`), else the text as it is (`2026-11-20T09:00:00Z`, which strict
/// YAML refuses unquoted).
pub fn parse_value(s: &str) -> Value {
    if s.trim().is_empty() {
        return Value::String(s.to_string());
    }
    yaml::load(s).unwrap_or_else(|_| Value::String(s.to_string()))
}

/// Set `key` in `map`, where a dotted key reaches into mappings, made as needed.
pub fn set(map: &mut Map<String, Value>, key: &str, value: Value) {
    match key.split_once('.') {
        None => {
            map.insert(key.to_string(), value);
        }
        Some((head, rest)) => {
            let e = map
                .entry(head.to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            if !e.is_object() {
                *e = Value::Object(Map::new());
            }
            set(e.as_object_mut().unwrap(), rest, value);
        }
    }
}

/// The keys only the Logbook writes.
const GENERATED: &[&str] = &["id", "kind", "recorded_by"];

/// A kind by `name@N` or by name (its latest version).
pub fn find_kind<'a>(lb: &'a Logbook, kind: &str) -> Result<&'a Kind, String> {
    let found = if kind.contains('@') {
        lb.kinds.get(kind)
    } else {
        lb.kinds.latest(kind)
    };
    found.ok_or_else(|| {
        let names: Vec<String> = lb.kinds.iter().map(Kind::kind_ref).collect();
        if names.is_empty() {
            format!("there is no kind `{kind}`: the logbook has no kinds yet")
        } else {
            format!("there is no kind `{kind}`; there is {}", names.join(", "))
        }
    })
}

/// The `YYYY-MM-DD` of a date, or of now.
fn day(date: &str) -> &str {
    date.get(..10).unwrap_or(date)
}

/// A record's frontmatter and body, made into its text and path.
fn finish(
    lb: &Logbook,
    kind: &Kind,
    id: String,
    fm: Map<String, Value>,
    body: String,
    date: &str,
) -> Result<Made, String> {
    let label = fm.get("label").and_then(Value::as_str);
    let path = lb.new_path(kind, &id, label, day(date));
    let text = gate::format(lb, &path, &canon::document(&fm, &body)).map_err(|p| p.message)?;
    Ok(Made { id, path, text })
}

fn heading(label: Option<&str>, kind: &Kind) -> String {
    let title = label
        .map(str::to_string)
        .or_else(|| kind.title.clone())
        .unwrap_or_else(|| kind.name.clone());
    format!("# {title}\n")
}

/// Apply `fields.set` to `fm`, refusing the keys only the Logbook writes.
fn apply(fm: &mut Map<String, Value>, fields: &Fields) -> Result<(), String> {
    for (k, v) in &fields.set {
        let top = k.split('.').next().unwrap_or(k);
        if GENERATED.contains(&top) {
            return Err(format!("`{top}` is written by the Logbook, not given"));
        }
        if top == "status" && v.as_str() != Some("draft") {
            return Err("a record is made as a draft: seal it afterwards".into());
        }
        set(fm, k, v.clone());
    }
    Ok(())
}

/// A new record of `fields.kind`, recorded by `by`, at `now` (RFC 3339).
pub fn new_record(lb: &Logbook, fields: &Fields, by: Value, now: &str) -> Result<Made, String> {
    let kind = find_kind(lb, &fields.kind)?;
    let id = id::mint(&kind.prefix);
    let mut fm = Map::new();
    fm.insert("id".into(), Value::String(id.clone()));
    fm.insert("kind".into(), Value::String(kind.kind_ref()));
    if let Some(l) = &fields.label {
        fm.insert("label".into(), Value::String(l.clone()));
    }
    fm.insert("recorded_by".into(), by);
    let date = match kind.record_type {
        RecordType::Entry => {
            let date = fields.date.clone().unwrap_or_else(|| now.to_string());
            fm.insert("status".into(), Value::String("draft".into()));
            fm.insert("date".into(), Value::String(date.clone()));
            fm.insert("subjects".into(), Value::Array(Vec::new()));
            date
        }
        RecordType::Entity => {
            if fields.date.is_some() {
                return Err(format!(
                    "`{}` is an entity, which has no date",
                    kind.kind_ref()
                ));
            }
            fm.insert("identity".into(), Value::Object(Map::new()));
            now.to_string()
        }
    };
    apply(&mut fm, fields)?;
    let body = fields
        .body
        .clone()
        .unwrap_or_else(|| heading(fields.label.as_deref(), kind));
    finish(lb, kind, id, fm, body, &date)
}

/// An entity derived from `parent`: of the parent's kind unless `fields.kind` names another,
/// with `derived_from` naming the parent under `relation` (the kind's only relation when not
/// given). Of the same kind, it starts from the parent's identity, which `fields.set` changes
/// (`identity.chains`): an identical identity is a duplicate, which the gate refuses.
pub fn derive(
    lb: &Logbook,
    parent: &Record,
    relation: Option<&str>,
    fields: &Fields,
    by: Value,
    now: &str,
) -> Result<Made, String> {
    let name = if fields.kind.is_empty() {
        parent.kind_name().to_string()
    } else {
        fields.kind.clone()
    };
    let kind = find_kind(lb, &name)?;
    if kind.record_type != RecordType::Entity {
        return Err(format!(
            "`{}` is an entry kind: only entities are derived",
            kind.kind_ref()
        ));
    }
    let relation = match relation {
        Some(r) if kind.relations.iter().any(|k| k == r) => r.to_string(),
        Some(r) => {
            return Err(format!(
                "`{}` is not made `{r}`: its relations are {}",
                kind.kind_ref(),
                if kind.relations.is_empty() {
                    "none".to_string()
                } else {
                    kind.relations.join(", ")
                }
            ));
        }
        None => match kind.relations.as_slice() {
            [one] => one.clone(),
            [] => {
                return Err(format!(
                    "`{}` lists no relations, so nothing is derived as one",
                    kind.kind_ref()
                ));
            }
            many => {
                return Err(format!(
                    "name the relation to {}: one of {}",
                    parent.id,
                    many.join(", ")
                ));
            }
        },
    };
    let mut identity = Map::new();
    if kind.name == parent.kind_name()
        && let Some(Value::Object(m)) = parent.fm.get("identity")
    {
        identity = m.clone();
        identity.remove("identity_hash");
    }
    let mut set_fields = fields.clone();
    set_fields.kind = kind.kind_ref();
    let mut made_from = vec![json!({"id": parent.id, "relation": relation})];
    if let Some(Value::Array(more)) = set_fields.set.remove("derived_from") {
        made_from.extend(more);
    }
    set_fields
        .set
        .insert("derived_from".into(), Value::Array(made_from));
    // The parent's identity first, then what is given over it.
    let mut given: Map<String, Value> = Map::new();
    given.insert("identity".into(), Value::Object(identity));
    for (k, v) in std::mem::take(&mut set_fields.set) {
        given.insert(k, v);
    }
    set_fields.set = given;
    new_record(lb, &set_fields, by, now)
}

/// A draft entry, sealed: `status: sealed`, the rest as it is. The gate refuses the write if
/// the entry has errors.
pub fn seal(lb: &Logbook, rec: &Record, text: &str) -> Result<String, String> {
    if lb.kinds.record_type(rec.kind_name()) != Some(RecordType::Entry) {
        return Err(format!("{} is an entity: only entries are sealed", rec.id));
    }
    match rec.status() {
        Some("sealed") => return Err(format!("{} is already sealed", rec.id)),
        Some("draft") => {}
        other => {
            return Err(format!(
                "{} has status {:?}: only a draft is sealed",
                rec.id,
                other.unwrap_or("")
            ));
        }
    }
    let mut fm = rec.fm.clone();
    fm.insert("status".into(), Value::String("sealed".into()));
    let body = frontmatter::split(text).map_or("", |s| s.body);
    gate::format(lb, &rec.path, &canon::document(&fm, body)).map_err(|p| p.message)
}

/// The keys of a sealed entry that its correction starts from.
const CARRIED: &[&str] = &[
    "label",
    "date",
    "protocol",
    "subjects",
    "params",
    "results",
    "results_table",
    "attachments",
    "aliases",
    "tags",
];

/// A draft that supersedes the sealed entry `old`, for `reason`: of its kind, starting from
/// its date, subjects, parameters, results and body, with `fields` over them. The old entry
/// stays as it is; once this one is sealed, views flag it and the matrix passes it over.
pub fn supersede(
    lb: &Logbook,
    old: &Record,
    old_text: &str,
    reason: &str,
    fields: &Fields,
    by: Value,
) -> Result<Made, String> {
    if old.status() != Some("sealed") {
        return Err(format!(
            "{} is not sealed: edit the draft instead of superseding it",
            old.id
        ));
    }
    if reason.trim().is_empty() {
        return Err("a correction needs a reason".into());
    }
    let kind = lb.kinds.resolve(&old.kind)?;
    let id = id::mint(&kind.prefix);
    let mut fm = Map::new();
    for k in CARRIED {
        if let Some(v) = old.fm.get(*k) {
            fm.insert(k.to_string(), v.clone());
        }
    }
    fm.insert("id".into(), Value::String(id.clone()));
    fm.insert("kind".into(), Value::String(old.kind.clone()));
    fm.insert("status".into(), Value::String("draft".into()));
    fm.insert("recorded_by".into(), by);
    fm.insert("supersedes".into(), Value::String(old.id.clone()));
    fm.insert("reason".into(), Value::String(reason.to_string()));
    if let Some(l) = &fields.label {
        fm.insert("label".into(), Value::String(l.clone()));
    }
    if let Some(d) = &fields.date {
        fm.insert("date".into(), Value::String(d.clone()));
    }
    apply(&mut fm, fields)?;
    let date = fm
        .get("date")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let body = fields.body.clone().unwrap_or_else(|| {
        frontmatter::split(old_text)
            .map_or("", |s| s.body)
            .to_string()
    });
    finish(lb, kind, id, fm, body, &date)
}

/// A draft entry with `entity` added to its `produces`, for an entity made with
/// `produced_by` naming it: the two sides are written together.
pub fn add_produced(
    lb: &Logbook,
    entry: &Record,
    text: &str,
    entity: &str,
) -> Result<String, String> {
    draft_entry(lb, entry, "produces nothing more")?;
    let mut fm = entry.fm.clone();
    let list = fm
        .entry("produces")
        .or_insert_with(|| Value::Array(Vec::new()));
    if !list.is_array() {
        *list = Value::Array(Vec::new());
    }
    let items = list.as_array_mut().unwrap();
    if !items.iter().any(|v| v.as_str() == Some(entity)) {
        items.push(Value::String(entity.to_string()));
    }
    rewrite(lb, entry, text, &fm)
}

/// The draft entry `entry` with the blob `blob` (`sha256:…`) attached as `name`: in
/// `attachments`, or with `table`, as its `results_table` (a CSV under the kind's row schema,
/// which replaces any table it had). An attachment already there by blob is not repeated.
pub fn attach(
    lb: &Logbook,
    entry: &Record,
    text: &str,
    blob: &str,
    name: &str,
    table: bool,
) -> Result<String, String> {
    draft_entry(lb, entry, "takes no more attachments")?;
    let mut fm = entry.fm.clone();
    if table {
        let kind = lb
            .kinds
            .get(&entry.kind)
            .ok_or_else(|| format!("{}: no kind `{}`", entry.id, entry.kind))?;
        if kind.results_row.is_none() {
            return Err(format!(
                "{} has no result table: kind `{}` gives no `results_row`",
                entry.id, entry.kind
            ));
        }
        fm.insert(
            "results_table".into(),
            json!({ "blob": blob, "format": "csv",
                    "columns_schema": format!("{}#/results_row", kind.kind_ref()) }),
        );
    } else {
        let list = fm
            .entry("attachments")
            .or_insert_with(|| Value::Array(Vec::new()));
        if !list.is_array() {
            *list = Value::Array(Vec::new());
        }
        let items = list.as_array_mut().unwrap();
        if !items.iter().any(|a| a["blob"].as_str() == Some(blob)) {
            items.push(json!({ "blob": blob, "name": name }));
        }
    }
    rewrite(lb, entry, text, &fm)
}

/// The record with one frontmatter key set to `value`, or removed (`None`), in canonical form:
/// a property edit from Ox (a Bases cell, an alias added), written as the Logbook writes, so a
/// date stays quoted and the keys keep their order. The gate judges the result on save.
pub fn set_property(
    lb: &Logbook,
    rec: &Record,
    text: &str,
    key: &str,
    value: Option<Value>,
) -> Result<String, String> {
    let mut fm = rec.fm.clone();
    match value {
        Some(v) => set(&mut fm, key, v),
        None => {
            fm.remove(key);
        }
    }
    rewrite(lb, rec, text, &fm)
}

/// An entry that is still a draft, or why not: `doing` is what a sealed one refuses.
fn draft_entry(lb: &Logbook, entry: &Record, doing: &str) -> Result<(), String> {
    if lb.kinds.record_type(entry.kind_name()) != Some(RecordType::Entry) {
        return Err(format!("{} is not an entry", entry.id));
    }
    if entry.is_sealed() {
        return Err(format!(
            "{} is sealed, so it {doing}: name a draft",
            entry.id
        ));
    }
    Ok(())
}

/// The record's text with new frontmatter and its body as it was, in canonical form.
fn rewrite(
    lb: &Logbook,
    rec: &Record,
    text: &str,
    fm: &Map<String, Value>,
) -> Result<String, String> {
    let body = frontmatter::split(text).map_or("", |s| s.body);
    gate::format(lb, &rec.path, &canon::document(fm, body)).map_err(|p| p.message)
}

#[cfg(test)]
mod tests;
