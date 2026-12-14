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

struct Repo {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Repo {
    fn new() -> Repo {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        git(&root, &["init", "-q", "-b", "main"], None).unwrap();
        Repo { _dir: dir, root }
    }

    fn write(&self, path: &str, text: &str) {
        write(&self.root, path, text);
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn commit(&self, msg: &str) -> String {
        git(&self.root, &["add", "-A"], None).unwrap();
        git(
            &self.root,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.org",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                msg,
            ],
            None,
        )
        .unwrap();
        String::from_utf8(git(&self.root, &["rev-parse", "HEAD"], None).unwrap())
            .unwrap()
            .trim()
            .to_string()
    }

    fn mv(&self, from: &str, to: &str) {
        std::fs::create_dir_all(self.root.join(to).parent().unwrap()).unwrap();
        std::fs::rename(self.root.join(from), self.root.join(to)).unwrap();
    }
}

#[test]
fn ox_163_a_range_accepts_moves_and_refuses_changes_to_what_is_sealed() {
    let r = Repo::new();
    logbook(&r.root, "");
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
    logbook(&r.root, "lab/");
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
