//! The guards' rules, with a guard of the tests' own for `records/`: a record is sealed by
//! `status: sealed`, `id` and `source` are locked, and the formatter ends every record with a
//! newline. The logbook's guard (logbook.rs) is tested on top of these.

use super::*;
use crate::lint::Severity;
use crate::vault::Error;
use std::sync::Arc;

struct Records;

fn fm(text: &str) -> serde_json::Value {
    crate::parse::parse_markdown(text)
        .frontmatter
        .unwrap_or_default()
}

fn is_sealed(text: &str) -> bool {
    fm(text).get("status").and_then(|s| s.as_str()) == Some("sealed")
}

impl Guard for Records {
    fn covers(&self, _v: &Vault, rel: &str) -> bool {
        rel.starts_with("records/") && rel.ends_with(".md")
    }
    fn check_write(&self, _v: &Vault, _rel: &str, old: Option<&str>, new: &str) -> Verdict {
        let refuse = |code, message: &str| Verdict {
            refused: Some(Refusal {
                code,
                message: message.to_string(),
                data: Value::Null,
            }),
            text: None,
        };
        if let Some(old) = old {
            if is_sealed(old) && old != new {
                return refuse("sealed", "the record is sealed");
            }
            for key in ["id", "source"] {
                if fm(old).get(key) != fm(new).get(key) {
                    return refuse("locked", &format!("its key `{key}` is locked"));
                }
            }
        }
        Verdict {
            refused: None,
            text: (!new.ends_with('\n')).then(|| format!("{new}\n")),
        }
    }
    fn check_delete(&self, _v: &Vault, _rel: &str, old: &str) -> Option<Refusal> {
        is_sealed(old).then(|| Refusal {
            code: "sealed",
            message: "a sealed record stays".into(),
            data: Value::Null,
        })
    }
    fn problems(&self, _v: &Vault, _rel: &str, text: &str) -> Vec<Diagnostic> {
        if fm(text).get("id").is_some() {
            return vec![];
        }
        vec![Diagnostic {
            line: 0,
            col: 0,
            end_line: 0,
            end_col: 3,
            severity: Severity::Error,
            message: "a record has an id".into(),
            source: "records",
            key: Some("id".into()),
            code: Some("T001".into()),
        }]
    }
    fn protection(&self, _v: &Vault, _rel: &str, text: &str) -> Protection {
        Protection {
            sealed: is_sealed(text).then(|| "Sealed on 2026-11-20".to_string()),
            locked: vec!["id".into(), "source".into()],
            locked_hint: Some("Frozen".into()),
        }
    }
    fn sealed(&self, _v: &Vault, _rel: &str, note: &ParsedNote) -> Option<&'static str> {
        let s = note.frontmatter.as_ref()?.get("status")?.as_str()?;
        (s == "sealed").then_some("entry")
    }
}

fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, Arc<Vault>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".ox")).unwrap();
    std::fs::write(
        dir.path().join(".ox/config.toml"),
        "[links]\nid_key = \"id\"\nproperty_keys = [\"subjects\"]\n",
    )
    .unwrap();
    for (p, t) in files {
        let abs = dir.path().join(p);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(abs, t).unwrap();
    }
    let v = Vault::open(dir.path()).unwrap();
    v.add_guard(Arc::new(Records));
    (dir, v)
}

fn sealed(id: &str, body: &str) -> String {
    format!("---\nid: {id}\nstatus: sealed\n---\n{body}\n")
}

fn refusal(r: Result<impl std::fmt::Debug, Error>) -> Refusal {
    match r {
        Err(Error::Refused(r)) => r,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn ox_141_checks_on_save_refuse_format_and_report() {
    let (d, v) = vault(&[("Notes/plain.md", "# Plain")]);
    // A record is formatted, and the editor is given the text written.
    let w = v
        .write("records/r1.md", "---\nid: R-1\n---\nDraft", None, false)
        .unwrap();
    assert_eq!(w.content.as_deref(), Some("---\nid: R-1\n---\nDraft\n"));
    assert_eq!(
        std::fs::read_to_string(d.path().join("records/r1.md")).unwrap(),
        "---\nid: R-1\n---\nDraft\n"
    );
    // Already in form: nothing to give back.
    let w = v
        .write("records/r1.md", "---\nid: R-1\n---\nDraft 2\n", None, false)
        .unwrap();
    assert_eq!(w.content, None);
    // An ordinary note is never touched.
    let w = v
        .write("Notes/plain.md", "# Plain, edited", None, false)
        .unwrap();
    assert_eq!(w.content, None);
    assert_eq!(
        std::fs::read_to_string(d.path().join("Notes/plain.md")).unwrap(),
        "# Plain, edited"
    );
    // A refused write changes nothing.
    let r = refusal(v.write("records/r1.md", "---\nid: R-2\n---\nDraft 2\n", None, false));
    assert_eq!(
        (r.code, r.message.as_str()),
        ("locked", "its key `id` is locked")
    );
    assert!(
        std::fs::read_to_string(d.path().join("records/r1.md"))
            .unwrap()
            .contains("R-1")
    );
    // Problems join the note's lint, with their codes; so does what the editor protects.
    v.write("records/r2.md", "---\nstatus: draft\n---\n", None, false)
        .unwrap();
    let l = v.lint("records/r2.md", None).unwrap();
    assert_eq!(l.diagnostics.len(), 1);
    assert_eq!(l.diagnostics[0].code.as_deref(), Some("T001"));
    assert_eq!(l.protection.locked, ["id", "source"]);
    assert_eq!(l.protection.sealed, None);
    let all = v.lint_all();
    assert!(
        all.iter()
            .any(|(p, d)| p == "records/r2.md" && d[0].code.as_deref() == Some("T001"))
    );
    assert!(
        v.lint("Notes/plain.md", None)
            .unwrap()
            .protection
            .locked
            .is_empty()
    );
    // The RPC error carries the code.
    let e: crate::rpc::RpcError = Error::Refused(r).into();
    assert_eq!(e.code, "locked");
}

#[test]
fn ox_142_a_sealed_note_is_read_only_for_every_writer() {
    let (_d, v) = vault(&[("records/e1.md", &sealed("EXP-1", "Measured."))]);
    let l = v.lint("records/e1.md", None).unwrap();
    assert_eq!(l.protection.sealed.as_deref(), Some("Sealed on 2026-11-20"));
    let r = refusal(v.write("records/e1.md", &sealed("EXP-1", "Changed."), None, false));
    assert_eq!(r.code, "sealed");
    // Property writes and agents go through the same write.
    let r = v.read("records/e1.md").unwrap();
    assert!(
        v.write("records/e1.md", &r.content, Some(&r.hash), false)
            .is_ok(),
        "the same bytes"
    );
    assert_eq!(refusal(v.trash("records/e1.md")).code, "sealed");
}

#[test]
fn ox_143_renames_and_trashing_that_would_change_a_sealed_link_are_refused() {
    let (d, v) = vault(&[
        ("Plate reader protocol.md", "# Plate reader\n"),
        ("Supplier.md", "# Supplier\n"),
        ("samples/s1.md", "---\nid: SMP-1\n---\n# Sample one\n"),
        (
            "records/e1.md",
            &sealed("EXP-1", "[[Plate reader protocol]], [[SMP-1]] and [[e2]]."),
        ),
        (
            "records/e2.md",
            &sealed("EXP-2", "With the [[Plate reader protocol]]."),
        ),
        (
            "records/e3.md",
            &sealed("EXP-3", "Again the [[Plate reader protocol]]."),
        ),
        (
            "records/d1.md",
            "---\nid: DRF-1\nstatus: draft\nsource: \"[[Supplier]]\"\n---\n",
        ),
    ]);
    let before = |p: &str| std::fs::read_to_string(d.path().join(p)).unwrap();
    let e1 = before("records/e1.md");
    // A rename: the link by name would change. Nothing moves; the name can be an alias.
    let r = refusal(v.rename("Plate reader protocol.md", "Plate reader v2.md"));
    assert_eq!(r.code, "sealed");
    assert_eq!(
        r.message,
        "\"Plate reader protocol\" can't be renamed: it is linked to in a sealed entry, EXP-1 (and 2 more). To give it another name, add the name to its aliases."
    );
    assert_eq!(r.data["alias"], "Plate reader v2");
    assert!(d.path().join("Plate reader protocol.md").exists());
    // Trashing: the link would point at nothing.
    let r = refusal(v.trash("Plate reader protocol.md"));
    assert!(r.message.starts_with("\"Plate reader protocol\" can't be moved to the trash: it is linked to in a sealed entry, EXP-1 (and 2 more). Move it"), "{}", r.message);
    // A move keeps the name: the links still find it, and nothing in the entries changes.
    v.rename(
        "Plate reader protocol.md",
        "protocols/Plate reader protocol.md",
    )
    .unwrap();
    v.rename("protocols", "methods").unwrap();
    // A link by ID never changes, so it never stands in the way of a rename...
    v.rename("samples/s1.md", "samples/sample one.md").unwrap();
    // ...but the note it names may not go to the trash.
    assert!(
        refusal(v.trash("samples/sample one.md"))
            .message
            .contains("EXP-1")
    );
    // A sealed entry is renamed only when no other sealed entry links to it by name, and then
    // with no alias to offer, since it is sealed itself.
    let r = refusal(v.rename("records/e2.md", "records/e2-renamed.md"));
    assert!(r.data.get("alias").is_none());
    v.rename("records/e3.md", "records/2026/e3-renamed.md")
        .unwrap();
    v.rename("records/e1.md", "records/2026/e1.md").unwrap();
    assert_eq!(before("records/2026/e1.md"), e1, "moved byte for byte");
    // A guard's own rule on the rewritten text: the draft's `source` is locked.
    let r = refusal(v.rename("Supplier.md", "Vendor.md"));
    assert_eq!(r.code, "locked");
    assert_eq!(
        r.message,
        "\"Supplier\" can't be renamed: its key `source` is locked"
    );
    // A folder holding a linked file, as a whole: trashing it is refused too.
    assert!(
        refusal(v.trash("methods")).message.starts_with(
            "\"methods\" can't be moved to the trash: \"Plate reader protocol\" in it"
        )
    );
}

#[test]
fn ox_143_a_move_is_refused_when_a_nearer_file_would_take_the_link() {
    let (_d, v) = vault(&[
        ("Protocol.md", "# The one linked\n"),
        ("archive/Protocol.md", "# An older one\n"),
        ("records/e1.md", &sealed("EXP-1", "See [[Protocol]].")),
    ]);
    let r = refusal(v.rename("Protocol.md", "deep/down/below/Protocol.md"));
    assert_eq!(
        r.message,
        "\"Protocol\" can't be moved there: it is linked to by name in a sealed entry, EXP-1, and the link would then find \"archive/Protocol.md\" instead."
    );
    assert!(r.data.get("alias").is_none(), "a move keeps the name");
}
