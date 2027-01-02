//! Cloning a repository into a new folder (P27), with no vault open: through the `git` program
//! where there is one, else libgit2. The clone is made in a hidden folder beside the
//! destination and renamed when complete, so a folder by that name is always a whole clone.

use super::{Creds, Problem};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// How far a clone is.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Progress {
    /// connect, receive, resolve or files.
    pub phase: &'static str,
    pub done: usize,
    pub total: usize,
    /// Received so far; 0 where the backend does not say.
    pub bytes: usize,
}

/// A clone under way.
#[derive(Default)]
pub struct Job {
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) progress: Mutex<Progress>,
}

impl Job {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn progress(&self) -> Progress {
        self.progress.lock().clone()
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

fn bad(message: impl Into<String>) -> Problem {
    Problem::new("bad_address", message)
}

/// Git's `<helper>::<address>`, which runs a program for it.
fn helper(url: &str) -> bool {
    url.split_once("::").is_some_and(|(name, _)| {
        name.chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-._".contains(c))
    })
}

/// A repository's address, if it is one Ox clones from: https, http, SSH, or a folder here.
pub fn check_url(url: &str) -> Result<&str, Problem> {
    let url = url.trim();
    if url.is_empty() {
        return Err(bad("Give the repository's address"));
    }
    // `ext::` and the like would have the git program run a command.
    if url.starts_with('-') || helper(url) {
        return Err(bad(format!("{url} is not an address Ox clones from")));
    }
    match url.split_once("://") {
        Some((scheme, rest)) => match scheme.to_ascii_lowercase().as_str() {
            "http" | "https" => {
                let server = rest.split('/').next().unwrap_or("");
                if server.is_empty() {
                    return Err(bad(format!("{url} names no server")));
                }
                if server.contains('@') && server.split('@').next().unwrap_or("").contains(':') {
                    return Err(bad(
                        "Leave the password or token out of the address, which Git would keep in the vault's folder, and give it in its own field",
                    ));
                }
                Ok(url)
            }
            "ssh" | "ssh+git" | "git+ssh" | "file" => Ok(url),
            _ => Err(bad(format!(
                "Ox clones from https:// and SSH addresses, not {scheme}://"
            ))),
        },
        None if url.starts_with('/') || url.contains(':') => Ok(url),
        None => Err(bad(format!(
            "{url} is not a repository's address (https://host/owner/notes.git, or git@host:owner/notes.git)"
        ))),
    }
}

/// The folder a clone of `url` goes in, as Git names it.
pub fn folder_name(url: &str) -> String {
    let t = url.trim().trim_end_matches('/');
    let t = t.strip_suffix(".git").unwrap_or(t).trim_end_matches('/');
    t.rsplit(['/', ':']).next().unwrap_or("").to_string()
}

fn check_name(name: &str) -> Result<&str, Problem> {
    let name = name.trim();
    let bad_char = |c: char| c.is_control() || "/\\:*?\"<>|".contains(c);
    if name.is_empty() || name.starts_with('.') || name.contains(bad_char) {
        return Err(Problem::new(
            "invalid",
            format!("“{name}” cannot be the new folder's name"),
        ));
    }
    Ok(name)
}

fn library(url: &str, dest: &Path, creds: &Creds, job: &Job) -> Result<(), Problem> {
    #[cfg(feature = "libgit")]
    return super::libgit::clone(url, dest, creds, job);
    #[cfg(not(feature = "libgit"))]
    {
        let _ = (url, dest, creds, job);
        Err(Problem::new(
            "not_installed",
            "This build of Ox was made without its own Git, and needs the git program",
        ))
    }
}

/// Clone `url` into the new folder `parent/name`. `program`: with the `git` program.
pub fn clone(
    url: &str,
    parent: &Path,
    name: &str,
    creds: Creds,
    job: &Job,
    program: bool,
) -> Result<PathBuf, Problem> {
    let url = check_url(url)?;
    let name = check_name(name)?;
    let io = |what: &str, e: std::io::Error| Problem::new("io", format!("{what}: {e}"));
    if !creds.token.is_empty() && url.to_ascii_lowercase().starts_with("http://") {
        return Err(bad(
            "A token is not sent over http://, where anyone on the way can read it: use https://",
        ));
    }
    let dest = parent.join(name);
    let taken = || {
        Problem::new(
            "exists",
            format!("{} is there already, and is not empty", dest.display()),
        )
    };
    let free = |d: &Path| match std::fs::read_dir(d) {
        Ok(mut e) => e.next().is_none(),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    if !free(&dest) {
        return Err(taken());
    }
    std::fs::create_dir_all(parent).map_err(|e| io("The folder to clone into", e))?;
    // Removed when dropped, with whatever a failed clone left in it.
    let work = tempfile::Builder::new()
        .prefix(".ox-clone-")
        .tempdir_in(parent)
        .map_err(|e| io("Cannot write into the folder to clone into", e))?;
    let made = work.path().join("repo");
    *job.progress.lock() = Progress {
        phase: "connect",
        ..Default::default()
    };
    let done = if program {
        super::cli::clone(url, &made, job)
    } else {
        library(url, &made, &creds, job)
    };
    if job.cancelled() {
        return Err(Problem::new("cancelled", "Cancelled"));
    }
    done?;
    if !free(&dest) {
        return Err(taken());
    }
    // An empty folder by that name makes way, as it does for `git clone`.
    if dest.is_dir() {
        std::fs::remove_dir(&dest).map_err(|e| io("The empty folder", e))?;
    }
    std::fs::rename(&made, &dest).map_err(|e| io("The clone could not be moved into place", e))?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_to_clone_from() {
        for ok in [
            "https://example.org/me/notes.git",
            "git@example.org:me/notes.git",
            "ssh://git@example.org:2222/me/notes",
            "ssh://git@[2001:db8::1]:22/me/notes",
            "https://me@example.org/me/notes",
            "/srv/notes.git",
        ] {
            assert!(check_url(ok).is_ok(), "{ok}");
        }
        for no in [
            "",
            "notes",
            "--upload-pack=x",
            "ext::sh -c id",
            "ext::sh -c [id]",
            "ftp://example.org/x",
            "https:///x",
            "https://me:secret@example.org/x",
        ] {
            let p = check_url(no).unwrap_err();
            assert_eq!(p.code, "bad_address", "{no}");
            assert!(!p.message.contains("secret"));
        }
    }

    #[test]
    fn a_new_folders_name() {
        for (url, name) in [
            ("https://example.org/me/notes.git", "notes"),
            ("git@example.org:notes.git", "notes"),
            ("git@example.org:me/my.notes/", "my.notes"),
        ] {
            assert_eq!(folder_name(url), name);
        }
        for no in ["", " ", "..", ".hidden", "a/b", "a\\b", "a:b"] {
            assert!(check_name(no).is_err(), "{no}");
        }
        assert_eq!(check_name(" My notes ").unwrap(), "My notes");
    }
}
