//! A stand-in ACP agent, for tests without a real harness (`ox test-acp`, and the core's own
//! tests). It speaks ACP version 1 on standard input and output, offers a model and a mode,
//! loads sessions, and does what the first word of a question says:
//!
//! - `edit PATH`: the same, but writes the file itself once allowed, as Hermes and Claude
//!   Code do;
//! - `write PATH` (the rest of the line): shows the change as a tool call, reads the file through Ox (if it is
//!   there), asks permission, and writes it through Ox with a line added;
//! - `slow`: says it is working and waits up to 30 seconds for `session/cancel`;
//! - `crash`: says why on its error output and exits;
//! - `plan`, `title`, `usage`: sends a plan, a title or its context use;
//! - `model`: says its model and mode; `mcp`: the MCP servers Ox gave it; `history`: the
//!   questions this session has had;
//! - `limit`, `refuse`: ends with `max_turn_requests` or `refusal`;
//! - `context`: says the other blocks it got with the question (a notes-only conversation's
//!   notes, the open note);
//! - `ls PATH`, `cat PATH`, `env NAME`: what it finds itself, as a harness's own tools would
//!   (for the sandbox of notes-only conversations); `fsread PATH`: the file, read through Ox;
//! - `tools`, `tool NAME {json}`: starts the MCP server Ox gave it and lists its tools, or calls
//!   one;
//! - anything else: thinks about it, then says it back.
//!
//! With `OX_TEST_ACP_AUTH` set, it asks to be signed in before opening a session; with
//! `OX_TEST_ACP_RESUME`, it resumes sessions (replaying them, as Hermes does) rather than loading.

use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
struct State {
    model: String,
    mode: String,
    cwd: String,
    mcp: Value,
    history: Vec<String>,
    cancelled: bool,
}

struct Agent {
    rx: mpsc::Receiver<Value>,
    backlog: VecDeque<Value>,
    sessions: HashMap<String, State>,
    next: u64,
    next_session: u64,
    auth: bool,
    resume: bool,
}

fn out(msg: &Value) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{msg}");
    let _ = o.flush();
}

fn reply(id: &Value, result: Value) {
    out(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
}

fn fail(id: &Value, code: i64, message: &str) {
    out(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }));
}

fn update(session: &str, u: Value) {
    out(
        &json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": session, "update": u } }),
    );
}

fn say(session: &str, text: &str) {
    update(
        session,
        json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": text } }),
    );
}

fn options(st: &State) -> Value {
    json!([{
        "id": "model",
        "name": "Model",
        "category": "model",
        "type": "select",
        "currentValue": st.model,
        "options": [{ "value": "fast", "name": "Fast" }, { "value": "deep", "name": "Deep" }],
    }])
}

fn modes(st: &State) -> Value {
    json!({
        "currentModeId": st.mode,
        "availableModes": [{ "id": "ask", "name": "Ask" }, { "id": "code", "name": "Code" }],
    })
}

impl Agent {
    /// The next message: one put aside while waiting for an answer, else a new one.
    fn next_message(&mut self) -> Option<Value> {
        if let Some(m) = self.backlog.pop_front() {
            return Some(m);
        }
        self.rx.recv().ok()
    }

    /// Note a cancellation in passing; anything else waits its turn.
    fn note(&mut self, m: Value) {
        if m["method"] == "session/cancel" {
            if let Some(st) = m["params"]["sessionId"]
                .as_str()
                .and_then(|s| self.sessions.get_mut(s))
            {
                st.cancelled = true;
            }
        } else {
            self.backlog.push_back(m);
        }
    }

    /// Ask Ox something and wait for its answer.
    fn ask(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        out(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let m = self.rx.recv().map_err(|e| e.to_string())?;
            if m["id"].as_u64() == Some(id) && m.get("method").is_none() {
                return match m.get("error") {
                    Some(e) => Err(e["message"].as_str().unwrap_or("error").to_string()),
                    None => Ok(m["result"].clone()),
                };
            }
            self.note(m);
        }
    }

    fn handle(&mut self, m: Value) {
        let id = m["id"].clone();
        let p = &m["params"];
        match m["method"].as_str().unwrap_or("") {
            "initialize" => {
                let auth = if self.auth {
                    json!([{ "id": "login", "name": "Log in", "description": "Run `stand-in login` in a terminal" }])
                } else {
                    json!([])
                };
                // With `OX_TEST_ACP_RESUME`, it resumes sessions, and replays them then too
                // (as Hermes does).
                let mut caps = json!({ "loadSession": true, "promptCapabilities": {} });
                if self.resume {
                    caps["sessionCapabilities"] = json!({ "resume": {} });
                }
                reply(
                    &id,
                    json!({
                        "protocolVersion": 1,
                        "agentCapabilities": caps,
                        "agentInfo": { "name": "test-acp", "title": "Stand-in agent", "version": "1.0" },
                        "authMethods": auth,
                    }),
                );
            }
            "session/new" => {
                if self.auth {
                    return fail(&id, -32000, "Authentication required");
                }
                self.next_session += 1;
                let sid = format!("sess-{}-{}", std::process::id(), self.next_session);
                let st = State {
                    model: "fast".into(),
                    mode: "ask".into(),
                    cwd: p["cwd"].as_str().unwrap_or("").into(),
                    mcp: p["mcpServers"].clone(),
                    ..Default::default()
                };
                reply(
                    &id,
                    json!({ "sessionId": sid, "configOptions": options(&st), "modes": modes(&st) }),
                );
                self.sessions.insert(sid, st);
            }
            "session/load" | "session/resume" => {
                let sid = p["sessionId"].as_str().unwrap_or("").to_string();
                let st = self.sessions.entry(sid.clone()).or_insert_with(|| State {
                    model: "fast".into(),
                    mode: "ask".into(),
                    ..Default::default()
                });
                st.cwd = p["cwd"].as_str().unwrap_or("").into();
                st.mcp = p["mcpServers"].clone();
                let st = st.clone();
                // The conversation so far, replayed as ACP does.
                update(
                    &sid,
                    json!({ "sessionUpdate": "user_message_chunk", "content": { "type": "text", "text": "an earlier question" } }),
                );
                say(&sid, "an earlier answer");
                reply(
                    &id,
                    json!({ "configOptions": options(&st), "modes": modes(&st) }),
                );
            }
            "session/set_config_option" => {
                let sid = p["sessionId"].as_str().unwrap_or("");
                let Some(st) = self.sessions.get_mut(sid) else {
                    return fail(&id, -32602, "no such session");
                };
                if p["configId"] == "model" {
                    st.model = p["value"].as_str().unwrap_or("").into();
                }
                let st = st.clone();
                reply(&id, json!({ "configOptions": options(&st) }));
            }
            "session/set_mode" => {
                let sid = p["sessionId"].as_str().unwrap_or("").to_string();
                let Some(st) = self.sessions.get_mut(&sid) else {
                    return fail(&id, -32602, "no such session");
                };
                st.mode = p["modeId"].as_str().unwrap_or("").into();
                let mode = st.mode.clone();
                reply(&id, json!({}));
                update(
                    &sid,
                    json!({ "sessionUpdate": "current_mode_update", "currentModeId": mode }),
                );
            }
            "session/cancel" => self.note(m),
            "session/prompt" => self.prompt(&id, p),
            other if !id.is_null() => fail(&id, -32601, &format!("no method {other}")),
            _ => {}
        }
    }

    fn prompt(&mut self, id: &Value, p: &Value) {
        let sid = p["sessionId"].as_str().unwrap_or("").to_string();
        let Some(st) = self.sessions.get_mut(&sid) else {
            return fail(id, -32602, "no such session");
        };
        st.cancelled = false;
        let text = p["prompt"][0]["text"].as_str().unwrap_or("").to_string();
        let others: Vec<String> = p["prompt"]
            .as_array()
            .into_iter()
            .flatten()
            .skip(1)
            .filter_map(|b| b["text"].as_str().map(str::to_string))
            .collect();
        let earlier = st.history.clone();
        st.history.push(text.clone());
        let st = st.clone();
        let mut words = text.split_whitespace();
        let first = words.next().unwrap_or("");
        let stop = match first {
            "write" | "edit" => {
                // The rest of the line is the path: names may have spaces.
                let rel = text.trim_start()[first.len()..].trim();
                self.write(
                    &sid,
                    &st,
                    if rel.is_empty() { "New.md" } else { rel },
                    first == "edit",
                )
            }
            "slow" => {
                say(&sid, "Working…");
                let until = Instant::now() + Duration::from_secs(30);
                let mut stop = "end_turn";
                while Instant::now() < until {
                    if let Ok(m) = self.rx.recv_timeout(Duration::from_millis(50)) {
                        self.note(m);
                    }
                    if self.sessions.get(&sid).is_some_and(|s| s.cancelled) {
                        stop = "cancelled";
                        break;
                    }
                }
                stop
            }
            "crash" => {
                eprintln!("the stand-in agent crashed on purpose");
                std::process::exit(3);
            }
            "plan" => {
                update(
                    &sid,
                    json!({ "sessionUpdate": "plan", "entries": [
                        { "content": "Read the note", "priority": "high", "status": "completed" },
                        { "content": "Write the summary", "priority": "medium", "status": "pending" },
                    ] }),
                );
                say(&sid, "Planned.");
                "end_turn"
            }
            "title" => {
                update(
                    &sid,
                    json!({ "sessionUpdate": "session_info_update", "title": "A title from the agent" }),
                );
                say(&sid, "Titled.");
                "end_turn"
            }
            "usage" => {
                update(
                    &sid,
                    json!({ "sessionUpdate": "usage_update", "used": 5000, "size": 10000 }),
                );
                say(&sid, "Counted.");
                "end_turn"
            }
            "model" => {
                say(&sid, &format!("Model: {}, mode: {}", st.model, st.mode));
                "end_turn"
            }
            "mcp" => {
                say(&sid, &format!("MCP: {} in {}", st.mcp, st.cwd));
                "end_turn"
            }
            "history" => {
                say(&sid, &format!("Earlier: {}", earlier.join(" | ")));
                "end_turn"
            }
            "limit" => {
                say(&sid, "Still going.");
                "max_turn_requests"
            }
            "refuse" => "refusal",
            "context" => {
                say(&sid, &format!("Blocks: {}", others.join(" | ")));
                "end_turn"
            }
            "ls" | "cat" | "env" | "fsread" => {
                let arg = text.trim_start()[first.len()..].trim().to_string();
                let said = match first {
                    "ls" => match std::fs::read_dir(&arg) {
                        Ok(rd) => {
                            let mut names: Vec<String> = rd
                                .flatten()
                                .map(|e| e.file_name().to_string_lossy().into_owned())
                                .collect();
                            names.sort();
                            format!("Listing {arg}: [{}]", names.join(", "))
                        }
                        Err(e) => format!("Could not list {arg}: {e}"),
                    },
                    "cat" => match std::fs::read_to_string(&arg) {
                        Ok(t) => format!("Read {arg}: {t}"),
                        Err(e) => format!("Could not read {arg}: {e}"),
                    },
                    "env" => match std::env::var(&arg) {
                        Ok(v) => format!("{arg}={v}"),
                        Err(_) => format!("{arg} is not set"),
                    },
                    _ => match self.ask(
                        "fs/read_text_file",
                        json!({ "sessionId": sid, "path": arg }),
                    ) {
                        Ok(r) => format!("Ox gave: {}", r["content"].as_str().unwrap_or("")),
                        Err(e) => format!("Ox refused: {e}"),
                    },
                };
                say(&sid, &said);
                "end_turn"
            }
            "tools" | "tool" => {
                let rest = text.trim_start()[first.len()..].trim();
                let (name, args) = rest.split_once(' ').unwrap_or((rest, "{}"));
                let args: Value = serde_json::from_str(args).unwrap_or(json!({}));
                say(&sid, &mcp_call(&st.mcp, first == "tools", name, &args));
                "end_turn"
            }
            _ => {
                update(
                    &sid,
                    json!({ "sessionUpdate": "agent_thought_chunk", "content": { "type": "text", "text": format!("Thinking about: {text}") } }),
                );
                say(&sid, "You said: ");
                say(&sid, &text);
                "end_turn"
            }
        };
        reply(id, json!({ "stopReason": stop }));
    }

    /// Change a file: through Ox (`fs/write_text_file`), or with `itself`, on its own, as
    /// Hermes and Claude Code do once allowed.
    fn write(&mut self, sid: &str, st: &State, rel: &str, itself: bool) -> &'static str {
        let path = std::path::Path::new(&st.cwd).join(rel);
        let path = path.to_string_lossy().into_owned();
        let old = if itself {
            std::fs::read_to_string(&path).ok()
        } else if std::path::Path::new(&path).exists() {
            match self.ask(
                "fs/read_text_file",
                json!({ "sessionId": sid, "path": path }),
            ) {
                Ok(r) => Some(r["content"].as_str().unwrap_or("").to_string()),
                Err(e) => {
                    say(sid, &format!("Could not read: {e}"));
                    return "end_turn";
                }
            }
        } else {
            None
        };
        let new = format!(
            "{}Written by the stand-in agent.\n",
            old.clone().unwrap_or_default()
        );
        let diff = json!({ "type": "diff", "path": path, "oldText": old, "newText": new });
        let call = json!({ "toolCallId": "w1", "title": format!("Write {rel}"), "kind": "edit", "status": "pending", "content": [diff] });
        let mut u = call.clone();
        u["sessionUpdate"] = json!("tool_call");
        update(sid, u);
        let answer = self.ask(
            "session/request_permission",
            json!({
                "sessionId": sid,
                "toolCall": call,
                "options": [
                    { "optionId": "yes", "name": "Allow", "kind": "allow_once" },
                    { "optionId": "no", "name": "Reject", "kind": "reject_once" },
                ],
            }),
        );
        let done = |status: &str| {
            update(
                sid,
                json!({ "sessionUpdate": "tool_call_update", "toolCallId": "w1", "status": status }),
            );
        };
        match answer {
            Ok(r) if r["outcome"]["optionId"] == "yes" && itself => {
                match std::fs::write(&path, &new) {
                    Ok(()) => {
                        done("completed");
                        say(sid, "Written.");
                    }
                    Err(e) => {
                        done("failed");
                        say(sid, &format!("Could not write: {e}"));
                    }
                }
                "end_turn"
            }
            Ok(r) if r["outcome"]["optionId"] == "yes" => {
                match self.ask(
                    "fs/write_text_file",
                    json!({ "sessionId": sid, "path": path, "content": new }),
                ) {
                    Ok(_) => {
                        done("completed");
                        say(sid, "Written.");
                    }
                    Err(e) => {
                        done("failed");
                        say(sid, &format!("Could not write: {e}"));
                    }
                }
                "end_turn"
            }
            Ok(r) if r["outcome"]["outcome"] == "cancelled" => {
                done("failed");
                "cancelled"
            }
            _ => {
                done("failed");
                say(sid, "Not written.");
                "end_turn"
            }
        }
    }
}

/// Start the first MCP server of `servers` (as ACP gives them), as a harness would, and list its
/// tools or call one: what it answered, as text.
fn mcp_call(servers: &Value, list: bool, name: &str, args: &Value) -> String {
    use std::io::{BufRead, BufReader};
    let s = &servers[0];
    let Some(cmd) = s["command"].as_str() else {
        return "No MCP server was given.".into();
    };
    let mut c = std::process::Command::new(cmd);
    c.args(
        s["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str),
    );
    for e in s["env"].as_array().into_iter().flatten() {
        if let (Some(k), Some(v)) = (e["name"].as_str(), e["value"].as_str()) {
            c.env(k, v);
        }
    }
    let mut child = match c
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(ch) => ch,
        Err(e) => return format!("The MCP server did not start: {e}"),
    };
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut ask = |msg: Value| -> Value {
        let _ = writeln!(stdin, "{msg}");
        let _ = stdin.flush();
        lines
            .next()
            .and_then(|l| l.ok())
            .and_then(|l| serde_json::from_str(&l).ok())
            .unwrap_or(Value::Null)
    };
    let init = ask(
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "stand-in", "version": "1" } } }),
    );
    let out = if init.get("error").is_some() {
        format!("MCP error: {}", init["error"]["message"])
    } else if list {
        let r = ask(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
        let names: Vec<&str> = r["result"]["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["name"].as_str())
            .collect();
        format!("Tools: {}", names.join(", "))
    } else {
        let r = ask(
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": name, "arguments": args } }),
        );
        match r.get("error") {
            Some(e) => format!("MCP error: {}", e["message"]),
            None => format!(
                "{}: {}",
                if r["result"]["isError"] == true {
                    "Tool error"
                } else {
                    "Tool"
                },
                r["result"]["content"][0]["text"].as_str().unwrap_or("")
            ),
        }
    };
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    out
}

/// Run the stand-in agent on standard input and output until its input ends.
pub fn run() {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Ok(v) = serde_json::from_str::<Value>(&line)
                && tx.send(v).is_err()
            {
                break;
            }
        }
    });
    let mut a = Agent {
        rx,
        backlog: VecDeque::new(),
        sessions: HashMap::new(),
        next: 1000,
        next_session: 0,
        auth: std::env::var_os("OX_TEST_ACP_AUTH").is_some(),
        resume: std::env::var_os("OX_TEST_ACP_RESUME").is_some(),
    };
    while let Some(m) = a.next_message() {
        a.handle(m);
    }
}
