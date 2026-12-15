//! Checks on save (OX-141), sealed notes and locked keys (OX-142), and the rules for renames,
//! moves and trashing (OX-143).
//!
//! A core module that owns some files registers a [`Guard`] with the vault
//! (`Vault::add_guard`). Every write goes through `Vault::commit`, which asks the guards that
//! cover the file: a guard can refuse the write, or give the text to write instead, as a
//! formatter does. Its problems join the note's lint, and its protection tells the editor what is
//! read-only. Renames, moves and trashing are refused when they would change a link in a note a
//! guard calls sealed. Only logbooks register a guard for now (proposal 15); guards are not part
//! of the plugin API.

use crate::lint::Diagnostic;
use crate::parse::ParsedNote;
use crate::vault::Vault;
use serde::Serialize;
use serde_json::Value;

/// Why a write, rename, move or trash was refused.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Refusal {
    /// "sealed" for the rules on sealed notes; otherwise the guard's own.
    pub code: &'static str,
    pub message: String,
    /// What the editor may offer: for a refused rename, `{"alias": "the new name"}`.
    pub data: Value,
}

/// A guard's answer to a write.
#[derive(Debug, Default)]
pub struct Verdict {
    pub refused: Option<Refusal>,
    /// The text to write instead (a formatter's), when it differs.
    pub text: Option<String>,
}

/// What the editor protects in a note.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Protection {
    /// The note is read-only: why, for the line under its title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sealed: Option<String>,
    /// Frontmatter keys that may not change.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub locked: Vec<String>,
    /// Shown on a locked key ("Frozen: derive a new entity").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked_hint: Option<String>,
}

pub trait Guard: Send + Sync {
    /// Whether `rel` is one of the guard's files. Cheap: by its path.
    fn covers(&self, v: &Vault, rel: &str) -> bool;
    /// A write of `new` over `old` (None: a new file).
    fn check_write(&self, v: &Vault, rel: &str, old: Option<&str>, new: &str) -> Verdict;
    /// Moving `rel`, whose text is `old`, to the trash.
    fn check_delete(&self, v: &Vault, rel: &str, old: &str) -> Option<Refusal>;
    /// Moving `from`, whose text is `old`, to `to`, when the move rewrites no link the guard
    /// cares about: a logbook refuses to let a sealed entry leave it.
    fn check_move(&self, _v: &Vault, _from: &str, _to: &str, _old: &str) -> Option<Refusal> {
        None
    }
    /// Problems to show with the note's lint, each with its code.
    fn problems(&self, v: &Vault, rel: &str, text: &str) -> Vec<Diagnostic>;
    /// Whether the guard checks the note's frontmatter against schemas of its own, so Ox's
    /// (`.ox/schemas`) do not apply: a logbook's records follow its kinds.
    fn owns_frontmatter(&self, _v: &Vault, _rel: &str, _text: &str) -> bool {
        false
    }
    /// The note with one frontmatter property set (`None`: removed), by the guard's own writer,
    /// for a note whose frontmatter it owns: Ox's property edits (a Bases cell, an alias added)
    /// then write as the guard writes. `None` leaves the edit to Ox's writer.
    fn set_property(
        &self,
        _v: &Vault,
        _rel: &str,
        _text: &str,
        _key: &str,
        _value: Option<&Value>,
    ) -> Option<Result<String, String>> {
        None
    }
    /// What the editor should protect.
    fn protection(&self, v: &Vault, rel: &str, text: &str) -> Protection;
    /// Whether the indexed note is sealed, for the rules on renames: the word for such a note
    /// ("entry").
    fn sealed(&self, v: &Vault, rel: &str, note: &ParsedNote) -> Option<&'static str>;
}

/// How a note is named in a refusal: its ID when it has one, else its link name.
pub(crate) fn display_name(v: &Vault, path: &str) -> String {
    v.index()
        .id_of(path)
        .unwrap_or_else(|| crate::index::link_name(path).to_string())
}

/// "a sealed entry, EXP-01J… (and 2 more)": the first of `sources` and how many others.
pub(crate) fn sealed_list(v: &Vault, noun: &str, sources: &[String]) -> String {
    let first = sources
        .first()
        .map(|p| display_name(v, p))
        .unwrap_or_default();
    match sources.len() {
        0 | 1 => format!("a sealed {noun}, {first}"),
        n => format!("a sealed {noun}, {first} (and {} more)", n - 1),
    }
}

#[cfg(test)]
mod tests;
