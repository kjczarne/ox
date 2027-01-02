//! The Git plugin through the `git` program in the vault's folder: the user's own settings,
//! credential helpers and SSH keys apply. Commands never wait for a password: prompts are off,
//! they run without a terminal (their own session), and each has a time limit.

use super::clone::{Job, Progress};
use super::{
    Author, Backend, Blame, Commit, Creds, FileChange, Problem, RepoStatus, commit_id_ok, to_vault,
};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LOCAL: Duration = Duration::from_secs(60);
const NETWORK: Duration = Duration::from_secs(300);

pub(crate) fn available() -> bool {
    Command::new("git")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub(crate) struct Cli {
    root: PathBuf,
    top: PathBuf,
    git_dir: PathBuf,
    prefix: String,
}

struct Out {
    ok: bool,
    stdout: Vec<u8>,
    stderr: String,
}

impl Out {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim_end().to_string()
    }
}

/// Start the command without a terminal, in a session it leads.
fn own_session(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid is async-signal-safe. Without a controlling terminal, ssh cannot
        // stop to ask for a passphrase.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    #[cfg(not(unix))]
    let _ = cmd;
}

fn run(
    dir: &Path,
    args: &[&str],
    input: Option<Vec<u8>>,
    timeout: Duration,
) -> Result<Out, Problem> {
    let mut cmd = Command::new("git");
    cmd.arg("--literal-pathspecs")
        .args(args)
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("GIT_SEQUENCE_EDITOR", "true")
        .env("GIT_MERGE_AUTOEDIT", "no")
        .env("LC_ALL", "C")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if args.first() == Some(&"status") {
        cmd.env("GIT_OPTIONAL_LOCKS", "0");
    }
    own_session(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| Problem::new("not_installed", format!("Could not run git: {e}")))?;
    if let (Some(data), Some(mut stdin)) = (input, child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = stdin.write_all(&data);
        });
    }
    let mut so = child.stdout.take().expect("piped");
    let mut se = child.stderr.take().expect("piped");
    let out_t = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = so.read_to_end(&mut b);
        b
    });
    let err_t = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = se.read_to_end(&mut b);
        b
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Problem::new(
                    "timeout",
                    format!(
                        "git {} took longer than {} s (is it waiting for a password?)",
                        args.first().unwrap_or(&""),
                        timeout.as_secs()
                    ),
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(Problem::new("git", e.to_string())),
        }
    };
    Ok(Out {
        ok: status.success(),
        stdout: out_t.join().unwrap_or_default(),
        stderr: String::from_utf8_lossy(&err_t.join().unwrap_or_default())
            .trim()
            .to_string(),
    })
}

/// A line of `git clone --progress`: `Receiving objects:  45% (450/1000), 1.20 MiB | 2 MiB/s`.
fn clone_progress(line: &str) -> Option<Progress> {
    let (name, rest) = line.split_once(':')?;
    let phase = match name.trim() {
        "Receiving objects" => "receive",
        "Resolving deltas" => "resolve",
        "Updating files" => "files",
        _ => return None,
    };
    let (done, total) = rest.split_once('(')?.1.split_once(')')?.0.split_once('/')?;
    Some(Progress {
        phase,
        done: done.parse().ok()?,
        total: total.parse().ok()?,
        bytes: 0,
    })
}

/// Clone `url` into the new folder `dest` (`clone.rs`), with the user's own settings and keys. It
/// takes as long as it takes; cancelling stops it.
pub(crate) fn clone(url: &str, dest: &Path, job: &Job) -> Result<(), Problem> {
    let mut cmd = Command::new("git");
    cmd.args(["clone", "--progress", "--"])
        .arg(url)
        .arg(dest)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    own_session(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| Problem::new("not_installed", format!("Could not run git: {e}")))?;
    let mut err = child.stderr.take().expect("piped");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut b = [0; 4096];
        while let Ok(n @ 1..) = err.read(&mut b) {
            if tx.send(b[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let (mut line, mut said) = (vec![], String::new());
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(bytes) => {
                for c in bytes {
                    if c != b'\r' && c != b'\n' {
                        line.push(c);
                        continue;
                    }
                    let l = String::from_utf8_lossy(&line).trim().to_string();
                    line.clear();
                    if let Some(p) = clone_progress(&l) {
                        *job.progress.lock() = p;
                    } else if c == b'\n' && !l.is_empty() && !l.starts_with("Cloning into") {
                        said.push_str(&l);
                        said.push('\n');
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if job.cancelled() {
            // Its helpers (ssh, index-pack) too: the whole session it leads.
            #[cfg(unix)]
            // SAFETY: the group is the child's own, which has not been waited for.
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGTERM);
            }
            #[cfg(not(unix))]
            let _ = child.kill();
            let _ = child.wait();
            return Err(Problem::new("cancelled", "Cancelled"));
        }
    }
    let status = child
        .wait()
        .map_err(|e| Problem::new("git", e.to_string()))?;
    if status.success() {
        return Ok(());
    }
    if said.contains("Host key verification failed") {
        return Err(Problem::new(
            "ssh_host_new",
            format!(
                "SSH does not know this server yet, or its key has changed. Connect to it once in a terminal (ssh -T git@<host>) to check and accept it, then try again ({})",
                said.trim()
            ),
        ));
    }
    Err(network_problem("clone", said.trim()))
}

/// What a failed network command's message means.
fn network_problem(what: &str, stderr: &str) -> Problem {
    let s = stderr.to_ascii_lowercase();
    let code = if s.contains("[rejected]")
        || s.contains("non-fast-forward")
        || s.contains("fetch first")
    {
        "rejected"
    } else if s.contains("authentication failed")
        || s.contains("could not read username")
        || s.contains("could not read password")
        || s.contains("permission denied")
        || s.contains("terminal prompts disabled")
        || s.contains("403")
    {
        "auth"
    } else if s.contains("could not resolve host")
        || s.contains("unable to access")
        || s.contains("connection refused")
        || s.contains("network is unreachable")
        || s.contains("timed out")
        || s.contains("could not read from remote")
    {
        "network"
    } else {
        "git"
    };
    let msg = match code {
        "rejected" => format!(
            "The remote has commits this branch has not: sync (git:sync) to pull them first. ({stderr})"
        ),
        "auth" => format!("Git could not log in to the remote to {what}: {stderr}"),
        "network" => format!("Git could not reach the remote to {what}: {stderr}"),
        _ => format!("git {what} failed: {stderr}"),
    };
    Problem::new(code, msg)
}

impl Cli {
    pub(crate) fn open(root: &Path) -> Result<Cli, Problem> {
        let out = run(
            root,
            &[
                "rev-parse",
                "--show-toplevel",
                "--absolute-git-dir",
                "--show-prefix",
            ],
            None,
            LOCAL,
        )?;
        if !out.ok {
            return Err(Problem::new(
                "no_repo",
                "The vault is not in a Git repository. Make one outside Ox (git init, and a remote to sync with), then come back",
            ));
        }
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let mut lines = text.lines();
        let top = PathBuf::from(lines.next().unwrap_or_default());
        let git_dir = PathBuf::from(lines.next().unwrap_or_default());
        let prefix = lines.next().unwrap_or("").to_string();
        Ok(Cli {
            root: root.to_path_buf(),
            top,
            git_dir,
            prefix,
        })
    }

    fn git(&self, args: &[&str]) -> Result<Out, Problem> {
        run(&self.root, args, None, LOCAL)
    }

    /// `git` signing every commit it makes as `who` says (OX-164).
    fn git_as(&self, who: &Author, args: &[&str]) -> Result<Out, Problem> {
        let mut all: Vec<String> = who
            .sign
            .as_ref()
            .map(super::sign::git_args)
            .unwrap_or_default();
        all.extend(args.iter().map(|a| a.to_string()));
        let refs: Vec<&str> = all.iter().map(String::as_str).collect();
        run(&self.root, &refs, None, LOCAL)
    }

    fn git_ok(&self, args: &[&str]) -> Result<Out, Problem> {
        let out = self.git(args)?;
        if out.ok {
            Ok(out)
        } else {
            Err(Problem::new(
                "git",
                format!("git {} failed: {}", args.join(" "), out.stderr),
            ))
        }
    }

    fn repo_path(&self, vault_path: &str) -> String {
        format!("{}{vault_path}", self.prefix)
    }

    /// Paths for `--pathspec-from-file`, which are relative to the vault's folder (where git
    /// runs), like the vault's own.
    fn paths_input(&self, paths: &[String]) -> Vec<u8> {
        let mut b = vec![];
        for p in paths {
            b.extend_from_slice(p.as_bytes());
            b.push(0);
        }
        b
    }

    fn operation(&self) -> Option<&'static str> {
        if self.git_dir.join("rebase-merge").exists() || self.git_dir.join("rebase-apply").exists()
        {
            Some("rebase")
        } else if self.git_dir.join("MERGE_HEAD").exists() {
            Some("merge")
        } else {
            None
        }
    }

    fn config(&self, key: &str) -> Option<String> {
        self.git(&["config", "--get", key])
            .ok()
            .filter(|o| o.ok)
            .map(|o| o.text())
            .filter(|t| !t.is_empty())
    }

    fn current_branch(&self) -> Result<String, Problem> {
        let out = self.git(&["symbolic-ref", "--quiet", "--short", "HEAD"])?;
        if out.ok {
            Ok(out.text())
        } else {
            Err(Problem::new(
                "git",
                "The repository is not on a branch (HEAD is detached): check out one outside Ox",
            ))
        }
    }

    fn remotes(&self) -> Vec<String> {
        self.git(&["remote"])
            .map(|o| o.text().lines().map(str::to_string).collect())
            .unwrap_or_default()
    }
}

/// Parse `git status --porcelain=v2 --branch -z`.
fn parse_status(out: &[u8], prefix: &str) -> RepoStatus {
    let text = String::from_utf8_lossy(out);
    let mut st = RepoStatus::default();
    let mut fields = text.split('\0').peekable();
    let kind_of = |xy: &str| -> &'static str {
        let mut c = xy.chars();
        let (x, y) = (c.next().unwrap_or('.'), c.next().unwrap_or('.'));
        let k = if y != '.' { y } else { x };
        match k {
            'A' => "added",
            'D' => "deleted",
            'R' => "renamed",
            'C' => "added",
            'T' => "typechange",
            _ => "modified",
        }
    };
    while let Some(f) = fields.next() {
        if let Some(h) = f.strip_prefix("# ") {
            let (k, v) = h.split_once(' ').unwrap_or((h, ""));
            match k {
                "branch.head" if v != "(detached)" => st.branch = Some(v.to_string()),
                "branch.upstream" => st.upstream = Some(v.to_string()),
                "branch.ab" => {
                    for part in v.split(' ') {
                        if let Some(n) = part.strip_prefix('+') {
                            st.ahead = n.parse().unwrap_or(0);
                        } else if let Some(n) = part.strip_prefix('-') {
                            st.behind = n.parse().unwrap_or(0);
                        }
                    }
                }
                _ => {}
            }
        } else if let Some(rest) = f.strip_prefix("1 ") {
            let parts: Vec<&str> = rest.splitn(8, ' ').collect();
            if let (Some(xy), Some(p)) = (parts.first(), parts.get(7))
                && let Some(path) = to_vault(prefix, p)
            {
                st.changes.push(FileChange {
                    path,
                    kind: kind_of(xy),
                    from: None,
                });
            }
        } else if let Some(rest) = f.strip_prefix("2 ") {
            let parts: Vec<&str> = rest.splitn(9, ' ').collect();
            let orig = fields.next().unwrap_or("");
            if let (Some(xy), Some(p)) = (parts.first(), parts.get(8))
                && let Some(path) = to_vault(prefix, p)
            {
                st.changes.push(FileChange {
                    path,
                    kind: kind_of(xy),
                    from: to_vault(prefix, orig),
                });
            }
        } else if let Some(rest) = f.strip_prefix("u ") {
            let parts: Vec<&str> = rest.splitn(10, ' ').collect();
            if let Some(path) = parts.get(9).and_then(|p| to_vault(prefix, p)) {
                st.conflicts.push(path);
            }
        } else if let Some(p) = f.strip_prefix("? ")
            && let Some(path) = to_vault(prefix, p)
        {
            st.changes.push(FileChange {
                path,
                kind: "untracked",
                from: None,
            });
        }
    }
    st
}

impl Backend for Cli {
    fn name(&self) -> &'static str {
        "git"
    }

    fn top(&self) -> (&Path, &str) {
        (&self.top, &self.prefix)
    }

    fn status(&self) -> Result<RepoStatus, Problem> {
        let out = self.git_ok(&[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
            "--",
            ".",
        ])?;
        let mut st = parse_status(&out.stdout, &self.prefix);
        st.operation = self.operation();
        if st.branch.is_none() && st.operation == Some("rebase") {
            st.branch = super::rebasing_branch(&self.git_dir);
        }
        st.has_remote = !self.remotes().is_empty();
        Ok(st)
    }

    fn commit(&self, paths: &[String], message: &str, author: &Author) -> Result<(), Problem> {
        let add = run(
            &self.root,
            &["add", "-A", "--pathspec-from-file=-", "--pathspec-file-nul"],
            Some(self.paths_input(paths)),
            LOCAL,
        )?;
        if !add.ok {
            return Err(Problem::new(
                "git",
                format!("git add failed: {}", add.stderr),
            ));
        }
        let mut args: Vec<String> = author
            .sign
            .as_ref()
            .map(super::sign::git_args)
            .unwrap_or_default();
        if self.config("user.name").is_none() && !author.name.is_empty() {
            args.extend(["-c".into(), format!("user.name={}", author.name)]);
            let email = if author.email.is_empty() {
                "ox@localhost".to_string()
            } else {
                author.email.clone()
            };
            args.extend(["-c".into(), format!("user.email={email}")]);
        }
        args.extend(
            [
                "commit",
                "-q",
                "-m",
                message,
                "--pathspec-from-file=-",
                "--pathspec-file-nul",
            ]
            .map(String::from),
        );
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = run(&self.root, &refs, Some(self.paths_input(paths)), LOCAL)?;
        if out.ok {
            return Ok(());
        }
        if out.stderr.contains("Please tell me who you are") || out.stderr.contains("empty ident") {
            return Err(Problem::new(
                "no_identity",
                "Git does not know who you are: set user.name and user.email (git config --global), or the author in the Git plugin's options",
            ));
        }
        if let Some(p) = super::gate::refusal_in("commit", &out.stderr) {
            return Err(p);
        }
        if let Some(s) = &author.sign
            && (out.stderr.contains("failed to sign") || out.stderr.contains("gpg failed"))
        {
            return Err(Problem::new(
                "sign",
                format!(
                    "Could not sign the commit with {}: {}. Add the key to the SSH agent (ssh-add), or set commit.gpgsign = false in the repository to commit unsigned (the Logbook's gate then warns)",
                    s.key, out.stderr
                ),
            ));
        }
        Err(Problem::new(
            "git",
            format!("git commit failed: {}", out.stderr),
        ))
    }

    fn fetch(&self, _: &Creds) -> Result<(), Problem> {
        let out = run(&self.root, &["fetch", "--quiet"], None, NETWORK)?;
        if out.ok {
            Ok(())
        } else {
            Err(network_problem("fetch", &out.stderr))
        }
    }

    fn rebase(&self, who: &Author) -> Result<Vec<String>, Problem> {
        let st = self.status()?;
        if st.upstream.is_none() || st.behind == 0 {
            return Ok(vec![]);
        }
        let out = self.git_as(who, &["rebase", "--quiet", "@{upstream}"])?;
        if out.ok {
            return Ok(vec![]);
        }
        let after = self.status()?;
        if !after.conflicts.is_empty() {
            return Ok(after.conflicts);
        }
        Err(Problem::new(
            "git",
            format!("git rebase failed: {}", out.stderr),
        ))
    }

    fn push(&self, _: &Creds) -> Result<(), Problem> {
        let branch = self.current_branch()?;
        let remote = self.config(&format!("branch.{branch}.remote"));
        let merge = self.config(&format!("branch.{branch}.merge"));
        let out = match (remote, merge) {
            (Some(r), Some(m)) => run(
                &self.root,
                &["push", "--quiet", &r, &format!("HEAD:{m}")],
                None,
                NETWORK,
            )?,
            _ => {
                let remotes = self.remotes();
                let r = remotes
                    .iter()
                    .find(|r| *r == "origin")
                    .or(remotes.first())
                    .cloned()
                    .ok_or_else(|| {
                        Problem::new("no_remote", "This repository has no remote to push to")
                    })?;
                run(
                    &self.root,
                    &["push", "--quiet", "-u", &r, "HEAD"],
                    None,
                    NETWORK,
                )?
            }
        };
        if out.ok {
            Ok(())
        } else {
            // A hook's or the remote's gate says why, in lines of its own.
            Err(super::gate::refusal_in("push", &out.stderr)
                .unwrap_or_else(|| network_problem("push", &out.stderr)))
        }
    }

    fn show_head(&self, path: &str) -> Result<Option<Vec<u8>>, Problem> {
        let out = self.git(&["show", &format!("HEAD:{}", self.repo_path(path))])?;
        Ok(out.ok.then_some(out.stdout))
    }

    fn mark_resolved(&self, path: &str) -> Result<(), Problem> {
        self.git_ok(&["add", "-A", "--", path])?;
        Ok(())
    }

    fn continue_op(&self, who: &Author) -> Result<Vec<String>, Problem> {
        match self.operation() {
            Some("rebase") => {
                let mut args = ["rebase", "--continue"];
                for _ in 0..1000 {
                    let out = self.git_as(who, &args)?;
                    let st = self.status()?;
                    if !st.conflicts.is_empty() {
                        return Ok(st.conflicts);
                    }
                    if out.ok && st.operation.is_none() {
                        return Ok(vec![]);
                    }
                    // A commit the resolution left empty (its change was the remote's already).
                    let e = out.stderr.to_ascii_lowercase();
                    if !out.ok
                        && (e.contains("no changes")
                            || e.contains("nothing to commit")
                            || e.contains("now empty"))
                    {
                        args = ["rebase", "--skip"];
                    } else if !out.ok {
                        return Err(Problem::new(
                            "git",
                            format!("git rebase failed: {}", out.stderr),
                        ));
                    } else {
                        args = ["rebase", "--continue"];
                    }
                }
                Err(Problem::new("git", "The rebase did not finish"))
            }
            Some(_) => {
                let out = self.git_as(who, &["commit", "--no-edit", "-q"])?;
                if !out.ok {
                    return Err(Problem::new(
                        "git",
                        format!("git commit failed: {}", out.stderr),
                    ));
                }
                Ok(vec![])
            }
            None => Ok(vec![]),
        }
    }

    fn abort(&self) -> Result<(), Problem> {
        match self.operation() {
            Some("rebase") => self.git_ok(&["rebase", "--abort"]).map(|_| ()),
            Some(_) => self.git_ok(&["merge", "--abort"]).map(|_| ()),
            None => Ok(()),
        }
    }

    fn log(&self, path: &str, limit: usize) -> Result<Vec<Commit>, Problem> {
        let n = format!("-n{limit}");
        let spec = if path.is_empty() { "." } else { path };
        let out = self.git(&[
            "log",
            "--no-color",
            &n,
            "--format=%H%x1f%at%x1f%an%x1f%ae%x1f%s%x1f%(trailers:key=Co-authored-by,valueonly,separator=%x1d)%x1e",
            "--",
            spec,
        ])?;
        if !out.ok {
            // A repository with no commits yet has no history.
            if !self
                .git(&["rev-parse", "--verify", "-q", "HEAD"])
                .is_ok_and(|o| o.ok)
            {
                return Ok(vec![]);
            }
            return Err(Problem::new(
                "git",
                format!("git log failed: {}", out.stderr),
            ));
        }
        Ok(parse_log(&String::from_utf8_lossy(&out.stdout)))
    }

    fn show_at(&self, id: &str, parent: bool, path: &str) -> Result<Option<Vec<u8>>, Problem> {
        if !commit_id_ok(id) {
            return Err(Problem::new("git", format!("{id} is not a commit")));
        }
        let rev = if parent {
            format!("{id}^")
        } else {
            id.to_string()
        };
        let out = self.git(&["show", &format!("{rev}:{}", self.repo_path(path))])?;
        Ok(out.ok.then_some(out.stdout))
    }

    fn blame(&self, path: &str) -> Result<Blame, Problem> {
        let out = self.git(&["blame", "--porcelain", "HEAD", "--", path])?;
        if !out.ok {
            // Not committed yet (or no commits at all): every line is new.
            if self.show_head(path)?.is_none() {
                return Ok(Blame::default());
            }
            return Err(Problem::new(
                "git",
                format!("git blame failed: {}", out.stderr),
            ));
        }
        let mut b = parse_blame(&String::from_utf8_lossy(&out.stdout));
        // The porcelain has no trailers: the co-authors from the commits themselves.
        for chunk in b.commits.chunks_mut(200) {
            let mut args = vec![
                "log",
                "--no-walk",
                "--format=%H%x1f%(trailers:key=Co-authored-by,valueonly,separator=%x1d)%x1e",
            ];
            let ids: Vec<String> = chunk.iter().map(|c| c.id.clone()).collect();
            args.extend(ids.iter().map(String::as_str));
            let out = self.git(&args)?;
            if !out.ok {
                continue;
            }
            for rec in String::from_utf8_lossy(&out.stdout).split('\x1e') {
                let Some((id, co)) = rec.trim_start_matches('\n').split_once('\x1f') else {
                    continue;
                };
                if let Some(c) = chunk.iter_mut().find(|c| c.id == id) {
                    c.coauthors = co
                        .split('\x1d')
                        .map(str::trim)
                        .filter(|x| !x.is_empty())
                        .map(str::to_string)
                        .collect();
                }
            }
        }
        Ok(b)
    }

    fn history(&self) -> Box<dyn ox_logbook::source::History + '_> {
        Box::new(ox_logbook::source::GitProgram(self.top.clone()))
    }

    fn remote_heads(&self) -> Result<Vec<String>, Problem> {
        let out = self.git(&["for-each-ref", "--format=%(objectname)", "refs/remotes/"])?;
        Ok(out.text().lines().map(str::to_string).collect())
    }

    fn setting(&self, key: &str) -> Option<String> {
        self.config(key)
    }

    fn identity(&self) -> Option<(String, String)> {
        let name = self.config("user.name")?;
        Some((name, self.config("user.email").unwrap_or_default()))
    }
}

/// Parse `git log` with the format above: fields split by 0x1f, commits by 0x1e, and the
/// co-authors by 0x1d.
fn parse_log(text: &str) -> Vec<Commit> {
    text.split('\x1e')
        .filter_map(|rec| {
            let mut f = rec.trim_start_matches('\n').split('\x1f');
            let id = f.next().filter(|s| !s.is_empty())?.to_string();
            Some(Commit {
                id,
                time: f.next()?.parse().unwrap_or(0),
                author: f.next()?.to_string(),
                email: f.next()?.to_string(),
                summary: f.next().unwrap_or("").to_string(),
                coauthors: f
                    .next()
                    .unwrap_or("")
                    .split('\x1d')
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .map(str::to_string)
                    .collect(),
            })
        })
        .collect()
}

/// Parse `git blame --porcelain`: a header (the commit, its line, the line now) before each
/// line, the commit's details the first time it comes, then the line itself after a tab.
fn parse_blame(text: &str) -> Blame {
    let mut b = Blame::default();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut cur: Option<(usize, usize)> = None;
    for line in text.lines() {
        if line.starts_with('\t') {
            if let Some((c, n)) = cur {
                if b.lines.len() < n {
                    b.lines.resize(n, 0);
                }
                b.lines[n - 1] = c as u32;
            }
            continue;
        }
        let mut words = line.splitn(2, ' ');
        let (key, rest) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        if key.len() >= 40 && key.bytes().all(|x| x.is_ascii_hexdigit()) {
            let n: usize = rest
                .split(' ')
                .nth(1)
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            let c = *index.entry(key.to_string()).or_insert_with(|| {
                b.commits.push(Commit {
                    id: key.to_string(),
                    ..Commit::default()
                });
                b.commits.len() - 1
            });
            cur = (n > 0).then_some((c, n));
            continue;
        }
        let Some(c) = cur.map(|(c, _)| &mut b.commits[c]) else {
            continue;
        };
        match key {
            "author" => c.author = rest.to_string(),
            "author-mail" => {
                c.email = rest
                    .trim_start_matches('<')
                    .trim_end_matches('>')
                    .to_string()
            }
            "author-time" => c.time = rest.parse().unwrap_or(0),
            "summary" => c.summary = rest.to_string(),
            _ => {}
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_v2() {
        let out = "# branch.oid 1234\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
            1 .M N... 100644 100644 100644 aaa bbb notes/A note.md\0\
            2 R. N... 100644 100644 100644 aaa bbb R100 notes/New name.md\0notes/Old name.md\0\
            u UU N... 100644 100644 100644 100644 a b c notes/Clash.md\0\
            1 .D N... 100644 100644 000000 aaa aaa other/Outside.md\0\
            ? notes/Fresh.md\0";
        let st = parse_status(out.as_bytes(), "notes/");
        assert_eq!(st.branch.as_deref(), Some("main"));
        assert_eq!(st.upstream.as_deref(), Some("origin/main"));
        assert_eq!((st.ahead, st.behind), (2, 1));
        assert_eq!(
            st.changes,
            [
                FileChange {
                    path: "A note.md".into(),
                    kind: "modified",
                    from: None
                },
                FileChange {
                    path: "New name.md".into(),
                    kind: "renamed",
                    from: Some("Old name.md".into())
                },
                FileChange {
                    path: "Fresh.md".into(),
                    kind: "untracked",
                    from: None
                },
            ]
        );
        assert_eq!(st.conflicts, ["Clash.md"]);
        let detached = parse_status(b"# branch.oid 1234\0# branch.head (detached)\0", "");
        assert_eq!(detached.branch, None);
    }
}
