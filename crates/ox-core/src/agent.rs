//! A chat agent on a local model served by Ollama. It uses the same note tools as the MCP
//! server (search, read, outline, backlinks, queries, the open note and selection, and, when
//! allowed, writing notes), runs in a thread of the core, and streams what it does to the
//! editor as `agent` events. Changes to notes ask the editor first (`agent.approve`).
//!
//! The editor keeps the conversation: each turn it sends the messages so far, and the `done`
//! event carries the messages the turn added (the answer, tool calls and tool results).

use crate::mcp;
use crate::vault::{Event, Vault};
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

/// Tool calls one question may make before the agent must answer.
const MAX_ROUNDS: usize = 12;
/// Tool results longer than this are cut (local models have small contexts).
const MAX_TOOL_TEXT: usize = 12_000;

static RUNS: LazyLock<Mutex<HashMap<u64, Arc<AtomicBool>>>> = LazyLock::new(Default::default);
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Deserialize, Clone, Debug)]
pub struct ChatRequest {
    /// Ollama's address, e.g. `http://localhost:11434`.
    pub url: String,
    pub model: String,
    /// The conversation so far (Ollama's message format), ending with the user's question.
    pub messages: Vec<Value>,
    /// What the user has open, for the system prompt.
    #[serde(default)]
    pub context: String,
    /// Offer the tools that change notes (each use is confirmed in the editor).
    #[serde(default)]
    pub allow_writes: bool,
    #[serde(default)]
    pub temperature: Option<f64>,
    /// Ollama's context window (`num_ctx`), 0 for the model's default.
    #[serde(default)]
    pub num_ctx: u32,
}

fn http() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(5)))
        .build()
        .into()
}

fn base(url: &str) -> Result<String, String> {
    let u = url.trim().trim_end_matches('/');
    let u = if u.is_empty() {
        "http://localhost:11434"
    } else {
        u
    };
    if u.starts_with("https://") {
        return Err("Ox talks to Ollama over plain http (a local or LAN address such as http://localhost:11434)".into());
    }
    Ok(if u.starts_with("http://") {
        u.to_string()
    } else {
        format!("http://{u}")
    })
}

/// The models Ollama has, by name.
pub fn models(url: &str) -> Result<Vec<String>, String> {
    let url = format!("{}/api/tags", base(url)?);
    let mut resp = http()
        .get(&url)
        .call()
        .map_err(|e| format!("Ollama is not reachable at {url}: {e}"))?;
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    if resp.status().as_u16() >= 400 {
        return Err(format!(
            "Ollama answered {}: {}",
            resp.status(),
            error_text(&text)
        ));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut names: Vec<String> = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["name"].as_str().map(str::to_string))
        .collect();
    names.sort();
    Ok(names)
}

fn error_text(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"].as_str().map(str::to_string))
        .unwrap_or_else(|| body.chars().take(300).collect())
}

/// Ox's note tools in Ollama's format. Without `writes`, only the ones that change nothing.
pub fn tools(writes: bool) -> Vec<Value> {
    mcp::tools()
        .into_iter()
        .filter(|t| writes || t["annotations"]["readOnlyHint"].as_bool().unwrap_or(false) || t["name"] == "open_note")
        .map(|t| {
            json!({
                "type": "function",
                "function": { "name": t["name"], "description": t["description"], "parameters": t["inputSchema"] },
            })
        })
        .collect()
}

fn read_only(name: &str) -> bool {
    mcp::tools()
        .iter()
        .find(|t| t["name"] == name)
        .map(|t| t["annotations"]["readOnlyHint"].as_bool().unwrap_or(false))
        .unwrap_or(false)
}

fn system_prompt(v: &Vault, req: &ChatRequest) -> String {
    let today = Vault::today().format("%A %Y-%m-%d");
    let mut s = format!(
        "You are a helpful assistant inside Ox, the user's notes editor. Today is {today}. The vault is called \"{}\".\n\n{}\n\n\
         Use the tools to look things up in the notes rather than guessing, and say which notes you used. \
         Answer in Markdown; link notes as [[Note name]]. Be concise.",
        v.name(),
        mcp::INSTRUCTIONS
    );
    if !req.allow_writes {
        s.push_str(" You can read notes but not change them; if asked to, explain that changing notes is turned off in the agent's settings.");
    }
    if !req.context.trim().is_empty() {
        s.push_str("\n\nWhat the user has open right now:\n");
        s.push_str(req.context.trim());
    }
    s
}

/// Start a chat turn in the background. Returns the run's ID; progress arrives as events.
pub fn start(v: Arc<Vault>, req: ChatRequest) -> u64 {
    let run = NEXT.fetch_add(1, Ordering::SeqCst);
    let cancel = Arc::new(AtomicBool::new(false));
    RUNS.lock().insert(run, cancel.clone());
    std::thread::Builder::new()
        .name(format!("ox-agent-{run}"))
        .spawn(move || {
            let emit = |data: Value| v.broadcast(Event::Agent { run, data });
            match turn(&v, &req, &cancel, &emit) {
                Ok(added) => emit(json!({ "kind": "done", "messages": added, "cancelled": cancel.load(Ordering::SeqCst) })),
                Err(e) => emit(json!({ "kind": "error", "message": e })),
            }
            RUNS.lock().remove(&run);
        })
        .expect("spawn agent thread");
    run
}

pub fn cancel(run: u64) -> bool {
    match RUNS.lock().get(&run) {
        Some(c) => {
            c.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

/// One question: ask the model, run the tools it calls, and repeat until it answers.
fn turn(
    v: &Vault,
    req: &ChatRequest,
    cancel: &AtomicBool,
    emit: &dyn Fn(Value),
) -> Result<Vec<Value>, String> {
    let url = format!("{}/api/chat", base(&req.url)?);
    if req.model.trim().is_empty() {
        return Err("Choose a model in the agent's settings (Settings → Plugins → Agent).".into());
    }
    let mut messages = vec![json!({ "role": "system", "content": system_prompt(v, req) })];
    messages.extend(req.messages.iter().cloned());
    let first_new = messages.len();
    let mut tools = tools(req.allow_writes);
    let http = http();
    for _ in 0..MAX_ROUNDS {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let mut options = json!({});
        if let Some(t) = req.temperature {
            options["temperature"] = json!(t);
        }
        if req.num_ctx > 0 {
            options["num_ctx"] = json!(req.num_ctx);
        }
        let mut body =
            json!({ "model": req.model, "messages": messages, "stream": true, "options": options });
        if !tools.is_empty() {
            body["tools"] = json!(tools);
        }
        let mut resp = http
            .post(&url)
            .header("Content-Type", "application/json")
            .send(body.to_string().as_str())
            .map_err(|e| format!("Ollama is not reachable at {}: {e}", req.url))?;
        if resp.status().as_u16() >= 400 {
            let text = resp.body_mut().read_to_string().unwrap_or_default();
            let err = error_text(&text);
            // Models without tool support still answer plainly.
            if err.contains("does not support tools") && !tools.is_empty() {
                tools.clear();
                emit(
                    json!({ "kind": "notice", "message": format!("{} cannot use tools, so it answers without looking at your notes.", req.model) }),
                );
                continue;
            }
            return Err(format!("Ollama: {err}"));
        }
        let reader = BufReader::new(resp.into_body().into_reader());
        let mut content = String::new();
        let mut thinking = String::new();
        let mut calls: Vec<Value> = vec![];
        for line in reader.lines() {
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            let line = line.map_err(|e| format!("reading Ollama's answer: {e}"))?;
            if line.trim().is_empty() {
                continue;
            }
            let chunk: Value =
                serde_json::from_str(&line).map_err(|e| format!("Ollama sent {line:?}: {e}"))?;
            if let Some(e) = chunk["error"].as_str() {
                return Err(format!("Ollama: {e}"));
            }
            let m = &chunk["message"];
            if let Some(t) = m["thinking"].as_str().filter(|t| !t.is_empty()) {
                thinking.push_str(t);
                emit(json!({ "kind": "thinking", "text": t }));
            }
            if let Some(t) = m["content"].as_str().filter(|t| !t.is_empty()) {
                content.push_str(t);
                emit(json!({ "kind": "delta", "text": t }));
            }
            if let Some(tc) = m["tool_calls"].as_array() {
                calls.extend(tc.iter().cloned());
            }
            if chunk["done"].as_bool() == Some(true) {
                break;
            }
        }
        let mut msg = json!({ "role": "assistant", "content": content });
        if !thinking.is_empty() {
            msg["thinking"] = json!(thinking);
        }
        if !calls.is_empty() {
            msg["tool_calls"] = json!(calls);
        }
        messages.push(msg);
        if calls.is_empty() || cancel.load(Ordering::SeqCst) {
            return Ok(messages[first_new..].to_vec());
        }
        for call in &calls {
            let name = call["function"]["name"].as_str().unwrap_or("").to_string();
            let mut args = call["function"]["arguments"].clone();
            // Some models send the arguments as a JSON string.
            if let Some(s) = args.as_str() {
                args = serde_json::from_str(s).unwrap_or(json!({}));
            }
            if args.is_null() {
                args = json!({});
            }
            emit(json!({ "kind": "tool_call", "name": name, "args": args }));
            let (text, ok) = run_tool(v, req, &name, &args);
            let shown: String = text.chars().take(MAX_TOOL_TEXT).collect();
            let shown = if shown.len() < text.len() {
                format!("{shown}\n… (cut)")
            } else {
                shown
            };
            emit(
                json!({ "kind": "tool_result", "name": name, "ok": ok, "text": shown.chars().take(2000).collect::<String>() }),
            );
            messages.push(json!({ "role": "tool", "tool_name": name, "content": shown }));
        }
    }
    Ok(messages[first_new..].to_vec())
}

fn run_tool(v: &Vault, req: &ChatRequest, name: &str, args: &Value) -> (String, bool) {
    if !mcp::tools().iter().any(|t| t["name"] == name) {
        return (format!("There is no tool called {name}."), false);
    }
    if !read_only(name) && name != "open_note" {
        if !req.allow_writes {
            return (
                "Changing notes is turned off in the agent's settings.".into(),
                false,
            );
        }
        let ok = v.ui_request(
            "agent.approve",
            json!({ "tool": name, "args": args }),
            Duration::from_secs(600),
        );
        match ok {
            Ok(r) if r["approved"].as_bool() == Some(true) => {}
            Ok(_) => return ("The user declined this change.".into(), false),
            Err(e) => return (format!("Could not ask the user: {e}"), false),
        }
    }
    match mcp::call_tool_text_as(v, name, args, &req.model) {
        Ok(t) => (t, true),
        Err(e) => (e, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A pretend Ollama: answers each /api/chat with the next canned NDJSON stream.
    fn fake_ollama(answers: Vec<String>) -> (String, Arc<Mutex<Vec<Value>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(vec![]));
        let seen2 = seen.clone();
        std::thread::spawn(move || {
            for (stream, answer) in l.incoming().zip(answers) {
                let mut s = stream.unwrap();
                let mut buf = vec![0u8; 1 << 20];
                let mut got = Vec::new();
                // Read headers, then the body by Content-Length.
                loop {
                    let n = s.read(&mut buf).unwrap();
                    got.extend_from_slice(&buf[..n]);
                    if let Some(h) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&got[..h]).to_lowercase();
                        let len: usize = head
                            .lines()
                            .find_map(|l| {
                                l.strip_prefix("content-length:")
                                    .map(|v| v.trim().parse().unwrap())
                            })
                            .unwrap_or(0);
                        while got.len() < h + 4 + len {
                            let n = s.read(&mut buf).unwrap();
                            got.extend_from_slice(&buf[..n]);
                        }
                        seen2.lock().push(
                            serde_json::from_slice(&got[h + 4..h + 4 + len]).unwrap_or(Value::Null),
                        );
                        break;
                    }
                }
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
                s.write_all(resp.as_bytes()).unwrap();
            }
        });
        (format!("http://{addr}"), seen)
    }

    fn vault() -> (tempfile::TempDir, Arc<Vault>) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("Alpha.md"),
            "# Alpha\nThe launch is on Friday.\n",
        )
        .unwrap();
        let v = Vault::open(d.path()).unwrap();
        (d, v)
    }

    #[test]
    fn answers_after_calling_a_tool() {
        let (_d, v) = vault();
        let call = r#"{"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"read_note","arguments":{"path":"Alpha"}}}]},"done":true}"#;
        let answer = "{\"message\":{\"role\":\"assistant\",\"content\":\"It is on \"},\"done\":false}\n{\"message\":{\"role\":\"assistant\",\"content\":\"Friday.\"},\"done\":true}\n";
        let (url, seen) = fake_ollama(vec![format!("{call}\n"), answer.to_string()]);
        let req = ChatRequest {
            url,
            model: "test".into(),
            messages: vec![json!({ "role": "user", "content": "When is the launch?" })],
            context: "Open note: Alpha.md".into(),
            allow_writes: false,
            temperature: None,
            num_ctx: 0,
        };
        let events = Arc::new(Mutex::new(vec![]));
        let ev = events.clone();
        let emit = move |d: Value| ev.lock().push(d);
        let added = turn(&v, &req, &AtomicBool::new(false), &emit).unwrap();
        assert_eq!(added.len(), 3, "{added:?}");
        assert_eq!(added[1]["role"], "tool");
        assert!(
            added[1]["content"]
                .as_str()
                .unwrap()
                .contains("The launch is on Friday.")
        );
        assert_eq!(added[2]["content"], "It is on Friday.");
        let kinds: Vec<String> = events
            .lock()
            .iter()
            .map(|e| e["kind"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(kinds, ["tool_call", "tool_result", "delta", "delta"]);
        let seen = seen.lock();
        let first = &seen[0];
        assert_eq!(first["model"], "test");
        assert!(
            first["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("Open note: Alpha.md")
        );
        let names: Vec<&str> = first["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert!(
            names.contains(&"read_note") && !names.contains(&"write_note"),
            "{names:?}"
        );
        assert_eq!(
            seen[1]["messages"].as_array().unwrap().len(),
            4,
            "system, user, tool call, tool result"
        );
    }

    #[test]
    fn writes_are_refused_when_off() {
        let (_d, v) = vault();
        let req = ChatRequest {
            url: String::new(),
            model: "m".into(),
            messages: vec![],
            context: String::new(),
            allow_writes: false,
            temperature: None,
            num_ctx: 0,
        };
        let (text, ok) = run_tool(
            &v,
            &req,
            "write_note",
            &json!({ "path": "B.md", "content": "x" }),
        );
        assert!(!ok && text.contains("turned off"));
        assert!(!v.root().join("B.md").exists());
        assert!(base("https://x").is_err());
        assert_eq!(base("").unwrap(), "http://localhost:11434");
        assert_eq!(base("box:11434/").unwrap(), "http://box:11434");
    }
}
