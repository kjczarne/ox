//! What agents changed (proposal 9). Each note an agent writes, through MCP or the agent chat,
//! is recorded with the agent's name and the time, in `.ox/agents.json`: this device's record,
//! never committed (in the device folder where there is one, as on Android). The Git plugin's
//! next commit of those notes names each agent in a `Co-authored-by:` trailer and lists the
//! notes it changed, and the record of them is then cleared. Without Git, the record is what Ox
//! can show of who changed what.

use crate::vault::Vault;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// The record's place in the vault, when the device has no folder of its own.
pub const FILE: &str = ".ox/agents.json";
/// The newest changes kept.
const KEEP: usize = 1000;
/// Changes older than this are dropped (Git keeps what was committed).
const DAYS: i64 = 90;
/// Notes listed for one agent in a commit message.
const LISTED: usize = 20;

static LOCK: Mutex<()> = Mutex::new(());

/// A note an agent changed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Change {
    pub agent: String,
    pub path: String,
    /// Seconds since 1970.
    pub time: i64,
}

#[derive(Serialize, Deserialize, Default)]
struct Record {
    changes: Vec<Change>,
}

fn file(v: &Vault) -> PathBuf {
    match v.device_dir() {
        Some(d) => d.join("agents.json"),
        None => v.root().join(FILE),
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn load(v: &Vault) -> Vec<Change> {
    std::fs::read_to_string(file(v))
        .ok()
        .and_then(|t| serde_json::from_str::<Record>(&t).ok())
        .map(|r| r.changes)
        .unwrap_or_default()
}

fn store(v: &Vault, mut changes: Vec<Change>) {
    let cutoff = now() - DAYS * 86_400;
    changes.retain(|c| c.time >= cutoff);
    changes.sort_by_key(|c| std::cmp::Reverse(c.time));
    changes.truncate(KEEP);
    let path = file(v);
    if changes.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let Ok(text) = serde_json::to_string_pretty(&Record { changes }) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    if std::fs::write(&tmp, text + "\n").is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// An agent's name as a client gave it, made safe for a commit trailer: one line, no angle
/// brackets, not too long.
pub fn clean_name(name: &str) -> String {
    let s: String = name
        .chars()
        .filter(|c| !c.is_control() && *c != '<' && *c != '>')
        .take(60)
        .collect();
    match s.trim() {
        "" => "agent".to_string(),
        t => t.to_string(),
    }
}

/// Note that `agent` changed the note at `path` (a vault path) just now.
pub fn record(v: &Vault, agent: &str, path: &str) {
    let agent = clean_name(agent);
    let _l = LOCK.lock();
    let mut changes = load(v);
    changes.retain(|c| !(c.agent == agent && c.path == path));
    changes.push(Change {
        agent,
        path: path.to_string(),
        time: now(),
    });
    store(v, changes);
}

/// Every change recorded, newest first.
pub fn list(v: &Vault) -> Vec<Change> {
    let _l = LOCK.lock();
    let mut c = load(v);
    c.sort_by_key(|c| std::cmp::Reverse(c.time));
    c
}

/// The changes to these notes (vault paths).
pub fn for_paths(v: &Vault, paths: &[String]) -> Vec<Change> {
    list(v)
        .into_iter()
        .filter(|c| paths.contains(&c.path))
        .collect()
}

/// Clear the record of these notes up to `upto` (a later change stays for the next commit).
pub fn forget(v: &Vault, paths: &[String], upto: i64) {
    let _l = LOCK.lock();
    let mut changes = load(v);
    let n = changes.len();
    changes.retain(|c| !(c.time <= upto && paths.contains(&c.path)));
    if changes.len() != n {
        store(v, changes);
    }
}

/// The address in an agent's trailer: made up, in a domain that cannot exist (`.invalid`), so
/// that no one's mail is meant; `.mailmap` can show it as another.
pub fn address(agent: &str) -> String {
    let mut slug = String::new();
    for c in agent.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    format!(
        "{}@agents.invalid",
        if slug.is_empty() { "agent" } else { slug }
    )
}

/// A commit message with the agents' part added: for each agent, the notes it changed, and a
/// `Co-authored-by:` trailer naming it (unless the message names it already).
pub fn with_agents(message: &str, changes: &[Change]) -> String {
    if changes.is_empty() {
        return message.to_string();
    }
    let mut by: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for c in changes {
        let notes = by.entry(&c.agent).or_default();
        if !notes.contains(&c.path.as_str()) {
            notes.push(&c.path);
        }
    }
    let mut out = message.trim_end().to_string();
    for (agent, notes) in &by {
        let _ = write!(out, "\n\n{agent} changed:");
        for n in notes.iter().take(LISTED) {
            let _ = write!(out, "\n- {n}");
        }
        if notes.len() > LISTED {
            let _ = write!(out, "\n- and {} more", notes.len() - LISTED);
        }
    }
    let named = crate::git::coauthors_in(message);
    let trailers: Vec<String> = by
        .keys()
        .map(|a| format!("{a} <{}>", address(a)))
        .filter(|t| !named.iter().any(|n| n.eq_ignore_ascii_case(t)))
        .collect();
    if !trailers.is_empty() {
        out.push_str("\n\n");
        out.push_str(
            &trailers
                .iter()
                .map(|t| format!("Co-authored-by: {t}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(agent: &str, path: &str, time: i64) -> Change {
        Change {
            agent: agent.into(),
            path: path.into(),
            time,
        }
    }

    #[test]
    fn the_commit_message_names_the_agents_and_their_notes() {
        let m = with_agents(
            "vault backup: 2026-12-07 10:00",
            &[
                ch("claude-code", "Projects/Plan.md", 3),
                ch("Claude Desktop", "Daily/2026-12-07.md", 2),
                ch("claude-code", "Daily/2026-12-07.md", 1),
            ],
        );
        assert_eq!(
            m,
            "vault backup: 2026-12-07 10:00\n\n\
             Claude Desktop changed:\n- Daily/2026-12-07.md\n\n\
             claude-code changed:\n- Projects/Plan.md\n- Daily/2026-12-07.md\n\n\
             Co-authored-by: Claude Desktop <claude-desktop@agents.invalid>\n\
             Co-authored-by: claude-code <claude-code@agents.invalid>\n"
        );
        // Git reads them as trailers.
        assert_eq!(crate::git::coauthors_in(&m).len(), 2);
        // A message that names the agent already does not name it twice.
        let typed = "Plan\n\nCo-authored-by: claude-code <claude-code@agents.invalid>";
        let m = with_agents(typed, &[ch("claude-code", "Plan.md", 1)]);
        assert_eq!(crate::git::coauthors_in(&m).len(), 1);
        assert_eq!(with_agents("Plain", &[]), "Plain");
    }

    #[test]
    fn names_and_addresses_are_safe_for_a_trailer() {
        assert_eq!(clean_name("evil\n<x@y>\tname"), "evilx@yname");
        assert_eq!(clean_name("  "), "agent");
        assert_eq!(address("Claude Code (v2)"), "claude-code-v2@agents.invalid");
        assert_eq!(address("日本"), "agent@agents.invalid");
    }

    #[test]
    fn the_record_keeps_the_latest_and_forgets_what_was_committed() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("A.md"), "a\n").unwrap();
        let v = Vault::open(d.path()).unwrap();
        record(&v, "claude-code", "A.md");
        record(&v, "claude-code", "B.md");
        record(&v, "claude-code", "A.md");
        record(&v, "other", "A.md");
        let all = list(&v);
        assert_eq!(all.len(), 3);
        assert!(d.path().join(FILE).exists());
        assert_eq!(for_paths(&v, &["A.md".into()]).len(), 2);
        // A change after the commit began stays.
        forget(&v, &["A.md".into()], all[0].time - 1);
        assert_eq!(list(&v).len(), 3);
        forget(&v, &["A.md".into()], now());
        assert_eq!(
            list(&v),
            vec![all.iter().find(|c| c.path == "B.md").unwrap().clone()]
        );
        forget(&v, &["B.md".into()], now());
        assert!(!d.path().join(FILE).exists());
    }
}
