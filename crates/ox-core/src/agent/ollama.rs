//! Ox's own agent: a model served by Ollama, with the same note tools as the MCP server
//! (search, read, outline, backlinks, queries, the open note and selection, and, when allowed,
//! writing notes). Changes to notes are asked for first (`Conv::ask`).
//!
//! The stream is read on a thread of its own, so a turn notices Stop even while Ollama sends
//! nothing (loading a model, or stuck), and gives up after a time without a word. Every turn
//! ends with a reason: the answer, the context window full (`done_reason: "length"`), too many
//! rounds of tools, Stop, or an error such as the stream ending before Ollama said it was done.

use super::{Conv, Diff, Item, PermOption, Permission, Stop, Turn};
use crate::mcp;
use crate::vault::Vault;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Tool calls one question may make before the agent must answer.
pub(crate) const MAX_ROUNDS: usize = 12;
/// Tool results longer than this are cut (local models have small contexts).
const MAX_TOOL_TEXT: usize = 12_000;
/// Seconds without a word from Ollama before a turn is given up, by default: long enough to
/// load a large model and read a long prompt.
pub(crate) const IDLE_TIMEOUT: u64 = 300;

fn http(wait: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(5)))
        // A thread waiting for an answer that never comes ends in the end.
        .timeout_recv_response(Some(Duration::from_secs(wait + 30)))
        .build()
        .into()
}

pub(crate) fn base(url: &str) -> Result<String, String> {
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
    let mut resp = http(30)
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
    tools_from(mcp::tools(), writes)
}

/// The same from a list of MCP tools (all of Ox's, or a notes-only conversation's).
fn tools_from(list: Vec<Value>, writes: bool) -> Vec<Value> {
    list.into_iter()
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

fn system_prompt(
    v: &Vault,
    allow_writes: bool,
    context: &str,
    scope: Option<&mcp::Scope>,
) -> String {
    let today = Vault::today().format("%A %Y-%m-%d");
    if let Some(scope) = scope {
        return scoped_prompt(v, allow_writes, context, scope, &today.to_string());
    }
    let mut s = format!(
        "You are a helpful assistant inside Ox, the user's notes editor. Today is {today}. The vault is called \"{}\".\n\n{}\n\n\
         Use the tools to look things up in the notes rather than guessing, and say which notes you used. \
         Answer in Markdown; link notes as [[Note name]]. Be concise.",
        v.name(),
        mcp::INSTRUCTIONS
    );
    if !allow_writes {
        s.push_str(" You can read notes but not change them; if asked to, explain that changing notes is turned off in the agent's settings.");
    }
    if !context.trim().is_empty() {
        s.push_str("\n\nWhat the user has open right now:\n");
        s.push_str(context.trim());
    }
    s
}

/// A notes-only conversation's system prompt (P21): what the agent may reach, the notes' text
/// as they are now, and the open note when it is one of them. Not the vault's name.
fn scoped_prompt(
    v: &Vault,
    allow_writes: bool,
    context: &str,
    scope: &mcp::Scope,
    today: &str,
) -> String {
    let mut s = format!(
        "You are a helpful assistant inside Ox, the user's notes editor. Today is {today}.\n\n{}\n\n\
         Answer from these notes, and say which ones you used. Answer in Markdown; link notes as [[Note name]]. Be concise.",
        mcp::SCOPED_INSTRUCTIONS
    );
    if !allow_writes {
        s.push_str(" You can read these notes but not change them; if asked to, explain that changing notes is turned off in the agent's settings.");
    }
    if scope.notes.is_empty() {
        s.push_str("\n\nThere are no notes in this conversation yet.");
    } else {
        s.push_str("\n\nThe notes in this conversation:");
        for n in &scope.notes {
            s.push_str("\n\n");
            s.push_str(&super::note_for_agent(v, n, super::NOTE_TEXT_OLLAMA).1);
        }
    }
    if !context.trim().is_empty() {
        s.push_str("\n\nWhat the user has open right now:\n");
        s.push_str(context.trim());
    }
    s
}

/// What the reading thread passes on.
enum Chunk {
    Line(String),
    /// Ollama answered with an error status.
    Status(String),
    /// Connecting or reading failed.
    Failed(String),
    /// The stream ended.
    End,
}

/// Send the request and read the answer on a thread of its own.
fn stream(url: String, body: String, wait: u64) -> mpsc::Receiver<Chunk> {
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("ox-agent-ollama".into())
        .spawn(move || {
            let mut resp = match http(wait)
                .post(&url)
                .header("Content-Type", "application/json")
                .send(body.as_str())
            {
                Ok(r) => r,
                Err(e) => {
                    let _ = tx.send(Chunk::Failed(format!("Ollama is not reachable: {e}")));
                    return;
                }
            };
            if resp.status().as_u16() >= 400 {
                let text = resp.body_mut().read_to_string().unwrap_or_default();
                let _ = tx.send(Chunk::Status(error_text(&text)));
                return;
            }
            let reader = BufReader::new(resp.into_body().into_reader());
            for line in reader.lines() {
                match line {
                    // Nobody listens any more (Stop): dropping the answer closes the connection,
                    // which stops Ollama.
                    Ok(l) => {
                        if tx.send(Chunk::Line(l)).is_err() {
                            return;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Chunk::Failed(format!("Ollama's answer broke off: {e}")));
                        return;
                    }
                }
            }
            let _ = tx.send(Chunk::End);
        });
    if let Err(e) = spawned {
        let (tx2, rx2) = mpsc::channel();
        let _ = tx2.send(Chunk::Failed(e.to_string()));
        return rx2;
    }
    rx
}

pub(crate) const CUT: &str = "Ollama stopped in the middle of the answer, before saying it was done. The model may have crashed or run out of memory; Ollama's log says why.";

/// One question: ask the model, run the tools it calls, and repeat until it answers.
pub(crate) fn run(
    c: &Conv,
    turn: &Turn,
    context: &str,
    set: &super::OllamaSettings,
) -> Result<Stop, String> {
    let url = format!("{}/api/chat", base(&set.url)?);
    if set.model.trim().is_empty() {
        return Err("Choose a model in the agent's menu (Ollama must be running).".into());
    }
    let wait = if set.idle_timeout == 0 {
        IDLE_TIMEOUT
    } else {
        set.idle_timeout
    };
    let mut tools = match c.read(|s| s.notes_only()) {
        true => tools_from(mcp::scoped_tools(), set.allow_writes),
        false => tools(set.allow_writes),
    };
    let mut warned_full = false;
    let mut round = 0;
    while round < MAX_ROUNDS {
        if turn.cancelled() {
            return Ok(Stop::cancelled());
        }
        // Again each round: a notes-only conversation's notes change as the agent writes them.
        let scope = c.read(|s| s.scope());
        let system = json!({ "role": "system", "content": system_prompt(&c.v, set.allow_writes, context, scope.as_ref()) });
        let mut options = json!({});
        if let Some(t) = set.temperature {
            options["temperature"] = json!(t);
        }
        if set.num_ctx > 0 {
            options["num_ctx"] = json!(set.num_ctx);
        }
        let mut messages = vec![system.clone()];
        messages.extend(c.read(|s| s.llm.clone()));
        let mut body =
            json!({ "model": set.model, "messages": messages, "stream": true, "options": options });
        if !tools.is_empty() {
            body["tools"] = json!(tools);
        }
        c.status("waiting", "");
        let rx = stream(url.clone(), body.to_string(), wait);
        let mut content = String::new();
        let mut thinking = String::new();
        let mut calls: Vec<Value> = vec![];
        let mut item: Option<usize> = None;
        let mut last = Instant::now();
        let mut done: Option<Value> = None;
        let mut cancelled = false;
        let mut retry = false;
        loop {
            let chunk = match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(ch) => ch,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if turn.cancelled() {
                        cancelled = true;
                        break;
                    }
                    if last.elapsed() > Duration::from_secs(wait) {
                        return Err(format!(
                            "No word from Ollama for {wait} seconds, so the answer was given up. It may be loading a large model or be stuck: try again, or raise the time limit in the agent's options."
                        ));
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => Chunk::End,
            };
            last = Instant::now();
            match chunk {
                Chunk::Status(err) => {
                    // Models without tool support still answer plainly.
                    if err.contains("does not support tools") && !tools.is_empty() {
                        tools.clear();
                        c.notice(format!(
                            "{} cannot use tools, so it answers without looking at your notes.",
                            set.model
                        ));
                        retry = true;
                        break;
                    }
                    return Err(format!("Ollama: {err}"));
                }
                Chunk::Failed(e) => {
                    if content.is_empty() && thinking.is_empty() {
                        return Err(format!("{e} (at {})", set.url.trim().trim_end_matches('/')));
                    }
                    return Err(format!("{e}. {CUT}"));
                }
                Chunk::End => {
                    if done.is_none() {
                        save(c, &content, &thinking, &calls);
                        return Err(CUT.into());
                    }
                    break;
                }
                Chunk::Line(line) => {
                    if line.trim().is_empty() {
                        continue;
                    }
                    let chunk: Value = serde_json::from_str(&line)
                        .map_err(|e| format!("Ollama sent {line:?}: {e}"))?;
                    if let Some(e) = chunk["error"].as_str() {
                        save(c, &content, &thinking, &calls);
                        return Err(format!("Ollama: {e}"));
                    }
                    let m = &chunk["message"];
                    if let Some(t) = m["thinking"].as_str().filter(|t| !t.is_empty()) {
                        let i = *item.get_or_insert_with(|| c.push(Item::new("assistant", "")));
                        thinking.push_str(t);
                        c.thinking(i, t);
                        c.status("thinking", "");
                    }
                    if let Some(t) = m["content"].as_str().filter(|t| !t.is_empty()) {
                        let i = *item.get_or_insert_with(|| c.push(Item::new("assistant", "")));
                        content.push_str(t);
                        c.delta(i, t);
                        c.status("writing", "");
                    }
                    if let Some(tc) = m["tool_calls"].as_array() {
                        calls.extend(tc.iter().cloned());
                    }
                    if chunk["done"].as_bool() == Some(true) {
                        done = Some(chunk);
                        break;
                    }
                }
            }
        }
        if retry {
            continue;
        }
        save(c, &content, &thinking, &calls);
        if cancelled {
            return Ok(Stop::cancelled());
        }
        let done = done.unwrap_or_default();
        // How full the context window is.
        let used = done["prompt_eval_count"].as_u64().unwrap_or(0)
            + done["eval_count"].as_u64().unwrap_or(0);
        if used > 0 {
            let size = set.num_ctx as u64;
            c.with(|s| {
                s.usage = Some(if size > 0 {
                    json!({ "used": used, "size": size })
                } else {
                    json!({ "used": used })
                })
            });
            if size > 0 && used * 10 >= size * 9 && !warned_full {
                warned_full = true;
                c.notice(format!(
                    "This conversation uses {} of the {size} tokens in the model's context window, and Ollama drops the start of what no longer fits. Start a new conversation, or raise **Context window** in the agent's options.",
                    used.min(size)
                ));
            }
        }
        if done["done_reason"].as_str() == Some("length") {
            return Ok(Stop::new(
                "max_tokens",
                if set.num_ctx > 0 {
                    format!(
                        "The answer was cut off: it reached the end of the context window ({} tokens). Raise **Context window** in the agent's options, or start a new conversation.",
                        set.num_ctx
                    )
                } else {
                    "The answer was cut off: it reached the end of the model's context window. Set **Context window** in the agent's options, or start a new conversation.".into()
                },
            ));
        }
        if calls.is_empty() {
            if content.trim().is_empty() {
                return Ok(Stop::new(
                    "end_turn",
                    if thinking.is_empty() {
                        "The model gave no answer. Ask again, or try another model."
                    } else {
                        "The model finished thinking without writing an answer. Ask again, or try another model."
                    },
                ));
            }
            return Ok(Stop::end());
        }
        for (k, call) in calls.iter().enumerate() {
            if turn.cancelled() {
                return Ok(Stop::cancelled());
            }
            let name = call["function"]["name"].as_str().unwrap_or("").to_string();
            let mut args = call["function"]["arguments"].clone();
            // Some models send the arguments as a JSON string.
            if let Some(s) = args.as_str() {
                args = serde_json::from_str(s).unwrap_or(json!({}));
            }
            if args.is_null() {
                args = json!({});
            }
            let i = c.push(Item {
                kind: "tool".into(),
                id: format!("t{round}-{k}"),
                name: name.clone(),
                args: args.clone(),
                status: "in_progress".into(),
                ..Default::default()
            });
            c.status("tool", &name);
            let (text, ok) = run_tool(c, turn, set, &name, &args);
            let shown: String = text.chars().take(MAX_TOOL_TEXT).collect();
            let shown = if shown.len() < text.len() {
                format!("{shown}\n… (cut)")
            } else {
                shown
            };
            c.set(i, |it| {
                it.status = if ok { "completed" } else { "failed" }.into();
                it.result = shown.chars().take(2000).collect();
            });
            c.with(|s| {
                s.llm
                    .push(json!({ "role": "tool", "tool_name": name, "content": shown }))
            });
        }
        round += 1;
    }
    Ok(Stop::new(
        "max_turn_requests",
        format!(
            "The agent used {MAX_ROUNDS} rounds of tools without answering. Ask it to go on, or narrow the question."
        ),
    ))
}

/// Keep what the model said this round in the messages it is sent next.
fn save(c: &Conv, content: &str, thinking: &str, calls: &[Value]) {
    if content.is_empty() && thinking.is_empty() && calls.is_empty() {
        return;
    }
    let mut msg = json!({ "role": "assistant", "content": content });
    if !thinking.is_empty() {
        msg["thinking"] = json!(thinking);
    }
    if !calls.is_empty() {
        msg["tool_calls"] = json!(calls);
    }
    c.with(|s| s.llm.push(msg));
}

/// What `write_note` would change, to show before it does.
fn write_diffs(v: &Vault, args: &Value) -> Vec<Diff> {
    let Some(path) = args["path"].as_str() else {
        return vec![];
    };
    let path = path.trim_start_matches("./").trim_start_matches('/');
    let content = args["content"].as_str().unwrap_or("").to_string();
    let old = v.read(path).ok().map(|r| r.content);
    let new = match (args["mode"].as_str().unwrap_or("create"), &old) {
        ("append", Some(o)) => {
            let mut t = o.clone();
            if !t.is_empty() && !t.ends_with('\n') {
                t.push('\n');
            }
            t.push_str(&content);
            if !t.ends_with('\n') {
                t.push('\n');
            }
            t
        }
        _ => content,
    };
    vec![Diff {
        path: path.to_string(),
        old,
        new,
    }]
}

pub(crate) fn builtin_options() -> Vec<PermOption> {
    vec![
        PermOption {
            id: "allow_once".into(),
            name: "Allow".into(),
            kind: "allow_once".into(),
        },
        PermOption {
            id: "allow_always".into(),
            name: "Allow for this conversation".into(),
            kind: "allow_always".into(),
        },
        PermOption {
            id: "reject_once".into(),
            name: "Don't allow".into(),
            kind: "reject_once".into(),
        },
    ]
}

fn run_tool(
    c: &Conv,
    turn: &Turn,
    set: &super::OllamaSettings,
    name: &str,
    args: &Value,
) -> (String, bool) {
    let scope = c.read(|s| s.scope());
    let offered = match &scope {
        Some(_) => mcp::SCOPED_TOOLS.contains(&name),
        None => mcp::tools().iter().any(|t| t["name"] == name),
    };
    if !offered {
        return (format!("There is no tool called {name}."), false);
    }
    if !read_only(name) && name != "open_note" {
        if !set.allow_writes {
            return (
                "Changing notes is turned off in the agent's settings.".into(),
                false,
            );
        }
        if !c.read(|s| s.always.contains(name)) {
            let diffs = if name == "write_note" {
                write_diffs(&c.v, args)
            } else {
                vec![]
            };
            let p = Permission {
                title: if name == "write_note" {
                    "The agent wants to change a note".into()
                } else {
                    format!("The agent wants to use {name}")
                },
                tool: name.into(),
                text: if diffs.is_empty() {
                    serde_json::to_string_pretty(args).unwrap_or_default()
                } else {
                    String::new()
                },
                diffs,
                options: builtin_options(),
                ..Default::default()
            };
            match c.ask(turn, p).as_deref() {
                Some("allow_once") => {}
                Some("allow_always") => {
                    c.with(|s| s.always.insert(name.to_string()));
                }
                _ => return ("The user declined this change.".into(), false),
            }
        }
    }
    // The scope as it is now: a note added in the panel during the turn counts.
    let scope = c.read(|s| s.scope());
    match mcp::call_tool_text_scoped(&c.v, name, args, &set.model, scope.as_ref()) {
        Ok(t) => (t, true),
        Err(e) => (e, false),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use parking_lot::Mutex;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    /// What the pretend Ollama does with a request.
    pub enum Answer {
        /// Send this stream, then close.
        Send(String),
        /// Read the request and say nothing, for this long.
        Silent(Duration),
        /// Send these pieces of one stream, a pause before each.
        Drip(Vec<String>, Duration),
    }

    /// A pretend Ollama: answers each /api/chat with the next canned NDJSON stream.
    pub fn fake_ollama(answers: Vec<Answer>) -> (String, Arc<Mutex<Vec<Value>>>) {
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
                match answer {
                    Answer::Send(answer) => {
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                            answer.len()
                        );
                        let _ = s.write_all(resp.as_bytes());
                    }
                    Answer::Silent(d) => std::thread::sleep(d),
                    Answer::Drip(pieces, pause) => {
                        let len: usize = pieces.iter().map(String::len).sum();
                        let head = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
                        );
                        let _ = s.write_all(head.as_bytes());
                        for p in pieces {
                            std::thread::sleep(pause);
                            if s.write_all(p.as_bytes()).and_then(|_| s.flush()).is_err() {
                                break;
                            }
                        }
                    }
                }
            }
        });
        (format!("http://{addr}"), seen)
    }

    pub fn send(s: &str) -> Answer {
        Answer::Send(s.to_string())
    }
}
