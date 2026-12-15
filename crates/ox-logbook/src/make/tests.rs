//! Making records, on the invented logbook.

use super::*;
use crate::record::{self, Parsed};
use crate::rules::Rule;
use crate::testing::*;
use crate::tree::Tree;

const NOW: &str = "2026-11-25T10:00:00+01:00";

fn parsed(path: &str, text: &str) -> Record {
    match record::parse(path, text) {
        Parsed::Record(r) => *r,
        other => panic!("{other:?}"),
    }
}

fn ana() -> Value {
    person("ana")
}

fn chains(aa: &str) -> Value {
    parse_value(&format!("[{{role: VHH, aa: {aa}}}]"))
}

#[test]
fn ox_159_values_on_a_command_line_are_strict_yaml_or_text() {
    assert_eq!(parse_value("4.2"), json!(4.2));
    assert_eq!(parse_value("true"), json!(true));
    assert_eq!(parse_value("ana"), json!("ana"));
    assert_eq!(
        parse_value("[{ref: LOT-1, role: sample}]"),
        json!([{"ref": "LOT-1", "role": "sample"}])
    );
    assert_eq!(
        parse_value("2026-11-20T09:00:00Z"),
        json!("2026-11-20T09:00:00Z"),
        "refused unquoted, so taken as text"
    );
    let mut m = Map::new();
    set(&mut m, "identity.batch", json!("B2"));
    set(&mut m, "identity.site", json!("north"));
    set(&mut m, "label", json!("lot B2"));
    assert_eq!(
        Value::Object(m),
        json!({"identity": {"batch": "B2", "site": "north"}, "label": "lot B2"})
    );
}

#[test]
fn ox_159_a_new_record_is_canonical_and_where_the_config_says() {
    let lb = lb();
    let mut f = Fields {
        kind: "vhh".into(),
        label: Some("clone B4".into()),
        ..Default::default()
    };
    f.set
        .insert("identity.chains".into(), chains("EVQLVESGGGLVQPGG"));
    let m = new_record(&lb, &f, ana(), NOW).unwrap();
    assert!(m.id.starts_with("VHH-") && id::is_id(&m.id), "{}", m.id);
    assert_eq!(m.path, format!("vhh/{}.md", m.id));
    assert!(crate::canon::is_canonical(&m.text));
    assert!(m.text.contains("identity_hash: sha256:"), "{}", m.text);
    assert!(m.text.ends_with("---\n# clone B4\n"), "{}", m.text);
    let rec = parsed(&m.path, &m.text);
    assert_eq!(rec.kind, "vhh@1");
    let tree = Tree::build(world(&lb), std::iter::empty());
    assert_eq!(crate::gate::check_record(&lb, &tree, &rec), vec![]);
    // An entry: a draft, dated now unless given, with its subjects to fill in.
    let e = new_record(
        &lb,
        &Fields {
            kind: "binding_bli@1".into(),
            ..Default::default()
        },
        ana(),
        NOW,
    )
    .unwrap();
    let rec = parsed(&e.path, &e.text);
    assert!(e.id.starts_with("EXP-"));
    assert_eq!(rec.status(), Some("draft"));
    assert_eq!(rec.date(), Some(NOW));
    assert_eq!(rec.fm["subjects"], json!([]));
    // What the Logbook writes is not given; an entity has no date; a kind must exist.
    let mut bad = f.clone();
    bad.set.insert("id".into(), json!("VHH-X"));
    assert!(
        new_record(&lb, &bad, ana(), NOW)
            .unwrap_err()
            .contains("`id`")
    );
    let mut bad = f.clone();
    bad.set.insert("status".into(), json!("sealed"));
    assert!(
        new_record(&lb, &bad, ana(), NOW)
            .unwrap_err()
            .contains("draft")
    );
    let mut bad = f.clone();
    bad.date = Some(NOW.into());
    assert!(
        new_record(&lb, &bad, ana(), NOW)
            .unwrap_err()
            .contains("no date")
    );
    let bad = Fields {
        kind: "plasmid".into(),
        ..Default::default()
    };
    let e = new_record(&lb, &bad, ana(), NOW).unwrap_err();
    assert!(
        e.contains("no kind `plasmid`") && e.contains("vhh@1"),
        "{e}"
    );
}

#[test]
fn ox_149_a_derived_entity_starts_from_its_parent() {
    let lb = lb();
    let (p, t) = vhh1(&lb);
    let parent = parsed(&p, &t);
    let tree = Tree::build(world(&lb), std::iter::empty());
    // The relation must be named where the kind has several.
    let e = derive(&lb, &parent, None, &Fields::default(), ana(), NOW).unwrap_err();
    assert!(e.contains("humanized_from"), "{e}");
    // And be one of its relations.
    let e = derive(
        &lb,
        &parent,
        Some("cloned_from"),
        &Fields::default(),
        ana(),
        NOW,
    )
    .unwrap_err();
    assert!(
        e.contains("cloned_from") && e.contains("humanized_from"),
        "{e}"
    );
    // The parent's identity, unchanged: a duplicate, which the gate refuses.
    let same = derive(
        &lb,
        &parent,
        Some("humanized_from"),
        &Fields::default(),
        ana(),
        NOW,
    )
    .unwrap();
    let rec = parsed(&same.path, &same.text);
    assert_eq!(
        rec.fm["derived_from"],
        json!([{"id": VHH1, "relation": "humanized_from"}])
    );
    let p = crate::gate::check_record(&lb, &tree, &rec);
    assert!(
        p.iter()
            .any(|p| p.rule == Rule::IdentityDuplicate && p.message.contains(VHH1)),
        "{p:?}"
    );
    // A new sequence: a new VHH.
    let mut f = Fields::default();
    f.set
        .insert("identity.chains".into(), chains("QVQLQESGGGLVQPGG"));
    let humanized = derive(&lb, &parent, Some("humanized_from"), &f, ana(), NOW).unwrap();
    let rec = parsed(&humanized.path, &humanized.text);
    assert_eq!(crate::gate::check_record(&lb, &tree, &rec), vec![]);
    assert_ne!(rec.fm["identity"], parent.fm["identity"]);
    // Another kind: a lot expressed from the VHH, its only identity what is given.
    let mut f = Fields {
        kind: "lot".into(),
        ..Default::default()
    };
    f.set.insert("identity.batch".into(), json!("B9"));
    let lot = derive(&lb, &parent, Some("expressed_from"), &f, ana(), NOW).unwrap();
    let rec = parsed(&lot.path, &lot.text);
    assert_eq!(rec.kind, "lot@1");
    assert_eq!(rec.fm["identity"]["batch"], json!("B9"));
    assert!(rec.fm["identity"].get("chains").is_none());
    let f = Fields {
        kind: "binding_bli".into(),
        ..Default::default()
    };
    assert!(
        derive(&lb, &parent, None, &f, ana(), NOW)
            .unwrap_err()
            .contains("only entities")
    );
}

#[test]
fn ox_152_an_entry_is_sealed_and_superseded() {
    let lb = lb();
    let files = world(&lb);
    let (bli_path, bli_text) = files.iter().find(|(p, _)| p == "entries/bli.md").unwrap();
    let draft = parsed(bli_path, bli_text);
    let sealed_text = seal(&lb, &draft, bli_text).unwrap();
    let sealed = parsed(bli_path, &sealed_text);
    assert_eq!(sealed.status(), Some("sealed"));
    assert_eq!(
        sealed_text.replace("status: sealed", "status: draft"),
        *bli_text,
        "only the status changes"
    );
    assert!(
        seal(&lb, &sealed, &sealed_text)
            .unwrap_err()
            .contains("already")
    );
    let (vp, vt) = vhh1(&lb);
    assert!(
        seal(&lb, &parsed(&vp, &vt), &vt)
            .unwrap_err()
            .contains("only entries")
    );
    // A correction: a draft of the same kind, its results and body carried over.
    assert!(
        supersede(
            &lb,
            &draft,
            bli_text,
            "wrong fit",
            &Fields::default(),
            ana()
        )
        .unwrap_err()
        .contains("not sealed")
    );
    assert!(
        supersede(&lb, &sealed, &sealed_text, " ", &Fields::default(), ana())
            .unwrap_err()
            .contains("reason")
    );
    let mut f = Fields::default();
    f.set.insert(
        "results".into(),
        parse_value(&format!(
            "[{{subject: {LOT1}, measure: KD, value: 3.8, unit: nM}}]"
        )),
    );
    let c = supersede(
        &lb,
        &sealed,
        &sealed_text,
        "the first fit used the wrong reference",
        &f,
        ana(),
    )
    .unwrap();
    let rec = parsed(&c.path, &c.text);
    assert_eq!(rec.kind, sealed.kind);
    assert_eq!(rec.status(), Some("draft"));
    assert_eq!(rec.fm["supersedes"], json!(BLI));
    assert_eq!(rec.fm["subjects"], sealed.fm["subjects"]);
    assert_eq!(rec.fm["results"][0]["value"], json!(3.8));
    assert_eq!(rec.date(), sealed.date());
    assert!(c.text.ends_with("# Notes\n"));
    assert_ne!(c.id, sealed.id);
}

#[test]
fn ox_150_an_entity_made_by_a_draft_is_added_to_what_it_produces() {
    let lb = lb();
    let files = world(&lb);
    let (p, t) = files.iter().find(|(p, _)| p == "entries/bli.md").unwrap();
    let draft = parsed(p, t);
    let text = add_produced(&lb, &draft, t, LOT1).unwrap();
    assert_eq!(parsed(p, &text).fm["produces"], json!([LOT1]));
    let again = add_produced(&lb, &parsed(p, &text), &text, LOT1).unwrap();
    assert_eq!(again, text, "listed once");
    let sealed_text = seal(&lb, &draft, t).unwrap();
    assert!(
        add_produced(&lb, &parsed(p, &sealed_text), &sealed_text, LOT1)
            .unwrap_err()
            .contains("sealed")
    );
}

#[test]
fn ox_162_a_blob_is_attached_to_a_draft_or_is_its_result_table() {
    let lb = lb();
    let files = world(&lb);
    let (p, t) = files.iter().find(|(p, _)| p == "entries/bli.md").unwrap();
    let draft = parsed(p, t);
    let a = format!("sha256:{}", "a".repeat(64));
    let b = format!("sha256:{}", "b".repeat(64));
    let text = attach(&lb, &draft, t, &a, "run.frd", false).unwrap();
    let again = attach(&lb, &parsed(p, &text), &text, &a, "run.frd", false).unwrap();
    assert_eq!(again, text, "attached once");
    let rec = parsed(p, &text);
    assert_eq!(
        rec.fm["attachments"],
        json!([{"blob": a, "name": "run.frd"}])
    );
    let text = attach(&lb, &rec, &text, &b, "wells.csv", true).unwrap();
    let rec = parsed(p, &text);
    assert_eq!(
        rec.fm["results_table"],
        json!({"blob": b, "format": "csv", "columns_schema": "binding_bli@1#/results_row"})
    );
    assert_eq!(rec.fm["attachments"].as_array().unwrap().len(), 1);
    let sealed_text = seal(&lb, &draft, t).unwrap();
    assert!(
        attach(&lb, &parsed(p, &sealed_text), &sealed_text, &a, "x", false)
            .unwrap_err()
            .contains("sealed")
    );
    let (vp, vt) = vhh1(&lb);
    assert!(
        attach(&lb, &parsed(&vp, &vt), &vt, &a, "x", false)
            .unwrap_err()
            .contains("not an entry")
    );
}

#[test]
fn ox_141_a_property_edit_is_written_as_the_logbook_writes() {
    let lb = lb();
    let files = world(&lb);
    let (p, t) = files.iter().find(|(p, _)| p == "entries/bli.md").unwrap();
    let rec = parsed(p, t);
    // A date from a Bases cell: quoted, in its place among the keys.
    let text = set_property(&lb, &rec, t, "date", Some(json!("2026-11-21T10:00:00Z"))).unwrap();
    assert!(
        text.contains("\ndate: \"2026-11-21T10:00:00Z\"\n"),
        "{text}"
    );
    assert_eq!(
        text.replace("2026-11-21T10:00:00Z", ""),
        t.replace(rec.date().unwrap(), "")
    );
    // An alias added, then taken away.
    let text = set_property(&lb, &rec, t, "aliases", Some(json!(["first fit"]))).unwrap();
    assert!(text.contains("aliases: [first fit]\n"), "{text}");
    let back = set_property(&lb, &parsed(p, &text), &text, "aliases", None).unwrap();
    assert_eq!(back, *t);
    // A label that YAML 1.1 would read as false stays text.
    let text = set_property(&lb, &rec, t, "label", Some(json!("No"))).unwrap();
    assert_eq!(parsed(p, &text).fm["label"], json!("No"));
}
