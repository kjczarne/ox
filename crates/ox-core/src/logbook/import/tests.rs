//! Plate import through Ox (OX-165), on the tests' invented logbook.

use super::super::tests::vault;
use crate::rpc::dispatch;
use ox_logbook::testing::{LOT1, VHH1};
use serde_json::json;

const EXPORT: &str = "Plate reader export\n\nWell,Sample,KD (nM),Notes\nA1,clone A1,4.2,\nA2,LOT-01JDA000000000000000000004,<0.5,low\nA3,clone Z9,3,\nA4,clone A1,n/a,\n";

fn b64(s: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(s)
}

#[test]
fn ox_165_a_plate_export_becomes_a_draft_entry_with_its_result_table() {
    let (d, v, _) = vault();
    let file =
        json!({ "at": "Lab", "kind": "binding_bli", "data": b64(EXPORT), "name": "run 12.csv" });
    // The preview: the mapping guessed, and each problem by row and column.
    let p = dispatch(&v, "logbook.import_preview", file.clone()).unwrap();
    assert_eq!(p["header"], 3, "{p}");
    assert_eq!(p["mapping"]["subject"], "Sample");
    assert_eq!(p["mapping"]["measures"]["KD"], "KD (nM)");
    assert_eq!(p["mapping"]["columns"]["well"], "Well");
    assert_eq!(p["table_rows"], 2, "the rows with problems make none");
    let problems: Vec<(u64, String)> = p["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                x["row"].as_u64().unwrap(),
                x["column"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        problems,
        [(6, "Sample".into()), (7, "KD (nM)".into())],
        "{p}"
    );
    assert!(
        p["targets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["value"] == "measure:kon")
    );

    // With problems, nothing is made, and the refusal says where they are.
    let e = dispatch(&v, "logbook.import", file.clone()).unwrap_err();
    assert!(
        e.message
            .contains("row 6, Sample: no lot, vhh, antibody, antigen"),
        "{}",
        e.message
    );
    assert!(
        e.message.contains("row 7, KD (nM): `n/a` is not a number"),
        "{}",
        e.message
    );
    assert!(
        e.message
            .ends_with("Leave out the rows with problems to import the rest"),
        "{}",
        e.message
    );

    // Leaving them out: a draft entry about the two subjects, its table and the file.
    let mut skip = file.clone();
    skip["skip"] = json!(true);
    skip["user"] = json!("Ana Tester");
    let w = dispatch(&v, "logbook.import", skip).unwrap();
    assert_eq!(
        (w["rows"].clone(), w["left_out"].clone()),
        (json!(2), json!([6, 7])),
        "{w}"
    );
    assert_eq!(w["problems"], json!([]), "a valid draft: {w}");
    let path = w["path"].as_str().unwrap();
    let text = std::fs::read_to_string(d.path().join(path)).unwrap();
    assert!(
        text.contains("label: Binding by BLI from run 12\n"),
        "{text}"
    );
    assert!(
        text.contains(&format!("  - {{ref: {VHH1}, role: sample}}\n")),
        "{text}"
    );
    assert!(
        text.contains(&format!("  - {{ref: {LOT1}, role: sample}}\n")),
        "{text}"
    );
    assert!(text.contains("status: draft\n"), "{text}");
    assert!(
        text.contains("name: run 12.csv"),
        "the file attached: {text}"
    );
    assert!(text.contains("Imported from `run 12.csv`: 2 rows of results; rows 6, 7 of the file left out for their problems."), "{text}");
    // The table is read by the index, so the entry's results and the matrix see it.
    let id = w["id"].as_str().unwrap();
    let book = v.logbook_at(Some("Lab")).unwrap();
    let results = v.with_records(&book, |r| r.results(id)).unwrap();
    let got: Vec<(&str, &str, String, Option<&str>)> = results
        .iter()
        .map(|r| {
            (
                r.subject.as_str(),
                r.measure.as_str(),
                r.value.to_string(),
                r.qualifier.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (VHH1, "KD", "4.2".into(), None),
            (LOT1, "KD", "0.5".into(), Some("<"))
        ]
    );
    assert!(results.iter().all(|r| r.table));
    let table = dispatch(
        &v,
        "logbook.blob",
        json!({ "address": w["blob"], "from": path }),
    )
    .unwrap();
    assert!(
        table["text"]
            .as_str()
            .unwrap()
            .starts_with("subject,measure,value,unit,qualifier,well\n"),
        "{table}"
    );
}

#[test]
fn ox_165_a_file_of_the_vault_is_imported_by_its_path() {
    let (d, v, _) = vault();
    std::fs::create_dir_all(d.path().join("Exports")).unwrap();
    std::fs::write(
        d.path().join("Exports/run 13.csv"),
        "Sample,KD (nM),Role\nclone A1,7,reference\n",
    )
    .unwrap();
    let w = dispatch(
        &v,
        "logbook.import",
        json!({ "at": "Lab", "kind": "binding_bli", "path": "Exports/run 13.csv", "label": "Run 13", "fields": ["params.temperature_C=25"] }),
    )
    .unwrap();
    let text = std::fs::read_to_string(d.path().join(w["path"].as_str().unwrap())).unwrap();
    assert!(text.contains("label: Run 13\n"), "{text}");
    assert!(text.contains("temperature_C: 25"), "{text}");
    assert!(
        text.contains(&format!("  - {{ref: {VHH1}, role: reference}}\n")),
        "a role by column: {text}"
    );
    // The kind must have a result table, and the file must be one Ox reads.
    let e = dispatch(
        &v,
        "logbook.import",
        json!({ "at": "Lab", "kind": "note", "path": "Exports/run 13.csv" }),
    )
    .unwrap_err();
    assert!(e.message.contains("no result table"), "{}", e.message);
    let e = dispatch(
        &v,
        "logbook.import_preview",
        json!({ "at": "Lab", "kind": "binding_bli", "path": "../outside.csv" }),
    )
    .unwrap_err();
    assert!(!e.message.is_empty());
}
