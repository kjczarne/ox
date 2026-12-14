//! The queries, on Hydrox's acceptance scenario: an expression produces lot A, a purification
//! of A produces lot B, and binding assays measure B; one is corrected.

use super::*;
use crate::testing::*;
use crate::tree::Tree;

const PUR: &str = "EXP-01JDA000000000000000000011";
const LOT2: &str = "LOT-01JDA000000000000000000012";
const BLIA: &str = "EXP-01JDA000000000000000000013";
const BLIB: &str = "EXP-01JDA000000000000000000014";

fn scenario() -> (Logbook, Tree) {
    let lb = lb();
    let mut files = world(&lb);
    let mut add = |path: &str, yaml: String| files.push((path.to_string(), rec(&lb, path, &yaml)));
    add(
        "entries/pur.md",
        format!(
            "id: {PUR}\nkind: purification@1\nstatus: sealed\ndate: \"2026-11-19T10:00:00Z\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: input}}\nproduces: [{LOT2}]\n"
        ),
    );
    add(
        "lots/b2.md",
        format!(
            "id: {LOT2}\nkind: lot@1\nlabel: lot B2\n{ANA}identity: {{batch: B2}}\nderived_from:\n  - {{id: {LOT1}, relation: purified_from}}\nproduced_by: {PUR}\ntags: [campaign-1]\n"
        ),
    );
    add(
        "entries/bli-a.md",
        format!(
            "id: {BLIA}\nkind: binding_bli@1\nstatus: sealed\ndate: \"2026-11-20T09:00:00Z\"\n{ANA}subjects:\n  - {{ref: {LOT2}, role: sample}}\nresults:\n  - {{subject: {LOT2}, measure: KD, value: 4.2, unit: nM}}\n  - {{subject: {LOT2}, measure: koff, value: 0.001, unit: 1/s}}\n"
        ),
    );
    add(
        "entries/bli-b.md",
        format!(
            "id: {BLIB}\nkind: binding_bli@1\nstatus: sealed\ndate: \"2026-11-21T09:00:00Z\"\n{ANA}subjects:\n  - {{ref: {LOT2}, role: sample}}\nresults:\n  - {{subject: {LOT2}, measure: KD, value: 3.9, unit: nM, qualifier: \"<\"}}\nsupersedes: {BLIA}\nreason: the first fit used the wrong reference\n"
        ),
    );
    let t = Tree::build(files, std::iter::empty());
    assert_eq!(
        crate::gate::check_tree(&lb, &t),
        vec![],
        "the scenario is valid"
    );
    (lb, t)
}

fn ids(items: &[LogItem]) -> Vec<&str> {
    items.iter().map(|i| i.entry.id.as_str()).collect()
}

#[test]
fn ox_155_an_entitys_log_reaches_what_was_derived_from_it() {
    let (lb, t) = scenario();
    let all = log(&lb, &t, VHH1, &LogOptions::default()).unwrap();
    assert_eq!(ids(&all), [BLIB, BLIA, PUR, EXPR], "newest first");
    assert_eq!(all[0].generation, 2);
    assert_eq!(all[0].via, LOT2);
    assert_eq!(
        all[1].superseded_by.as_deref(),
        Some(BLIB),
        "flagged, not hidden"
    );
    assert_eq!(all[1].results.len(), 2, "results inline");
    let at = |d: Depth| {
        ids(&log(
            &lb,
            &t,
            VHH1,
            &LogOptions {
                depth: Some(d),
                ..Default::default()
            },
        )
        .unwrap())
        .len()
    };
    assert_eq!(at(Depth::N(0)), 1);
    assert_eq!(at(Depth::N(1)), 2);
    assert_eq!(at(Depth::N(2)), 4);
    // Drafts on request; kinds filtered.
    let drafts = log(
        &lb,
        &t,
        VHH1,
        &LogOptions {
            drafts: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        ids(&drafts),
        [BLIB, BLI, BLIA, PUR, EXPR],
        "the draft's -05:00 is after 09:00Z"
    );
    let bli = log(
        &lb,
        &t,
        VHH1,
        &LogOptions {
            kinds: vec!["binding_bli".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(ids(&bli), [BLIB, BLIA]);
    // From the lot, only what is about it and below.
    assert_eq!(
        ids(&log(&lb, &t, LOT2, &LogOptions::default()).unwrap()),
        [BLIB, BLIA]
    );
    assert!(
        log(&lb, &t, EXPR, &LogOptions::default())
            .unwrap_err()
            .contains("an entry")
    );
    assert!(
        log(
            &lb,
            &t,
            "VHH-01JDA000000000000000000099",
            &LogOptions::default()
        )
        .is_err()
    );
}

#[test]
fn ox_150_lineage_goes_up_and_down_through_what_produced_what() {
    let (lb, t) = scenario();
    let l = lineage(&lb, &t, LOT2, Depth::All).unwrap();
    let nodes: Vec<(&str, i32)> = l
        .nodes
        .iter()
        .map(|n| (n.record.id.as_str(), n.generation))
        .collect();
    assert_eq!(
        nodes,
        [(VHH1, -2), (EXPR, -1), (LOT1, -1), (PUR, 0), (LOT2, 0)]
    );
    let e = |f: &str, to: &str, k: &str| {
        l.edges
            .iter()
            .any(|x| x.from == f && x.to == to && x.key == k)
    };
    assert!(
        e(LOT2, LOT1, "derived_from") && e(LOT2, PUR, "produced_by") && e(PUR, LOT1, "subjects")
    );
    assert!(
        e(LOT1, VHH1, "derived_from") && e(LOT1, EXPR, "produced_by") && e(EXPR, VHH1, "subjects")
    );
    assert!(
        !l.nodes.iter().any(|n| n.record.id == BLIA),
        "entries that produce nothing are the log's"
    );
    let down = lineage(&lb, &t, VHH1, Depth::N(1)).unwrap();
    let nodes: Vec<(&str, i32)> = down
        .nodes
        .iter()
        .map(|n| (n.record.id.as_str(), n.generation))
        .collect();
    assert_eq!(nodes, [(VHH1, 0), (EXPR, 1), (LOT1, 1)]);
    let q = down
        .edges
        .iter()
        .find(|x| x.from == LOT1 && x.key == "derived_from")
        .unwrap();
    assert_eq!(q.qualifier.as_deref(), Some("expressed_from"));
}

#[test]
fn ox_156_the_matrix_holds_the_latest_value_nothing_supersedes() {
    let (lb, t) = scenario();
    let m = matrix(&lb, &t, &MatrixOptions::default());
    let cols: Vec<&str> = m.columns.iter().map(|c| c.measure.as_str()).collect();
    assert_eq!(cols, ["KD", "titer"], "koff's only value is superseded");
    let rows: Vec<&str> = m.rows.iter().map(|r| r.entity.id.as_str()).collect();
    assert_eq!(rows, [LOT2, VHH1], "the draft about lot 1 doesn't count");
    let kd = m.rows[0].cells[0].as_ref().unwrap();
    assert_eq!(
        (kd.value.clone(), kd.entry.as_str()),
        (serde_json::json!(3.9), BLIB)
    );
    assert!(m.rows[1].cells[0].is_none());
    assert_eq!(
        m.to_csv(),
        format!(
            "id,label,kind,KD (nM),titer (mg/L)\n{LOT2},lot B2,lot@1,<3.9,\n{VHH1},clone A1,vhh@1,,12.5\n"
        )
    );
    let lots = matrix(
        &lb,
        &t,
        &MatrixOptions {
            entity_kinds: vec!["lot".into()],
            measures: vec!["KD".into()],
            tag: Some("campaign-1".into()),
            ..Default::default()
        },
    );
    assert_eq!(lots.rows.len(), 1);
    assert_eq!(lots.columns.len(), 1);
    let none = matrix(
        &lb,
        &t,
        &MatrixOptions {
            tag: Some("other".into()),
            ..Default::default()
        },
    );
    assert!(none.rows.is_empty());
}
