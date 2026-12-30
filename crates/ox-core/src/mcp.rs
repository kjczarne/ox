//! The MCP server (OX-36, OX-37): tools for agents such as Claude Code over the Model Context
//! Protocol (JSON-RPC 2.0, tools only).
//!
//! - A running Ox (`ox serve` or the desktop app) serves MCP over HTTP on 127.0.0.1 with a
//!   bearer token, and publishes the address in a private runtime file (see `instance`).
//! - `ox mcp` speaks MCP over stdio, which is how Claude Code starts it. It forwards every
//!   message to the running Ox for the vault, so tools see the open editor and writes go through
//!   the same core. With no Ox running it answers from its own copy of the vault; the editor
//!   tools then say that Ox is not open.
//! - `ox mcp install` registers `ox mcp` with Claude Code (`claude mcp add`).
//!
//! The protocol is small enough to implement directly here: `initialize`, `ping`, `tools/list`
//! and `tools/call`, over newline-delimited stdio or Streamable HTTP with JSON responses.

use crate::index::FileKind;
use crate::rpc;
use crate::vault::{Error, Vault, is_hidden};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const EDITOR_TIMEOUT: Duration = Duration::from_secs(4);
/// How long the user has to allow an agent's new command line (Send to) in Ox.
const APPROVE_TIMEOUT: Duration = Duration::from_secs(120);

pub const INSTRUCTIONS: &str = "Ox is the user's Markdown and HTML notes editor. These tools read and write the notes \
in one vault (an Obsidian-style folder). Paths are relative to the vault root, e.g. `Daily/2026-11-27.md`; \
read_note and the other note tools also accept a note name as a wikilink would (`Alpha`). \
get_active_note and get_selection return what the user has open in Ox right now, including unsaved edits. \
Writes appear in Ox at once. To change an existing note, read it first and pass its hash as base_hash, \
or use mode \"append\". Notes may have YAML frontmatter checked against schemas; validate reports problems. \
Before you write or change flashcards, call flashcards_guide: Ox has a syntax of its own for them.";

// ---------------------------------------------------------------------------------------------
// Tools

/// Hours as text: `6`, `1.5`.
fn hours_text(x: &Value) -> String {
    let h = x.as_f64().unwrap_or(0.0);
    if (h - h.round()).abs() < 0.005 {
        format!("{}", h.round() as i64)
    } else {
        format!("{h:.2}").trim_end_matches('0').to_string()
    }
}

fn tool(name: &str, title: &str, description: &str, schema: Value, read_only: bool) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": schema,
        "annotations": { "readOnlyHint": read_only, "openWorldHint": false },
    })
}

/// The tools for this vault: Ox's, and the Logbook's while its plugin is on and the vault has
/// a logbook.
pub fn tools_for(v: &Vault) -> Vec<Value> {
    let mut all = tools();
    all.extend(crate::logbook::agents::tools(v));
    all
}

pub fn tools() -> Vec<Value> {
    let path = json!({ "type": "string", "description": "Vault-relative path (Projects/Alpha.md) or a note name as in a wikilink (Alpha)" });
    vec![
        tool(
            "search",
            "Search notes",
            "Full-text search over the vault. Words match anywhere in words; quote a phrase for an exact match. Filters: tag:#name, path:Folder/, file:name, kind:html, field=value (frontmatter).",
            json!({ "type": "object", "properties": { "query": { "type": "string" }, "limit": { "type": "integer", "minimum": 1, "maximum": 200, "default": 30 } }, "required": ["query"] }),
            true,
        ),
        tool(
            "read_note",
            "Read a note",
            "The text of a note, with its hash (pass it to write_note as base_hash to change the note). Optionally a range of lines (1-based, inclusive). For notes with 3DMD depth tags ({d1}, {d2}, {sd2}…{e}), `depth` reads the note at that level of detail (untagged text and depth N or less, tags removed): read depth 1 or 2 first for a summary, then deeper where needed.",
            json!({ "type": "object", "properties": { "path": path, "start_line": { "type": "integer", "minimum": 1 }, "end_line": { "type": "integer", "minimum": 1 }, "depth": { "type": "integer", "minimum": 1 } }, "required": ["path"] }),
            true,
        ),
        tool(
            "list_notes",
            "List notes",
            "Notes in the vault, optionally in a folder, with a tag (including tags under it), or whose name matches a fuzzy query.",
            json!({ "type": "object", "properties": { "folder": { "type": "string" }, "tag": { "type": "string" }, "name": { "type": "string" }, "limit": { "type": "integer", "minimum": 1, "maximum": 2000, "default": 200 }, "offset": { "type": "integer", "minimum": 0, "default": 0 } } }),
            true,
        ),
        tool(
            "outline",
            "Outline of a note",
            "The headings of a note with their line numbers, and the metadata of sections that have some (a `meta` code block of YAML right under the heading).",
            json!({ "type": "object", "properties": { "path": path }, "required": ["path"] }),
            true,
        ),
        tool(
            "backlinks",
            "Backlinks",
            "Notes that link to a note, with the linking lines. With unlinked: true, also notes that mention its name without a link.",
            json!({ "type": "object", "properties": { "path": path, "unlinked": { "type": "boolean", "default": false } }, "required": ["path"] }),
            true,
        ),
        tool(
            "query",
            "Query notes",
            "Run a Dataview-like query: TABLE fields | LIST | TASK, then FROM (#tag, \"folder\", [[note]]), WHERE, SORT, GROUP BY, LIMIT. Fields are frontmatter keys, key:: value fields and file.* (name, path, folder, mtime, tags, inlinks, outlinks).",
            json!({ "type": "object", "properties": { "query": { "type": "string" }, "from_note": { "type": "string", "description": "The note the query runs from (for this.*)" } }, "required": ["query"] }),
            true,
        ),
        tool(
            "query_tasks",
            "Query tasks",
            "Run an Obsidian Tasks query, one statement per line, e.g. \"not done\\ndue before in 1 week\\nsort by due\". Tasks are listed with their file and line. Besides Tasks' statements: assignee is <name> (or is me), assignee in team <team>, has/no assignee, has/no estimate, estimate above 4h, field <key> is <value>, has field <key>, group by assignee. Items from GitHub projects and searches are included only with a source statement: source is github:<owner>/<number>, source includes github.",
            json!({ "type": "object", "properties": { "query": { "type": "string" }, "from_note": { "type": "string" } }, "required": ["query"] }),
            true,
        ),
        tool(
            "calendar",
            "Calendar",
            "The user's calendar for some days: events (list items with [startTime:: 14:00] or [allDay:: true], event notes, sections with such metadata; repeating ones on each of their days) and tasks with a time, scheduled or due. Lists each with its file and line, and says where a meeting has notes. To add an event, append a line such as `- Dentist [date:: 2027-01-12] [startTime:: 14:00] [endTime:: 15:00]` to a note; one that repeats has [repeat:: every week on Tuesday], with date as its first day. Notes on a meeting go in that day's daily note under a heading with the meeting's title. Meetings from calendars the user subscribes to (Outlook, Google) are listed too, and cannot be changed.",
            json!({ "type": "object", "properties": {
                "from": { "type": "string", "description": "YYYY-MM-DD; default: today" },
                "to": { "type": "string", "description": "YYYY-MM-DD, at most a year later; default: the same day" }
            } }),
            true,
        ),
        tool(
            "task_graph",
            "Task dependencies",
            "Which tasks wait for which (P20): a task waits for another when its line names the other's ID (⛔ id or [dependsOn:: id], with 🆔 id or [id:: id] on the other). With task (a path:line as query_tasks lists it): that task, what it waits for and what waits for it, `depth` levels each way (0: all). Otherwise the tasks a Tasks query finds (default: not done) that wait or are waited for, with whole chains. Lists each task with what it waits for and blocks, the critical path (the chain that decides when the last task can finish), and problems: IDs no task has, IDs on two tasks, and loops.",
            json!({ "type": "object", "properties": {
                "query": { "type": "string", "description": "A Tasks query; default: not done" },
                "task": { "type": "string", "description": "path:line of one task, as query_tasks lists it" },
                "depth": { "type": "integer", "minimum": 0, "default": 1 },
                "from_note": { "type": "string" }
            } }),
            true,
        ),
        tool(
            "team_load",
            "Team load",
            "Each person's planned hours against their capacity, week by week, from the open tasks assigned to them ([assignee:: Name] in notes, assignees on GitHub items), their estimates ([estimate:: 4h], else the default) and dates. With person: that person's open tasks in the order they would be worked (priority, then urgency, then due date), each with the day it would be done and whether that is after its due date. Use it to see who can take more work and what is at risk.",
            json!({ "type": "object", "properties": {
                "team": { "type": "string", "description": "A team from the people's entries; empty: everyone" },
                "weeks": { "type": "integer", "default": 4 },
                "person": { "type": "string", "description": "One person's forecast instead of the load" }
            } }),
            true,
        ),
        tool(
            "find_reference",
            "Find references",
            "Search the reference library (Zotero, or the vault's .bib or CSL JSON file) by author, title, year or key. Cite a result in a note as [@key], or [@key, p. 12] for a page; never invent a reference.",
            json!({ "type": "object", "properties": { "query": { "type": "string" }, "limit": { "type": "integer", "default": 10 } }, "required": ["query"] }),
            true,
        ),
        tool(
            "get_reference",
            "Get a reference",
            "One reference by its citation key: authors, title, year, where it appeared, DOI, URL, abstract, the formatted reference, and its literature note if there is one.",
            json!({ "type": "object", "properties": { "key": { "type": "string", "description": "The citation key, with or without @" } }, "required": ["key"] }),
            true,
        ),
        tool(
            "get_active_note",
            "Active note",
            "The note the user has open in Ox (the last note they were in), with its current text including unsaved edits, the cursor line, and the other open notes.",
            json!({ "type": "object", "properties": { "include_content": { "type": "boolean", "default": true } } }),
            true,
        ),
        tool(
            "get_selection",
            "Selection",
            "The text the user has selected in the active note in Ox, with its line range.",
            json!({ "type": "object", "properties": {} }),
            true,
        ),
        tool(
            "open_note",
            "Open a note",
            "Open a note in Ox for the user, optionally at a line (1-based), in the main pane or a new tab.",
            json!({ "type": "object", "properties": { "path": path, "line": { "type": "integer", "minimum": 1 }, "new_tab": { "type": "boolean", "default": false } }, "required": ["path"] }),
            false,
        ),
        tool(
            "flashcards_guide",
            "How to write flashcards",
            "How flashcards are written in Ox's notes (questions, clozes, lists of terms, decks), and the decks the user has. Call it before you create or change flashcards; then write them with write_note.",
            json!({ "type": "object", "properties": {} }),
            true,
        ),
        tool(
            "write_note",
            "Write a note",
            "Create a note (mode create, the default; fails if it exists), replace one (mode overwrite, which needs base_hash from read_note), or add text to its end (mode append). Only Markdown notes (.md, .qmd and the like) and .html notes. Returns the new hash and any problems found in the note.",
            json!({ "type": "object", "properties": { "path": { "type": "string", "description": "Vault-relative path ending in .md, .qmd or .html" }, "content": { "type": "string" }, "mode": { "type": "string", "enum": ["create", "overwrite", "append"], "default": "create" }, "base_hash": { "type": "string" } }, "required": ["path", "content"] }),
            false,
        ),
        tool(
            "list_templates",
            "List templates",
            "The user's note templates (in the templates folder and .ox/templates), each with the engine it uses: plain placeholders, or Jinja (ox-template: jinja) with conditions, loops and lookups into the vault. Make a note from one with new_note_from_template.",
            json!({ "type": "object", "properties": {} }),
            true,
        ),
        tool(
            "new_note_from_template",
            "New note from a template",
            "Create a note from one of the user's templates, as Ox does when the user picks one: the date, title and the template's other values filled in, and a Jinja template's lookups into the vault run. A template that asks questions (a prompt, a choice from a list, the clipboard) makes nothing the first time: it answers with its questions, each with its key, its default and its options. Call again with `answers` keyed by those keys, or `defaults: true` to take the default of each one not answered. The note's title is its file name unless `title` is given.",
            json!({ "type": "object", "properties": {
                "template": { "type": "string", "description": "A template's path from list_templates, or its name" },
                "path": { "type": "string", "description": "The new note's vault-relative path; .md is added when it has no extension" },
                "title": { "type": "string" },
                "answers": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Answers to the template's questions, by their keys" },
                "defaults": { "type": "boolean", "default": false }
            }, "required": ["template", "path"] }),
            false,
        ),
        tool(
            "capture",
            "Capture into the inbox",
            "Put a thought, task or link into the user's inbox, a note of its own for them to sort out in their next review. A line that begins with [ ] is a task. Use it for things the user should decide about later; use write_note to change a note now.",
            json!({ "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] }),
            false,
        ),
        tool(
            "comments",
            "Read a note's comments",
            "The comment threads in a Markdown or HTML note or a notebook: each with its label (c1, c2…), the passage it is on, who wrote it and when, and its replies. Threads on code (a notebook's code cells, the code blocks of a note that runs) are listed too.",
            json!({ "type": "object", "properties": { "path": path }, "required": ["path"] }),
            true,
        ),
        tool(
            "add_comment",
            "Comment on a note",
            "Leave a comment on a passage of a note or notebook, under your name, for the user to read and answer, without changing the note's words: quote the passage exactly as it is written (nth: which time it occurs, from 0, if it occurs more than once). On text, the passage is highlighted and the comment becomes a footnote labelled c1, c2…; on code (a notebook's code cell, a code block of a note that runs), the comment is kept beside the code, in the notebook's metadata. Use it to review a note; use reply_comment to answer a thread.",
            json!({ "type": "object", "properties": { "path": path, "quote": { "type": "string", "description": "The passage, exactly as in the note, within one line" }, "nth": { "type": "integer", "minimum": 0, "default": 0 }, "text": { "type": "string" } }, "required": ["path", "quote", "text"] }),
            false,
        ),
        tool(
            "reply_comment",
            "Reply to a comment",
            "Reply in a comment thread of a note (its label, such as c1, from the comments tool), under your name.",
            json!({ "type": "object", "properties": { "path": path, "id": { "type": "string" }, "text": { "type": "string" } }, "required": ["path", "id", "text"] }),
            false,
        ),
        tool(
            "resolve_comment",
            "Resolve a comment thread",
            "Take a thread away once it is dealt with: its reference, its footnote and the highlight it added (or, on code, the thread kept beside it). Only if the user lets agents resolve (the Comments plugin's setting); otherwise tell the user it can be resolved.",
            json!({ "type": "object", "properties": { "path": path, "id": { "type": "string" } }, "required": ["path", "id"] }),
            false,
        ),
        tool(
            "validate",
            "Validate notes",
            "Problems in a note's frontmatter (YAML, dates, tags, schema) and undeclared tags; without a path, every note that has problems.",
            json!({ "type": "object", "properties": { "path": path } }),
            true,
        ),
        tool(
            "send_to",
            "Send a note to a program",
            "Run a program on a Markdown note with the options kept under the program's name in its frontmatter (such as `pandoc:` with `to`, `output`, `V`), as the user's Send to does in Ox: in the note's folder, with the note's file last. Only programs the user allows. A command line the user has not run before, or whose options changed, is put to the user in Ox first. Returns the command line, the exit status, the output file and the end of what the program printed. `program` may be left out when the note has options for one program only. Programs offered for every note, such as `quarto` (its render) while the Quarto plugin is on, need no key in the note and run only when named.",
            json!({ "type": "object", "properties": { "path": path, "program": { "type": "string", "description": "The frontmatter key naming the program, such as pandoc, or a program offered for every note, such as quarto" } }, "required": ["path"] }),
            false,
        ),
    ]
}

struct ToolError(String);

impl From<Error> for ToolError {
    fn from(e: Error) -> Self {
        ToolError(e.to_string())
    }
}
impl From<rpc::RpcError> for ToolError {
    fn from(e: rpc::RpcError) -> Self {
        ToolError(e.message)
    }
}
impl From<String> for ToolError {
    fn from(e: String) -> Self {
        ToolError(e)
    }
}
impl From<crate::sendto::Problem> for ToolError {
    fn from(e: crate::sendto::Problem) -> Self {
        ToolError(e.message)
    }
}

type ToolResult = Result<String, ToolError>;

fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn req_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, ToolError> {
    str_arg(args, key).ok_or_else(|| ToolError(format!("`{key}` is required")))
}

fn uint_arg(args: &Value, key: &str) -> Option<u64> {
    args.get(key).and_then(Value::as_u64)
}

/// A vault path from a path or a note name.
fn resolve_note(v: &Vault, input: &str) -> Result<String, ToolError> {
    let p = input
        .trim()
        .trim_start_matches("./")
        .trim_start_matches('/');
    let p = p.trim_start_matches("[[").trim_end_matches("]]");
    let idx = v.index();
    if idx.get(p).is_some() {
        return Ok(p.to_string());
    }
    let md = format!("{p}.md");
    if idx.get(&md).is_some() {
        return Ok(md);
    }
    if let Some(found) = idx.resolve(p, "") {
        return Ok(found);
    }
    Err(ToolError(format!(
        "No note `{input}` in the vault. Use list_notes or search to find it."
    )))
}

fn cell_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(cell_text).collect::<Vec<_>>().join(", "),
        Value::Object(o) => {
            if let Some(l) = o.get("$link").and_then(Value::as_str) {
                format!("[[{}]]", l.trim_end_matches(".md"))
            } else if let Some(d) = o.get("$date").and_then(Value::as_str) {
                d.to_string()
            } else if let Some(d) = o.get("$dur").and_then(Value::as_str) {
                d.to_string()
            } else {
                Value::Object(o.clone()).to_string()
            }
        }
        other => other.to_string(),
    }
    .replace('|', "\\|")
    .replace('\n', " ")
}

fn task_line(t: &Value) -> String {
    let mut s = format!(
        "- [{}] {}",
        t["status"].as_str().unwrap_or(" "),
        t["description"].as_str().unwrap_or("")
    );
    for (k, label) in [
        ("start", "start"),
        ("scheduled", "scheduled"),
        ("due", "due"),
        ("done", "done"),
    ] {
        if let Some(d) = t.get(k).and_then(Value::as_str) {
            let _ = write!(s, " [{label}:: {d}]");
        }
    }
    if let Some(p) = t
        .get("priority")
        .and_then(Value::as_str)
        .filter(|p| *p != "none")
    {
        let _ = write!(s, " [priority:: {p}]");
    }
    if let Some(r) = t.get("recurrence").and_then(Value::as_str) {
        let _ = write!(s, " [repeat:: {r}]");
    }
    let _ = write!(
        s,
        " — {}:{}",
        t["path"].as_str().unwrap_or(""),
        t["line"].as_u64().unwrap_or(0) + 1
    );
    s
}

/// Run a tool for another client of the tools (the agent): its text, or the error's.
pub fn call_tool_text(v: &Vault, name: &str, args: &Value) -> Result<String, String> {
    call_tool_text_as(v, name, args, "agent")
}

/// The same, for `agent`, who is named in the record of agents' changes (`agent_changes`).
pub fn call_tool_text_as(
    v: &Vault,
    name: &str,
    args: &Value,
    agent: &str,
) -> Result<String, String> {
    call_tool(v, name, args, agent).map_err(|e| e.0)
}

/// The same, within a notes-only conversation's scope when there is one (P21).
pub fn call_tool_text_scoped(
    v: &Vault,
    name: &str,
    args: &Value,
    agent: &str,
    scope: Option<&Scope>,
) -> Result<String, String> {
    match scope {
        Some(s) => call_scoped(v, name, args, agent, s),
        None => call_tool(v, name, args, agent),
    }
    .map_err(|e| e.0)
}

/// The name an agent gives in `initialize` (its `clientInfo`): its title, else its name.
pub fn client_name(msg: &Value) -> Option<String> {
    if msg.get("method").and_then(Value::as_str) != Some("initialize") {
        return None;
    }
    let info = msg.get("params")?.get("clientInfo")?;
    let name = ["title", "name"].iter().find_map(|k| {
        info.get(*k)
            .and_then(Value::as_str)
            .filter(|n| !n.trim().is_empty())
    })?;
    Some(crate::agent_changes::clean_name(name))
}

/// The agent in each HTTP session: the session's id, given in the reply to `initialize`.
static SESSIONS: parking_lot::Mutex<Vec<(String, String)>> = parking_lot::Mutex::new(Vec::new());
const MAX_SESSIONS: usize = 256;

fn new_session(agent: &str) -> String {
    let id = random_token();
    let mut s = SESSIONS.lock();
    if s.len() >= MAX_SESSIONS {
        s.remove(0);
    }
    s.push((id.clone(), agent.to_string()));
    id
}

fn session_agent(id: &str) -> Option<String> {
    SESSIONS
        .lock()
        .iter()
        .find(|(s, _)| s == id)
        .map(|(_, a)| a.clone())
}

fn call_tool(v: &Vault, name: &str, args: &Value, agent: &str) -> ToolResult {
    if let Some(r) = crate::logbook::agents::call(v, name, args, agent) {
        return r.map_err(ToolError);
    }
    match name {
        "search" => {
            let q = req_str(args, "query")?;
            let limit = uint_arg(args, "limit").unwrap_or(30).clamp(1, 200);
            let r = rpc::dispatch(v, "search.query", json!({ "q": q, "limit": limit }))?;
            let hits = r["hits"].as_array().cloned().unwrap_or_default();
            let mut out = format!(
                "{} matching notes{}\n",
                r["total"],
                if hits.len() < r["total"].as_u64().unwrap_or(0) as usize {
                    format!(" (first {})", hits.len())
                } else {
                    String::new()
                }
            );
            for h in hits {
                let _ = writeln!(out, "\n{}", h["path"].as_str().unwrap_or(""));
                for m in h["matches"].as_array().into_iter().flatten().take(5) {
                    let _ = writeln!(
                        out,
                        "  {}: {}",
                        m["line"].as_u64().unwrap_or(0) + 1,
                        m["text"].as_str().unwrap_or("").trim()
                    );
                }
                let more = h["total_matches"].as_u64().unwrap_or(0).saturating_sub(5);
                if more > 0 {
                    let _ = writeln!(out, "  … {more} more");
                }
            }
            Ok(out)
        }
        "read_note" => {
            let path = resolve_note(v, req_str(args, "path")?)?;
            let mut r = v.read(&path)?;
            // 3DMD: the note at a level of detail.
            if let Some(d) = uint_arg(args, "depth") {
                r.content = crate::depth::render_text(&r.content, d.min(u32::MAX as u64) as u32);
            }
            let lines: Vec<&str> = r.content.split('\n').collect();
            let n = lines.len();
            let a = uint_arg(args, "start_line").unwrap_or(1).max(1) as usize;
            let b = (uint_arg(args, "end_line").unwrap_or(n as u64) as usize).min(n);
            let body = if a == 1 && b == n {
                r.content.clone()
            } else if a > b {
                String::new()
            } else {
                lines[a - 1..b].join("\n")
            };
            let range = if a == 1 && b == n {
                format!("{n} lines")
            } else {
                format!("lines {a}–{b} of {n}")
            };
            Ok(format!("{path} ({range}, hash {})\n\n{body}", r.hash))
        }
        "list_notes" => {
            let idx = v.index();
            let folder = str_arg(args, "folder").map(|f| format!("{}/", f.trim_matches('/')));
            let tag = str_arg(args, "tag").map(|t| t.trim_start_matches('#').to_lowercase());
            let limit = uint_arg(args, "limit").unwrap_or(200).clamp(1, 2000) as usize;
            let offset = uint_arg(args, "offset").unwrap_or(0) as usize;
            let mut paths: Vec<String> = if let Some(q) = str_arg(args, "name") {
                let opts = crate::switcher::Options {
                    limit: 2000,
                    headings: false,
                    aliases: true,
                    notes_only: true,
                    recent: &[],
                };
                let mut seen = std::collections::HashSet::new();
                crate::switcher::query(&idx, q, &opts)
                    .into_iter()
                    .map(|h| h.path)
                    .filter(|p| seen.insert(p.clone()))
                    .collect()
            } else {
                let mut p: Vec<String> = idx
                    .files
                    .values()
                    .filter(|e| e.kind.is_note())
                    .map(|e| e.path.clone())
                    .collect();
                p.sort();
                p
            };
            paths.retain(|p| {
                let e = idx.get(p);
                folder.as_ref().is_none_or(|f| p.starts_with(f.as_str()))
                    && tag.as_ref().is_none_or(|t| {
                        e.and_then(|e| e.note.as_ref()).is_some_and(|n| {
                            n.tags.iter().any(|x| {
                                let x = x.to_lowercase();
                                x == *t || x.starts_with(&format!("{t}/"))
                            })
                        })
                    })
            });
            let total = paths.len();
            let mut out = format!(
                "{total} notes{}\n",
                if total > offset + limit || offset > 0 {
                    format!(" (showing {}–{})", offset + 1, (offset + limit).min(total))
                } else {
                    String::new()
                }
            );
            for p in paths.into_iter().skip(offset).take(limit) {
                let title = idx
                    .get(&p)
                    .and_then(|e| e.note.as_ref())
                    .and_then(|n| n.title.clone());
                match title {
                    Some(t) => {
                        let _ = writeln!(out, "{p} — {t}");
                    }
                    None => {
                        let _ = writeln!(out, "{p}");
                    }
                }
            }
            Ok(out)
        }
        "find_reference" => {
            let q = req_str(args, "query")?;
            let limit = uint_arg(args, "limit").unwrap_or(10).clamp(1, 50) as usize;
            let lib = v.library().ok_or_else(|| {
                ToolError(
                    "there is no reference library (see [citations] in .ox/config.toml)".into(),
                )
            })?;
            let hits = lib.search(q, limit);
            if hits.is_empty() {
                return Ok(format!(
                    "No references match {q:?} in {} references",
                    lib.len()
                ));
            }
            let idx = v.index();
            let mut out = String::new();
            for r in hits {
                let _ = write!(out, "@{} — {}", r.key, crate::library::short_detail(r));
                if let Some(c) = &r.container {
                    let _ = write!(out, ". {c}");
                }
                if let Some(n) = idx.resolve_cite(&r.key, "") {
                    let _ = write!(out, " (literature note: {n})");
                }
                out.push('\n');
            }
            Ok(out)
        }
        "get_reference" => {
            let key = req_str(args, "key")?.trim_start_matches('@');
            let lib = v
                .library()
                .ok_or_else(|| ToolError("there is no reference library".into()))?;
            let r = lib.get(key).ok_or_else(|| {
                ToolError(format!("@{key} is not in the library; use find_reference"))
            })?;
            let mut out = format!("@{}\nTitle: {}\n", r.key, r.title);
            if !r.authors.is_empty() {
                let _ = writeln!(out, "Authors: {}", r.authors.join("; "));
            }
            for (label, val) in [
                ("Date", &r.date),
                ("In", &r.container),
                ("Volume", &r.volume),
                ("Issue", &r.issue),
                ("Pages", &r.page),
                ("Publisher", &r.publisher),
                ("DOI", &r.doi),
                ("URL", &r.url),
            ] {
                if let Some(x) = val {
                    let _ = writeln!(out, "{label}: {x}");
                }
            }
            let _ = writeln!(out, "Type: {}", r.kind);
            if let Ok(style) = v.cite_style()
                && let Some(h) = lib.entry_html(&style, key)
            {
                let _ = writeln!(
                    out,
                    "Reference ({}): {}",
                    style.name,
                    crate::library::html_to_text(&h)
                );
            }
            match v.index().resolve_cite(key, "") {
                Some(n) => {
                    let _ = writeln!(out, "Literature note: {n}");
                }
                None => {
                    let _ = writeln!(out, "Literature note: none yet");
                }
            }
            if let Some(a) = &r.abstract_ {
                let _ = writeln!(out, "\nAbstract: {a}");
            }
            let _ = writeln!(out, "\nCite it as [@{}].", r.key);
            Ok(out)
        }
        "outline" => {
            let path = resolve_note(v, req_str(args, "path")?)?;
            let idx = v.index();
            let note = idx
                .get(&path)
                .and_then(|e| e.note.as_ref())
                .ok_or_else(|| ToolError(format!("{path} is not a note")))?;
            if note.headings.is_empty() {
                return Ok(format!("{path} has no headings"));
            }
            let mut out = format!("{path}\n");
            for h in &note.headings {
                // A section's own metadata (P26) with it.
                let meta = crate::sections::at(note, h.line)
                    .and_then(|s| s.meta.as_ref())
                    .map(|m| format!(" {m}"))
                    .unwrap_or_default();
                let _ = writeln!(
                    out,
                    "{}{} {} (line {}){meta}",
                    "  ".repeat(h.level.saturating_sub(1) as usize),
                    "#".repeat(h.level as usize),
                    h.text,
                    h.line + 1
                );
            }
            Ok(out)
        }
        "backlinks" => {
            let path = resolve_note(v, req_str(args, "path")?)?;
            let mut out = String::new();
            let section = |out: &mut String, title: &str, r: Value| {
                let files = r.as_array().cloned().unwrap_or_default();
                let _ = writeln!(out, "{title}: {} notes", files.len());
                for f in files {
                    let _ = writeln!(out, "\n{}", f["path"].as_str().unwrap_or(""));
                    for it in f["items"].as_array().into_iter().flatten().take(8) {
                        let _ = writeln!(
                            out,
                            "  {}: {}",
                            it["line"].as_u64().unwrap_or(0) + 1,
                            it["text"].as_str().unwrap_or("").trim()
                        );
                    }
                }
            };
            section(
                &mut out,
                &format!("Linked mentions of {path}"),
                rpc::dispatch(v, "links.backlinks", json!({ "path": path }))?,
            );
            if args
                .get("unlinked")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                out.push('\n');
                section(
                    &mut out,
                    "Unlinked mentions",
                    rpc::dispatch(v, "links.unlinked", json!({ "path": path }))?,
                );
            }
            Ok(out)
        }
        "query" => {
            let q = req_str(args, "query")?;
            let from = match str_arg(args, "from_note") {
                Some(n) => Some(resolve_note(v, n)?),
                None => None,
            };
            let r = rpc::dispatch(v, "query.run", json!({ "query": q, "path": from }))?;
            let errors: Vec<&str> = r["errors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !errors.is_empty() {
                return Err(ToolError(format!("Query error: {}", errors.join("; "))));
            }
            let kind = r["kind"].as_str().unwrap_or("table");
            let cols: Vec<String> = r["columns"]
                .as_array()
                .into_iter()
                .flatten()
                .map(cell_text)
                .collect();
            let mut out = format!("{} results\n", r["count"]);
            for g in r["groups"].as_array().into_iter().flatten() {
                if !g["key"].is_null() {
                    let _ = writeln!(out, "\n## {}", cell_text(&g["key"]));
                }
                let rows = g["rows"].as_array().cloned().unwrap_or_default();
                match kind {
                    "task" => {
                        for row in rows {
                            if let Some(t) = row.get("task") {
                                let _ = writeln!(out, "{}", task_line(t));
                            }
                        }
                    }
                    "list" => {
                        for row in rows {
                            let cells: Vec<String> = row["cells"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(cell_text)
                                .collect();
                            let _ = writeln!(out, "- {}", cells.join(": "));
                        }
                    }
                    _ => {
                        let _ = writeln!(
                            out,
                            "\n| {} |\n|{}|",
                            cols.join(" | "),
                            " --- |".repeat(cols.len().max(1))
                        );
                        for row in rows {
                            let cells: Vec<String> = row["cells"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(cell_text)
                                .collect();
                            let _ = writeln!(out, "| {} |", cells.join(" | "));
                        }
                    }
                }
            }
            Ok(out)
        }
        "calendar" => {
            let day = |k: &str, or: chrono::NaiveDate| match str_arg(args, k) {
                Some(s) => chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .map_err(|_| ToolError(format!("{k} is not a date (YYYY-MM-DD): {s}"))),
                None => Ok(or),
            };
            let from = day("from", Vault::today())?;
            let to = day("to", from)?;
            if to < from || (to - from).num_days() > 366 {
                return Err(ToolError(
                    "to must be the same day as from, or up to a year later".into(),
                ));
            }
            let r = rpc::dispatch(
                v,
                "calendar.query",
                json!({ "source": "not done", "from": from, "to": to }),
            )?;
            Ok(calendar_text(&r, from, to))
        }
        "query_tasks" => {
            let q = req_str(args, "query")?;
            let from = match str_arg(args, "from_note") {
                Some(n) => Some(resolve_note(v, n)?),
                None => None,
            };
            let r = rpc::dispatch(v, "tasks.query", json!({ "query": q, "path": from }))?;
            let errors: Vec<&str> = r["errors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !errors.is_empty() {
                return Err(ToolError(format!(
                    "Tasks query error: {}",
                    errors.join("; ")
                )));
            }
            let mut out = format!("{} tasks\n", r["total"]);
            for g in r["groups"].as_array().into_iter().flatten() {
                let names: Vec<&str> = g["names"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|n| !n.is_empty())
                    .collect();
                if !names.is_empty() {
                    let _ = writeln!(out, "\n## {}", names.join(" › "));
                }
                for t in g["tasks"].as_array().into_iter().flatten() {
                    let _ = writeln!(out, "{}", task_line(t));
                }
            }
            Ok(out)
        }
        "task_graph" => {
            let from = match str_arg(args, "from_note") {
                Some(n) => Some(resolve_note(v, n)?),
                None => None,
            };
            let depth = args.get("depth").and_then(Value::as_u64).unwrap_or(1);
            let params = match str_arg(args, "task").filter(|t| !t.trim().is_empty()) {
                Some(t) => {
                    // As query_tasks lists it: the line counts from 1.
                    let (path, line) = t
                        .trim()
                        .rsplit_once(':')
                        .and_then(|(p, l)| Some((p, l.trim().parse::<u32>().ok()?)))
                        .ok_or_else(|| ToolError(format!("Not a task's path:line: {t}")))?;
                    let path = resolve_note(v, path)?;
                    json!({ "key": format!("{path}:{}", line.saturating_sub(1)), "before": depth, "after": depth })
                }
                None => {
                    let q = str_arg(args, "query")
                        .filter(|q| !q.trim().is_empty())
                        .unwrap_or("not done");
                    json!({ "source": format!("{q}\nshow critical path"), "path": from })
                }
            };
            let r = rpc::dispatch(v, "tasks.graph", params)?;
            let errors: Vec<&str> = r["errors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !errors.is_empty() {
                return Err(ToolError(format!(
                    "Tasks query error: {}",
                    errors.join("; ")
                )));
            }
            let nodes = r["nodes"].as_array().cloned().unwrap_or_default();
            let edges = r["edges"].as_array().cloned().unwrap_or_default();
            if nodes.is_empty() {
                return Ok(if args.get("task").is_some() {
                    "No task at that line.".into()
                } else {
                    "No task found waits for another or is waited for.".into()
                });
            }
            let name = |k: &str| {
                nodes
                    .iter()
                    .find(|n| n["key"] == k)
                    .map(|n| {
                        let line = n["line"].as_u64().unwrap_or(0) + 1;
                        let done = if n["status_type"] == "DONE" || n["status_type"] == "CANCELLED"
                        {
                            ", done"
                        } else {
                            ""
                        };
                        format!(
                            "{} ({}:{line}{done})",
                            n["description"].as_str().unwrap_or(""),
                            n["path"].as_str().unwrap_or("")
                        )
                    })
                    .unwrap_or_default()
            };
            let mut out = format!("{} tasks, {} dependencies", nodes.len(), edges.len());
            if r["hidden"].as_u64().unwrap_or(0) > 0 {
                let _ = write!(out, " ({} tasks found have none)", r["hidden"]);
            }
            out.push('\n');
            let mut problems = vec![];
            for n in &nodes {
                let k = n["key"].as_str().unwrap_or("");
                let _ = write!(out, "\n{}", task_line(n));
                if let Some(id) = n["id"].as_str() {
                    let _ = write!(out, " [id:: {id}]");
                }
                if n["critical"] == true && r["show_critical"] == true {
                    out.push_str(" (critical path)");
                }
                if n["outside"] == true {
                    out.push_str(" (outside the query)");
                }
                out.push('\n');
                let waits: Vec<String> = edges
                    .iter()
                    .filter(|e| e["to"] == k)
                    .map(|e| name(e["from"].as_str().unwrap_or("")))
                    .collect();
                let blocks: Vec<String> = edges
                    .iter()
                    .filter(|e| e["from"] == k)
                    .map(|e| name(e["to"].as_str().unwrap_or("")))
                    .collect();
                if !waits.is_empty() {
                    let _ = writeln!(out, "  waits for: {}", waits.join("; "));
                }
                if !blocks.is_empty() {
                    let _ = writeln!(out, "  blocks: {}", blocks.join("; "));
                }
                for p in n["problems"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    problems.push(format!(
                        "- {}:{}: {p}",
                        n["path"].as_str().unwrap_or(""),
                        n["line"].as_u64().unwrap_or(0) + 1
                    ));
                }
            }
            if !problems.is_empty() {
                let _ = write!(out, "\nProblems:\n{}\n", problems.join("\n"));
            }
            Ok(out)
        }
        "team_load" => {
            if let Some(person) = str_arg(args, "person").filter(|p| !p.trim().is_empty()) {
                let r = rpc::dispatch(v, "team.forecast", json!({ "person": person }))?;
                let mut out = format!(
                    "{}: {} hours a week. Open tasks in the order they would be worked:\n",
                    r["person"].as_str().unwrap_or(person),
                    hours_text(&r["week_hours"])
                );
                for f in r["tasks"].as_array().into_iter().flatten() {
                    let t = &f["task"];
                    let _ = writeln!(
                        out,
                        "- {} ({}h{}; due {}; done by {}){} [{}]",
                        t["description"].as_str().unwrap_or(""),
                        hours_text(&f["hours"]),
                        if f["estimated"] == true {
                            ""
                        } else {
                            ", not estimated"
                        },
                        t["due"].as_str().unwrap_or("none"),
                        f["finish"].as_str().unwrap_or("not in sight"),
                        if f["at_risk"] == true { " AT RISK" } else { "" },
                        f["key"].as_str().unwrap_or(""),
                    );
                }
                return Ok(out);
            }
            let weeks = args.get("weeks").and_then(Value::as_u64).unwrap_or(4);
            let r = rpc::dispatch(
                v,
                "team.load",
                json!({ "team": str_arg(args, "team").unwrap_or(""), "weeks": weeks }),
            )?;
            let cols: Vec<&str> = r["columns"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c["start"].as_str())
                .collect();
            let mut out = format!(
                "Planned hours / capacity, by the week starting:\n\n| Person | {} | No end |\n|{}",
                cols.join(" | "),
                "---|".repeat(cols.len() + 2)
            );
            out.push('\n');
            let rows = r["rows"].as_array().cloned().unwrap_or_default();
            for row in rows.iter().chain(std::iter::once(&r["unassigned"])) {
                let name = row["name"]
                    .as_str()
                    .filter(|n| !n.is_empty())
                    .unwrap_or("(nobody)");
                let cells: Vec<String> = row["cells"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| {
                        let unest = c["unestimated"].as_u64().unwrap_or(0);
                        let more = if unest > 0 {
                            format!(" ({unest} not estimated)")
                        } else {
                            String::new()
                        };
                        if name == "(nobody)" {
                            format!("{}h{more}", hours_text(&c["load"]))
                        } else {
                            format!(
                                "{}h / {}h{more}",
                                hours_text(&c["load"]),
                                hours_text(&c["capacity"])
                            )
                        }
                    })
                    .collect();
                let _ = writeln!(
                    out,
                    "| {name} | {} | {}h |",
                    cells.join(" | "),
                    hours_text(&row["backlog"])
                );
            }
            Ok(out)
        }
        "get_active_note" => {
            let include = args
                .get("include_content")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let r = v.ui_request(
                "editor.active",
                json!({ "include_content": include }),
                EDITOR_TIMEOUT,
            )?;
            let Some(path) = r.get("path").and_then(Value::as_str) else {
                return Ok("No note is open in Ox.".into());
            };
            let mut out = format!("Active note: {path}");
            if r["dirty"].as_bool() == Some(true) {
                out.push_str(" (has unsaved edits; the text below includes them)");
            }
            if let Some(l) = r["cursor"]["line"].as_u64() {
                let _ = write!(out, "\nCursor: line {}", l + 1);
            }
            if r["focused"].as_bool() == Some(false) {
                out.push_str(
                    "\nThe user is not in this note right now (it was the last note they were in).",
                );
            }
            if let Some(sel) = r["selection"]["text"].as_str().filter(|s| !s.is_empty()) {
                let _ = write!(
                    out,
                    "\nSelection: lines {}–{} ({} characters)",
                    r["selection"]["from_line"].as_u64().unwrap_or(0) + 1,
                    r["selection"]["to_line"].as_u64().unwrap_or(0) + 1,
                    sel.chars().count()
                );
            }
            let pinned: Vec<&str> = r["pinned"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !pinned.is_empty() {
                let _ = write!(out, "\nPinned: {}", pinned.join(", "));
            }
            let open: Vec<&str> = r["open"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|p| *p != path)
                .collect();
            if !open.is_empty() {
                let _ = write!(out, "\nAlso open: {}", open.join(", "));
            }
            if let Some(text) = r["content"].as_str() {
                let _ = write!(out, "\n\n{text}");
            }
            Ok(out)
        }
        "get_selection" => {
            let r = v.ui_request("editor.selection", json!({}), EDITOR_TIMEOUT)?;
            let Some(path) = r.get("path").and_then(Value::as_str) else {
                return Ok("No note is open in Ox.".into());
            };
            Ok(selection_text(path, &r))
        }
        "open_note" => {
            let path = resolve_note(v, req_str(args, "path")?)?;
            let line = uint_arg(args, "line").map(|l| l.saturating_sub(1));
            let new_tab = args
                .get("new_tab")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            v.ui_request(
                "editor.open",
                json!({ "path": path, "line": line, "new_tab": new_tab }),
                EDITOR_TIMEOUT,
            )?;
            Ok(format!("Opened {path} in Ox"))
        }
        "write_note" => {
            let path = req_str(args, "path")?
                .trim_start_matches("./")
                .trim_start_matches('/')
                .to_string();
            let content = args
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| ToolError("`content` is required".into()))?;
            if is_hidden(&path)
                || !matches!(
                    FileKind::from_path(&path),
                    FileKind::Markdown | FileKind::Html
                )
            {
                return Err(ToolError(format!(
                    "{path}: only Markdown (.md, .qmd…) and .html notes outside hidden folders can be written"
                )));
            }
            let mode = str_arg(args, "mode").unwrap_or("create");
            if mode != "append" {
                crate::logbook::agents::may_write(v, &path, content, agent).map_err(ToolError)?;
            }
            let exists = v.index().get(&path).is_some() || v.root().join(&path).exists();
            let w = match mode {
                "create" => {
                    if exists {
                        return Err(ToolError(format!(
                            "{path} already exists. Read it and use mode \"overwrite\" with its hash, or mode \"append\"."
                        )));
                    }
                    v.create(&path, content)?
                }
                "overwrite" => {
                    if !exists {
                        return Err(ToolError(format!(
                            "{path} does not exist; use mode \"create\""
                        )));
                    }
                    let base = str_arg(args, "base_hash").ok_or_else(|| ToolError("mode \"overwrite\" needs base_hash: read the note first and pass its hash".into()))?;
                    match v.write(&path, content, Some(base), false) {
                        Err(Error::Conflict { .. }) => {
                            return Err(ToolError(format!(
                                "{path} changed since you read it (the user may be editing it). Read it again and redo the change."
                            )));
                        }
                        r => r?,
                    }
                }
                "append" => {
                    if !exists {
                        v.create(&path, content)?
                    } else {
                        let r = v.read(&path)?;
                        let mut text = r.content.clone();
                        if !text.is_empty() && !text.ends_with('\n') {
                            text.push('\n');
                        }
                        text.push_str(content);
                        if !text.ends_with('\n') {
                            text.push('\n');
                        }
                        v.write(&path, &text, Some(&r.hash), false)?
                    }
                }
                other => {
                    return Err(ToolError(format!(
                        "unknown mode {other:?}: use create, overwrite or append"
                    )));
                }
            };
            crate::agent_changes::record(v, agent, &path);
            let mut out = format!(
                "{} {path} (hash {})",
                if w.created { "Created" } else { "Wrote" },
                w.hash
            );
            if let Ok(l) = v.lint(&path, None)
                && !l.diagnostics.is_empty()
            {
                let _ = write!(out, "\n\nProblems in the note:");
                for d in l.diagnostics.iter().take(20) {
                    let _ = write!(out, "\n  line {}: {}", d.line + 1, d.message);
                }
            }
            Ok(out)
        }
        "list_templates" => {
            let all = v.templates();
            if all.is_empty() {
                return Ok("No templates: the user keeps none in the templates folder (Settings → Templates) or .ox/templates.".into());
            }
            let mut out = format!("{} templates:", all.len());
            for t in &all {
                let jinja = v.read(t).is_ok_and(|r| crate::jinja::opts_in(&r.content));
                let _ = write!(out, "\n- {t}{}", if jinja { " (Jinja)" } else { "" });
            }
            Ok(out)
        }
        "new_note_from_template" => {
            let name = req_str(args, "template")?;
            let template = v.find_template(name).ok_or_else(|| {
                ToolError(format!(
                    "No template {name:?}: list_templates gives the user's templates"
                ))
            })?;
            let mut path = req_str(args, "path")?
                .trim()
                .trim_start_matches("./")
                .trim_start_matches('/')
                .to_string();
            if !path.rsplit('/').next().unwrap_or("").contains('.') {
                path.push_str(".md");
            }
            if is_hidden(&path) || FileKind::from_path(&path) != FileKind::Markdown {
                return Err(ToolError(format!(
                    "{path}: a note from a template is a Markdown note (.md, .qmd…) outside hidden folders"
                )));
            }
            if v.logbook_of(&path).is_some() {
                return Err(ToolError(format!(
                    "{path} is in a logbook, whose records an agent makes with the Logbook's tools (logbook_draft_entry), which record that an agent wrote them"
                )));
            }
            let answers: std::collections::HashMap<String, String> = args
                .get("answers")
                .and_then(Value::as_object)
                .map(|m| {
                    m.iter()
                        .map(|(k, v)| {
                            let a = v
                                .as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| v.to_string());
                            (k.clone(), a)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let defaults = args
                .get("defaults")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let title = str_arg(args, "title");
            let made = match v.new_from_template(&template, &path, title, answers, defaults) {
                Err(Error::Exists(p)) => {
                    return Err(ToolError(format!(
                        "{p} already exists: choose another path, or read it and change it with write_note"
                    )));
                }
                r => r?,
            };
            match made {
                crate::vault::FromTemplate::Questions(qs) => {
                    let mut out = format!(
                        "{template} asks {} question{} first; nothing was made. Call again with `answers` by key (or `defaults: true`):",
                        qs.len(),
                        if qs.len() == 1 { "" } else { "s" }
                    );
                    for q in &qs {
                        let what = match q.kind {
                            "clipboard" => {
                                "the clipboard's text (what the user copied)".to_string()
                            }
                            "choose" => format!(
                                "{} (one of: {})",
                                if q.question.is_empty() {
                                    "a choice"
                                } else {
                                    q.question.as_str()
                                },
                                q.options.join(", ")
                            ),
                            _ => q.question.clone(),
                        };
                        let _ = write!(out, "\n- key {:?}: {what}", q.key);
                        if !q.default.is_empty() {
                            let _ = write!(out, "; default {:?}", q.default);
                        }
                    }
                    Ok(out)
                }
                crate::vault::FromTemplate::Created(w) => {
                    crate::agent_changes::record(v, agent, &w.path);
                    Ok(format!(
                        "Created {} from {template} (hash {})",
                        w.path, w.hash
                    ))
                }
            }
        }
        "capture" => {
            let text = req_str(args, "text")?;
            let c = crate::inbox::capture(v, text, agent, None)?;
            crate::agent_changes::record(v, agent, &c.path);
            Ok(format!("Captured into {}", c.path))
        }
        "comments" => {
            let path = resolve_note(v, req_str(args, "path")?)?;
            if crate::comments::kind_for(&path).is_none() {
                return Err(ToolError(format!(
                    "{path}: comments are in Markdown and HTML notes and notebooks"
                )));
            }
            let threads = crate::comments::note_threads(v, &path)?;
            if threads.is_empty() {
                return Ok(format!("{path}: no comments"));
            }
            let mut out = format!("{path}: {} comment threads", threads.len());
            for t in &threads {
                let mut on = match (&t.anchor, t.line) {
                    (Some(a), Some(l)) => format!(" on \"{a}\", line {}", l + 1),
                    (None, Some(l)) => format!(" at line {}", l + 1),
                    (_, None) => " (its place in the note is gone)".to_string(),
                };
                if t.cell.is_some() {
                    on.push_str(", on code");
                }
                let who = |r: &crate::comments::Remark| {
                    if r.author.is_empty() {
                        "someone".to_string()
                    } else {
                        format!("{} ({})", r.author, r.time)
                    }
                };
                let _ = write!(
                    out,
                    "\n\n[{}]{on}\n  {}: {}",
                    t.id,
                    who(&t.comment),
                    t.comment.text
                );
                for r in &t.replies {
                    let _ = write!(out, "\n  reply, {}: {}", who(r), r.text);
                }
            }
            Ok(out)
        }
        "add_comment" => {
            let path = resolve_note(v, req_str(args, "path")?)?;
            // The passage exactly as given: not trimmed.
            let quote = args
                .get("quote")
                .and_then(Value::as_str)
                .filter(|q| !q.trim().is_empty())
                .ok_or_else(|| ToolError("`quote` is required".into()))?;
            let nth = uint_arg(args, "nth").unwrap_or(0) as usize;
            let text = req_str(args, "text")?;
            let id = crate::comments::add_quoted(v, &path, quote, nth, text, agent)?;
            crate::agent_changes::record(v, agent, &path);
            Ok(format!("Commented on {path}: {id}"))
        }
        "reply_comment" => {
            let path = resolve_note(v, req_str(args, "path")?)?;
            let id = req_str(args, "id")?.to_string();
            let text = req_str(args, "text")?.to_string();
            crate::comments::edit_any(
                v,
                &path,
                &crate::comments::Op::Reply {
                    id: id.clone(),
                    text,
                },
                agent,
            )?;
            crate::agent_changes::record(v, agent, &path);
            Ok(format!("Replied in {id} of {path}"))
        }
        "resolve_comment" => {
            let path = resolve_note(v, req_str(args, "path")?)?;
            let id = req_str(args, "id")?.to_string();
            if !crate::comments::agents_resolve(v) {
                return Err(ToolError(format!(
                    "Agents may not resolve comments here: tell the user that {id} in {path} can be resolved (the Comments plugin's setting lets agents resolve)."
                )));
            }
            crate::comments::edit_any(
                v,
                &path,
                &crate::comments::Op::Resolve { id: id.clone() },
                agent,
            )?;
            crate::agent_changes::record(v, agent, &path);
            Ok(format!("Resolved {id} in {path}"))
        }
        "send_to" => {
            let path = resolve_note(v, req_str(args, "path")?)?;
            let program = match str_arg(args, "program") {
                Some(p) => p.to_string(),
                None => {
                    // The programs the note names; those offered for every note are
                    // run only by name.
                    let l = crate::sendto::programs(v, &path)?;
                    let named: Vec<_> = l.programs.iter().filter(|e| e.from_note).collect();
                    match named.as_slice() {
                        [one] => one.program.clone(),
                        [] => {
                            return Err(ToolError(match l.refused.first() {
                                Some(r) => r.reason.clone(),
                                None => format!(
                                    "{path} has no options for a program in its frontmatter (such as `pandoc:` with its options)"
                                ),
                            }));
                        }
                        many => {
                            let names: Vec<&str> =
                                many.iter().map(|e| e.program.as_str()).collect();
                            return Err(ToolError(format!(
                                "{path} has options for {}: say which program",
                                names.join(", ")
                            )));
                        }
                    }
                }
            };
            let inv = crate::sendto::plan(v, &path, &program, &[])?;
            if !crate::sendto::is_approved(v, &inv) {
                let asked = v.ui_request(
                    "sendto.approve",
                    json!({ "path": path, "program": program, "line": inv.line, "cwd": inv.cwd, "agent": agent }),
                    APPROVE_TIMEOUT,
                );
                match asked {
                    Ok(r) if r["approved"].as_bool() == Some(true) => {
                        crate::sendto::approve(v, &inv)
                    }
                    Ok(_) => {
                        return Err(ToolError(format!(
                            "The user did not allow `{}` to run.",
                            inv.line
                        )));
                    }
                    Err(e) => {
                        return Err(ToolError(format!(
                            "`{}` has not been run from Ox on this device (or its options changed), so the user has to allow it, and could not be asked: {e} Ask the user to send {path} to {program} in Ox once.",
                            inv.line
                        )));
                    }
                }
            }
            let o = crate::sendto::run(&inv)?;
            let shown = |p: &str| {
                std::path::Path::new(p)
                    .strip_prefix(v.root())
                    .map(|r| r.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| p.to_string())
            };
            let mut s = format!(
                "Ran `{}` in the folder of {path}: {}.",
                o.line,
                match o.code {
                    Some(0) => "it succeeded".to_string(),
                    Some(c) => format!("it failed with status {c}"),
                    None => "it was stopped by a signal".to_string(),
                }
            );
            if let Some(out) = &o.output {
                if o.wrote {
                    let _ = write!(s, " It wrote {}.", shown(out));
                } else {
                    let _ = write!(s, " {} is not there.", shown(out));
                }
            }
            if !o.stdout.is_empty() {
                let _ = write!(s, "\n\nOutput:\n{}", o.stdout);
            }
            if !o.stderr.is_empty() {
                let _ = write!(s, "\n\nErrors and warnings:\n{}", o.stderr);
            }
            if o.ok { Ok(s) } else { Err(ToolError(s)) }
        }
        "flashcards_guide" => {
            if !cfg!(feature = "flashcards") || !crate::flashcards::enabled(&v.config()) {
                return Err(ToolError(
                    "Flashcards are off in this Ox: the Flashcards plugin is not on. Tell the user before you write any."
                        .into(),
                ));
            }
            let mut out = crate::flashcards::guide().to_string();
            let decks = crate::flashcards::decks(v);
            out.push_str("\n## The user's decks\n\n");
            if decks.is_empty() {
                out.push_str("None yet.\n");
            }
            for (d, n) in decks.iter().take(200) {
                let _ = writeln!(out, "- {d} ({n} card{})", if *n == 1 { "" } else { "s" });
            }
            if decks.len() > 200 {
                let _ = writeln!(out, "- … and {} more", decks.len() - 200);
            }
            Ok(out)
        }
        "validate" => {
            let fmt = |d: &crate::lint::Diagnostic| {
                format!(
                    "line {}: {} {}",
                    d.line + 1,
                    if d.severity == crate::lint::Severity::Error {
                        "error"
                    } else {
                        "warning"
                    },
                    d.message
                )
            };
            if let Some(p) = str_arg(args, "path") {
                let path = resolve_note(v, p)?;
                let r = v.lint(&path, None)?;
                let mut out = match &r.schema {
                    Some(s) => format!("{path}: checked against schema {} ({})", s.id, s.reason),
                    None => format!("{path}: no schema; base checks only"),
                };
                if r.diagnostics.is_empty() {
                    out.push_str("\nNo problems.");
                }
                for d in &r.diagnostics {
                    let _ = write!(out, "\n  {}", fmt(d));
                }
                return Ok(out);
            }
            let all = v.lint_all();
            let count: usize = all.iter().map(|(_, d)| d.len()).sum();
            let mut out = format!("{count} problems in {} notes", all.len());
            for (p, ds) in all.iter().take(200) {
                let _ = write!(out, "\n\n{p}");
                for d in ds.iter().take(10) {
                    let _ = write!(out, "\n  {}", fmt(d));
                }
                if ds.len() > 10 {
                    let _ = write!(out, "\n  … {} more", ds.len() - 10);
                }
            }
            if all.len() > 200 {
                let _ = write!(out, "\n\n… and {} more notes", all.len() - 200);
            }
            Ok(out)
        }
        other => Err(ToolError(format!("unknown tool {other}"))),
    }
}

// ---------------------------------------------------------------------------------------------
// Notes-only conversations (P21)

/// What a notes-only agent conversation may reach: its notes, by vault path. Every call is
/// checked against it, and a note outside it is answered as if it did not exist, so the agent
/// cannot tell whether a note of that name is in the vault.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scope {
    /// The conversation, whose list a note the agent creates joins.
    pub session: String,
    pub notes: Vec<String>,
}

impl Scope {
    /// The listed note that `input` names: its path, or its name as a wikilink would (case
    /// ignored, with or without the extension or folder).
    pub fn find(&self, input: &str) -> Option<String> {
        let p = input
            .trim()
            .trim_start_matches("./")
            .trim_start_matches('/');
        let p = p.trim_start_matches("[[").trim_end_matches("]]");
        let p = p.split(['#', '|']).next().unwrap_or(p).trim();
        if p.is_empty() {
            return None;
        }
        if let Some(n) = self.notes.iter().find(|n| *n == p) {
            return Some(n.clone());
        }
        let want = p.to_lowercase();
        self.notes
            .iter()
            .find(|n| {
                let path = Path::new(n.as_str());
                let lower = n.to_lowercase();
                let no_ext = path.with_extension("").to_string_lossy().to_lowercase();
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                let file = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                want == lower || want == no_ext || want == stem || want == file
            })
            .cloned()
    }

    pub fn has(&self, path: &str) -> bool {
        self.notes.iter().any(|n| n == path)
    }
}

/// One thing on a day of the calendar: its text as Markdown, where it is, and what else there
/// is to say of it.
struct DayLine {
    text: String,
    at: String,
    more: String,
}

/// A `calendar.query` answer, by day; days with nothing are left out.
fn calendar_days(
    r: &Value,
    from: chrono::NaiveDate,
    to: chrono::NaiveDate,
) -> Vec<(chrono::NaiveDate, Vec<DayLine>)> {
    let at = |x: &Value| {
        // An event of a calendar elsewhere is in no note.
        if let Some(name) = x["calendar"]["name"].as_str() {
            return format!("from the calendar {name}, read-only");
        }
        format!(
            "{}:{}",
            x["path"].as_str().unwrap_or(""),
            x["line"].as_u64().unwrap_or(0) + 1
        )
    };
    let time = |a: &Value, b: &Value| match (a.as_str(), b.as_str()) {
        (Some(a), Some(b)) => format!("{a}–{b}"),
        (Some(a), None) => a.to_string(),
        _ => "all day".into(),
    };
    let mut out = vec![];
    for day in from.iter_days().take_while(|d| *d <= to) {
        let iso = day.to_string();
        let on = |x: &Value| x.as_str() == Some(iso.as_str());
        // By their start; what has none first.
        let mut lines: Vec<(String, DayLine)> = vec![];
        for e in r["events"].as_array().into_iter().flatten() {
            if e["date"].as_str() > Some(&iso) || e["end_date"].as_str() < Some(&iso) {
                continue;
            }
            let (when, key) = if on(&e["date"]) {
                (
                    time(&e["start"], &e["end"]),
                    e["start"].as_str().unwrap_or(""),
                )
            } else {
                (format!("(from {})", e["date"].as_str().unwrap_or("")), "")
            };
            let mut more = String::new();
            if let Some(rule) = e["repeat"].as_str() {
                let _ = write!(more, " repeats {rule}");
            }
            if !e["task"].is_null() {
                more.push_str(" [time for a task]");
            }
            if e["notes"]["written"] == true && e["kind"] != "note" {
                let _ = write!(more, " notes at {}", at(&e["notes"]));
            }
            lines.push((
                key.to_string(),
                DayLine {
                    text: format!("{when} {}", e["title"].as_str().unwrap_or("")),
                    at: at(e),
                    more,
                },
            ));
        }
        for lane in r["lanes"].as_array().into_iter().flatten() {
            for t in lane["rows"].as_array().into_iter().flatten() {
                let desc = t["description"].as_str().unwrap_or("");
                let mut add = |key: &str, text: String| {
                    let l = DayLine {
                        text,
                        at: at(t),
                        more: String::new(),
                    };
                    lines.push((key.to_string(), l));
                };
                if on(&t["time"]["date"]) {
                    let title = t["time"]["title"].as_str().unwrap_or(desc);
                    let when = time(&t["time"]["start"], &t["time"]["end"]);
                    add(
                        t["time"]["start"].as_str().unwrap_or(""),
                        format!("{when} [ ] {title}"),
                    );
                } else if on(&t["scheduled"]) && !on(&t["due"]) {
                    add("", format!("[ ] {desc} (scheduled)"));
                }
                if on(&t["due"]) {
                    add("", format!("[ ] {desc} (due)"));
                }
            }
        }
        lines.sort_by(|a, b| (&a.0, &a.1.text, &a.1.at).cmp(&(&b.0, &b.1.text, &b.1.at)));
        // A task in two groups is listed once.
        lines.dedup_by(|a, b| a.1.text == b.1.text && a.1.at == b.1.at);
        if !lines.is_empty() {
            out.push((day, lines.into_iter().map(|(_, l)| l).collect()));
        }
    }
    out
}

fn calendar_text(r: &Value, from: chrono::NaiveDate, to: chrono::NaiveDate) -> String {
    let days = calendar_days(r, from, to);
    if days.is_empty() {
        return format!("Nothing from {from} to {to}");
    }
    let mut out = format!("{from} to {to}\n");
    for (day, lines) in days {
        let _ = writeln!(out, "\n{}", day.format("%A %Y-%m-%d"));
        for l in lines {
            let _ = writeln!(out, "  {} ({}){}", l.text, l.at, l.more);
        }
    }
    out
}

/// A `timeline` block with `layout calendar`, for an export: its days as lists. `None` for a
/// block with another layout.
pub(crate) fn calendar_block(v: &Vault, source: &str, path: &str) -> Option<String> {
    use chrono::{Datelike, Duration};
    let cfg = v.config();
    let mut o =
        crate::timeline::Options::from_settings(&crate::timeline::Settings::from_config(&cfg).0);
    crate::timeline::parse_options(source, &mut o);
    if o.layout != "calendar" {
        return None;
    }
    let day = v.note_date(path).unwrap_or_else(Vault::today);
    let monday = day - Duration::days(day.weekday().num_days_from_monday() as i64);
    let (from, to) = match o.span.as_str() {
        "3" => (day, day + Duration::days(2)),
        "5" => (monday, monday + Duration::days(4)),
        "week" => (monday, monday + Duration::days(6)),
        "month" => {
            let first = day.with_day(1)?;
            (first, first + chrono::Months::new(1) - Duration::days(1))
        }
        "list" => (day, day + Duration::days(6)),
        _ => (day, day),
    };
    let r = rpc::dispatch(
        v,
        "calendar.query",
        json!({ "source": source, "path": path, "from": from, "to": to }),
    )
    .ok()?;
    if let Some(e) = r["errors"].as_array().filter(|e| !e.is_empty()) {
        return Some(format!("> {}", e[0].as_str().unwrap_or("")));
    }
    let days: Vec<String> = calendar_days(&r, from, to)
        .into_iter()
        .map(|(d, lines)| {
            let items: Vec<String> = lines.iter().map(|l| format!("- {}", l.text)).collect();
            format!("**{}**\n\n{}", d.format("%A, %-d %B %Y"), items.join("\n"))
        })
        .collect();
    Some(if days.is_empty() {
        "*Nothing planned*".into()
    } else {
        days.join("\n\n")
    })
}

/// The tools a notes-only conversation is offered: those on one of its notes. Left out are the
/// ones that read across the vault (backlinks, queries, tasks, the team, templates, references)
/// or write outside the list (the inbox, Send to), and the Logbook's.
pub const SCOPED_TOOLS: [&str; 14] = [
    "flashcards_guide",
    "read_note",
    "outline",
    "list_notes",
    "search",
    "comments",
    "validate",
    "get_active_note",
    "get_selection",
    "open_note",
    "write_note",
    "add_comment",
    "reply_comment",
    "resolve_comment",
];

pub const SCOPED_INSTRUCTIONS: &str = "Ox is the user's Markdown and HTML notes editor. In this conversation \
the user has given you some of their notes, and only those: the rest of their notes are not available to you, \
and asking for one gets the answer that it is not one of this conversation's notes. These tools read and change \
the notes you were given. list_notes lists them. Paths are relative to the vault root, e.g. `Projects/Alpha.md`; \
a note's name works too (`Alpha`). To change a note, read it first and pass its hash to write_note as base_hash, \
or use mode \"append\". A note you create with write_note joins this conversation's notes. \
Before you write or change flashcards, call flashcards_guide: Ox has a syntax of its own for them.";

/// The tools of `SCOPED_TOOLS`, described as they work within a scope.
pub fn scoped_tools() -> Vec<Value> {
    tools()
        .into_iter()
        .filter(|t| SCOPED_TOOLS.contains(&t["name"].as_str().unwrap_or("")))
        .map(|mut t| {
            let about = match t["name"].as_str().unwrap_or("") {
                "search" => Some("Search the notes in this conversation (only those). Every word must occur in a note, anywhere in words, case ignored; quote a phrase for an exact match. Lists the matching lines."),
                "list_notes" => Some("The notes in this conversation: the only notes you can read or change."),
                "validate" => Some("Problems in a note's frontmatter (YAML, dates, tags, schema); without a path, in each of this conversation's notes."),
                "get_active_note" => Some("The note the user has open in Ox, with its current text including unsaved edits, and the cursor line, when it is one of this conversation's notes."),
                "get_selection" => Some("The text the user has selected in the note open in Ox, when that note is one of this conversation's notes."),
                "write_note" => Some("Change one of this conversation's notes (mode overwrite, which needs base_hash from read_note, or mode append), or create a note (mode create, the default), which then joins this conversation's notes. Only Markdown notes (.md, .qmd and the like) and .html notes. Returns the new hash and any problems found in the note."),
                _ => None,
            };
            if let Some(d) = about {
                t["description"] = json!(d);
            }
            if t["name"] == "list_notes" {
                t["inputSchema"] = json!({ "type": "object", "properties": {} });
            }
            t
        })
        .collect()
}

const NOT_OPEN_HERE: &str = "The note open in Ox is not one of the notes in this conversation.";

/// What `editor.selection` answered, as text.
fn selection_text(path: &str, r: &Value) -> String {
    match r["text"].as_str().filter(|s| !s.is_empty()) {
        Some(text) => format!(
            "Selection in {path}, lines {}–{}:\n\n{text}",
            r["from_line"].as_u64().unwrap_or(0) + 1,
            r["to_line"].as_u64().unwrap_or(0) + 1
        ),
        None => format!(
            "Nothing is selected in {path} (cursor on line {}).",
            r["from_line"].as_u64().unwrap_or(0) + 1
        ),
    }
}

fn not_listed(input: &str) -> ToolError {
    ToolError(format!(
        "`{input}` is not one of the notes in this conversation. list_notes lists them."
    ))
}

/// A vault path as an agent wrote it, or none if it climbs out (`..`).
fn clean_path(input: &str) -> Option<String> {
    let p = input
        .trim()
        .trim_start_matches("./")
        .trim_start_matches('/');
    (!p.is_empty() && !p.split('/').any(|s| s == ".." || s == "." || s.is_empty()))
        .then(|| p.to_string())
}

/// The words and quoted phrases of a search, lower-cased.
fn search_terms(q: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = q;
    while let Some(i) = rest.find('"') {
        out.extend(rest[..i].split_whitespace().map(str::to_lowercase));
        let after = &rest[i + 1..];
        match after.find('"') {
            Some(j) => {
                let phrase = after[..j].trim().to_lowercase();
                if !phrase.is_empty() {
                    out.push(phrase);
                }
                rest = &after[j + 1..];
            }
            None => {
                rest = after;
            }
        }
    }
    out.extend(rest.split_whitespace().map(str::to_lowercase));
    out
}

fn scoped_search(v: &Vault, scope: &Scope, q: &str, limit: usize) -> ToolResult {
    let terms = search_terms(q);
    if terms.is_empty() {
        return Err(ToolError("`query` is required".into()));
    }
    let mut hits = vec![];
    for path in &scope.notes {
        let Ok(r) = v.read(path) else { continue };
        let lower = r.content.to_lowercase();
        if !terms.iter().all(|t| lower.contains(t.as_str())) {
            continue;
        }
        let lines: Vec<(usize, &str)> = r
            .content
            .lines()
            .enumerate()
            .filter(|(_, l)| {
                let l = l.to_lowercase();
                terms.iter().any(|t| l.contains(t.as_str()))
            })
            .collect();
        hits.push((
            path.clone(),
            lines
                .iter()
                .map(|(n, l)| (*n, l.trim().to_string()))
                .collect::<Vec<_>>(),
        ));
    }
    let total = hits.len();
    let mut out = format!(
        "{total} matching notes (of this conversation's {})\n",
        scope.notes.len()
    );
    for (path, lines) in hits.into_iter().take(limit) {
        let _ = writeln!(out, "\n{path}");
        for (n, l) in lines.iter().take(5) {
            let _ = writeln!(out, "  {}: {l}", n + 1);
        }
        if lines.len() > 5 {
            let _ = writeln!(out, "  … {} more", lines.len() - 5);
        }
    }
    Ok(out)
}

/// A tool call in a notes-only conversation: only `SCOPED_TOOLS`, only on its notes.
fn call_scoped(v: &Vault, name: &str, args: &Value, agent: &str, scope: &Scope) -> ToolResult {
    if !SCOPED_TOOLS.contains(&name) {
        return Err(ToolError(format!(
            "{name} is not available in this conversation: it has only the notes the user gave it."
        )));
    }
    let on_listed = |key: &str| -> Result<Value, ToolError> {
        let input = req_str(args, key)?;
        let path = scope.find(input).ok_or_else(|| not_listed(input))?;
        let mut a = args.clone();
        a[key] = json!(path);
        Ok(a)
    };
    match name {
        "list_notes" => {
            if scope.notes.is_empty() {
                return Ok("This conversation has no notes yet.".into());
            }
            let mut out = format!("{} notes in this conversation\n", scope.notes.len());
            for n in &scope.notes {
                let _ = write!(out, "\n{n}");
            }
            Ok(out)
        }
        "search" => {
            let limit = uint_arg(args, "limit").unwrap_or(30).clamp(1, 200) as usize;
            scoped_search(v, scope, req_str(args, "query")?, limit)
        }
        // Without the decks, which name notes outside the conversation.
        "flashcards_guide" => {
            let all = call_tool(v, name, args, agent)?;
            Ok(all
                .split("\n## The user's decks")
                .next()
                .unwrap_or("")
                .to_string())
        }
        "validate" => match str_arg(args, "path") {
            Some(_) => call_tool(v, name, &on_listed("path")?, agent),
            None => {
                let mut out = vec![];
                for n in &scope.notes {
                    match call_tool(v, name, &json!({ "path": n }), agent) {
                        Ok(t) | Err(ToolError(t)) => out.push(t),
                    }
                }
                Ok(if out.is_empty() {
                    "This conversation has no notes yet.".into()
                } else {
                    out.join("\n\n")
                })
            }
        },
        "get_selection" => {
            let r = v.ui_request("editor.selection", json!({}), EDITOR_TIMEOUT)?;
            let Some(path) = r.get("path").and_then(Value::as_str) else {
                return Ok("No note is open in Ox.".into());
            };
            if !scope.has(path) {
                return Ok(NOT_OPEN_HERE.into());
            }
            Ok(selection_text(path, &r))
        }
        "get_active_note" => {
            let include = args
                .get("include_content")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let r = v.ui_request(
                "editor.active",
                json!({ "include_content": include }),
                EDITOR_TIMEOUT,
            )?;
            let Some(path) = r.get("path").and_then(Value::as_str) else {
                return Ok("No note is open in Ox.".into());
            };
            if !scope.has(path) {
                return Ok(NOT_OPEN_HERE.into());
            }
            // Not the other open or pinned notes: their names are not this conversation's.
            let mut out = format!("Active note: {path}");
            if r["dirty"].as_bool() == Some(true) {
                out.push_str(" (has unsaved edits; the text below includes them)");
            }
            if let Some(l) = r["cursor"]["line"].as_u64() {
                let _ = write!(out, "\nCursor: line {}", l + 1);
            }
            if let Some(text) = r["content"].as_str() {
                let _ = write!(out, "\n\n{text}");
            }
            Ok(out)
        }
        "write_note" => {
            let input = req_str(args, "path")?;
            if let Some(path) = scope.find(input) {
                let mut a = args.clone();
                a["path"] = json!(path);
                return call_tool(v, name, &a, agent);
            }
            let path = clean_path(input)
                .ok_or_else(|| ToolError(format!("{input}: not a path in the vault")))?;
            if v.index().get(&path).is_some() || v.root().join(&path).exists() {
                return Err(ToolError(format!(
                    "{path} is taken, and it is not one of the notes in this conversation. Choose another path for a new note."
                )));
            }
            let mode = str_arg(args, "mode").unwrap_or("create");
            if mode == "overwrite" {
                return Err(not_listed(input));
            }
            let mut a = args.clone();
            a["path"] = json!(path);
            let out = call_tool(v, name, &a, agent)?;
            crate::agent::note_joined(v, &scope.session, &path);
            Ok(format!(
                "{out}\n\n{path} is now one of this conversation's notes."
            ))
        }
        _ => call_tool(v, name, &on_listed("path")?, agent),
    }
}

// ---------------------------------------------------------------------------------------------
// Protocol

fn response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message.into() } })
}

/// Handle one JSON-RPC message (or a batch). Returns the response, or `None` for notifications
/// and responses.
pub fn handle(v: &Vault, msg: &Value) -> Option<Value> {
    handle_as(v, msg, None)
}

/// Handle a message from `agent` (as it named itself in `initialize`; None: unknown), whose
/// changes to notes are recorded under that name.
pub fn handle_as(v: &Vault, msg: &Value, agent: Option<&str>) -> Option<Value> {
    handle_scoped(v, msg, agent, None)
}

/// The same, for a notes-only conversation when `scope` is given: its tools only, on its notes.
pub fn handle_scoped(
    v: &Vault,
    msg: &Value,
    agent: Option<&str>,
    scope: Option<&Scope>,
) -> Option<Value> {
    if let Value::Array(items) = msg {
        let out: Vec<Value> = items
            .iter()
            .filter_map(|m| handle_scoped(v, m, agent, scope))
            .collect();
        return (!out.is_empty()).then_some(Value::Array(out));
    }
    let method = msg.get("method").and_then(Value::as_str)?;
    let id = msg.get("id").cloned()?;
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => {
            let asked = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("");
            let version = PROTOCOL_VERSIONS
                .iter()
                .find(|p| **p == asked)
                .copied()
                .unwrap_or(PROTOCOL_VERSIONS[0]);
            // A notes-only conversation is not told the vault's name.
            let title = match scope {
                Some(_) => "Ox".to_string(),
                None => format!("Ox ({})", v.name()),
            };
            response(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "ox", "title": title, "version": env!("CARGO_PKG_VERSION") },
                    "instructions": if scope.is_some() { SCOPED_INSTRUCTIONS } else { INSTRUCTIONS },
                }),
            )
        }
        "ping" => response(id, json!({})),
        "tools/list" => response(
            id,
            json!({ "tools": if scope.is_some() { scoped_tools() } else { tools_for(v) } }),
        ),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(error(id, -32602, "tools/call needs a tool name"));
            };
            let known = match scope {
                Some(_) => SCOPED_TOOLS.contains(&name),
                None => tools_for(v).iter().any(|t| t["name"] == name),
            };
            if !known {
                return Some(error(id, -32602, format!("unknown tool {name}")));
            }
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let agent = agent.unwrap_or("agent");
            let r = match scope {
                Some(s) => call_scoped(v, name, &args, agent, s),
                None => call_tool(v, name, &args, agent),
            };
            let (text, is_error) = match r {
                Ok(t) => (t, false),
                Err(ToolError(e)) => (e, true),
            };
            response(
                id,
                json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }),
            )
        }
        // Not MCP: how `ox logbook` reaches this Ox, so its writes go through the open
        // editor's save path. Only the `logbook.*` methods, which check every write.
        "ox/logbook" if scope.is_some() => error(id, -32601, "method not found: ox/logbook"),
        "ox/logbook" => {
            let m = params.get("method").and_then(Value::as_str).unwrap_or("");
            if !m.starts_with("logbook.") {
                return Some(error(id, -32601, format!("method not found: {m}")));
            }
            let p = params.get("params").cloned().unwrap_or(Value::Null);
            // An agent records as itself, through the Logbook's tools; this way would record
            // in the user's name.
            if let Some(a) = agent
                && !crate::logbook::ops::is_read(m)
            {
                return Some(error(
                    id,
                    -32601,
                    format!(
                        "{a} is an agent: draft entries with the logbook_draft_entry tool, which records them as yours"
                    ),
                ));
            }
            match crate::rpc::dispatch(v, m, p) {
                Ok(r) => response(id, r),
                Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": {
                    "code": -32000, "message": e.message,
                    "data": { "code": e.code, "data": e.data },
                } }),
            }
        }
        _ => error(id, -32601, format!("method not found: {method}")),
    })
}

// ---------------------------------------------------------------------------------------------
// HTTP transport (in the running Ox)

const MAX_BODY: usize = 32 << 20;

fn write_http(
    stream: &mut TcpStream,
    status: &str,
    ctype: Option<&str>,
    body: &[u8],
    extra: &str,
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}",
        body.len()
    );
    if let Some(c) = ctype {
        let _ = write!(head, "Content-Type: {c}\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn origin_ok(origin: Option<&str>) -> bool {
    let Some(o) = origin else { return true };
    let host = o
        .strip_prefix("http://")
        .or_else(|| o.strip_prefix("https://"))
        .unwrap_or("");
    let host = host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host);
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

fn serve_conn(stream: TcpStream, v: &Vault, token: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(300)));
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let mut parts = line.split_whitespace();
        let (method, target) = (
            parts.next().unwrap_or("").to_string(),
            parts.next().unwrap_or("").to_string(),
        );
        let mut headers: Vec<(String, String)> = Vec::new();
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h).unwrap_or(0) == 0 {
                return;
            }
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            if let Some((k, val)) = h.split_once(':') {
                headers.push((k.trim().to_ascii_lowercase(), val.trim().to_string()));
            }
            if headers.len() > 100 {
                return;
            }
        }
        let header = |k: &str| {
            headers
                .iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.as_str())
        };
        let len: usize = header("content-length")
            .and_then(|l| l.parse().ok())
            .unwrap_or(0);
        if len > MAX_BODY {
            let _ = write_http(
                &mut writer,
                "413 Payload Too Large",
                None,
                b"",
                "Connection: close\r\n",
            );
            return;
        }
        let mut body = vec![0u8; len];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        let close = header("connection").is_some_and(|c| c.eq_ignore_ascii_case("close"));
        let path = target.split('?').next().unwrap_or("");
        // The vault's token, or a notes-only conversation's own (P21), whose notes are looked up
        // at each request so that a note added in the panel can be read at once.
        let bearer = header("authorization").and_then(|a| a.strip_prefix("Bearer "));
        let scope = match bearer {
            Some(t) if t == token => None,
            Some(t) => crate::agent::scope_for_token(v, t)
                .map(Some)
                .unwrap_or(None),
            None => None,
        };
        let allowed = bearer == Some(token) || scope.is_some();
        let res = if path != "/mcp" {
            write_http(&mut writer, "404 Not Found", None, b"", "")
        } else if !allowed {
            write_http(
                &mut writer,
                "401 Unauthorized",
                Some("text/plain"),
                b"bad or missing token",
                "WWW-Authenticate: Bearer\r\n",
            )
        } else if !origin_ok(header("origin")) {
            write_http(
                &mut writer,
                "403 Forbidden",
                Some("text/plain"),
                b"cross-origin requests are refused",
                "",
            )
        } else if method != "POST" {
            write_http(
                &mut writer,
                "405 Method Not Allowed",
                None,
                b"",
                "Allow: POST\r\n",
            )
        } else {
            match serde_json::from_slice::<Value>(&body) {
                Err(e) => write_http(
                    &mut writer,
                    "400 Bad Request",
                    Some("application/json"),
                    error(Value::Null, -32700, e.to_string())
                        .to_string()
                        .as_bytes(),
                    "",
                ),
                Ok(msg) => {
                    // Who is asking: the bridge (`ox mcp`) says; a client of its own has the
                    // session its `initialize` began.
                    let agent = header("x-ox-agent")
                        .map(crate::agent_changes::clean_name)
                        .or_else(|| header("mcp-session-id").and_then(session_agent));
                    let extra = match client_name(&msg) {
                        Some(name) => format!("Mcp-Session-Id: {}\r\n", new_session(&name)),
                        None => String::new(),
                    };
                    match handle_scoped(v, &msg, agent.as_deref(), scope.as_ref()) {
                        Some(r) => write_http(
                            &mut writer,
                            "200 OK",
                            Some("application/json"),
                            r.to_string().as_bytes(),
                            &extra,
                        ),
                        None => write_http(&mut writer, "202 Accepted", None, b"", &extra),
                    }
                }
            }
        };
        if res.is_err() || close {
            return;
        }
    }
}

/// Serve MCP over HTTP on 127.0.0.1 (a free port). Returns the address.
pub fn serve_http(vault: Arc<Vault>, token: String) -> std::io::Result<SocketAddr> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let addr = listener.local_addr()?;
    let token = Arc::new(token);
    std::thread::Builder::new()
        .name("ox-mcp-http".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let v = vault.clone();
                let t = token.clone();
                let _ = std::thread::Builder::new()
                    .name("ox-mcp-conn".into())
                    .spawn(move || serve_conn(stream, &v, &t));
            }
        })?;
    Ok(addr)
}

/// Start the HTTP server and publish it for `ox mcp`. Keep the returned registration alive
/// while the vault is open.
pub fn start(vault: Arc<Vault>) -> std::io::Result<(String, crate::instance::Registration)> {
    let token = random_token();
    let addr = serve_http(vault.clone(), token.clone())?;
    let url = format!("http://{addr}/mcp");
    let reg = crate::instance::register(vault.root(), &url, &token)?;
    Ok((url, reg))
}

pub fn random_token() -> String {
    let mut b = [0u8; 24];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut b);
    } else {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
            ^ (std::process::id() as u128) << 64;
        b[..16].copy_from_slice(&seed.to_le_bytes());
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// POST one message to a running Ox. `Ok(None)` for an accepted notification.
pub fn post(url: &str, token: &str, body: &str) -> Result<Option<String>, String> {
    post_as(url, token, body, None)
}

/// POST for the agent `agent` (sent as `X-Ox-Agent`).
pub fn post_as(
    url: &str,
    token: &str,
    body: &str,
    agent: Option<&str>,
) -> Result<Option<String>, String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or("only http:// endpoints")?;
    let (host, path) = rest
        .split_once('/')
        .map(|(h, p)| (h, format!("/{p}")))
        .unwrap_or((rest, "/".into()));
    let mut s = TcpStream::connect(host).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(600))).ok();
    let who = agent
        .map(|a| format!("X-Ox-Agent: {}\r\n", crate::agent_changes::clean_name(a)))
        .unwrap_or_default();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\n{who}Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&resp);
    let (head, body) = text.split_once("\r\n\r\n").ok_or("bad HTTP response")?;
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    match status {
        200 => Ok(Some(body.to_string())),
        202 => Ok(None),
        s => Err(format!("HTTP {s}: {}", body.trim())),
    }
}

// ---------------------------------------------------------------------------------------------
// stdio transport (`ox mcp`)

/// Where a notes-only conversation's `ox mcp` sends every message (P21): the running Ox's
/// address and the conversation's own token, in its environment.
pub const SCOPE_URL_ENV: &str = "OX_MCP_URL";
pub const SCOPE_TOKEN_ENV: &str = "OX_MCP_TOKEN";

/// Serve MCP on stdin/stdout for the vault at `root`, forwarding to a running Ox when there is
/// one. Returns when stdin closes. With `SCOPE_URL_ENV` and `SCOPE_TOKEN_ENV` set, it only
/// forwards there (`run_forward`).
pub fn run_stdio(root: &Path) -> std::io::Result<()> {
    let env = |k: &str| std::env::var(k).ok().filter(|s| !s.is_empty());
    if let (Some(url), Some(token)) = (env(SCOPE_URL_ENV), env(SCOPE_TOKEN_ENV)) {
        return run_forward(&url, &token);
    }
    let root = std::fs::canonicalize(root)?;
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    let mut local: Option<Arc<Vault>> = None;
    let mut watcher = None;
    // The agent at the other end, as it named itself in `initialize`.
    let mut agent: Option<String> = None;
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(m) => m,
            Err(e) => {
                writeln!(
                    stdout,
                    "{}",
                    error(Value::Null, -32700, format!("parse error: {e}"))
                )?;
                stdout.flush()?;
                continue;
            }
        };
        if let Some(name) = client_name(&msg) {
            agent = Some(name);
        }
        let mut reply: Option<Option<String>> = None;
        if let Some(inst) = crate::instance::find(&root) {
            match post_as(&inst.url, &inst.token, &line, agent.as_deref()) {
                Ok(r) => reply = Some(r),
                Err(e) => eprintln!(
                    "ox mcp: the running Ox did not answer ({e}); answering from the vault directly"
                ),
            }
        }
        let reply = match reply {
            Some(r) => r,
            None => {
                if local.is_none() {
                    let v = Vault::open(&root).map_err(|e| std::io::Error::other(e.to_string()))?;
                    watcher = crate::watch::watch(v.clone()).ok();
                    v.start_background();
                    local = Some(v);
                }
                handle_as(local.as_ref().unwrap(), &msg, agent.as_deref()).map(|r| r.to_string())
            }
        };
        if let Some(r) = reply {
            writeln!(stdout, "{}", r.trim())?;
            stdout.flush()?;
        }
    }
    drop(watcher);
    Ok(())
}

/// `ox mcp` for one Ox at `url` with `token`, and nothing else: when that Ox does not answer,
/// the agent gets an error. It never opens a vault itself, so a notes-only conversation's
/// tools cannot reach more than its notes.
fn run_forward(url: &str, token: &str) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    let mut agent: Option<String> = None;
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(m) => m,
            Err(e) => {
                writeln!(
                    stdout,
                    "{}",
                    error(Value::Null, -32700, format!("parse error: {e}"))
                )?;
                stdout.flush()?;
                continue;
            }
        };
        if let Some(name) = client_name(&msg) {
            agent = Some(name);
        }
        let reply = match post_as(url, token, &line, agent.as_deref()) {
            Ok(r) => r,
            Err(e) => msg.get("id").filter(|i| !i.is_null()).map(|id| {
                error(
                    id.clone(),
                    -32603,
                    format!("Ox did not answer ({e}). Is it still open?"),
                )
                .to_string()
            }),
        };
        if let Some(r) = reply {
            writeln!(stdout, "{}", r.trim())?;
            stdout.flush()?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Claude Code registration

/// Where the `claude` command is: on PATH, or where its installer puts it.
pub fn find_claude() -> Option<PathBuf> {
    crate::agent::presets::find_program("claude")
}

/// The `claude mcp add` arguments that register `exe mcp --vault root`.
pub fn install_args(exe: &Path, root: &Path, scope: &str, name: &str) -> Vec<String> {
    vec![
        "mcp".into(),
        "add".into(),
        "--scope".into(),
        scope.into(),
        name.into(),
        "--".into(),
        exe.to_string_lossy().into_owned(),
        "mcp".into(),
        "--vault".into(),
        root.to_string_lossy().into_owned(),
    ]
}

pub fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-:=@+,".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// Register this Ox with Claude Code. `local` scope applies when Claude Code runs in the vault
/// folder; `user` everywhere. Returns what was run and its output.
pub fn install(root: &Path, scope: &str, name: &str) -> Result<String, String> {
    if !matches!(scope, "local" | "user" | "project") {
        return Err(format!("unknown scope {scope}: use local, user or project"));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let claude = find_claude().ok_or("Claude Code (`claude`) was not found on PATH")?;
    let args = install_args(&exe, root, scope, name);
    let out = std::process::Command::new(&claude)
        .args(&args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("could not run claude: {e}"))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .trim()
    .to_string();
    if out.status.success() {
        Ok(text)
    } else {
        Err(if text.is_empty() {
            format!("claude exited with {}", out.status)
        } else {
            text
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault() -> (tempfile::TempDir, Arc<Vault>) {
        let dir = tempfile::tempdir().unwrap();
        let w = |p: &str, t: &str| {
            let full = dir.path().join(p);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, t).unwrap();
        };
        w(
            "Projects/Alpha.md",
            "---\ntags: [project]\nstatus: active\n---\n# Alpha\n\nLinks to [[Beta]].\n\n## Plans\nplan\n- [ ] ship it  [due:: 2026-12-01]\n",
        );
        w(
            "Projects/Beta.md",
            "# Beta\nBack to [[Alpha]]. Mentions Alpha too.\n",
        );
        w(
            "Daily/2026-11-27.md",
            "---\ndate: 2026-13-01\n---\n# Today\n",
        );
        let v = Vault::open(dir.path()).unwrap();
        (dir, v)
    }

    fn call(v: &Vault, name: &str, args: Value) -> (String, bool) {
        let r = handle(v, &json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": name, "arguments": args } })).unwrap();
        assert_eq!(r["id"], 7);
        (
            r["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .to_string(),
            r["result"]["isError"].as_bool().unwrap(),
        )
    }

    #[test]
    fn agents_are_told_how_to_write_flashcards() {
        let (_d, v) = vault();
        v.create(
            "Private deck.md",
            "::: {.flashcard}\nQ\n\n. . .\n\nA\n:::\n",
        )
        .unwrap();
        let guide = crate::flashcards::guide();
        assert!(guide.starts_with("# Writing flashcards"), "{guide}");
        // Its examples are cards, without problems.
        let mut kinds = vec![];
        for block in guide.split("```markdown\n").skip(1) {
            let (cards, problems) =
                crate::flashcards::format::read(block.split("\n```").next().unwrap());
            assert!(problems.is_empty(), "{block}");
            assert!(cards.iter().all(|c| c.id.is_none()));
            kinds.push(cards.iter().map(|c| c.asks().len()).sum::<usize>());
        }
        assert_eq!(kinds, [1, 2, 4]);
        let formula = "::: {.flashcard}\n[$E = mc^2$]{.cloze n=1}\n:::";
        assert!(guide.contains("[$E = mc^2$]{.cloze n=1}"));
        assert_eq!(crate::flashcards::format::read(formula).0.len(), 1);
        if cfg!(feature = "flashcards") {
            let (t, err) = call(&v, "flashcards_guide", json!({}));
            assert!(!err && t.contains("- Private deck (1 card)"), "{t}");
            let s = Scope::default();
            let (t, err) = call_in(&v, &s, "flashcards_guide", json!({}));
            assert!(!err && t.starts_with(guide.trim_end()) && !t.contains("Private"));
        }
        std::fs::create_dir_all(v.root().join(".ox")).unwrap();
        std::fs::write(
            v.root().join(".ox/config.toml"),
            "[plugins.flashcards]\nenabled = false\n",
        )
        .unwrap();
        v.reload_config();
        assert!(call(&v, "flashcards_guide", json!({})).1);
    }

    #[test]
    fn handshake_and_tool_list() {
        let (_d, v) = vault();
        let r = handle(&v, &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } } })).unwrap();
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(r["result"]["serverInfo"]["name"], "ox");
        let r = handle(&v, &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "1999-01-01" } })).unwrap();
        assert_eq!(r["result"]["protocolVersion"], PROTOCOL_VERSIONS[0]);
        assert!(
            handle(
                &v,
                &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
            )
            .is_none()
        );
        let r = handle(
            &v,
            &json!({ "jsonrpc": "2.0", "id": "a", "method": "tools/list" }),
        )
        .unwrap();
        let names: Vec<&str> = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "search",
                "read_note",
                "list_notes",
                "outline",
                "backlinks",
                "query",
                "query_tasks",
                "calendar",
                "task_graph",
                "team_load",
                "find_reference",
                "get_reference",
                "get_active_note",
                "get_selection",
                "open_note",
                "flashcards_guide",
                "write_note",
                "list_templates",
                "new_note_from_template",
                "capture",
                "comments",
                "add_comment",
                "reply_comment",
                "resolve_comment",
                "validate",
                "send_to"
            ]
        );
        let r = handle(&v, &json!({ "jsonrpc": "2.0", "id": 2, "method": "nope" })).unwrap();
        assert_eq!(r["error"]["code"], -32601);
        let r = handle(&v, &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "nope" } })).unwrap();
        assert_eq!(r["error"]["code"], -32602);
    }

    #[test]
    fn agents_see_the_calendar_and_section_metadata() {
        let (d, v) = vault();
        std::fs::write(
            d.path().join("Meetings.md"),
            "- Weekly sync [repeat:: every week] [date:: 2099-01-06] [startTime:: 14:00] [endTime:: 15:00]\n- [ ] 09:00 Write ⏳ 2099-01-13 📅 2099-01-14\n\n## Board {startTime=\"08:00\"}\n",
        )
        .unwrap();
        v.rescan();
        let (t, e) = call(
            &v,
            "calendar",
            json!({ "from": "2099-01-13", "to": "2099-01-14" }),
        );
        assert!(!e, "{t}");
        assert!(t.contains("2099-01-13\n  09:00 [ ] Write (Meetings.md:2)\n  14:00–15:00 Weekly sync (Meetings.md:1) repeats every week\n"), "{t}");
        assert!(
            t.contains("2099-01-14\n  [ ] 09:00 Write (due) (Meetings.md:2)"),
            "{t}"
        );
        let (t, _) = call(&v, "calendar", json!({ "from": "2099-02-01" }));
        assert_eq!(t, "Nothing from 2099-02-01 to 2099-02-01");
        assert!(call(&v, "calendar", json!({ "from": "soon" })).1);
        let (t, _) = call(&v, "outline", json!({ "path": "Meetings.md" }));
        assert!(
            t.contains("## Board (line 4) {\"startTime\":\"08:00\"}"),
            "{t}"
        );
    }

    #[test]
    fn agents_see_the_teams_load_and_forecasts() {
        let (d, v) = vault();
        std::fs::write(
            d.path().join("Team.md"),
            "- [ ] Write the spec [assignee:: Ann] [estimate:: 6h] 📅 2099-01-09\n- [ ] Someday [assignee:: Ann]\n",
        )
        .unwrap();
        v.rescan();
        let (t, e) = call(&v, "team_load", json!({ "weeks": 2 }));
        assert!(!e, "{t}");
        assert!(t.contains("| Ann |"), "{t}");
        assert!(t.contains("| 2h |"), "the backlog: {t}");
        let (t, e) = call(&v, "team_load", json!({ "person": "Ann" }));
        assert!(!e, "{t}");
        assert!(t.starts_with("Ann: 30 hours a week"), "{t}");
        assert!(
            t.contains("- Write the spec (6h; due 2099-01-09; done by "),
            "{t}"
        );
        assert!(t.contains("- Someday (2h, not estimated; due none"), "{t}");
        let (t, _) = call(
            &v,
            "query_tasks",
            json!({ "query": "assignee is Ann\nhas estimate" }),
        );
        assert!(t.starts_with("1 tasks"), "{t}");
    }

    #[test]
    fn agents_see_what_tasks_wait_for() {
        let (d, v) = vault();
        std::fs::write(
            d.path().join("Plan.md"),
            "- [ ] Draft 🆔 draft 📅 2099-01-05\n- [ ] Review ⛔ draft 🆔 rev 📅 2099-01-08\n- [ ] Ship ⛔ rev,ghost 📅 2099-01-12\n- [ ] Alone 📅 2099-01-02\n",
        )
        .unwrap();
        v.rescan();
        let (t, e) = call(&v, "task_graph", json!({}));
        assert!(!e, "{t}");
        assert!(t.starts_with("3 tasks, 2 dependencies"), "{t}");
        assert!(t.contains("  waits for: Draft (Plan.md:1)"), "{t}");
        assert!(t.contains("  blocks: Ship (Plan.md:3)"), "{t}");
        assert!(t.contains("(critical path)"), "{t}");
        assert!(
            t.contains("Problems:\n- Plan.md:3: No task has the ID \"ghost\""),
            "{t}"
        );
        let (t, e) = call(&v, "task_graph", json!({ "task": "Plan.md:1" }));
        assert!(!e && t.starts_with("2 tasks, 1 dependencies"), "{t}");
        let (t, e) = call(&v, "task_graph", json!({ "task": "Plan.md:1", "depth": 0 }));
        assert!(!e && t.starts_with("3 tasks"), "{t}");
        let (t, e) = call(&v, "task_graph", json!({ "task": "Plan" }));
        assert!(e, "{t}");
    }

    #[test]
    fn agents_capture_into_the_inbox() {
        let (d, v) = vault();
        let (t, e) = call(
            &v,
            "capture",
            json!({ "text": "[ ] ask about the deadline" }),
        );
        assert!(!e, "{t}");
        let path = t.strip_prefix("Captured into ").unwrap();
        assert!(path.starts_with("Inbox/"), "{path}");
        let note = std::fs::read_to_string(d.path().join(path)).unwrap();
        assert!(
            note.contains("source: agent\n") && note.ends_with("- [ ] ask about the deadline\n"),
            "{note}"
        );
        assert_eq!(crate::agent_changes::list(&v)[0].path, path);
        let (t, e) = call(&v, "capture", json!({ "text": "  " }));
        assert!(e, "{t}");
    }

    #[test]
    fn agents_comment_reply_and_resolve_only_when_allowed() {
        let (d, v) = vault();
        std::fs::write(
            d.path().join("Review me.md"),
            "# Plan\n\nShip it on Friday. Ship it twice.\n",
        )
        .unwrap();
        v.rescan();
        let (t, e) = call(
            &v,
            "add_comment",
            json!({ "path": "Review me", "quote": "Ship it", "nth": 1, "text": "Twice?" }),
        );
        assert!(!e, "{t}");
        assert_eq!(t, "Commented on Review me.md: c1");
        let note = std::fs::read_to_string(d.path().join("Review me.md")).unwrap();
        assert!(
            note.contains("Friday. ==Ship it==[^c1] twice.") && note.contains("[^c1]: **agent**, "),
            "{note}"
        );
        let (t, e) = call(
            &v,
            "add_comment",
            json!({ "path": "Review me", "quote": "Ship it on Monday", "text": "x" }),
        );
        assert!(e && t.contains("is not in Review me.md"), "{t}");
        let (t, e) = call(
            &v,
            "reply_comment",
            json!({ "path": "Review me.md", "id": "c1", "text": "Yes, twice." }),
        );
        assert!(!e, "{t}");
        let (t, _) = call(&v, "comments", json!({ "path": "Review me" }));
        assert!(
            t.contains("[c1] on \"Ship it\", line 3")
                && t.contains("reply, agent (")
                && t.contains("Yes, twice."),
            "{t}"
        );
        // Resolving is the user's, unless they let agents.
        let (t, e) = call(
            &v,
            "resolve_comment",
            json!({ "path": "Review me", "id": "c1" }),
        );
        assert!(e && t.contains("may not resolve"), "{t}");
        std::fs::create_dir_all(d.path().join(".ox")).unwrap();
        std::fs::write(
            d.path().join(".ox/config.toml"),
            "[plugins.comments]\nagents_resolve = true\n",
        )
        .unwrap();
        v.reload_config();
        let (t, e) = call(
            &v,
            "resolve_comment",
            json!({ "path": "Review me", "id": "c1" }),
        );
        assert!(!e, "{t}");
        assert_eq!(
            std::fs::read_to_string(d.path().join("Review me.md")).unwrap(),
            "# Plan\n\nShip it on Friday. Ship it twice.\n"
        );
        assert!(
            crate::agent_changes::list(&v)
                .iter()
                .any(|c| c.path == "Review me.md")
        );
    }

    #[test]
    fn agents_comment_on_a_notebooks_code() {
        let (d, v) = vault();
        let nb = json!({
            "cells": [
                { "cell_type": "markdown", "id": "m1", "metadata": {}, "source": ["# Fit"] },
                { "cell_type": "code", "execution_count": null, "id": "k1", "metadata": {},
                  "outputs": [], "source": ["model.fit(X, y)\n", "score = model.score(X, y)"] }
            ],
            "metadata": {}, "nbformat": 4, "nbformat_minor": 5
        });
        std::fs::write(d.path().join("Fit.ipynb"), nb.to_string()).unwrap();
        v.rescan();
        let (t, e) = call(
            &v,
            "add_comment",
            json!({ "path": "Fit.ipynb", "quote": "model.score(X, y)", "text": "Scored on the training data?" }),
        );
        assert!(!e, "{t}");
        assert_eq!(t, "Commented on Fit.ipynb: c1");
        let (t, e) = call(
            &v,
            "reply_comment",
            json!({ "path": "Fit.ipynb", "id": "c1", "text": "Use a held-out set." }),
        );
        assert!(!e, "{t}");
        let (t, _) = call(&v, "comments", json!({ "path": "Fit.ipynb" }));
        assert!(
            t.contains("[c1] on \"model.score(X, y)\", line 5, on code")
                && t.contains("Use a held-out set."),
            "{t}"
        );
        // The notebook's text view is unchanged: the thread is in the cell's metadata.
        let raw = std::fs::read_to_string(d.path().join("Fit.ipynb")).unwrap();
        assert!(
            raw.contains("\"comments\"") && !raw.contains("[^c1]"),
            "{raw}"
        );
    }

    #[test]
    fn agents_make_notes_from_templates() {
        let (d, v) = vault();
        let w = |p: &str, t: &str| {
            let full = d.path().join(p);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, t).unwrap();
        };
        w(
            ".ox/templates/Meeting.md",
            "# {{title}}\n\nWith: {{prompt:Who?|nobody}}\n{{cursor}}\n",
        );
        w(
            ".ox/templates/Project.md",
            "---\nox-template: jinja\n---\n# {{ title }}\n\nRegion: {{ choose([\"Europe\", \"Asia\"], question=\"Region?\") }}\nStatus: {{ prompt(\"Status?\", \"new\") }}\n",
        );
        v.rescan();
        let (t, e) = call(&v, "list_templates", json!({}));
        assert!(
            !e && t.contains("- .ox/templates/Meeting.md\n")
                && t.contains("- .ox/templates/Project.md (Jinja)"),
            "{t}"
        );
        // A question first; nothing is made until it is answered.
        let (t, e) = call(
            &v,
            "new_note_from_template",
            json!({ "template": "Meeting", "path": "Notes/Standup" }),
        );
        assert!(
            !e && t.contains("nothing was made")
                && t.contains("key \"Who?\": Who?; default \"nobody\""),
            "{t}"
        );
        assert!(!d.path().join("Notes/Standup.md").exists());
        let (t, e) = call(
            &v,
            "new_note_from_template",
            json!({ "template": "Meeting", "path": "Notes/Standup", "answers": { "Who?": "Ana" } }),
        );
        assert!(!e, "{t}");
        assert!(
            t.starts_with("Created Notes/Standup.md from .ox/templates/Meeting.md"),
            "{t}"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("Notes/Standup.md")).unwrap(),
            "# Standup\n\nWith: Ana\n\n"
        );
        // A Jinja template's choice, with its options; the rest by their defaults.
        let (t, _) = call(
            &v,
            "new_note_from_template",
            json!({ "template": ".ox/templates/Project.md", "path": "Projects/Gamma.md" }),
        );
        assert!(
            t.contains("Region? (one of: Europe, Asia); default \"Europe\""),
            "{t}"
        );
        let (t, e) = call(
            &v,
            "new_note_from_template",
            json!({ "template": "Project", "path": "Projects/Gamma.md", "title": "Gamma project",
                    "answers": { "Region?": "Asia" }, "defaults": true }),
        );
        assert!(!e, "{t}");
        let note = std::fs::read_to_string(d.path().join("Projects/Gamma.md")).unwrap();
        assert!(
            note.contains("# Gamma project\n\nRegion: Asia\nStatus: new\n"),
            "{note}"
        );
        assert!(
            crate::agent_changes::list(&v)
                .iter()
                .any(|c| c.path == "Projects/Gamma.md")
        );
        // Never over a note that is there, and only templates there are.
        let (t, e) = call(
            &v,
            "new_note_from_template",
            json!({ "template": "Project", "path": "Projects/Gamma", "defaults": true }),
        );
        assert!(e && t.contains("already exists"), "{t}");
        let (t, e) = call(
            &v,
            "new_note_from_template",
            json!({ "template": "Nope", "path": "X" }),
        );
        assert!(e && t.contains("list_templates"), "{t}");
    }

    #[test]
    fn read_tools() {
        let (_d, v) = vault();
        let (t, e) = call(&v, "read_note", json!({ "path": "Alpha" }));
        assert!(
            !e && t.starts_with("Projects/Alpha.md (12 lines, hash ") && t.contains("## Plans"),
            "{t}"
        );
        let (t, _) = call(
            &v,
            "read_note",
            json!({ "path": "Projects/Alpha.md", "start_line": 5, "end_line": 5 }),
        );
        assert!(
            t.contains("lines 5–5 of 12") && t.ends_with("# Alpha"),
            "{t}"
        );
        let (t, e) = call(&v, "read_note", json!({ "path": "Gamma" }));
        assert!(e && t.contains("No note `Gamma`"), "{t}");
        let (t, _) = call(&v, "list_notes", json!({ "folder": "Projects" }));
        assert!(
            t.starts_with("2 notes") && t.contains("\nProjects/Alpha.md\n"),
            "{t}"
        );
        let (t, _) = call(&v, "list_notes", json!({ "tag": "#project" }));
        assert!(t.starts_with("1 notes"), "{t}");
        let (t, _) = call(&v, "outline", json!({ "path": "Alpha" }));
        assert!(
            t.contains("# Alpha (line 5)") && t.contains("  ## Plans (line 9)"),
            "{t}"
        );
        let (t, _) = call(
            &v,
            "backlinks",
            json!({ "path": "Alpha", "unlinked": true }),
        );
        assert!(
            t.contains("Linked mentions of Projects/Alpha.md: 1 notes")
                && t.contains("Projects/Beta.md\n  2: Back to [[Alpha]]"),
            "{t}"
        );
        let (t, e) = call(&v, "search", json!({ "query": "plan" }));
        assert!(!e && t.contains("Projects/Alpha.md"), "{t}");
        let (t, e) = call(&v, "query_tasks", json!({ "query": "not done" }));
        assert!(
            !e && t.contains("- [ ] ship it [due:: 2026-12-01] — Projects/Alpha.md:11"),
            "{t}"
        );
        let (t, e) = call(
            &v,
            "query",
            json!({ "query": "TABLE status FROM \"Projects\" SORT file.name" }),
        );
        assert!(!e && t.contains("| [[Projects/Alpha]] | active |"), "{t}");
        let (t, e) = call(&v, "query_tasks", json!({ "query": "frobnicate" }));
        assert!(e && t.contains("Tasks query error"), "{t}");
        let (t, _) = call(&v, "validate", json!({ "path": "Daily/2026-11-27.md" }));
        assert!(
            t.contains("line 2: error `date`: 2026-13-01 is not a valid date"),
            "{t}"
        );
        let (t, _) = call(&v, "validate", json!({}));
        assert!(t.starts_with("1 problems in 1 notes"), "{t}");
    }

    #[test]
    fn write_tool_modes() {
        let (d, v) = vault();
        let (t, e) = call(
            &v,
            "write_note",
            json!({ "path": "Replies/Answer.md", "content": "# Answer\n" }),
        );
        assert!(!e && t.starts_with("Created Replies/Answer.md"), "{t}");
        let (t, e) = call(
            &v,
            "write_note",
            json!({ "path": "Replies/Answer.md", "content": "x" }),
        );
        assert!(e && t.contains("already exists"), "{t}");
        let (t, e) = call(
            &v,
            "write_note",
            json!({ "path": "Replies/Answer.md", "content": "more", "mode": "append" }),
        );
        assert!(!e, "{t}");
        assert_eq!(
            std::fs::read_to_string(d.path().join("Replies/Answer.md")).unwrap(),
            "# Answer\nmore\n"
        );
        let (t, e) = call(
            &v,
            "write_note",
            json!({ "path": "Replies/Answer.md", "content": "new", "mode": "overwrite" }),
        );
        assert!(e && t.contains("base_hash"), "{t}");
        let hash = v.read("Replies/Answer.md").unwrap().hash;
        let (_, e) = call(
            &v,
            "write_note",
            json!({ "path": "Replies/Answer.md", "content": "new\n", "mode": "overwrite", "base_hash": hash }),
        );
        assert!(!e);
        let (t, e) = call(
            &v,
            "write_note",
            json!({ "path": "Replies/Answer.md", "content": "again\n", "mode": "overwrite", "base_hash": hash }),
        );
        assert!(e && t.contains("changed since you read it"), "{t}");
        for bad in [".ox/config.toml", "notes.txt", ".obsidian/x.md"] {
            let (t, e) = call(&v, "write_note", json!({ "path": bad, "content": "x" }));
            assert!(e && t.contains("only Markdown"), "{bad}: {t}");
        }
        let (t, e) = call(
            &v,
            "write_note",
            json!({ "path": "Replies/Talk.qmd", "content": "# Talk\n" }),
        );
        assert!(!e && t.starts_with("Created Replies/Talk.qmd"), "{t}");
        let (t, _) = call(
            &v,
            "write_note",
            json!({ "path": "Bad.md", "content": "---\ndate: 2026-02-30\n---\n" }),
        );
        assert!(
            t.contains("Problems in the note:\n  line 2: `date`: 2026-02-30 is not a valid date"),
            "{t}"
        );
    }

    #[test]
    fn editor_tools_ask_the_editor() {
        let (_d, v) = vault();
        // No editor: a clear error at once.
        let (t, e) = call(&v, "get_selection", json!({}));
        assert!(e && t.contains("Ox has no window open"), "{t}");
        // A window that does not answer: an error after the timeout.
        v.ui_window(1);
        let started = std::time::Instant::now();
        let (t, e) = call(&v, "get_selection", json!({}));
        assert!(
            e && t.contains("No Ox window answered") && started.elapsed() >= EDITOR_TIMEOUT,
            "{t}"
        );
        // An editor that answers.
        let v2 = v.clone();
        let (tx, rx) = std::sync::mpsc::channel::<(u64, String, Value)>();
        v.subscribe(move |e| {
            if let crate::vault::Event::UiRequest { id, method, params } = e {
                let _ = tx.send((*id, method.clone(), params.clone()));
            }
        });
        std::thread::spawn(move || {
            while let Ok((id, method, params)) = rx.recv() {
                let r = match method.as_str() {
                    "editor.active" => {
                        json!({ "path": "Projects/Alpha.md", "dirty": true, "focused": true, "cursor": { "line": 4 }, "content": "# Alpha (unsaved)", "pinned": ["Daily/2026-11-27.md"], "open": ["Projects/Alpha.md", "Projects/Beta.md"], "selection": { "text": "", "from_line": 4, "to_line": 4 } })
                    }
                    "editor.selection" => {
                        json!({ "path": "Projects/Alpha.md", "text": "plan", "from_line": 9, "to_line": 9 })
                    }
                    "editor.open" => {
                        assert_eq!(params["path"], "Projects/Beta.md");
                        json!({ "opened": true })
                    }
                    _ => Value::Null,
                };
                v2.ui_reply(id, Ok(r));
            }
        });
        let (t, e) = call(&v, "get_active_note", json!({}));
        assert!(
            !e && t.starts_with("Active note: Projects/Alpha.md (has unsaved edits")
                && t.contains("Cursor: line 5")
                && t.contains("Pinned: Daily/2026-11-27.md")
                && t.contains("Also open: Projects/Beta.md")
                && t.ends_with("# Alpha (unsaved)"),
            "{t}"
        );
        let (t, _) = call(&v, "get_selection", json!({}));
        assert_eq!(t, "Selection in Projects/Alpha.md, lines 10–10:\n\nplan");
        let (t, e) = call(&v, "open_note", json!({ "path": "Beta" }));
        assert!(!e && t == "Opened Projects/Beta.md in Ox", "{t}");
    }

    #[test]
    fn agents_are_named_in_the_record_of_changes() {
        let (_d, v) = vault();
        let addr = serve_http(v.clone(), "sekret".into()).unwrap();
        let url = format!("http://{addr}/mcp");
        let write = |p: &str| {
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "write_note", "arguments": { "path": p, "content": "x" } } })
                .to_string()
        };
        // Through `ox mcp`, which names the agent in a header.
        post_as(
            &url,
            "sekret",
            &write("Agents/Bridge.md"),
            Some("claude-code"),
        )
        .unwrap();
        // A client of its own: the session its `initialize` began.
        let raw = |body: &str, session: Option<&str>| -> String {
            let mut s = TcpStream::connect(addr).unwrap();
            let extra = session
                .map(|id| format!("Mcp-Session-Id: {id}\r\n"))
                .unwrap_or_default();
            write!(
                s,
                "POST /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer sekret\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "desk", "title": "Claude Desktop", "version": "1" } } });
        let r = raw(&init.to_string(), None);
        let id = r
            .lines()
            .find_map(|l| l.strip_prefix("Mcp-Session-Id: "))
            .expect("a session")
            .trim()
            .to_string();
        raw(&write("Agents/Session.md"), Some(&id));
        // Neither: an agent with no name. A tool that only reads records nothing.
        post(&url, "sekret", &write("Agents/Unknown.md")).unwrap();
        call(&v, "read_note", json!({ "path": "Projects/Alpha.md" }));
        let got: Vec<(String, String)> = crate::agent_changes::list(&v)
            .into_iter()
            .map(|c| (c.path, c.agent))
            .collect();
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(got.contains(&("Agents/Bridge.md".into(), "claude-code".into())));
        assert!(got.contains(&("Agents/Session.md".into(), "Claude Desktop".into())));
        assert!(got.contains(&("Agents/Unknown.md".into(), "agent".into())));
        // The name, where there is no title.
        let init = json!({ "method": "initialize", "params": { "clientInfo": { "name": "claude-code" } } });
        assert_eq!(client_name(&init).as_deref(), Some("claude-code"));
        assert_eq!(client_name(&json!({ "method": "ping" })), None);
    }

    #[test]
    fn http_transport() {
        let (_d, v) = vault();
        let addr = serve_http(v.clone(), "sekret".into()).unwrap();
        let url = format!("http://{addr}/mcp");
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }).to_string();
        let r = post(&url, "sekret", &body).unwrap().unwrap();
        assert!(r.contains("\"read_note\""));
        assert!(
            post(&url, "wrong", &body)
                .unwrap_err()
                .starts_with("HTTP 401")
        );
        assert_eq!(
            post(
                &url,
                "sekret",
                &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string()
            )
            .unwrap(),
            None
        );
        assert!(
            post(&format!("http://{addr}/other"), "sekret", &body)
                .unwrap_err()
                .starts_with("HTTP 404")
        );
        // A browser page on another origin is refused.
        let mut s = TcpStream::connect(addr).unwrap();
        write!(s, "POST /mcp HTTP/1.1\r\nHost: x\r\nOrigin: http://evil.example\r\nAuthorization: Bearer sekret\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 403"), "{resp}");
    }

    fn call_in(v: &Vault, scope: &Scope, name: &str, args: Value) -> (String, bool) {
        let r = handle_scoped(v, &json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": name, "arguments": args } }), Some("t"), Some(scope)).unwrap();
        if let Some(e) = r.get("error") {
            return (e["message"].as_str().unwrap().to_string(), true);
        }
        (
            r["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .to_string(),
            r["result"]["isError"].as_bool().unwrap(),
        )
    }

    fn alpha_only() -> Scope {
        Scope {
            session: "20261223-000000-none".into(),
            notes: vec!["Projects/Alpha.md".into()],
        }
    }

    #[test]
    fn a_scope_names_its_notes_by_path_or_name() {
        let s = Scope {
            session: String::new(),
            notes: vec!["Projects/Alpha.md".into(), "Daily/2026-11-27.md".into()],
        };
        for name in [
            "Projects/Alpha.md",
            "./Projects/Alpha.md",
            "Alpha",
            "alpha",
            "[[Alpha]]",
            "[[Alpha#Plans|the plan]]",
            "Projects/Alpha",
            "alpha.md",
            "2026-11-27",
        ] {
            assert!(s.find(name).is_some(), "{name}");
        }
        for name in [
            "Beta",
            "Projects/Beta.md",
            "",
            "Projects",
            "../Projects/Alpha.md",
        ] {
            assert_eq!(s.find(name), None, "{name}");
        }
        assert_eq!(clean_path("Notes/../Secret.md"), None);
        assert_eq!(clean_path("/Notes/New.md").as_deref(), Some("Notes/New.md"));
        assert_eq!(
            search_terms(r#"launch "on Friday" Alpha"#),
            ["launch", "on friday", "alpha"]
        );
    }

    #[test]
    fn a_scope_offers_only_its_notes_tools() {
        let (_d, v) = vault();
        let s = alpha_only();
        let init = handle_scoped(
            &v,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
            None,
            Some(&s),
        )
        .unwrap();
        assert_eq!(
            init["result"]["serverInfo"]["title"], "Ox",
            "not the vault's name"
        );
        assert!(
            init["result"]["instructions"]
                .as_str()
                .unwrap()
                .contains("only those")
        );
        let r = handle_scoped(
            &v,
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            None,
            Some(&s),
        )
        .unwrap();
        let names: Vec<&str> = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names.len(), SCOPED_TOOLS.len());
        for n in [
            "backlinks",
            "query",
            "query_tasks",
            "task_graph",
            "team_load",
            "find_reference",
            "list_templates",
            "new_note_from_template",
            "capture",
            "send_to",
        ] {
            assert!(!names.contains(&n), "{n} offered");
            let (t, err) = call_in(
                &v,
                &s,
                n,
                json!({ "path": "Alpha", "query": "x", "text": "x" }),
            );
            assert!(err && t.contains("unknown tool"), "{n}: {t}");
        }
        let r = handle_scoped(&v, &json!({ "jsonrpc": "2.0", "id": 3, "method": "ox/logbook", "params": { "method": "logbook.list" } }), None, Some(&s)).unwrap();
        assert!(r.get("error").is_some());
    }

    #[test]
    fn a_scope_reads_and_searches_its_notes_alone() {
        let (_d, v) = vault();
        let s = alpha_only();
        let (t, err) = call_in(&v, &s, "read_note", json!({ "path": "Alpha" }));
        assert!(!err && t.contains("# Alpha"), "{t}");
        let (t, err) = call_in(&v, &s, "outline", json!({ "path": "Projects/Alpha.md" }));
        assert!(!err && t.contains("Plans"), "{t}");
        // A note outside the list is answered as one that is not there.
        let (t, err) = call_in(&v, &s, "read_note", json!({ "path": "Beta" }));
        assert!(
            err && t.contains("not one of the notes in this conversation"),
            "{t}"
        );
        let (t2, _) = call_in(&v, &s, "read_note", json!({ "path": "No such note" }));
        assert_eq!(
            t.replace("Beta", "X"),
            t2.replace("No such note", "X"),
            "the same answer either way"
        );
        let (t, _) = call_in(&v, &s, "list_notes", json!({ "folder": "Projects" }));
        assert!(
            t.contains("Projects/Alpha.md") && !t.contains("Beta"),
            "{t}"
        );
        // "Alpha" is in Beta too, but only Alpha is searched.
        let (t, err) = call_in(&v, &s, "search", json!({ "query": "alpha" }));
        assert!(
            !err && t.contains("Projects/Alpha.md") && !t.contains("Beta"),
            "{t}"
        );
        let (t, _) = call_in(&v, &s, "search", json!({ "query": "Mentions" }));
        assert!(t.starts_with("0 matching notes"), "{t}");
        let (t, _) = call_in(&v, &s, "validate", json!({}));
        assert!(
            t.contains("Projects/Alpha.md") && !t.contains("Daily"),
            "{t}"
        );
        let (t, err) = call_in(&v, &s, "validate", json!({ "path": "Daily/2026-11-27.md" }));
        assert!(err && t.contains("not one of the notes"), "{t}");
        let (t, err) = call_in(&v, &s, "comments", json!({ "path": "Beta" }));
        assert!(err && t.contains("not one of the notes"), "{t}");
        // No editor: the open note is not known.
        let (t, _) = call_in(&v, &s, "get_active_note", json!({}));
        assert!(!t.contains("Beta"), "{t}");
    }

    #[test]
    fn a_scope_writes_its_notes_and_new_ones_only() {
        let (d, v) = vault();
        let s = alpha_only();
        let (t, _) = call_in(&v, &s, "read_note", json!({ "path": "Alpha" }));
        let hash = t
            .split("hash ")
            .nth(1)
            .unwrap()
            .split(')')
            .next()
            .unwrap()
            .to_string();
        let (t, err) = call_in(
            &v,
            &s,
            "write_note",
            json!({ "path": "projects/alpha.md", "mode": "overwrite", "base_hash": hash, "content": "# Alpha\nnew\n" }),
        );
        assert!(!err, "{t}");
        assert_eq!(
            std::fs::read_to_string(d.path().join("Projects/Alpha.md")).unwrap(),
            "# Alpha\nnew\n"
        );
        for (args, why) in [
            (
                json!({ "path": "Projects/Beta.md", "mode": "overwrite", "base_hash": "x", "content": "gone" }),
                "taken",
            ),
            (
                json!({ "path": "Projects/Beta.md", "mode": "append", "content": "more" }),
                "taken",
            ),
            (
                json!({ "path": "Projects/Beta.md", "content": "new" }),
                "taken",
            ),
            (
                json!({ "path": "Projects/../Projects/Beta.md", "content": "new" }),
                "not a path",
            ),
            (
                json!({ "path": "Projects/Nope.md", "mode": "overwrite", "base_hash": "x", "content": "x" }),
                "not one of the notes",
            ),
        ] {
            let (t, err) = call_in(&v, &s, "write_note", args.clone());
            assert!(err && t.contains(why), "{args}: {t}");
        }
        assert_eq!(
            std::fs::read_to_string(d.path().join("Projects/Beta.md")).unwrap(),
            "# Beta\nBack to [[Alpha]]. Mentions Alpha too.\n"
        );
        let (t, err) = call_in(
            &v,
            &s,
            "write_note",
            json!({ "path": "Projects/Summary.md", "content": "# Summary\n" }),
        );
        assert!(
            !err && t.contains("now one of this conversation's notes"),
            "{t}"
        );
        assert!(d.path().join("Projects/Summary.md").exists());
    }

    #[test]
    fn a_conversations_own_token_reaches_its_notes_alone() {
        let (_d, v) = vault();
        let addr = serve_http(v.clone(), "sekret".into()).unwrap();
        let url = format!("http://{addr}/mcp");
        let id = crate::agent::new(
            &v,
            crate::agent::BUILTIN,
            "",
            "notes",
            &["Projects/Alpha.md".into()],
        )
        .unwrap()["state"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let token = crate::agent::scope_for_token_of(&v, &id);
        assert!(token.len() >= 32, "{token}");
        let read = |tok: &str, note: &str| {
            post(&url, tok, &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "read_note", "arguments": { "path": note } } }).to_string())
        };
        assert!(read(&token, "Alpha").unwrap().unwrap().contains("# Alpha"));
        assert!(
            read(&token, "Beta")
                .unwrap()
                .unwrap()
                .contains("not one of the notes")
        );
        assert!(
            read("sekret", "Beta").unwrap().unwrap().contains("# Beta"),
            "the vault's own token"
        );
        let list = post(
            &url,
            &token,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }).to_string(),
        )
        .unwrap()
        .unwrap();
        assert!(!list.contains("\"backlinks\""), "{list}");
        // The list is looked up at each call.
        crate::agent::set_notes(
            &v,
            &id,
            &["Projects/Alpha.md".into(), "Projects/Beta.md".into()],
        )
        .unwrap();
        assert!(read(&token, "Beta").unwrap().unwrap().contains("# Beta"));
        // A deleted conversation's token reaches nothing.
        crate::agent::delete(&v, &id).unwrap();
        assert!(read(&token, "Alpha").unwrap_err().starts_with("HTTP 401"));
        assert!(read("", "Alpha").unwrap_err().starts_with("HTTP 401"));
    }

    #[test]
    fn install_command() {
        let args = install_args(
            Path::new("/usr/bin/ox"),
            Path::new("/home/u/My Notes"),
            "local",
            "ox",
        );
        assert_eq!(
            args.join(" "),
            "mcp add --scope local ox -- /usr/bin/ox mcp --vault /home/u/My Notes"
        );
        assert_eq!(shell_quote("/home/u/My Notes"), "'/home/u/My Notes'");
        assert_eq!(shell_quote("--vault"), "--vault");
        assert!(
            install(Path::new("/tmp"), "galaxy", "ox")
                .unwrap_err()
                .contains("unknown scope")
        );
    }
}
