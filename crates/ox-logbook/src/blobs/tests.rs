//! The blob store and result tables.

use super::*;
use crate::config;
use crate::gate::{check_save, format};
use crate::packs;
use crate::record::{self, Parsed};
use crate::testing::*;
use crate::tree::Records;

fn logbook_in(dir: &Path) -> Logbook {
    for (p, t) in packs::init_files(&["biologics"]).unwrap() {
        let f = dir.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, t).unwrap();
    }
    Logbook::open(dir).unwrap()
}

#[test]
fn ox_162_blobs_are_written_once_by_their_hash() {
    let d = tempfile::tempdir().unwrap();
    let lb = logbook_in(d.path());
    let store = Store::of(&lb);
    assert_eq!(store.dir, d.path().join(".logbook/blobs"));
    assert!(!store.exists());
    let a = store.put(b"well,value\nA1,4.2\n").unwrap();
    assert_eq!(a, hash::sha256(b"well,value\nA1,4.2\n"));
    let p = store.path(&a).unwrap();
    let h = &a[7..];
    assert!(p.ends_with(format!("sha256/{}/{}/{h}", &h[..2], &h[2..4])));
    assert!(store.has(&a) && store.verify(&a).unwrap());
    assert_eq!(store.get(&a).unwrap(), b"well,value\nA1,4.2\n");
    assert!(std::fs::metadata(&p).unwrap().permissions().readonly());
    // The same bytes again: nothing changes. A file: the same name for the same bytes.
    assert_eq!(store.put(b"well,value\nA1,4.2\n").unwrap(), a);
    let src = d.path().join("run.csv");
    std::fs::write(&src, b"well,value\nA1,4.2\n").unwrap();
    assert_eq!(store.put_file(&src).unwrap(), a);
    // No temporary files are left.
    let leftovers: Vec<_> = std::fs::read_dir(&store.dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty());
    // An altered blob is caught.
    let mut perm = std::fs::metadata(&p).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&p, perm).unwrap();
    std::fs::write(&p, b"tampered").unwrap();
    assert!(!store.verify(&a).unwrap());
    assert!(store.path("sha256:XYZ").is_none());
}

fn entry(lb: &Logbook, table: &str, status: &str) -> String {
    format(
        lb,
        "entries/bli.md",
        &format!(
            "---\nid: {BLI}\nkind: binding_bli@1\nstatus: {status}\ndate: \"2026-11-20T14:30:00-05:00\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: sample}}\nresults_table: {{blob: \"{table}\", format: csv, columns_schema: \"binding_bli@1#/results_row\"}}\n---\n"
        ),
    )
    .unwrap()
}

fn parsed(text: &str) -> Record {
    match record::parse("entries/bli.md", text) {
        Parsed::Record(r) => *r,
        other => panic!("{other:?}"),
    }
}

#[test]
fn ox_153_result_tables_are_checked_against_the_kind() {
    let lb = lb();
    let kind = lb.kinds.get("binding_bli@1").unwrap();
    let good = format!(
        "subject,measure,value,unit,well,concentration_nM\n{LOT1},KD,4.2,nM,A1,100\n{LOT1},kon,120000,1/(M.s),A2,\n"
    );
    let t = read_table(kind, good.as_bytes()).unwrap();
    assert_eq!(t.columns.len(), 6);
    assert_eq!(t.rows[0].0, 2, "lines count from the header's");
    assert_eq!(t.rows[0].1["value"], serde_json::json!(4.2));
    assert!(
        !t.rows[1].1.contains_key("concentration_nM"),
        "empty cells are left out"
    );
    let rec = parsed(&entry(&lb, &hash::sha256(good.as_bytes()), "draft"));
    assert_eq!(check_table(kind, &rec, &t), vec![]);
    let values = table_values(BLI, &t);
    assert_eq!(values.len(), 2);
    assert!(values[0].table && values[0].measure == "KD");
    // A missing column, a column of no kind, a subject that isn't one, a wrong unit, a bad well.
    let bad = format!("subject,measure,value,colour\n{VHH1},KD,4.2,red\n");
    let p = check_table(kind, &rec, &read_table(kind, bad.as_bytes()).unwrap());
    let msgs: Vec<&str> = p.iter().map(|p| p.message.as_str()).collect();
    assert!(
        msgs.iter().any(|m| m.contains("no `unit` column")),
        "{msgs:?}"
    );
    assert!(
        msgs.iter().any(|m| m.contains("`colour` is not a column")),
        "{msgs:?}"
    );
    assert!(
        msgs.iter()
            .any(|m| m.contains("line 2") && m.contains("not a subject")),
        "{msgs:?}"
    );
    assert!(p.iter().all(|p| p.rule == Rule::ResultsTable));
    let bad = format!("subject,measure,value,unit,well\n{LOT1},KD,4.2,pM,Z99\n");
    let p = check_table(kind, &rec, &read_table(kind, bad.as_bytes()).unwrap());
    let msgs: Vec<&str> = p.iter().map(|p| p.message.as_str()).collect();
    assert!(msgs.iter().any(|m| m.contains("in `nM`")), "{msgs:?}");
    assert!(msgs.iter().any(|m| m.contains("`well`")), "{msgs:?}");
    // Many bad rows: the first 20, and a count.
    let many: String = std::iter::once("subject,measure,value,unit\n".to_string())
        .chain((0..30).map(|_| format!("{LOT1},KD,-1,nM\n")))
        .collect();
    let p = check_table(kind, &rec, &read_table(kind, many.as_bytes()).unwrap());
    assert_eq!(p.len(), 21);
    assert!(p[20].message.contains("10 more"));
}

#[test]
fn ox_153_sealing_needs_the_blobs_and_a_valid_table() {
    let d = tempfile::tempdir().unwrap();
    let lb = logbook_in(d.path());
    let store = Store::of(&lb);
    let world = world(&lb);
    let tree = Tree::build(world.clone(), std::iter::empty());
    let good = format!("subject,measure,value,unit\n{LOT1},KD,4.2,nM\n");
    let addr = hash::sha256(good.as_bytes());
    let draft = entry(&lb, &addr, "draft");
    // A draft whose table isn't stored yet: saved, with a warning.
    let v = check_save(&lb, &tree, "entries/bli.md", None, &draft);
    assert!(!v.refused);
    let w: Vec<_> = v
        .problems
        .iter()
        .map(|p| (p.rule.code(), p.severity))
        .collect();
    assert_eq!(w, [("LB601", Severity::Warning)]);
    // Sealed without it: refused.
    let sealed = draft.replace("status: draft", "status: sealed");
    let v = check_save(&lb, &tree, "entries/bli.md", Some(&draft), &sealed);
    assert!(v.refused);
    // Stored, and valid: sealed.
    store.put(good.as_bytes()).unwrap();
    let v = check_save(&lb, &tree, "entries/bli.md", Some(&draft), &sealed);
    assert!(!v.refused, "{v:?}");
    // A table with a bad row can't be sealed.
    let bad = format!("subject,measure,value,unit\n{LOT1},KD,-4,nM\n");
    let bad_addr = store.put(bad.as_bytes()).unwrap();
    let bad_draft = entry(&lb, &bad_addr, "draft");
    let v = check_save(
        &lb,
        &tree,
        "entries/bli.md",
        Some(&bad_draft),
        &bad_draft.replace("status: draft", "status: sealed"),
    );
    assert!(v.refused);
    assert_eq!(v.problems[0].rule, Rule::ResultsTable);
    // Verify finds a missing blob, a tampered one and a bad table, as errors.
    let mut files = world;
    files.push((
        "entries/t.md".into(),
        sealed.replace("entries/bli.md", "entries/t.md"),
    ));
    let mut tree = Tree::build(files, std::iter::empty());
    assert_eq!(verify(&lb, &store, &tree), vec![]);
    load_tables(&lb, &store, &mut tree);
    assert!(
        tree.results(BLI)
            .iter()
            .any(|r| r.table && r.measure == "KD")
    );
    let p = store.path(&addr).unwrap();
    let mut perm = std::fs::metadata(&p).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&p, perm).unwrap();
    std::fs::write(&p, "tampered").unwrap();
    let codes: Vec<&str> = verify(&lb, &store, &tree)
        .iter()
        .map(|p| p.rule.code())
        .collect();
    assert!(codes.contains(&"LB602"), "{codes:?}");
    std::fs::remove_file(&p).unwrap();
    let p = verify(&lb, &store, &tree);
    assert_eq!(p[0].rule, Rule::BlobMissing);
    assert_eq!(p[0].severity, Severity::Error);
    let _ = config::FILE;
}

fn pointer(addr: &str, size: usize) -> String {
    format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize {size}\n",
        &addr[7..]
    )
}

#[test]
fn ox_164_a_git_lfs_pointer_in_the_store_is_no_blob_yet() {
    let d = tempfile::tempdir().unwrap();
    let lb = logbook_in(d.path());
    let store = Store::of(&lb);
    let bytes = TABLE_BYTES;
    let addr = hash::sha256(bytes);
    assert_eq!(
        lfs_pointer(pointer(&addr, bytes.len()).as_bytes()),
        Some(addr.clone())
    );
    assert_eq!(lfs_pointer(bytes), None);
    // A clone whose blobs Git LFS has not fetched: pointers where the blobs go.
    let p = store.path(&addr).unwrap();
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, pointer(&addr, bytes.len())).unwrap();
    assert!(!store.has(&addr) && store.is_pointer(&addr));
    let e = store.get(&addr).unwrap_err();
    assert!(e.to_string().contains("git lfs pull"), "{e}");
    let rec = parsed(&entry(&lb, &addr, "sealed"));
    let found = check_entry(&lb, &store, &rec, true, Severity::Error);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].rule, Rule::BlobMissing);
    assert!(found[0].message.contains("Git LFS pointer"), "{found:?}");
    // The bytes arrive: they take the pointer's place.
    assert_eq!(store.put(bytes).unwrap(), addr);
    assert!(store.has(&addr) && store.verify(&addr).unwrap());
    assert!(check_entry(&lb, &store, &rec, true, Severity::Error).is_empty());
}

const TABLE_BYTES: &[u8] =
    b"subject,measure,value,unit\nLOT-01JDA000000000000000000004,KD,3.1,nM\n";

#[test]
fn ox_164_a_store_in_the_logbook_can_be_kept_by_git_lfs() {
    let lb = lb();
    let h = "ab".repeat(32);
    assert_eq!(
        named_by_path(&lb, &format!(".logbook/blobs/sha256/ab/ab/{h}")),
        Some(format!("sha256:{h}"))
    );
    assert_eq!(
        named_by_path(&lb, &format!(".logbook/blobs/sha256/ab/cd/{h}")),
        None
    );
    assert_eq!(named_by_path(&lb, &format!("data/sha256/ab/ab/{h}")), None);
    assert!(kept_by_lfs(LFS_ATTRIBUTES));
    assert!(!kept_by_lfs("*.psd filter=lfs\n"));
    // The pack's .gitignore keeps the store out of Git; the LFS one does not.
    assert!(packs::GITIGNORE.contains("blobs/"));
    assert!(!LFS_GITIGNORE.lines().any(|l| l.trim() == "blobs/"));
}
