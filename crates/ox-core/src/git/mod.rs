//! The Git plugin's half in the core: the vault's repository, committed, pulled (rebasing local
//! commits on the remote's) and pushed from the Ox window, as Obsidian Git does in Obsidian. The
//! repository and its remote are set up outside Ox.
//!
//! Two backends do the same things: the `git` program in the vault's folder on a computer, so the
//! user's own settings and credentials (SSH keys, credential helpers) apply (`cli.rs`); and
//! libgit2 inside Ox where there is no `git` program, as on Android (`libgit.rs`), reaching
//! remotes over HTTPS with a personal access token kept on the device (`http.rs`).
//!
//! Only the vault's own files are staged (the vault may be a folder in a bigger repository), and
//! never the machine's own (`.ox/index.sqlite*`, `.ox/workspace.json`). Conflicts from a pull
//! stop the rebase with conflict markers in the files; the editor resolves them one file at a
//! time (`resolve`), and the rebase then carries on, and the push that was waiting goes.

mod cli;
mod http;
mod libgit;

use crate::config::Config;
use crate::vault::Vault;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_MESSAGE: &str = "vault backup: {{date}} {{time}}";

/// The plugin's settings (`[plugins.git]`; the token, user name and author from this device).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    pub enabled: bool,
    /// "auto" (the `git` program where there is one, else the library), "git" or "library".
    pub backend: String,
    /// The commit message template: `{{date}}`, `{{time}}`, `{{hostname}}`, `{{numFiles}}`.
    pub message: String,
    /// HTTPS user name and personal access token, for the library.
    pub username: String,
    pub token: String,
    /// The author of commits, where the repository's settings name none.
    pub author_name: String,
    pub author_email: String,
}

pub fn settings(cfg: &Config) -> Settings {
    let t = cfg.plugins.get("git");
    let s = |k: &str| {
        t.and_then(|t| t.get(k))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let enabled = t
        .and_then(|t| t.get("enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let backend = match s("backend").as_str() {
        b @ ("git" | "library") => b.to_string(),
        _ => "auto".to_string(),
    };
    let message = match s("commit_message") {
        m if m.is_empty() => DEFAULT_MESSAGE.to_string(),
        m => m,
    };
    Settings {
        enabled,
        backend,
        message,
        username: s("username"),
        token: s("token"),
        author_name: s("author_name"),
        author_email: s("author_email"),
    }
}

/// Why something could not be done (shown in the status bar, and as RPC errors).
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Problem {
    /// no_repo, not_installed, busy, conflicts, dirty, no_remote, no_upstream, rejected, auth,
    /// network, timeout or git.
    pub code: &'static str,
    pub message: String,
}

impl Problem {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Problem {
            code,
            message: message.into(),
        }
    }
}

/// A changed file, by its path in the vault.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct FileChange {
    pub path: String,
    /// modified, added, deleted, renamed, untracked or typechange.
    pub kind: &'static str,
    /// What a renamed file was called.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

/// The repository as one backend sees it.
#[derive(Serialize, Debug, Clone, Default)]
pub struct RepoStatus {
    /// None: HEAD is detached.
    pub branch: Option<String>,
    /// `origin/main`.
    pub upstream: Option<String>,
    /// Commits the branch has that the upstream has not, and the other way round (as of the
    /// last fetch).
    pub ahead: usize,
    pub behind: usize,
    pub changes: Vec<FileChange>,
    /// Files in conflict, by vault path.
    pub conflicts: Vec<String>,
    /// "rebase" or "merge" while one is under way.
    pub operation: Option<&'static str>,
    /// The repository has a remote at all.
    pub has_remote: bool,
}

/// What a backend can do with the vault's repository. Paths are the vault's.
pub(crate) trait Backend {
    fn name(&self) -> &'static str;
    /// The repository's folder, and where the vault is in it ("" or `notes/`).
    fn top(&self) -> (&Path, &str);
    fn status(&self) -> Result<RepoStatus, Problem>;
    /// Stage these files as they are on disk (deleted ones as deleted) and commit them.
    fn commit(&self, paths: &[String], message: &str, author: &Author) -> Result<(), Problem>;
    /// Fetch from the branch's remote.
    fn fetch(&self, creds: &Creds) -> Result<(), Problem>;
    /// Bring the branch up to its upstream: fast-forward, or rebase local commits onto it.
    /// Returns the files left in conflict (the rebase then waits for them).
    fn rebase(&self, author: &Author) -> Result<Vec<String>, Problem>;
    /// Push the branch to its upstream (to `origin`, made its upstream, when it has none).
    fn push(&self, creds: &Creds) -> Result<(), Problem>;
    /// A file as the last commit has it (None: not in it).
    fn show_head(&self, path: &str) -> Result<Option<Vec<u8>>, Problem>;
    /// Take a conflicted file as it now is on disk (written, or deleted).
    fn mark_resolved(&self, path: &str) -> Result<(), Problem>;
    /// Carry on with the rebase or merge once nothing is in conflict. Returns the files in
    /// conflict at its next step, if any.
    fn continue_op(&self, author: &Author) -> Result<Vec<String>, Problem>;
    /// Give up the rebase or merge under way: back to before the pull.
    fn abort(&self) -> Result<(), Problem>;
}

/// Who commits, where the repository's own settings say nothing.
#[derive(Debug, Clone, Default)]
pub(crate) struct Author {
    pub name: String,
    pub email: String,
}

/// HTTPS credentials for the library's transport.
#[derive(Debug, Clone, Default)]
pub(crate) struct Creds {
    pub username: String,
    pub token: String,
}

/// Ox's own files that belong to this machine: never staged, not listed as changes.
pub fn machine_file(path: &str) -> bool {
    path == ".ox/workspace.json" || path.starts_with(".ox/index.sqlite")
}

/// The branch a rebase under way is for (HEAD is detached meanwhile).
pub(crate) fn rebasing_branch(git_dir: &Path) -> Option<String> {
    ["rebase-merge", "rebase-apply"].iter().find_map(|d| {
        let t = std::fs::read_to_string(git_dir.join(d).join("head-name")).ok()?;
        t.trim().strip_prefix("refs/heads/").map(str::to_string)
    })
}

/// Repository paths to vault paths (None: outside the vault).
pub(crate) fn to_vault(prefix: &str, repo_path: &str) -> Option<String> {
    let p = repo_path.strip_prefix(prefix)?;
    (!p.is_empty()).then(|| p.to_string())
}

/// Whether this platform has the `git` program (cached).
fn cli_available() -> bool {
    static HAS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HAS.get_or_init(|| !cfg!(target_os = "android") && cli::available())
}

/// Open the vault's repository with the backend the settings ask for.
pub(crate) fn open(root: &Path, s: &Settings) -> Result<Box<dyn Backend>, Problem> {
    match s.backend.as_str() {
        "library" => Ok(Box::new(libgit::Lib::open(root)?)),
        "git" if !cli_available() => Err(Problem::new(
            "not_installed",
            "The Git plugin is set to use the git program, which is not installed here",
        )),
        "git" => Ok(Box::new(cli::Cli::open(root)?)),
        _ if cli_available() => Ok(Box::new(cli::Cli::open(root)?)),
        _ => Ok(Box::new(libgit::Lib::open(root)?)),
    }
}

// ---------------------------------------------------------------------------------------------
// The plugin's state in a vault

/// What the last operation did, for the status bar.
#[derive(Serialize, Debug, Clone)]
pub struct Report {
    /// Milliseconds since 1970.
    pub at: u64,
    pub action: &'static str,
    pub ok: bool,
    pub message: String,
}

#[derive(Default)]
pub struct State {
    /// One operation at a time.
    op: Mutex<()>,
    running: Mutex<Option<&'static str>>,
    last: Mutex<Option<Report>>,
    /// A sync stopped at conflicts: push once they are resolved.
    pending_push: AtomicBool,
}

/// Holds the vault's Git lock while an operation runs.
struct Running<'a> {
    _g: parking_lot::MutexGuard<'a, ()>,
    state: &'a State,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        *self.state.running.lock() = None;
    }
}

impl State {
    fn start(&self, action: &'static str) -> Result<Running<'_>, Problem> {
        let g = self.op.try_lock().ok_or_else(|| {
            Problem::new(
                "busy",
                format!(
                    "Git is busy ({})",
                    self.running.lock().unwrap_or("another operation")
                ),
            )
        })?;
        *self.running.lock() = Some(action);
        Ok(Running { _g: g, state: self })
    }

    fn report(&self, action: &'static str, r: &Result<Value, Problem>) {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let message = match r {
            Ok(v) => v["summary"].as_str().unwrap_or("").to_string(),
            Err(p) => p.message.clone(),
        };
        *self.last.lock() = Some(Report {
            at,
            action,
            ok: r.is_ok(),
            message,
        });
    }
}

fn now_parts(cfg: &Config) -> (String, String) {
    let now = chrono::Local::now().naive_local();
    (
        crate::dates::format(now, &cfg.templates.date_format),
        crate::dates::format(now, &cfg.templates.time_format),
    )
}

fn hostname() -> String {
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: the buffer is large enough and gethostname writes at most its length.
        if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0 {
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            let name = String::from_utf8_lossy(&buf[..end]).into_owned();
            if !name.is_empty() && name != "localhost" {
                return name;
            }
        }
    }
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| {
            if cfg!(target_os = "android") {
                "Android".into()
            } else {
                "this computer".into()
            }
        })
}

/// The commit message from the template.
pub fn message(cfg: &Config, template: &str, files: usize) -> String {
    let (date, time) = now_parts(cfg);
    template
        .replace("{{date}}", &date)
        .replace("{{time}}", &time)
        .replace("{{hostname}}", &hostname())
        .replace("{{numFiles}}", &files.to_string())
}

fn author(s: &Settings) -> Author {
    Author {
        name: s.author_name.clone(),
        email: s.author_email.clone(),
    }
}

fn creds(s: &Settings) -> Creds {
    Creds {
        username: s.username.clone(),
        token: s.token.clone(),
    }
}

/// The changes the plugin commits: the vault's, without the machine's own files.
fn committable(st: &RepoStatus) -> Vec<String> {
    let mut paths: Vec<String> = st
        .changes
        .iter()
        .flat_map(|c| std::iter::once(c.path.clone()).chain(c.from.clone()))
        .filter(|p| !machine_file(p))
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

fn conflicts_problem(st: &RepoStatus) -> Problem {
    Problem::new(
        "conflicts",
        format!(
            "{} file{} in conflict from the last pull: resolve them first (git:conflicts), or give up the pull (git:abort)",
            st.conflicts.len(),
            if st.conflicts.len() == 1 {
                " is"
            } else {
                "s are"
            }
        ),
    )
}

/// Whether Syncthing also syncs this vault without leaving `.git` out of it (the two fight):
/// its plugin is on, or a Syncthing folder holds the vault, and no `.stignore` names `.git`.
fn syncthing_too(v: &Vault, top: &Path) -> bool {
    let synced = crate::syncthing::settings(&v.config()).enabled
        || v.root()
            .ancestors()
            .take_while(|d| d.starts_with(top))
            .any(|d| d.join(".stfolder").exists());
    synced && crate::syncthing::syncs_git(v.root())
}

/// How the vault's repository is, for the status bar. Problems are part of the answer.
pub fn status(v: &Vault) -> Value {
    let cfg = v.config();
    let s = settings(&cfg);
    let mut out = json!({
        "enabled": s.enabled,
        "running": *v.git.running.lock(),
        "last": *v.git.last.lock(),
        "pending_push": v.git.pending_push.load(Ordering::SeqCst),
        "problem": null,
    });
    let b = match open(v.root(), &s) {
        Ok(b) => b,
        Err(p) => {
            out["problem"] = json!(p);
            return out;
        }
    };
    let (top, prefix) = b.top();
    out["backend"] = json!(b.name());
    out["top"] = json!(top);
    out["prefix"] = json!(prefix);
    out["syncthing"] = json!(syncthing_too(v, top));
    // While an operation runs, the repository is in between: say so, and what it was.
    if v.git.running.lock().is_some() {
        return out;
    }
    match b.status() {
        Ok(mut st) => {
            st.changes.retain(|c| !machine_file(&c.path));
            for (k, val) in json!(st).as_object().unwrap() {
                out[k] = val.clone();
            }
        }
        Err(p) => out["problem"] = json!(p),
    }
    out
}

/// Run an operation under the lock, report it, and read the vault again where files changed.
fn run(
    v: &Vault,
    action: &'static str,
    f: impl FnOnce(&dyn Backend, &Settings) -> Result<Value, Problem>,
) -> Result<Value, Problem> {
    let s = settings(&v.config());
    let _r = v.git.start(action)?;
    let r = open(v.root(), &s).and_then(|b| f(&*b, &s));
    if action != "commit" && action != "push" {
        // A pull or a resolution changed files: the editors hear of them now (Android's
        // watcher may not).
        v.rescan();
    }
    v.git.report(action, &r);
    r
}

/// Commit every change in the vault, with the message (else the template's).
pub fn commit(v: &Vault, msg: Option<&str>) -> Result<Value, Problem> {
    let cfg = v.config();
    run(v, "commit", |b, s| {
        let st = b.status()?;
        if !st.conflicts.is_empty() {
            return Err(conflicts_problem(&st));
        }
        let n = commit_changes(&cfg, b, s, &st, msg)?;
        Ok(
            json!({ "committed": n, "summary": if n == 0 { "Nothing to commit".to_string() } else { format!("Committed {}", files(n)) } }),
        )
    })
}

fn files(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

fn commits(n: usize) -> String {
    format!("{n} commit{}", if n == 1 { "" } else { "s" })
}

fn commit_changes(
    cfg: &Config,
    b: &dyn Backend,
    s: &Settings,
    st: &RepoStatus,
    msg: Option<&str>,
) -> Result<usize, Problem> {
    let paths = committable(st);
    if paths.is_empty() {
        return Ok(0);
    }
    let n = st.changes.iter().filter(|c| !machine_file(&c.path)).count();
    let text = match msg.map(str::trim).filter(|m| !m.is_empty()) {
        Some(m) => m.to_string(),
        None => message(cfg, &s.message, n),
    };
    b.commit(&paths, &text, &author(s))?;
    Ok(n)
}

/// Fetch and bring the branch up to its upstream. Local changes must be committed first.
pub fn pull(v: &Vault) -> Result<Value, Problem> {
    run(v, "pull", |b, s| {
        let st = b.status()?;
        if !st.conflicts.is_empty() {
            return Err(conflicts_problem(&st));
        }
        if st
            .changes
            .iter()
            .any(|c| c.kind != "untracked" && !machine_file(&c.path))
        {
            return Err(Problem::new(
                "dirty",
                "Your changes are not committed: commit them first (git:commit), or sync (git:sync), which commits, pulls and pushes",
            ));
        }
        let (pulled, conflicts) = fetch_and_rebase(b, s, &st)?;
        Ok(json!({
            "pulled": pulled,
            "conflicts": conflicts,
            "summary": if !conflicts.is_empty() { format!("{} in conflict", files(conflicts.len())) } else if pulled == 0 { "Already up to date".into() } else { format!("Pulled {}", commits(pulled)) },
        }))
    })
}

fn fetch_and_rebase(
    b: &dyn Backend,
    s: &Settings,
    st: &RepoStatus,
) -> Result<(usize, Vec<String>), Problem> {
    if !st.has_remote {
        return Err(no_remote());
    }
    b.fetch(&creds(s))?;
    let after = b.status()?;
    if after.upstream.is_none() {
        return Ok((0, vec![]));
    }
    let conflicts = b.rebase(&author(s))?;
    Ok((after.behind, conflicts))
}

fn no_remote() -> Problem {
    Problem::new(
        "no_remote",
        "This repository has no remote to sync with. Add one outside Ox: git remote add origin <url>",
    )
}

/// Push the branch.
pub fn push(v: &Vault) -> Result<Value, Problem> {
    run(v, "push", |b, s| {
        let st = b.status()?;
        if !st.has_remote {
            return Err(no_remote());
        }
        b.push(&creds(s))?;
        v.git.pending_push.store(false, Ordering::SeqCst);
        Ok(json!({ "pushed": st.ahead, "summary": format!("Pushed {}", commits(st.ahead)) }))
    })
}

/// Commit every change, pull (rebasing), push. Stops at conflicts; resolving them pushes.
pub fn sync(v: &Vault) -> Result<Value, Problem> {
    let cfg = v.config();
    run(v, "sync", |b, s| {
        let st = b.status()?;
        if !st.conflicts.is_empty() {
            return Err(conflicts_problem(&st));
        }
        let committed = commit_changes(&cfg, b, s, &st, None)?;
        if !st.has_remote {
            return Ok(
                json!({ "committed": committed, "pulled": 0, "pushed": false, "conflicts": [],
                "summary": format!("Committed {}; no remote to sync with", files(committed)) }),
            );
        }
        let (pulled, conflicts) = fetch_and_rebase(b, s, &st)?;
        if !conflicts.is_empty() {
            v.git.pending_push.store(true, Ordering::SeqCst);
            return Ok(
                json!({ "committed": committed, "pulled": pulled, "pushed": false, "conflicts": conflicts,
                "summary": format!("{} in conflict: resolve them to finish the sync", files(conflicts.len())) }),
            );
        }
        let now = b.status()?;
        let pushed = now.ahead > 0 || now.upstream.is_none();
        if pushed {
            b.push(&creds(s))?;
        }
        let mut parts = vec![];
        if committed > 0 {
            parts.push(format!("committed {}", files(committed)));
        }
        if pulled > 0 {
            parts.push(format!("pulled {}", commits(pulled)));
        }
        if pushed {
            parts.push(format!("pushed {}", commits(now.ahead.max(1))));
        }
        let summary = if parts.is_empty() {
            "Up to date".to_string()
        } else {
            let s = parts.join(", ");
            s[..1].to_uppercase() + &s[1..]
        };
        Ok(
            json!({ "committed": committed, "pulled": pulled, "pushed": pushed, "conflicts": [], "summary": summary }),
        )
    })
}

/// A file as the last commit has it, for comparing.
pub fn show(v: &Vault, path: &str) -> Result<Value, Problem> {
    let s = settings(&v.config());
    let b = open(v.root(), &s)?;
    Ok(match b.show_head(path)? {
        None => json!({ "text": null, "binary": false }),
        Some(bytes) if bytes.contains(&0) => json!({ "text": null, "binary": true }),
        Some(bytes) => json!({ "text": String::from_utf8_lossy(&bytes), "binary": false }),
    })
}

/// Settle one conflicted file: its text as resolved, or deleted. When none is left, the rebase
/// carries on, and a sync that stopped for the conflicts pushes.
pub fn resolve(v: &Vault, path: &str, content: Option<&str>) -> Result<Value, Problem> {
    let abs = conflicted_path(v, path)?;
    run(v, "resolve", |b, s| {
        let st = b.status()?;
        if !st.conflicts.iter().any(|c| c == path) {
            return Err(Problem::new("git", format!("{path} is not in conflict")));
        }
        let io = |e: std::io::Error| Problem::new("git", format!("{path}: {e}"));
        match content {
            Some(text) => std::fs::write(&abs, text).map_err(io)?,
            None => match std::fs::remove_file(&abs) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(e)),
                _ => {}
            },
        }
        b.mark_resolved(path)?;
        let left = b.status()?.conflicts;
        if !left.is_empty() {
            return Ok(
                json!({ "remaining": left, "finished": false, "pushed": false,
                "summary": format!("{} still in conflict", files(left.len())) }),
            );
        }
        let again = b.continue_op(&author(s))?;
        if !again.is_empty() {
            return Ok(
                json!({ "remaining": again, "finished": false, "pushed": false,
                "summary": format!("The next commit has {} in conflict", files(again.len())) }),
            );
        }
        let pushed = v.git.pending_push.swap(false, Ordering::SeqCst);
        if pushed {
            b.push(&creds(s))?;
        }
        Ok(json!({ "remaining": [], "finished": true, "pushed": pushed,
            "summary": if pushed { "Conflicts resolved, and pushed" } else { "Conflicts resolved" } }))
    })
}

/// A conflicted file's place on disk. Settings in hidden folders (`.obsidian/`, `.ox/`) are
/// often what two devices both changed, so any path inside the vault will do, not only notes.
fn conflicted_path(v: &Vault, path: &str) -> Result<std::path::PathBuf, Problem> {
    if path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Err(Problem::new("git", format!("invalid path {path:?}")));
    }
    Ok(v.root().join(path))
}

/// A conflicted file as it is on disk, with Git's conflict markers (None: deleted here).
pub fn conflict_text(v: &Vault, path: &str) -> Result<Value, Problem> {
    let abs = conflicted_path(v, path)?;
    let s = settings(&v.config());
    let b = open(v.root(), &s)?;
    if !b.status()?.conflicts.iter().any(|c| c == path) {
        return Err(Problem::new("git", format!("{path} is not in conflict")));
    }
    Ok(match std::fs::read(&abs) {
        Ok(bytes) if bytes.contains(&0) => json!({ "text": null, "binary": true, "exists": true }),
        Ok(bytes) => {
            json!({ "text": String::from_utf8_lossy(&bytes), "binary": false, "exists": true })
        }
        Err(_) => json!({ "text": null, "binary": false, "exists": false }),
    })
}

/// Give up the rebase or merge under way: the branch goes back to before the pull.
pub fn abort(v: &Vault) -> Result<Value, Problem> {
    run(v, "abort", |b, _| {
        b.abort()?;
        v.git.pending_push.store(false, Ordering::SeqCst);
        Ok(json!({ "summary": "Gave up the pull: back to before it" }))
    })
}

/// The commit message the template gives now.
pub fn default_message(v: &Vault) -> Value {
    let cfg = v.config();
    let s = settings(&cfg);
    let n = open(v.root(), &s)
        .and_then(|b| b.status())
        .map(|st| st.changes.iter().filter(|c| !machine_file(&c.path)).count())
        .unwrap_or(0);
    json!({ "message": message(&cfg, &s.message, n) })
}

/// Run a `git` command for tests and setup (not through the plugin).
#[cfg(test)]
pub(crate) fn git_cmd(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.org")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.org")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Where a repository's settings for tests live: its own `.git/config`.
#[cfg(test)]
pub(crate) fn test_repo_config(dir: &Path) {
    for (k, val) in [
        ("user.name", "Test"),
        ("user.email", "test@example.org"),
        ("commit.gpgsign", "false"),
        ("init.defaultBranch", "main"),
        ("pull.rebase", "true"),
        ("core.hooksPath", "/dev/null"),
    ] {
        git_cmd(dir, &["config", k, val]);
    }
}

#[cfg(test)]
mod tests;
