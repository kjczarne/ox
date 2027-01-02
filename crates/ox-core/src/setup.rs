//! Setting up Git or Syncthing before a vault is open (P27): what the app's welcome screen
//! calls, `setup.*`. Nothing here needs a vault, or keeps a setting: once the vault is there, the
//! UI opens it and saves the plugin's settings as Settings does, so each goes where it belongs.
//! An open vault answers `setup.ssh_*` too, for the key and the servers of Ox's own Git.

use crate::git::{self, Creds, Problem, clone};
use crate::rpc::RpcError;
use crate::syncthing;
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The clone under way: one at a time.
static CLONE: Mutex<Option<Arc<clone::Job>>> = Mutex::new(None);

fn params<T: serde::de::DeserializeOwned>(p: Value) -> Result<T, RpcError> {
    serde_json::from_value(p).map_err(|e| err("invalid", e.to_string()))
}

fn err(code: &str, message: impl Into<String>) -> RpcError {
    RpcError {
        code: code.into(),
        message: message.into(),
        data: None,
    }
}

fn git_err(p: Problem) -> RpcError {
    err(p.code, p.message)
}

#[cfg(feature = "libgit")]
#[derive(Deserialize)]
struct UrlP {
    url: String,
    #[serde(default)]
    fingerprint: String,
}

#[derive(Deserialize)]
struct CloneP {
    url: String,
    parent: PathBuf,
    name: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    token: String,
}

#[derive(Deserialize)]
struct SyncthingP {
    #[serde(default)]
    address: String,
    #[serde(default)]
    api_key: String,
}

/// Answer a `setup.*` method (its name without the prefix). May take as long as a clone does.
pub fn dispatch(method: &str, p: Value) -> Result<Value, RpcError> {
    match method {
        // Which Git clones here: the git program has the user's own keys and credentials.
        "git" => Ok(json!({ "program": git::has_program(), "library": cfg!(feature = "libgit") })),
        "clone" => run_clone(params(p)?),
        "clone_progress" => Ok(json!(CLONE.lock().as_ref().map(|j| j.progress()))),
        "clone_cancel" => {
            if let Some(j) = CLONE.lock().as_ref() {
                j.cancel();
            }
            Ok(json!({}))
        }
        "syncthing" => {
            let SyncthingP { address, api_key } = params(p)?;
            syncthing_folders(&address, &api_key)
        }
        m => ssh(m, p),
    }
}

/// `setup.ssh_*`: this device's key, and the servers it knows.
pub fn ssh(method: &str, p: Value) -> Result<Value, RpcError> {
    #[cfg(feature = "libgit")]
    {
        use crate::git::ssh;
        let dir = git::ssh_dir().ok_or_else(|| {
            err(
                "ssh_key",
                "this device has no folder for an SSH key (set HOME)",
            )
        })?;
        let remote = |url: &str| {
            ssh::parse_url(url)
                .ok_or_else(|| err("bad_address", format!("{url} is not an SSH address")))
        };
        match method {
            "ssh_key" => {
                let public = ssh::public_key(&dir).map_err(git_err)?;
                return Ok(json!({ "public": public }));
            }
            "ssh_server" => {
                let r = remote(&params::<UrlP>(p)?.url)?;
                let (key, known) = ssh::server_key(&dir, &r).map_err(git_err)?;
                return Ok(ssh::describe(&r, &key, known));
            }
            "ssh_trust" => {
                let u: UrlP = params(p)?;
                ssh::trust(&dir, &remote(&u.url)?, &u.fingerprint).map_err(git_err)?;
                return Ok(json!({}));
            }
            "ssh_forget" => {
                ssh::forget(&dir, &remote(&params::<UrlP>(p)?.url)?).map_err(git_err)?;
                return Ok(json!({}));
            }
            _ => {}
        }
    }
    #[cfg(not(feature = "libgit"))]
    let _ = p;
    Err(err("not_found", format!("no method setup.{method}")))
}

fn run_clone(c: CloneP) -> Result<Value, RpcError> {
    let job = Arc::new(clone::Job::default());
    {
        let mut now = CLONE.lock();
        if now.is_some() {
            return Err(err("busy", "A clone is under way already"));
        }
        *now = Some(job.clone());
    }
    let creds = Creds {
        username: c.username.trim().into(),
        token: c.token.trim().into(),
        ssh_dir: git::ssh_dir(),
        cancel: Some(job.cancel.clone()),
    };
    let r = clone::clone(&c.url, &c.parent, &c.name, creds, &job, git::has_program());
    *CLONE.lock() = None;
    r.map(|path| json!({ "path": path })).map_err(git_err)
}

pub fn vault_like(d: &Path) -> bool {
    d.join(".obsidian").is_dir() || d.join(".ox").is_dir()
}

/// Syncthing's folders on this device, to choose the vault from: each with the vaults right
/// inside it, when it is not one itself.
fn syncthing_folders(address: &str, api_key: &str) -> Result<Value, RpcError> {
    let s = syncthing::Settings {
        address: address.trim().into(),
        api_key: api_key.trim().into(),
        ..Default::default()
    };
    let (base, folders) = syncthing::folders(&s).map_err(|p| err(p.code, p.message))?;
    let folders: Vec<Value> = folders
        .into_iter()
        .map(|f| {
            let like = vault_like(&f.path);
            let mut inside: Vec<PathBuf> = match std::fs::read_dir(&f.path) {
                Ok(d) if !like => d
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| vault_like(p))
                    .collect(),
                _ => vec![],
            };
            inside.sort();
            json!({
                "id": f.id, "label": f.label, "path": f.path, "paused": f.paused,
                "readable": std::fs::read_dir(&f.path).is_ok(),
                "vault_like": like, "inside": inside,
            })
        })
        .collect();
    Ok(json!({ "address": base, "folders": folders }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_from_the_welcome_screen() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let src = root.join("src");
        std::fs::create_dir_all(&src).unwrap();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &[
                "-c",
                "user.name=A",
                "-c",
                "user.email=a@example.org",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "start",
            ],
        ] {
            let ok = std::process::Command::new("git")
                .args(args)
                .current_dir(&src)
                .status();
            assert!(ok.unwrap().success());
        }
        let p = json!({ "url": src, "parent": root.join("new/place"), "name": "notes" });
        let r = dispatch("clone", p.clone()).unwrap();
        assert_eq!(r["path"], json!(root.join("new/place/notes")));
        assert!(root.join("new/place/notes/.git").is_dir());
        assert!(dispatch("clone_progress", json!({})).unwrap().is_null());
        assert_eq!(dispatch("clone", p).unwrap_err().code, "exists");
        assert_eq!(
            dispatch("nothing", json!({})).unwrap_err().code,
            "not_found"
        );
    }
}
