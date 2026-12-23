//! Conversations on disk (P18): one JSON Lines file each in `.ox/chats/`, in the vault,
//! so Syncthing carries them to other devices; the Git plugin never stages them
//! (`git::machine_file`).
//!
//! The first line is the header (`Header`). Each line after it is one of:
//!
//! - `{"item": …}`: something the panel shows (`Item`), added once it is finished;
//! - `{"llm": …}`: a message Ox's own agent sends Ollama to go on with the conversation;
//! - `{"meta": {…}}`: a change to the header (a new title, model or harness session), which
//!   later lines override, so the file is only ever appended to.
//!
//! A line that does not parse (the last, half written when Ox stopped) is skipped.

use super::Item;
use crate::vault::Vault;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The folder, from the vault's root.
pub const DIR: &str = ".ox/chats";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Header {
    #[serde(default)]
    pub v: u32,
    /// The file's name without `.jsonl`.
    #[serde(default)]
    pub id: String,
    /// `ollama` (Ox's own), or a harness's ID (`hermes`, `claude-code`, a custom one).
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub title: String,
    /// Milliseconds since 1970.
    #[serde(default)]
    pub created: i64,
    /// The harness's own session ID, to resume or load it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub acp_session: String,
    /// `notes` for a notes-only conversation (P21); empty for one on the whole vault.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub access: String,
    /// A notes-only conversation's notes, by vault path.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// A conversation read back.
#[derive(Debug, Default)]
pub struct Loaded {
    pub header: Header,
    pub items: Vec<Item>,
    pub llm: Vec<Value>,
}

/// A conversation in the list: its header and when its file last changed.
#[derive(Serialize, Clone, Debug)]
pub struct Entry {
    #[serde(flatten)]
    pub header: Header,
    /// Milliseconds since 1970.
    pub updated: i64,
}

pub fn dir(v: &Vault) -> PathBuf {
    v.root().join(DIR)
}

/// A conversation ID is a file name: letters, digits and dashes.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn file(v: &Vault, id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err(format!("{id:?} is not a conversation"));
    }
    Ok(dir(v).join(format!("{id}.jsonl")))
}

/// A new ID: the local date and time, then four random characters
/// (`20261215-143005-a1b2`), so names sort by age and two devices never pick the same one.
pub fn new_id() -> String {
    let now = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let r = uuid::Uuid::new_v4().simple().to_string();
    format!("{now}-{}", &r[..4])
}

pub fn exists(v: &Vault, id: &str) -> bool {
    file(v, id).is_ok_and(|f| f.is_file())
}

/// Start a conversation's file with its header.
pub fn create(v: &Vault, h: &Header) -> Result<(), String> {
    let f = file(v, &h.id)?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let mut h = h.clone();
    h.v = 1;
    let line = serde_json::to_string(&h).map_err(|e| e.to_string())?;
    std::fs::write(&f, line + "\n").map_err(|e| format!("{}: {e}", f.display()))
}

/// Add lines to a conversation's file.
pub fn append(v: &Vault, id: &str, lines: &[Value]) -> Result<(), String> {
    if lines.is_empty() {
        return Ok(());
    }
    let f = file(v, id)?;
    let mut text = String::new();
    for l in lines {
        text.push_str(&serde_json::to_string(l).map_err(|e| e.to_string())?);
        text.push('\n');
    }
    let mut out = std::fs::OpenOptions::new()
        .append(true)
        .open(&f)
        .map_err(|e| format!("{}: {e}", f.display()))?;
    out.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

pub fn item_line(i: &Item) -> Value {
    json!({ "item": i })
}

pub fn llm_line(m: &Value) -> Value {
    json!({ "llm": m })
}

pub fn meta_line(key: &str, value: &str) -> Value {
    json!({ "meta": { key: value } })
}

/// A notes-only conversation's list of notes, changed.
pub fn notes_line(notes: &[String]) -> Value {
    json!({ "meta": { "notes": notes } })
}

fn apply_meta(h: &mut Header, meta: &Value) {
    let Some(m) = meta.as_object() else { return };
    for (k, val) in m {
        let s = val.as_str().unwrap_or_default().to_string();
        match k.as_str() {
            "title" => h.title = s,
            "model" => h.model = s,
            "acp_session" => h.acp_session = s,
            "notes" => {
                h.notes = val
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|n| n.as_str().map(str::to_string))
                    .collect()
            }
            _ => {}
        }
    }
}

fn parse(id: &str, text: &str, full: bool) -> Option<Loaded> {
    let mut lines = text.lines();
    let mut header: Header = serde_json::from_str(lines.next()?).ok()?;
    header.id = id.to_string();
    let mut out = Loaded::default();
    for line in lines {
        if !full && !line.starts_with("{\"meta\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(m) = v.get("meta") {
            apply_meta(&mut header, m);
        } else if let Some(i) = v.get("item") {
            if let Ok(i) = serde_json::from_value::<Item>(i.clone()) {
                out.items.push(i);
            }
        } else if let Some(m) = v.get("llm") {
            out.llm.push(m.clone());
        }
    }
    out.header = header;
    Some(out)
}

/// Read a conversation.
pub fn load(v: &Vault, id: &str) -> Result<Loaded, String> {
    let f = file(v, id)?;
    let text = std::fs::read_to_string(&f).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("There is no conversation {id}."),
        _ => format!("{}: {e}", f.display()),
    })?;
    parse(id, &text, true).ok_or_else(|| format!("{}: not a conversation", f.display()))
}

fn modified_ms(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Every conversation, newest first.
pub fn list(v: &Vault) -> Vec<Entry> {
    let Ok(rd) = std::fs::read_dir(dir(v)) else {
        return vec![];
    };
    let mut out = vec![];
    for e in rd.flatten() {
        let p = e.path();
        let Some(id) = p
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".jsonl"))
        else {
            continue;
        };
        if !valid_id(id) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&p) else {
            continue;
        };
        if let Some(l) = parse(id, &text, false) {
            out.push(Entry {
                header: l.header,
                updated: modified_ms(&p),
            });
        }
    }
    out.sort_by(|a, b| {
        b.updated
            .cmp(&a.updated)
            .then(b.header.id.cmp(&a.header.id))
    });
    out
}

pub fn delete(v: &Vault, id: &str) -> Result<bool, String> {
    let f = file(v, id)?;
    match std::fs::remove_file(&f) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", f.display())),
    }
}

/// A title from the first question: its first line, at most 60 characters.
pub fn title_from(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let mut t: String = line.chars().take(60).collect();
    if line.chars().count() > 60 {
        t = t.trim_end().to_string() + "…";
    }
    if t.is_empty() {
        "Conversation".into()
    } else {
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault() -> (tempfile::TempDir, std::sync::Arc<Vault>) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("A.md"), "# A\n").unwrap();
        let v = Vault::open(d.path()).unwrap();
        (d, v)
    }

    fn user(text: &str) -> Item {
        Item {
            kind: "user".into(),
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn writes_lists_and_reads_back() {
        let (_d, v) = vault();
        let id = new_id();
        assert!(valid_id(&id), "{id}");
        let h = Header {
            id: id.clone(),
            agent: "ollama".into(),
            model: "qwen3".into(),
            title: title_from("When is the launch?\nAnd where?"),
            created: 1,
            ..Default::default()
        };
        create(&v, &h).unwrap();
        append(
            &v,
            &id,
            &[
                item_line(&user("When is the launch?")),
                llm_line(&json!({ "role": "user", "content": "When is the launch?" })),
                item_line(&Item {
                    kind: "assistant".into(),
                    text: "Friday.".into(),
                    thinking: "Look it up.".into(),
                    ..Default::default()
                }),
            ],
        )
        .unwrap();
        append(
            &v,
            &id,
            &[meta_line("title", "Launch"), meta_line("model", "llama3")],
        )
        .unwrap();
        let l = load(&v, &id).unwrap();
        assert_eq!(l.header.title, "Launch");
        assert_eq!(l.header.model, "llama3");
        assert_eq!(l.header.agent, "ollama");
        assert_eq!(l.items.len(), 2);
        assert_eq!(l.items[1].thinking, "Look it up.");
        assert_eq!(l.llm.len(), 1);
        let all = list(&v);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].header.title, "Launch");
        assert!(all[0].updated > 0);
        assert!(delete(&v, &id).unwrap());
        assert!(!delete(&v, &id).unwrap());
        assert!(list(&v).is_empty());
    }

    #[test]
    fn a_notes_only_conversation_keeps_its_notes() {
        let (_d, v) = vault();
        let id = "20261223-120000-abcd";
        create(
            &v,
            &Header {
                id: id.into(),
                agent: "ollama".into(),
                access: "notes".into(),
                notes: vec!["A.md".into()],
                ..Default::default()
            },
        )
        .unwrap();
        let l = load(&v, id).unwrap();
        assert_eq!(l.header.access, "notes");
        assert_eq!(l.header.notes, vec!["A.md".to_string()]);
        append(&v, id, &[notes_line(&["A.md".into(), "B.md".into()])]).unwrap();
        assert_eq!(load(&v, id).unwrap().header.notes, ["A.md", "B.md"]);
        assert_eq!(list(&v)[0].header.notes, ["A.md", "B.md"]);
        // One on the whole vault says nothing of either.
        let h = serde_json::to_string(&Header::default()).unwrap();
        assert!(!h.contains("access") && !h.contains("notes"), "{h}");
    }

    #[test]
    fn a_half_written_last_line_is_skipped() {
        let (_d, v) = vault();
        let id = "20261215-120000-abcd";
        create(
            &v,
            &Header {
                id: id.into(),
                agent: "ollama".into(),
                title: "T".into(),
                ..Default::default()
            },
        )
        .unwrap();
        append(&v, id, &[item_line(&user("one"))]).unwrap();
        let f = dir(&v).join(format!("{id}.jsonl"));
        let mut t = std::fs::read_to_string(&f).unwrap();
        t.push_str("{\"item\":{\"kind\":\"assis");
        std::fs::write(&f, t).unwrap();
        let l = load(&v, id).unwrap();
        assert_eq!(l.items.len(), 1);
        assert_eq!(l.items[0].text, "one");
    }

    #[test]
    fn ids_are_file_names_only() {
        let (_d, v) = vault();
        assert!(!valid_id("../x"));
        assert!(!valid_id("a/b"));
        assert!(!valid_id(""));
        assert!(load(&v, "../../etc/passwd").is_err());
        assert!(delete(&v, "..").is_err());
        let a = new_id();
        let b = new_id();
        assert_ne!(a, b);
    }

    #[test]
    fn titles() {
        assert_eq!(title_from("  \n Hello there \nmore"), "Hello there");
        assert_eq!(title_from(""), "Conversation");
        let long = "x".repeat(80);
        assert_eq!(title_from(&long).chars().count(), 61);
    }
}
