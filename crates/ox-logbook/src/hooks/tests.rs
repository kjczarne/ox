//! The hooks, against throwaway repositories.

use super::*;
use crate::testing::{BLI2, Repo};

fn repo() -> (tempfile::TempDir, Repo) {
    let d = tempfile::tempdir().unwrap();
    let r = Repo::init(&d.path().join("work"));
    (d, r)
}

fn codes(ps: &[Problem]) -> Vec<&'static str> {
    ps.iter().map(|p| p.rule.code()).collect()
}

const SEALED: &str = "lab/entries/expression.md";

/// One byte of a sealed entry changed.
fn change_sealed(r: &Repo) {
    let text = r.read(SEALED);
    r.write(SEALED, &text.replace("value: 12.5", "value: 12.6"));
}

#[test]
fn ox_163_the_pre_commit_hook_checks_what_is_staged() {
    let (_d, r) = repo();
    r.logbook("lab/");
    // The first commit: nothing before it.
    r.git(&["add", "-A"]);
    assert_eq!(run("pre-commit", &r.root, &[], "").unwrap(), vec![]);
    r.commit("a logbook");
    // A sealed entry changed on disk but not staged is not this commit's.
    change_sealed(&r);
    assert_eq!(run("pre-commit", &r.root, &[], "").unwrap(), vec![]);
    // Staged, it is refused.
    r.git(&["add", SEALED]);
    let p = run("pre-commit", &r.root, &[], "").unwrap();
    assert_eq!(codes(&p), ["LB402"]);
    assert_eq!(p[0].path, SEALED);
    let (lines, last) = report("pre-commit", &p);
    assert_eq!(lines, [p[0].to_string()]);
    assert_eq!(last, "the Logbook's gate: 1 error: the commit is refused");
    // Moved and unchanged, it is not; a staged draft with an error is.
    r.git(&["checkout", "HEAD", "--", SEALED]);
    r.mv(SEALED, "lab/2026/expression.md");
    r.git(&["add", "-A"]);
    assert_eq!(run("pre-commit", &r.root, &[], "").unwrap(), vec![]);
    r.write(
        "lab/entries/draft.md",
        &format!(
            "---\nid: {BLI2}\nkind: note@1\nstatus: draft\ndate: \"2026-11-21\"\nrecorded_by: {{type: human, user: ana}}\nsubjects: []\n---\n"
        ),
    );
    r.git(&["add", "-A"]);
    let p = run("pre-commit", &r.root, &[], "").unwrap();
    assert!(codes(&p).contains(&"LB403"), "{p:?}");
    assert!(p.iter().all(|p| p.path == "lab/entries/draft.md"), "{p:?}");
}

#[test]
fn ox_163_the_pre_push_hook_checks_what_the_remote_lacks() {
    let (d, r) = repo();
    let remote = d.path().join("remote.git");
    let bare = Repo::init(&remote);
    bare.git(&["config", "core.bare", "true"]);
    r.git(&["remote", "add", "origin", remote.to_str().unwrap()]);
    r.logbook("");
    let c1 = r.commit("a logbook");
    r.git(&["push", "-q", "-u", "origin", "main"]);
    let sealed = "entries/expression.md";
    let text = r.read(sealed);
    r.write(sealed, &text.replace("value: 12.5", "value: 12.6"));
    let c2 = r.commit("a sealed entry changed");
    let zero = "0".repeat(c1.len());
    let push = |line: String| run("pre-push", &r.root, &["origin".into()], &line).unwrap();
    // Onto the remote's branch: its commit is here, so the range is from it.
    let p = push(format!("refs/heads/main {c2} refs/heads/main {c1}\n"));
    assert_eq!(codes(&p), ["LB402"]);
    assert!(
        p[0].message
            .starts_with(&format!("in commit {}", &c2[..10])),
        "{}",
        p[0]
    );
    // A new branch: the commits no remote-tracking branch has.
    assert_eq!(
        push(format!("refs/heads/main {c2} refs/heads/topic {zero}\n")),
        p
    );
    // A remote commit this repository lacks: the same.
    let unknown = "1".repeat(c1.len());
    assert_eq!(
        push(format!("refs/heads/main {c2} refs/heads/main {unknown}\n")),
        p
    );
    // Deleting a branch is the remote's business.
    assert_eq!(
        push(format!("(delete) {zero} refs/heads/old {c1}\n")),
        vec![]
    );
    // Without the bad commit, the push goes.
    r.git(&["reset", "-q", "--hard", &c1]);
    r.write("notes/plain.md", "An ordinary note.\n");
    let c3 = r.commit("an ordinary note");
    assert_eq!(
        push(format!("refs/heads/main {c3} refs/heads/main {c1}\n")),
        vec![]
    );
}

#[test]
fn ox_163_the_pre_receive_hook_checks_each_new_commit() {
    let (d, r) = repo();
    let remote = d.path().join("remote.git");
    let bare = Repo::init(&remote);
    bare.git(&["config", "core.bare", "true"]);
    r.git(&["remote", "add", "origin", remote.to_str().unwrap()]);
    r.logbook("");
    let c1 = r.commit("a logbook");
    r.git(&["push", "-q", "origin", "main"]);
    let sealed = "entries/expression.md";
    let text = r.read(sealed);
    r.write(sealed, &text.replace("value: 12.5", "value: 12.6"));
    let c2 = r.commit("a sealed entry changed");
    // The server has the new objects and not yet the ref, as while a hook runs.
    r.git(&["push", "-q", "origin", "main:refs/incoming/x"]);
    bare.git(&["update-ref", "-d", "refs/incoming/x"]);
    let p = run(
        "pre-receive",
        &remote,
        &[],
        &format!("{c1} {c2} refs/heads/main\n"),
    )
    .unwrap();
    assert_eq!(codes(&p), ["LB402"]);
    assert_eq!(
        report("pre-receive", &p).1,
        "the Logbook's gate: 1 error: the push is refused by the remote's gate"
    );
    // A deletion is the repository's settings' business (receive.denyDeletes).
    let zero = "0".repeat(c1.len());
    assert_eq!(
        run(
            "pre-receive",
            &remote,
            &[],
            &format!("{c1} {zero} refs/heads/main\n")
        )
        .unwrap(),
        vec![]
    );
    assert!(run("post-receive", &remote, &[], "").is_err());
}

#[test]
fn ox_163_install_puts_the_hooks_in_place_and_keeps_anyone_elses() {
    let (_d, r) = repo();
    let put = install(&r.root, "ox-gate").unwrap();
    let names: Vec<String> = put
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["pre-commit", "pre-push"]);
    let text = std::fs::read_to_string(&put[1]).unwrap();
    assert!(text.starts_with("#!/bin/sh\n"), "{text}");
    assert!(
        text.contains("exec ox-gate hook pre-push \"$@\"\n"),
        "{text}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&put[0]).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
    }
    // Again: the gate's own hooks are replaced, by `ox logbook`'s here.
    install(&r.root, "ox logbook").unwrap();
    assert!(
        std::fs::read_to_string(&put[0])
            .unwrap()
            .contains("exec ox logbook hook pre-commit")
    );
    // Someone else's hook is kept, and nothing is written.
    std::fs::write(&put[1], "#!/bin/sh\necho mine\n").unwrap();
    std::fs::remove_file(&put[0]).unwrap();
    let e = install(&r.root, "ox-gate").unwrap_err();
    assert!(e.contains("pre-push is there already"), "{e}");
    assert!(e.contains("ox-gate hook pre-push \"$@\" || exit 1"), "{e}");
    assert!(!put[0].exists());
    assert_eq!(
        std::fs::read_to_string(&put[1]).unwrap(),
        "#!/bin/sh\necho mine\n"
    );
    // Where `core.hooksPath` says.
    r.git(&["config", "core.hooksPath", "githooks"]);
    let put = install(&r.root, "ox-gate").unwrap();
    assert_eq!(put[0], r.root.join("githooks/pre-commit"));
}
