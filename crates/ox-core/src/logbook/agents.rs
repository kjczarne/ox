//! The Logbook's tools for agents in Ox's MCP server (OX-160): `ox-logbook`'s definitions,
//! answered by the functions `ox logbook` calls, with the agent as the one who records. They
//! are offered while the Logbook plugin is on and the vault has a logbook.

use super::ops::{self, LogP, MatrixP, NewP};
use crate::vault::{Error, Vault};
use ox_logbook::agents;
use ox_logbook::kinds::RecordType;
use ox_logbook::make;
use ox_logbook::record::{self, Parsed};
use ox_logbook::rules::Problem;
use serde_json::{Map, Value, json};
use std::fmt::Write;

/// The tools as MCP lists them, when the plugin is on and there is a logbook.
pub fn tools(v: &Vault) -> Vec<Value> {
    if !v.logbook_plugin_on() || v.logbooks().is_empty() {
        return Vec::new();
    }
    agents::tools()
        .into_iter()
        .map(|t| {
            json!({
                "name": t.name,
                "title": t.title,
                "description": t.description,
                "inputSchema": t.schema,
                "annotations": { "readOnlyHint": t.read_only, "openWorldHint": false },
            })
        })
        .collect()
}

/// Answer one of the tools for `agent`, or `None` when `name` is not one.
pub fn call(v: &Vault, name: &str, args: &Value, agent: &str) -> Option<Result<String, String>> {
    let s = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_string);
    let list = |k: &str| -> Vec<String> {
        args.get(k)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let answer = match name {
        "logbook_describe" => ops::describe(v, s("at").as_deref(), s("kind").as_deref(), false)
            .map(|r| r["text"].as_str().unwrap_or("").to_string()),
        "logbook_log" => {
            let id = s("id").unwrap_or_default();
            let depth = match args.get("depth") {
                Some(Value::Number(n)) => Some(n.to_string()),
                Some(Value::String(d)) => Some(d.clone()),
                _ => None,
            };
            let p = LogP {
                id: id.clone(),
                depth,
                kinds: list("kinds"),
                drafts: args.get("drafts").and_then(Value::as_bool).unwrap_or(false),
            };
            ops::log(v, &p).map(|items| log_text(&id, &items))
        }
        "logbook_matrix" => {
            let p = MatrixP {
                at: s("at"),
                entity_kinds: list("kinds"),
                entry_kinds: list("entry_kinds"),
                measures: list("measures"),
                tag: s("tag"),
            };
            ops::matrix(v, &p).map(|m| {
                if m.rows.is_empty() {
                    "No values: no sealed entry has results for these entities.".to_string()
                } else {
                    m.to_csv()
                }
            })
        }
        "logbook_draft_entry" => draft(v, args, agent),
        "logbook_seal_entry" => {
            let id = s("id").unwrap_or_default();
            v.logbook_seal(&id).map(|w| {
                let stamp = match &w.stamp {
                    Some(s) if s.time.is_some() => {
                        format!(" Timestamped {}.", s.time.as_deref().unwrap_or(""))
                    }
                    Some(s) => format!(
                        " Not yet timestamped{}: its token is asked for at the next commit.",
                        s.error
                            .as_deref()
                            .map(|e| format!(" ({e})"))
                            .unwrap_or_default()
                    ),
                    None => String::new(),
                };
                format!(
                    "Sealed {} ({}). It never changes again.{stamp}",
                    w.id, w.path
                )
            })
        }
        _ => return None,
    };
    Some(answer.map_err(|e| error_text(&e)))
}

fn draft(v: &Vault, args: &Value, agent: &str) -> crate::vault::Result<String> {
    let s = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_string);
    let kind = s("kind").unwrap_or_default();
    let book = v.logbook_at(s("at").as_deref())?;
    let k = make::find_kind(&book.lb, &kind).map_err(Error::Invalid)?;
    if k.record_type != RecordType::Entry {
        return Err(Error::Invalid(format!(
            "`{}` is an entity kind: agents draft entries, and the user makes entities in Ox",
            k.kind_ref()
        )));
    }
    let mut set = Map::new();
    for key in ["subjects", "results", "params"] {
        if let Some(val) = args.get(key).filter(|x| !x.is_null()) {
            set.insert(key.into(), val.clone());
        }
    }
    let user = v.logbook_user(None, Some(&book.vault_path("x")))?;
    let mut p = NewP {
        at: Some(book.dir.clone()),
        kind,
        label: s("label"),
        date: s("date"),
        set,
        body: s("body"),
        ..Default::default()
    };
    p.recorded_by = Some(agents::recorded_by(agent, s("model").as_deref(), &user));
    let w = v.logbook_new(&p)?;
    let mut out = format!(
        "Drafted {} at {}, recorded as yours ({agent}) for {user}.",
        w.id, w.path
    );
    if w.problems.is_empty() {
        out.push_str(" No problems: seal it with logbook_seal_entry once the user agrees.");
    } else {
        out.push_str(" Fix these before sealing it:");
        problem_lines(&mut out, &w.problems);
    }
    Ok(out)
}

fn problem_lines(out: &mut String, problems: &[Problem]) {
    for p in problems {
        let _ = write!(out, "\n  {p}");
    }
}

/// An error as an agent reads it: the message, and a refusal's problems.
fn error_text(e: &Error) -> String {
    let mut out = e.to_string();
    if let Error::Refused(r) = e
        && let Some(ps) = r.data.get("problems").and_then(Value::as_array)
    {
        let problems: Vec<Problem> = ps.iter().filter_map(problem_of).collect();
        problem_lines(&mut out, &problems);
    }
    out
}

fn problem_of(v: &Value) -> Option<Problem> {
    let rule = ox_logbook::rules::Rule::from_code(v.get("rule")?.as_str()?)?;
    let mut p = Problem::new(rule, v.get("path")?.as_str()?, v.get("message")?.as_str()?);
    if let Some(l) = v.get("line").and_then(Value::as_u64) {
        p = p.at(l as usize, 0);
    }
    Some(p)
}

fn log_text(id: &str, items: &[ox_logbook::query::LogItem]) -> String {
    if items.is_empty() {
        return format!("No entries in the log of {id}.");
    }
    let mut out = format!("{} entries in the log of {id}, newest first:", items.len());
    for i in items {
        let e = &i.entry;
        let _ = write!(
            out,
            "\n{}  {}  {}",
            e.date.as_deref().unwrap_or(""),
            e.id,
            e.kind
        );
        if let Some(l) = &e.label {
            let _ = write!(out, "  {l}");
        }
        if e.status.as_deref() == Some("draft") {
            out.push_str("  (draft)");
        }
        if let Some(s) = &i.superseded_by {
            let _ = write!(out, "  superseded by {s}");
        }
        if i.generation > 0 {
            let _ = write!(out, "  about {} (generation {})", i.via, i.generation);
        }
        for r in &i.results {
            let q = r.qualifier.as_deref().filter(|q| *q != "=").unwrap_or("");
            let value = match &r.value {
                Value::String(s) => s.clone(),
                x => x.to_string(),
            };
            let _ = write!(
                out,
                "\n    {} = {q}{value} {} ({})",
                r.measure,
                r.unit.as_deref().unwrap_or(""),
                r.subject
            );
        }
    }
    out
}

/// Before an agent writes a record with `write_note`: a new record, or a change of who
/// recorded one, must name the agent, so an agent's record is never taken for a person's.
pub fn may_write(v: &Vault, path: &str, new: &str, agent: &str) -> Result<(), String> {
    let Some(book) = v.logbook_of(path) else {
        return Ok(());
    };
    let rel = book.rel(path).unwrap_or(path);
    let Parsed::Record(rec) = record::parse(rel, new) else {
        return Ok(());
    };
    let by = rec.fm.get("recorded_by");
    let old = std::fs::read_to_string(v.root().join(path)).ok();
    let old_by = old.as_deref().and_then(|t| match record::parse(rel, t) {
        Parsed::Record(r) => r.fm.get("recorded_by").cloned(),
        _ => None,
    });
    if old.is_some() && old_by.as_ref() == by {
        return Ok(());
    }
    let is_agent = by.is_some_and(|b| b["type"] == "agent" && b["agent"] == agent);
    if is_agent {
        return Ok(());
    }
    let user = v
        .logbook_user(None, Some(path))
        .unwrap_or_else(|_| "the user".into());
    Err(format!(
        "{path} is a record in a logbook, and a record an agent writes says so: give it recorded_by: {{type: agent, agent: \"{agent}\", model: <the model you are>, on_behalf_of: \"{user}\"}}, and keep who recorded an existing record. To draft an entry, logbook_draft_entry does this for you."
    ))
}

#[cfg(test)]
mod tests;
