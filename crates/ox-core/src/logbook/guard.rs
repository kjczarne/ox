//! The Logbook's guard (guard.rs, OX-141 to OX-143): every write, move and trash of a
//! logbook's records, config, kind files and timestamp tokens goes through the gate, whoever
//! makes it: the editor, `ox logbook`, RPC or an agent. Records are written in canonical form;
//! a change to a sealed entry, a locked key, a used kind or a token is refused, and so is
//! sealing an entry with errors. Ordinary notes in a logbook's folder pass untouched.

use super::Book;
use crate::guard::{Guard, Protection, Refusal, Verdict};
use crate::lint::{Diagnostic, Severity};
use crate::parse::ParsedNote;
use crate::vault::Vault;
use ox_logbook::blobs::{self, Store};
use ox_logbook::gate::{self, REFUSING};
use ox_logbook::kinds::{self, RecordType};
use ox_logbook::record::{self, Parsed};
use ox_logbook::rules::{Problem, Rule};
use ox_logbook::tree::{Records, Tree};
use serde_json::{Value, json};

pub struct LogbookGuard;

/// Where timestamp tokens are kept, under a logbook's root.
const TIMESTAMPS: &str = ".logbook/timestamps/";

/// The logbook a vault path is in, and the path within it, for the files the guard covers.
pub(crate) fn place(v: &Vault, rel: &str) -> Option<(Book, String)> {
    let b = v.logbook_of(rel)?;
    let r = b.rel(rel)?.to_string();
    let covered = record::is_record_path(&r)
        || r == ox_logbook::config::FILE
        || r.starts_with(&format!("{}/", kinds::SCHEMAS))
        || r.starts_with(TIMESTAMPS);
    covered.then_some((b, r))
}

/// Ask the tables; where they can't answer, a tree that knows no other record, so what never
/// changes is still protected.
fn with_records<R>(v: &Vault, b: &Book, f: impl FnOnce(&dyn Records) -> R) -> R {
    let mut f = Some(f);
    match v.with_records(b, |r| (f.take().unwrap())(r)) {
        Ok(out) => out,
        Err(e) => {
            eprintln!("ox: {e}");
            (f.take().unwrap())(&Tree::default())
        }
    }
}

fn is_sealing_rule(r: Rule) -> bool {
    matches!(r, Rule::SealedChanged | Rule::SealedDeleted)
}

/// A refusal from the gate's problems, for "`name` can't be `done`": its code is "sealed" for a
/// sealed entry, the first refusing rule's code for the rest, and "seal" for sealing with
/// errors.
fn refusal(problems: &[Problem], name: &str, done: &str) -> Refusal {
    let refusing: Vec<&Problem> = problems
        .iter()
        .filter(|p| REFUSING.contains(&p.rule))
        .collect();
    let data = json!({ "problems": problems });
    if let Some(first) = refusing.first() {
        let code = if refusing.iter().any(|p| is_sealing_rule(p.rule)) {
            "sealed"
        } else {
            first.rule.code()
        };
        let msgs: Vec<String> = refusing
            .iter()
            .map(|p| format!("{} ({})", p.message, p.rule.code()))
            .collect();
        return Refusal {
            code,
            message: format!("{name} can't be {done}: {}", msgs.join("; ")),
            data,
        };
    }
    let errors: Vec<&Problem> = problems.iter().filter(|p| p.is_error()).collect();
    let msgs: Vec<String> = errors
        .iter()
        .take(3)
        .map(|p| format!("{} ({})", p.message, p.rule.code()))
        .collect();
    let more = match errors.len() {
        n if n > 3 => format!(", and {} more", n - 3),
        _ => String::new(),
    };
    let count = match errors.len() {
        1 => "an error".to_string(),
        n => format!("{n} errors"),
    };
    Refusal {
        code: "seal",
        message: format!(
            "{name} can't be sealed with {count}: {}{more}",
            msgs.join("; ")
        ),
        data,
    }
}

/// The note's name in a refusal.
fn named(rel: &str, text: &str) -> String {
    match record::parse(rel, text) {
        Parsed::Record(r) => r.id,
        _ => format!("\"{}\"", crate::index::link_name(rel)),
    }
}

/// A problem as a diagnostic in the editor, under the key its pointer names.
pub fn diagnostic(p: &Problem) -> Diagnostic {
    let line = p.line.unwrap_or(0) as u32;
    let col = p.column.unwrap_or(0) as u32;
    let key = p
        .pointer
        .as_deref()
        .and_then(|ptr| ptr.trim_start_matches('/').split('/').next())
        .filter(|k| !k.is_empty())
        .map(str::to_string);
    Diagnostic {
        line,
        col,
        end_line: line,
        end_col: col + 1,
        severity: if p.is_error() {
            Severity::Error
        } else {
            Severity::Warning
        },
        message: p.message.clone(),
        source: "logbook",
        key,
        code: Some(p.rule.code().to_string()),
    }
}

impl Guard for LogbookGuard {
    fn covers(&self, v: &Vault, rel: &str) -> bool {
        place(v, rel).is_some()
    }

    fn check_write(&self, v: &Vault, rel: &str, old: Option<&str>, new: &str) -> Verdict {
        let Some((b, r)) = place(v, rel) else {
            return Verdict::default();
        };
        let out = with_records(v, &b, |recs| gate::check_save(&b.lb, recs, &r, old, new));
        if out.refused {
            let name = old.map_or_else(|| named(&r, new), |o| named(&r, o));
            return Verdict {
                refused: Some(refusal(&out.problems, &name, "saved")),
                text: None,
            };
        }
        Verdict {
            refused: None,
            text: out.text,
        }
    }

    fn check_delete(&self, v: &Vault, rel: &str, old: &str) -> Option<Refusal> {
        let (b, r) = place(v, rel)?;
        let out = with_records(v, &b, |recs| gate::check_delete(&b.lb, recs, &r, old));
        out.refused
            .then(|| refusal(&out.problems, &named(&r, old), "moved to the trash"))
    }

    fn check_move(&self, v: &Vault, from: &str, to: &str, old: &str) -> Option<Refusal> {
        let (b, r) = place(v, from)?;
        if v.logbook_of(to).is_some_and(|t| t.dir == b.dir) {
            return None;
        }
        // Out of its logbook: to the logbook, a delete.
        let out = with_records(v, &b, |recs| gate::check_delete(&b.lb, recs, &r, old));
        out.refused.then(|| {
            refusal(
                &out.problems,
                &named(&r, old),
                "moved out of its logbook, which would lose it",
            )
        })
    }

    fn problems(&self, v: &Vault, rel: &str, text: &str) -> Vec<Diagnostic> {
        let Some((b, r)) = place(v, rel) else {
            return Vec::new();
        };
        let problems = match record::parse(&r, text) {
            Parsed::Record(rec) => with_records(v, &b, |recs| {
                let mut p = gate::check_record(&b.lb, recs, &rec);
                p.extend(blobs::check_entry(
                    &b.lb,
                    &Store::of(&b.lb),
                    &rec,
                    false,
                    ox_logbook::rules::Severity::Warning,
                ));
                p
            }),
            Parsed::Broken { problem, .. } => vec![problem],
            Parsed::NotRecord => Vec::new(),
        };
        problems.iter().map(diagnostic).collect()
    }

    fn owns_frontmatter(&self, v: &Vault, rel: &str, text: &str) -> bool {
        place(v, rel).is_some_and(|(_, r)| {
            matches!(
                record::parse(&r, text),
                Parsed::Record(_) | Parsed::Broken { .. }
            )
        })
    }

    fn set_property(
        &self,
        v: &Vault,
        rel: &str,
        text: &str,
        key: &str,
        value: Option<&serde_json::Value>,
    ) -> Option<Result<String, String>> {
        let (b, r) = place(v, rel)?;
        // A record whose frontmatter can't be read is left to Ox's writer, as a draft is free
        // to be fixed.
        let Parsed::Record(rec) = record::parse(&r, text) else {
            return None;
        };
        Some(ox_logbook::make::set_property(
            &b.lb,
            &rec,
            text,
            key,
            value.cloned(),
        ))
    }

    fn protection(&self, v: &Vault, rel: &str, text: &str) -> Protection {
        let Some((b, r)) = place(v, rel) else {
            return Protection::default();
        };
        let Parsed::Record(rec) = record::parse(&r, text) else {
            return Protection::default();
        };
        let Ok(kind) = b.lb.kinds.resolve(&rec.kind) else {
            return Protection::default();
        };
        match kind.record_type {
            RecordType::Entry if rec.is_sealed() => Protection {
                sealed: Some(format!(
                    "Sealed: {} never changes. To correct it, record an entry that supersedes it.",
                    rec.id
                )),
                ..Default::default()
            },
            RecordType::Entry => Protection::default(),
            RecordType::Entity => Protection {
                sealed: None,
                locked: kind.locked_keys().iter().map(|k| k.to_string()).collect(),
                locked_hint: Some("Frozen: derive a new entity".into()),
            },
        }
    }

    fn sealed(&self, v: &Vault, rel: &str, note: &ParsedNote) -> Option<&'static str> {
        place(v, rel)?;
        let fm = note.frontmatter.as_ref()?;
        let status = fm.get("status").and_then(Value::as_str)?;
        (status == "sealed" && fm.get("id").is_some() && fm.get("kind").is_some())
            .then_some("entry")
    }
}

#[cfg(test)]
mod tests;
