//! The Logbook's tables in Ox's index (OX-158), on `ox-logbook`'s invented logbook in a folder
//! of a vault: they answer as a tree read from the same files does, and a rebuild gives the
//! rows the updates gave (Hydrox's NFR-4).

use super::*;
use crate::vault::Vault;
use ox_logbook::blobs::{self, Store};
use ox_logbook::config::Depth;
use ox_logbook::hash;
use ox_logbook::packs;
use ox_logbook::query::{self, LogOptions, MatrixOptions};
use ox_logbook::testing::*;
use ox_logbook::tree::Tree;
use std::path::Path;

const BLIT: &str = "EXP-01JDA000000000000000000020";

pub(super) fn write(root: &Path, rel: &str, text: &str) {
    assert!(!rel.starts_with('/'), "{rel} is in the vault");
    let f = root.join(rel);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, text).unwrap();
}

/// A logbook's own files (config and kinds) in `dir` of the vault.
pub(super) fn init(root: &Path, dir: &str) {
    for (p, t) in packs::init_files(&["biologics"]).unwrap() {
        let rel = if dir.is_empty() {
            p
        } else {
            format!("{dir}/{p}")
        };
        write(root, &rel, &t);
    }
}

/// An entry whose results are in a table.
fn table_entry(lb: &Logbook, addr: &str) -> String {
    rec(
        lb,
        "entries/bli-table.md",
        &format!(
            "id: {BLIT}\nkind: binding_bli@1\nstatus: draft\ndate: \"2026-11-22T09:00:00Z\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: sample}}\nresults_table: {{blob: \"{addr}\", format: csv, columns_schema: \"binding_bli@1#/results_row\"}}\n"
        ),
    )
}

pub(super) const TABLE: &str = "subject,measure,value,unit\nLOT-01JDA000000000000000000004,KD,3.1,nM\nLOT-01JDA000000000000000000004,kon,150000,1/(M.s)\n";

/// A vault with the invented logbook in `Lab/`, a result table in its store, a note outside
/// it, and a second logbook nested in `Lab/Team/`.
pub(super) fn vault() -> (tempfile::TempDir, Arc<Vault>, Vec<(String, String)>) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    init(root, "Lab");
    init(root, "Lab/Team");
    let lb = Logbook::open(&root.join("Lab")).unwrap();
    let addr = Store::of(&lb).put(TABLE.as_bytes()).unwrap();
    let mut files = world(&lb);
    files.push(("entries/bli-table.md".into(), table_entry(&lb, &addr)));
    for (p, t) in &files {
        write(root, &format!("Lab/{p}"), t);
    }
    write(root, "Notes/Elsewhere.md", "# Not in a logbook\n");
    write(
        root,
        "Lab/Team/vhh/b1.md",
        &rec(
            &lb,
            "vhh/b1.md",
            &format!(
                "id: {VHH2}\nkind: vhh@1\n{ANA}identity:\n  chains:\n    - {{role: VHH, aa: EVQLLESGGGLVQPGG}}\n"
            ),
        ),
    );
    let v = Vault::open(root).unwrap();
    (d, v, files)
}

#[test]
fn ox_158_logbooks_are_found_and_own_their_files() {
    let (_d, v, _) = vault();
    let dirs: Vec<String> = v.logbooks().iter().map(|b| b.dir.clone()).collect();
    assert_eq!(dirs, ["Lab", "Lab/Team"]);
    assert_eq!(v.logbook_of("Lab/lots/b1.md").unwrap().dir, "Lab");
    assert_eq!(
        v.logbook_of("Lab/Team/vhh/b1.md").unwrap().dir,
        "Lab/Team",
        "the nearer logbook"
    );
    assert!(v.logbook_of("Notes/Elsewhere.md").is_none());
    assert!(
        v.logbook_of("Laboratory/x.md").is_none(),
        "a folder, not a prefix"
    );
    // The tables hold the records of both, each under its own logbook.
    let lab = v.logbook_of("Lab/lots/b1.md").unwrap();
    let team = v.logbook_of("Lab/Team/vhh/b1.md").unwrap();
    assert_eq!(
        v.ensure_logbook_tables().unwrap(),
        7,
        "six in Lab, one in Lab/Team"
    );
    v.with_records(&lab, |r| {
        assert_eq!(r.get(LOT1).unwrap().path, "lots/b1.md");
        assert!(r.get(VHH2).is_none(), "the nested logbook's own");
    })
    .unwrap();
    v.with_records(&team, |r| {
        assert_eq!(r.get(VHH2).unwrap().path, "vhh/b1.md");
        assert!(r.get(LOT1).is_none());
    })
    .unwrap();
}

#[test]
fn ox_158_the_tables_answer_as_a_tree_does() {
    let (_d, v, files) = vault();
    let book = v.logbook_of("Lab/lots/b1.md").unwrap();
    let lb = &book.lb;
    let mut tree = Tree::build(files.clone(), ["../Notes/Elsewhere.md".to_string()]);
    blobs::load_tables(lb, &Store::of(lb), &mut tree);
    let ids = [VHH1, PROT1, EXPR, LOT1, BLI, BLIT, VHH2, "NOPE-1"];
    v.with_records(&book, |r| {
        for id in ids {
            assert_eq!(r.get(id), tree.get(id), "get {id}");
            assert_eq!(r.paths(id), tree.paths(id), "paths {id}");
            for key in ox_logbook::record::REF_KEYS {
                assert_eq!(r.referring(id, key), tree.referring(id, key), "{key} {id}");
            }
            assert_eq!(r.results(id), tree.results(id), "results {id}");
            assert_eq!(r.results_about(id), tree.results_about(id), "about {id}");
        }
        for row in tree.rows() {
            if let Some(h) = &row.identity_hash {
                assert_eq!(
                    r.with_identity(row.kind_name(), h),
                    tree.with_identity(row.kind_name(), h)
                );
            }
            assert_eq!(r.using_kind(&row.kind), tree.using_kind(&row.kind));
        }
        assert_eq!(r.using_kind("lot@2"), None);
        let kinds = [
            "vhh".to_string(),
            "lot".to_string(),
            "binding_bli".to_string(),
        ];
        assert_eq!(r.of_kinds(&kinds), tree.of_kinds(&kinds));
        // The matrix's results in one query: the same, the entries without their references.
        let bare = |v: Vec<(ResultValue, Row)>| -> Vec<(ResultValue, Row)> {
            v.into_iter()
                .map(|(x, e)| (x, Row { refs: vec![], ..e }))
                .collect()
        };
        let about = r.sealed_results_about(&kinds);
        assert!(!about.is_empty() && about.iter().all(|(_, e)| e.is_sealed()));
        assert_eq!(bare(about), bare(tree.sealed_results_about(&kinds)));
        assert_eq!(r.results(BLIT).len(), 2, "the table's rows");
        assert!(r.results(BLIT).iter().all(|x| x.table));
        // Links resolve as Ox resolves them, here and above the logbook.
        for (target, from) in [
            ("Plate reader protocol", "entries/expression.md"),
            ("../../Notes/Elsewhere.md", "lots/b1.md"),
            ("../Notes/Elsewhere.md", "lots/b1.md"),
            ("../Notes/Elsewhere.md", "top.md"),
            ("Elsewhere", "lots/b1.md"),
            ("Nowhere", "lots/b1.md"),
        ] {
            assert_eq!(
                r.resolves(target, from),
                tree.resolves(target, from),
                "{target}"
            );
        }
        // And so do the queries built on them.
        let json = |x: &dyn erased::Json| x.json();
        let opts = LogOptions {
            drafts: true,
            ..Default::default()
        };
        assert_eq!(
            json(&query::log(lb, r, VHH1, &opts).unwrap()),
            json(&query::log(lb, &tree, VHH1, &opts).unwrap())
        );
        assert_eq!(
            json(&query::lineage(lb, r, LOT1, Depth::All).unwrap()),
            json(&query::lineage(lb, &tree, LOT1, Depth::All).unwrap())
        );
        let m = MatrixOptions::default();
        assert_eq!(
            json(&query::matrix(lb, r, &m)),
            json(&query::matrix(lb, &tree, &m))
        );
    })
    .unwrap();
}

/// Serialize whatever a query returns, to compare answers.
mod erased {
    pub trait Json {
        fn json(&self) -> String;
    }
    impl<T: serde::Serialize> Json for T {
        fn json(&self) -> String {
            serde_json::to_string(self).unwrap()
        }
    }
}

#[test]
fn ox_158_a_rebuild_gives_the_rows_the_updates_gave() {
    let (d, v, _) = vault();
    let root = d.path().to_path_buf();
    let lab = v.logbook_of("Lab/lots/b1.md").unwrap();
    let lb = lab.lb.clone();
    let before = v.logbook_dump().unwrap();
    assert!(before.iter().any(|l| l.contains(LOT1)));
    // Through Ox: an edit, a new record, a move and a file to the trash.
    let lot = std::fs::read_to_string(root.join("Lab/lots/b1.md")).unwrap();
    v.write(
        "Lab/lots/b1.md",
        &lot.replace("# Notes", "# Notes\n\nStored at 4 °C."),
        None,
        false,
    )
    .unwrap();
    let bli2 = rec(
        &lb,
        "entries/bli2.md",
        &format!(
            "id: {BLI2}\nkind: binding_bli@1\nstatus: draft\ndate: \"2026-11-23T09:00:00Z\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: sample}}\nresults:\n  - {{subject: {LOT1}, measure: KD, value: 5.0, unit: nM}}\n"
        ),
    );
    v.create("Lab/entries/bli2.md", &bli2).unwrap();
    v.rename("Lab/vhh/a1.md", "Lab/vhh/clone-a1.md").unwrap();
    v.trash("Lab/entries/bli.md").unwrap();
    // From outside: a record written by another program, and a note leaving the logbook.
    let ext = rec(
        &lb,
        "entries/bli3.md",
        &format!(
            "id: {BLI3}\nkind: binding_bli@1\nstatus: draft\ndate: \"2026-11-24T09:00:00Z\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: sample}}\n"
        ),
    );
    write(&root, "Lab/entries/bli3.md", &ext);
    std::fs::rename(
        root.join("Lab/protocols/Plate reader protocol.md"),
        root.join("Notes/Plate reader protocol.md"),
    )
    .unwrap();
    v.handle_fs_events([
        root.join("Lab/entries/bli3.md"),
        root.join("Lab/protocols/Plate reader protocol.md"),
        root.join("Notes/Plate reader protocol.md"),
    ]);
    // A result table whose blob arrives after its entry.
    let late = "subject,measure,value,unit\nLOT-01JDA000000000000000000004,KD,2.0,nM\n";
    let addr = hash::sha256(late.as_bytes());
    v.write(
        "Lab/entries/bli-table.md",
        &table_entry(&lb, &addr),
        None,
        false,
    )
    .unwrap();
    let waiting = v.with_records(&lab, |r| r.results(BLIT)).unwrap();
    assert_eq!(waiting, vec![], "not in the store yet");
    Store::of(&lb).put(late.as_bytes()).unwrap();
    v.handle_fs_events([Store::of(&lb).path(&addr).unwrap()]);
    let updated = v.logbook_dump().unwrap();
    v.with_records(&lab, |r| {
        assert_eq!(r.get(VHH1).unwrap().path, "vhh/clone-a1.md");
        assert!(r.get(BLI).is_none(), "trashed");
        assert!(r.get(BLI2).is_some() && r.get(BLI3).is_some());
        assert_eq!(r.results(BLIT).len(), 1, "the table, once it came");
    })
    .unwrap();
    assert!(updated.iter().all(|l| !l.contains("protocols/Plate")));
    assert!(
        updated
            .iter()
            .any(|l| l.contains("Stored at") || l.contains("b1.md"))
    );
    assert_ne!(before, updated);
    // A rebuild from the files gives the same rows.
    assert_eq!(v.rebuild_logbook_tables().unwrap(), 8);
    assert_eq!(v.logbook_dump().unwrap(), updated);
    // And so does opening the vault again, which reads nothing that has not changed.
    drop(v);
    let v = Vault::open(&root).unwrap();
    assert_eq!(v.logbook_dump().unwrap(), updated);
}

#[test]
fn ox_158_a_sync_reads_only_what_changed() {
    let lb = lb();
    let book = Book {
        dir: String::new(),
        lb: Arc::new(lb),
    };
    let store = Store::of(&book.lb);
    let files: Vec<(String, String)> = world(&book.lb);
    let text = |p: &str| files.iter().find(|(q, _)| q == p).map(|(_, t)| t.clone());
    let list = |files: &[(String, String)]| -> Vec<Listed> {
        files
            .iter()
            .map(|(p, t)| Listed {
                path: p.clone(),
                logbook: String::new(),
                hash: hash::sha256(t.as_bytes()),
            })
            .collect()
    };
    let read = |p: &str| Some(read_file(&book, &store, p, &text(p)?));
    let mut idx = LbIndex::in_memory().unwrap();
    assert_eq!(idx.sync(&list(&files), read, |_, _| false).unwrap(), 6);
    assert_eq!(idx.sync(&list(&files), read, |_, _| false).unwrap(), 0);
    assert_eq!(idx.count(), 5, "five records and a note");
    let fewer: Vec<(String, String)> = files[1..].to_vec();
    assert_eq!(idx.sync(&list(&fewer), read, |_, _| false).unwrap(), 0);
    assert_eq!(idx.count(), 4, "a file gone is taken out");
}

#[test]
fn ox_145_a_logbook_made_while_ox_is_open_is_found() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let lb = lb();
    let (p, t) = vhh1(&lb);
    write(root, &format!("Bench/{p}"), &t);
    let v = Vault::open(root).unwrap();
    assert!(v.logbooks().is_empty());
    assert_eq!(v.ensure_logbook_tables().unwrap(), 0);
    init(root, "Bench");
    v.handle_fs_events([root.join("Bench/.logbook/config.toml")]);
    let book = v.logbook_of("Bench/vhh/a1.md").unwrap();
    assert_eq!(book.dir, "Bench");
    assert_eq!(v.ensure_logbook_tables().unwrap(), 1);
    v.with_records(&book, |r| {
        assert_eq!(r.get(VHH1).unwrap().path, "vhh/a1.md")
    })
    .unwrap();
}

#[test]
fn ox_145_init_makes_a_logbook_of_a_folder_not_indexed_yet() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let v = Vault::open(root).unwrap();
    // Made a moment ago, before Ox's watcher has told the index.
    write(root, "Bench/protocols/Method.md", "# Method\n");
    let files = v.logbook_init("Bench", &["biologics".to_string()]).unwrap();
    assert!(files.contains(&"Bench/.logbook/config.toml".to_string()));
    assert_eq!(v.logbooks()[0].dir, "Bench");
    // And a folder that is not there at all is made.
    v.logbook_init("Shelf", &[]).unwrap();
    assert!(root.join("Shelf/.logbook/config.toml").is_file());
    // A logbook already is refused.
    assert!(matches!(
        v.logbook_init("Bench", &[]),
        Err(crate::vault::Error::Exists(_))
    ));
}

/// How long the tables take to build for a large logbook, and to open again:
/// `cargo test --release -p ox-core --lib ox_158_timing -- --ignored --nocapture`, with
/// `OX_LB_RECORDS` records (10,000 by default).
#[test]
#[ignore]
fn ox_158_timing() {
    let n: usize = std::env::var("OX_LB_RECORDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(10_000);
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    init(root, "");
    let lb = Logbook::open(root).unwrap();
    for i in 0..n {
        let id = format!("LOT-01JDA{i:021}");
        let lot = rec(
            &lb,
            "lots/x.md",
            &format!(
                "id: {id}\nkind: lot@1\n{ANA}identity: {{batch: B{i}}}\nderived_from:\n  - {{id: {VHH1}, relation: expressed_from}}\n"
            ),
        );
        write(root, &format!("lots/{:03}/lot-{i}.md", i / 500), &lot);
    }
    let t = std::time::Instant::now();
    let v = Vault::open(root).unwrap();
    let open_ms = t.elapsed().as_millis();
    let t = std::time::Instant::now();
    assert_eq!(v.ensure_logbook_tables().unwrap(), n);
    let build_ms = t.elapsed().as_millis();
    drop(v);
    let v = Vault::open(root).unwrap();
    let t = std::time::Instant::now();
    v.ensure_logbook_tables().unwrap();
    let reopen_ms = t.elapsed().as_millis();
    let book = v.logbook_of("lots/000/lot-0.md").unwrap();
    let t = std::time::Instant::now();
    let found = v
        .with_records(&book, |r| r.referring(VHH1, "derived_from").len())
        .unwrap();
    let query_ms = t.elapsed().as_millis();
    assert_eq!(found, n);
    eprintln!(
        "{n} records: vault opened in {open_ms} ms; tables built in {build_ms} ms, opened again in {reopen_ms} ms; {n} rows referring in {query_ms} ms"
    );
}

#[test]
fn ox_145_a_logbook_follows_its_folder() {
    let (_d, v, _) = vault();
    v.ensure_logbook_tables().unwrap();
    // The nested logbook moves out of the other.
    v.rename("Lab/Team", "Team").unwrap();
    let dirs: Vec<String> = v.logbooks().iter().map(|b| b.dir.clone()).collect();
    assert_eq!(dirs, ["Lab", "Team"]);
    let team = v.logbook_of("Team/vhh/b1.md").unwrap();
    v.with_records(&team, |r| {
        assert_eq!(r.get(VHH2).unwrap().path, "vhh/b1.md")
    })
    .unwrap();
    let dump = v.logbook_dump().unwrap();
    assert!(dump.iter().all(|l| !l.contains("Lab/Team")), "{dump:#?}");
    v.rebuild_logbook_tables().unwrap();
    assert_eq!(v.logbook_dump().unwrap(), dump);
}

#[test]
fn ox_145_a_logbooks_settings_are_its_config_and_kinds() {
    assert!(is_logbook_setting(".logbook/config.toml"));
    assert!(is_logbook_setting("Lab/.logbook/config.toml"));
    assert!(is_logbook_setting(".logbook/schemas/lot/1.yaml"));
    assert!(is_logbook_setting("Lab/.logbook/schemas/lot/1.yaml"));
    assert!(!is_logbook_setting("Lab/x.logbook/config.toml"));
    assert!(!is_logbook_setting(".logbook/blobs/sha256/aa/bb/x"));
    let h = "ab".repeat(32);
    assert_eq!(
        blob_address(&format!("Lab/.logbook/blobs/sha256/ab/ab/{h}")),
        Some(format!("sha256:{h}"))
    );
    assert_eq!(blob_address("Lab/.logbook/blobs/sha256/ab/ab/short"), None);
}

/// Hydrox's FR-17 with Ox's own search: a record is found by its ID, label, tag, kind, any
/// field of its frontmatter, the text of its body and its identity hash.
#[test]
fn ox_157_ox_search_finds_records() {
    let (d, v, _) = vault();
    let lb = Logbook::open(&d.path().join("Lab")).unwrap();
    const VHH3: &str = "VHH-01JDA000000000000000000030";
    let text = ox_logbook::gate::format(
        &lb,
        "vhh/c3.md",
        &format!(
            "---\nid: {VHH3}\nkind: vhh@1\nlabel: clone C3\ntags: [campaign-a]\n{ANA}identity:\n  chains:\n    - {{role: VHH, aa: QVQLQESGGGSVQAGG}}\nproperties: {{species: llama}}\n---\n# Notes\n\nPicked from the second panning round.\n"
        ),
    )
    .unwrap();
    let hash = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("identity_hash: "))
        .unwrap()
        .trim_matches('"')
        .to_string();
    v.create("Lab/vhh/c3.md", &text).unwrap();
    let found =
        |q: &str| -> Vec<String> { v.search(q, 50).hits.into_iter().map(|h| h.path).collect() };
    let c3 = vec!["Lab/vhh/c3.md".to_string()];
    assert_eq!(found(VHH3), c3, "by ID, as a word");
    assert_eq!(found(&format!("id={VHH3}")), c3, "by ID, as a field");
    assert_eq!(found("label=\"clone C3\""), c3, "by label");
    assert_eq!(found("tag:#campaign-a"), c3, "by tag");
    assert!(found("kind=vhh@1").contains(&c3[0]), "by kind");
    assert_eq!(found("panning round"), c3, "by its body");
    assert_eq!(found(&hash), c3, "by identity hash");
    // A field below the top of the frontmatter is found by its text.
    assert_eq!(found("llama"), c3, "by a property");
}

/// A vault with a logbook and no `[links]` of its own: a record's `id` is its link key and the
/// Logbook's references are typed links, so a link by ID survives a rename and an entity's
/// backlinks show its entries by key. A key the vault names stays; a vault without a logbook
/// is as its configuration says.
#[test]
fn ox_139_a_logbook_makes_its_ids_links() {
    let (_d, v, _) = vault();
    let links = v.index().links_config().clone();
    assert_eq!(links.id_key, "id");
    for k in ox_logbook::record::REF_KEYS {
        assert!(links.property_keys.iter().any(|p| p == k), "{k}");
    }
    write(
        v.root(),
        "Notes/Today.md",
        &format!("# Today\n\nSee [[{VHH1}]].\n"),
    );
    v.rename("Lab/vhh/a1.md", "Lab/vhh/clone A1.md").unwrap();
    assert_eq!(
        v.index().by_id(VHH1, "Notes/Today.md").as_deref(),
        Some("Lab/vhh/clone A1.md")
    );
    // Its title, for the switcher, completion and a link by ID, is its label.
    let title = v
        .index()
        .get("Lab/vhh/clone A1.md")
        .and_then(|e| e.note.as_ref()?.title.clone());
    assert_eq!(title.as_deref(), Some("clone A1"));
    let into =
        crate::graph::backlinks(v.root(), &v.index(), &v.link_graph(), "Lab/vhh/clone A1.md");
    let expression = into
        .iter()
        .find(|m| m.path == "Lab/entries/expression.md")
        .expect("the expression entry links to the clone");
    assert_eq!(expression.types, vec!["subjects".to_string()]);

    // A key the vault names stays, with the references beside its own keys.
    write(
        v.root(),
        ".ox/config.toml",
        "[links]\nid_key = \"uid\"\nproperty_keys = [\"up\"]\n",
    );
    v.reload_config();
    let links = v.index().links_config().clone();
    assert_eq!(links.id_key, "uid");
    assert_eq!(links.property_keys[0], "up");
    assert!(links.property_keys.iter().any(|p| p == "subjects"));

    // No logbook, no change.
    let plain = tempfile::tempdir().unwrap();
    write(plain.path(), "A.md", "---\nid: X-1\n---\n# A\n");
    let p = Vault::open(plain.path()).unwrap();
    assert!(p.index().links_config().id_key.is_empty());
    assert!(p.index().by_id("X-1", "").is_none());
}
