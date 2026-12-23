//! Agent conversations (P18). The core keeps each conversation: what the panel shows,
//! what the model needs to go on, the turn running, a request for permission waiting, and the
//! agent's options. The editor draws it, and asks for all of it again (`open`) when it is
//! drawn, after a reconnect, or when it misses an event: every `agent` event carries the
//! conversation and a number one higher than the last.
//!
//! Two kinds of agent sit behind it:
//!
//! - Ox's own (`ollama`), a loop over a model in Ollama with Ox's note tools (`ollama.rs`);
//! - harnesses that speak the Agent Client Protocol, such as Hermes, Claude Code and
//!   OpenCode, run as programs on this computer (`acp.rs`, not on Android).
//!
//! Every turn ends with one of ACP's stop reasons or an error, shown in the conversation, so a
//! turn never just stops. Conversations are kept in `.ox/chats/` (`store.rs`).
//!
//! A conversation is on the whole vault, or **notes-only** (P21): the agent gets the text of the
//! notes the user chose and Ox's tools on those notes alone (`mcp::Scope`). A harness in a
//! notes-only conversation runs in a folder of its own, in a sandbox that hides the vault
//! (`sandbox.rs`), with an MCP token of the conversation's own (`scope_for_token`).

#[cfg(feature = "desktop")]
mod acp;
mod ollama;
pub mod presets;
#[cfg(feature = "desktop")]
pub(crate) mod sandbox;
pub mod store;

pub use ollama::{models, tools};

use crate::vault::{Event, Vault};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// Ox's own agent.
pub const BUILTIN: &str = "ollama";

/// A notes-only conversation's `access` (P21); one on the whole vault has none.
pub const NOTES: &str = "notes";

/// How much of a note goes to an agent with the question: a harness, and Ox's own agent (whose
/// context window is small). The rest is read with `read_note`.
#[cfg(feature = "desktop")]
pub(crate) const NOTE_TEXT_HARNESS: usize = 100_000;
pub(crate) const NOTE_TEXT_OLLAMA: usize = 8_000;

/// A change to a file, shown before it is made.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Diff {
    pub path: String,
    /// The text before; none for a new file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<String>,
    pub new: String,
}

/// Something the panel shows.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// user, assistant, tool, plan, notice or error.
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub thinking: String,
    /// A tool call's ID.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// A tool's name, or the harness's title for the call.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub args: Value,
    /// A tool call's: pending, in_progress, completed or failed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub status: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub result: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diffs: Vec<Diff>,
    /// A plan's entries (`content`, `status`, `priority`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<Value>,
    /// Why a turn ended, on the notice that says so (`max_tokens`, `max_turn_requests`,
    /// `refusal`, `cancelled`), or `auth` on an error asking to sign in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

impl Item {
    pub fn new(kind: &str, text: impl Into<String>) -> Item {
        Item {
            kind: kind.into(),
            text: text.into(),
            ..Default::default()
        }
    }
}

/// A choice in a request for permission.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PermOption {
    pub id: String,
    pub name: String,
    /// allow_once, allow_always, reject_once or reject_always.
    pub kind: String,
}

/// An agent asks before it does something.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Permission {
    pub id: u64,
    pub title: String,
    pub tool: String,
    pub diffs: Vec<Diff>,
    /// What else to show (a command, the arguments).
    pub text: String,
    pub options: Vec<PermOption>,
}

/// What a turn is doing, since when (milliseconds since 1970).
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// waiting, thinking, writing, tool, approval or starting.
    pub phase: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tool: String,
    pub since: i64,
}

/// A choice the agent offers (model, mode), normalised from ACP's configuration options.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct AgentOption {
    pub id: String,
    pub name: String,
    /// model, mode or another of ACP's categories.
    pub category: String,
    pub current: String,
    pub options: Vec<Choice>,
    /// How to set it: `config` (session/set_config_option), `mode` (session/set_mode) or
    /// `model` (session/set_model).
    #[serde(skip)]
    pub via: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub value: String,
    pub name: String,
}

/// A turn running.
pub(crate) struct Turn {
    cancel: AtomicBool,
}

impl Turn {
    pub(crate) fn new() -> Turn {
        Turn {
            cancel: AtomicBool::new(false),
        }
    }
    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

/// How a turn ended, when it did not fail.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stop {
    /// end_turn, max_tokens, max_turn_requests, refusal or cancelled.
    pub reason: String,
    /// What to tell the user; empty for nothing.
    pub message: String,
}

impl Stop {
    pub(crate) fn new(reason: &str, message: impl Into<String>) -> Stop {
        Stop {
            reason: reason.into(),
            message: message.into(),
        }
    }
    pub(crate) fn end() -> Stop {
        Stop::new("end_turn", "")
    }
    pub(crate) fn cancelled() -> Stop {
        Stop::new("cancelled", "Stopped.")
    }
}

/// A conversation.
// Without the `desktop` feature (Android) no harness runs, so their fields go unread.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub struct Session {
    pub id: String,
    pub agent: String,
    pub title: String,
    pub model: String,
    pub created: i64,
    pub items: Vec<Item>,
    /// Ox's own agent: the messages Ollama is sent to go on.
    pub(crate) llm: Vec<Value>,
    /// A harness's own session ID.
    pub(crate) acp_session: String,
    /// The harness process holds this session now (set by `acp.rs`).
    pub(crate) acp_live: bool,
    /// Whether opening it has started its harness again in this run of Ox.
    reopen_tried: bool,
    /// While a harness replays a loaded session: its updates are not shown again.
    pub(crate) replaying: bool,
    seq: u64,
    /// Items and messages already in the file.
    saved: usize,
    saved_llm: usize,
    on_disk: bool,
    pub(crate) turn: Option<Arc<Turn>>,
    permission: Option<Permission>,
    perm_tx: Option<mpsc::Sender<Option<String>>>,
    status: Option<Status>,
    pub(crate) options: Vec<AgentOption>,
    /// Context use: `used` and `size` in tokens.
    pub(crate) usage: Option<Value>,
    /// Why the conversation cannot go on, when it cannot.
    pub(crate) readonly: String,
    /// Tools allowed for the rest of the conversation (Ox's own agent).
    pub(crate) always: HashSet<String>,
    /// Files a harness read, with the hash it saw (`fs/read_text_file`).
    pub(crate) reads: HashMap<String, String>,
    /// Held while a harness's session is opened, so it is opened once.
    pub(crate) start: Arc<Mutex<()>>,
    /// `notes` for a notes-only conversation (P21), else empty: the whole vault.
    pub access: String,
    /// A notes-only conversation's notes, by vault path.
    pub notes: Vec<String>,
    /// The token a notes-only conversation's harness gives Ox's MCP server (in memory only:
    /// a new one each run of Ox).
    pub(crate) scope_token: String,
    /// What a harness has been sent of each note: the hash of the text it got.
    pub(crate) sent: HashMap<String, String>,
    /// Whether the harness has been told, in this run, that it has only these notes.
    pub(crate) briefed: bool,
}

impl Session {
    fn new(id: String, agent: &str, model: &str) -> Session {
        Session {
            id,
            agent: agent.into(),
            title: String::new(),
            model: model.into(),
            created: now_ms(),
            items: vec![],
            llm: vec![],
            acp_session: String::new(),
            acp_live: false,
            reopen_tried: false,
            replaying: false,
            seq: 0,
            saved: 0,
            saved_llm: 0,
            on_disk: false,
            turn: None,
            permission: None,
            perm_tx: None,
            status: None,
            options: vec![],
            usage: None,
            readonly: String::new(),
            always: HashSet::new(),
            reads: HashMap::new(),
            start: Arc::new(Mutex::new(())),
            access: String::new(),
            notes: vec![],
            scope_token: String::new(),
            sent: HashMap::new(),
            briefed: false,
        }
    }

    fn from_store(l: store::Loaded) -> Session {
        let mut s = Session::new(l.header.id.clone(), &l.header.agent, &l.header.model);
        s.title = l.header.title;
        s.created = l.header.created;
        s.acp_session = l.header.acp_session;
        s.set_access(&l.header.access, l.header.notes);
        s.saved = l.items.len();
        s.saved_llm = l.llm.len();
        s.items = l.items;
        s.llm = l.llm;
        s.on_disk = true;
        s
    }

    pub fn running(&self) -> bool {
        self.turn.is_some()
    }

    pub fn notes_only(&self) -> bool {
        self.access == NOTES
    }

    fn set_access(&mut self, access: &str, notes: Vec<String>) {
        if access == NOTES {
            self.access = NOTES.into();
            self.notes = notes;
            self.scope_token = crate::mcp::random_token();
        }
    }

    /// What a notes-only conversation's agent may reach; none for one on the whole vault.
    pub fn scope(&self) -> Option<crate::mcp::Scope> {
        self.notes_only().then(|| crate::mcp::Scope {
            session: self.id.clone(),
            notes: self.notes.clone(),
        })
    }

    /// Everything but the items, for `state` events.
    fn state(&self) -> Value {
        json!({
            "id": self.id,
            "agent": self.agent,
            "title": self.title,
            "model": self.model,
            "running": self.running(),
            "status": self.status,
            "permission": self.permission,
            "options": self.options,
            "usage": self.usage,
            "readonly": self.readonly,
            "access": if self.notes_only() { NOTES } else { "vault" },
            "notes": self.notes,
        })
    }

    fn header(&self) -> store::Header {
        store::Header {
            v: 1,
            id: self.id.clone(),
            agent: self.agent.clone(),
            model: self.model.clone(),
            title: self.title.clone(),
            created: self.created,
            acp_session: self.acp_session.clone(),
            access: self.access.clone(),
            notes: self.notes.clone(),
        }
    }
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The vault's conversations and harness processes.
#[derive(Default)]
pub struct Agents {
    sessions: Mutex<HashMap<String, Arc<Mutex<Session>>>>,
    #[cfg(feature = "desktop")]
    clients: acp::Clients,
    /// Where notes-only conversations' harnesses get their folders, instead of the usual
    /// place (`sandbox::home`); for tests.
    #[cfg(feature = "desktop")]
    pub(crate) home: Mutex<Option<std::path::PathBuf>>,
}

impl Drop for Agents {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl Agents {
    /// Stop every harness (the plugin was turned off, or the vault closed).
    pub fn shutdown(&self) {
        #[cfg(feature = "desktop")]
        self.clients.shutdown();
    }
}

static PERMISSION_IDS: AtomicU64 = AtomicU64::new(1);

/// A conversation, for the threads that work on it: each change is made under its lock and
/// sent to the editor with the next number, so events arrive in order.
#[derive(Clone)]
pub(crate) struct Conv {
    pub(crate) v: Arc<Vault>,
    pub(crate) s: Arc<Mutex<Session>>,
}

impl Conv {
    fn emit(&self, s: &mut Session, data: Value) {
        s.seq += 1;
        self.v.broadcast(Event::Agent {
            session: s.id.clone(),
            seq: s.seq,
            data,
        });
    }

    /// Change the conversation, then send its state.
    pub(crate) fn with<R>(&self, f: impl FnOnce(&mut Session) -> R) -> R {
        let mut s = self.s.lock();
        let r = f(&mut s);
        let st = s.state();
        self.emit(&mut s, json!({ "kind": "state", "state": st }));
        r
    }

    /// Read the conversation without sending anything.
    pub(crate) fn read<R>(&self, f: impl FnOnce(&Session) -> R) -> R {
        f(&self.s.lock())
    }

    pub(crate) fn push(&self, item: Item) -> usize {
        let mut s = self.s.lock();
        s.items.push(item.clone());
        let index = s.items.len() - 1;
        self.emit(
            &mut s,
            json!({ "kind": "item", "index": index, "item": item }),
        );
        index
    }

    pub(crate) fn set(&self, index: usize, f: impl FnOnce(&mut Item)) {
        let mut s = self.s.lock();
        let Some(it) = s.items.get_mut(index) else {
            return;
        };
        f(it);
        let item = it.clone();
        self.emit(
            &mut s,
            json!({ "kind": "item", "index": index, "item": item }),
        );
    }

    pub(crate) fn delta(&self, index: usize, text: &str) {
        let mut s = self.s.lock();
        let Some(it) = s.items.get_mut(index) else {
            return;
        };
        it.text.push_str(text);
        self.emit(
            &mut s,
            json!({ "kind": "delta", "index": index, "text": text }),
        );
    }

    pub(crate) fn thinking(&self, index: usize, text: &str) {
        let mut s = self.s.lock();
        let Some(it) = s.items.get_mut(index) else {
            return;
        };
        it.thinking.push_str(text);
        self.emit(
            &mut s,
            json!({ "kind": "thinking", "index": index, "text": text }),
        );
    }

    /// Say what the turn is doing now, unless it already says so.
    pub(crate) fn status(&self, phase: &str, tool: &str) {
        let mut s = self.s.lock();
        if s.status
            .as_ref()
            .is_some_and(|st| st.phase == phase && st.tool == tool)
        {
            return;
        }
        s.status = Some(Status {
            phase: phase.into(),
            tool: tool.into(),
            since: now_ms(),
        });
        let st = s.state();
        self.emit(&mut s, json!({ "kind": "state", "state": st }));
    }

    pub(crate) fn notice(&self, text: impl Into<String>) {
        self.push(Item::new("notice", text));
    }

    /// Ask the user, and wait for the answer: the chosen option's ID, or none when refused,
    /// stopped or the turn was cancelled.
    pub(crate) fn ask(&self, turn: &Turn, mut p: Permission) -> Option<String> {
        let (tx, rx) = mpsc::channel();
        p.id = PERMISSION_IDS.fetch_add(1, Ordering::SeqCst);
        let before = self.read(|s| s.status.clone());
        self.with(|s| {
            s.permission = Some(p);
            s.perm_tx = Some(tx);
            s.status = Some(Status {
                phase: "approval".into(),
                tool: String::new(),
                since: now_ms(),
            });
        });
        let answer = loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(a) => break a,
                Err(mpsc::RecvTimeoutError::Timeout) if turn.cancelled() => break None,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break None,
            }
        };
        self.with(|s| {
            s.permission = None;
            s.perm_tx = None;
            s.status = before.map(|mut b| {
                b.since = now_ms();
                b
            });
        });
        answer
    }

    /// Record a change of header (title, model, harness session) in the file.
    pub(crate) fn meta(&self, key: &str, value: &str) {
        let s = self.s.lock();
        if s.on_disk {
            let _ = store::append(&self.v, &s.id, &[store::meta_line(key, value)]);
        }
    }

    /// Change a notes-only conversation's notes, record it, and send its state.
    fn set_notes(&self, notes: Vec<String>) {
        let notes = self.with(|s| {
            s.notes = notes;
            s.notes.clone()
        });
        let s = self.s.lock();
        if s.on_disk {
            let _ = store::append(&self.v, &s.id, &[store::notes_line(&notes)]);
        }
    }
}

/// The notes as a conversation lists them: vault paths, each once, of files in the vault.
fn check_notes(v: &Vault, notes: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = vec![];
    for n in notes {
        let p = n.trim().trim_start_matches("./").trim_start_matches('/');
        if p.is_empty() || p.split('/').any(|s| s == ".." || s == "." || s.is_empty()) {
            return Err(format!("{n:?} is not a note in the vault"));
        }
        if v.index().get(p).is_none() && !v.root().join(p).is_file() {
            return Err(format!("There is no note {p} in the vault."));
        }
        if !out.iter().any(|o| o == p) {
            out.push(p.to_string());
        }
    }
    Ok(out)
}

/// The notes-only conversation whose MCP token this is (P21): what its agent may reach, looked
/// up at each call, so a note added in the panel can be read at once.
pub fn scope_for_token(v: &Vault, token: &str) -> Option<crate::mcp::Scope> {
    if token.is_empty() {
        return None;
    }
    let all: Vec<_> = v.agents.sessions.lock().values().cloned().collect();
    all.iter().find_map(|s| {
        let s = s.lock();
        (s.notes_only() && s.scope_token == token)
            .then(|| s.scope())
            .flatten()
    })
}

/// A notes-only conversation's MCP token, for tests.
#[cfg(test)]
pub(crate) fn scope_for_token_of(v: &Arc<Vault>, id: &str) -> String {
    session(v, id).unwrap().lock().scope_token.clone()
}

/// A note a notes-only conversation's agent created: it joins the conversation's notes.
pub(crate) fn note_joined(v: &Vault, session: &str, path: &str) {
    let Some(s) = v.agents.sessions.lock().get(session).cloned() else {
        return;
    };
    let c = Conv { v: v.arc(), s };
    let mut notes = c.read(|s| s.notes.clone());
    if !notes.iter().any(|n| n == path) {
        notes.push(path.to_string());
        c.set_notes(notes);
    }
}

/// Change a notes-only conversation's notes: add some, take some off.
pub fn set_notes(v: &Arc<Vault>, id: &str, notes: &[String]) -> Result<Value, String> {
    let c = conv(v, id)?;
    if !c.read(|s| s.notes_only()) {
        return Err("This conversation is on the whole vault. Start a notes-only conversation to choose its notes.".into());
    }
    let notes = check_notes(v, notes)?;
    c.set_notes(notes);
    open(v, id)
}

/// Each note's text for the agent: a fence that no line of the text can close.
fn fenced(text: &str) -> String {
    let longest = text
        .lines()
        .map(|l| {
            let t = l.trim_start();
            t.len() - t.trim_start_matches('~').len()
        })
        .max()
        .unwrap_or(0);
    let fence = "~".repeat(longest.max(3) + 1);
    format!("{fence}\n{}\n{fence}", text.trim_end_matches('\n'))
}

/// A note for the agent: its path, hash and text, cut at `cap` characters. The hash, or none
/// when the note cannot be read.
pub(crate) fn note_for_agent(v: &Vault, path: &str, cap: usize) -> (Option<String>, String) {
    match v.read(path) {
        Ok(r) => {
            let n = r.content.chars().count();
            let text = if n > cap {
                let cut: String = r.content.chars().take(cap).collect();
                format!(
                    "Note {path} (hash {}; the first {cap} of its {n} characters: read the rest with read_note)\n{}",
                    r.hash,
                    fenced(&cut)
                )
            } else {
                format!("Note {path} (hash {})\n{}", r.hash, fenced(&r.content))
            };
            (Some(r.hash), text)
        }
        Err(e) => (
            None,
            format!("Note {path}: it could not be read ({e}); it may have been moved or deleted."),
        ),
    }
}

#[cfg(feature = "desktop")]
/// What a notes-only conversation's agent is told first.
pub(crate) const NOTES_BRIEF: &str = "The user gave you some of their notes from Ox, their notes editor, and only those: \
the rest of their notes are not available to you. Their text follows. To read one again or to change one, use \
Ox's tools (read_note; write_note with base_hash, or mode \"append\"), not your own file tools: the notes are not \
files in your folder. A note you create with write_note joins this conversation's notes.";

#[cfg(feature = "desktop")]
/// For a harness: the notes it has not seen as they are now (added, or changed since they were
/// sent), and the ones taken off the list, with the brief the first time. Empty when there is
/// nothing new.
pub(crate) fn notes_update(c: &Conv) -> String {
    let (notes, sent, briefed) = c.read(|s| (s.notes.clone(), s.sent.clone(), s.briefed));
    let mut parts = vec![];
    let mut now: HashMap<String, String> = HashMap::new();
    for n in &notes {
        let (hash, text) = note_for_agent(&c.v, n, NOTE_TEXT_HARNESS);
        match hash {
            Some(h) if sent.get(n) == Some(&h) => {
                now.insert(n.clone(), h);
            }
            Some(h) => {
                now.insert(n.clone(), h);
                parts.push(text);
            }
            None => parts.push(text),
        }
    }
    let mut gone: Vec<&str> = sent
        .keys()
        .filter(|k| !notes.contains(k))
        .map(|s| s.as_str())
        .collect();
    gone.sort();
    let mut out = vec![];
    if !briefed {
        out.push(if notes.is_empty() {
            format!("{NOTES_BRIEF} There are no notes in this conversation yet.")
        } else {
            NOTES_BRIEF.to_string()
        });
    }
    if !gone.is_empty() {
        out.push(format!(
            "These notes are no longer in this conversation, so Ox's tools no longer reach them: {}.",
            gone.join(", ")
        ));
    }
    if briefed && !parts.is_empty() {
        out.push(
            "These notes were added to this conversation, or changed since you saw them:".into(),
        );
    }
    out.extend(parts);
    let mut s = c.s.lock();
    s.sent = now;
    s.briefed = true;
    out.join("\n\n")
}

fn persist(v: &Vault, s: &mut Session) -> Result<(), String> {
    if s.items.is_empty() {
        return Ok(());
    }
    if !s.on_disk {
        store::create(v, &s.header())?;
        s.on_disk = true;
    }
    let mut lines: Vec<Value> = s.items[s.saved..].iter().map(store::item_line).collect();
    lines.extend(s.llm[s.saved_llm..].iter().map(store::llm_line));
    store::append(v, &s.id, &lines)?;
    s.saved = s.items.len();
    s.saved_llm = s.llm.len();
    Ok(())
}

fn session(v: &Arc<Vault>, id: &str) -> Result<Arc<Mutex<Session>>, String> {
    if let Some(s) = v.agents.sessions.lock().get(id) {
        return Ok(s.clone());
    }
    let l = store::load(v, id)?;
    let s = Arc::new(Mutex::new(Session::from_store(l)));
    let mut all = v.agents.sessions.lock();
    Ok(all.entry(id.to_string()).or_insert(s).clone())
}

fn conv(v: &Arc<Vault>, id: &str) -> Result<Conv, String> {
    Ok(Conv {
        v: v.clone(),
        s: session(v, id)?,
    })
}

/// An agent the panel can use.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    /// builtin, preset or custom.
    pub kind: String,
    /// Its program was found (always for Ox's own).
    pub found: bool,
    /// The command line, for the settings page.
    pub command: String,
    /// How to install it, when it was not found.
    pub hint: String,
    /// Why it cannot have notes-only conversations here (no sandbox, P21); empty when it can.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sandbox: String,
}

/// Ox's own agent, then the harnesses: the presets (found or not) and this computer's own.
pub fn agents(v: &Vault) -> Vec<AgentInfo> {
    #[cfg_attr(not(feature = "desktop"), allow(unused_mut))]
    let mut out = vec![AgentInfo {
        id: BUILTIN.into(),
        name: "Ollama".into(),
        kind: "builtin".into(),
        found: true,
        command: String::new(),
        hint: String::new(),
        sandbox: String::new(),
    }];
    #[cfg(feature = "desktop")]
    out.extend(presets::all(v).into_iter().map(|a| {
        let mut i = a.info();
        if a.found() {
            i.sandbox = sandbox::wrap(v, &a).err().unwrap_or_default();
        }
        i
    }));
    #[cfg(not(feature = "desktop"))]
    let _ = v;
    out
}

/// The saved conversations, newest first, with whether each is answering now.
pub fn sessions(v: &Vault) -> Value {
    let live = v.agents.sessions.lock();
    let list: Vec<Value> = store::list(v)
        .into_iter()
        .map(|e| {
            let running = live.get(&e.header.id).is_some_and(|s| s.lock().running());
            let mut j = serde_json::to_value(&e).unwrap_or_default();
            j["running"] = json!(running);
            j
        })
        .collect();
    json!({ "sessions": list })
}

/// A conversation, whole: its state, its items, and the number of the last event sent.
pub fn open(v: &Arc<Vault>, id: &str) -> Result<Value, String> {
    let s = session(v, id)?;
    reopen_soon(v, &s);
    let s = s.lock();
    Ok(json!({ "state": s.state(), "items": s.items, "seq": s.seq }))
}

/// A harness's conversation from an earlier run of Ox, opened: start the harness and reopen its
/// session in the background, so its menus are there before the next question. Once a run.
/// Where the harness cannot run, the conversation is read-only.
fn reopen_soon(v: &Arc<Vault>, s: &Arc<Mutex<Session>>) {
    let agent = {
        let mut g = s.lock();
        if g.agent == BUILTIN
            || g.acp_live
            || g.reopen_tried
            || g.acp_session.is_empty()
            || g.running()
            || !g.readonly.is_empty()
        {
            return;
        }
        g.reopen_tried = true;
        g.agent.clone()
    };
    let c = Conv {
        v: v.clone(),
        s: s.clone(),
    };
    let missing = if cfg!(feature = "desktop") {
        presets::find(v, &agent).is_none().then(|| {
            format!("{agent} is not on this computer, so this conversation cannot go on here. Start a new conversation.")
        })
    } else {
        Some("Harnesses do not run on this device, so this conversation cannot go on here. Start a new conversation.".into())
    };
    match missing {
        Some(why) => c.with(|s| s.readonly = why),
        #[cfg(feature = "desktop")]
        None => {
            let name = format!("ox-agent-reopen-{}", c.read(|s| s.id.clone()));
            // A failure here (a sign-in needed, say) is said when the user asks next.
            let _ = std::thread::Builder::new().name(name).spawn(move || {
                let _ = acp::ensure(&c);
            });
        }
        #[cfg(not(feature = "desktop"))]
        None => {}
    }
}

/// Start a conversation with an agent, on the whole vault or (`access` `notes`) on the notes
/// given. A harness starts in the background, so its options (model, mode) are there by the
/// first question. A notes-only harness needs a sandbox, and is refused without one (P21).
pub fn new(
    v: &Arc<Vault>,
    agent: &str,
    model: &str,
    access: &str,
    notes: &[String],
) -> Result<Value, String> {
    let agent = if agent.is_empty() { BUILTIN } else { agent };
    let cfg = presets::find(v, agent);
    if agent != BUILTIN && cfg.is_none() {
        return Err(format!(
            "There is no agent called {agent:?} on this computer."
        ));
    }
    let notes_only = match access {
        "" | "vault" => false,
        NOTES => true,
        other => return Err(format!("{other:?} is not an access: vault or notes")),
    };
    let notes = if notes_only {
        check_notes(v, notes)?
    } else {
        vec![]
    };
    if notes_only && let Some(cfg) = &cfg {
        #[cfg(feature = "desktop")]
        sandbox::wrap(v, cfg)?;
        #[cfg(not(feature = "desktop"))]
        return Err(format!("{} does not run on this device.", cfg.name));
    }
    let id = store::new_id();
    let mut session = Session::new(id.clone(), agent, model);
    if notes_only {
        session.set_access(NOTES, notes);
    }
    let s = Arc::new(Mutex::new(session));
    v.agents.sessions.lock().insert(id.clone(), s.clone());
    #[cfg(feature = "desktop")]
    if agent != BUILTIN {
        let c = Conv { v: v.clone(), s };
        std::thread::Builder::new()
            .name(format!("ox-agent-start-{id}"))
            .spawn(move || {
                if let Err(e) = acp::ensure(&c) {
                    acp::report(&c, e);
                }
            })
            .map_err(|e| e.to_string())?;
    }
    open(v, &id)
}

/// Settings for Ox's own agent, from the plugin's options (the editor sends them).
#[derive(Deserialize, Clone, Debug, Default)]
pub struct OllamaSettings {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub allow_writes: bool,
    #[serde(default)]
    pub num_ctx: u32,
    /// Seconds without a word from Ollama before the turn is given up; 0 for the default.
    #[serde(default)]
    pub idle_timeout: u64,
    #[serde(default)]
    pub temperature: Option<f64>,
}

/// Ask a question. The answer comes as events; the turn ends with a stop reason or an error,
/// both shown in the conversation.
pub fn prompt(
    v: &Arc<Vault>,
    id: &str,
    text: &str,
    context: &str,
    context_note: &str,
    mut settings: OllamaSettings,
) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Nothing to send.".into());
    }
    let c = conv(v, id)?;
    // A notes-only conversation is told of the open note only when it is one of its notes.
    let context = match c.read(|s| s.notes_only().then(|| s.notes.clone())) {
        Some(notes) if !notes.iter().any(|n| n == context_note) => "",
        _ => context,
    };
    let turn = Arc::new(Turn::new());
    {
        let mut s = c.s.lock();
        if s.running() {
            return Err("The agent is still answering. Stop it first.".into());
        }
        if !s.readonly.is_empty() {
            return Err(s.readonly.clone());
        }
        if s.title.is_empty() {
            s.title = store::title_from(text);
        }
        if s.agent == BUILTIN {
            // The conversation's own model (its menu), else the plugin's.
            if s.model.is_empty() {
                s.model = settings.model.clone();
            }
            settings.model = s.model.clone();
            if settings.model.trim().is_empty() {
                return Err("Choose a model first (Ollama must be running).".into());
            }
            s.llm.push(json!({ "role": "user", "content": text }));
        }
        s.items.push(Item::new("user", text));
        let index = s.items.len() - 1;
        let item = s.items[index].clone();
        c.emit(
            &mut s,
            json!({ "kind": "item", "index": index, "item": item }),
        );
        s.turn = Some(turn.clone());
        s.status = Some(Status {
            phase: "waiting".into(),
            tool: String::new(),
            since: now_ms(),
        });
        persist(v, &mut s)?;
        let st = s.state();
        c.emit(&mut s, json!({ "kind": "state", "state": st }));
    }
    let text = text.to_string();
    let context = context.to_string();
    let id = id.to_string();
    std::thread::Builder::new()
        .name(format!("ox-agent-{id}"))
        .spawn(move || {
            let agent = c.read(|s| s.agent.clone());
            let r = if agent == BUILTIN {
                ollama::run(&c, &turn, &context, &settings)
            } else {
                run_acp(&c, &turn, &text, &context)
            };
            finish(&c, r);
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(feature = "desktop")]
fn run_acp(c: &Conv, turn: &Turn, text: &str, context: &str) -> Result<Stop, String> {
    acp::prompt(c, turn, text, context)
}

#[cfg(not(feature = "desktop"))]
fn run_acp(_: &Conv, _: &Turn, _: &str, _: &str) -> Result<Stop, String> {
    Err("Harnesses do not run on this device.".into())
}

/// End a turn: say how it ended, save it, and say it is over.
pub(crate) fn finish(c: &Conv, r: Result<Stop, String>) {
    match r {
        Ok(stop) if !stop.message.is_empty() => {
            let mut it = Item::new("notice", stop.message);
            if stop.reason != "end_turn" {
                it.reason = stop.reason;
            }
            c.push(it);
        }
        Ok(_) => {}
        Err(e) => {
            let mut it = Item::new("error", e.clone());
            if let Some(rest) = e.strip_prefix(AUTH) {
                it.text = rest.to_string();
                it.reason = "auth".into();
            }
            c.push(it);
        }
    }
    let mut s = c.s.lock();
    s.turn = None;
    s.status = None;
    s.permission = None;
    s.perm_tx = None;
    s.replaying = false;
    if let Err(e) = persist(&c.v, &mut s) {
        eprintln!("ox: saving the conversation {}: {e}", s.id);
    }
    let st = s.state();
    c.emit(&mut s, json!({ "kind": "state", "state": st }));
}

/// An error that asks the user to sign in to the harness starts with this.
pub(crate) const AUTH: &str = "\u{1}auth:";

/// Stop the turn: a request for permission waiting is refused.
pub fn cancel(v: &Arc<Vault>, id: &str) -> Result<bool, String> {
    let c = conv(v, id)?;
    let (turn, tx) = {
        let mut s = c.s.lock();
        (s.turn.clone(), s.perm_tx.take())
    };
    let Some(turn) = turn else {
        return Ok(false);
    };
    turn.cancel.store(true, Ordering::SeqCst);
    if let Some(tx) = tx {
        let _ = tx.send(None);
    }
    #[cfg(feature = "desktop")]
    acp::cancel(&c);
    Ok(true)
}

/// The user's answer to a request for permission: an option's ID, or none to refuse.
pub fn answer(
    v: &Arc<Vault>,
    id: &str,
    request: u64,
    option: Option<String>,
) -> Result<bool, String> {
    let c = conv(v, id)?;
    let mut s = c.s.lock();
    if s.permission.as_ref().map(|p| p.id) != Some(request) {
        return Ok(false);
    }
    match s.perm_tx.take() {
        Some(tx) => Ok(tx.send(option).is_ok()),
        None => Ok(false),
    }
}

/// Change one of the conversation's options (`model`, or a harness's mode and the like).
pub fn set_option(v: &Arc<Vault>, id: &str, option: &str, value: &str) -> Result<Value, String> {
    let c = conv(v, id)?;
    let agent = c.read(|s| s.agent.clone());
    if agent == BUILTIN {
        if option != "model" {
            return Err(format!("Ollama has no option {option:?}."));
        }
        c.with(|s| s.model = value.to_string());
        c.meta("model", value);
    } else {
        #[cfg(feature = "desktop")]
        acp::set_option(&c, option, value)?;
        #[cfg(not(feature = "desktop"))]
        return Err("Harnesses do not run on this device.".into());
    }
    open(v, id)
}

pub fn rename(v: &Arc<Vault>, id: &str, title: &str) -> Result<Value, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("A conversation needs a title.".into());
    }
    let c = conv(v, id)?;
    c.with(|s| s.title = title.chars().take(120).collect());
    let t = c.read(|s| s.title.clone());
    c.meta("title", &t);
    open(v, id)
}

/// Delete a conversation (stopping it first).
pub fn delete(v: &Arc<Vault>, id: &str) -> Result<bool, String> {
    if !store::valid_id(id) {
        return Err(format!("{id:?} is not a conversation"));
    }
    if v.agents.sessions.lock().contains_key(id) {
        let _ = cancel(v, id);
    }
    let was = v.agents.sessions.lock().remove(id);
    #[cfg(feature = "desktop")]
    if let Some(s) = &was {
        acp::forget(v, s);
    }
    #[cfg(feature = "desktop")]
    sandbox::remove_folder(v, id);
    Ok(store::delete(v, id)? || was.is_some())
}

/// Check a harness: start it and say what it is (`initialize`).
pub fn check(v: &Arc<Vault>, agent: &str) -> Result<Value, String> {
    if agent == BUILTIN {
        return Err("Check Ollama with its address instead.".into());
    }
    #[cfg(feature = "desktop")]
    return acp::check(v, agent);
    #[cfg(not(feature = "desktop"))]
    {
        let _ = v;
        Err("Harnesses do not run on this device.".into())
    }
}

#[cfg(test)]
mod tests;
