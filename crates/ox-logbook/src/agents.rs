//! The Logbook's tools for agents (OX-160, Hydrox's FR-22 and FR-24): their names,
//! descriptions and input schemas. Ox's MCP server offers them beside its own tools, which
//! serve records as notes (`read_note` takes an ID, `search`, `validate`). An agent's records
//! say so: `recorded_by` is `{type: agent, agent, model, on_behalf_of}`, the agent named by its
//! MCP client and the person it acts for by the logbook. Agents may draft and seal entries;
//! only people sign (phase C).

use serde_json::{Value, json};

/// One tool: what an MCP server lists for it.
pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub schema: Value,
    /// It changes nothing.
    pub read_only: bool,
}

/// The tools, in the order they are listed.
pub fn tools() -> Vec<Tool> {
    let id = json!({ "type": "string", "description": "A record's ID, such as VHH-01JDAX3K9Q7M2V8T4N6R0P5W1C" });
    let at = json!({ "type": "string", "description": "The vault folder of the logbook, where the vault has more than one" });
    let strings = json!({ "type": "array", "items": { "type": "string" } });
    vec![
        Tool {
            name: "logbook_describe",
            title: "Describe a logbook's kinds",
            description: "The logbook's kinds in prose: for each entity and entry kind, its keys, identity, relations, subjects and their roles, parameters, measures and their units. Read it before drafting an entry. `kind` for one kind only (binding_bli, or binding_bli@1).",
            schema: json!({ "type": "object", "properties": { "kind": { "type": "string" }, "at": at } }),
            read_only: true,
        },
        Tool {
            name: "logbook_log",
            title: "An entity's log",
            description: "An entity's log: the entries about it and about what was made from it (the lots of a clone, the models trained from a dataset), newest first, each with its date, kind and results, and the entry that supersedes it if one does. `depth`: generations of what was made from it, 0, a number or all (default: the logbook's). `kinds`: entry kinds only. `drafts`: drafts too.",
            schema: json!({ "type": "object", "properties": {
                "id": id,
                "depth": { "type": "string", "description": "0, a number, or all" },
                "kinds": strings,
                "drafts": { "type": "boolean", "default": false },
            }, "required": ["id"] }),
            read_only: true,
        },
        Tool {
            name: "logbook_matrix",
            title: "Results matrix",
            description: "Entities by measures, as CSV: each cell the latest value from a sealed entry that nothing supersedes, its unit in the column's header. Filters: entity `kinds`, `entry_kinds` whose results count, `measures` (in the order of the columns), `tag`.",
            schema: json!({ "type": "object", "properties": {
                "kinds": strings, "entry_kinds": strings, "measures": strings,
                "tag": { "type": "string" }, "at": at,
            } }),
            read_only: true,
        },
        Tool {
            name: "logbook_draft_entry",
            title: "Draft a logbook entry",
            description: "Draft an entry of a kind, recorded as yours (type: agent) on behalf of the user. `subjects`: the entities it is about, [{ref: ID, role}], with the roles the kind allows. `results`: [{subject, measure, value, unit, qualifier}], each subject one of the entry's and each unit the measure's exactly (logbook_describe lists them); qualifier is =, <, >, <=, >= or ~ (default =). `date`: when the work was done, RFC 3339 with an offset (default now). `params`: the kind's parameters. `body`: Markdown after the frontmatter. `model`: the model you are, such as claude-opus-5-5. Returns the draft's ID and path and its problems: fix them (write_note on the path, keeping recorded_by) before sealing. A draft is free to change.",
            schema: json!({ "type": "object", "properties": {
                "kind": { "type": "string", "description": "An entry kind: binding_bli, or binding_bli@1" },
                "subjects": { "type": "array", "items": { "type": "object", "properties": {
                    "ref": { "type": "string" }, "role": { "type": "string" } }, "required": ["ref", "role"] } },
                "results": { "type": "array", "items": { "type": "object" } },
                "date": { "type": "string" },
                "label": { "type": "string" },
                "params": { "type": "object" },
                "body": { "type": "string" },
                "model": { "type": "string" },
                "at": at,
            }, "required": ["kind", "subjects"] }),
            read_only: false,
        },
        Tool {
            name: "logbook_seal_entry",
            title: "Seal a logbook entry",
            description: "Seal a draft entry: from then on it never changes, byte for byte, and where the logbook names a timestamp authority, the entry gets a trusted timestamp. Refused while it has errors. Seal only what the user asked you to record, or has checked. A sealed entry is corrected by a new entry that supersedes it, which the user makes in Ox.",
            schema: json!({ "type": "object", "properties": { "id": id }, "required": ["id"] }),
            read_only: false,
        },
    ]
}

/// The person an agent acts for, and the agent: `recorded_by` for its records.
pub fn recorded_by(agent: &str, model: Option<&str>, on_behalf_of: &str) -> Value {
    let model = model
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .unwrap_or("unknown");
    crate::make::agent(agent, model, on_behalf_of)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ox_160_the_tools_are_named_for_the_logbook_and_described() {
        let tools = tools();
        let names: Vec<&str> = tools.iter().map(|t| t.name).collect();
        assert_eq!(
            names,
            [
                "logbook_describe",
                "logbook_log",
                "logbook_matrix",
                "logbook_draft_entry",
                "logbook_seal_entry"
            ]
        );
        for t in &tools {
            assert_eq!(t.schema["type"], "object", "{}", t.name);
            for r in t.schema["required"].as_array().into_iter().flatten() {
                assert!(
                    t.schema["properties"].get(r.as_str().unwrap()).is_some(),
                    "{}",
                    t.name
                );
            }
            assert!(t.description.len() > 80, "{}", t.name);
        }
        assert_eq!(
            tools
                .iter()
                .filter(|t| !t.read_only)
                .map(|t| t.name)
                .collect::<Vec<_>>(),
            ["logbook_draft_entry", "logbook_seal_entry"]
        );
        assert_eq!(
            recorded_by("Claude Code", Some("claude-opus-5-5"), "ana"),
            json!({"type": "agent", "agent": "Claude Code", "model": "claude-opus-5-5", "on_behalf_of": "ana"})
        );
        assert_eq!(recorded_by("x", Some(" "), "ana")["model"], "unknown");
    }
}
