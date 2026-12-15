//! Plate import in Ox (OX-165): a file of the vault, or the bytes of one, previewed, and made
//! into a draft entry with its result table, by the Logbook's own writer
//! (`ox_logbook::import`). The file itself is attached to the entry, as where its values
//! came from.

use super::Book;
use super::ops::{Written, invalid, now, with_fields};
use crate::vault::{Result, Vault};
use ox_logbook::blobs;
use ox_logbook::import::{self, Mapping, Preview, RowProblem};
use ox_logbook::make::{self, Fields};
use ox_logbook::record::{self, Parsed};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// At most this many of the table's rows go with a preview; the rest are counted.
const PREVIEW_ROWS: usize = 200;

/// A file to import, and how.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct ImportP {
    pub at: Option<String>,
    /// The entry's kind: one with a result table.
    pub kind: String,
    /// The file: a path in the vault, or its bytes (base64) and name. Never a path outside the
    /// vault, as with `logbook.attach`.
    pub path: Option<String>,
    pub data: Option<String>,
    pub name: Option<String>,
    /// Which column is what; what it leaves out is guessed from the columns' names.
    pub mapping: Mapping,
    /// Leave out the rows with problems, rather than import nothing.
    pub skip: bool,
    pub label: Option<String>,
    pub date: Option<String>,
    pub set: Map<String, Value>,
    pub fields: Vec<String>,
    /// The Markdown after the frontmatter: by default, a heading and where the values came
    /// from.
    pub body: Option<String>,
    pub user: Option<String>,
}

/// The entry an import made.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Imported {
    #[serde(flatten)]
    pub written: Written,
    /// The result table's rows, and the file's rows left out for their problems.
    pub rows: usize,
    pub left_out: Vec<usize>,
    /// The file imported, attached to the entry.
    pub source: String,
}

/// Why nothing was imported: the first problems, and how many more.
fn refusal(problems: &[&RowProblem], skip: bool) -> String {
    let shown: Vec<String> = problems.iter().take(5).map(|p| p.to_string()).collect();
    let more = problems.len().saturating_sub(shown.len());
    let rows_only = problems.iter().all(|p| p.row > 0);
    format!(
        "nothing imported: {}{}{}",
        shown.join("; "),
        if more > 0 {
            format!("; and {more} more")
        } else {
            String::new()
        },
        if rows_only && !skip {
            ". Leave out the rows with problems to import the rest"
        } else {
            ""
        }
    )
}

impl Vault {
    fn import_file(&self, p: &ImportP) -> Result<(Vec<u8>, String)> {
        use base64::Engine;
        match (&p.path, &p.data) {
            (Some(f), None) => {
                let name = f.rsplit('/').next().unwrap_or(f).to_string();
                Ok((self.read_bytes(f)?, p.name.clone().unwrap_or(name)))
            }
            (None, Some(d)) => Ok((
                base64::engine::general_purpose::STANDARD
                    .decode(d.trim())
                    .map_err(|e| invalid(format!("the file's bytes are not base64: {e}")))?,
                p.name
                    .clone()
                    .filter(|n| !n.trim().is_empty())
                    .ok_or_else(|| invalid("name the file"))?,
            )),
            _ => Err(invalid(
                "give the file: a path in the vault, or its bytes and name",
            )),
        }
    }

    /// The file read, and its preview against the logbook's records.
    fn import_read(&self, p: &ImportP) -> Result<(Book, Vec<u8>, String, Preview)> {
        let book = self.logbook_at(p.at.as_deref())?;
        if p.kind.trim().is_empty() {
            return Err(invalid("name the kind of entry to import into"));
        }
        let kind = make::find_kind(&book.lb, &p.kind).map_err(invalid)?;
        let (bytes, name) = self.import_file(p)?;
        let sheets = import::read(&name, &bytes).map_err(invalid)?;
        let preview = self.with_records(&book, |recs| {
            import::preview(&book.lb, recs, kind, &sheets, &p.mapping)
        })?;
        Ok((book, bytes, name, preview))
    }

    /// What importing the file would make, and its problems by row and column, with the
    /// mapping used (as given, the rest guessed). Writes nothing.
    pub fn logbook_import_preview(&self, p: &ImportP) -> Result<Value> {
        let (_, _, _, preview) = self.import_read(p)?;
        let kept = preview.kept(p.skip).len();
        let mut j = serde_json::to_value(&preview).map_err(|e| invalid(e.to_string()))?;
        j["table_rows"] = json!(preview.rows.len());
        j["kept"] = json!(kept);
        if let Some(rows) = j["rows"].as_array_mut() {
            rows.truncate(PREVIEW_ROWS);
        }
        Ok(j)
    }

    /// Import a file as a new draft entry: its subjects, its result table, and the file
    /// attached. Refused while it has problems, unless `skip` leaves out the rows that have
    /// them.
    pub fn logbook_import(&self, p: &ImportP) -> Result<Imported> {
        let (book, bytes, name, preview) = self.import_read(p)?;
        let blocking = preview.blocking(p.skip);
        if !blocking.is_empty() {
            return Err(invalid(refusal(&blocking, p.skip)));
        }
        let rows = preview.kept(p.skip);
        if rows.is_empty() {
            return Err(invalid("nothing imported: every row has a problem"));
        }
        let kind = make::find_kind(&book.lb, &p.kind).map_err(invalid)?;
        let table = preview.table(&rows);
        let mut set = with_fields(&p.set, &p.fields)?;
        set.insert("subjects".into(), preview.subjects_of(&rows));
        let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
        let label = p.label.clone().unwrap_or_else(|| {
            format!(
                "{} from {stem}",
                kind.title.as_deref().unwrap_or(&kind.name)
            )
        });
        let sheet = if preview.sheets.len() > 1 {
            format!(", sheet {}", preview.sheet)
        } else {
            String::new()
        };
        let mut left_out: Vec<usize> = if p.skip {
            preview
                .problems
                .iter()
                .map(|x| x.row)
                .filter(|&r| r > 0)
                .collect()
        } else {
            Vec::new()
        };
        left_out.sort_unstable();
        left_out.dedup();
        let body = format!(
            "# {label}\n\nImported from `{name}`{sheet}: {} rows of results{}.\n",
            rows.len(),
            match left_out.as_slice() {
                [] => String::new(),
                [r] => format!("; row {r} of the file left out for its problems"),
                rs => format!(
                    "; rows {} of the file left out for their problems",
                    rs.iter()
                        .map(usize::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            }
        );
        let fields = Fields {
            kind: p.kind.clone(),
            label: Some(label),
            date: p.date.clone(),
            set,
            body: Some(p.body.clone().unwrap_or(body)),
        };
        let by = self.logbook_person(p.user.as_deref(), Some(&book.vault_path("x")))?;
        let mut made = make::new_record(&book.lb, &fields, by, &now()).map_err(invalid)?;
        let table_addr = ox_logbook::hash::sha256(table.as_bytes());
        let source_addr = ox_logbook::hash::sha256(&bytes);
        for (addr, file, as_table) in [
            (&table_addr, "results.csv", true),
            (&source_addr, name.as_str(), false),
        ] {
            let Parsed::Record(rec) = record::parse(&made.path, &made.text) else {
                return Err(invalid("the new entry does not read back as a record"));
            };
            made.text =
                make::attach(&book.lb, &rec, &made.text, addr, file, as_table).map_err(invalid)?;
        }
        // The blobs first, so the index reads the table with the entry.
        let store = blobs::Store::of(&book.lb);
        for b in [table.as_bytes(), bytes.as_slice()] {
            store
                .put(b)
                .map_err(|e| invalid(format!("storing the blob: {e}")))?;
        }
        let written = self.logbook_write_made(&book, made, None)?;
        Ok(Imported {
            written: Written {
                blob: Some(table_addr),
                ..written
            },
            rows: rows.len(),
            left_out,
            source: source_addr,
        })
    }
}

#[cfg(test)]
mod tests;
