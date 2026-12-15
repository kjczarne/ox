//! The Logbook's guard, on the invented logbook in `Lab/` of a vault: every writer goes
//! through the gate.

use super::super::tests::{vault, write};
use crate::guard::Refusal;
use crate::vault::Error;
use ox_logbook::testing::*;

fn refusal<T: std::fmt::Debug>(r: Result<T, Error>) -> Refusal {
    match r {
        Err(Error::Refused(r)) => r,
        other => panic!("not refused: {other:?}"),
    }
}

fn read(d: &tempfile::TempDir, rel: &str) -> String {
    std::fs::read_to_string(d.path().join(rel)).unwrap()
}

#[test]
fn ox_141_records_are_written_canonical_and_checked() {
    let (d, v, _) = vault();
    // A draft written by hand, out of canonical order: written in canonical form, and the
    // editor is given the text written.
    let bli = read(&d, "Lab/entries/bli.md");
    let messy = bli
        .replacen("status: draft\n", "", 1)
        .replacen("---\n", "---\nstatus: draft\n", 1);
    assert_ne!(messy, bli);
    let w = v.write("Lab/entries/bli.md", &messy, None, false).unwrap();
    assert_eq!(w.content.as_deref(), Some(bli.as_str()));
    assert_eq!(read(&d, "Lab/entries/bli.md"), bli);
    // A draft with problems is saved, and its problems are in its lint, with their codes.
    let wrong = bli.replace("measure: KD", "measure: colour");
    v.write("Lab/entries/bli.md", &wrong, None, false).unwrap();
    let lint = v.lint("Lab/entries/bli.md", None).unwrap();
    let d407 = lint
        .diagnostics
        .iter()
        .find(|d| d.code.as_deref() == Some("LB407"))
        .unwrap_or_else(|| panic!("{:?}", lint.diagnostics));
    assert_eq!(d407.source, "logbook");
    assert_eq!(d407.key.as_deref(), Some("results"));
    assert!(d407.line > 0);
    // A record follows its logbook's kinds, not Ox's schemas: no "no schema for kind".
    assert!(
        lint.diagnostics.iter().all(|d| d.source != "schema") && lint.schema.is_none(),
        "{:?}",
        lint.diagnostics
    );
    assert!(
        v.lint_all()
            .iter()
            .flat_map(|(_, ds)| ds)
            .all(|d| d.source != "schema")
    );
    // An ordinary note with a `kind` is still Ox's to check.
    write(d.path(), "Notes/Widget.md", "---\nkind: widget@1\n---\n");
    let lint = v.lint("Notes/Widget.md", None).unwrap();
    assert!(lint.diagnostics.iter().any(|d| d.source == "schema"));
    // An ordinary note in the logbook's folder is left as it is.
    let w = v
        .write(
            "Lab/protocols/Plate reader protocol.md",
            "# Method\nStep one",
            None,
            false,
        )
        .unwrap();
    assert_eq!(w.content, None);
    assert_eq!(
        read(&d, "Lab/protocols/Plate reader protocol.md"),
        "# Method\nStep one"
    );
    // And so is a note outside any logbook.
    let w = v
        .write("Notes/Elsewhere.md", "id: x\n", None, false)
        .unwrap();
    assert_eq!(w.content, None);
}

#[test]
fn ox_142_what_never_changes_is_refused_to_every_writer() {
    let (d, v, _) = vault();
    let expr = read(&d, "Lab/entries/expression.md");
    // A sealed entry: refused, and the file is as it was.
    let r = refusal(v.write(
        "Lab/entries/expression.md",
        &expr.replace("titer", "yield"),
        None,
        false,
    ));
    assert_eq!(r.code, "sealed");
    assert!(r.message.starts_with(EXPR), "{}", r.message);
    assert!(r.message.contains("LB402"), "{}", r.message);
    assert_eq!(read(&d, "Lab/entries/expression.md"), expr);
    // Saved as it is: nothing to refuse.
    v.write("Lab/entries/expression.md", &expr, None, false)
        .unwrap();
    // The editor shows it read-only, with why.
    let lint = v.lint("Lab/entries/expression.md", None).unwrap();
    let why = lint.protection.sealed.unwrap();
    assert!(why.contains(EXPR) && why.contains("supersedes"), "{why}");
    // An entity's identity is locked, and its locked keys are shown as such.
    let lot = read(&d, "Lab/lots/b1.md");
    let r = refusal(v.write(
        "Lab/lots/b1.md",
        &lot.replace("batch: B1", "batch: B2"),
        None,
        false,
    ));
    assert_eq!(r.code, "LB303");
    assert!(r.message.contains("identity"), "{}", r.message);
    let p = v.lint("Lab/lots/b1.md", None).unwrap().protection;
    assert_eq!(
        p.locked,
        ["id", "kind", "identity", "derived_from", "produced_by"]
    );
    assert_eq!(
        p.locked_hint.as_deref(),
        Some("Frozen: derive a new entity")
    );
    // Its properties may be revised.
    let revised = lot.replace("# Notes", "# Notes\n\nKept at 4 °C.");
    v.write("Lab/lots/b1.md", &revised, None, false).unwrap();
    // A sealed entry never goes to the trash.
    let r = refusal(v.trash("Lab/entries/expression.md"));
    assert_eq!(r.code, "sealed");
    assert!(r.message.contains("moved to the trash"), "{}", r.message);
    assert!(d.path().join("Lab/entries/expression.md").exists());
    // Ox writes no hidden file, so a logbook's config and kinds change only outside it, where
    // the gate checks them before a commit and a push.
    assert!(matches!(
        v.write(".logbook/schemas/entity/lot/1.yaml", "x", None, false),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn ox_152_an_entry_is_sealed_only_without_errors() {
    let (d, v, _) = vault();
    let bli = read(&d, "Lab/entries/bli.md");
    let wrong = bli
        .replace("measure: KD", "measure: colour")
        .replace("status: draft", "status: sealed");
    let r = refusal(v.write("Lab/entries/bli.md", &wrong, None, false));
    assert_eq!(r.code, "seal");
    assert!(
        r.message
            .starts_with(&format!("{BLI} can't be sealed with an error")),
        "{}",
        r.message
    );
    assert!(r.message.contains("LB407"));
    assert_eq!(read(&d, "Lab/entries/bli.md"), bli, "left a draft");
    let sealed = bli.replace("status: draft", "status: sealed");
    v.write("Lab/entries/bli.md", &sealed, None, false).unwrap();
    assert!(
        v.lint("Lab/entries/bli.md", None)
            .unwrap()
            .protection
            .sealed
            .is_some()
    );
}

#[test]
fn ox_143_a_sealed_entry_stays_in_its_logbook() {
    let (d, v, _) = vault();
    // Within the logbook, it moves freely.
    v.rename("Lab/entries/expression.md", "Lab/archive/expression.md")
        .unwrap();
    // Out of it, it would be lost to the logbook.
    let r = refusal(v.rename("Lab/archive/expression.md", "Notes/expression.md"));
    assert_eq!(r.code, "sealed");
    assert!(r.message.contains("out of its logbook"), "{}", r.message);
    assert!(d.path().join("Lab/archive/expression.md").exists());
    // Into the nested logbook is out of this one, too.
    let r = refusal(v.rename("Lab/archive/expression.md", "Lab/Team/expression.md"));
    assert_eq!(r.code, "sealed");
    // A folder holding it is kept too.
    let r = refusal(v.rename("Lab/archive", "Archive"));
    assert_eq!(r.code, "sealed");
    // A draft may leave.
    v.rename("Lab/entries/bli.md", "Notes/bli.md").unwrap();
    write(d.path(), "Notes/plain.md", "# Plain");
    v.rename("Notes/plain.md", "Lab/plain.md").unwrap();
}

#[test]
fn ox_141_property_edits_on_records_are_written_by_the_logbook() {
    let (d, v, _) = vault();
    let set = |path: &str, key: &str, value: serde_json::Value| {
        crate::rpc::dispatch(
            &v,
            "note.set_property",
            serde_json::json!({ "path": path, "key": key, "value": value }),
        )
    };
    // A date edited in a Bases cell stays quoted, as strict YAML wants it.
    set("Lab/entries/bli.md", "date", "2026-11-21T10:00:00Z".into()).unwrap();
    let bli = read(&d, "Lab/entries/bli.md");
    assert!(bli.contains("\ndate: \"2026-11-21T10:00:00Z\"\n"), "{bli}");
    let lint = v.lint("Lab/entries/bli.md", None).unwrap();
    assert!(
        lint.diagnostics
            .iter()
            .all(|d| !matches!(d.code.as_deref(), Some("LB105" | "LB109"))),
        "neither an unquoted timestamp nor out of canonical form: {:?}",
        lint.diagnostics
    );
    // The alias button's edit on an entity: canonical, the rest as it was.
    let before = read(&d, "Lab/vhh/a1.md");
    set("Lab/vhh/a1.md", "aliases", serde_json::json!(["A7"])).unwrap();
    let after = read(&d, "Lab/vhh/a1.md");
    assert!(after.contains("aliases: [A7]\n"), "{after}");
    assert_eq!(after.replace("aliases: [A7]\n", ""), before);
    // What never changes is refused as any write is.
    let r = refusal(
        set(
            "Lab/vhh/a1.md",
            "identity",
            serde_json::json!({"chains": []}),
        )
        .map_err(|e| match e.code.as_str() {
            "LB303" => Error::Refused(Refusal {
                code: "LB303",
                message: e.message,
                data: serde_json::Value::Null,
            }),
            _ => Error::Invalid(format!("{}: {}", e.code, e.message)),
        }),
    );
    assert_eq!(r.code, "LB303");
    assert_eq!(read(&d, "Lab/vhh/a1.md"), after);
    assert!(set("Lab/entries/expression.md", "label", "x".into()).is_err());
    // An ordinary note is Ox's to write, in Obsidian's style.
    write(d.path(), "Notes/Plain.md", "---\ntitle: A\n---\nBody\n");
    set("Notes/Plain.md", "when", "2026-11-21".into()).unwrap();
    assert_eq!(
        read(&d, "Notes/Plain.md"),
        "---\ntitle: A\nwhen: 2026-11-21\n---\nBody\n"
    );
}
