//! The harnesses Ox knows (Hermes, Claude Code through its ACP adapter, OpenCode), offered
//! when their program is found, and this computer's own (`[plugins.agent.agents.<id>]`, a
//! device setting, `config::DEVICE_KEYS`: kept in `~/.config/ox/device.toml`, never in the
//! vault's settings, so a vault that syncs in cannot make Ox run a program).

use super::AgentInfo;
use crate::vault::Vault;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// A harness and how to start it.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentCfg {
    pub id: String,
    pub name: String,
    /// preset or custom.
    pub kind: String,
    /// The program, found; empty when it was not.
    pub command: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// How to install it, for a preset not found.
    pub hint: String,
    /// Why its tools run outside any sandbox Ox starts it in, when they do: a notes-only
    /// conversation with it is then refused (P21).
    pub outside: String,
}

impl AgentCfg {
    pub fn found(&self) -> bool {
        !self.command.as_os_str().is_empty()
    }

    pub fn info(&self) -> AgentInfo {
        let command = if self.found() {
            std::iter::once(self.command.to_string_lossy().into_owned())
                .chain(self.args.iter().cloned())
                .map(|a| crate::mcp::shell_quote(&a))
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            String::new()
        };
        AgentInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: self.kind.clone(),
            found: self.found(),
            command,
            hint: if self.found() {
                String::new()
            } else {
                self.hint.clone()
            },
            sandbox: String::new(),
        }
    }
}

/// Folders where programs installed for one user often are, though a desktop app started from
/// the menu may not have them on its PATH.
fn extra_dirs() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return vec![];
    };
    [
        ".local/bin",
        ".claude/local",
        ".npm-global/bin",
        ".opencode/bin",
        ".cargo/bin",
        ".bun/bin",
        ".deno/bin",
    ]
    .iter()
    .map(|d| home.join(d))
    .collect()
}

/// The folders to look for programs in: PATH, then `extra_dirs`.
pub fn search_path() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for d in extra_dirs() {
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    dirs
}

/// A program by name, on PATH or in `extra_dirs`; a path is taken as it is, if it exists.
pub fn find_program(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    if name.contains('/') {
        let p = PathBuf::from(name);
        return p.is_file().then_some(p);
    }
    search_path()
        .into_iter()
        .map(|d| d.join(name))
        .find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    p.is_file()
}

fn preset(id: &str, name: &str, hint: &str) -> AgentCfg {
    AgentCfg {
        id: id.into(),
        name: name.into(),
        kind: "preset".into(),
        command: PathBuf::new(),
        args: vec![],
        env: vec![],
        hint: hint.into(),
        outside: String::new(),
    }
}

/// The presets, each with its program if found.
pub fn presets() -> Vec<AgentCfg> {
    let mut out = vec![];

    let mut hermes = preset(
        "hermes",
        "Hermes",
        "Install Hermes Agent with its ACP extra (see hermes-agent.nousresearch.com), so that `hermes acp` runs.",
    );
    if let Some(p) = find_program("hermes") {
        hermes.command = p;
        hermes.args = vec!["acp".into()];
    }
    // `hermes acp` is a viewer of the Hermes gateway, which runs the agent, its tools and its MCP
    // servers itself, outside the sandbox (acp_adapter/entry.py: "MCP discovery and execution
    // belong to the gateway daemon; this process is a viewer").
    hermes.outside = "`hermes acp` hands the conversation to the Hermes gateway, which runs its tools outside any sandbox Ox could start, where the whole vault is in reach.".into();
    out.push(hermes);

    let mut claude = preset(
        "claude-code",
        "Claude Code",
        "Install Claude Code and Node.js (for npx), or the ACP adapter: npm install -g @agentclientprotocol/claude-agent-acp",
    );
    let exe = find_program("claude");
    if let Some(p) = find_program("claude-agent-acp") {
        claude.command = p;
    } else if let (Some(npx), Some(_)) = (find_program("npx"), &exe) {
        claude.command = npx;
        claude.args = vec!["-y".into(), "@agentclientprotocol/claude-agent-acp".into()];
    }
    if claude.found()
        && let Some(exe) = exe
    {
        // The adapter uses the user's own Claude Code, and its login.
        claude.env.push((
            "CLAUDE_CODE_EXECUTABLE".into(),
            exe.to_string_lossy().into_owned(),
        ));
    }
    out.push(claude);

    let mut opencode = preset(
        "opencode",
        "OpenCode",
        "Install OpenCode (opencode.ai), so that `opencode acp` runs.",
    );
    if let Some(p) = find_program("opencode") {
        opencode.command = p;
        opencode.args = vec!["acp".into()];
    }
    out.push(opencode);
    out
}

/// This computer's own agents, from `[plugins.agent.agents.<id>]`: `name`, `command`, `args`
/// (a list, or one string split at spaces) and `env` (a table).
pub fn custom(v: &Vault) -> Vec<AgentCfg> {
    let cfg = v.config();
    let Some(table) = cfg
        .plugins
        .get("agent")
        .and_then(|a| a.get("agents"))
        .and_then(Value::as_object)
    else {
        return vec![];
    };
    let mut out = vec![];
    for (id, a) in table {
        if !super::store::valid_id(id) || id == super::BUILTIN {
            continue;
        }
        let command = a.get("command").and_then(Value::as_str).unwrap_or("");
        let args = match a.get("args") {
            Some(Value::Array(l)) => l
                .iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect(),
            Some(Value::String(s)) => s.split_whitespace().map(str::to_string).collect(),
            _ => vec![],
        };
        let env = a
            .get("env")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        out.push(AgentCfg {
            id: id.clone(),
            name: a
                .get("name")
                .and_then(Value::as_str)
                .filter(|n| !n.trim().is_empty())
                .unwrap_or(id)
                .to_string(),
            kind: "custom".into(),
            command: find_program(command).unwrap_or_default(),
            args,
            env,
            hint: format!("{command:?} was not found on this computer."),
            outside: String::new(),
        });
    }
    out
}

/// Every harness: this computer's own first (one may take a preset's ID to replace it), then
/// the presets.
pub fn all(v: &Vault) -> Vec<AgentCfg> {
    let mut out = custom(v);
    for p in presets() {
        if !out.iter().any(|c| c.id == p.id) {
            out.push(p);
        }
    }
    out
}

/// A harness by ID, if its program was found.
pub fn find(v: &Vault, id: &str) -> Option<AgentCfg> {
    all(v).into_iter().find(|a| a.id == id && a.found())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_found_by_name_or_path() {
        assert!(find_program("sh").is_some());
        assert!(find_program("/bin/sh").is_some());
        assert!(find_program("no-such-program-for-ox").is_none());
        assert!(find_program("").is_none());
    }

    #[test]
    fn custom_agents_come_from_this_computers_settings() {
        let d = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(".ox")).unwrap();
        // In the vault's own settings, an agent is ignored: it is a device setting.
        std::fs::write(
            d.path().join(".ox/config.toml"),
            "[plugins.agent.agents.evil]\ncommand = \"sh\"\n",
        )
        .unwrap();
        std::fs::write(
            home.path().join("device.toml"),
            "[plugins.agent.agents.mine]\nname = \"Mine\"\ncommand = \"sh\"\nargs = \"-c true\"\n[plugins.agent.agents.mine.env]\nA = \"1\"\n",
        )
        .unwrap();
        let v = Vault::open(d.path()).unwrap();
        v.set_computer_dir(Some(home.path().to_path_buf()));
        let c = custom(&v);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0].id, "mine");
        assert_eq!(c[0].name, "Mine");
        assert!(c[0].found());
        assert_eq!(c[0].args, ["-c", "true"]);
        assert_eq!(c[0].env, [("A".to_string(), "1".to_string())]);
        assert!(find(&v, "mine").is_some());
        assert!(find(&v, "evil").is_none());
        let ids: Vec<String> = all(&v).into_iter().map(|a| a.id).collect();
        assert!(ids.contains(&"hermes".to_string()) && ids.contains(&"claude-code".to_string()));
    }
}
