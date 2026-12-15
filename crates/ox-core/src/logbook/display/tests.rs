//! The record bar and the log on any note (OX-161, OX-155), on the invented logbook in `Lab/`
//! of a vault, and on ordinary notes that link to each other from their frontmatter.

use super::super::tests::{vault, write};
use super::*;
use ox_logbook::testing::*;

#[test]
fn ox_161_a_records_bar_says_what_it_is_and_what_supersedes_it() {
    let (d, v, _) = vault();
    let lb = ox_logbook::Logbook::open(&d.path().join("Lab")).unwrap();
    // A sealed entry: its kind, its status, no problems.
    let bar = v.logbook_bar("Lab/entries/expression.md").unwrap().unwrap();
    assert_eq!(bar.id, EXPR);
    assert_eq!(bar.kind, "expression@1");
    assert_eq!(bar.record_type, "entry");
    assert_eq!(bar.status.as_deref(), Some("sealed"));
    assert_eq!(bar.logbook, "Lab");
    assert_eq!((bar.errors, bar.warnings), (0, 0));
    assert!(!bar.title.is_empty());
    // An entity has no status.
    let bar = v.logbook_bar("Lab/vhh/a1.md").unwrap().unwrap();
    assert_eq!((bar.id.as_str(), bar.record_type), (VHH1, "entity"));
    assert_eq!(bar.status, None);
    // With its identity, where a derived one starts, without the hash.
    let identity = bar.identity.expect("an entity's identity");
    assert!(identity.get("chains").is_some(), "{identity}");
    assert!(identity.get("identity_hash").is_none(), "{identity}");
    // Notes that are not records have no bar, in a logbook or out of one.
    assert_eq!(
        v.logbook_bar("Lab/protocols/Plate reader protocol.md")
            .unwrap(),
        None
    );
    assert_eq!(v.logbook_bar("Notes/Elsewhere.md").unwrap(), None);
    // The assay sealed, then corrected by a sealed entry that supersedes it.
    let bli = std::fs::read_to_string(d.path().join("Lab/entries/bli.md"))
        .unwrap()
        .replace("status: draft", "status: sealed");
    write(d.path(), "Lab/entries/bli.md", &bli);
    let fixed = rec(
        &lb,
        "entries/bli2.md",
        &format!(
            "id: {BLI2}\nkind: binding_bli@1\nstatus: sealed\ndate: \"2026-11-22T10:00:00-05:00\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: sample}}\nresults:\n  - {{subject: {LOT1}, measure: KD, value: 4.6, unit: nM, qualifier: \"=\"}}\nsupersedes: {BLI}\nreason: the reference well was empty\n"
        ),
    );
    write(d.path(), "Lab/entries/bli2.md", &fixed);
    v.handle_fs_events([
        d.path().join("Lab/entries/bli.md"),
        d.path().join("Lab/entries/bli2.md"),
    ]);
    let old = v.logbook_bar("Lab/entries/bli.md").unwrap().unwrap();
    assert_eq!(old.status.as_deref(), Some("superseded"));
    assert_eq!(
        old.superseded_by,
        Some(Named {
            id: BLI2.into(),
            path: "Lab/entries/bli2.md".into()
        })
    );
    let new = v.logbook_bar("Lab/entries/bli2.md").unwrap().unwrap();
    assert_eq!(new.supersedes.as_deref(), Some(BLI));
    assert_eq!(new.status.as_deref(), Some("sealed"));
}

#[test]
fn ox_155_the_log_of_a_note_is_the_notes_that_link_to_it_from_their_frontmatter() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    write(root, "Projects/Alpha.md", "# Alpha\n");
    write(
        root,
        "Meetings/Kick-off.md",
        "---\ndate: 2026-11-02\nproject: \"[[Alpha]]\"\n---\nWe began.\n",
    );
    write(
        root,
        "Meetings/Review.md",
        "---\ndate: 2026-11-20\nproject: \"[[Alpha]]\"\n---\nIt went well.\n",
    );
    write(
        root,
        "Meetings/Someday.md",
        "---\nproject: \"[[Alpha]]\"\n---\nNo date yet.\n",
    );
    // A link in the text is not one of the log's.
    write(root, "Notes/Mention.md", "About [[Alpha]].\n");
    write(
        root,
        "Actions/Follow-up.md",
        "---\ndate: 2026-11-21\nmeeting: \"[[Review]]\"\n---\n",
    );
    let v = Vault::open(root).unwrap();
    let log = v.note_log("Projects/Alpha.md", Depth::N(0));
    let paths: Vec<&str> = log.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "Meetings/Review.md",
            "Meetings/Kick-off.md",
            "Meetings/Someday.md"
        ],
        "newest first, the undated last"
    );
    assert!(
        log.iter()
            .all(|i| i.key == "project" && i.via == "Projects/Alpha.md" && i.generation == 0)
    );
    assert_eq!(log[0].date.as_deref(), Some("2026-11-20"));
    // One step further: what links to the review.
    let log = v.note_log("Projects/Alpha.md", Depth::N(1));
    assert_eq!(log[0].path, "Actions/Follow-up.md");
    assert_eq!(
        (log[0].key.as_str(), log[0].via.as_str(), log[0].generation),
        ("meeting", "Meetings/Review.md", 1)
    );
    assert_eq!(log.len(), 4);
    assert_eq!(v.note_log("Projects/Alpha.md", Depth::All).len(), 4);
    assert!(v.note_log("Notes/Mention.md", Depth::All).is_empty());
}

#[test]
fn ox_161_the_editor_gives_fields_as_the_command_line_does() {
    let (_d, v, _) = vault();
    let p = crate::logbook::ops::NewP {
        at: Some("Lab".into()),
        kind: "lot".into(),
        fields: vec![
            "identity.batch=B9".into(),
            format!("derived_from=[{{id: {VHH1}, relation: expressed_from}}]"),
        ],
        user: Some("ana".into()),
        ..Default::default()
    };
    let w = v.logbook_new(&p).unwrap();
    assert_eq!(w.problems, [], "{:?}", w.problems);
    let text = std::fs::read_to_string(v.root().join(&w.path)).unwrap();
    assert!(text.contains("identity:\n  batch: B9\n"), "{text}");
    assert!(
        text.contains(&format!("{{id: {VHH1}, relation: expressed_from}}")),
        "{text}"
    );
    // A field without a value's `=` is refused, naming it.
    let bad = crate::logbook::ops::NewP {
        at: Some("Lab".into()),
        kind: "lot".into(),
        fields: vec!["identity".into()],
        ..Default::default()
    };
    assert!(
        v.logbook_new(&bad)
            .unwrap_err()
            .to_string()
            .contains("`identity`")
    );
}

#[test]
fn ox_162_a_blob_link_shows_the_blob_or_says_it_is_missing() {
    let (_d, v, _) = vault();
    let table = super::super::tests::TABLE;
    let addr = ox_logbook::hash::sha256(table.as_bytes());
    let b = v.logbook_blob(&addr, "Lab/entries/bli-table.md").unwrap();
    assert!(b.exists);
    assert_eq!(b.size, Some(table.len() as u64));
    assert_eq!(b.name.as_deref(), Some("results table"));
    assert_eq!(b.text.as_deref(), Some(table));
    // The entry's bar lists it.
    let bar = v.logbook_bar("Lab/entries/bli-table.md").unwrap().unwrap();
    assert_eq!(
        bar.blobs,
        [BlobRef {
            address: addr.clone(),
            name: "results table".into()
        }]
    );
    // Linked from a note outside any logbook (the vault has two): found in the one that has
    // it, and named by the record that lists it.
    let b = v.logbook_blob(&addr, "Notes/Dashboard.md").unwrap();
    assert!(b.exists);
    assert_eq!(b.name.as_deref(), Some("results table"));
    // One the store does not have (a clone without the blobs, say).
    let other = ox_logbook::hash::sha256(b"another file");
    let b = v.logbook_blob(&other, "Lab/entries/bli-table.md").unwrap();
    assert!(!b.exists && b.text.is_none() && b.size.is_none());
    // Not a blob's name.
    assert!(
        v.logbook_blob("sha256:abc", "Lab/entries/bli-table.md")
            .is_err()
    );
}

#[test]
fn ox_161_the_editor_offers_the_starter_packs() {
    let (_d, v, _) = vault();
    let packs = crate::logbook::ops::dispatch(&v, "logbook.packs", Value::Null).unwrap();
    let names: Vec<&str> = packs
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"biologics"), "{packs}");
    assert!(
        packs[0]["description"]
            .as_str()
            .is_some_and(|d| !d.is_empty())
    );
}

#[test]
fn ox_154_a_new_entry_starts_from_the_last_of_its_kind() {
    let (d, v, _) = vault();
    // The last binding assay, with its setup.
    let lb = ox_logbook::Logbook::open(&d.path().join("Lab")).unwrap();
    let setup = rec(
        &lb,
        "entries/bli-setup.md",
        &format!(
            "id: EXP-01JDA000000000000000000077\nkind: binding_bli@1\nstatus: draft\ndate: \"2026-12-01T10:00:00Z\"\n{ANA}protocol: {PROT1}\nparams: {{instrument: Octet R8, temperature_C: 25}}\nsubjects:\n  - {{ref: {LOT1}, role: sample}}\n"
        ),
    );
    write(d.path(), "Lab/entries/bli-setup.md", &setup);
    v.handle_fs_events([d.path().join("Lab/entries/bli-setup.md")]);
    let last = crate::logbook::ops::dispatch(
        &v,
        "logbook.last",
        serde_json::json!({ "at": "Lab", "kind": "binding_bli" }),
    )
    .unwrap();
    assert_eq!(last["id"], "EXP-01JDA000000000000000000077", "{last}");
    // A new one from it: the setup, not what it was about.
    let w = v
        .logbook_new(&crate::logbook::ops::NewP {
            at: Some("Lab".into()),
            kind: "binding_bli".into(),
            from: Some("EXP-01JDA000000000000000000077".into()),
            user: Some("ana".into()),
            ..Default::default()
        })
        .unwrap();
    let text = std::fs::read_to_string(v.root().join(&w.path)).unwrap();
    assert!(
        text.contains("params:\n  instrument: Octet R8\n  temperature_C: 25\n"),
        "{text}"
    );
    assert!(text.contains(&format!("protocol: {PROT1}")), "{text}");
    assert!(!text.contains(LOT1), "no subjects: {text}");
    // Only from an entry of the same kind.
    let other = v.logbook_new(&crate::logbook::ops::NewP {
        at: Some("Lab".into()),
        kind: "note".into(),
        from: Some("EXP-01JDA000000000000000000077".into()),
        user: Some("ana".into()),
        ..Default::default()
    });
    assert!(other.unwrap_err().to_string().contains("same kind"));
}
