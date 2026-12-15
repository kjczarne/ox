//! The Logbook's tools for agents, through Ox's MCP server as an agent calls them.

use super::super::tests::{vault, write};
use crate::mcp;
use ox_logbook::testing::*;
use serde_json::{Value, json};

fn call(v: &crate::vault::Vault, name: &str, args: Value, agent: Option<&str>) -> (String, bool) {
    let r = mcp::handle_as(
        v,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                 "params": { "name": name, "arguments": args } }),
        agent,
    )
    .unwrap();
    if let Some(e) = r.get("error") {
        return (e["message"].as_str().unwrap_or("").to_string(), true);
    }
    let text = r["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_string();
    (text, r["result"]["isError"] == true)
}

fn names(v: &crate::vault::Vault) -> Vec<String> {
    let r = mcp::handle_as(
        v,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        None,
    )
    .unwrap();
    r["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn ox_160_an_agent_drafts_and_seals_as_itself_for_the_user() {
    let (d, v, _) = vault();
    // Who the user is, as this device's settings say.
    let computer = tempfile::tempdir().unwrap();
    write(
        computer.path(),
        "device.toml",
        "[plugins.logbook]\nuser = \"ana\"\n",
    );
    v.set_computer_dir(Some(computer.path().to_path_buf()));
    assert!(names(&v).contains(&"logbook_draft_entry".to_string()));
    let agent = Some("Claude Code");
    // What the kinds are, then a draft about a lot.
    let (text, err) = call(
        &v,
        "logbook_describe",
        json!({ "kind": "binding_bli", "at": "Lab" }),
        agent,
    );
    assert!(!err && text.contains("binding_bli@1"), "{text}");
    let (text, err) = call(
        &v,
        "logbook_draft_entry",
        json!({
            "kind": "binding_bli", "at": "Lab", "date": "2026-11-26T09:00:00+01:00",
            "subjects": [{ "ref": LOT1, "role": "sample" }],
            "results": [{ "subject": LOT1, "measure": "KD", "value": 2.9, "unit": "nM" }],
            "model": "claude-opus-5-5",
        }),
        agent,
    );
    assert!(!err, "{text}");
    assert!(
        text.contains("recorded as yours (Claude Code) for ana"),
        "{text}"
    );
    let id = text.split_whitespace().nth(1).unwrap().to_string();
    let path = v.logbook_find(&id).unwrap().1;
    let written = std::fs::read_to_string(d.path().join(&path)).unwrap();
    assert!(
        written.contains(
            "recorded_by:\n  type: agent\n  agent: Claude Code\n  model: claude-opus-5-5\n  on_behalf_of: ana\n"
        ),
        "{written}"
    );
    assert!(written.contains("status: draft\n"));
    // Sealed, then in the log of the lot and in the matrix.
    let (text, err) = call(&v, "logbook_seal_entry", json!({ "id": id }), agent);
    assert!(!err, "{text}");
    let (text, _) = call(&v, "logbook_log", json!({ "id": LOT1, "depth": 0 }), agent);
    assert!(text.contains(&id) && text.contains("KD = 2.9 nM"), "{text}");
    let (text, _) = call(
        &v,
        "logbook_matrix",
        json!({ "kinds": ["lot"], "at": "Lab" }),
        agent,
    );
    assert!(text.starts_with("id,label,kind,KD (nM)"), "{text}");
    // Sealing again is refused, with why.
    let (text, err) = call(&v, "logbook_seal_entry", json!({ "id": id }), agent);
    assert!(err && text.contains("already sealed"), "{text}");
    // Agents draft entries; the user makes entities.
    let (text, err) = call(
        &v,
        "logbook_draft_entry",
        json!({ "kind": "vhh", "at": "Lab", "subjects": [] }),
        agent,
    );
    assert!(err && text.contains("entity kind"), "{text}");
}

#[test]
fn ox_160_an_agent_cannot_record_in_the_users_name() {
    let (d, v, _) = vault();
    // Who the user is, as this device's settings say.
    let computer = tempfile::tempdir().unwrap();
    write(
        computer.path(),
        "device.toml",
        "[plugins.logbook]\nuser = \"ana\"\n",
    );
    v.set_computer_dir(Some(computer.path().to_path_buf()));
    let agent = Some("Claude Code");
    // A new record by write_note must name the agent.
    let as_ana = format!(
        "---\nid: EXP-01JDA000000000000000000099\nkind: note@1\nstatus: draft\ndate: \"2026-11-26T09:00:00Z\"\n{ANA}subjects: []\n---\nA note\n"
    );
    let (text, err) = call(
        &v,
        "write_note",
        json!({ "path": "Lab/entries/n.md", "content": as_ana }),
        agent,
    );
    assert!(
        err && text.contains("recorded_by: {type: agent, agent: \"Claude Code\""),
        "{text}"
    );
    assert!(!d.path().join("Lab/entries/n.md").exists());
    let as_agent = as_ana.replace(
        ANA,
        "recorded_by: {type: agent, agent: Claude Code, model: m, on_behalf_of: ana}\n",
    );
    let (text, err) = call(
        &v,
        "write_note",
        json!({ "path": "Lab/entries/n.md", "content": as_agent }),
        agent,
    );
    assert!(!err, "{text}");
    // Editing a person's draft keeps its recorded_by, and is allowed.
    let r = v.read("Lab/entries/bli.md").unwrap();
    let (text, err) = call(
        &v,
        "write_note",
        json!({ "path": "Lab/entries/bli.md", "mode": "overwrite", "base_hash": r.hash,
                "content": format!("{}\nChecked.\n", r.content) }),
        agent,
    );
    assert!(!err, "{text}");
    // The way `ox logbook` reaches Ox records in the user's name, so agents are refused it.
    let r = mcp::handle_as(
        &v,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "ox/logbook",
                 "params": { "method": "logbook.new", "params": { "kind": "note", "at": "Lab" } } }),
        agent,
    )
    .unwrap();
    assert!(
        r["error"]["message"]
            .as_str()
            .unwrap()
            .contains("logbook_draft_entry"),
        "{r}"
    );
    let r = mcp::handle_as(
        &v,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "ox/logbook",
                 "params": { "method": "logbook.list" } }),
        agent,
    )
    .unwrap();
    assert!(r.get("result").is_some(), "questions are answered: {r}");
}

#[test]
fn ox_160_the_tools_are_offered_with_the_plugin_on_and_a_logbook() {
    let (d, v, _) = vault();
    assert!(
        names(&v).contains(&"logbook_log".to_string()),
        "on by default"
    );
    write(
        d.path(),
        ".ox/config.toml",
        "[plugins.logbook]\nenabled = false\n",
    );
    v.reload_config();
    assert!(!names(&v).iter().any(|n| n.starts_with("logbook_")));
    let (text, err) = call(&v, "logbook_log", json!({ "id": VHH1 }), Some("x"));
    assert!(err && text.contains("unknown tool"), "{text}");
    // A vault without a logbook offers none.
    let e = tempfile::tempdir().unwrap();
    write(e.path(), "A.md", "# A\n");
    let plain = crate::vault::Vault::open(e.path()).unwrap();
    assert!(!names(&plain).iter().any(|n| n.starts_with("logbook_")));
}
