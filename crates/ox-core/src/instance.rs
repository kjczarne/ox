//! Finding a running Ox for a vault. While Ox (`ox serve` or the desktop app) has a vault open,
//! it publishes its MCP endpoint and a token in a private file under `$XDG_RUNTIME_DIR/ox/`
//! (never inside the vault). `ox mcp`, which Claude Code starts, reads it to reach that Ox, so
//! agents see the open editor and write through the same core.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Instance {
    pub root: String,
    pub pid: u32,
    /// `http://127.0.0.1:<port>/mcp`
    pub url: String,
    pub token: String,
    pub version: String,
}

/// Removes the file when Ox closes the vault.
pub struct Registration {
    path: PathBuf,
}

impl Drop for Registration {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub fn runtime_dir() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) {
        Some(d) => PathBuf::from(d).join("ox"),
        None => {
            let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
            std::env::temp_dir().join(format!("ox-{user}"))
        }
    }
}

fn file_in(dir: &Path, root: &Path) -> PathBuf {
    let key = xxhash_rust::xxh3::xxh3_64(root.to_string_lossy().as_bytes());
    dir.join(format!("{key:016x}.json"))
}

/// Publish this process as the Ox for `root`.
pub fn register(root: &Path, url: &str, token: &str) -> std::io::Result<Registration> {
    register_in(&runtime_dir(), root, url, token)
}

pub fn register_in(
    dir: &Path,
    root: &Path,
    url: &str,
    token: &str,
) -> std::io::Result<Registration> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(dir)?;
    let path = file_in(dir, root);
    let inst = Instance {
        root: root.to_string_lossy().into_owned(),
        pid: std::process::id(),
        url: url.to_string(),
        token: token.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    };
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(
            serde_json::to_string_pretty(&inst)
                .unwrap_or_default()
                .as_bytes(),
        )?;
    }
    std::fs::rename(&tmp, &path)?;
    Ok(Registration { path })
}

fn alive(pid: u32) -> bool {
    if cfg!(target_os = "linux") {
        Path::new(&format!("/proc/{pid}")).exists()
    } else {
        true
    }
}

/// The running Ox for `root`, if any.
pub fn find(root: &Path) -> Option<Instance> {
    find_in(&runtime_dir(), root)
}

pub fn find_in(dir: &Path, root: &Path) -> Option<Instance> {
    let text = std::fs::read_to_string(file_in(dir, root)).ok()?;
    let inst: Instance = serde_json::from_str(&text).ok()?;
    (inst.root == root.to_string_lossy() && alive(inst.pid)).then_some(inst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_find_and_clean_up() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("ox");
        let root = Path::new("/some/vault");
        assert!(find_in(&dir, root).is_none());
        let reg = register_in(&dir, root, "http://127.0.0.1:1/mcp", "t0k").unwrap();
        let found = find_in(&dir, root).unwrap();
        assert_eq!(
            (found.url.as_str(), found.token.as_str(), found.pid),
            ("http://127.0.0.1:1/mcp", "t0k", std::process::id())
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(file_in(&dir, root))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
            let dmode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(dmode & 0o777, 0o700);
        }
        assert!(find_in(&dir, Path::new("/other")).is_none());
        drop(reg);
        assert!(find_in(&dir, root).is_none());
    }
}
