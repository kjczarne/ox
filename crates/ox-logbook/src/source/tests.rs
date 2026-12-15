//! Sources and ranges, against throwaway Git repositories.

use super::*;
use crate::packs;
use crate::testing::*;

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A logbook at `prefix` (`""` or ending `/`) in `root`, with the biologics pack and the
/// fixtures' records.
fn logbook(root: &Path, prefix: &str) {
    for (p, t) in packs::init_files(&["biologics"]).unwrap() {
        write(root, &format!("{prefix}{p}"), &t);
    }
    for (p, t) in world(&lb()) {
        write(root, &format!("{prefix}{p}"), &t);
    }
}

fn codes(ps: &[Problem]) -> Vec<&'static str> {
    ps.iter().map(|p| p.rule.code()).collect()
}

#[test]
fn ox_145_every_logbook_in_a_folder_is_checked_on_its_own() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    write(
        root,
        "daily/2026-11-20.md",
        "---\nwhen: 2026-11-20\n---\nAn ordinary note.\n",
    );
    logbook(root, "lab/");
    assert_eq!(check(&Dir(root.into())).unwrap(), vec![]);
    // A record with problems is reported by its path from the folder's root.
    write(
        root,
        "lab/entries/bad.md",
        &format!(
            "---\nid: {BLI2}\nkind: note@1\nstatus: draft\ndate: \"2026-11-21\"\n{ANA}subjects: []\n---\n"
        ),
    );
    // A nested logbook is separate: it has no kinds of its own.
    write(root, "lab/inner/.logbook/config.toml", "");
    write(
        root,
        "lab/inner/x.md",
        &format!("---\nid: {VHH2}\nkind: vhh@1\n---\n"),
    );
    let p = check(&Dir(root.into())).unwrap();
    let at: Vec<(&str, &str)> = p.iter().map(|p| (p.path.as_str(), p.rule.code())).collect();
    assert!(at.contains(&("lab/entries/bad.md", "LB403")), "{at:?}");
    assert!(at.contains(&("lab/inner/x.md", "LB203")), "{at:?}");
    assert_eq!(
        roots(&Dir(root.into()).paths().unwrap()),
        ["lab/inner/", "lab/"]
    );
}

#[test]
fn ox_145_paths_outside_a_logbook_are_seen_from_it() {
    assert_eq!(relative_to("lab/", "lab/x.md"), "x.md");
    assert_eq!(relative_to("lab/", "daily/x.md"), "../daily/x.md");
    assert_eq!(relative_to("a/b/", "a/c.md"), "../c.md");
    assert_eq!(relative_to("", "x.md"), "x.md");
}

/// A throwaway repository, and the folder that holds it.
struct Repo {
    _dir: tempfile::TempDir,
    r: crate::testing::Repo,
}

impl std::ops::Deref for Repo {
    type Target = crate::testing::Repo;
    fn deref(&self) -> &crate::testing::Repo {
        &self.r
    }
}

impl Repo {
    fn new() -> Repo {
        let dir = tempfile::tempdir().unwrap();
        let r = crate::testing::Repo::init(dir.path());
        Repo { _dir: dir, r }
    }
}

#[test]
fn ox_163_a_range_accepts_moves_and_refuses_changes_to_what_is_sealed() {
    let r = Repo::new();
    r.logbook("");
    let c1 = r.commit("a logbook");
    assert_eq!(check_range(&r.root, &c1).unwrap(), vec![]);
    // Moving a sealed entry, bytes unchanged, is accepted.
    r.mv("entries/expression.md", "2026/expression.md");
    let c2 = r.commit("move");
    assert_eq!(
        check_range(&r.root, &format!("{c1}..{c2}")).unwrap(),
        vec![]
    );
    // Moving it and changing one byte is not.
    let text = r.read("2026/expression.md");
    r.mv("2026/expression.md", "entries/expression.md");
    r.write(
        "entries/expression.md",
        &text.replace("value: 12.5", "value: 12.6"),
    );
    let c3 = r.commit("edit a sealed entry");
    let p = check_range(&r.root, &format!("{c2}..{c3}")).unwrap();
    assert_eq!(codes(&p), ["LB402"]);
    assert_eq!(p[0].path, "entries/expression.md");
    assert!(
        p[0].message
            .starts_with(&format!("in commit {}", &c3[..10])),
        "{}",
        p[0]
    );
    // The whole history reports it too; the range after it doesn't.
    assert_eq!(codes(&check_range(&r.root, &c3).unwrap()), ["LB402"]);
    let c4 = r.commit("nothing");
    assert_eq!(
        check_range(&r.root, &format!("{c3}..{c4}")).unwrap(),
        vec![]
    );
}

#[test]
fn ox_163_a_range_refuses_deletions_locked_keys_used_kinds_and_tokens() {
    let r = Repo::new();
    r.logbook("lab/");
    r.write(&format!("lab/{}/{BLI}.tsr", gate::TIMESTAMPS), "token");
    let c1 = r.commit("a logbook in a folder");
    std::fs::remove_file(r.root.join("lab/entries/expression.md")).unwrap();
    let a1 = r.read("lab/vhh/a1.md");
    let changed = gate::format(
        &lb(),
        "vhh/a1.md",
        &a1.replace("QVQLVESGGGLVQAGG", "QVQLVESGGGLVQPGG"),
    )
    .unwrap();
    r.write("lab/vhh/a1.md", &changed);
    let kind = "lab/.logbook/schemas/entry/binding_bli/1.yaml";
    r.write(
        kind,
        &r.read(kind)
            .replace("title: Binding by BLI", "title: Binding"),
    );
    let unused = "lab/.logbook/schemas/entry/stability_dsf/1.yaml";
    r.write(
        unused,
        &r.read(unused)
            .replace("title: Stability by DSF", "title: Stability"),
    );
    r.write(
        &format!("lab/{}/{BLI}.tsr", gate::TIMESTAMPS),
        "another token",
    );
    let c2 = r.commit("everything at once");
    let p = check_range(&r.root, &format!("{c1}..{c2}")).unwrap();
    let at: Vec<(&str, &str)> = p.iter().map(|p| (p.path.as_str(), p.rule.code())).collect();
    for want in [
        ("lab/entries/expression.md", "LB409"),
        ("lab/vhh/a1.md", "LB303"),
        ("lab/.logbook/schemas/entry/binding_bli/1.yaml", "LB501"),
        (
            "lab/.logbook/timestamps/EXP-01JDA000000000000000000005.tsr",
            "LB504",
        ),
    ] {
        assert!(at.contains(&want), "{want:?} in {at:?}");
    }
    assert!(
        !at.iter().any(|(p, _)| p.contains("stability_dsf")),
        "an unused kind may change"
    );
}

/// The world, with a timestamp authority named in its config: sealed entries then want tokens.
fn with_authority(r: &crate::testing::Repo, url: &str) {
    let c = r.read(".logbook/config.toml");
    r.write(
        ".logbook/config.toml",
        &c.replace("authorities = []", &format!("authorities = [\"{url}\"]")),
    );
}

fn token_for(r: &crate::testing::Repo, t: &Tsa, entry: &str, id: &str) -> Vec<u8> {
    let bytes = std::fs::read(r.root.join(entry)).unwrap();
    let der = t.token(&crate::hash::sha256(&bytes));
    let p = r.root.join(timestamps::token_path(id));
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, &der).unwrap();
    der
}

#[test]
fn ox_164_a_commit_to_a_logbook_unsigned_is_warned_about() {
    let r = Repo::new();
    r.write("notes/ordinary.md", "# An ordinary note\n");
    r.logbook("lab/");
    let c1 = r.commit("a logbook, signed");
    assert_eq!(check_range(&r.root, &c1).unwrap(), vec![]);
    // Unsigned, outside the logbook: nothing to say.
    r.write("notes/ordinary.md", "# An ordinary note, longer\n");
    r.commit_unsigned("an ordinary note");
    assert_eq!(check_range(&r.root, &format!("{c1}..")).unwrap(), vec![]);
    // Unsigned, in it: a warning on the logbook's config, naming the commit.
    r.write("lab/notes/meeting.md", "# Meeting\n");
    let c3 = r.commit_unsigned("a note in the logbook");
    let p = check_range(&r.root, &format!("{c1}..")).unwrap();
    assert_eq!(codes(&p), ["LB701"]);
    assert_eq!(p[0].path, "lab/.logbook/config.toml");
    assert!(!p[0].is_error());
    assert!(p[0].message.contains(&c3[..10]), "{}", p[0].message);
}

#[test]
fn ox_164_tokens_are_wanted_for_sealed_entries_and_checked_against_them() {
    let r = Repo::new();
    let d = tempfile::tempdir().unwrap();
    let t = Tsa::new(d.path(), "Invented Timestamps");
    r.logbook("");
    // No authority named: no token is wanted.
    let c1 = r.commit("a logbook");
    assert_eq!(check_range(&r.root, &c1).unwrap(), vec![]);
    with_authority(&r, "https://tsa.example/tsr");
    let c2 = r.commit("an authority");
    let p = check_range(&r.root, &c2).unwrap();
    assert_eq!(codes(&p), ["LB702"]);
    assert_eq!(p[0].path, "entries/expression.md");
    assert!(p[0].message.contains("not yet timestamped"));
    // Its token: wanted no more, in a range, a staged tree and the working tree.
    token_for(&r, &t, "entries/expression.md", EXPR);
    r.git(&["add", "-A"]);
    assert_eq!(check_staged(&r.root).unwrap(), vec![]);
    let c3 = r.commit("a token");
    assert_eq!(
        check_range(&r.root, &format!("{c2}..{c3}")).unwrap(),
        vec![]
    );
    assert_eq!(check(&Dir(r.root.clone())).unwrap(), vec![]);
    // A token for no entry of the logbook, and one for an entry not sealed: refused when
    // they arrive.
    let nobody = "EXP-01JDA0000000000000000000ZZ";
    let other = t.token(&crate::hash::sha256(b"other bytes"));
    std::fs::write(r.root.join(timestamps::token_path(nobody)), &other).unwrap();
    let bli = std::fs::read(r.root.join("entries/bli.md")).unwrap();
    let draft = t.token(&crate::hash::sha256(&bli));
    std::fs::write(r.root.join(timestamps::token_path(BLI)), &draft).unwrap();
    r.git(&["add", "-A"]);
    let staged = check_staged(&r.root).unwrap();
    assert_eq!(codes(&staged), ["LB703", "LB703"], "{staged:?}");
    let c4 = r.commit("bad tokens");
    let p = check_range(&r.root, &format!("{c3}..{c4}")).unwrap();
    assert_eq!(codes(&p), ["LB703", "LB703"], "{p:?}");
    assert!(p.iter().any(|x| x.message.contains("is no entry")), "{p:?}");
    assert!(
        p.iter().any(|x| x.message.contains("is not sealed")),
        "{p:?}"
    );
    // A token over other bytes than its entry's.
    r.git(&[
        "rm",
        "-q",
        &timestamps::token_path(nobody),
        &timestamps::token_path(BLI),
    ]);
    let c5 = r.commit("bad tokens gone");
    r.git(&["rm", "-q", &timestamps::token_path(EXPR)]);
    r.commit("the good token gone");
    r.write(".logbook/timestamps/.keep", "");
    std::fs::write(r.root.join(timestamps::token_path(EXPR)), &other).unwrap();
    let c7 = r.commit("a token over other bytes");
    let p = check_range(&r.root, &format!("{c5}..{c7}")).unwrap();
    assert!(
        p.iter()
            .any(|x| x.rule.code() == "LB703" && x.message.contains("other bytes")),
        "{p:?}"
    );
    // Deleting and changing tokens is refused (LB504), as before.
    assert!(codes(&p).contains(&"LB504"), "{p:?}");
    let p = check(&Dir(r.root.clone())).unwrap();
    assert_eq!(codes(&p), ["LB703"], "{p:?}");
}
#[test]
fn ox_164_verify_checks_tokens_signatures_against_the_logbooks_certificates() {
    let r = Repo::new();
    let d = tempfile::tempdir().unwrap();
    let t = Tsa::new(&d.path().join("a"), "Invented Timestamps");
    let other = Tsa::new(&d.path().join("b"), "Another Authority");
    r.logbook("");
    with_authority(&r, "https://tsa.example/tsr");
    token_for(&r, &t, "entries/expression.md", EXPR);
    // No certificate kept: the signature cannot be checked, and verify says so.
    let p = verify(&Dir(r.root.clone())).unwrap();
    assert_eq!(codes(&p), ["LB703"], "{p:?}");
    assert_eq!(p[0].path, ".logbook/timestamps");
    assert!(p[0].message.contains("keeps no certificate"), "{p:?}");
    // The authority's CA certificate, kept beside the tokens: verified.
    r.write(".logbook/timestamps/invented.pem", &t.ca_pem());
    assert_eq!(verify(&Dir(r.root.clone())).unwrap(), vec![]);
    // Trusting another authority only: refused.
    std::fs::remove_file(r.root.join(".logbook/timestamps/invented.pem")).unwrap();
    r.write(".logbook/timestamps/another.pem", &other.ca_pem());
    let p = verify(&Dir(r.root.clone())).unwrap();
    assert_eq!(codes(&p), ["LB703"], "{p:?}");
    assert_eq!(p[0].path, timestamps::token_path(EXPR));
    assert!(p[0].message.contains("does not verify"), "{p:?}");
}

#[test]
fn ox_164_verify_checks_the_history_its_signatures_and_tokens() {
    let r = Repo::new();
    // Not in a repository: the history is not checked.
    let plain = tempfile::tempdir().unwrap();
    logbook(plain.path(), "");
    assert_eq!(verify_dir(plain.path()).unwrap(), (vec![], false));

    r.logbook("lab/");
    r.commit("a logbook, signed");
    assert_eq!(verify_dir(&r.root).unwrap(), (vec![], true));
    // From the logbook's own folder, its paths are its own.
    assert_eq!(verify_dir(&r.root.join("lab")).unwrap(), (vec![], true));
    // A change to a sealed entry in the history, and committed unsigned.
    let e = "lab/entries/expression.md";
    r.write(e, &r.read(e).replace("value: 12.5", "value: 13"));
    r.commit_unsigned("changed");
    let (p, history) = verify_dir(&r.root.join("lab")).unwrap();
    assert!(history);
    assert_eq!(codes(&p), ["LB701", "LB402"], "{p:?}");
    assert_eq!(p[0].path, ".logbook/config.toml");
    assert_eq!(p[1].path, "entries/expression.md");
    // Put back, the history still holds the change: verify reads it all.
    r.write(e, &r.read(e).replace("value: 13", "value: 12.5"));
    r.commit("put back");
    let (p, _) = verify_dir(&r.root).unwrap();
    assert!(codes(&p).contains(&"LB402"), "{p:?}");

    // A signed commit altered afterwards: its signature no longer verifies.
    let r = Repo::new();
    r.logbook("");
    r.commit("signed");
    let raw = r.git(&["cat-file", "commit", "HEAD"]);
    let forged = r.root.join(".git/forged");
    std::fs::write(
        &forged,
        format!("{}\n", raw.replace("\nsigned", "\nsigned, and altered")),
    )
    .unwrap();
    let id = r.git(&[
        "hash-object",
        "-t",
        "commit",
        "-w",
        forged.to_str().unwrap(),
    ]);
    r.git(&["update-ref", "HEAD", &id]);
    let (p, _) = verify_dir(&r.root).unwrap();
    assert_eq!(codes(&p), ["LB704"], "{p:?}");
    assert!(p[0].is_error());
    assert!(p[0].message.contains("does not verify"), "{p:?}");
}

#[test]
fn ox_164_blobs_kept_in_git_are_the_blobs_their_names_say() {
    let r = Repo::new();
    r.logbook("");
    r.write(".logbook/.gitignore", crate::blobs::LFS_GITIGNORE);
    r.write(".logbook/.gitattributes", crate::blobs::LFS_ATTRIBUTES);
    let c1 = r.commit("a logbook whose store Git LFS keeps");
    let store = crate::blobs::Store::of(&Logbook::open(&r.root).unwrap());
    let a = store.put(b"well,value\nA1,4.2\n").unwrap();
    let b = crate::hash::sha256(b"other bytes");
    let rel = |addr: &str| {
        store
            .path(addr)
            .unwrap()
            .strip_prefix(&r.root)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    // Its bytes, as Git without LFS would keep them: accepted.
    let c2 = r.commit("a blob");
    assert_eq!(
        check_range(&r.root, &format!("{c1}..{c2}")).unwrap(),
        vec![]
    );
    // Its pointer, as Git LFS keeps it: accepted.
    let pointer = |addr: &str| {
        format!(
            "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 18\n",
            &addr[7..]
        )
    };
    r.write(&rel(&b), &pointer(&b));
    let c3 = r.commit("a pointer");
    assert_eq!(
        check_range(&r.root, &format!("{c2}..{c3}")).unwrap(),
        vec![]
    );
    // A pointer to other bytes, and bytes that are not the blob named: refused.
    let c = crate::hash::sha256(b"a third blob");
    r.write(&rel(&c), &pointer(&a));
    let d = crate::hash::sha256(b"a fourth blob");
    r.write(&rel(&d), "not the fourth blob");
    let c4 = r.commit("wrong blobs");
    let p = check_range(&r.root, &format!("{c3}..{c4}")).unwrap();
    assert_eq!(codes(&p), ["LB602", "LB602"], "{p:?}");
    assert!(
        p.iter().any(|x| x.message.contains("pointer names")),
        "{p:?}"
    );
    assert!(
        p.iter().any(|x| x.message.contains("bytes hash to")),
        "{p:?}"
    );
}
