//! The Git plugin's half in the core: the vault's repository, committed, pulled (rebasing local
//! commits on the remote's) and pushed from the Ox window, as Obsidian Git does in Obsidian. The
//! repository is set up outside Ox, or cloned from the app's welcome screen (`clone.rs`).
//!
//! Two backends do the same things: the `git` program in the vault's folder on a computer, so the
//! user's own settings and credentials (SSH keys, credential helpers) apply (`cli.rs`); and
//! libgit2 inside Ox where there is no `git` program, as on Android (`libgit.rs`), reaching
//! remotes over HTTPS with a personal access token kept on the device (`http.rs`), or over SSH
//! with the device's own key (`ssh.rs`).
//!
//! The plugin syncs one or more repositories, each a folder of the vault (`repos.rs`): the
//! vault's root, a folder at the top of its own repository, or a folder inside a bigger one.
//! Only that folder's files are staged, never another listed repository's folder or a folder
//! with a `.git` of its own, and never the machine's own files (`.ox/index.sqlite*`,
//! `.ox/workspace.json` and the rest of `MACHINE_FILES`, at any depth); `ox gitignore` keeps them
//! out for the `git` program too (`ignore.rs`). Conflicts from a pull stop the rebase with conflict
//! markers in the files; the editor resolves them one file at a time (`resolve`), and the rebase
//! then carries on, and the push that was waiting goes.
//!
//! Every path the editor sees is a vault path; the backends work in paths relative to the
//! repository's folder, which this module turns into vault paths and back.

mod cli;
pub mod clone;
mod gate;
#[cfg(feature = "libgit")]
mod http;
pub mod ignore;
#[cfg(feature = "libgit")]
mod libgit;
pub mod repos;
mod sign;
#[cfg(feature = "libgit")]
pub(crate) mod ssh;

pub use repos::Repo;

use crate::config::Config;
use crate::vault::Vault;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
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

/// When a repository syncs on its own.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Auto {
    /// Minutes between syncs while Ox is open; 0: never.
    pub every: u32,
    pub on_start: bool,
    pub when_hidden: bool,
}

/// The plugin's own settings, `[plugins.git]`: every repository's, unless it sets its own.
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
    /// network, timeout, gate (the Logbook's gate refused it) or git; over SSH also ssh_key (none
    /// here), ssh_host_new, ssh_host_changed or repository; cloning, bad_address, exists,
    /// cancelled or io.
    pub code: &'static str,
    pub message: String,
    /// The Logbook's gate's problems, by vault path, when it refused a commit or a push.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<ox_logbook::Problem>,
}

impl Problem {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Problem {
            code,
            message: message.into(),
            problems: Vec::new(),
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

/// A commit, for the panel's list and a note's history.
#[derive(Serialize, Debug, Clone, PartialEq, Default)]
pub struct Commit {
    pub id: String,
    /// Seconds since 1970.
    pub time: i64,
    pub author: String,
    pub email: String,
    pub summary: String,
    /// Those its `Co-authored-by:` trailers name, as `Name <email>`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub coauthors: Vec<String>,
}

/// Who wrote each line of a file as the last commit has it.
#[derive(Serialize, Debug, Clone, PartialEq, Default)]
pub struct Blame {
    pub commits: Vec<Commit>,
    /// For each line, its commit: an index into `commits`.
    pub lines: Vec<u32>,
}

/// The `Co-authored-by:` trailers in a commit message.
pub(crate) fn coauthors_in(message: &str) -> Vec<String> {
    message
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("co-authored-by")
                .then(|| v.trim().to_string())
        })
        .filter(|v| !v.is_empty())
        .collect()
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
    /// The last commits that changed this path ("": anything in the folder), newest first.
    fn log(&self, path: &str, limit: usize) -> Result<Vec<Commit>, Problem>;
    /// A file as a commit has it, or as its (first) parent has it (None: not there).
    fn show_at(&self, id: &str, parent: bool, path: &str) -> Result<Option<Vec<u8>>, Problem>;
    /// Who wrote each line of the file as the last commit has it (empty: not committed).
    fn blame(&self, path: &str) -> Result<Blame, Problem>;
    /// Who commits here, by the repository's Git settings (its own, then this machine's).
    fn identity(&self) -> Option<(String, String)>;
    /// The repository's history, for the Logbook's gate.
    fn history(&self) -> Box<dyn ox_logbook::source::History + '_>;
    /// The commits the remote-tracking branches point at.
    fn remote_heads(&self) -> Result<Vec<String>, Problem>;
    /// A Git setting, as the repository sees it (its own, then this machine's).
    fn setting(&self, key: &str) -> Option<String>;
    /// Whether this backend can sign with `s` (the library signs SSH keys only).
    fn signs(&self, s: &sign::Signer) -> bool {
        let _ = s;
        true
    }
}

/// A commit id as the editor sends it back: hexadecimal, so never taken for an option.
pub(crate) fn commit_id_ok(id: &str) -> bool {
    (4..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Who commits, where the repository's own settings say nothing.
#[derive(Debug, Clone, Default)]
pub(crate) struct Author {
    pub name: String,
    pub email: String,
    /// How to sign the commits made, in a repository with a logbook (OX-164).
    pub sign: Option<sign::Signer>,
}

/// Credentials for the library's transports.
#[derive(Debug, Clone, Default)]
#[cfg_attr(not(feature = "libgit"), allow(dead_code))]
pub struct Creds {
    /// For HTTPS.
    pub username: String,
    pub token: String,
    /// The folder of this device's SSH key and the servers it knows (`ssh_dir`).
    pub ssh_dir: Option<PathBuf>,
    /// Set to stop a clone.
    pub cancel: Option<Arc<AtomicBool>>,
}

static SSH_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Keep this device's SSH key in `dir` (the Android app's private storage).
pub fn set_ssh_dir(dir: PathBuf) {
    *SSH_DIR.lock() = Some(dir);
}

/// Where Ox's own Git keeps this device's SSH key: outside every vault.
pub(crate) fn ssh_dir() -> Option<PathBuf> {
    let set = SSH_DIR.lock().clone();
    set.or_else(|| crate::config::computer_dir().map(|d| d.join("ssh")))
}

/// Ox's own files that belong to this machine (its index, its layout, its record of agents'
/// changes, the command lines it approved for Send to, its running kernels), and the Agent
/// panel's conversations: never staged, not listed as changes.
/// At any depth: a repository in a folder of the vault may have been opened as a vault of its
/// own.
pub fn machine_file(path: &str) -> bool {
    let at = |p: &str| {
        MACHINE_FILES.iter().any(|f| match f.strip_suffix('*') {
            Some(prefix) => p.starts_with(prefix),
            None => p == *f,
        })
    };
    at(path) || path.match_indices('/').any(|(i, _)| at(&path[i + 1..]))
}

/// The machine's own files, from the vault's root; `*` ends a prefix, and `/*` a folder. The
/// Agent panel's conversations (`.ox/chats/`) are synced by Syncthing but never committed;
/// GitHub's cache (`.ox/github/`) is each device's own; a running kernel's connection file
/// (`.ox/kernels/`) holds the key that signs its messages. A feature with a file of the
/// machine's own adds it here: the Git panel leaves it out, and `ox gitignore` adds it to
/// `.ox/.gitignore` (`ignore.rs`).
const MACHINE_FILES: [&str; 7] = [
    ".ox/workspace.json",
    crate::agent_changes::FILE,
    crate::sendto::FILE,
    ".ox/index.sqlite*",
    ".ox/chats/*",
    ".ox/github/*",
    ".ox/kernels/*",
];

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

/// Whether Git here is the `git` program.
pub fn has_program() -> bool {
    cli_available()
}

/// libgit2, where this build of Ox has it (the `libgit` feature).
#[cfg(feature = "libgit")]
fn library(root: &Path) -> Result<Box<dyn Backend>, Problem> {
    Ok(Box::new(libgit::Lib::open(root)?))
}

#[cfg(not(feature = "libgit"))]
fn library(_: &Path) -> Result<Box<dyn Backend>, Problem> {
    Err(Problem::new(
        "not_installed",
        "This build of Ox was made without the Git plugin's own Git, and needs the git program",
    ))
}

/// Open the vault's repository with the backend the settings ask for.
pub(crate) fn open(root: &Path, s: &Settings) -> Result<Box<dyn Backend>, Problem> {
    match s.backend.as_str() {
        "library" => library(root),
        "git" if !cli_available() => Err(Problem::new(
            "not_installed",
            "The Git plugin is set to use the git program, which is not installed here",
        )),
        "git" => Ok(Box::new(cli::Cli::open(root)?)),
        _ if cli_available() => Ok(Box::new(cli::Cli::open(root)?)),
        _ => library(root),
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
    /// The Logbook's gate's problems, when it refused the operation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<ox_logbook::Problem>,
}

/// One repository's state: one operation at a time, the last one's report, a waiting push.
#[derive(Default)]
struct RepoState {
    op: Mutex<()>,
    running: Mutex<Option<&'static str>>,
    last: Mutex<Option<Report>>,
    /// A sync stopped at conflicts: push once they are resolved.
    pending_push: AtomicBool,
}

/// The plugin's state in a vault: each repository's, by folder.
#[derive(Default)]
pub struct State {
    repos: Mutex<HashMap<String, Arc<RepoState>>>,
}

impl State {
    fn of(&self, folder: &str) -> Arc<RepoState> {
        self.repos
            .lock()
            .entry(folder.to_string())
            .or_default()
            .clone()
    }
}

/// Holds a repository's lock while an operation runs.
struct Running<'a> {
    _g: parking_lot::MutexGuard<'a, ()>,
    state: &'a RepoState,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        *self.state.running.lock() = None;
    }
}

impl RepoState {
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
        let (message, problems) = match r {
            Ok(v) => (v["summary"].as_str().unwrap_or("").to_string(), Vec::new()),
            Err(p) => (p.message.clone(), p.problems.clone()),
        };
        *self.last.lock() = Some(Report {
            at,
            action,
            ok: r.is_ok(),
            message,
            problems,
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
        sign: None,
    }
}

/// The author for commits in `sc`, signing in a repository with a logbook (OX-164); and, when
/// it cannot sign there, why.
fn author_in(v: &Vault, b: &dyn Backend, sc: &Scope) -> (Author, Option<String>) {
    let mut a = author(&sc.repo.settings);
    if gate::logbooks_in(v, sc).is_empty() {
        return (a, None);
    }
    match sign::signer(b) {
        Ok(s) if b.signs(&s) => {
            a.sign = Some(s);
            (a, None)
        }
        Ok(s) => (
            a,
            Some(format!(
                "Ox's Git library signs with SSH keys, and this repository's key is {}",
                s.format
            )),
        ),
        Err(why) => (a, Some(why)),
    }
}

fn entries(n: usize) -> String {
    format!("{n} sealed entr{}", if n == 1 { "y" } else { "ies" })
}

fn creds(s: &Settings) -> Creds {
    Creds {
        username: s.username.clone(),
        token: s.token.clone(),
        ssh_dir: ssh_dir(),
        cancel: None,
    }
}

// ---------------------------------------------------------------------------------------------
// Which repository

/// The repositories the plugin syncs in this vault.
pub fn repos(v: &Vault) -> Vec<Repo> {
    repos::list(&v.config(), &v.name())
}

fn no_repos() -> Problem {
    Problem::new(
        "no_repos",
        "The Git plugin syncs no repository in this vault: add a folder in the Git panel",
    )
}

fn folder_label(folder: &str) -> String {
    if folder.is_empty() {
        "The vault's root".to_string()
    } else {
        folder.to_string()
    }
}

/// The repository an operation is for: the one named by its folder, or the only one.
pub fn pick(v: &Vault, folder: Option<&str>) -> Result<Repo, Problem> {
    let all = repos(v);
    match folder {
        Some(f) => {
            let f = repos::norm_folder(f).ok_or_else(|| {
                Problem::new("not_listed", format!("{f:?} is not a folder of the vault"))
            })?;
            all.into_iter().find(|r| r.folder == f).ok_or_else(|| {
                Problem::new(
                    "not_listed",
                    format!(
                        "{} is not one of the repositories the Git plugin syncs",
                        folder_label(&f)
                    ),
                )
            })
        }
        None => match all.len() {
            0 => Err(no_repos()),
            1 => Ok(all.into_iter().next().expect("one")),
            _ => Err(Problem::new(
                "which",
                "The Git plugin syncs several repositories: say which",
            )),
        },
    }
}

/// The repository a vault path is in: the listed one with the longest folder that holds it.
pub fn owner(v: &Vault, path: &str) -> Result<Repo, Problem> {
    repos(v)
        .into_iter()
        .filter(|r| r.holds(path))
        .max_by_key(|r| r.folder.len())
        .ok_or_else(|| {
            Problem::new(
                "not_listed",
                format!("{path} is in none of the repositories the Git plugin syncs"),
            )
        })
}

/// What an operation works with: the repository, its folder on disk, and the folders in it
/// that are other repositories' to commit.
struct Scope {
    repo: Repo,
    dir: PathBuf,
    /// Other listed repositories' folders inside this one, relative to it, with a slash.
    inner: Vec<String>,
}

impl Scope {
    fn new(v: &Vault, repo: Repo, all: &[Repo]) -> Scope {
        let inner = all
            .iter()
            .filter(|o| o.folder != repo.folder)
            .filter_map(|o| repo.rel_path(&o.folder))
            .filter(|r| !r.is_empty())
            .map(|r| format!("{r}/"))
            .collect();
        Scope {
            dir: v.root().join(&repo.folder),
            repo,
            inner,
        }
    }

    fn of(v: &Vault, repo: Repo) -> Scope {
        let all = repos(v);
        Scope::new(v, repo, &all)
    }

    fn open(&self) -> Result<Box<dyn Backend>, Problem> {
        if !self.dir.is_dir() {
            return Err(Problem::new(
                "no_folder",
                format!(
                    "{} is not a folder of the vault: take it off the Git plugin's list, or make it",
                    self.repo.folder
                ),
            ));
        }
        open(&self.dir, &self.repo.settings)
    }

    /// Whether a change (a path in the folder) is this repository's to list and commit: not
    /// the machine's own, not another listed repository's, and not a folder (a repository of
    /// its own, which Git would commit as a pointer).
    fn keeps(&self, c: &FileChange) -> bool {
        !machine_file(&c.path)
            && !c.path.ends_with('/')
            && !self.inner.iter().any(|p| c.path.starts_with(p.as_str()))
            && !(c.kind != "deleted" && self.dir.join(&c.path).is_dir())
    }

    /// The repository's status, with only its own changes.
    fn status(&self, b: &dyn Backend) -> Result<RepoStatus, Problem> {
        let mut st = b.status()?;
        st.changes.retain(|c| self.keeps(c));
        Ok(st)
    }

    fn vault_paths(&self, paths: &[String]) -> Vec<String> {
        paths.iter().map(|p| self.repo.vault_path(p)).collect()
    }
}

/// The changes the plugin commits.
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

/// Whether Syncthing also syncs this repository's `.git` (the two fight): its plugin is on, or
/// a Syncthing folder holds the repository's folder, and no `.stignore` names `.git`.
fn syncthing_too(v: &Vault, dir: &Path) -> bool {
    let synced = crate::syncthing::settings(&v.config()).enabled
        || dir.ancestors().any(|d| d.join(".stfolder").exists());
    synced && crate::syncthing::syncs_git(dir)
}

// ---------------------------------------------------------------------------------------------
// Status

/// How every repository is, for the status bar and the panel. Problems are part of the answer.
pub fn status(v: &Vault) -> Value {
    let s = settings(&v.config());
    let all = repos(v);
    let scopes: Vec<Scope> = all.iter().map(|r| Scope::new(v, r.clone(), &all)).collect();
    // Each repository's `git status` at once: they are separate processes or repositories.
    let list: Vec<Value> = std::thread::scope(|t| {
        let handles: Vec<_> = scopes
            .iter()
            .map(|sc| t.spawn(move || repo_status(v, sc)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Value::Null))
            .collect()
    });
    json!({ "enabled": s.enabled, "repos": list })
}

/// One repository's status.
pub fn status_of(v: &Vault, repo: Repo) -> Value {
    repo_status(v, &Scope::of(v, repo))
}

fn repo_status(v: &Vault, sc: &Scope) -> Value {
    let rs = v.git.of(&sc.repo.folder);
    let mut out = json!({
        "folder": sc.repo.folder,
        "name": sc.repo.name,
        "listed": sc.repo.listed,
        "auto": sc.repo.auto,
        "running": *rs.running.lock(),
        "last": *rs.last.lock(),
        "pending_push": rs.pending_push.load(Ordering::SeqCst),
        "problem": null,
    });
    let b = match sc.open() {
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
    out["syncthing"] = json!(syncthing_too(v, &sc.dir));
    // While an operation runs, the repository is in between: say so, and what it was.
    if rs.running.lock().is_some() {
        return out;
    }
    match sc.status(&*b) {
        Ok(mut st) => {
            for c in &mut st.changes {
                c.path = sc.repo.vault_path(&c.path);
                c.from = c.from.as_deref().map(|f| sc.repo.vault_path(f));
            }
            st.conflicts = sc.vault_paths(&st.conflicts);
            // An SSH remote that Ox's own Git reaches: with this device's key (`git:ssh`).
            #[cfg(feature = "libgit")]
            if b.name() == "library" {
                out["ssh"] = json!(
                    b.setting("remote.origin.url")
                        .filter(|u| ssh::parse_url(u).is_some())
                );
            }
            for (k, val) in json!(st).as_object().expect("a struct") {
                out[k] = val.clone();
            }
            // The changed notes an agent wrote, and which agents: the next commit names them.
            let changed: Vec<String> = st.changes.iter().map(|c| c.path.clone()).collect();
            let mut agents: std::collections::BTreeMap<String, Vec<String>> = Default::default();
            for c in crate::agent_changes::for_paths(v, &changed) {
                let a = agents.entry(c.path).or_default();
                if !a.contains(&c.agent) {
                    a.push(c.agent);
                }
            }
            out["agents"] = json!(agents);
        }
        Err(p) => out["problem"] = json!(p),
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Operations

/// Run an operation on a repository under its lock, report it, and read the vault again where
/// files changed.
fn run(
    v: &Vault,
    repo: Repo,
    action: &'static str,
    f: impl FnOnce(&dyn Backend, &Scope, &RepoState) -> Result<Value, Problem>,
) -> Result<Value, Problem> {
    let sc = Scope::of(v, repo);
    let rs = v.git.of(&sc.repo.folder);
    let r = {
        let _r = rs.start(action)?;
        let r = sc.open().and_then(|b| f(&*b, &sc, &rs));
        if action != "commit" && action != "push" {
            // A pull or a resolution changed files: the editors hear of them now (Android's
            // watcher may not).
            v.rescan();
        }
        r
    };
    rs.report(action, &r);
    r.map(|mut val| {
        val["repo"] = json!(sc.repo.folder);
        val["name"] = json!(sc.repo.name);
        val
    })
}

/// Commit every change in the repository's folder, with the message (else the template's).
pub fn commit(v: &Vault, repo: Repo, msg: Option<&str>) -> Result<Value, Problem> {
    let cfg = v.config();
    run(v, repo, "commit", |b, sc, _| {
        let st = sc.status(b)?;
        if !st.conflicts.is_empty() {
            return Err(conflicts_problem(&st));
        }
        let (n, notes) = commit_changes(v, &cfg, b, sc, &st, msg)?;
        let mut summary = if n == 0 {
            "Nothing to commit".to_string()
        } else {
            format!("Committed {}", files(n))
        };
        for note in &notes {
            summary.push_str(&format!("; {note}"));
        }
        Ok(json!({ "committed": n, "summary": summary, "notes": notes }))
    })
}

fn files(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

fn commits(n: usize) -> String {
    format!("{n} commit{}", if n == 1 { "" } else { "s" })
}

/// Commit every change. Notes an agent changed (`agent_changes`) get its name in a trailer and
/// are listed in the message, and the record of them is cleared. In a repository with a
/// logbook (OX-164), sealed entries still waiting for their timestamp tokens get them first,
/// so they are committed with them, and the commit is signed. Returns the number of files,
/// and notes for the summary: tokens asked for, and why a commit is not signed.
fn commit_changes(
    v: &Vault,
    cfg: &Config,
    b: &dyn Backend,
    sc: &Scope,
    st: &RepoStatus,
    msg: Option<&str>,
) -> Result<(usize, Vec<String>), Problem> {
    let s = &sc.repo.settings;
    let mut notes = Vec::new();
    let books = gate::logbooks_in(v, sc);
    let fresh;
    let mut st = st;
    if !books.is_empty() {
        match v.logbook_timestamp_in(books, &[]) {
            Ok(stamping) => {
                if !stamping.stamped.is_empty() {
                    notes.push(format!("timestamped {}", entries(stamping.stamped.len())));
                    fresh = sc.status(b)?;
                    st = &fresh;
                }
                if !stamping.waiting.is_empty() {
                    notes.push(format!(
                        "{} not yet timestamped",
                        entries(stamping.waiting.len())
                    ));
                }
            }
            Err(e) => eprintln!("ox: timestamps: {e}"),
        }
    }
    let paths = committable(st);
    if paths.is_empty() {
        return Ok((0, notes));
    }
    let n = st.changes.len();
    let text = match msg.map(str::trim).filter(|m| !m.is_empty()) {
        Some(m) => m.to_string(),
        None => message(cfg, &s.message, n),
    };
    let agent_notes: Vec<String> = paths.iter().map(|p| sc.repo.vault_path(p)).collect();
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let agents = crate::agent_changes::for_paths(v, &agent_notes);
    let text = crate::agent_changes::with_agents(&text, &agents);
    gate::lfs_ready(v, b, sc, &paths)?;
    gate::before_commit(v, b, sc, st)?;
    let (who, unsigned) = author_in(v, b, sc);
    b.commit(&paths, &text, &who)
        .map_err(|p| gate::in_vault(p, b, sc))?;
    if !agents.is_empty() {
        crate::agent_changes::forget(v, &agent_notes, started);
    }
    if let Some(why) = unsigned {
        notes.push(format!("not signed: {why}"));
    }
    Ok((n, notes))
}

/// Fetch and bring the branch up to its upstream. Local changes must be committed first.
pub fn pull(v: &Vault, repo: Repo) -> Result<Value, Problem> {
    run(v, repo, "pull", |b, sc, _| {
        let st = sc.status(b)?;
        if !st.conflicts.is_empty() {
            return Err(conflicts_problem(&st));
        }
        if st.changes.iter().any(|c| c.kind != "untracked") {
            return Err(Problem::new(
                "dirty",
                "Your changes are not committed: commit them first (git:commit), or sync (git:sync), which commits, pulls and pushes",
            ));
        }
        let (pulled, conflicts) =
            fetch_and_rebase(b, &sc.repo.settings, &st, &author_in(v, b, sc).0)?;
        Ok(json!({
            "pulled": pulled,
            "conflicts": sc.vault_paths(&conflicts),
            "summary": if !conflicts.is_empty() { format!("{} in conflict", files(conflicts.len())) } else if pulled == 0 { "Already up to date".into() } else { format!("Pulled {}", commits(pulled)) },
        }))
    })
}

fn fetch_and_rebase(
    b: &dyn Backend,
    s: &Settings,
    st: &RepoStatus,
    who: &Author,
) -> Result<(usize, Vec<String>), Problem> {
    if !st.has_remote {
        return Err(no_remote());
    }
    b.fetch(&creds(s))?;
    let after = b.status()?;
    if after.upstream.is_none() {
        return Ok((0, vec![]));
    }
    let conflicts = b.rebase(who)?;
    Ok((after.behind, conflicts))
}

fn no_remote() -> Problem {
    Problem::new(
        "no_remote",
        "This repository has no remote to sync with. Add one outside Ox: git remote add origin <url>",
    )
}

/// Push the branch.
pub fn push(v: &Vault, repo: Repo) -> Result<Value, Problem> {
    run(v, repo, "push", |b, sc, rs| {
        let st = b.status()?;
        if !st.has_remote {
            return Err(no_remote());
        }
        gate::before_push(v, b, sc, &st)?;
        b.push(&creds(&sc.repo.settings))
            .map_err(|p| gate::in_vault(p, b, sc))?;
        rs.pending_push.store(false, Ordering::SeqCst);
        Ok(json!({ "pushed": st.ahead, "summary": format!("Pushed {}", commits(st.ahead)) }))
    })
}

/// Commit every change, pull (rebasing), push. Stops at conflicts; resolving them pushes.
pub fn sync(v: &Vault, repo: Repo) -> Result<Value, Problem> {
    let cfg = v.config();
    run(v, repo, "sync", |b, sc, rs| {
        let s = &sc.repo.settings;
        let st = sc.status(b)?;
        if !st.conflicts.is_empty() {
            return Err(conflicts_problem(&st));
        }
        let (committed, notes) = commit_changes(v, &cfg, b, sc, &st, None)?;
        let with_notes = |mut summary: String| {
            for n in &notes {
                summary.push_str(&format!("; {n}"));
            }
            summary
        };
        if !st.has_remote {
            return Ok(
                json!({ "committed": committed, "pulled": 0, "pushed": false, "conflicts": [],
                "summary": with_notes(format!("Committed {}; no remote to sync with", files(committed))), "notes": notes }),
            );
        }
        let (pulled, conflicts) = fetch_and_rebase(b, s, &st, &author_in(v, b, sc).0)?;
        if !conflicts.is_empty() {
            rs.pending_push.store(true, Ordering::SeqCst);
            return Ok(
                json!({ "committed": committed, "pulled": pulled, "pushed": false, "conflicts": sc.vault_paths(&conflicts),
                "summary": format!("{} in conflict: resolve them to finish the sync", files(conflicts.len())) }),
            );
        }
        let now = b.status()?;
        let pushed = now.ahead > 0 || now.upstream.is_none();
        if pushed {
            gate::before_push(v, b, sc, &now)?;
            b.push(&creds(s)).map_err(|p| gate::in_vault(p, b, sc))?;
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
            json!({ "committed": committed, "pulled": pulled, "pushed": pushed, "conflicts": [], "summary": with_notes(summary), "notes": notes }),
        )
    })
}

/// A file (a vault path) as the last commit of its repository has it, for comparing.
pub fn show(v: &Vault, path: &str) -> Result<Value, Problem> {
    let repo = owner(v, path)?;
    let rel = repo.rel_path(path).unwrap_or(path).to_string();
    let b = Scope::of(v, repo).open()?;
    Ok(match b.show_head(&rel)? {
        None => json!({ "text": null, "binary": false }),
        Some(bytes) if bytes.contains(&0) => json!({ "text": null, "binary": true }),
        Some(bytes) => json!({ "text": String::from_utf8_lossy(&bytes), "binary": false }),
    })
}

/// Settle one conflicted file (a vault path): its text as resolved, or deleted. When none is
/// left, the rebase carries on, and a sync that stopped for the conflicts pushes.
pub fn resolve(v: &Vault, path: &str, content: Option<&str>) -> Result<Value, Problem> {
    let abs = conflicted_path(v, path)?;
    let repo = owner(v, path)?;
    let rel = repo.rel_path(path).unwrap_or(path).to_string();
    run(v, repo, "resolve", |b, sc, rs| {
        let st = b.status()?;
        if !st.conflicts.contains(&rel) {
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
        b.mark_resolved(&rel)?;
        let left = b.status()?.conflicts;
        if !left.is_empty() {
            return Ok(
                json!({ "remaining": sc.vault_paths(&left), "finished": false, "pushed": false,
                "summary": format!("{} still in conflict", files(left.len())) }),
            );
        }
        let again = b.continue_op(&author_in(v, b, sc).0)?;
        if !again.is_empty() {
            return Ok(
                json!({ "remaining": sc.vault_paths(&again), "finished": false, "pushed": false,
                "summary": format!("The next commit has {} in conflict", files(again.len())) }),
            );
        }
        let pushed = rs.pending_push.load(Ordering::SeqCst);
        if pushed {
            gate::before_push(v, b, sc, &b.status()?)?;
            rs.pending_push.store(false, Ordering::SeqCst);
            b.push(&creds(&sc.repo.settings))
                .map_err(|p| gate::in_vault(p, b, sc))?;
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

/// A conflicted file (a vault path) as it is on disk, with Git's conflict markers (None:
/// deleted here).
pub fn conflict_text(v: &Vault, path: &str) -> Result<Value, Problem> {
    let abs = conflicted_path(v, path)?;
    let repo = owner(v, path)?;
    let rel = repo.rel_path(path).unwrap_or(path).to_string();
    let b = Scope::of(v, repo).open()?;
    if !b.status()?.conflicts.contains(&rel) {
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
pub fn abort(v: &Vault, repo: Repo) -> Result<Value, Problem> {
    run(v, repo, "abort", |b, _, rs| {
        b.abort()?;
        rs.pending_push.store(false, Ordering::SeqCst);
        Ok(json!({ "summary": "Gave up the pull: back to before it" }))
    })
}

/// The commit message the template gives now.
pub fn default_message(v: &Vault, repo: Repo) -> Value {
    let cfg = v.config();
    let sc = Scope::of(v, repo);
    let n = sc
        .open()
        .and_then(|b| sc.status(&*b))
        .map(|st| st.changes.len())
        .unwrap_or(0);
    json!({ "message": message(&cfg, &sc.repo.settings.message, n) })
}

/// The last commits of a repository, or of one file or folder in it (a vault path).
pub fn log(v: &Vault, repo: Repo, path: Option<&str>, limit: usize) -> Result<Value, Problem> {
    let rel = match path {
        Some(p) => repo
            .rel_path(p)
            .ok_or_else(|| Problem::new("git", format!("{p} is not in {}", repo.name)))?
            .to_string(),
        None => String::new(),
    };
    let sc = Scope::of(v, repo);
    let b = sc.open()?;
    let mut list = b.log(&rel, limit.clamp(1, 500))?;
    crate::people::mailmap(v, Some(b.top().0)).apply(&mut list);
    Ok(json!({ "repo": sc.repo.folder, "commits": list }))
}

/// Text from a backend: None for a file that is not there, or not text.
fn text_of(bytes: Option<Vec<u8>>) -> (Option<String>, bool) {
    match bytes {
        None => (None, false),
        Some(b) if b.contains(&0) => (None, true),
        Some(b) => (Some(String::from_utf8_lossy(&b).into_owned()), false),
    }
}

/// A note as a commit left it, and as it was before (its first parent's), for its history.
pub fn version(v: &Vault, path: &str, id: &str) -> Result<Value, Problem> {
    let repo = owner(v, path)?;
    let rel = repo.rel_path(path).unwrap_or(path).to_string();
    let b = Scope::of(v, repo).open()?;
    let (after, a_bin) = text_of(b.show_at(id, false, &rel)?);
    let (before, b_bin) = text_of(b.show_at(id, true, &rel)?);
    Ok(json!({ "before": before, "after": after, "binary": a_bin || b_bin }))
}

/// Who wrote each line of a note as its last commit has it, with that text (to match the lines
/// to the note now) and who you are (for the lines not committed yet).
pub fn blame(v: &Vault, path: &str) -> Result<Value, Problem> {
    let repo = owner(v, path)?;
    let rel = repo.rel_path(path).unwrap_or(path).to_string();
    let b = Scope::of(v, repo).open()?;
    let mut bl = b.blame(&rel)?;
    let (text, binary) = text_of(b.show_head(&rel)?);
    crate::people::mailmap(v, Some(b.top().0)).apply(&mut bl.commits);
    Ok(json!({
        "commits": bl.commits,
        "lines": bl.lines,
        "text": text,
        "binary": binary,
        "me": crate::people::me(v, Some(path)),
    }))
}

/// Who commits, for `people::me`.
pub struct Identity {
    /// The repository's Git settings (its own, then this machine's), else this machine's.
    pub git: Option<(String, String)>,
    /// The repository's top folder, where Git reads its `.mailmap`.
    pub top: Option<PathBuf>,
    /// The Git plugin's author settings: the repository's own, else the plugin's.
    pub author: (String, String),
}

/// Who commits in the repository that holds `path` (else the vault root's, else the first on
/// the list); where there is none, by this machine's Git settings.
pub fn identity(v: &Vault, path: Option<&str>) -> Identity {
    let all = repos(v);
    let repo = path
        .and_then(|p| {
            all.iter()
                .filter(|r| r.holds(p))
                .max_by_key(|r| r.folder.len())
        })
        .or_else(|| all.iter().find(|r| r.folder.is_empty()))
        .or_else(|| all.first())
        .cloned();
    let s = repo
        .as_ref()
        .map(|r| r.settings.clone())
        .unwrap_or_else(|| settings(&v.config()));
    let mut out = Identity {
        git: None,
        top: None,
        author: (s.author_name.clone(), s.author_email.clone()),
    };
    if let Some(r) = repo
        && let Ok(b) = Scope::of(v, r).open()
    {
        out.top = Some(b.top().0.to_path_buf());
        out.git = b.identity();
    }
    if out.git.is_none() {
        out.git = machine_identity();
    }
    out
}

#[cfg(test)]
thread_local! {
    /// Tests that must not see the machine's own `~/.gitconfig`.
    pub(crate) static NO_MACHINE_IDENTITY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// This machine's Git settings (`~/.gitconfig` and the like), read without a repository.
fn machine_identity() -> Option<(String, String)> {
    #[cfg(test)]
    if NO_MACHINE_IDENTITY.with(|c| c.get()) {
        return None;
    }
    #[cfg(feature = "libgit")]
    {
        let cfg = git2::Config::open_default().ok()?;
        let name = cfg
            .get_string("user.name")
            .ok()
            .filter(|n| !n.trim().is_empty())?;
        Some((name, cfg.get_string("user.email").unwrap_or_default()))
    }
    #[cfg(not(feature = "libgit"))]
    {
        let get = |k: &str| {
            let out = std::process::Command::new("git")
                .args(["config", "--global", "--get", k])
                .output()
                .ok()?;
            let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
            (out.status.success() && !v.is_empty()).then_some(v)
        };
        Some((get("user.name")?, get("user.email").unwrap_or_default()))
    }
}

// ---------------------------------------------------------------------------------------------
// The list

/// The list, each repository's own settings, and the folders with a `.git` not on it yet.
pub fn list_repos(v: &Vault) -> Value {
    let cfg = v.config();
    let all = repos(v);
    let listed: Vec<Value> = all
        .iter()
        .map(|r| {
            let mut x = json!(r);
            x["own"] = repos::own_settings(&cfg, &r.folder);
            x
        })
        .collect();
    let candidates: Vec<String> = repos::candidates(v.root())
        .into_iter()
        .filter(|c| !all.iter().any(|r| r.listed && r.folder == *c))
        .collect();
    let has_list = all.iter().any(|r| r.listed) || all.is_empty();
    json!({ "repos": listed, "candidates": candidates, "has_list": has_list })
}

/// Add a repository to the list, change its settings, or take it off. `values` go to the vault
/// (`repos::REPO_KEYS`); `device` to this device's own settings (`repos::DEVICE_REPO_KEYS`).
pub fn set_repo(
    v: &Vault,
    folder: &str,
    values: &serde_json::Map<String, Value>,
    device: &serde_json::Map<String, Value>,
    remove: bool,
) -> Result<Value, Problem> {
    let bad = |m: String| Problem::new("invalid", m);
    let folder = repos::norm_folder(folder)
        .ok_or_else(|| bad(format!("{folder:?} is not a folder of the vault")))?;
    if !remove && !v.root().join(&folder).is_dir() {
        return Err(bad(format!(
            "{} is not a folder of the vault",
            folder_label(&folder)
        )));
    }
    if remove || !values.is_empty() || !repos(v).iter().any(|r| r.listed && r.folder == folder) {
        let path = ".ox/config.toml";
        let current = std::fs::read_to_string(v.root().join(path)).ok();
        let root_in_repo = v.root().ancestors().any(|d| d.join(".git").exists());
        let text = repos::with_repo(current.as_deref(), &folder, values, remove, root_in_repo)
            .map_err(bad)?;
        v.write(path, &text, None, true)
            .map_err(|e| Problem::new("git", e.to_string()))?;
    }
    if !device.is_empty() {
        let file = v.local().file().ok_or_else(|| {
            bad("this device has no folder for its own settings (set HOME)".into())
        })?;
        let current = std::fs::read_to_string(&file).ok().or_else(|| {
            v.local()
                .device_dir
                .is_none()
                .then(|| crate::config::COMPUTER_FILE_HEADER.to_string())
        });
        let text = repos::with_device(current.as_deref(), &folder, device).map_err(bad)?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Problem::new("git", e.to_string()))?;
        }
        std::fs::write(&file, text).map_err(|e| Problem::new("git", e.to_string()))?;
    }
    v.reload_config();
    Ok(list_repos(v))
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
