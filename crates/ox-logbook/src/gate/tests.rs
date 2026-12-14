//! The gate's tests, against an invented `biologics` logbook.

use super::*;
use crate::packs;
use crate::testing::*;

fn tree_of(files: &[(String, String)]) -> Tree {
    Tree::build(files.iter().cloned(), std::iter::empty())
}

/// The problems of the record at `path`, in a world with `files` added (or replaced).
fn problems(lb: &Logbook, files: &[(String, String)], path: &str) -> Vec<Problem> {
    let mut all = world(lb);
    for (p, t) in files {
        all.retain(|(q, _)| q != p);
        all.push((p.clone(), t.clone()));
    }
    let t = tree_of(&all);
    check_tree(lb, &t)
        .into_iter()
        .filter(|p| p.path == path)
        .collect()
}

fn codes(ps: &[Problem]) -> Vec<&'static str> {
    ps.iter().map(|p| p.rule.code()).collect()
}

fn one(lb: &Logbook, path: &str, yaml: &str) -> Vec<Problem> {
    problems(lb, &[(path.to_string(), rec(lb, path, yaml))], path)
}

#[test]
fn ox_146_a_valid_logbook_has_no_problems() {
    let lb = lb();
    assert!(lb.problems.is_empty(), "{:?}", lb.problems);
    let t = tree_of(&world(&lb));
    assert_eq!(t.records.len(), 5);
    assert_eq!(check_tree(&lb, &t), vec![]);
}

#[test]
fn ox_151_dates_are_rfc_3339_with_an_offset() {
    for ok in [
        "2026-11-20T14:30:00-05:00",
        "2026-11-20T14:30:00.123Z",
        "2024-02-29T00:00:00+00:00",
        "2026-12-31T23:59:60+14:00",
    ] {
        assert!(is_date(ok), "{ok}");
    }
    for bad in [
        "2026-11-20",
        "2026-11-20T14:30-05:00",
        "2025-02-29T00:00:00Z",
        "2026-11-20 14:30:00Z",
        "2026-13-01T00:00:00Z",
        "2026-11-20T24:00:00Z",
        "2026-11-20T14:30:00",
    ] {
        assert!(!is_date(bad), "{bad}");
    }
}

#[test]
fn ox_146_kinds_ids_and_schemas() {
    let lb = lb();
    let p = one(&lb, "x.md", &format!("id: {VHH2}\nkind: plasmid@1\n{ANA}"));
    assert_eq!(codes(&p), ["LB203"]);
    assert!(p[0].message.contains("no kind `plasmid`"));
    assert_eq!(p[0].line, Some(2), "on the `kind` line");
    let p = one(
        &lb,
        "x.md",
        &format!(
            "id: LOT-01JDA000000000000000000099\nkind: vhh@1\n{ANA}identity:\n  chains:\n    - {{role: VHH, aa: QVQ}}\n"
        ),
    );
    assert_eq!(codes(&p), ["LB206"]);
    let p = one(
        &lb,
        "x.md",
        &format!(
            "id: VHH-1\nkind: vhh@1\n{ANA}identity:\n  chains:\n    - {{role: VHH, aa: QVQ}}\ncolour: blue\n"
        ),
    );
    assert_eq!(codes(&p), ["LB201", "LB204"]);
    assert!(p[1].message.contains("`colour`"));
    assert_eq!(p[1].line, Some(10), "on the `colour` line");
    let p = one(
        &lb,
        "x.md",
        &format!(
            "id: {BLI2}\nkind: note@1\nstatus: recorded\ndate: \"2026-11-20T14:30:00Z\"\n{ANA}subjects: []\n"
        ),
    );
    assert_eq!(codes(&p), ["LB401"]);
    let p = one(
        &lb,
        "x.md",
        &format!("id: {BLI2}\nkind: note@1\ndate: \"2026-11-20T14:30:00Z\"\n{ANA}subjects: []\n"),
    );
    assert_eq!(codes(&p), ["LB401"], "a missing status");
    assert!(p[0].message.contains("`status` is required"));
}

#[test]
fn ox_149_identity_hashes_and_duplicates() {
    let lb = lb();
    let (_, a1) = vhh1(&lb);
    let h = hash::identity_hash(
        &serde_json::json!({"chains": [{"role": "VHH", "aa": "QVQLVESGGGLVQAGG"}]}),
    );
    assert!(a1.contains(&format!("  identity_hash: {h}\n")));
    // Written by hand, without the hash; then with a wrong one.
    let bare = a1.replace(&format!("  identity_hash: {h}\n"), "");
    let p = problems(&lb, &[("vhh/a1.md".into(), bare)], "vhh/a1.md");
    assert_eq!(codes(&p), ["LB301"]);
    let wrong = a1.replace(&h, &format!("sha256:{}", "0".repeat(64)));
    let p = problems(&lb, &[("vhh/a1.md".into(), wrong)], "vhh/a1.md");
    assert_eq!(codes(&p), ["LB301"]);
    assert!(p[0].message.contains(&h));
    // The same chains again: the later entity is refused, naming the earlier.
    let again = rec(
        &lb,
        "vhh/a2.md",
        &format!(
            "id: {VHH2}\nkind: vhh@1\n{ANA}identity:\n  chains:\n    - {{aa: QVQLVESGGGLVQAGG, role: VHH}}\n"
        ),
    );
    let all = problems(&lb, &[("vhh/a2.md".into(), again)], "vhh/a2.md");
    assert_eq!(codes(&all), ["LB302"]);
    assert!(all[0].message.contains(VHH1) && all[0].message.contains("clone A1"));
    let first = problems(
        &lb,
        &[(
            "vhh/a2.md".into(),
            rec(
                &lb,
                "vhh/a2.md",
                &format!(
                    "id: {VHH2}\nkind: vhh@1\n{ANA}identity:\n  chains:\n    - {{aa: QVQLVESGGGLVQAGG, role: VHH}}\n"
                ),
            ),
        )],
        "vhh/a1.md",
    );
    assert_eq!(first, vec![], "the first entity is not the duplicate");
}

#[test]
fn ox_150_references_lineage_and_produces() {
    let lb = lb();
    let lot = |extra: &str| {
        rec(
            &lb,
            "lots/b2.md",
            &format!(
                "id: LOT-01JDA000000000000000000009\nkind: lot@1\n{ANA}identity: {{batch: B2}}\n{extra}"
            ),
        )
    };
    let at = |text: String| problems(&lb, &[("lots/b2.md".into(), text)], "lots/b2.md");
    assert_eq!(
        codes(&at(lot(
            "derived_from:\n  - {id: VHH-01JDA000000000000000000099, relation: expressed_from}\n"
        ))),
        ["LB207"]
    );
    assert_eq!(
        codes(&at(lot(&format!(
            "derived_from:\n  - {{id: {BLI}, relation: expressed_from}}\n"
        )))),
        ["LB208"]
    );
    let p = at(lot(&format!(
        "derived_from:\n  - {{id: {VHH1}, relation: cloned_from}}\n"
    )));
    assert_eq!(codes(&p), ["LB304"]);
    assert_eq!(p[0].pointer.as_deref(), Some("/derived_from/0/relation"));
    // `produced_by` names an entry that doesn't list it.
    let p = at(lot(&format!("produced_by: {BLI}\n")));
    assert_eq!(codes(&p), ["LB405"]);
    assert!(p[0].message.contains(BLI));
    // An entry listing an entity that isn't produced by it; and a kind that produces nothing.
    let qc = rec(
        &lb,
        "entries/qc.md",
        &format!(
            "id: {BLI2}\nkind: qc_sec@1\nstatus: draft\ndate: \"2026-11-21T10:00:00Z\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: sample}}\nproduces: [{LOT1}]\n"
        ),
    );
    assert_eq!(
        codes(&problems(
            &lb,
            &[("entries/qc.md".into(), qc)],
            "entries/qc.md"
        )),
        ["LB405"]
    );
    let pur = rec(
        &lb,
        "entries/pur.md",
        &format!(
            "id: {BLI2}\nkind: purification@1\nstatus: draft\ndate: \"2026-11-21T10:00:00Z\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: input}}\nproduces: [{LOT1}, {LOT1}]\n"
        ),
    );
    let p = problems(&lb, &[("entries/pur.md".into(), pur)], "entries/pur.md");
    assert_eq!(codes(&p), ["LB405", "LB405"]);
    assert!(p[0].message.contains("produced_by"), "{p:?}");
    assert!(p[1].message.contains("twice"));
}

#[test]
fn ox_151_subjects_protocols_and_results() {
    let lb = lb();
    let bli = |body: &str| {
        rec(
            &lb,
            "entries/b.md",
            &format!(
                "id: {BLI2}\nkind: binding_bli@1\nstatus: draft\ndate: \"2026-11-21T10:00:00Z\"\n{ANA}{body}"
            ),
        )
    };
    let at = |text: String| problems(&lb, &[("entries/b.md".into(), text)], "entries/b.md");
    assert_eq!(
        codes(&at(bli(&format!(
            "subjects:\n  - {{ref: {PROT1}, role: sample}}\n"
        )))),
        ["LB404"],
        "a protocol is no subject of a binding assay"
    );
    assert_eq!(
        codes(&at(bli(&format!(
            "subjects:\n  - {{ref: {EXPR}, role: sample}}\n"
        )))),
        ["LB208"]
    );
    assert_eq!(
        codes(&at(bli(&format!(
            "subjects:\n  - {{ref: {LOT1}, role: sample}}\n  - {{ref: {LOT1}, role: sample}}\n"
        )))),
        ["LB404"]
    );
    assert_eq!(
        codes(&at(bli(&format!(
            "subjects:\n  - {{ref: {LOT1}, role: bystander}}\n"
        )))),
        ["LB404"],
        "a role the kind doesn't list"
    );
    assert_eq!(
        codes(&at(bli(&format!(
            "protocol: {VHH1}\nsubjects:\n  - {{ref: {LOT1}, role: sample}}\n"
        )))),
        ["LB208"]
    );
    let with = |r: &str| {
        at(bli(&format!(
            "subjects:\n  - {{ref: {LOT1}, role: sample}}\nresults:\n  - {r}\n"
        )))
    };
    let p = with(&format!(
        "{{subject: {VHH1}, measure: KD, value: 4, unit: nM}}"
    ));
    assert_eq!(codes(&p), ["LB407"]);
    assert!(p[0].message.contains("not a subject"));
    let p = with(&format!(
        "{{subject: {LOT1}, measure: KD, value: 4, unit: pM}}"
    ));
    assert!(p[0].message.contains("in `nM`"), "{p:?}");
    let p = with(&format!(
        "{{subject: {LOT1}, measure: KD, value: -1, unit: nM}}"
    ));
    assert!(p[0].message.contains("at least 0"), "{p:?}");
    let p = with(&format!(
        "{{subject: {LOT1}, measure: KD, value: strong, unit: nM}}"
    ));
    assert_eq!(codes(&p), ["LB407"]);
    let p = with(&format!(
        "{{subject: {LOT1}, measure: IC50, value: 1, unit: nM}}"
    ));
    assert_eq!(codes(&p), ["LB407"], "a measure the kind doesn't have");
    let undated = rec(
        &lb,
        "entries/b.md",
        &format!(
            "id: {BLI2}\nkind: binding_bli@1\nstatus: draft\ndate: \"2026-11-21\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: sample}}\n"
        ),
    );
    assert_eq!(codes(&at(undated)), ["LB403"]);
    // A note has no result table.
    let note = rec(
        &lb,
        "n.md",
        &format!(
            "id: {BLI2}\nkind: note@1\nstatus: draft\ndate: \"2026-11-21T10:00:00Z\"\n{ANA}subjects: []\nresults_table: {{blob: \"sha256:{}\", format: csv, columns_schema: \"note@1#/results_row\"}}\n",
            "0".repeat(64)
        ),
    );
    assert_eq!(
        codes(&problems(&lb, &[("n.md".into(), note)], "n.md")),
        ["LB408"]
    );
}

#[test]
fn ox_160_who_recorded_it() {
    let lb = lb();
    let note = |by: &str| {
        rec(
            &lb,
            "n.md",
            &format!(
                "id: {BLI2}\nkind: note@1\nstatus: draft\ndate: \"2026-11-21T10:00:00Z\"\nrecorded_by: {by}\nsubjects: []\n"
            ),
        )
    };
    let at = |by: &str| codes(&problems(&lb, &[("n.md".into(), note(by))], "n.md"));
    assert_eq!(
        at("{type: agent, agent: plate-ingest, model: m-1, on_behalf_of: ana}"),
        Vec::<&str>::new()
    );
    assert_eq!(
        at("{type: agent, agent: plate-ingest, model: m-1}"),
        ["LB205"]
    );
    assert_eq!(
        at("{type: agent, agent: plate-ingest, model: m-1, on_behalf_of: ana, user: bot}"),
        ["LB205"]
    );
    assert_eq!(at("{type: human, user: ana, model: m-1}"), ["LB205"]);
    assert_eq!(at("{type: human}"), ["LB205"]);
    assert_eq!(at("{type: robot, user: ana}"), ["LB205"]);
}

fn parsed(path: &str, text: &str) -> Record {
    match record::parse(path, text) {
        Parsed::Record(r) => *r,
        other => panic!("{other:?}"),
    }
}

#[test]
fn ox_152_sealed_entries_never_change_but_may_move() {
    let lb = lb();
    let w = world(&lb);
    let (_, sealed) = w
        .iter()
        .find(|(p, _)| p == "entries/expression.md")
        .unwrap();
    let old = parsed("entries/expression.md", sealed);
    assert_eq!(
        check_change(&lb, &old, Some(&parsed("moved/elsewhere.md", sealed))),
        vec![]
    );
    let edited = sealed.replace("value: 12.5", "value: 13.5");
    let p = check_change(&lb, &old, Some(&parsed("entries/expression.md", &edited)));
    assert_eq!(codes(&p), ["LB402"]);
    assert_eq!(codes(&check_change(&lb, &old, None)), ["LB409"]);
    // In Ox: the edit is refused; saving it unchanged is not, and is never reformatted.
    let t = tree_of(&w);
    let v = check_save(&lb, &t, "entries/expression.md", Some(sealed), &edited);
    assert!(v.refused);
    let v = check_save(&lb, &t, "entries/expression.md", Some(sealed), sealed);
    assert!(!v.refused && v.text.is_none(), "{v:?}");
    let v = check_delete(&lb, &t, "entries/expression.md", sealed);
    assert!(v.refused);
    assert_eq!(codes(&v.problems), ["LB409"]);
    // A draft can be deleted.
    let (_, draft) = w.iter().find(|(p, _)| p == "entries/bli.md").unwrap();
    assert!(!check_delete(&lb, &t, "entries/bli.md", draft).refused);
}

#[test]
fn ox_149_locked_keys_never_change() {
    let lb = lb();
    let (path, a1) = vhh1(&lb);
    let old = parsed(&path, &a1);
    let props = a1.replace(
        "identity:",
        "properties:\n  notes: humanised later\nidentity:",
    );
    let props = format(&lb, &path, &props).unwrap();
    assert_eq!(
        check_change(&lb, &old, Some(&parsed(&path, &props))),
        vec![]
    );
    let changed = format(
        &lb,
        &path,
        &a1.replace("QVQLVESGGGLVQAGG", "QVQLVESGGGLVQPGG"),
    )
    .unwrap();
    let p = check_change(&lb, &old, Some(&parsed(&path, &changed)));
    assert_eq!(codes(&p), ["LB303"]);
    assert_eq!(p[0].pointer.as_deref(), Some("/identity"));
    let t = tree_of(&world(&lb));
    let v = check_save(&lb, &t, &path, Some(&a1), &changed);
    assert!(v.refused, "{v:?}");
    assert!(!check_save(&lb, &t, &path, Some(&a1), &props).refused);
}

#[test]
fn ox_152_corrections_supersede_a_sealed_entry_once() {
    let lb = lb();
    let mut w = world(&lb);
    // Seal the BLI entry.
    for (p, t) in w.iter_mut() {
        if p == "entries/bli.md" {
            *t = t.replace("status: draft", "status: sealed");
        }
    }
    let fix = |id: &str, extra: &str, status: &str| {
        rec(
            &lb,
            "x.md",
            &format!(
                "id: {id}\nkind: binding_bli@1\nstatus: {status}\ndate: \"2026-11-22T10:00:00Z\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: sample}}\n{extra}"
            ),
        )
    };
    let check = |w: &[(String, String)], files: Vec<(String, String)>, path: &str| {
        let mut all = w.to_vec();
        all.extend(files);
        let t = tree_of(&all);
        check_tree(&lb, &t)
            .into_iter()
            .filter(|p| p.path == path)
            .collect::<Vec<_>>()
    };
    let good = fix(
        BLI2,
        &format!("supersedes: {BLI}\nreason: the fit used the wrong reference\n"),
        "sealed",
    );
    assert_eq!(
        check(&w, vec![("c1.md".into(), good.clone())], "c1.md"),
        vec![]
    );
    let p = check(
        &w,
        vec![(
            "c1.md".into(),
            fix(BLI2, &format!("supersedes: {BLI}\n"), "draft"),
        )],
        "c1.md",
    );
    assert_eq!(codes(&p), ["LB406"], "no reason");
    let p = check(
        &w,
        vec![("c1.md".into(), fix(BLI2, "reason: just because\n", "draft"))],
        "c1.md",
    );
    assert_eq!(codes(&p), ["LB406"], "a reason with nothing superseded");
    let p = check(
        &w,
        vec![(
            "c1.md".into(),
            fix(BLI2, &format!("supersedes: {EXPR}\nreason: r\n"), "draft"),
        )],
        "c1.md",
    );
    assert_eq!(codes(&p), ["LB406"], "another kind");
    let p = check(
        &w,
        vec![(
            "c1.md".into(),
            fix(BLI2, &format!("supersedes: {BLI2}\nreason: r\n"), "draft"),
        )],
        "c1.md",
    );
    assert_eq!(codes(&p), ["LB406"], "itself");
    // A second sealed correction of the same entry.
    let second = fix(
        BLI3,
        &format!("supersedes: {BLI}\nreason: another fit\n"),
        "sealed",
    );
    let p = check(
        &w,
        vec![("c1.md".into(), good.clone()), ("c2.md".into(), second)],
        "c2.md",
    );
    assert_eq!(codes(&p), ["LB406"]);
    assert!(p[0].message.contains(BLI2));
    // A draft is not superseded: it is edited.
    w.retain(|(p, _)| p != "entries/bli.md");
    w.push(
        world(&lb)
            .into_iter()
            .find(|(p, _)| p == "entries/bli.md")
            .unwrap(),
    );
    let p = check(&w, vec![("c1.md".into(), good)], "c1.md");
    assert_eq!(codes(&p), ["LB406"]);
    assert!(p[0].message.contains("draft"));
}

#[test]
fn ox_145_links_by_name_survive_moves() {
    let lb = lb();
    let note = |status: &str, body: &str| {
        let y = format!(
            "id: {BLI2}\nkind: note@1\nstatus: {status}\ndate: \"2026-11-21T10:00:00Z\"\n{ANA}subjects: []\n"
        );
        format(&lb, "n.md", &format!("---\n{y}---\n{body}\n")).unwrap()
    };
    let at = |t: String| problems(&lb, &[("n.md".into(), t)], "n.md");
    assert_eq!(
        at(note(
            "sealed",
            &format!("[[Plate reader protocol]] and [[{LOT1}|the lot]]")
        )),
        vec![]
    );
    let p = at(note("draft", "[[protocols/Plate reader protocol]]"));
    assert_eq!(codes(&p), ["LB209"]);
    assert_eq!(p[0].severity, Severity::Warning);
    assert_eq!(p[0].line, Some(10), "the body's line in the file");
    let p = at(note("sealed", "[[protocols/Plate reader protocol]]"));
    assert_eq!(p[0].severity, Severity::Error, "an error once sealed");
    let p = at(note(
        "sealed",
        "[[Missing note]] [[LOT-01JDA000000000000000000099]]",
    ));
    assert_eq!(codes(&p), ["LB210", "LB210"]);
    assert!(p.iter().all(|p| p.severity == Severity::Warning));
    assert_eq!(
        at(note("draft", "[[Missing note]]")),
        vec![],
        "drafts may link ahead"
    );
}

#[test]
fn ox_141_saves_are_formatted_and_sealed_only_without_errors() {
    let lb = lb();
    let t = tree_of(&world(&lb));
    // A draft typed by hand: saved, in canonical form, with its problems.
    let typed = format!(
        "---\nkind: note@1\nid: {BLI2}\nstatus: draft\nsubjects: []\nrecorded_by:\n  user: ana\n  type: human\ndate: \"2026-11-21T10:00:00Z\"\n---\nbody\n"
    );
    let v = check_save(&lb, &t, "n.md", None, &typed);
    assert!(!v.refused && v.problems.is_empty(), "{v:?}");
    let text = v.text.unwrap();
    assert!(text.starts_with(&format!("---\nid: {BLI2}\nkind: note@1\nstatus: draft\n")));
    assert!(text.ends_with("---\nbody\n"));
    // An entity gets its identity hash.
    let v = check_save(
        &lb,
        &t,
        "v.md",
        None,
        &format!(
            "---\nid: {VHH2}\nkind: vhh@1\n{ANA}identity:\n  chains:\n    - {{role: VHH, aa: QVQAA}}\n---\n"
        ),
    );
    assert!(v.text.unwrap().contains("identity_hash: sha256:"));
    // Sealing with an error is refused; without, it goes ahead.
    let bad = typed
        .replace("status: draft", "status: sealed")
        .replace("subjects: []", &format!("subjects: []\nprotocol: {EXPR}"));
    let v = check_save(&lb, &t, "n.md", Some(&typed), &bad);
    assert!(v.refused);
    assert_eq!(codes(&v.problems), ["LB208"]);
    let v = check_save(
        &lb,
        &t,
        "n.md",
        Some(&typed),
        &typed.replace("status: draft", "status: sealed"),
    );
    assert!(!v.refused, "{v:?}");
    // The same error in a draft is saved.
    let v = check_save(
        &lb,
        &t,
        "n.md",
        Some(&typed),
        &bad.replace("status: sealed", "status: draft"),
    );
    assert!(!v.refused);
    assert_eq!(codes(&v.problems), ["LB208"]);
}

#[test]
fn ox_148_ordinary_notes_never_meet_the_rules() {
    let lb = lb();
    let t = tree_of(&world(&lb));
    let note = "---\ntitle: Meeting\nwhen: 2026-11-20\nbase: &b 1\ncopy: *b\n---\n[[protocols/Plate reader protocol]]\n";
    assert_eq!(
        check_save(&lb, &t, "notes/meeting.md", None, note),
        Verdict::default()
    );
    assert_eq!(
        check_delete(&lb, &t, "notes/meeting.md", note),
        Verdict::default()
    );
    assert_eq!(format(&lb, "notes/meeting.md", note).unwrap(), note);
    // A broken record, though, is reported.
    let broken = format!("---\nid: {BLI2}\nkind: note@1\nwhen: 2026-11-20\n---\n");
    let v = check_save(&lb, &t, "n.md", None, &broken);
    assert_eq!(codes(&v.problems), ["LB105"]);
    assert!(!v.refused);
}

#[test]
fn ox_146_kind_files_never_change_once_used() {
    let lb = lb();
    let t = tree_of(&world(&lb));
    let path = ".logbook/schemas/entry/binding_bli/1.yaml";
    let text = packs::get("biologics")
        .unwrap()
        .files
        .iter()
        .find(|(p, _)| *p == "entry/binding_bli/1.yaml")
        .unwrap()
        .1;
    let changed = text.replace("title: Binding by BLI", "title: Binding");
    let v = check_save(&lb, &t, path, Some(text), &changed);
    assert!(v.refused);
    assert_eq!(codes(&v.problems), ["LB501"]);
    assert!(v.problems[0].message.contains(BLI));
    assert!(
        !check_save(&lb, &t, path, Some(text), text).refused,
        "unchanged"
    );
    // A kind no record uses may change, and a broken kind file is reported.
    let dsf = ".logbook/schemas/entry/stability_dsf/1.yaml";
    let v = check_save(&lb, &t, dsf, Some("x"), "subjects: {min: 0}\n");
    assert_eq!(v, Verdict::default());
    let v = check_save(&lb, &t, dsf, Some("x"), "colour: blue\n");
    assert_eq!(codes(&v.problems), ["LB502"]);
    assert!(!v.refused);
    assert!(check_delete(&lb, &t, path, text).refused);
    assert!(!check_delete(&lb, &t, dsf, "x").refused);
    assert_eq!(kind_of_file(path).as_deref(), Some("binding_bli@1"));
    assert_eq!(kind_of_file(".logbook/schemas/entry/README.md"), None);
}

#[test]
fn ox_164_timestamp_tokens_are_written_once() {
    let lb = lb();
    let t = Tree::default();
    let path = format!("{TIMESTAMPS}/{BLI}.tsr");
    assert_eq!(
        check_save(&lb, &t, &path, None, "token"),
        Verdict::default()
    );
    let v = check_save(&lb, &t, &path, Some("token"), "other");
    assert!(v.refused);
    assert_eq!(codes(&v.problems), ["LB504"]);
    assert!(check_delete(&lb, &t, &path, "token").refused);
}

#[test]
fn ox_145_the_config_is_checked_on_save() {
    let lb = lb();
    let v = check_save(
        &lb,
        &Tree::default(),
        config::FILE,
        None,
        "[ids]\nentry_prefix = \"x\"\n",
    );
    assert_eq!(codes(&v.problems), ["LB503"]);
    assert!(!v.refused);
}

#[test]
fn ox_145_duplicate_ids_name_each_other() {
    let lb = lb();
    let (_, a1) = vhh1(&lb);
    let p = problems(&lb, &[("copy/a1.md".into(), a1)], "copy/a1.md");
    assert!(codes(&p).contains(&"LB202"), "{p:?}");
    assert!(p.iter().any(|p| p.message.contains("vhh/a1.md")));
}
