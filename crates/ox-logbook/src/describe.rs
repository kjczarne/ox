//! A logbook's kinds in prose (OX-159, Hydrox's FR-24), for `ox logbook describe`: what each
//! kind's records hold, so people and agents can learn the logbook's conventions from the
//! logbook itself. The same as JSON, with the schemas as written, for programs.

use crate::Logbook;
use crate::kinds::{Kind, RecordType};
use crate::make::find_kind;
use serde_json::{Map, Value, json};

const CONVENTIONS: &str = "\
Records are Markdown notes whose YAML frontmatter has `id` and `kind`. The gate checks them \
whenever they are saved in Ox, committed or pushed.

- **IDs** are `PREFIX-ULID`, made by Ox (`ox logbook new`): never write one by hand.
- **An entity** is a thing with a permanent ID. Its identity and where it came from \
(`derived_from`, `produced_by`) never change: a changed identity is a new entity, derived \
from this one (`ox logbook derive`).
- **An entry** records work on entities, its `subjects`, with its results. It is a draft \
until sealed (`ox logbook seal`); a sealed entry never changes, byte for byte. Correct it with \
a new entry that supersedes it, with a reason (`ox logbook supersede`).
- **Links:** records refer to each other by ID, and link to other files by name, without a \
folder, so moving files never breaks them.
- **Who recorded it:** `recorded_by: {type: human, user}`, or for an agent `{type: agent, \
agent, model, on_behalf_of}`, naming the person it acts for.
- **Large results** go in a CSV result table in the blob store, named by its SHA-256.";

/// The logbook's kinds (or one kind, by `name@N` or name) in prose, as Markdown.
pub fn describe(lb: &Logbook, kind: Option<&str>) -> Result<String, String> {
    let mut out = String::new();
    let kinds: Vec<&Kind> = match kind {
        Some(k) => vec![find_kind(lb, k)?],
        None => {
            let name = lb
                .root
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            out.push_str(&format!("# The logbook {name}\n\n{CONVENTIONS}\n"));
            lb.kinds.iter().collect()
        }
    };
    for t in [RecordType::Entity, RecordType::Entry] {
        let of: Vec<&&Kind> = kinds.iter().filter(|k| k.record_type == t).collect();
        if of.is_empty() {
            continue;
        }
        if kind.is_none() {
            out.push_str(match t {
                RecordType::Entity => "\n## Entity kinds\n",
                RecordType::Entry => "\n## Entry kinds\n",
            });
        }
        for k in of {
            out.push('\n');
            out.push_str(&kind_prose(k));
        }
    }
    if kinds.is_empty() {
        out.push_str("\nThe logbook has no kinds yet: add a starter pack, or a kind file under `.logbook/schemas/`.\n");
    }
    Ok(out.trim_start().to_string())
}

fn kind_prose(k: &Kind) -> String {
    let mut s = format!("### `{}`", k.kind_ref());
    if let Some(t) = &k.title {
        s.push_str(&format!(": {t}"));
    }
    s.push_str("\n\n");
    if let Some(d) = &k.description {
        s.push_str(d.trim());
        s.push_str("\n\n");
    }
    let mut item = |label: &str, text: String| {
        if !text.is_empty() {
            s.push_str(&format!("- **{label}:** {text}\n"));
        }
    };
    item("IDs", format!("`{}-…`", k.prefix));
    match k.record_type {
        RecordType::Entity => {
            item(
                "Identity, which never changes",
                fields(&k.identity, &k.defs),
            );
            item(
                "Properties, which may be revised",
                fields(&k.properties, &k.defs),
            );
            item(
                "Derived from another as",
                k.relations
                    .iter()
                    .map(|r| format!("`{r}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
        RecordType::Entry => {
            let sub = &k.subjects;
            let mut t = if sub.kinds.is_empty() {
                "any entities".to_string()
            } else {
                names(&sub.kinds)
            };
            if !sub.roles.is_empty() {
                t.push_str(&format!(", as {}", or_list(&sub.roles)));
            }
            match (sub.min, sub.max) {
                (0, None) => {}
                (min, None) => t.push_str(&format!("; at least {min}")),
                (min, Some(max)) if min == max => t.push_str(&format!("; exactly {min}")),
                (min, Some(max)) => t.push_str(&format!("; {min} to {max}")),
            }
            item("Subjects", t);
            if k.protocol.required || !k.protocol.kinds.is_empty() {
                let which = if k.protocol.kinds.is_empty() {
                    "an entity".to_string()
                } else {
                    names(&k.protocol.kinds)
                };
                item(
                    "Protocol",
                    format!(
                        "{which}, {}",
                        if k.protocol.required {
                            "required"
                        } else {
                            "optional"
                        }
                    ),
                );
            }
            item("Parameters", fields(&k.params, &k.defs));
            item(
                "Measures",
                k.measures
                    .iter()
                    .map(|(name, m)| {
                        let mut t = format!("`{name}` in {}", m.unit);
                        let ty = match m.value_type {
                            crate::kinds::ValueType::Number => "",
                            crate::kinds::ValueType::String => ", text",
                            crate::kinds::ValueType::Boolean => ", true or false",
                        };
                        t.push_str(ty);
                        match (m.min, m.max) {
                            (Some(a), Some(b)) => t.push_str(&format!(", {a} to {b}")),
                            (Some(a), None) => t.push_str(&format!(", at least {a}")),
                            (None, Some(b)) => t.push_str(&format!(", at most {b}")),
                            (None, None) => {}
                        }
                        if let Some(d) = &m.description {
                            t.push_str(&format!(" ({})", d.trim()));
                        }
                        t
                    })
                    .collect::<Vec<_>>()
                    .join("; "),
            );
            if let Some(row) = &k.results_row {
                item("Result table, one row each", fields(row, &k.defs));
            }
            item("Produces", names(&k.produces));
        }
    }
    item("Kind file", format!("`{}`", k.file));
    s
}

fn names(list: &[String]) -> String {
    list.iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn or_list(list: &[String]) -> String {
    let n: Vec<String> = list.iter().map(|r| format!("`{r}`")).collect();
    match n.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} or {last}", init.join(", ")),
    }
}

/// `#/$defs/name`, followed.
fn resolved<'a>(s: &'a Value, defs: &'a Map<String, Value>) -> &'a Value {
    s.get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix("#/$defs/"))
        .and_then(|n| defs.get(n))
        .unwrap_or(s)
}

/// What a value of a schema is, briefly: `text`, `a whole number`, `one of a, b`, `a list of
/// {aa, role}`.
fn shape(s: &Value, defs: &Map<String, Value>) -> String {
    let s = resolved(s, defs);
    if let Some(e) = s.get("enum").and_then(Value::as_array) {
        let vals: Vec<String> = e.iter().map(|v| format!("`{}`", plain(v))).collect();
        return format!("one of {}", vals.join(", "));
    }
    let ty = s.get("type").and_then(Value::as_str).unwrap_or("");
    match ty {
        "string" => match s.get("pattern").and_then(Value::as_str) {
            Some(p) if p.starts_with("^sha256:") => "a `sha256:` address".into(),
            _ => "text".into(),
        },
        "integer" => "a whole number".into(),
        "number" => "a number".into(),
        "boolean" => "true or false".into(),
        "array" => match s.get("items") {
            Some(i) => format!("a list of {}", shape(i, defs)),
            None => "a list".into(),
        },
        "object" => {
            let keys: Vec<String> = s
                .get("properties")
                .and_then(Value::as_object)
                .map(|p| p.keys().cloned().collect())
                .unwrap_or_default();
            if keys.is_empty() {
                "a mapping".into()
            } else {
                format!("{{{}}}", keys.join(", "))
            }
        }
        _ => "a value".into(),
    }
}

fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// An object schema's keys in prose: "`batch` (text, required): the batch's name".
fn fields(schema: &Value, defs: &Map<String, Value>) -> String {
    let schema = resolved(schema, defs);
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return String::new();
    };
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    props
        .iter()
        .map(|(k, s)| {
            let mut t = format!("`{k}` ({}", shape(s, defs));
            if required.contains(&k.as_str()) {
                t.push_str(", required");
            }
            t.push(')');
            if let Some(d) = resolved(s, defs).get("description").and_then(Value::as_str) {
                t.push_str(&format!(": {}", d.trim().trim_end_matches('.')));
            }
            t
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The logbook's kinds (or one) as JSON, with their schemas as written.
pub fn describe_json(lb: &Logbook, kind: Option<&str>) -> Result<Value, String> {
    let kinds: Vec<&Kind> = match kind {
        Some(k) => vec![find_kind(lb, k)?],
        None => lb.kinds.iter().collect(),
    };
    let list: Vec<Value> = kinds
        .iter()
        .map(|k| {
            let mut o = json!({
                "kind": k.kind_ref(),
                "type": k.record_type.as_str(),
                "title": k.title,
                "description": k.description,
                "prefix": k.prefix,
                "file": k.file,
                "locked": k.locked_keys(),
            });
            let m = o.as_object_mut().unwrap();
            match k.record_type {
                RecordType::Entity => {
                    m.insert("relations".into(), json!(k.relations));
                    m.insert("identity".into(), k.identity.clone());
                    m.insert("properties".into(), k.properties.clone());
                }
                RecordType::Entry => {
                    m.insert("subjects".into(), json!(k.subjects));
                    m.insert("protocol".into(), json!(k.protocol));
                    m.insert("params".into(), k.params.clone());
                    m.insert("measures".into(), json!(k.measures));
                    m.insert("results_row".into(), json!(k.results_row));
                    m.insert("produces".into(), json!(k.produces));
                }
            }
            if !k.defs.is_empty() {
                m.insert("$defs".into(), Value::Object(k.defs.clone()));
            }
            o
        })
        .collect();
    Ok(json!({ "conventions": CONVENTIONS, "kinds": list }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::lb;

    #[test]
    fn ox_159_describe_tells_each_kind_in_prose() {
        let lb = lb();
        let all = describe(&lb, None).unwrap();
        assert!(all.contains("## Entity kinds") && all.contains("## Entry kinds"));
        assert!(all.contains("never write one by hand"));
        let vhh = describe(&lb, Some("vhh")).unwrap();
        assert!(vhh.starts_with("### `vhh@1`: VHH"), "{vhh}");
        assert!(vhh.contains("- **IDs:** `VHH-…`"), "{vhh}");
        assert!(
            vhh.contains("`chains` (a list of {"),
            "the chain's keys, through $defs: {vhh}"
        );
        assert!(vhh.contains("`humanized_from`"));
        let bli = describe(&lb, Some("binding_bli@1")).unwrap();
        assert!(bli.contains("`KD` in nM"), "{bli}");
        assert!(bli.contains("- **Subjects:**"), "{bli}");
        assert!(bli.contains("- **Result table, one row each:**"), "{bli}");
        assert!(describe(&lb, Some("plasmid")).is_err());
        let j = describe_json(&lb, Some("vhh")).unwrap();
        assert_eq!(j["kinds"][0]["kind"], "vhh@1");
        assert_eq!(j["kinds"][0]["type"], "entity");
        assert_eq!(j["kinds"][0]["locked"][2], "identity");
        assert!(j["kinds"][0]["identity"]["properties"]["chains"].is_object());
    }
}
