//! The Git plugin through libgit2, inside Ox: where there is no `git` program (Android). Remotes
//! are reached over HTTPS with a token (`http.rs`), over SSH with the device's key (`ssh.rs`), or
//! on the same device by path. A pull
//! rebases local commits as `git rebase` does. A rebase stopped at conflicts is carried on by
//! the library: libgit2 keeps its state in the older form (`rebase-merge` without a todo list),
//! which today's `git` does not read, so one device should not switch backends in the middle of
//! one.

use super::clone::{Job, Progress};
use super::sign::Signer;
use super::{
    Author, Backend, Blame, Commit, Creds, FileChange, Problem, RepoStatus, coauthors_in,
    commit_id_ok, to_vault,
};
use git2::build::CheckoutBuilder;
use git2::{
    BranchType, ErrorClass, ErrorCode, FetchOptions, PushOptions, Rebase, RebaseOptions,
    RemoteCallbacks, Repository, RepositoryState, ResetType, Signature, Status, StatusOptions,
};
use ox_logbook::source::{Change, History, Listed};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub(crate) struct Lib {
    top: PathBuf,
    prefix: String,
    repo: Repository,
}

fn ge(e: git2::Error) -> Problem {
    Problem::new("git", e.message().to_string())
}

/// What a failed fetch or push means.
fn network_problem(what: &str, e: git2::Error) -> Problem {
    if let Some(p) = super::ssh::take_problem() {
        return p;
    }
    let m = e.message().to_string();
    let l = m.to_ascii_lowercase();
    let code = if l.contains("unsupported url protocol") || l.contains("unsupported protocol") {
        return Problem::new(
            "network",
            format!(
                "Ox reaches Git remotes over HTTPS and SSH here: give the remote an https:// or ssh:// address ({m})"
            ),
        );
    } else if l.contains("authentication") || l.contains("401") || l.contains("403") {
        "auth"
    } else if matches!(e.class(), ErrorClass::Net | ErrorClass::Http)
        || l.contains("could not reach")
        || l.contains("failed to connect")
        || l.contains("failed to resolve")
    {
        "network"
    } else if l.contains("non-fast-forward") || l.contains("rejected") || l.contains("fetch first")
    {
        "rejected"
    } else {
        "git"
    };
    let msg = match code {
        "auth" => format!(
            "The remote refused the login to {what}: check the user name and token in the Git plugin's options ({m})"
        ),
        "network" => format!("Could not reach the remote to {what}: {m}"),
        "rejected" => format!(
            "The remote has commits this branch has not: sync (git:sync) to pull them first ({m})"
        ),
        _ => format!("{what} failed: {m}"),
    };
    Problem::new(code, msg)
}

/// On Android, files in shared storage belong to whichever user the storage layer reports, never
/// to the app, so libgit2's check that the repository belongs to the current user would refuse
/// every vault there. The check guards against a repository's settings running programs, which
/// libgit2 does not do (no hooks, no filters from settings).
#[cfg(target_os = "android")]
fn trust_shared_storage() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: a process-wide libgit2 option, set once before any repository is opened.
        if let Err(e) = unsafe { git2::opts::set_verify_owner_validation(false) } {
            eprintln!("ox: could not relax libgit2's owner check: {e}");
        }
    });
}

/// What libgit2 needs once, before any repository or remote.
fn prepare() {
    super::http::register();
    super::ssh::register();
    #[cfg(target_os = "android")]
    trust_shared_storage();
}

fn set_credentials(creds: &Creds) {
    super::http::set_credentials(creds);
    super::ssh::set_credentials(creds);
}

/// Clone `url` into the new folder `dest` (`clone.rs`).
pub(crate) fn clone(url: &str, dest: &Path, creds: &Creds, job: &Job) -> Result<(), Problem> {
    prepare();
    set_credentials(creds);
    let mut cb = RemoteCallbacks::new();
    cb.transfer_progress(|p| {
        let resolving = p.received_objects() == p.total_objects() && p.total_deltas() > 0;
        *job.progress.lock() = Progress {
            phase: if resolving { "resolve" } else { "receive" },
            done: if resolving {
                p.indexed_deltas()
            } else {
                p.received_objects()
            },
            total: if resolving {
                p.total_deltas()
            } else {
                p.total_objects()
            },
            bytes: p.received_bytes(),
        };
        !job.cancelled()
    });
    let mut fo = FetchOptions::new();
    fo.remote_callbacks(cb);
    let mut co = CheckoutBuilder::new();
    co.safe().progress(|_, done, total| {
        *job.progress.lock() = Progress {
            phase: "files",
            done,
            total,
            bytes: 0,
        };
    });
    let r = git2::build::RepoBuilder::new()
        .fetch_options(fo)
        .with_checkout(co)
        .clone(url, dest)
        .map(drop)
        .map_err(|e| network_problem("clone", e));
    // The token is not for anything else this thread does.
    set_credentials(&Creds::default());
    r
}

fn rebase_opts<'a>() -> RebaseOptions<'a> {
    let mut co = CheckoutBuilder::new();
    co.safe().allow_conflicts(true).conflict_style_merge(true);
    let mut o = RebaseOptions::new();
    o.checkout_options(co);
    o
}

impl Lib {
    pub(crate) fn open(root: &Path) -> Result<Lib, Problem> {
        let no_repo = || {
            Problem::new(
                "no_repo",
                "The vault is not in a Git repository. Clone one from the welcome screen, or make one outside Ox, then come back",
            )
        };
        prepare();
        // libgit2 writes fetched packs into `objects/pack`, and only if the folder is there when
        // the repository opens: a repository copied without its empty folders lacks it.
        if let Ok(git_dir) = Repository::discover_path(root, std::iter::empty::<&Path>()) {
            let _ = std::fs::create_dir_all(git_dir.join("objects/pack"));
        }
        let repo = Repository::discover(root).map_err(|e| {
            if e.code() == ErrorCode::Owner {
                Problem::new(
                    "git",
                    format!(
                        "Git will not use this repository: it belongs to another user ({}). Mark it safe outside Ox: git config --global --add safe.directory <its folder>",
                        e.message()
                    ),
                )
            } else {
                no_repo()
            }
        })?;
        let work = repo.workdir().ok_or_else(no_repo)?;
        let top = std::fs::canonicalize(work).unwrap_or_else(|_| work.to_path_buf());
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let rel = root.strip_prefix(&top).map_err(|_| no_repo())?;
        let prefix: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        let prefix = if prefix.is_empty() {
            String::new()
        } else {
            format!("{}/", prefix.join("/"))
        };
        Ok(Lib { top, prefix, repo })
    }

    fn repo_path(&self, p: &str) -> String {
        format!("{}{p}", self.prefix)
    }

    /// The branch HEAD is on (also before its first commit).
    fn branch(&self) -> Option<String> {
        match self.repo.head() {
            Ok(h) if h.is_branch() => h.shorthand().ok().map(str::to_string),
            Ok(_) => None,
            Err(_) => self
                .repo
                .find_reference("HEAD")
                .ok()?
                .symbolic_target()
                .ok()??
                .strip_prefix("refs/heads/")
                .map(str::to_string),
        }
    }

    fn need_branch(&self) -> Result<String, Problem> {
        self.branch().ok_or_else(|| {
            Problem::new(
                "git",
                "The repository is not on a branch (HEAD is detached): check out one outside Ox",
            )
        })
    }

    /// The upstream's full reference, `refs/remotes/origin/main`.
    fn upstream_ref(&self, branch: &str) -> Option<String> {
        self.repo
            .branch_upstream_name(&format!("refs/heads/{branch}"))
            .ok()
            .and_then(|b| b.as_str().ok().map(str::to_string))
    }

    fn remote_name(&self, branch: Option<&str>) -> Result<String, Problem> {
        if let Some(b) = branch
            && let Ok(r) = self.repo.branch_upstream_remote(&format!("refs/heads/{b}"))
            && let Ok(r) = r.as_str()
        {
            return Ok(r.to_string());
        }
        let remotes = self.repo.remotes().map_err(ge)?;
        let names: Vec<&str> = remotes.iter().flatten().flatten().collect();
        names
            .iter()
            .find(|r| **r == "origin")
            .or(names.first())
            .map(|r| r.to_string())
            .ok_or_else(|| Problem::new("no_remote", "This repository has no remote"))
    }

    fn sig(&self, author: &Author) -> Result<Signature<'static>, Problem> {
        if let Ok(s) = self.repo.signature() {
            return Ok(s);
        }
        let name = if author.name.is_empty() {
            "Ox"
        } else {
            &author.name
        };
        let email = if author.email.is_empty() {
            "ox@localhost"
        } else {
            &author.email
        };
        Signature::now(name, email).map_err(ge)
    }

    fn conflict_paths(&self) -> Vec<String> {
        let Ok(index) = self.repo.index() else {
            return vec![];
        };
        let Ok(conflicts) = index.conflicts() else {
            return vec![];
        };
        let mut out: Vec<String> = conflicts
            .flatten()
            .filter_map(|c| {
                let e = c.our.or(c.their).or(c.ancestor)?;
                to_vault(&self.prefix, &String::from_utf8_lossy(&e.path))
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }

    fn commit_op(&self, rebase: &mut Rebase<'_>, sig: &Signature<'_>) -> Result<(), Problem> {
        match rebase.commit(None, sig, None) {
            Ok(_) => Ok(()),
            // Nothing left of the commit: its change is upstream's already.
            Err(e) if e.code() == ErrorCode::Applied => Ok(()),
            Err(e) => Err(ge(e)),
        }
    }

    /// Apply the rebase's remaining commits, stopping at the first with conflicts.
    fn drive(&self, rebase: &mut Rebase<'_>, author: &Author) -> Result<Vec<String>, Problem> {
        let sig = self.sig(author)?;
        while let Some(op) = rebase.next() {
            op.map_err(ge)?;
            if self.repo.index().map_err(ge)?.has_conflicts() {
                return Ok(self.conflict_paths());
            }
            self.commit_op(rebase, &sig)?;
        }
        rebase.finish(Some(&sig)).map_err(ge)?;
        if let Some(s) = &author.sign {
            self.sign_ahead(s)?;
        }
        Ok(vec![])
    }

    /// A commit on HEAD's branch by `sig`, signed with `sign` when there is one (OX-164).
    fn make_commit(
        &self,
        sig: &Signature<'_>,
        message: &str,
        tree: &git2::Tree<'_>,
        parents: &[&git2::Commit<'_>],
        sign: Option<&Signer>,
    ) -> Result<git2::Oid, Problem> {
        let Some(s) = sign else {
            return self
                .repo
                .commit(Some("HEAD"), sig, sig, message, tree, parents)
                .map_err(ge);
        };
        let id = self.signed_commit(sig, sig, message, tree, parents, s)?;
        let log = format!("commit: {}", message.lines().next().unwrap_or(""));
        match self.repo.head() {
            Ok(mut h) => {
                h.set_target(id, &log).map_err(ge)?;
            }
            // The first commit: HEAD names a branch that is not there yet.
            Err(_) => {
                let head = self.repo.find_reference("HEAD").map_err(ge)?;
                let branch = head
                    .symbolic_target()
                    .ok()
                    .flatten()
                    .ok_or_else(|| Problem::new("git", "HEAD names no branch"))?
                    .to_string();
                self.repo.reference(&branch, id, false, &log).map_err(ge)?;
            }
        }
        Ok(id)
    }

    /// A commit object signed with `s`, as `git commit -S` writes one, not yet on a branch.
    fn signed_commit(
        &self,
        author: &Signature<'_>,
        committer: &Signature<'_>,
        message: &str,
        tree: &git2::Tree<'_>,
        parents: &[&git2::Commit<'_>],
        s: &Signer,
    ) -> Result<git2::Oid, Problem> {
        let buf = self
            .repo
            .commit_create_buffer(author, committer, message, tree, parents)
            .map_err(ge)?;
        let content = buf
            .as_str()
            .map_err(|_| Problem::new("git", "The commit to sign is not UTF-8 text"))?;
        let signature = super::sign::ssh_sign(s, content.as_bytes())?;
        self.repo
            .commit_signed(content, &signature, None)
            .map_err(ge)
    }

    /// Sign again the commits a rebase replayed (libgit2's rebase leaves them unsigned): every
    /// commit the branch has and its upstream has not, oldest first, each over its new parents.
    fn sign_ahead(&self, s: &Signer) -> Result<(), Problem> {
        let Some(branch) = self.branch() else {
            return Ok(());
        };
        let Some(up) = self.upstream_ref(&branch) else {
            return Ok(());
        };
        let up = self.repo.refname_to_id(&up).map_err(ge)?;
        let mut walk = self.repo.revwalk().map_err(ge)?;
        walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::REVERSE)
            .map_err(ge)?;
        walk.push_head().map_err(ge)?;
        walk.hide(up).map_err(ge)?;
        let mut new: HashMap<git2::Oid, git2::Oid> = HashMap::new();
        let mut last = None;
        for id in walk {
            let id = id.map_err(ge)?;
            let c = self.repo.find_commit(id).map_err(ge)?;
            let moved = c.parent_ids().any(|p| new.contains_key(&p));
            if !moved && self.repo.extract_signature(&id, None).is_ok() {
                continue;
            }
            let parents: Vec<git2::Commit> = c
                .parent_ids()
                .map(|p| self.repo.find_commit(*new.get(&p).unwrap_or(&p)))
                .collect::<Result<_, _>>()
                .map_err(ge)?;
            let refs: Vec<&git2::Commit> = parents.iter().collect();
            let tree = c.tree().map_err(ge)?;
            let message = String::from_utf8_lossy(c.message_raw_bytes()).into_owned();
            let signed =
                self.signed_commit(&c.author(), &c.committer(), &message, &tree, &refs, s)?;
            new.insert(id, signed);
            last = Some(signed);
        }
        if let Some(id) = last {
            self.repo
                .head()
                .and_then(|mut h| h.set_target(id, "ox: sign the rebased commits").map(|_| ()))
                .map_err(ge)?;
        }
        Ok(())
    }

    fn operation(&self) -> Option<&'static str> {
        match self.repo.state() {
            RepositoryState::Rebase
            | RepositoryState::RebaseInteractive
            | RepositoryState::RebaseMerge
            | RepositoryState::ApplyMailboxOrRebase => Some("rebase"),
            RepositoryState::Merge => Some("merge"),
            _ => None,
        }
    }
}

impl Backend for Lib {
    fn name(&self) -> &'static str {
        "library"
    }

    fn top(&self) -> (&Path, &str) {
        (&self.top, &self.prefix)
    }

    fn status(&self) -> Result<RepoStatus, Problem> {
        let mut opts = StatusOptions::new();
        opts.include_untracked(true)
            .recurse_untracked_dirs(true)
            .include_ignored(false)
            .exclude_submodules(true);
        if !self.prefix.is_empty() {
            opts.pathspec(&self.prefix);
        }
        let mut st = RepoStatus::default();
        for e in self.repo.statuses(Some(&mut opts)).map_err(ge)?.iter() {
            let Some(path) = e.path().ok().and_then(|p| to_vault(&self.prefix, p)) else {
                continue;
            };
            let s = e.status();
            if s.is_conflicted() {
                st.conflicts.push(path);
                continue;
            }
            let kind = if s.contains(Status::WT_NEW) {
                "untracked"
            } else if s.intersects(Status::INDEX_NEW) {
                "added"
            } else if s.intersects(Status::WT_DELETED | Status::INDEX_DELETED) {
                "deleted"
            } else if s.intersects(Status::WT_RENAMED | Status::INDEX_RENAMED) {
                "renamed"
            } else if s.intersects(Status::WT_TYPECHANGE | Status::INDEX_TYPECHANGE) {
                "typechange"
            } else {
                "modified"
            };
            st.changes.push(FileChange {
                path,
                kind,
                from: None,
            });
        }
        st.conflicts.sort();
        st.operation = self.operation();
        st.branch = self.branch().or_else(|| {
            (st.operation == Some("rebase"))
                .then(|| super::rebasing_branch(self.repo.path()))
                .flatten()
        });
        if let Some(b) = &st.branch
            && let Some(up) = self.upstream_ref(b)
        {
            st.upstream = Some(up.strip_prefix("refs/remotes/").unwrap_or(&up).to_string());
            if let (Ok(head), Ok(u)) = (
                self.repo.refname_to_id("HEAD"),
                self.repo.refname_to_id(&up),
            ) && let Ok((a, b)) = self.repo.graph_ahead_behind(head, u)
            {
                (st.ahead, st.behind) = (a, b);
            }
        }
        st.has_remote = self.repo.remotes().map(|r| !r.is_empty()).unwrap_or(false);
        Ok(st)
    }

    fn commit(&self, paths: &[String], message: &str, author: &Author) -> Result<(), Problem> {
        let mut index = self.repo.index().map_err(ge)?;
        for p in paths {
            let rp = self.repo_path(p);
            if std::fs::symlink_metadata(self.top.join(&rp)).is_ok() {
                index.add_path(Path::new(&rp)).map_err(ge)?;
            } else {
                index.remove_path(Path::new(&rp)).map_err(ge)?;
            }
        }
        index.write().map_err(ge)?;
        let tree_id = index.write_tree().map_err(ge)?;
        let parent = self.repo.head().ok().and_then(|h| h.peel_to_commit().ok());
        if parent.as_ref().is_some_and(|p| p.tree_id() == tree_id) {
            return Ok(());
        }
        let tree = self.repo.find_tree(tree_id).map_err(ge)?;
        let sig = self.sig(author)?;
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        self.make_commit(&sig, message, &tree, &parents, author.sign.as_ref())?;
        Ok(())
    }

    fn fetch(&self, creds: &Creds) -> Result<(), Problem> {
        let name = self.remote_name(self.branch().as_deref())?;
        let mut remote = self.repo.find_remote(&name).map_err(ge)?;
        set_credentials(creds);
        let mut fo = FetchOptions::new();
        remote
            .fetch(&[] as &[&str], Some(&mut fo), None)
            .map_err(|e| network_problem("fetch", e))
    }

    fn rebase(&self, author: &Author) -> Result<Vec<String>, Problem> {
        let st = self.status()?;
        let branch = self.need_branch()?;
        let Some(up) = self.upstream_ref(&branch) else {
            return Ok(vec![]);
        };
        if st.behind == 0 {
            return Ok(vec![]);
        }
        let up_ref = self.repo.find_reference(&up).map_err(ge)?;
        let target = up_ref.peel_to_commit().map_err(ge)?;
        if st.ahead == 0 {
            // Nothing of ours to replay: fast-forward.
            let mut co = CheckoutBuilder::new();
            co.safe();
            self.repo
                .checkout_tree(target.as_object(), Some(&mut co))
                .map_err(|e| {
                    Problem::new(
                        "git",
                        format!("Could not update the files: {}", e.message()),
                    )
                })?;
            self.repo
                .head()
                .map_err(ge)?
                .set_target(target.id(), "ox: fast-forward")
                .map_err(ge)?;
            return Ok(vec![]);
        }
        let local = self
            .repo
            .reference_to_annotated_commit(&self.repo.head().map_err(ge)?)
            .map_err(ge)?;
        let upstream = self
            .repo
            .reference_to_annotated_commit(&up_ref)
            .map_err(ge)?;
        let mut opts = rebase_opts();
        let mut rebase = self
            .repo
            .rebase(Some(&local), Some(&upstream), None, Some(&mut opts))
            .map_err(ge)?;
        self.drive(&mut rebase, author)
    }

    fn push(&self, creds: &Creds) -> Result<(), Problem> {
        let branch = self.need_branch()?;
        let full = format!("refs/heads/{branch}");
        let had_upstream = self.upstream_ref(&branch).is_some();
        let remote_name = self.remote_name(Some(&branch))?;
        let merge = self
            .repo
            .config()
            .ok()
            .and_then(|c| c.get_string(&format!("branch.{branch}.merge")).ok())
            .unwrap_or_else(|| full.clone());
        let mut remote = self.repo.find_remote(&remote_name).map_err(ge)?;
        set_credentials(creds);
        let rejected = RefCell::new(None);
        // What the remote says while it receives: a gate's refusal is in it, line by line.
        let said = RefCell::new(Vec::<u8>::new());
        {
            let mut cb = RemoteCallbacks::new();
            cb.push_update_reference(|r, status| {
                if let Some(s) = status {
                    *rejected.borrow_mut() = Some(format!("{r}: {s}"));
                }
                Ok(())
            });
            cb.sideband_progress(|bytes| {
                said.borrow_mut().extend_from_slice(bytes);
                true
            });
            let mut po = PushOptions::new();
            po.remote_callbacks(cb);
            remote
                .push(&[format!("{full}:{merge}")], Some(&mut po))
                .map_err(|e| network_problem("push", e))?;
        }
        if let Some(r) = rejected.into_inner() {
            let said = String::from_utf8_lossy(&said.into_inner()).replace('\r', "\n");
            let said = said
                .lines()
                .map(|l| format!("remote: {l}"))
                .collect::<Vec<_>>()
                .join("\n");
            if let Some(p) = super::gate::refusal_in("push", &format!("{said}\n{r}")) {
                return Err(p);
            }
            return Err(Problem::new(
                "rejected",
                format!(
                    "The remote refused the push ({r}): sync (git:sync) to pull its commits first"
                ),
            ));
        }
        if !had_upstream {
            let mut b = self
                .repo
                .find_branch(&branch, BranchType::Local)
                .map_err(ge)?;
            b.set_upstream(Some(&format!("{remote_name}/{branch}")))
                .map_err(ge)?;
        }
        Ok(())
    }

    fn show_head(&self, path: &str) -> Result<Option<Vec<u8>>, Problem> {
        let Ok(tree) = self.repo.head().and_then(|h| h.peel_to_tree()) else {
            return Ok(None);
        };
        let Ok(entry) = tree.get_path(Path::new(&self.repo_path(path))) else {
            return Ok(None);
        };
        let obj = entry.to_object(&self.repo).map_err(ge)?;
        Ok(obj.as_blob().map(|b| b.content().to_vec()))
    }

    fn mark_resolved(&self, path: &str) -> Result<(), Problem> {
        let rp = self.repo_path(path);
        let mut index = self.repo.index().map_err(ge)?;
        if std::fs::symlink_metadata(self.top.join(&rp)).is_ok() {
            index.add_path(Path::new(&rp)).map_err(ge)?;
        } else {
            index.remove_path(Path::new(&rp)).map_err(ge)?;
        }
        index.write().map_err(ge)
    }

    fn continue_op(&self, author: &Author) -> Result<Vec<String>, Problem> {
        match self.operation() {
            Some("rebase") => {
                let mut opts = rebase_opts();
                let mut rebase = self.repo.open_rebase(Some(&mut opts)).map_err(ge)?;
                let sig = self.sig(author)?;
                self.commit_op(&mut rebase, &sig)?;
                self.drive(&mut rebase, author)
            }
            Some(_) => {
                let heads: Vec<git2::Oid> =
                    std::fs::read_to_string(self.repo.path().join("MERGE_HEAD"))
                        .unwrap_or_default()
                        .lines()
                        .filter_map(|l| git2::Oid::from_str(l.trim()).ok())
                        .collect();
                let head = self
                    .repo
                    .head()
                    .and_then(|h| h.peel_to_commit())
                    .map_err(ge)?;
                let mut parents = vec![head];
                for id in heads {
                    parents.push(self.repo.find_commit(id).map_err(ge)?);
                }
                let mut index = self.repo.index().map_err(ge)?;
                let tree = self
                    .repo
                    .find_tree(index.write_tree().map_err(ge)?)
                    .map_err(ge)?;
                let sig = self.sig(author)?;
                let refs: Vec<&git2::Commit> = parents.iter().collect();
                let msg = std::fs::read_to_string(self.repo.path().join("MERGE_MSG"))
                    .unwrap_or_else(|_| "Merge".into());
                self.make_commit(&sig, &msg, &tree, &refs, author.sign.as_ref())?;
                self.repo.cleanup_state().map_err(ge)?;
                Ok(vec![])
            }
            None => Ok(vec![]),
        }
    }

    fn abort(&self) -> Result<(), Problem> {
        match self.operation() {
            Some("rebase") => self
                .repo
                .open_rebase(None)
                .and_then(|mut r| r.abort())
                .map_err(ge),
            Some(_) => {
                let head = self
                    .repo
                    .head()
                    .and_then(|h| h.peel_to_commit())
                    .map_err(ge)?;
                self.repo
                    .reset(head.as_object(), ResetType::Hard, None)
                    .map_err(ge)?;
                self.repo.cleanup_state().map_err(ge)
            }
            None => Ok(()),
        }
    }

    fn log(&self, path: &str, limit: usize) -> Result<Vec<Commit>, Problem> {
        let Ok(head) = self.repo.head().and_then(|h| h.peel_to_commit()) else {
            // No commits yet.
            return Ok(vec![]);
        };
        let mut walk = self.repo.revwalk().map_err(ge)?;
        walk.set_sorting(git2::Sort::TIME).map_err(ge)?;
        walk.push(head.id()).map_err(ge)?;
        let scope = format!("{}{path}", self.prefix)
            .trim_end_matches('/')
            .to_string();
        // What the commit has at the path: its tree or blob (None: not there).
        let at = |c: &git2::Commit<'_>| -> Option<git2::Oid> {
            if scope.is_empty() {
                return Some(c.tree_id());
            }
            c.tree()
                .ok()?
                .get_path(Path::new(&scope))
                .ok()
                .map(|e| e.id())
        };
        let mut out = vec![];
        // A long history with few commits touching the path: look at so many, no more.
        for id in walk.take(20_000) {
            if out.len() >= limit {
                break;
            }
            let c = self.repo.find_commit(id.map_err(ge)?).map_err(ge)?;
            // As `git log -- path`: a commit that changed it (a merge, from every parent).
            let mine = at(&c);
            let changed = scope.is_empty()
                || if c.parent_count() == 0 {
                    mine.is_some()
                } else {
                    c.parents().all(|p| at(&p) != mine)
                };
            if !changed {
                continue;
            }
            out.push(commit_of(&c));
        }
        Ok(out)
    }

    fn show_at(&self, id: &str, parent: bool, path: &str) -> Result<Option<Vec<u8>>, Problem> {
        let oid = commit_id_ok(id)
            .then(|| git2::Oid::from_str(id).ok())
            .flatten()
            .ok_or_else(|| Problem::new("git", format!("{id} is not a commit")))?;
        let c = self.repo.find_commit(oid).map_err(ge)?;
        let c = if parent {
            match c.parent(0) {
                Ok(p) => p,
                Err(_) => return Ok(None),
            }
        } else {
            c
        };
        let tree = c.tree().map_err(ge)?;
        let Ok(entry) = tree.get_path(Path::new(&self.repo_path(path))) else {
            return Ok(None);
        };
        let obj = entry.to_object(&self.repo).map_err(ge)?;
        Ok(obj.as_blob().map(|b| b.content().to_vec()))
    }

    fn blame(&self, path: &str) -> Result<Blame, Problem> {
        let rp = self.repo_path(path);
        let Ok(head) = self.repo.head().and_then(|h| h.peel_to_commit()) else {
            return Ok(Blame::default());
        };
        if head.tree().map_err(ge)?.get_path(Path::new(&rp)).is_err() {
            return Ok(Blame::default());
        }
        let mut opts = git2::BlameOptions::new();
        opts.newest_commit(head.id());
        let blame = self
            .repo
            .blame_file(Path::new(&rp), Some(&mut opts))
            .map_err(ge)?;
        let mut out = Blame::default();
        let mut index: HashMap<git2::Oid, u32> = HashMap::new();
        for h in blame.iter() {
            let id = h.final_commit_id();
            let i = match index.get(&id) {
                Some(i) => *i,
                None => {
                    let c = self.repo.find_commit(id).map_err(ge)?;
                    out.commits.push(commit_of(&c));
                    let i = (out.commits.len() - 1) as u32;
                    index.insert(id, i);
                    i
                }
            };
            let start = h.final_start_line().max(1) - 1;
            let end = start + h.lines_in_hunk();
            if out.lines.len() < end {
                out.lines.resize(end, 0);
            }
            out.lines[start..end].fill(i);
        }
        Ok(out)
    }

    fn history(&self) -> Box<dyn History + '_> {
        Box::new(LibHistory(&self.repo))
    }

    fn remote_heads(&self) -> Result<Vec<String>, Problem> {
        let mut out = Vec::new();
        for r in self
            .repo
            .references_glob("refs/remotes/*")
            .map_err(ge)?
            .flatten()
        {
            if let Ok(c) = r.peel_to_commit() {
                out.push(c.id().to_string());
            }
        }
        Ok(out)
    }

    fn setting(&self, key: &str) -> Option<String> {
        self.repo
            .config()
            .ok()?
            .get_string(key)
            .ok()
            .filter(|v| !v.is_empty())
    }

    fn signs(&self, s: &Signer) -> bool {
        s.format == "ssh"
    }

    fn identity(&self) -> Option<(String, String)> {
        let cfg = self.repo.config().ok()?;
        let name = cfg
            .get_string("user.name")
            .ok()
            .filter(|n| !n.trim().is_empty())?;
        Some((name, cfg.get_string("user.email").unwrap_or_default()))
    }
}

fn commit_of(c: &git2::Commit<'_>) -> Commit {
    let a = c.author();
    Commit {
        id: c.id().to_string(),
        time: a.when().seconds(),
        author: String::from_utf8_lossy(a.name_bytes()).into_owned(),
        email: String::from_utf8_lossy(a.email_bytes()).into_owned(),
        summary: String::from_utf8_lossy(c.summary_bytes().unwrap_or_default()).into_owned(),
        coauthors: coauthors_in(&String::from_utf8_lossy(c.message_bytes())),
    }
}

/// The repository's history through libgit2, for the Logbook's gate where there is no `git`
/// program.
struct LibHistory<'a>(&'a Repository);

impl LibHistory<'_> {
    fn tree(&self, rev: &str) -> Result<git2::Tree<'_>, String> {
        self.0
            .revparse_single(rev)
            .and_then(|o| o.peel_to_tree())
            .map_err(|e| format!("{rev}: {}", e.message()))
    }

    fn commit_id(&self, rev: &str) -> Result<git2::Oid, String> {
        self.0
            .revparse_single(rev)
            .and_then(|o| o.peel_to_commit())
            .map(|c| c.id())
            .map_err(|e| format!("{rev}: {}", e.message()))
    }
}

impl History for LibHistory<'_> {
    fn root(&self) -> PathBuf {
        self.0
            .workdir()
            .unwrap_or_else(|| self.0.path())
            .to_path_buf()
    }

    fn files(&self, rev: &str) -> Result<BTreeMap<String, String>, String> {
        let tree = self.tree(rev)?;
        let mut out = BTreeMap::new();
        tree.walk(git2::TreeWalkMode::PreOrder, |dir, e| {
            if e.kind() == Some(git2::ObjectType::Blob)
                && let Ok(name) = e.name()
            {
                out.insert(format!("{dir}{name}"), e.id().to_string());
            }
            git2::TreeWalkResult::Ok
        })
        .map_err(|e| e.message().to_string())?;
        Ok(out)
    }

    fn objects(&self, oids: &[String]) -> Result<Vec<Vec<u8>>, String> {
        // Blobs, and commits too (whether they are signed).
        let odb = self.0.odb().map_err(|e| e.message().to_string())?;
        oids.iter()
            .map(|o| {
                git2::Oid::from_str(o)
                    .and_then(|id| odb.read(id))
                    .map(|b| b.data().to_vec())
                    .map_err(|e| format!("{o}: {}", e.message()))
            })
            .collect()
    }

    fn diff(&self, old: Option<&str>, new: &str) -> Result<Vec<Change>, String> {
        let new_tree = self.tree(new)?;
        let old_tree = old.map(|o| self.tree(o)).transpose()?;
        let d = self
            .0
            .diff_tree_to_tree(old_tree.as_ref(), Some(&new_tree), None)
            .map_err(|e| e.message().to_string())?;
        let id = |f: git2::DiffFile<'_>| (!f.id().is_zero()).then(|| f.id().to_string());
        Ok(d.deltas()
            .filter_map(|delta| {
                let path = delta
                    .new_file()
                    .path()
                    .or_else(|| delta.old_file().path())?
                    .to_string_lossy()
                    .replace('\\', "/");
                Some(Change {
                    path,
                    old: id(delta.old_file()),
                    new: id(delta.new_file()),
                })
            })
            .collect())
    }

    fn commits(&self, tip: &str, hide: &[String]) -> Result<(Vec<Listed>, Vec<String>), String> {
        let msg = |e: git2::Error| e.message().to_string();
        let mut walk = self.0.revwalk().map_err(msg)?;
        walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::REVERSE)
            .map_err(msg)?;
        walk.push(self.commit_id(tip)?).map_err(msg)?;
        for h in hide {
            walk.hide(self.commit_id(h)?).map_err(msg)?;
        }
        let mut list = Vec::new();
        for id in walk {
            let c = self.0.find_commit(id.map_err(msg)?).map_err(msg)?;
            list.push(Listed {
                id: c.id().to_string(),
                parents: c.parent_ids().map(|p| p.to_string()).collect(),
            });
        }
        let inside: std::collections::HashSet<&str> = list.iter().map(|c| c.id.as_str()).collect();
        let mut boundary: Vec<String> = list
            .iter()
            .flat_map(|c| c.parents.iter())
            .filter(|p| !inside.contains(p.as_str()))
            .cloned()
            .collect();
        boundary.sort();
        boundary.dedup();
        Ok((list, boundary))
    }
}
