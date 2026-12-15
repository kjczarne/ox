//! The Logbook's gate in the Git plugin (OX-163). Before a commit, the changed records are put
//! in canonical form through the save path, then checked against the last commit and the
//! vault's records, as a `pre-commit` hook checks what is staged. Before a push, the commits the
//! remote lacks are checked as `ox validate --range` checks them, through either backend. A
//! refusal, Ox's or a hook's or the remote's, carries the gate's problems, by vault path, to the
//! Git panel.

use super::{Backend, Problem, RepoStatus, Scope, to_vault};
use crate::logbook::Book;
use crate::logbook::guard::place;
use crate::vault::Vault;
use ox_logbook::gate;
use ox_logbook::record::{self, Parsed, Record};
use ox_logbook::rules::Problem as LbProblem;
use std::collections::HashMap;

/// Whether two vault folders overlap: one holds the other.
fn overlaps(a: &str, b: &str) -> bool {
    let under = |x: &str, y: &str| y.is_empty() || x == y || x.starts_with(&format!("{y}/"));
    under(a, b) || under(b, a)
}

/// The vault's logbooks in (or around) this repository's folder.
pub(crate) fn logbooks_in(v: &Vault, sc: &Scope) -> Vec<Book> {
    v.logbooks()
        .iter()
        .filter(|b| overlaps(&b.dir, &sc.repo.folder))
        .cloned()
        .collect()
}

/// A refusal of `what` (a commit, a push) for the gate's problems; `by` says whose gate.
pub(crate) fn refusal(by: &str, what: &str, problems: Vec<LbProblem>) -> Problem {
    let errors: Vec<&LbProblem> = problems.iter().filter(|p| p.is_error()).collect();
    let message = match errors.first() {
        Some(first) => {
            let more = match errors.len() {
                1 => String::new(),
                n => format!(" (and {} more: the Git panel lists them)", n - 1),
            };
            format!(
                "{by} refuses the {what}: {} {}: {}{more}",
                first.rule.code(),
                first.path,
                first.message
            )
        }
        None => format!("{by} refuses the {what}"),
    };
    Problem {
        code: "gate",
        message,
        problems,
    }
}

/// The gate's problems in a hook's or a remote's output, as a refusal of `what` (None: there
/// are none in it). Their paths are from the repository's top.
pub(crate) fn refusal_in(what: &str, output: &str) -> Option<Problem> {
    let problems: Vec<LbProblem> = output.lines().filter_map(LbProblem::from_line).collect();
    if !problems.iter().any(LbProblem::is_error) {
        return None;
    }
    let by = if output.contains("remote:") || what == "push" && output.contains("hook declined") {
        "The remote's Logbook gate"
    } else {
        "The Logbook's Git hook"
    };
    Some(refusal(by, what, problems))
}

/// A backend's refusal with its problems' paths, from the repository's top, as vault paths.
pub(crate) fn in_vault(mut p: Problem, b: &dyn Backend, sc: &Scope) -> Problem {
    let (_, prefix) = b.top();
    for q in &mut p.problems {
        if let Some(r) = to_vault(prefix, &q.path) {
            let path = sc.repo.vault_path(&r);
            // The message names its first error by its path.
            let code = q.rule.code();
            p.message = p.message.replacen(
                &format!("{code} {}: ", q.path),
                &format!("{code} {path}: "),
                1,
            );
            q.path = path;
        }
    }
    p
}

/// A changed file of a logbook: its path in the repository's folder, in the vault and in the
/// logbook.
type File = (String, String, String);

/// One changed file of a logbook: its path in the logbook, and its text in the last commit
/// and on disk.
struct Changed {
    rel: String,
    old: Option<String>,
    new: Option<String>,
}

/// Before a commit of every change in the repository's folder: drafts and entities into
/// canonical form, then the gate. Refused with any error.
pub(crate) fn before_commit(
    v: &Vault,
    b: &dyn Backend,
    sc: &Scope,
    st: &RepoStatus,
) -> Result<(), Problem> {
    if logbooks_in(v, sc).is_empty() {
        return Ok(());
    }
    let mut rels: Vec<String> = st
        .changes
        .iter()
        .flat_map(|c| std::iter::once(c.path.clone()).chain(c.from.clone()))
        .collect();
    rels.sort();
    rels.dedup();
    let mut by_book: Vec<(Book, Vec<File>)> = Vec::new();
    for rel in rels {
        let path = sc.repo.vault_path(&rel);
        let Some((book, in_book)) = place(v, &path) else {
            continue;
        };
        match by_book.iter_mut().find(|(b, _)| b.dir == book.dir) {
            Some((_, files)) => files.push((rel, path, in_book)),
            None => by_book.push((book, vec![(rel, path, in_book)])),
        }
    }
    // Another program may have changed them, unseen by the watcher yet: the index and the
    // Logbook's tables read them now, so the gate sees what will be committed.
    v.handle_fs_events(
        by_book
            .iter()
            .flat_map(|(_, files)| files.iter().map(|(_, path, _)| v.root().join(path))),
    );
    let mut found = Vec::new();
    for (book, files) in by_book {
        // Canonical form, as `ox logbook fmt` writes it: never a sealed entry.
        for (_, path, in_book) in &files {
            let Ok(text) = std::fs::read_to_string(v.root().join(path)) else {
                continue;
            };
            if !matches!(record::parse(in_book, &text), Parsed::Record(r) if !r.is_sealed()) {
                continue;
            }
            if let Ok(t) = gate::format(&book.lb, in_book, &text)
                && t != text
            {
                v.write(path, &t, None, false).map_err(|e| {
                    Problem::new("gate", format!("{path}: not put in canonical form: {e}"))
                })?;
            }
        }
        let mut changed = Vec::new();
        for (rel, path, in_book) in files {
            let old = b
                .show_head(&rel)?
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
            let new = std::fs::read_to_string(v.root().join(&path)).ok();
            changed.push(Changed {
                rel: in_book,
                old,
                new,
            });
        }
        found.extend(check(v, &book, &changed));
    }
    if found.iter().any(LbProblem::is_error) {
        gate::sort(&mut found);
        return Err(refusal("The Logbook's gate", "commit", found));
    }
    Ok(())
}

/// The gate over one logbook's changed files, by vault path: each file as a save of it over
/// its last commit would be checked, with a record that moved followed by its ID.
fn check(v: &Vault, book: &Book, changed: &[Changed]) -> Vec<LbProblem> {
    let parse = |rel: &str, text: &Option<String>| -> Option<Record> {
        match record::parse(rel, text.as_deref()?) {
            Parsed::Record(r) => Some(*r),
            _ => None,
        }
    };
    let new_by_id: HashMap<String, Record> = changed
        .iter()
        .filter_map(|c| parse(&c.rel, &c.new))
        .map(|r| (r.id.clone(), r))
        .collect();
    let lb = &book.lb;
    let run = |recs: &dyn ox_logbook::tree::Records| {
        let mut out = Vec::new();
        for c in changed {
            match (&c.old, &c.new) {
                (old, Some(new)) => {
                    out.extend(gate::check_save(lb, recs, &c.rel, old.as_deref(), new).problems)
                }
                (Some(old), None) => match parse(&c.rel, &c.old) {
                    Some(r) if new_by_id.contains_key(&r.id) => {
                        out.extend(gate::check_change(lb, &r, new_by_id.get(&r.id)))
                    }
                    _ => out.extend(gate::check_delete(lb, recs, &c.rel, old).problems),
                },
                (None, None) => {}
            }
        }
        out
    };
    let mut out = v.with_records(book, |recs| run(recs)).unwrap_or_else(|e| {
        eprintln!("ox: {e}");
        run(&ox_logbook::tree::Tree::default())
    });
    for p in &mut out {
        p.path = book.vault_path(&p.path);
    }
    out.dedup();
    out
}

/// Before a commit: the blobs of a store that Git LFS keeps (OX-164) are committed only where
/// Git LFS runs. Not through Ox's Git library, which has none; nor through a `git` without it,
/// which would put the blobs themselves into the history for good.
pub(crate) fn lfs_ready(
    v: &Vault,
    b: &dyn Backend,
    sc: &Scope,
    paths: &[String],
) -> Result<(), Problem> {
    for rel in paths {
        let path = sc.repo.vault_path(rel);
        let Some(book) = v.logbook_of(&path) else {
            continue;
        };
        let Some(in_book) = book.rel(&path) else {
            continue;
        };
        if ox_logbook::blobs::named_by_path(&book.lb, in_book).is_none() {
            continue;
        }
        let attrs =
            std::fs::read_to_string(v.root().join(book.vault_path(".logbook/.gitattributes")))
                .unwrap_or_default();
        if !ox_logbook::blobs::kept_by_lfs(&attrs) {
            continue;
        }
        if b.name() == "library" {
            return Err(Problem::new(
                "lfs",
                "This logbook's blobs are kept by Git LFS, which Ox's Git library cannot run: set the Git plugin to use the git program, with git-lfs installed",
            ));
        }
        if b.setting("filter.lfs.process").is_none() && b.setting("filter.lfs.clean").is_none() {
            return Err(Problem::new(
                "lfs",
                "This logbook's blobs are kept by Git LFS, which is not set up here: install git-lfs and run `git lfs install`, then commit again",
            ));
        }
        return Ok(());
    }
    Ok(())
}

/// Before a push: the commits the remote lacks (those after the upstream, else those on no
/// remote-tracking branch), each against its parents, and the tree pushed.
pub(crate) fn before_push(
    v: &Vault,
    b: &dyn Backend,
    sc: &Scope,
    st: &RepoStatus,
) -> Result<(), Problem> {
    if logbooks_in(v, sc).is_empty() || (st.upstream.is_some() && st.ahead == 0) {
        return Ok(());
    }
    let hide = match &st.upstream {
        Some(u) => vec![u.clone()],
        None => b.remote_heads()?,
    };
    let h = b.history();
    let found = ox_logbook::source::check_commits(&*h, "HEAD", &hide).map_err(|e| {
        Problem::new(
            "git",
            format!("The Logbook's gate could not read the commits to push: {e}"),
        )
    })?;
    if found.iter().any(LbProblem::is_error) {
        let p = refusal("The Logbook's gate", "push", found);
        return Err(in_vault(p, b, sc));
    }
    Ok(())
}
