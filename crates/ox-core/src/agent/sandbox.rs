//! The sandbox around a notes-only conversation's harness (P21). The harness is a program
//! with the user's own rights: its own tools could read any file the user can. In a notes-only
//! conversation it runs under bubblewrap (Linux), which hides from it:
//!
//! - the vault, by the path Ox opened and by its real path;
//! - Ox's runtime folder, which holds the MCP token for the whole vault (`instance`);
//! - Ox's settings folder (`~/.config/ox`);
//! - for Claude Code, its records of earlier sessions in the vault's folder
//!   (`~/.claude/projects/<the vault's path>/`), which hold the text of notes it read;
//! - any folder in this computer's `[plugins.agent] hide` (copies of the vault elsewhere).
//!
//! Each is replaced by an empty, read-only folder. `/tmp` and the session's runtime folder
//! (`$XDG_RUNTIME_DIR`: the session's D-Bus, systemd's socket, the ssh-agent's) are replaced by
//! empty ones of the sandbox's own, which the harness can write to, so that it cannot ask a
//! program of the session to run something outside the sandbox (`systemd-run --user`, a terminal
//! multiplexer's server). The harness also gets a process namespace of its own, so `/proc` does
//! not lead it to the vault through Ox's own process. Everything else is as it was (its sign-in,
//! settings, caches, the network), since a harness needs them.
//!
//! Each conversation's harness works in a folder of its own, `$XDG_STATE_HOME/ox/agents/<id>/`,
//! kept for the life of the conversation so the harness can resume its session there.
//!
//! Where there is no working sandbox (no bubblewrap, user namespaces turned off, another
//! system), a notes-only conversation with a harness is refused, saying why.

use super::presets::{self, AgentCfg};
use crate::vault::Vault;
use std::path::{Path, PathBuf};

/// Where notes-only conversations' harnesses get their folders.
pub(crate) fn home(v: &Vault) -> PathBuf {
    if let Some(h) = v.agents.home.lock().clone() {
        return h;
    }
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|x| !x.is_empty())
            .map(PathBuf::from)
    };
    env("XDG_STATE_HOME")
        .or_else(|| env("HOME").map(|h| h.join(".local/state")))
        .unwrap_or_else(std::env::temp_dir)
        .join("ox/agents")
}

/// A conversation's own folder, made if need be.
pub(crate) fn folder(v: &Vault, id: &str) -> Result<PathBuf, String> {
    if !super::store::valid_id(id) {
        return Err(format!("{id:?} is not a conversation"));
    }
    let f = home(v).join(id);
    std::fs::create_dir_all(&f).map_err(|e| format!("{}: {e}", f.display()))?;
    f.canonicalize()
        .map_err(|e| format!("{}: {e}", f.display()))
}

/// Delete a conversation's folder, with what its harness left there.
pub(crate) fn remove_folder(v: &Vault, id: &str) {
    if super::store::valid_id(id) {
        let f = home(v).join(id);
        if f.is_dir() {
            let _ = std::fs::remove_dir_all(&f);
        }
    }
}

/// Whether `path` is in the conversation's own folder (Ox serves a notes-only harness's file
/// reads and writes there only).
pub(crate) fn in_folder(folder: &Path, path: &Path) -> bool {
    let real = match path.canonicalize() {
        Ok(p) => p,
        // A file not made yet: its folder must be there.
        Err(_) => match (
            path.parent().and_then(|p| p.canonicalize().ok()),
            path.file_name(),
        ) {
            (Some(d), Some(n)) => d.join(n),
            _ => return false,
        },
    };
    real.starts_with(folder)
}

/// Claude Code's folder for the sessions it had in `dir`: `~/.claude/projects/` and the path
/// with every character but a letter or digit made a dash.
fn claude_projects(home: &Path, dir: &Path) -> PathBuf {
    let name: String = dir
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    home.join(".claude/projects").join(name)
}

/// The folders the sandbox hides from `cfg`'s harness: real paths, each once, of folders that
/// exist.
pub(crate) fn hidden(v: &Vault, cfg: &AgentCfg) -> Vec<PathBuf> {
    let mut want: Vec<PathBuf> = vec![v.root().to_path_buf(), crate::instance::runtime_dir()];
    // Ox's settings folder, and the one this vault was given if it is another (tests, Android).
    let local = v.local();
    for d in [
        crate::config::computer_dir(),
        local.computer_dir,
        local.device_dir,
    ]
    .into_iter()
    .flatten()
    {
        want.push(d);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg.id == "claude-code"
        && let Some(h) = &home
    {
        want.push(claude_projects(h, v.root()));
        if let Ok(real) = v.root().canonicalize() {
            want.push(claude_projects(h, &real));
        }
    }
    let cfg = v.config();
    let extra: Vec<String> = match cfg.plugins.get("agent").and_then(|a| a.get("hide")) {
        Some(serde_json::Value::Array(l)) => l
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        Some(serde_json::Value::String(s)) => s.lines().map(str::to_string).collect(),
        _ => vec![],
    };
    for e in extra {
        let e = e.trim();
        if e.is_empty() {
            continue;
        }
        let p = match (e.strip_prefix("~/"), &home) {
            (Some(rest), Some(h)) => h.join(rest),
            _ => PathBuf::from(e),
        };
        if p.is_absolute() {
            want.push(p);
        }
    }
    let mut out: Vec<PathBuf> = vec![];
    for w in want {
        for p in [Some(w.clone()), w.canonicalize().ok()]
            .into_iter()
            .flatten()
        {
            // A path through a symlink is hidden by hiding where it leads.
            if p.is_dir()
                && std::fs::symlink_metadata(&p).is_ok_and(|m| !m.file_type().is_symlink())
                && !out.contains(&p)
            {
                out.push(p);
            }
        }
    }
    out
}

/// The folders the sandbox replaces with empty ones of its own, which the harness can write to:
/// `/tmp`, and the session's runtime folder with its sockets (D-Bus, systemd, the ssh-agent).
pub(crate) fn private() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|x| !x.is_empty())
        .map(PathBuf::from);
    for p in [Some(PathBuf::from("/tmp")), runtime].into_iter().flatten() {
        let Ok(real) = p.canonicalize() else { continue };
        if real.is_absolute() && real != Path::new("/") && real.is_dir() && !out.contains(&real) {
            out.push(real);
        }
    }
    out
}

/// Why the sandbox cannot hide these folders from this harness, if it cannot: a folder that
/// holds the harness's own folder, the home folder or the harness's program. A private folder
/// (`/tmp`, the runtime folder) may hold the harness's own folder, which is put back in it.
pub(crate) fn conflict(
    private: &[PathBuf],
    hide: &[PathBuf],
    home_dir: Option<&Path>,
    agents_home: &Path,
    program: &Path,
) -> Option<String> {
    for p in private {
        if home_dir.is_some_and(|d| d.starts_with(p)) {
            return Some(format!(
                "Your home folder is inside {}, which the sandbox replaces with an empty one of its own, and a harness needs its settings there.",
                p.display()
            ));
        }
        if program.starts_with(p) {
            return Some(format!(
                "The harness's program ({}) is inside {}, which the sandbox replaces with an empty one of its own.",
                program.display(),
                p.display()
            ));
        }
    }
    for h in hide {
        if h == Path::new("/") {
            return Some("The vault is the whole file system, so a sandbox cannot hide it.".into());
        }
        if home_dir.is_some_and(|d| d.starts_with(h)) {
            return Some(format!(
                "{} holds your home folder, so a sandbox cannot hide it from a harness, which needs its own settings there.",
                h.display()
            ));
        }
        if agents_home.starts_with(h) {
            return Some(format!(
                "{} holds the folder where harnesses work in notes-only conversations ({}), so a sandbox cannot hide it.",
                h.display(),
                agents_home.display()
            ));
        }
        if program.starts_with(h) {
            return Some(format!(
                "The harness's program ({}) is inside {}, which the sandbox hides.",
                program.display(),
                h.display()
            ));
        }
    }
    None
}

/// The sandbox before its own folders: the whole system as it is, but a `/dev` of its own (with
/// `null`, `zero`, `urandom`, `tty`, `pts` and `shm`), since a bind mount gives no device access and
/// a harness that sends a child's output to `/dev/null` would fail; and processes of its own.
const BASE: [&str; 8] = [
    "--bind",
    "/",
    "/",
    "--dev",
    "/dev",
    "--unshare-pid",
    "--proc",
    "/proc",
];

/// Bubblewrap's arguments: the whole file system as it is; the private folders replaced by empty
/// ones of its own, with `cwd` (the harnesses' folder) put back if it is in one of them; the
/// hidden folders replaced by empty read-only ones; a process namespace of its own; starting in
/// `cwd`, then the program.
pub(crate) fn bwrap_args(
    private: &[PathBuf],
    hide: &[PathBuf],
    cwd: &Path,
    program: &Path,
    args: &[String],
) -> Vec<String> {
    let mut out: Vec<String> = BASE.iter().map(|s| s.to_string()).collect();
    for p in private {
        out.extend(["--tmpfs".into(), p.to_string_lossy().into_owned()]);
    }
    if private.iter().any(|p| cwd.starts_with(p)) {
        let c = cwd.to_string_lossy().into_owned();
        out.extend(["--bind".into(), c.clone(), c]);
    }
    for h in hide {
        let h = h.to_string_lossy().into_owned();
        out.extend(["--tmpfs".into(), h.clone(), "--remount-ro".into(), h]);
    }
    // Not --die-with-parent: it ties bubblewrap to the thread that started it, and Ox starts a
    // harness from a thread that ends. A harness ends by itself when its input closes.
    out.extend([
        "--chdir".into(),
        cwd.to_string_lossy().into_owned(),
        "--".into(),
    ]);
    out.push(program.to_string_lossy().into_owned());
    out.extend(args.iter().cloned());
    out
}

#[cfg(target_os = "linux")]
static WORKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether bubblewrap can start a sandbox here (once it has, it is not asked again).
#[cfg(target_os = "linux")]
fn works(bwrap: &Path) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    if WORKS.load(Ordering::SeqCst) {
        return Ok(());
    }
    let out = std::process::Command::new(bwrap)
        .args(BASE)
        .args(["--", "true"])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("bubblewrap ({}) did not start: {e}", bwrap.display()))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!(
            "bubblewrap could not start a sandbox on this computer ({why}). Some systems turn off the user namespaces it needs."
        ));
    }
    WORKS.store(true, Ordering::SeqCst);
    Ok(())
}

/// The program and arguments that run `cfg`'s harness in the sandbox, or why it cannot be.
#[cfg(target_os = "linux")]
pub(crate) fn wrap(v: &Vault, cfg: &AgentCfg) -> Result<(PathBuf, Vec<String>), String> {
    if let Some(why) = outside(cfg) {
        return Err(why);
    }
    let refused = |why: String| {
        format!(
            "{} cannot have a notes-only conversation here: {why} Without a sandbox, its own tools could open any note in the vault. Ox's own agent (Ollama) has notes-only conversations without one.",
            cfg.name
        )
    };
    let bwrap = presets::find_program("bwrap").ok_or_else(|| {
        refused("it would run in a sandbox that hides the vault, and that needs bubblewrap (`bwrap`), which is not on this computer. Install it (Fedora: `sudo dnf install bubblewrap`; Debian and Ubuntu: `sudo apt install bubblewrap`).".into())
    })?;
    works(&bwrap).map_err(refused)?;
    let agents_home = home(v);
    std::fs::create_dir_all(&agents_home).map_err(|e| format!("{}: {e}", agents_home.display()))?;
    let agents_home = agents_home.canonicalize().unwrap_or(agents_home);
    let private = private();
    let hide = hidden(v, cfg);
    let home_dir = std::env::var_os("HOME").map(PathBuf::from);
    let program = cfg
        .command
        .canonicalize()
        .unwrap_or_else(|_| cfg.command.clone());
    if let Some(why) = conflict(&private, &hide, home_dir.as_deref(), &agents_home, &program) {
        return Err(refused(why));
    }
    Ok((
        bwrap,
        bwrap_args(&private, &hide, &agents_home, &cfg.command, &cfg.args),
    ))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn wrap(_: &Vault, cfg: &AgentCfg) -> Result<(PathBuf, Vec<String>), String> {
    if let Some(why) = outside(cfg) {
        return Err(why);
    }
    Err(format!(
        "{} cannot have a notes-only conversation here: it would run in a sandbox that hides the vault, and Ox has one only on Linux (bubblewrap). Without it, its own tools could open any note in the vault. Ox's own agent (Ollama) has notes-only conversations without one.",
        cfg.name
    ))
}

/// A harness whose tools run outside any sandbox Ox starts it in: no notes-only conversations.
fn outside(cfg: &AgentCfg) -> Option<String> {
    (!cfg.outside.is_empty()).then(|| {
        format!(
            "{} cannot have notes-only conversations: {} Ox's own agent (Ollama) has notes-only conversations.",
            cfg.name, cfg.outside
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_harness_that_runs_its_tools_elsewhere_is_refused() {
        let all = presets::presets();
        let by = |id: &str| all.iter().find(|a| a.id == id).unwrap();
        let why = outside(by("hermes")).expect("Hermes runs its tools in its gateway");
        assert!(
            why.starts_with("Hermes cannot have notes-only conversations: `hermes acp` hands")
                && why.contains("gateway")
                && why.contains("Ox's own agent"),
            "{why}"
        );
        assert_eq!(outside(by("claude-code")), None);
        assert_eq!(outside(by("opencode")), None);
    }

    #[test]
    fn the_command_line_hides_each_folder_read_only() {
        let private = [PathBuf::from("/tmp"), PathBuf::from("/run/user/1")];
        let a = bwrap_args(
            &private,
            &[PathBuf::from("/v"), PathBuf::from("/run/user/1/ox")],
            Path::new("/s/ox/agents"),
            Path::new("/bin/agent"),
            &["acp".into()],
        );
        let s = a.join(" ");
        // /tmp and the runtime folder of its own first, writable; then the hidden folders.
        assert!(
            s.starts_with(
                "--bind / / --dev /dev --unshare-pid --proc /proc --tmpfs /tmp --tmpfs /run/user/1 --tmpfs /v --remount-ro /v"
            ),
            "{s}"
        );
        assert!(
            !s.contains("--bind /s"),
            "its folder is not in a private one: {s}"
        );
        assert!(
            s.contains("--tmpfs /run/user/1/ox --remount-ro /run/user/1/ox"),
            "{s}"
        );
        assert!(s.ends_with("--chdir /s/ox/agents -- /bin/agent acp"), "{s}");
        assert!(!s.contains("die-with-parent"), "{s}");
        // The harnesses' folder in /tmp is put back in the sandbox's own /tmp.
        let s = bwrap_args(
            &private,
            &[],
            Path::new("/tmp/x/ox/agents"),
            Path::new("/bin/agent"),
            &[],
        )
        .join(" ");
        assert!(
            s.contains(
                "--tmpfs /tmp --tmpfs /run/user/1 --bind /tmp/x/ox/agents /tmp/x/ox/agents --chdir"
            ),
            "{s}"
        );
    }

    #[test]
    fn tmp_and_the_runtime_folder_are_its_own() {
        let p = private();
        assert_eq!(p[0], Path::new("/tmp").canonicalize().unwrap());
        if let Some(r) = std::env::var_os("XDG_RUNTIME_DIR").filter(|r| !r.is_empty())
            && let Ok(r) = PathBuf::from(r).canonicalize()
        {
            assert!(p.contains(&r), "{p:?}");
        }
    }

    #[test]
    fn claude_codes_records_of_a_folder() {
        assert_eq!(
            claude_projects(Path::new("/home/u"), Path::new("/home/u/My Notes.v2")),
            PathBuf::from("/home/u/.claude/projects/-home-u-My-Notes-v2")
        );
    }

    #[test]
    fn folders_it_cannot_hide() {
        let home = Path::new("/home/u");
        let agents = Path::new("/home/u/.local/state/ox/agents");
        let tmp = [PathBuf::from("/tmp")];
        let ok = conflict(
            &tmp,
            &[PathBuf::from("/home/u/notes")],
            Some(home),
            agents,
            Path::new("/usr/bin/a"),
        );
        assert_eq!(ok, None);
        assert!(
            conflict(
                &tmp,
                &[PathBuf::from("/home/u")],
                Some(home),
                agents,
                Path::new("/usr/bin/a")
            )
            .unwrap()
            .contains("home folder")
        );
        assert!(
            conflict(
                &tmp,
                &[PathBuf::from("/home")],
                Some(home),
                agents,
                Path::new("/usr/bin/a")
            )
            .is_some()
        );
        assert!(
            conflict(
                &tmp,
                &[PathBuf::from("/")],
                Some(home),
                agents,
                Path::new("/usr/bin/a")
            )
            .is_some()
        );
        assert!(
            conflict(
                &tmp,
                &[PathBuf::from("/home/u/notes")],
                Some(home),
                agents,
                Path::new("/home/u/notes/bin/a")
            )
            .unwrap()
            .contains("program")
        );
        let state = Path::new("/data/state/ox/agents");
        assert!(
            conflict(
                &tmp,
                &[PathBuf::from("/data")],
                Some(home),
                state,
                Path::new("/usr/bin/a")
            )
            .unwrap()
            .contains("harnesses work")
        );
        // /tmp of its own: a harness's folder may be there, its program and the home folder not.
        assert_eq!(
            conflict(
                &tmp,
                &[],
                Some(home),
                Path::new("/tmp/s/ox/agents"),
                Path::new("/usr/bin/a")
            ),
            None
        );
        assert!(
            conflict(&tmp, &[], Some(home), agents, Path::new("/tmp/a/bin/agent"))
                .unwrap()
                .contains("program")
        );
        assert!(
            conflict(
                &tmp,
                &[],
                Some(Path::new("/tmp/home")),
                agents,
                Path::new("/usr/bin/a")
            )
            .unwrap()
            .contains("home folder")
        );
    }

    #[test]
    fn the_vault_its_real_path_and_the_folders_listed_are_hidden() {
        let d = tempfile::tempdir().unwrap();
        let vault = d.path().join("notes");
        let backup = d.path().join("backup");
        let home = d.path().join("computer");
        for f in [&vault, &backup, &home] {
            std::fs::create_dir_all(f).unwrap();
        }
        std::fs::write(
            home.join("device.toml"),
            format!(
                "[plugins.agent]\nhide = [{:?}, \"/no/such/folder\"]\n",
                backup.to_string_lossy()
            ),
        )
        .unwrap();
        // The vault opened through a link: its real folder is the one hidden.
        let link = d.path().join("link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&vault, &link).unwrap();
        #[cfg(not(unix))]
        let link = vault.clone();
        let v = Vault::open(&link).unwrap();
        v.set_computer_dir(Some(home.clone()));
        let cfg = presets::presets().into_iter().next().unwrap();
        let h = hidden(&v, &cfg);
        let real = |p: &Path| p.canonicalize().unwrap();
        assert!(h.contains(&real(&vault)), "{h:?}");
        assert!(h.contains(&real(&backup)), "{h:?}");
        assert!(h.contains(&real(&home)), "{h:?}");
        assert!(!h.contains(&link), "not the link itself: {h:?}");
        assert!(!h.iter().any(|p| p.starts_with("/no/such")), "{h:?}");
        // Set in the vault's own settings, the list is ignored.
        std::fs::create_dir_all(vault.join(".ox")).unwrap();
        std::fs::write(
            vault.join(".ox/config.toml"),
            "[plugins.agent]\nhide = []\n",
        )
        .unwrap();
        v.reload_config();
        assert!(hidden(&v, &cfg).contains(&real(&backup)));
    }

    #[test]
    fn only_the_conversations_folder_is_its_own() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("conv");
        std::fs::create_dir_all(f.join("sub")).unwrap();
        std::fs::write(d.path().join("secret.md"), "x").unwrap();
        let f = f.canonicalize().unwrap();
        assert!(in_folder(&f, &f.join("sub/new.txt")));
        assert!(in_folder(&f, &f.join("made-later.txt")));
        assert!(!in_folder(&f, &f.join("../secret.md")));
        assert!(!in_folder(&f, &d.path().join("secret.md")));
        assert!(!in_folder(&f, &f.join("no/such/folder/x")));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.path().join("secret.md"), f.join("link.md")).unwrap();
            assert!(
                !in_folder(&f, &f.join("link.md")),
                "a link out of the folder"
            );
        }
    }
}
