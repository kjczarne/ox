//! Git hooks for a repository that holds logbooks (OX-163): the gate before a commit and a
//! push, and on a server. `ox-gate hook install` (or `ox logbook hook install`) puts the first
//! two in place; Git runs them, and Ox's Git plugin runs the same checks itself.

use crate::rules::{self, Problem};
use crate::source::{self, git};
use std::path::{Path, PathBuf};

/// The hooks `install` puts in place.
pub const INSTALLED: &[&str] = &["pre-commit", "pre-push"];

/// What marks a hook as the gate's.
const MARK: &str = "# The Logbook's gate";

/// A hook's script, calling `program` (`ox-gate`, or `ox logbook`).
pub fn script(program: &str, hook: &str) -> String {
    format!(
        "#!/bin/sh\n{MARK}, put here by `{program} hook install`.\nexec {program} hook {hook} \"$@\"\n"
    )
}

/// The folder Git runs a repository's hooks from (`core.hooksPath` if it is set).
fn hooks_dir(repo: &Path) -> Result<PathBuf, String> {
    let out = git(repo, &["rev-parse", "--git-path", "hooks"], None)?;
    let rel = String::from_utf8_lossy(&out).trim().to_string();
    Ok(repo.join(rel))
}

/// Put the pre-commit and pre-push hooks in a repository, calling `program`, and return their
/// paths. A hook already there that is not the gate's is never replaced: nothing is written,
/// and the error says what to add to it.
pub fn install(repo: &Path, program: &str) -> Result<Vec<PathBuf>, String> {
    let dir = hooks_dir(repo)?;
    let mut theirs = Vec::new();
    for h in INSTALLED {
        let p = dir.join(h);
        if let Ok(text) = std::fs::read_to_string(&p)
            && !text.contains(MARK)
        {
            theirs.push(format!(
                "{} is there already: add `{program} hook {h} \"$@\" || exit 1` to it",
                p.display()
            ));
        }
    }
    if !theirs.is_empty() {
        return Err(theirs.join("\n"));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut out = Vec::new();
    for h in INSTALLED {
        let p = dir.join(h);
        std::fs::write(&p, script(program, h)).map_err(|e| format!("{}: {e}", p.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("{}: {e}", p.display()))?;
        }
        out.push(p);
    }
    Ok(out)
}

/// What a hook refuses, for its last line.
pub fn refused(hook: &str) -> &'static str {
    match hook {
        "pre-commit" => "the commit is refused",
        "pre-receive" => "the push is refused by the remote's gate",
        _ => "the push is refused",
    }
}

/// Run a hook in the repository at `repo`: `args` are Git's arguments to it, and `input` what
/// Git gave on its standard input. Returns the gate's problems; any error refuses.
pub fn run(hook: &str, repo: &Path, args: &[String], input: &str) -> Result<Vec<Problem>, String> {
    match hook {
        "pre-commit" => source::check_staged(repo),
        "pre-push" => {
            source::check_push(repo, args.first().map_or("origin", String::as_str), input)
        }
        "pre-receive" => source::check_receive(repo, input),
        other => Err(format!(
            "no hook {other}: the gate has pre-commit, pre-push and pre-receive"
        )),
    }
}

/// A hook's report: its problems, and a last line saying how it went.
pub fn report(hook: &str, problems: &[Problem]) -> (Vec<String>, String) {
    let lines = problems.iter().map(ToString::to_string).collect();
    let summary = rules::summary(problems);
    let last = if problems.iter().any(Problem::is_error) {
        format!("the Logbook's gate: {summary}: {}", refused(hook))
    } else {
        format!("the Logbook's gate: {summary}")
    };
    (lines, last)
}

#[cfg(test)]
mod tests;
