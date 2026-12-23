//! Harnesses over the Agent Client Protocol (P18): Hermes, Claude Code (through its
//! adapter), OpenCode or any agent that speaks ACP, run as a program on this computer in the
//! vault's folder, talking JSON-RPC 2.0 a line at a time on its standard input and output.
//!
//! Ox is the client. It starts the program (`initialize`), opens a session for each
//! conversation with Ox's own MCP server in it (`session/new`, `ox mcp --vault`), sends
//! questions (`session/prompt`), and draws what comes back (`session/update`): answer text,
//! thinking, tool calls with their diffs, plans, options and context use. The agent asks Ox
//! for permission (`session/request_permission`, the same modal as Ox's own agent) and to read
//! and write files (`fs/*`): a write inside the vault goes through the vault's save path,
//! checked against what the agent read, and is recorded as the agent's change.
//!
//! One process per harness serves all its conversations on the vault. A conversation from an
//! earlier run goes on with `session/resume`, or `session/load` (whose replay Ox skips, having
//! its own copy), where the harness offers them.
//!
//! Notes-only conversations (P21) have a second process per harness, in a sandbox that hides
//! the vault (`sandbox.rs`). Each works in a folder of its own, gets an `ox mcp` that reaches
//! only its notes (a token of its own, in its environment), and has Ox's file access only in
//! its folder. Their notes' text goes with the question.

use super::presets::{self, AgentCfg};
use super::{
    AUTH, AgentOption, Choice, Conv, Diff, Item, PermOption, Permission, Session, Stop, Turn,
};
use crate::index::{FileKind, hash_bytes};
use crate::vault::{Error as VaultError, Vault, is_hidden};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak, mpsc};
use std::time::{Duration, Instant};

/// The protocol version Ox speaks.
pub(crate) const PROTOCOL: u64 = 1;
/// Lines of a harness's error output kept, to say why it stopped.
const STDERR_LINES: usize = 40;
/// Starting a harness and opening a session (npx may first download the adapter).
const START_TIMEOUT: Duration = Duration::from_secs(120);
/// Changing an option.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// After Stop, how long the harness has to end its turn before Ox stops waiting.
const CANCEL_GRACE: Duration = Duration::from_secs(15);

/// A JSON-RPC error.
#[derive(Debug, Clone)]
pub(crate) struct RpcErr {
    pub code: i64,
    pub message: String,
}

impl RpcErr {
    fn msg(m: impl Into<String>) -> RpcErr {
        RpcErr {
            code: -32603,
            message: m.into(),
        }
    }
    fn from_json(e: &Value) -> RpcErr {
        let mut message = e["message"].as_str().unwrap_or("error").to_string();
        if let Some(d) = e.get("data").filter(|d| !d.is_null()) {
            let d = d
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| d.to_string());
            if !d.is_empty() && !message.contains(&d) {
                message = format!("{message}: {d}");
            }
        }
        RpcErr {
            code: e["code"].as_i64().unwrap_or(-32603),
            message,
        }
    }
}

/// Where a harness's process is kept, once started.
type Slot = Arc<Mutex<Option<Arc<Client>>>>;

/// The harnesses started, one slot each, so starting one does not hold up the others.
#[derive(Default)]
pub(crate) struct Clients {
    slots: Mutex<HashMap<String, Slot>>,
}

impl Clients {
    fn slot(&self, agent: &str) -> Slot {
        self.slots
            .lock()
            .entry(agent.to_string())
            .or_default()
            .clone()
    }

    /// The harness's process, if it is running and not being started.
    fn running(&self, agent: &str) -> Option<Arc<Client>> {
        let slot = self.slots.lock().get(agent)?.clone();
        let g = slot.try_lock()?;
        g.as_ref().filter(|c| c.alive()).cloned()
    }

    pub(crate) fn shutdown(&self) {
        let slots: Vec<_> = self.slots.lock().drain().map(|(_, s)| s).collect();
        for s in slots {
            if let Some(c) = s.lock().take() {
                c.kill();
            }
        }
    }
}

/// A harness's process.
pub(crate) struct Client {
    cfg: AgentCfg,
    /// In the sandbox, for notes-only conversations.
    notes: bool,
    child: Mutex<Option<Child>>,
    stdin: Mutex<Option<ChildStdin>>,
    next: AtomicU64,
    pending: Mutex<HashMap<u64, mpsc::Sender<Result<Value, RpcErr>>>>,
    /// The conversations it holds, by its session ID.
    sessions: Mutex<HashMap<String, Weak<Mutex<Session>>>>,
    vault: Weak<Vault>,
    stderr: Mutex<VecDeque<String>>,
    alive: AtomicBool,
    /// Why it stopped, once it has.
    exit: Mutex<String>,
    /// Its answer to `initialize`.
    init: Mutex<Value>,
}

impl Client {
    fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    fn name(&self) -> &str {
        &self.cfg.name
    }

    fn stderr_tail(&self, lines: usize) -> String {
        let e = self.stderr.lock();
        let skip = e.len().saturating_sub(lines);
        e.iter().skip(skip).cloned().collect::<Vec<_>>().join("\n")
    }

    fn exit_text(&self) -> String {
        let e = self.exit.lock().clone();
        if e.is_empty() {
            format!("{} stopped.", self.name())
        } else {
            e
        }
    }

    fn send(&self, msg: &Value) -> Result<(), String> {
        let mut line = serde_json::to_string(msg).map_err(|e| e.to_string())?;
        line.push('\n');
        let mut g = self.stdin.lock();
        let Some(w) = g.as_mut() else {
            return Err(self.exit_text());
        };
        w.write_all(line.as_bytes())
            .and_then(|_| w.flush())
            .map_err(|_| self.exit_text())
    }

    fn notify(&self, method: &str, params: Value) {
        let _ = self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// Call a method and wait for the answer: up to `timeout`, or, with a turn, until the
    /// turn is stopped and a grace period has passed.
    fn call(
        &self,
        method: &str,
        params: Value,
        timeout: Option<Duration>,
        turn: Option<&Turn>,
    ) -> Result<Value, RpcErr> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        self.pending.lock().insert(id, tx);
        if let Err(e) =
            self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
        {
            self.pending.lock().remove(&id);
            return Err(RpcErr::msg(e));
        }
        let start = Instant::now();
        let mut stopped: Option<Instant> = None;
        loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(r) => return r,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if let Some(t) = turn
                        && t.cancelled()
                        && stopped.get_or_insert_with(Instant::now).elapsed() > CANCEL_GRACE
                    {
                        self.pending.lock().remove(&id);
                        return Err(RpcErr {
                            code: 0,
                            message: "cancelled".into(),
                        });
                    }
                    if let Some(d) = timeout
                        && start.elapsed() > d
                    {
                        self.pending.lock().remove(&id);
                        return Err(RpcErr::msg(format!(
                            "{} did not answer {method} within {} seconds.",
                            self.name(),
                            d.as_secs()
                        )));
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(RpcErr::msg(self.exit_text()));
                }
            }
        }
    }

    fn conv(&self, session: &str) -> Option<Conv> {
        let s = self.sessions.lock().get(session)?.upgrade()?;
        Some(Conv {
            v: self.vault.upgrade()?,
            s,
        })
    }

    fn register(&self, session: &str, c: &Conv) {
        self.sessions
            .lock()
            .insert(session.to_string(), Arc::downgrade(&c.s));
    }

    fn kill(&self) {
        // Closing its input lets a harness end by itself (and its own children with it).
        *self.stdin.lock() = None;
        let Some(mut ch) = self.child.lock().take() else {
            return;
        };
        for _ in 0..10 {
            if let Ok(Some(_)) = ch.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = ch.kill();
        let _ = ch.wait();
    }

    /// A request from the harness.
    fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Result<Value, RpcErr> {
        let session = p["sessionId"].as_str().unwrap_or("");
        let Some(c) = self.conv(session) else {
            return Err(RpcErr::msg(format!("Ox has no session {session:?}")));
        };
        // A sandboxed process holds notes-only conversations only, and the other process none.
        if c.read(|s| s.notes_only()) != self.notes {
            return Err(RpcErr::msg(format!("Ox has no session {session:?}")));
        }
        match method {
            "session/request_permission" => Ok(self.permission(&c, p)),
            "fs/read_text_file" => read_file(&c, p),
            "fs/write_text_file" => write_file(&c, &self.cfg, p),
            _ => Err(RpcErr {
                code: -32601,
                message: format!("Ox does not offer {method}"),
            }),
        }
    }

    fn permission(&self, c: &Conv, p: &Value) -> Value {
        let tc = &p["toolCall"];
        // The call itself may come only with the request.
        if tc["toolCallId"].is_string() {
            tool_call(c, tc, self.name());
        }
        let mut diffs = diffs_of(&tc["content"]);
        in_vault_paths(&c.v, &mut diffs);
        let options: Vec<PermOption> = p["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| {
                Some(PermOption {
                    id: o["optionId"].as_str()?.to_string(),
                    name: o["name"].as_str().unwrap_or("").to_string(),
                    kind: o["kind"].as_str().unwrap_or("").to_string(),
                })
            })
            .collect();
        let title = tc["title"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(|t| format!("{} asks: {t}", self.name()))
            .unwrap_or_else(|| format!("{} asks to go on", self.name()));
        let text = if diffs.is_empty() {
            let mut t = text_of(&tc["content"]);
            if t.is_empty() && !tc["rawInput"].is_null() {
                t = serde_json::to_string_pretty(&tc["rawInput"]).unwrap_or_default();
            }
            t
        } else {
            String::new()
        };
        let turn = c
            .read(|s| s.turn.clone())
            .unwrap_or_else(|| Arc::new(Turn::new()));
        let answer = c.ask(
            &turn,
            Permission {
                title,
                tool: tc["kind"].as_str().unwrap_or("").to_string(),
                diffs,
                text,
                options,
                ..Default::default()
            },
        );
        match answer {
            Some(id) => json!({ "outcome": { "outcome": "selected", "optionId": id } }),
            None => json!({ "outcome": { "outcome": "cancelled" } }),
        }
    }
}

/// The slot of a harness's process: one for conversations on the vault, one for notes-only ones.
fn key(agent: &str, notes: bool) -> String {
    if notes {
        format!("{agent}#notes")
    } else {
        agent.to_string()
    }
}

/// Start a harness: its process, the threads that read it, and `initialize`. For notes-only
/// conversations, in the sandbox, starting in the folder that holds their folders.
fn start(v: &Arc<Vault>, cfg: &AgentCfg, notes: bool) -> Result<Arc<Client>, String> {
    let mut cmd = if notes {
        let (bwrap, args) = super::sandbox::wrap(v, cfg)?;
        let home = super::sandbox::home(v);
        let mut cmd = Command::new(bwrap);
        cmd.args(args)
            .current_dir(&home)
            .env("PWD", &home)
            .env_remove("OX_VAULT");
        cmd
    } else {
        let mut cmd = Command::new(&cfg.command);
        cmd.args(&cfg.args).current_dir(v.root());
        cmd
    };
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // The usual folders on PATH too, for a harness that starts node or python by name.
    if let Ok(p) = std::env::join_paths(presets::search_path()) {
        cmd.env("PATH", p);
    }
    for (k, val) in &cfg.env {
        cmd.env(k, val);
    }
    let mut child = cmd.spawn().map_err(|e| {
        format!(
            "Could not start {} ({}): {e}",
            cfg.name,
            cfg.command.display()
        )
    })?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take().ok_or("no output")?;
    let stderr = child.stderr.take().ok_or("no error output")?;
    let c = Arc::new(Client {
        cfg: cfg.clone(),
        notes,
        child: Mutex::new(Some(child)),
        stdin: Mutex::new(stdin),
        next: AtomicU64::new(1),
        pending: Mutex::new(HashMap::new()),
        sessions: Mutex::new(HashMap::new()),
        vault: Arc::downgrade(v),
        stderr: Mutex::new(VecDeque::new()),
        alive: AtomicBool::new(true),
        exit: Mutex::new(String::new()),
        init: Mutex::new(Value::Null),
    });
    let c2 = c.clone();
    std::thread::Builder::new()
        .name(format!("ox-acp-err-{}", cfg.id))
        .spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let Ok(line) = line else { break };
                let mut e = c2.stderr.lock();
                if e.len() == STDERR_LINES {
                    e.pop_front();
                }
                e.push_back(line);
            }
        })
        .map_err(|e| e.to_string())?;
    let c3 = c.clone();
    std::thread::Builder::new()
        .name(format!("ox-acp-{}", cfg.id))
        .spawn(move || read_loop(c3, stdout))
        .map_err(|e| e.to_string())?;
    let init = c
        .call(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL,
                "clientCapabilities": {
                    "fs": { "readTextFile": true, "writeTextFile": true },
                    "terminal": false,
                },
                "clientInfo": { "name": "ox", "title": "Ox", "version": env!("CARGO_PKG_VERSION") },
            }),
            Some(START_TIMEOUT),
            None,
        )
        .map_err(|e| {
            c.kill();
            format!("{} did not start: {}", cfg.name, e.message)
        })?;
    *c.init.lock() = init;
    Ok(c)
}

/// Read the harness's messages until it stops.
fn read_loop(c: Arc<Client>, out: std::process::ChildStdout) {
    for line in BufReader::new(out).lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            // Not a message: kept with the error output, which says what went wrong.
            let mut e = c.stderr.lock();
            if e.len() == STDERR_LINES {
                e.pop_front();
            }
            e.push_back(line.chars().take(500).collect());
            continue;
        };
        let method = msg.get("method").and_then(Value::as_str);
        match (method, msg.get("id").filter(|i| !i.is_null())) {
            (None, Some(id)) => {
                let Some(id) = id.as_u64() else { continue };
                if let Some(tx) = c.pending.lock().remove(&id) {
                    let r = match msg.get("error") {
                        Some(e) => Err(RpcErr::from_json(e)),
                        None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                    };
                    let _ = tx.send(r);
                }
            }
            (Some(m), Some(id)) => {
                let (c2, m, id, p) = (c.clone(), m.to_string(), id.clone(), msg["params"].clone());
                let _ = std::thread::Builder::new()
                    .name("ox-acp-request".into())
                    .spawn(move || {
                        let reply = match c2.handle(&m, &p) {
                            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
                            Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": e.code, "message": e.message } }),
                        };
                        let _ = c2.send(&reply);
                    });
            }
            (Some("session/update"), None) => {
                let p = &msg["params"];
                if let Some(conv) = p["sessionId"].as_str().and_then(|s| c.conv(s)) {
                    update(&conv, &p["update"], c.name());
                }
            }
            _ => {}
        }
    }
    // It stopped.
    c.alive.store(false, Ordering::SeqCst);
    *c.stdin.lock() = None;
    let mut status = None;
    if let Some(ch) = c.child.lock().as_mut() {
        for _ in 0..20 {
            if let Ok(Some(s)) = ch.try_wait() {
                status = Some(s);
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let tail = c.stderr_tail(12);
    let why = format!(
        "{} stopped{}.{}",
        c.name(),
        status.map(|s| format!(" ({s})")).unwrap_or_default(),
        if tail.is_empty() {
            String::new()
        } else {
            format!(" What it said last:\n\n```text\n{tail}\n```")
        }
    );
    *c.exit.lock() = why.clone();
    for (_, tx) in c.pending.lock().drain() {
        let _ = tx.send(Err(RpcErr::msg(why.clone())));
    }
    for (_, s) in c.sessions.lock().drain() {
        if let Some(s) = s.upgrade() {
            s.lock().acp_live = false;
        }
    }
}

/// The harness for this agent, started if it is not running (or if its command changed): the
/// sandboxed one for notes-only conversations, with `notes`.
fn client(v: &Arc<Vault>, cfg: &AgentCfg, notes: bool) -> Result<Arc<Client>, String> {
    let slot = v.agents.clients.slot(&key(&cfg.id, notes));
    let mut g = slot.lock();
    if let Some(c) = g.as_ref() {
        if c.alive() && c.cfg == *cfg {
            return Ok(c.clone());
        }
        c.kill();
    }
    let c = start(v, cfg, notes)?;
    *g = Some(c.clone());
    Ok(c)
}

/// The MCP servers a conversation's session gets: Ox's, for the whole vault, or for a
/// notes-only conversation an `ox mcp` that knows neither the vault's path nor its token, only
/// the running Ox's address and the conversation's own token.
fn mcp_servers(c: &Conv) -> Result<Value, String> {
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "ox".into());
    let (notes, token) = c.read(|s| (s.notes_only(), s.scope_token.clone()));
    if !notes {
        let root = c.v.root().to_string_lossy().into_owned();
        return Ok(
            json!([{ "name": "ox", "command": exe, "args": ["mcp", "--vault", root], "env": [] }]),
        );
    }
    let url = c.v.mcp_url().ok_or(
        "Ox's MCP server is not running, so the agent could not be given its notes' tools.",
    )?;
    Ok(
        json!([{ "name": "ox", "command": exe, "args": ["mcp"], "env": [
        { "name": crate::mcp::SCOPE_URL_ENV, "value": url },
        { "name": crate::mcp::SCOPE_TOKEN_ENV, "value": token },
    ] }]),
    )
}

/// The folder a conversation's session works in: the vault, or a notes-only conversation's own.
fn cwd(c: &Conv) -> Result<PathBuf, String> {
    let (notes, id) = c.read(|s| (s.notes_only(), s.id.clone()));
    if notes {
        super::sandbox::folder(&c.v, &id)
    } else {
        Ok(c.v.root().to_path_buf())
    }
}

/// What to say when a harness will not open a session.
fn start_error(c: &Client, e: RpcErr) -> String {
    let init = c.init.lock().clone();
    let methods: Vec<String> = init["authMethods"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            let name = m["name"].as_str().unwrap_or("");
            match m["description"].as_str().filter(|d| !d.is_empty()) {
                Some(d) => format!("{name}: {d}"),
                None => name.to_string(),
            }
        })
        .filter(|s| !s.is_empty())
        .collect();
    let auth = e.code == -32000
        || e.message.to_lowercase().contains("auth")
        || e.message.to_lowercase().contains("log in")
        || e.message.to_lowercase().contains("login");
    if auth {
        let how = if methods.is_empty() {
            String::new()
        } else {
            format!(" ({})", methods.join("; "))
        };
        return format!(
            "{AUTH}{} needs you to sign in first{how}. Sign in from a terminal, then start a new conversation.\n\n{}",
            c.name(),
            e.message
        );
    }
    let tail = c.stderr_tail(8);
    if tail.is_empty() {
        format!("{} could not start a session: {}", c.name(), e.message)
    } else {
        format!(
            "{} could not start a session: {}\n\n```text\n{tail}\n```",
            c.name(),
            e.message
        )
    }
}

/// The harness and the conversation's session in it, opening (or reopening) it if need be.
pub(super) fn ensure(c: &Conv) -> Result<(Arc<Client>, String), String> {
    let start_lock = c.read(|s| s.start.clone());
    let _g = start_lock.lock();
    let agent = c.read(|s| s.agent.clone());
    let cfg = presets::find(&c.v, &agent)
        .ok_or_else(|| format!("{agent} was not found on this computer."))?;
    let notes = c.read(|s| s.notes_only());
    if let Some(cl) = c.v.agents.clients.running(&key(&cfg.id, notes))
        && c.read(|s| s.acp_live)
        && cl.cfg == cfg
    {
        let sid = c.read(|s| s.acp_session.clone());
        return Ok((cl, sid));
    }
    let running = c.read(|s| s.running());
    if !running {
        c.with(|s| {
            s.status = Some(super::Status {
                phase: "starting".into(),
                tool: String::new(),
                since: super::now_ms(),
            })
        });
    } else {
        c.status("starting", "");
    }
    let r = open_session(c, &cfg);
    if !running {
        c.with(|s| s.status = None);
    }
    r
}

fn open_session(c: &Conv, cfg: &AgentCfg) -> Result<(Arc<Client>, String), String> {
    let cl = client(&c.v, cfg, c.read(|s| s.notes_only()))?;
    let old = c.read(|s| s.acp_session.clone());
    let sid = if old.is_empty() {
        let r = cl
            .call(
                "session/new",
                json!({ "cwd": cwd(c)?, "mcpServers": mcp_servers(c)? }),
                Some(START_TIMEOUT),
                None,
            )
            .map_err(|e| start_error(&cl, e))?;
        let sid = r["sessionId"]
            .as_str()
            .ok_or_else(|| format!("{} opened a session without an ID.", cfg.name))?
            .to_string();
        cl.register(&sid, c);
        apply_options(c, options_from(&r));
        c.with(|s| {
            s.acp_session = sid.clone();
            s.acp_live = true;
        });
        c.meta("acp_session", &sid);
        // The model chosen last time with this agent.
        if let Some(m) = remembered_model(&c.v, &cfg.id)
            && let Some(o) = c.read(|s| s.options.iter().find(|o| o.category == "model").cloned())
            && o.current != m
            && o.options.iter().any(|ch| ch.value == m)
        {
            let _ = set(c, &cl, &sid, &o, &m);
        }
        sid
    } else {
        reopen(c, &cl, &old)?;
        old
    };
    Ok((cl, sid))
}

/// Go on with a session from an earlier run.
fn reopen(c: &Conv, cl: &Arc<Client>, sid: &str) -> Result<(), String> {
    let caps = cl.init.lock()["agentCapabilities"].clone();
    let params = json!({ "sessionId": sid, "cwd": cwd(c)?, "mcpServers": mcp_servers(c)? });
    cl.register(sid, c);
    // Ox keeps its own transcript, so what the agent replays while it reopens the session is
    // not shown again: `session/load` replays it by design, and some agents (Hermes) replay on
    // `session/resume` too. The replay comes before the answer, in order on one stream.
    let method = if caps["sessionCapabilities"]["resume"].is_object() {
        "session/resume"
    } else if caps["loadSession"].as_bool() == Some(true) {
        "session/load"
    } else {
        ""
    };
    let r = if !method.is_empty() {
        c.with(|s| s.replaying = true);
        let r = cl.call(method, params, Some(START_TIMEOUT), None);
        c.with(|s| s.replaying = false);
        r
    } else {
        let why = format!(
            "{} cannot go on with a conversation from an earlier run. Start a new conversation.",
            cl.name()
        );
        c.with(|s| s.readonly = why.clone());
        return Err(why);
    };
    match r {
        Ok(r) => {
            apply_options(c, options_from(&r));
            c.with(|s| s.acp_live = true);
            Ok(())
        }
        Err(e) => {
            let why = format!(
                "{} could not reopen this conversation ({}). Start a new conversation.",
                cl.name(),
                e.message
            );
            c.with(|s| s.readonly = why.clone());
            Err(why)
        }
    }
}

fn remembered_model(v: &Vault, agent: &str) -> Option<String> {
    v.config()
        .plugins
        .get("agent")?
        .get("models")?
        .get(agent)?
        .as_str()
        .map(str::to_string)
        .filter(|m| !m.is_empty())
}

/// Ask a question and wait for the turn to end.
pub(super) fn prompt(c: &Conv, turn: &Turn, text: &str, context: &str) -> Result<Stop, String> {
    let (cl, sid) = ensure(c)?;
    if turn.cancelled() {
        return Ok(Stop::cancelled());
    }
    c.status("waiting", "");
    let mut blocks = vec![json!({ "type": "text", "text": text })];
    // A notes-only conversation's notes: all of them the first time, then those added or
    // changed (after the question, as the open note is).
    if c.read(|s| s.notes_only()) {
        let notes = super::notes_update(c);
        if !notes.is_empty() {
            blocks.push(json!({ "type": "text", "text": notes }));
        }
    }
    if !context.trim().is_empty() {
        blocks.push(json!({ "type": "text", "text": format!("What I have open in Ox:\n\n{}", context.trim()) }));
    }
    match cl.call(
        "session/prompt",
        json!({ "sessionId": sid, "prompt": blocks }),
        None,
        Some(turn),
    ) {
        Ok(r) => Ok(stop_of(
            &cl.cfg.name,
            r["stopReason"].as_str().unwrap_or("end_turn"),
        )),
        Err(_) if turn.cancelled() => Ok(Stop::cancelled()),
        Err(e) => Err(e.message),
    }
}

fn stop_of(name: &str, reason: &str) -> Stop {
    match reason {
        "max_tokens" => Stop::new(
            reason,
            format!("{name} reached its token limit before finishing the answer."),
        ),
        "max_turn_requests" => Stop::new(
            reason,
            format!("{name} reached its limit of steps for one question. Ask it to go on."),
        ),
        "refusal" => Stop::new(reason, format!("{name} refused to go on.")),
        "cancelled" => Stop::cancelled(),
        _ => Stop::end(),
    }
}

/// Stop: tell the harness.
pub(super) fn cancel(c: &Conv) {
    let (agent, sid, live) = c.read(|s| {
        (
            key(&s.agent, s.notes_only()),
            s.acp_session.clone(),
            s.acp_live,
        )
    });
    if !live || sid.is_empty() {
        return;
    }
    if let Some(cl) = c.v.agents.clients.running(&agent) {
        cl.notify("session/cancel", json!({ "sessionId": sid }));
    }
}

/// A conversation was deleted: the harness need not route to it any more.
pub(super) fn forget(v: &Arc<Vault>, s: &Arc<Mutex<Session>>) {
    let (agent, sid) = {
        let s = s.lock();
        (key(&s.agent, s.notes_only()), s.acp_session.clone())
    };
    if let Some(cl) = v.agents.clients.running(&agent) {
        cl.sessions.lock().remove(&sid);
    }
}

/// A conversation that could not start in the background says why.
pub(super) fn report(c: &Conv, e: String) {
    let mut it = Item::new("error", e.clone());
    if let Some(rest) = e.strip_prefix(AUTH) {
        it.text = rest.to_string();
        it.reason = "auth".into();
    }
    c.push(it);
}

pub(super) fn set_option(c: &Conv, option: &str, value: &str) -> Result<(), String> {
    let (cl, sid) = ensure(c)?;
    let o = c
        .read(|s| {
            s.options
                .iter()
                .find(|o| o.id == option)
                .or_else(|| s.options.iter().find(|o| o.category == option))
                .cloned()
        })
        .ok_or_else(|| format!("{} has no option {option:?}.", cl.name()))?;
    set(c, &cl, &sid, &o, value)
}

fn set(c: &Conv, cl: &Client, sid: &str, o: &AgentOption, value: &str) -> Result<(), String> {
    match o.via.as_str() {
        "mode" => {
            cl.call(
                "session/set_mode",
                json!({ "sessionId": sid, "modeId": value }),
                Some(CALL_TIMEOUT),
                None,
            )
            .map_err(|e| e.message)?;
            set_current(c, &o.id, value);
        }
        "model" => {
            cl.call(
                "session/set_model",
                json!({ "sessionId": sid, "modelId": value }),
                Some(CALL_TIMEOUT),
                None,
            )
            .map_err(|e| e.message)?;
            set_current(c, &o.id, value);
        }
        _ => {
            let r = cl
                .call(
                    "session/set_config_option",
                    json!({ "sessionId": sid, "configId": o.id, "value": value }),
                    Some(CALL_TIMEOUT),
                    None,
                )
                .map_err(|e| e.message)?;
            let opts = options_from(&r);
            if opts.is_empty() {
                set_current(c, &o.id, value);
            } else {
                apply_options(c, opts);
            }
        }
    }
    if o.category == "model" {
        c.meta("model", value);
    }
    Ok(())
}

fn set_current(c: &Conv, id: &str, value: &str) {
    c.with(|s| {
        for o in s.options.iter_mut().filter(|o| o.id == id) {
            o.current = value.to_string();
        }
        sync_model(s);
    });
}

/// The conversation's model is its model option's current value.
fn sync_model(s: &mut Session) {
    if let Some(o) = s.options.iter().find(|o| o.category == "model") {
        s.model = o.current.clone();
    }
}

fn apply_options(c: &Conv, opts: Vec<AgentOption>) {
    if opts.is_empty() {
        return;
    }
    c.with(|s| {
        // Options set another way (`modes`, `models`) stay unless the new list has their kind.
        let mut keep: Vec<AgentOption> = s
            .options
            .iter()
            .filter(|o| o.via != "config" && !opts.iter().any(|n| n.category == o.category))
            .cloned()
            .collect();
        let mut all = opts;
        all.append(&mut keep);
        s.options = all;
        sync_model(s);
    });
}

fn choices(list: &Value, out: &mut Vec<Choice>) {
    for ch in list.as_array().into_iter().flatten() {
        if let Some(group) = ch.get("options") {
            choices(group, out);
        } else if let Some(value) = ch["value"].as_str().or(ch["id"].as_str()) {
            out.push(Choice {
                value: value.into(),
                name: ch["name"].as_str().unwrap_or(value).into(),
            });
        }
    }
}

/// The options in an answer: `configOptions`, else the older `modes` and `models`.
pub(crate) fn options_from(r: &Value) -> Vec<AgentOption> {
    let list = r
        .get("configOptions")
        .or_else(|| r.get("config_options"))
        .and_then(Value::as_array);
    let mut out: Vec<AgentOption> = list
        .into_iter()
        .flatten()
        .filter_map(|o| {
            let id = o["id"].as_str()?.to_string();
            if o["type"].as_str().is_some_and(|t| t != "select") {
                return None;
            }
            let mut opts = vec![];
            choices(&o["options"], &mut opts);
            if opts.is_empty() {
                return None;
            }
            Some(AgentOption {
                name: o["name"].as_str().unwrap_or(&id).into(),
                category: o["category"].as_str().unwrap_or("").into(),
                current: o["currentValue"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| opts[0].value.clone()),
                options: opts,
                via: "config".into(),
                id,
            })
        })
        .collect();
    if !out.iter().any(|o| o.category == "mode")
        && let Some(m) = r.get("modes").filter(|m| m.is_object())
    {
        let options: Vec<Choice> = m["availableModes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| {
                let id = x["id"].as_str()?;
                Some(Choice {
                    value: id.into(),
                    name: x["name"].as_str().unwrap_or(id).into(),
                })
            })
            .collect();
        if !options.is_empty() {
            out.push(AgentOption {
                id: "mode".into(),
                name: "Mode".into(),
                category: "mode".into(),
                current: m["currentModeId"].as_str().unwrap_or("").into(),
                options,
                via: "mode".into(),
            });
        }
    }
    if !out.iter().any(|o| o.category == "model")
        && let Some(m) = r.get("models").filter(|m| m.is_object())
    {
        let options: Vec<Choice> = m["availableModels"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| {
                let id = x["modelId"].as_str()?;
                Some(Choice {
                    value: id.into(),
                    name: x["name"].as_str().unwrap_or(id).into(),
                })
            })
            .collect();
        if !options.is_empty() {
            out.push(AgentOption {
                id: "model".into(),
                name: "Model".into(),
                category: "model".into(),
                current: m["currentModelId"].as_str().unwrap_or("").into(),
                options,
                via: "model".into(),
            });
        }
    }
    out
}

/// A content block as text.
fn block_text(b: &Value) -> String {
    match b["type"].as_str() {
        Some("text") => b["text"].as_str().unwrap_or("").to_string(),
        Some("resource_link") => {
            let uri = b["uri"].as_str().unwrap_or("");
            format!("[{}]({uri})", b["name"].as_str().unwrap_or(uri))
        }
        Some("resource") => b["resource"]["text"].as_str().unwrap_or("").to_string(),
        _ => String::new(),
    }
}

/// The text in a tool call's content.
fn text_of(content: &Value) -> String {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["type"] == "content")
        .map(|c| block_text(&c["content"]))
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn diffs_of(content: &Value) -> Vec<Diff> {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["type"] == "diff")
        .map(|c| Diff {
            path: c["path"].as_str().unwrap_or("").to_string(),
            old: c["oldText"].as_str().map(str::to_string),
            new: c["newText"].as_str().unwrap_or("").to_string(),
        })
        .collect()
}

/// Diffs of files in the vault name them as the vault does (`Projects/Plan.md`).
fn in_vault_paths(v: &Vault, diffs: &mut [Diff]) {
    for d in diffs {
        let p = Path::new(&d.path);
        if p.is_absolute()
            && let Some(rel) = in_vault(v, p)
        {
            d.path = rel;
        }
    }
}

/// Record the notes a finished tool call changed in the vault as the agent's (OX-99).
fn record_changes(c: &Conv, agent: &str, diffs: &[Diff]) {
    for d in diffs {
        let path = Path::new(&d.path);
        let full = if path.is_absolute() {
            path.to_path_buf()
        } else {
            c.v.root().join(path)
        };
        if let Some(rel) = in_vault(&c.v, &full)
            && !is_hidden(&rel)
            && matches!(
                FileKind::from_path(&rel),
                FileKind::Markdown | FileKind::Html
            )
        {
            crate::agent_changes::record(&c.v, agent, &rel);
        }
    }
}

/// Put what a tool call (or an update to it) says into its item.
fn fill(it: &mut Item, u: &Value) {
    if let Some(t) = u["title"].as_str() {
        it.name = t.to_string();
    }
    if let Some(s) = u["status"].as_str() {
        it.status = s.to_string();
    }
    if !u["rawInput"].is_null() {
        it.args = u["rawInput"].clone();
    }
    if u["content"].is_array() {
        // An update with only text keeps the call's diffs.
        let diffs = diffs_of(&u["content"]);
        if !diffs.is_empty() {
            it.diffs = diffs;
        }
        it.result = text_of(&u["content"]).chars().take(2000).collect();
    }
    if it.result.is_empty() && !u["rawOutput"].is_null() {
        let out = match &u["rawOutput"] {
            Value::String(s) => s.clone(),
            o => serde_json::to_string_pretty(o).unwrap_or_default(),
        };
        it.result = out.chars().take(2000).collect();
    }
}

/// A tool call: a new item, or the one with its ID filled in. A call that changed notes in the
/// vault (it shows diffs, and is done) is recorded as the agent's change, as its writes through
/// Ox are: harnesses such as Hermes and Claude Code write with their own tools.
fn tool_call(c: &Conv, u: &Value, agent: &str) {
    let id = u["toolCallId"].as_str().unwrap_or("").to_string();
    let found = c.read(|s| s.items.iter().rposition(|i| i.kind == "tool" && i.id == id));
    match found {
        Some(i) => {
            let was = c.read(|s| s.items[i].status.clone());
            c.set(i, |it| {
                fill(it, u);
                in_vault_paths(&c.v, &mut it.diffs);
            });
            let (now, diffs) = c.read(|s| (s.items[i].status.clone(), s.items[i].diffs.clone()));
            if now == "completed" && was != "completed" {
                record_changes(c, agent, &diffs);
            }
        }
        None => {
            let mut it = Item {
                kind: "tool".into(),
                id,
                status: "pending".into(),
                ..Default::default()
            };
            fill(&mut it, u);
            in_vault_paths(&c.v, &mut it.diffs);
            if it.name.is_empty() {
                it.name = u["kind"].as_str().unwrap_or("tool").to_string();
            }
            let name = it.name.clone();
            let done = (it.status == "completed").then(|| it.diffs.clone());
            c.push(it);
            c.status("tool", &name);
            if let Some(diffs) = done {
                record_changes(c, agent, &diffs);
            }
        }
    }
}

/// The answer being written: the last item if it is one, else a new one.
fn answer_item(c: &Conv) -> usize {
    let last = c.read(|s| {
        s.items
            .last()
            .filter(|i| i.kind == "assistant")
            .map(|_| s.items.len() - 1)
    });
    last.unwrap_or_else(|| c.push(Item::new("assistant", "")))
}

/// What the harness (`agent`, by name) says about a session.
pub(crate) fn update(c: &Conv, u: &Value, agent: &str) {
    let kind = u["sessionUpdate"].as_str().unwrap_or("");
    let replaying = c.read(|s| s.replaying);
    match kind {
        "agent_message_chunk" | "agent_thought_chunk" if !replaying => {
            let text = block_text(&u["content"]);
            if text.is_empty() {
                return;
            }
            let i = answer_item(c);
            if kind == "agent_message_chunk" {
                c.delta(i, &text);
                c.status("writing", "");
            } else {
                c.thinking(i, &text);
                c.status("thinking", "");
            }
        }
        "tool_call" | "tool_call_update" if !replaying => tool_call(c, u, agent),
        "plan" if !replaying => {
            let entries: Vec<Value> = u["entries"].as_array().cloned().unwrap_or_default();
            // This turn's plan, changed; else a new one.
            let at = c.read(|s| {
                let since = s.items.iter().rposition(|i| i.kind == "user").unwrap_or(0);
                s.items
                    .iter()
                    .rposition(|i| i.kind == "plan")
                    .filter(|&p| p > since)
            });
            match at {
                Some(i) => c.set(i, |it| it.entries = entries),
                None => {
                    c.push(Item {
                        kind: "plan".into(),
                        entries,
                        ..Default::default()
                    });
                }
            }
        }
        "config_option_update" => apply_options(c, options_from(u)),
        "current_mode_update" => {
            let m = u["currentModeId"]
                .as_str()
                .or(u["modeId"].as_str())
                .unwrap_or("")
                .to_string();
            c.with(|s| {
                for o in s.options.iter_mut().filter(|o| o.category == "mode") {
                    o.current = m.clone();
                }
            });
        }
        "session_info_update" => {
            if let Some(t) = u["title"].as_str().filter(|t| !t.trim().is_empty()) {
                c.with(|s| s.title = t.chars().take(120).collect());
                c.meta("title", t);
            }
        }
        "usage_update" => {
            let used = u["used"].as_u64().or(u["usage"]["used"].as_u64());
            let size = u["size"].as_u64().or(u["usage"]["size"].as_u64());
            if let Some(used) = used {
                c.with(|s| {
                    s.usage = Some(match size {
                        Some(size) => json!({ "used": used, "size": size }),
                        None => json!({ "used": used }),
                    })
                });
            }
        }
        _ => {}
    }
}

fn abs_path(p: &Value) -> Result<PathBuf, RpcErr> {
    let path = p["path"]
        .as_str()
        .ok_or_else(|| RpcErr::msg("`path` is required"))?;
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err(RpcErr::msg(format!(
            "{} is not an absolute path",
            path.display()
        )));
    }
    Ok(path)
}

/// The path inside the vault, if it is in it.
fn in_vault(v: &Vault, path: &Path) -> Option<String> {
    let rel = match path.strip_prefix(v.root()) {
        Ok(r) => r.to_path_buf(),
        // A path through the vault's real folder, when its root is a symlink.
        Err(_) => {
            let root = v.root().canonicalize().ok()?;
            let full = path.parent()?.canonicalize().ok()?.join(path.file_name()?);
            full.strip_prefix(&root).ok()?.to_path_buf()
        }
    };
    let rel = rel.to_string_lossy().replace('\\', "/");
    if rel.is_empty() || rel.split('/').any(|s| s == ".." || s == ".") {
        return None;
    }
    Some(rel)
}

/// A notes-only conversation's harness is served files in its own folder only: the vault, and
/// what the sandbox hides, are not Ox's to hand it (P21).
fn notes_only_refuses(c: &Conv, path: &Path) -> Result<(), RpcErr> {
    let (notes, id) = c.read(|s| (s.notes_only(), s.id.clone()));
    if !notes {
        return Ok(());
    }
    let folder = super::sandbox::folder(&c.v, &id).map_err(RpcErr::msg)?;
    if super::sandbox::in_folder(&folder, path) {
        return Ok(());
    }
    Err(RpcErr {
        code: -32002,
        message: format!(
            "{}: in this conversation Ox serves only files in your own folder ({}). Read and change the user's notes with Ox's tools (read_note, write_note).",
            path.display(),
            folder.display()
        ),
    })
}

fn read_file(c: &Conv, p: &Value) -> Result<Value, RpcErr> {
    let path = abs_path(p)?;
    notes_only_refuses(c, &path)?;
    let bytes = std::fs::read(&path).map_err(|e| RpcErr {
        code: if e.kind() == std::io::ErrorKind::NotFound {
            -32002
        } else {
            -32603
        },
        message: format!("{}: {e}", path.display()),
    })?;
    let hash = hash_bytes(&bytes);
    c.s.lock()
        .reads
        .insert(path.to_string_lossy().into_owned(), hash);
    let text = String::from_utf8_lossy(&bytes);
    let line = p["line"].as_u64().unwrap_or(1).max(1) as usize;
    let limit = p["limit"].as_u64().map(|l| l as usize);
    let content = if line > 1 || limit.is_some() {
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let end = limit.map_or(lines.len(), |l| (line - 1 + l).min(lines.len()));
        lines
            .get(line - 1..end)
            .map(|l| l.concat())
            .unwrap_or_default()
    } else {
        text.into_owned()
    };
    Ok(json!({ "content": content }))
}

fn write_file(c: &Conv, cfg: &AgentCfg, p: &Value) -> Result<Value, RpcErr> {
    let path = abs_path(p)?;
    let content = p["content"]
        .as_str()
        .ok_or_else(|| RpcErr::msg("`content` is required"))?;
    notes_only_refuses(c, &path)?;
    let key = path.to_string_lossy().into_owned();
    let v = &c.v;
    let Some(rel) = in_vault(v, &path) else {
        // Outside the vault: as the harness's own tools would write it.
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| RpcErr::msg(e.to_string()))?;
        }
        std::fs::write(&path, content)
            .map_err(|e| RpcErr::msg(format!("{}: {e}", path.display())))?;
        return Ok(json!({}));
    };
    // Never over a change the agent has not seen.
    let existing = std::fs::read(&path).ok();
    let base = match &existing {
        Some(bytes) => {
            let now = hash_bytes(bytes);
            match c.read(|s| s.reads.get(&key).cloned()) {
                Some(h) if h == now => Some(now),
                Some(_) => {
                    return Err(RpcErr::msg(format!(
                        "{rel} changed since you read it (the user may be editing it). Read it again and redo the change."
                    )));
                }
                None => {
                    return Err(RpcErr::msg(format!(
                        "{rel} already exists and you have not read it. Read it first, so that nothing in it is overwritten unseen."
                    )));
                }
            }
        }
        None => None,
    };
    let note = !is_hidden(&rel)
        && matches!(
            FileKind::from_path(&rel),
            FileKind::Markdown | FileKind::Html
        );
    if note {
        crate::logbook::agents::may_write(v, &rel, content, &cfg.name).map_err(RpcErr::msg)?;
        let r = match &base {
            Some(h) => v.write(&rel, content, Some(h), false),
            None => v.create(&rel, content),
        };
        match r {
            Ok(_) => {}
            Err(VaultError::Conflict { .. }) => {
                return Err(RpcErr::msg(format!(
                    "{rel} changed since you read it (the user may be editing it). Read it again and redo the change."
                )));
            }
            Err(e) => return Err(RpcErr::msg(format!("{rel}: {e}"))),
        }
    } else {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| RpcErr::msg(e.to_string()))?;
        }
        std::fs::write(&path, content).map_err(|e| RpcErr::msg(format!("{rel}: {e}")))?;
    }
    crate::agent_changes::record(v, &cfg.name, &rel);
    c.s.lock().reads.insert(key, hash_bytes(content.as_bytes()));
    Ok(json!({}))
}

/// Start a harness and say what it is.
pub(super) fn check(v: &Arc<Vault>, agent: &str) -> Result<Value, String> {
    let cfg = presets::all(v)
        .into_iter()
        .find(|a| a.id == agent)
        .ok_or_else(|| format!("There is no agent called {agent:?}."))?;
    if !cfg.found() {
        return Err(cfg.hint.clone());
    }
    let cl = client(v, &cfg, false)?;
    let init = cl.init.lock().clone();
    let info = &init["agentInfo"];
    Ok(json!({
        "name": info["title"].as_str().or(info["name"].as_str()).unwrap_or(&cfg.name),
        "version": info["version"],
        "protocol": init["protocolVersion"],
        "auth": init["authMethods"],
        "load": init["agentCapabilities"]["loadSession"].as_bool().unwrap_or(false),
        "resume": init["agentCapabilities"]["sessionCapabilities"]["resume"].is_object(),
        "command": cfg.info().command,
    }))
}

#[cfg(test)]
mod tests;
