//! File watching: external edits (Git, Syncthing, agents writing directly) update the index and
//! reach the editor as events.

use crate::vault::Vault;
use notify_debouncer_full::notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use std::path::{Component, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub struct Watcher {
    _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
}

fn noisy(vault_root: &std::path::Path, p: &std::path::Path) -> bool {
    let Ok(rel) = p.strip_prefix(vault_root) else {
        return true;
    };
    // A Git repository in a folder of the vault churns its `.git` on every fetch.
    if rel.components().any(|c| c.as_os_str() == ".git") {
        return true;
    }
    match rel.components().next() {
        Some(Component::Normal(first)) => {
            let first = first.to_string_lossy();
            first == ".git"
                || first == ".trash"
                || (first.starts_with('.')
                    && first != ".ox"
                    && first != ".logbook"
                    && first != ".obsidian"
                    && first != ".obsidian.vimrc")
        }
        _ => false,
    }
}

pub fn watch(vault: Arc<Vault>) -> Result<Watcher, String> {
    let v = vault.clone();
    let root = vault.root().to_path_buf();
    let mut debouncer = new_debouncer(
        Duration::from_millis(100),
        None,
        move |res: DebounceEventResult| {
            let Ok(events) = res else { return };
            let paths: Vec<PathBuf> = events
                .iter()
                .filter(|e| !matches!(e.kind, EventKind::Access(_)))
                .flat_map(|e| e.paths.iter().cloned())
                .filter(|p| !noisy(&root, p))
                .collect();
            if !paths.is_empty() {
                v.handle_fs_events(paths);
            }
        },
    )
    .map_err(|e| e.to_string())?;
    debouncer
        .watch(vault.root(), RecursiveMode::Recursive)
        .map_err(|e| e.to_string())?;
    Ok(Watcher {
        _debouncer: debouncer,
    })
}

#[cfg(test)]
mod tests {
    use super::noisy;
    use std::path::Path;

    #[test]
    fn git_folders_at_any_depth_are_noise() {
        let root = Path::new("/v");
        assert!(noisy(root, Path::new("/v/.git/index")));
        assert!(noisy(root, Path::new("/v/Team/.git/FETCH_HEAD")));
        assert!(noisy(root, Path::new("/v/.trash/a.md")));
        assert!(!noisy(root, Path::new("/v/Team/a.md")));
        assert!(!noisy(root, Path::new("/v/.ox/config.toml")));
        assert!(!noisy(root, Path::new("/v/.logbook/config.toml")));
        assert!(!noisy(root, Path::new("/v/Team/.gitignore")));
    }
}
