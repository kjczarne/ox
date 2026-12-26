//! `.ox/.gitignore`: the lines that keep this machine's own files out of Git for the `git`
//! program, as Ox's Git panel keeps them out by itself (`machine_file`). `ox gitignore` writes
//! them between two marker lines and keeps them up to date as Ox gains files of its own: a new
//! entry in `MACHINE_FILES` is all a feature needs. Lines outside the markers are the user's,
//! and kept byte for byte.

use super::{MACHINE_FILES, machine_file};
use std::path::Path;

/// The file, from the vault's root.
pub const FILE: &str = ".ox/.gitignore";
/// The lines around Ox's block.
pub const BEGIN: &str = "# >>> ox gitignore";
pub const END: &str = "# <<< ox gitignore";

/// What the block says about itself, under `BEGIN`.
const ABOUT: [&str; 4] = [
    "# This machine's own files: Ox's index and layout, its records of agents' changes and",
    "# approved command lines, the Agent panel's conversations, the GitHub cache and running",
    "# kernels. Ox's Git panel never commits them; with these lines, neither does the git",
    "# program. `ox gitignore` keeps this block up to date: add your own lines outside it.",
];

/// The header `ox logbook init` wrote before the markers (OX-147): a file that starts with it
/// is taken over, its patterns becoming the block.
const LEGACY: [&str; 2] = [
    "# This machine's own files: Ox's index, layout and records. Ox's Git panel never",
    "# commits them; with this file, neither does the git program.",
];

/// The patterns, relative to `.ox/`: `/index.sqlite*`, `/chats/`.
pub fn patterns() -> Vec<String> {
    MACHINE_FILES
        .iter()
        .map(|f| {
            let f = f.trim_start_matches(".ox/");
            match f.strip_suffix("/*") {
                Some(dir) => format!("/{dir}/"),
                None => format!("/{f}"),
            }
        })
        .collect()
}

/// A pattern as compared with another: `/chats/*` (as `ox logbook init` wrote it before the
/// markers) is `/chats/`.
fn same(p: &str) -> &str {
    p.strip_suffix('*')
        .filter(|q| q.ends_with('/'))
        .unwrap_or(p)
}

/// Ox's block, from `BEGIN` to `END`, each line ending with `eol`.
fn block_with(eol: &str) -> String {
    let mut out = String::new();
    let lines = std::iter::once(BEGIN.to_string())
        .chain(ABOUT.iter().map(|l| l.to_string()))
        .chain(patterns())
        .chain(std::iter::once(END.to_string()));
    for l in lines {
        out.push_str(&l);
        out.push_str(eol);
    }
    out
}

/// Ox's block, as a new `.ox/.gitignore` holds it.
pub fn block() -> String {
    block_with("\n")
}

/// What bringing the file up to date does.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Update {
    /// The file's text afterwards.
    pub text: String,
    /// Whether there was a file.
    pub existed: bool,
    /// Whether the text changes.
    pub changed: bool,
    /// The patterns the block gains and loses. Both are empty when only its comments or its
    /// order change.
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

impl Update {
    /// Whether Git ignores less, or more, than it should: no file, or patterns that differ.
    pub fn outdated(&self) -> bool {
        !self.existed || !self.added.is_empty() || !self.removed.is_empty()
    }
}

/// The file's text with Ox's block brought up to date. The block replaces the one there (or a
/// header `ox logbook init` wrote before the markers, with its patterns); with neither, it goes
/// first, so the user's own lines after it have the last word, as Git reads them. Everything
/// else is kept, and a file with CRLF line endings keeps them.
pub fn update(existing: Option<&str>) -> Result<Update, String> {
    let Some(old) = existing else {
        return Ok(Update {
            text: block(),
            existed: false,
            changed: true,
            added: patterns(),
            removed: Vec::new(),
        });
    };
    let eol = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = old.split_inclusive('\n').collect();
    let bare = |l: &str| l.trim_end_matches(['\n', '\r']).trim_end().to_string();
    let begins: Vec<usize> = (0..lines.len())
        .filter(|&i| bare(lines[i]) == BEGIN)
        .collect();
    // The lines that are Ox's: [start, end).
    let ours = match begins.as_slice() {
        [] if lines.len() >= 2 && bare(lines[0]) == LEGACY[0] && bare(lines[1]) == LEGACY[1] => {
            let known = |l: &str| patterns().iter().any(|q| same(q) == same(l));
            let end = (2..lines.len())
                .find(|&i| !known(&bare(lines[i])))
                .unwrap_or(lines.len());
            Some((0, end))
        }
        [] => None,
        [b] => {
            let e = (b + 1..lines.len())
                .find(|&i| bare(lines[i]) == END)
                .ok_or_else(|| {
                    format!("{FILE} has a `{BEGIN}` line but no `{END}` after it: put it back, or delete Ox's lines and run `ox gitignore` again")
                })?;
            Some((*b, e + 1))
        }
        _ => {
            return Err(format!(
                "{FILE} has more than one `{BEGIN}` line: keep one block and run `ox gitignore` again"
            ));
        }
    };
    let was: Vec<String> = match ours {
        Some((s, e)) => lines[s..e]
            .iter()
            .map(|l| bare(l))
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect(),
        None => Vec::new(),
    };
    let now = patterns();
    let missing = |p: &String, from: &[String]| !from.iter().any(|q| same(q) == same(p));
    let added: Vec<String> = now.iter().filter(|p| missing(p, &was)).cloned().collect();
    let removed: Vec<String> = was.iter().filter(|p| missing(p, &now)).cloned().collect();
    let new_block = block_with(eol);
    let text = match ours {
        Some((s, e)) => {
            let old_block: String = lines[s..e].concat();
            // A block that is the last thing in the file may lack the final line ending.
            if old_block.trim_end_matches(['\n', '\r']) == new_block.trim_end_matches(['\n', '\r'])
            {
                old.to_string()
            } else {
                format!(
                    "{}{}{}",
                    lines[..s].concat(),
                    new_block,
                    lines[e..].concat()
                )
            }
        }
        None if old.trim().is_empty() => new_block,
        None => format!("{new_block}{eol}{old}"),
    };
    Ok(Update {
        changed: text != old,
        text,
        existed: true,
        added,
        removed,
    })
}

/// Bring the vault's `.ox/.gitignore` up to date, making `.ox/` if need be; with `dry`, only say
/// what that would do.
pub fn apply(root: &Path, dry: bool) -> Result<Update, String> {
    let path = root.join(FILE);
    let existing = match std::fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("reading {FILE}: {e}")),
    };
    let u = update(existing.as_deref())?;
    if u.changed && !dry {
        std::fs::create_dir_all(root.join(".ox")).map_err(|e| format!("making .ox/: {e}"))?;
        std::fs::write(&path, &u.text).map_err(|e| format!("writing {FILE}: {e}"))?;
    }
    Ok(u)
}

/// The machine's files that Git tracks all the same (committed before they were ignored), as
/// vault paths; None when the vault is in no repository. Ignoring a file does not untrack it.
pub fn tracked(root: &Path) -> Option<Vec<String>> {
    let mut out: Vec<String> = in_index(root)?
        .into_iter()
        .filter(|p| machine_file(p))
        .collect();
    out.sort();
    out.dedup();
    Some(out)
}

/// The files Git tracks in the vault, as vault paths; None outside a repository.
#[cfg(feature = "libgit")]
fn in_index(root: &Path) -> Option<Vec<String>> {
    let repo = git2::Repository::discover(root).ok()?;
    let top = std::fs::canonicalize(repo.workdir()?).ok()?;
    let root = std::fs::canonicalize(root).ok()?;
    let rel = root.strip_prefix(&top).ok()?;
    let prefix: String = rel
        .components()
        .map(|c| format!("{}/", c.as_os_str().to_string_lossy()))
        .collect();
    let index = repo.index().ok()?;
    Some(
        index
            .iter()
            .filter_map(|e| {
                let p = String::from_utf8_lossy(&e.path).into_owned();
                p.strip_prefix(&prefix).map(str::to_string)
            })
            .collect(),
    )
}

/// The same from the `git` program, whose `ls-files` gives paths from the folder it runs in.
#[cfg(not(feature = "libgit"))]
fn in_index(root: &Path) -> Option<Vec<String>> {
    let out = std::process::Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(root)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let files = text.split('\0').filter(|p| !p.is_empty());
    out.status
        .success()
        .then(|| files.map(str::to_string).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<&str> {
        s.lines().collect()
    }

    #[test]
    fn a_new_file_is_the_block_with_every_machine_file() {
        let u = update(None).unwrap();
        assert!(!u.existed && u.changed && u.outdated());
        assert_eq!(u.text, block());
        assert_eq!(u.added, patterns());
        let l = lines(&u.text);
        assert_eq!(l.first(), Some(&BEGIN));
        assert_eq!(l.last(), Some(&END));
        for p in [
            "/workspace.json",
            "/agents.json",
            "/sendto.json",
            "/index.sqlite*",
            "/chats/",
            "/github/",
            "/kernels/",
        ] {
            assert!(l.contains(&p), "{p} missing from\n{}", u.text);
        }
        // Shared settings stay in Git.
        for f in [
            "config.toml",
            "keymap.toml",
            "vimrc",
            "tags.yaml",
            "review.toml",
        ] {
            assert!(!u.text.contains(f), "{f}");
        }
    }

    #[test]
    fn an_up_to_date_file_is_left_alone() {
        let text = format!("{}/drafts/\n", block());
        let u = update(Some(&text)).unwrap();
        assert!(u.existed && !u.changed && !u.outdated());
        assert_eq!(u.text, text);
        // At the end of the file without its last line ending, too.
        let bare = block().trim_end().to_string();
        let u = update(Some(&bare)).unwrap();
        assert!(!u.changed);
        assert_eq!(u.text, bare);
    }

    #[test]
    fn an_old_block_is_rewritten_and_the_users_lines_are_kept() {
        let old = format!(
            "# mine\n/scratch.md\n{BEGIN}\n# an older comment\n/workspace.json\n/retired.json\n{END}\n!/keep-me\n"
        );
        let u = update(Some(&old)).unwrap();
        assert!(u.changed && u.outdated());
        assert_eq!(u.removed, ["/retired.json"]);
        assert!(u.added.contains(&"/kernels/".to_string()));
        assert!(!u.added.contains(&"/workspace.json".to_string()));
        assert_eq!(
            u.text,
            format!("# mine\n/scratch.md\n{}!/keep-me\n", block())
        );
        // Run again: nothing to do.
        assert!(!update(Some(&u.text)).unwrap().changed);
    }

    #[test]
    fn a_block_with_only_its_comments_changed_is_rewritten_but_not_outdated() {
        let old = block().replace(ABOUT[0], "# words from an older Ox");
        let u = update(Some(&old)).unwrap();
        assert!(u.changed && !u.outdated());
        assert_eq!(u.text, block());
    }

    #[test]
    fn a_hand_written_file_gets_the_block_first() {
        let old = "/scratch.md\n/index.sqlite*\n";
        let u = update(Some(old)).unwrap();
        assert_eq!(u.text, format!("{}\n{old}", block()));
        assert_eq!(u.added, patterns());
        // An empty file is replaced.
        assert_eq!(update(Some("\n")).unwrap().text, block());
    }

    #[test]
    fn the_file_logbook_init_wrote_before_the_markers_is_taken_over() {
        // As `ox logbook init` wrote it before `/kernels/`, with a line of the user's after.
        let old = format!(
            "{}\n{}\n/workspace.json\n/agents.json\n/sendto.json\n/index.sqlite*\n/chats/*\n/github/*\n/mine/\n",
            LEGACY[0], LEGACY[1]
        );
        let u = update(Some(&old)).unwrap();
        assert_eq!(u.added, ["/kernels/"]);
        assert!(u.removed.is_empty(), "{:?}", u.removed);
        assert_eq!(u.text, format!("{}/mine/\n", block()));
    }

    #[test]
    fn crlf_endings_are_kept() {
        let old = "/scratch.md\r\n";
        let u = update(Some(old)).unwrap();
        assert!(u.text.ends_with("\r\n/scratch.md\r\n"));
        assert!(!u.text.replace("\r\n", "").contains('\n'));
        assert!(!update(Some(&u.text)).unwrap().changed);
    }

    #[test]
    fn a_broken_block_is_refused_rather_than_guessed_at() {
        let e = update(Some(&format!("{BEGIN}\n/workspace.json\n/mine\n"))).unwrap_err();
        assert!(e.contains(END), "{e}");
        let two = format!("{}{}", block(), block());
        assert!(update(Some(&two)).unwrap_err().contains("more than one"));
    }

    #[test]
    fn apply_writes_only_when_asked_and_only_when_changed() {
        let d = tempfile::tempdir().unwrap();
        let u = apply(d.path(), true).unwrap();
        assert!(u.changed && !d.path().join(FILE).exists());
        let u = apply(d.path(), false).unwrap();
        assert!(u.changed);
        assert_eq!(
            std::fs::read_to_string(d.path().join(FILE)).unwrap(),
            block()
        );
        let u = apply(d.path(), false).unwrap();
        assert!(!u.changed && !u.outdated());
    }

    #[test]
    fn tracked_lists_the_machine_files_in_gits_index_under_the_vault() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(tracked(d.path()), None);
        let repo = git2::Repository::init(d.path()).unwrap();
        let vault = d.path().join("Notes");
        for f in [
            "Notes/.ox/workspace.json",
            "Notes/.ox/config.toml",
            "Notes/Team/.ox/index.sqlite",
            "Notes/a.md",
            "Other/.ox/workspace.json",
        ] {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "x").unwrap();
        }
        assert_eq!(tracked(&vault), Some(vec![]));
        let mut index = repo.index().unwrap();
        index
            .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
            .unwrap();
        index.write().unwrap();
        assert_eq!(
            tracked(&vault),
            Some(vec![
                ".ox/workspace.json".to_string(),
                "Team/.ox/index.sqlite".to_string()
            ])
        );
    }
}
