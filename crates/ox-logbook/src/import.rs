//! Plate import (OX-165, Hydrox's FR-13): an instrument's export, as CSV or a spreadsheet, made
//! into one entry and its result table.
//!
//! The file's columns are mapped to the entry kind's subjects, measures and result-row columns,
//! guessed from their names where the caller gives none. Each subject is an entity of the
//! logbook, named in its cell by ID or by label. Each problem is named by the file's row and
//! column before anything is written ([`preview`]). Each measured cell then becomes one row of
//! the result table: a subject, a measure, a value and its unit, with the row's other mapped
//! columns ([`Preview::table`]).
//!
//! Spreadsheets (XLSX, XLS, ODS) are read with the `xlsx` feature, so `ox-gate` stays small.

use crate::Logbook;
use crate::blobs;
use crate::gate;
use crate::id;
use crate::kinds::{Kind, RecordType, ValueType};
use crate::tree::{Records, Row};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A sheet of a file: its rows, each with its number as a spreadsheet shows it (from 1), and
/// its cells as text.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<(usize, Vec<String>)>,
    /// Numbers are written `4,2` (a file separated by semicolons).
    pub decimal_comma: bool,
}

/// The file's sheets: one for text (separated by commas, semicolons or tabs), and each
/// worksheet of a spreadsheet.
pub fn read(name: &str, bytes: &[u8]) -> Result<Vec<Sheet>, String> {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    if matches!(ext.as_str(), "xlsx" | "xlsm" | "xlsb" | "xls" | "ods") {
        return read_workbook(name, bytes);
    }
    read_text(name, bytes, &ext).map(|s| vec![s])
}

fn stem(name: &str) -> String {
    let base = name.rsplit('/').next().unwrap_or(name);
    base.rsplit_once('.').map_or(base, |(s, _)| s).to_string()
}

fn read_text(name: &str, bytes: &[u8], ext: &str) -> Result<Sheet, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| {
        format!("{name} is not UTF-8 text: save it as CSV in UTF-8, or as a spreadsheet")
    })?;
    let delimiter = if ext == "tsv" { b'\t' } else { delimiter(text) };
    let mut r = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    // Each record's line, as a spreadsheet numbers its rows: the reader places a record after
    // blank lines at the first of them, so its line is counted from where its text starts.
    let (mut seen, mut line) = (0usize, 1usize);
    for rec in r.records() {
        let rec = rec.map_err(|e| format!("{name}: {e}"))?;
        let at = rec.position().map_or(seen, |p| p.byte() as usize).max(seen);
        let rest = &text[at.min(text.len())..];
        let start = at + rest.len() - rest.trim_start_matches(['\r', '\n']).len();
        line += text[seen..start].matches('\n').count();
        seen = start;
        rows.push((line, rec.iter().map(|c| c.trim().to_string()).collect()));
    }
    Ok(Sheet {
        name: stem(name),
        rows,
        decimal_comma: delimiter == b';',
    })
}

/// The separator of a text export: the one of `,`, `;` and tab its first lines use most.
fn delimiter(text: &str) -> u8 {
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(20)
        .collect();
    let count = |d: u8| -> usize {
        lines
            .iter()
            .map(|l| l.bytes().filter(|&b| b == d).count())
            .sum()
    };
    let mut best = (b',', count(b','));
    for d in *b";\t" {
        let c = count(d);
        if c > best.1 {
            best = (d, c);
        }
    }
    best.0
}

#[cfg(feature = "xlsx")]
fn read_workbook(name: &str, bytes: &[u8]) -> Result<Vec<Sheet>, String> {
    use calamine::Reader;
    let mut wb = calamine::open_workbook_auto_from_rs(std::io::Cursor::new(bytes.to_vec()))
        .map_err(|e| format!("{name} is not a spreadsheet the Logbook reads: {e}"))?;
    let mut out = Vec::new();
    for sheet in wb.sheet_names() {
        let range = wb
            .worksheet_range(&sheet)
            .map_err(|e| format!("{name}, sheet {sheet}: {e}"))?;
        let (r0, c0) = range.start().unwrap_or((0, 0));
        let rows = range
            .rows()
            .enumerate()
            .map(|(i, row)| {
                let mut cells = vec![String::new(); c0 as usize];
                cells.extend(row.iter().map(cell_text));
                // A range is as wide as its widest row: the others end in empty cells.
                while cells.last().is_some_and(String::is_empty) {
                    cells.pop();
                }
                (r0 as usize + i + 1, cells)
            })
            .collect();
        out.push(Sheet {
            name: sheet,
            rows,
            decimal_comma: false,
        });
    }
    Ok(out)
}

#[cfg(not(feature = "xlsx"))]
fn read_workbook(name: &str, _: &[u8]) -> Result<Vec<Sheet>, String> {
    Err(format!(
        "{name}: this build reads CSV only; save the sheet as CSV, or import it in Ox"
    ))
}

/// A spreadsheet's cell as text, as the sheet shows it: whole numbers without a decimal point,
/// dates as RFC 3339.
#[cfg(feature = "xlsx")]
fn cell_text(d: &calamine::Data) -> String {
    use calamine::Data;
    match d {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => float_text(*f),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(t) if t.is_datetime() => {
            let (y, mo, d, h, mi, s, _) = t.to_ymd_hms_milli();
            if (h, mi, s) == (0, 0, 0) {
                format!("{y:04}-{mo:02}-{d:02}")
            } else {
                format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}")
            }
        }
        Data::DateTime(t) => float_text(t.as_f64()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => e.to_string(),
    }
}

#[cfg(feature = "xlsx")]
fn float_text(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        format!("{f}")
    }
}

/// Which column of the file is what. A column a caller leaves out is guessed from its name
/// ([`preview`]), unless it is in `ignore`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Mapping {
    /// The sheet of a spreadsheet: the first with a table when not given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    /// The header's row, as the sheet numbers it: found when not given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<usize>,
    /// The column naming each row's subject, by ID or label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// The role of every subject; the kind's first role when not given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// A column giving each row's role instead (`sample`, `control`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_column: Option<String>,
    /// Measures of the kind, each with its column.
    pub measures: BTreeMap<String, String>,
    /// More columns of the kind's result row (`well`), each with its column.
    pub columns: BTreeMap<String, String>,
    /// Columns not to guess a use for.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ignore: Vec<String>,
}

impl Mapping {
    fn uses(&self, col: &str) -> bool {
        self.subject.as_deref() == Some(col)
            || self.role_column.as_deref() == Some(col)
            || self.measures.values().any(|c| c == col)
            || self.columns.values().any(|c| c == col)
            || self.ignore.iter().any(|c| c == col)
    }

    /// The columns it names, each with what it is (for checking they are there).
    fn named(&self) -> Vec<(String, &str)> {
        let mut out = Vec::new();
        if let Some(s) = &self.subject {
            out.push(("the subject".to_string(), s.as_str()));
        }
        if let Some(r) = &self.role_column {
            out.push(("the role".to_string(), r.as_str()));
        }
        for (m, c) in &self.measures {
            out.push((format!("`{m}`"), c.as_str()));
        }
        for (k, c) in &self.columns {
            out.push((format!("`{k}`"), c.as_str()));
        }
        out
    }
}

/// The result row's columns that hold a result itself, rather than more about it.
const RESULT_KEYS: [&str; 5] = ["subject", "measure", "value", "unit", "qualifier"];

/// Column names taken for the subject, in this order, before the kinds of subject.
const SUBJECT_NAMES: [&str; 6] = ["subject", "sample", "sampleid", "samplename", "id", "name"];

fn alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A column's name, and the unit it gives at its end in brackets: `KD (nM)`, `Conc [µg/mL]`.
fn split_unit(header: &str) -> (&str, Option<&str>) {
    let h = header.trim();
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some(inner) = h.strip_suffix(close)
            && let Some(i) = inner.rfind(open)
        {
            return (inner[..i].trim(), Some(inner[i + open.len_utf8()..].trim()));
        }
    }
    (h, None)
}

fn unit_in(header: &str) -> Option<&str> {
    split_unit(header).1
}

/// Whether a column's name names `key`: compared in letters and digits, with or without the
/// unit at its end.
fn names(header: &str, key: &str) -> bool {
    let k = alnum(key);
    !k.is_empty() && (alnum(split_unit(header).0) == k || alnum(header) == k)
}

/// The kind's result row, in its shape: one row a measure (`subject`, `measure`, `value`), or
/// one row a row of the file.
fn long(kind: &Kind) -> bool {
    kind.row_columns().is_some_and(|(cols, _)| {
        cols.iter().any(|c| c == "measure") && cols.iter().any(|c| c == "value")
    })
}

/// The row's other columns: those of the result row that are not the result itself.
fn extra_keys(kind: &Kind) -> Vec<String> {
    let Some((cols, _)) = kind.row_columns() else {
        return Vec::new();
    };
    let skip: &[&str] = if long(kind) {
        &RESULT_KEYS
    } else {
        &["subject"]
    };
    cols.into_iter()
        .filter(|c| !skip.contains(&c.as_str()))
        .collect()
}

/// `given`, with what it leaves out guessed from the header's names.
fn guess(kind: &Kind, header: &[String], given: &Mapping) -> Mapping {
    let mut m = given.clone();
    let cols: Vec<&String> = header.iter().filter(|h| !h.is_empty()).collect();
    let free = |m: &Mapping, wanted: &dyn Fn(&str) -> bool| -> Option<String> {
        cols.iter()
            .find(|h| !m.uses(h) && wanted(h))
            .map(|h| (*h).clone())
    };
    if m.subject.is_none() {
        let wanted: Vec<String> = SUBJECT_NAMES
            .iter()
            .map(|s| s.to_string())
            .chain(kind.subjects.kinds.iter().map(|k| alnum(k)))
            .collect();
        m.subject = wanted.iter().find_map(|w| free(&m, &|h: &str| names(h, w)));
    }
    if m.role_column.is_none() && m.role.is_none() && !kind.subjects.roles.is_empty() {
        m.role_column = free(&m, &|h: &str| names(h, "role"));
    }
    if long(kind) {
        for name in kind.measures.keys() {
            if !m.measures.contains_key(name)
                && let Some(c) = free(&m, &|h: &str| names(h, name))
            {
                m.measures.insert(name.clone(), c);
            }
        }
    }
    for key in extra_keys(kind) {
        if !m.columns.contains_key(&key)
            && let Some(c) = free(&m, &|h: &str| names(h, &key))
        {
            m.columns.insert(key, c);
        }
    }
    m
}

/// Where the table starts: the row (of the first 30) whose names the mapping finds most of,
/// after any lines an instrument writes above its table.
fn find_header(kind: &Kind, sheet: &Sheet, given: &Mapping) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None;
    for (i, (_, cells)) in sheet.rows.iter().enumerate().take(30) {
        if cells.iter().filter(|c| !c.is_empty()).count() < 2 {
            continue;
        }
        let g = guess(kind, cells, given);
        let has = |c: &String| cells.contains(c);
        let score = 2 * usize::from(g.subject.as_ref().is_some_and(has))
            + g.measures.values().filter(|c| has(c)).count()
            + g.columns.values().filter(|c| has(c)).count();
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, i));
        }
    }
    best.map(|(_, i)| i)
}

/// What a mapped column can be, for a wizard: `subject`, `role`, `measure:KD`, `column:well`.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Target {
    pub value: String,
    pub label: String,
}

/// A problem with the file: at a row of it (0: the mapping or the file as a whole), and in a
/// column, or the whole row.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RowProblem {
    pub row: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<String>,
    /// It is about the row's subject or another of its columns, so none of the row is taken.
    pub whole_row: bool,
    pub message: String,
}

impl std::fmt::Display for RowProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.row, &self.column) {
            (0, _) => write!(f, "{}", self.message),
            (r, Some(c)) => write!(f, "row {r}, {c}: {}", self.message),
            (r, None) => write!(f, "row {r}: {}", self.message),
        }
    }
}

/// A subject the file names: the entity, its role, and how many of the table's rows are
/// about it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Subject {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    pub rows: usize,
}

/// A row of the result table, with the file's row and column it comes from.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Normal {
    pub row: usize,
    pub column: String,
    #[serde(skip)]
    pub role: Option<String>,
    pub values: Map<String, Value>,
}

/// What the file would be imported as, and what is wrong with it.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Preview {
    pub kind: String,
    pub sheets: Vec<String>,
    pub sheet: String,
    /// The header's row, as the sheet numbers it.
    pub header: usize,
    pub columns: Vec<String>,
    /// Each column's first values below the header (up to three), to tell columns apart.
    pub samples: Vec<Vec<String>>,
    /// The mapping used: as given, with what it left out guessed.
    pub mapping: Mapping,
    pub targets: Vec<Target>,
    pub roles: Vec<String>,
    pub subjects: Vec<Subject>,
    pub rows: Vec<Normal>,
    /// The rows of the file read after the header, and those of them with nothing to take.
    pub read: usize,
    pub empty: usize,
    pub problems: Vec<RowProblem>,
    /// What is worth a look but stops nothing: a unit in a column's name unlike the measure's.
    pub notes: Vec<String>,
}

impl Preview {
    /// The problems that stop an import: all of them, or with `skip`, those about the mapping
    /// or the file as a whole (its rows with problems are then left out).
    pub fn blocking(&self, skip: bool) -> Vec<&RowProblem> {
        self.problems
            .iter()
            .filter(|p| !skip || p.row == 0)
            .collect()
    }

    /// The table's rows: with `skip`, without those that have a problem.
    pub fn kept(&self, skip: bool) -> Vec<&Normal> {
        let bad: HashSet<(usize, Option<&str>)> = self
            .problems
            .iter()
            .map(|p| {
                (
                    p.row,
                    if p.whole_row {
                        None
                    } else {
                        p.column.as_deref()
                    },
                )
            })
            .collect();
        self.rows
            .iter()
            .filter(|n| {
                !skip
                    || !(bad.contains(&(n.row, None))
                        || bad.contains(&(n.row, Some(n.column.as_str()))))
            })
            .collect()
    }

    /// The entry's `subjects`: each subject of the rows kept, with its role, in the order
    /// the file names them.
    pub fn subjects_of(&self, rows: &[&Normal]) -> Value {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for n in rows {
            let Some(s) = n.values.get("subject").and_then(Value::as_str) else {
                continue;
            };
            if seen.insert((s.to_string(), n.role.clone())) {
                let mut m = Map::new();
                m.insert("ref".into(), Value::String(s.to_string()));
                if let Some(r) = &n.role {
                    m.insert("role".into(), Value::String(r.clone()));
                }
                out.push(Value::Object(m));
            }
        }
        Value::Array(out)
    }

    /// The result table, as CSV: the result's own columns first, then the others in the order
    /// the kind's row gives them.
    pub fn table(&self, rows: &[&Normal]) -> String {
        let mut cols: Vec<String> = Vec::new();
        for key in RESULT_KEYS {
            if rows.iter().any(|n| n.values.contains_key(key)) {
                cols.push(key.to_string());
            }
        }
        let mut others: Vec<String> = rows
            .iter()
            .flat_map(|n| n.values.keys())
            .filter(|k| !RESULT_KEYS.contains(&k.as_str()))
            .cloned()
            .collect();
        others.sort();
        others.dedup();
        cols.extend(others);
        let mut w = csv::Writer::from_writer(Vec::new());
        // Writing to memory does not fail.
        let _ = w.write_record(&cols);
        for n in rows {
            let cells: Vec<String> = cols
                .iter()
                .map(|c| match n.values.get(c) {
                    None | Some(Value::Null) => String::new(),
                    Some(Value::String(s)) => s.clone(),
                    Some(v) => v.to_string(),
                })
                .collect();
            let _ = w.write_record(&cells);
        }
        String::from_utf8(w.into_inner().unwrap_or_default()).unwrap_or_default()
    }
}

/// A number as written in a cell: `4.2`, `-1e-3`, or with `decimal_comma`, `4,2`.
fn number(text: &str, decimal_comma: bool) -> Option<Value> {
    let t = text.trim();
    let t = if decimal_comma && t.matches(',').count() == 1 && !t.contains('.') {
        t.replace(',', ".")
    } else {
        t.to_string()
    };
    match blobs::cell(&t, Some(&vec!["number".to_string()])) {
        v @ Value::Number(_) => Some(v),
        _ => None,
    }
}

/// A measured cell: its qualifier, if it starts with one (`<0.1`), and the rest.
fn qualified(text: &str) -> (&'static str, &str) {
    for (written, q) in [
        ("<=", "<="),
        (">=", ">="),
        ("≤", "<="),
        ("≥", ">="),
        ("<", "<"),
        (">", ">"),
        ("~", "~"),
        ("=", "="),
    ] {
        if let Some(rest) = text.strip_prefix(written) {
            return (q, rest.trim());
        }
    }
    ("=", text)
}

/// The entities a subject's cell may name, and finding one by ID or label.
struct Entities<'a> {
    lb: &'a Logbook,
    records: &'a dyn Records,
    kinds: Vec<String>,
    by_label: Option<HashMap<String, Vec<Row>>>,
    found: HashMap<String, Result<Row, String>>,
}

impl Entities<'_> {
    fn allowed(&self) -> String {
        if self.kinds.is_empty() {
            "entity".into()
        } else {
            self.kinds.join(", ")
        }
    }

    fn is_entity(&self, r: &Row) -> bool {
        self.lb
            .kinds
            .resolve(&r.kind)
            .is_ok_and(|k| k.record_type == RecordType::Entity)
    }

    fn labels(&mut self) -> &HashMap<String, Vec<Row>> {
        if self.by_label.is_none() {
            let names: Vec<String> = if self.kinds.is_empty() {
                self.lb
                    .kinds
                    .iter()
                    .filter(|k| k.record_type == RecordType::Entity)
                    .map(|k| k.name.clone())
                    .collect()
            } else {
                self.kinds.clone()
            };
            let mut m: HashMap<String, Vec<Row>> = HashMap::new();
            for r in self.records.of_kinds(&names) {
                if let Some(l) = &r.label {
                    m.entry(l.trim().to_lowercase()).or_default().push(r);
                }
            }
            self.by_label = Some(m);
        }
        self.by_label.as_ref().expect("filled in above")
    }

    fn find(&mut self, text: &str) -> Result<Row, String> {
        if let Some(r) = self.found.get(text) {
            return r.clone();
        }
        let r = self.look_up(text);
        self.found.insert(text.to_string(), r.clone());
        r
    }

    fn look_up(&mut self, text: &str) -> Result<Row, String> {
        let allowed = self.allowed();
        if id::is_id(text) {
            let r = self
                .records
                .get(text)
                .ok_or_else(|| format!("no record of this logbook is {text}"))?;
            let ok = self.is_entity(&r)
                && (self.kinds.is_empty() || self.kinds.iter().any(|k| k == r.kind_name()));
            return if ok {
                Ok(r)
            } else {
                Err(format!(
                    "{text} is a {}, and a subject here is a {allowed}",
                    r.kind
                ))
            };
        }
        let hits = self
            .labels()
            .get(&text.trim().to_lowercase())
            .cloned()
            .unwrap_or_default();
        match hits.len() {
            1 => Ok(hits.into_iter().next().expect("one")),
            0 => Err(format!(
                "no {allowed} of this logbook is called `{text}`: give its ID, or its label as the logbook has it"
            )),
            n => Err(format!(
                "`{text}` is the label of {n} entities ({}): give the ID",
                hits.iter()
                    .map(|r| r.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }
}

/// What importing the file's `sheets` as an entry of `kind` would make, by `given` (with what
/// it leaves out guessed), and every problem, by row and column of the file.
pub fn preview(
    lb: &Logbook,
    records: &dyn Records,
    kind: &Kind,
    sheets: &[Sheet],
    given: &Mapping,
) -> Preview {
    let mut p = Preview {
        kind: kind.kind_ref(),
        sheets: sheets.iter().map(|s| s.name.clone()).collect(),
        roles: kind.subjects.roles.clone(),
        mapping: given.clone(),
        ..Preview::default()
    };
    let at_top = |message: String| RowProblem {
        row: 0,
        column: None,
        whole_row: true,
        message,
    };
    if kind.record_type != RecordType::Entry || kind.results_row.is_none() {
        p.problems.push(at_top(format!(
            "`{}` entries have no result table: import into a kind with a `results_row`",
            kind.kind_ref()
        )));
        return p;
    }
    p.targets = targets(kind);
    let sheet = match &given.sheet {
        Some(name) => match sheets.iter().find(|s| &s.name == name) {
            Some(s) => s,
            None => {
                p.problems
                    .push(at_top(format!("the file has no sheet `{name}`")));
                return p;
            }
        },
        None => match sheets.iter().find(|s| {
            s.rows
                .iter()
                .any(|(_, c)| c.iter().filter(|x| !x.is_empty()).count() >= 2)
        }) {
            Some(s) => s,
            None => {
                p.problems
                    .push(at_top("the file has no table: no row has two cells".into()));
                return p;
            }
        },
    };
    p.sheet = sheet.name.clone();
    let start = match given.header {
        Some(n) => match sheet.rows.iter().position(|(r, _)| *r == n) {
            Some(i) => i,
            None => {
                p.problems
                    .push(at_top(format!("sheet {} has no row {n}", sheet.name)));
                return p;
            }
        },
        None => match find_header(kind, sheet, given) {
            Some(i) => i,
            None => {
                p.problems
                    .push(at_top("the file has no table: no row has two cells".into()));
                return p;
            }
        },
    };
    let (header_row, header) = &sheet.rows[start];
    p.header = *header_row;
    p.columns = header.clone();
    p.samples = (0..header.len())
        .map(|i| {
            sheet.rows[start + 1..]
                .iter()
                .filter_map(|(_, cells)| cells.get(i).filter(|c| !c.is_empty()).cloned())
                .take(3)
                .collect()
        })
        .collect();
    let m = guess(kind, header, given);
    let mut m = m;
    m.sheet = Some(sheet.name.clone());
    m.header = Some(*header_row);
    p.mapping = m.clone();

    // The mapping itself.
    let index: HashMap<&str, usize> = header
        .iter()
        .enumerate()
        .filter(|(_, h)| !h.is_empty())
        .map(|(i, h)| (h.as_str(), i))
        .collect();
    for (what, col) in m.named() {
        if !index.contains_key(col) {
            p.problems.push(at_top(format!(
                "{what}: no column `{col}` in row {header_row} of {}",
                sheet.name
            )));
        }
    }
    let is_long = long(kind);
    let row_cols: Vec<String> = kind.row_columns().map(|(c, _)| c).unwrap_or_default();
    if m.subject.is_none() && row_cols.iter().any(|c| c == "subject") {
        p.problems.push(at_top(
            "no column is the subject: name the column of subjects' IDs or labels".into(),
        ));
    }
    if is_long && m.measures.is_empty() {
        p.problems.push(at_top(format!(
            "no column is a measure of `{}` ({})",
            kind.kind_ref(),
            kind.measures.keys().cloned().collect::<Vec<_>>().join(", ")
        )));
    }
    for name in m.measures.keys() {
        if !kind.measures.contains_key(name) {
            p.problems.push(at_top(format!(
                "`{name}` is not a measure of `{}`",
                kind.kind_ref()
            )));
        }
    }
    let extras = extra_keys(kind);
    for key in m.columns.keys() {
        if !extras.contains(key) {
            p.problems.push(at_top(format!(
                "`{key}` is not a column of `{}`'s result table",
                kind.kind_ref()
            )));
        }
    }
    let roles = &kind.subjects.roles;
    if let Some(r) = &m.role
        && !roles.is_empty()
        && !roles.contains(r)
    {
        p.problems.push(at_top(format!(
            "`{r}` is not a role here: {}",
            roles.join(", ")
        )));
    }
    for (name, col) in &m.measures {
        if let (Some(unit), Some(measure)) = (unit_in(col), kind.measures.get(name))
            && alnum(unit) != alnum(&measure.unit)
        {
            p.notes.push(format!(
                "column `{col}` gives its unit as {unit}, and `{name}` is recorded in {}: convert the values first if they differ",
                measure.unit
            ));
        }
    }
    if p.problems.iter().any(|x| x.row == 0) {
        return p;
    }

    // The rows.
    let types = blobs::column_types(kind);
    let cell = |cells: &[String], col: &str| -> String {
        index
            .get(col)
            .and_then(|&i| cells.get(i))
            .cloned()
            .unwrap_or_default()
    };
    let mut entities = Entities {
        lb,
        records,
        kinds: kind.subjects.kinds.clone(),
        by_label: None,
        found: HashMap::new(),
    };
    let default_role = m.role.clone().or_else(|| roles.first().cloned());
    let mut counts: Vec<(String, Option<String>, Row, usize)> = Vec::new();
    for (n, cells) in &sheet.rows[start + 1..] {
        let n = *n;
        let problem = |column: Option<&str>, whole_row: bool, message: String| RowProblem {
            row: n,
            column: column.map(str::to_string),
            whole_row,
            message,
        };
        let measured: Vec<(&String, &String, String)> = m
            .measures
            .iter()
            .map(|(name, col)| (name, col, cell(cells, col)))
            .filter(|(_, _, t)| !t.is_empty())
            .collect();
        let subject_text = m
            .subject
            .as_deref()
            .map(|c| cell(cells, c))
            .unwrap_or_default();
        let nothing = if is_long {
            measured.is_empty()
        } else {
            m.columns.values().all(|c| cell(cells, c).is_empty())
        };
        if cells.iter().all(String::is_empty) || nothing {
            if cells.iter().any(|c| !c.is_empty()) {
                p.read += 1;
            }
            p.empty += 1;
            continue;
        }
        p.read += 1;
        // The subject, and its role.
        let mut subject: Option<Row> = None;
        if let Some(col) = m.subject.as_deref() {
            if subject_text.is_empty() {
                p.problems
                    .push(problem(Some(col), true, "values without a subject".into()));
                continue;
            }
            match entities.find(&subject_text) {
                Ok(r) => subject = Some(r),
                Err(e) => {
                    p.problems.push(problem(Some(col), true, e));
                    continue;
                }
            }
        }
        let role = match m
            .role_column
            .as_deref()
            .map(|c| cell(cells, c).to_lowercase())
        {
            Some(r) if !r.is_empty() => Some(r),
            _ => default_role.clone(),
        };
        if let Some(r) = &role
            && !roles.is_empty()
            && !roles.contains(r)
        {
            p.problems.push(problem(
                m.role_column.as_deref(),
                true,
                format!("`{r}` is not a role here: {}", roles.join(", ")),
            ));
            continue;
        }
        // The row's other columns.
        let mut extra = Map::new();
        for (key, col) in &m.columns {
            let t = cell(cells, col);
            if t.is_empty() {
                continue;
            }
            let v = match types.get(key) {
                Some(ts) if ts.iter().any(|t| t == "number" || t == "integer") => {
                    number(&t, sheet.decimal_comma).unwrap_or(Value::String(t))
                }
                ts => blobs::cell(&t, ts),
            };
            extra.insert(key.clone(), v);
        }
        let subjects: HashSet<String> = subject.iter().map(|r| r.id.clone()).collect();
        let mut rows_here = Vec::new();
        if is_long {
            for (name, col, text) in measured {
                let Some(measure) = kind.measures.get(name) else {
                    continue;
                };
                let (q, rest) = qualified(&text);
                let value = match measure.value_type {
                    ValueType::Number => match number(rest, sheet.decimal_comma) {
                        Some(v) => v,
                        None => {
                            p.problems.push(problem(
                                Some(col),
                                false,
                                format!("`{text}` is not a number"),
                            ));
                            continue;
                        }
                    },
                    ValueType::Boolean => match rest.to_lowercase().as_str() {
                        "true" | "yes" => Value::Bool(true),
                        "false" | "no" => Value::Bool(false),
                        _ => {
                            p.problems.push(problem(
                                Some(col),
                                false,
                                format!("`{text}` is not true or false"),
                            ));
                            continue;
                        }
                    },
                    ValueType::String => Value::String(rest.to_string()),
                };
                let mut row = Map::new();
                if let Some(s) = &subject {
                    row.insert("subject".into(), Value::String(s.id.clone()));
                }
                row.insert("measure".into(), Value::String(name.clone()));
                row.insert("value".into(), value);
                row.insert("unit".into(), Value::String(measure.unit.clone()));
                if q != "=" {
                    row.insert("qualifier".into(), Value::String(q.into()));
                }
                row.extend(extra.clone());
                rows_here.push((col.clone(), row));
            }
        } else {
            let mut row = extra.clone();
            if let Some(s) = &subject {
                row.insert("subject".into(), Value::String(s.id.clone()));
            }
            rows_here.push((String::new(), row));
        }
        for (col, row) in rows_here {
            let mut bad = false;
            for v in kind.validate_row(&Value::Object(row.clone())) {
                // A problem in one of the row's other columns is the whole row's.
                let key = v
                    .pointer
                    .trim_start_matches('/')
                    .split('/')
                    .next()
                    .unwrap_or("");
                let (column, whole) = match m.columns.get(key) {
                    Some(c) => (c.as_str(), true),
                    None => (col.as_str(), false),
                };
                p.problems.push(problem(
                    Some(column).filter(|c| !c.is_empty()),
                    whole,
                    v.message,
                ));
                bad = true;
            }
            for (_, message) in gate::result_problems(kind, &subjects, &row) {
                p.problems.push(problem(
                    Some(col.as_str()).filter(|c| !c.is_empty()),
                    false,
                    message,
                ));
                bad = true;
            }
            if let Some(s) = &subject {
                match counts
                    .iter_mut()
                    .find(|(id, r, _, _)| id == &s.id && r == &role)
                {
                    Some(c) => c.3 += usize::from(!bad),
                    None => counts.push((s.id.clone(), role.clone(), s.clone(), usize::from(!bad))),
                }
            }
            p.rows.push(Normal {
                row: n,
                column: col,
                role: role.clone(),
                values: row,
            });
        }
    }
    p.subjects = counts
        .into_iter()
        .map(|(id, role, r, rows)| Subject {
            id,
            label: r.label,
            kind: r.kind,
            role,
            rows,
        })
        .collect();
    if p.rows.is_empty() && p.problems.is_empty() {
        p.problems.push(at_top(format!(
            "no values: the columns of {} are empty below row {header_row}",
            if is_long {
                "the measures"
            } else {
                "the result row"
            }
        )));
    }
    p
}

/// What a column can be mapped to, for `kind`.
fn targets(kind: &Kind) -> Vec<Target> {
    let t = |value: String, label: String| Target { value, label };
    let mut out = vec![t("subject".into(), "Subject (its ID or label)".into())];
    if !kind.subjects.roles.is_empty() {
        out.push(t("role".into(), "Role of the row's subject".into()));
    }
    if long(kind) {
        for (name, m) in &kind.measures {
            out.push(t(format!("measure:{name}"), format!("{name} ({})", m.unit)));
        }
    }
    for key in extra_keys(kind) {
        out.push(t(format!("column:{key}"), key.clone()));
    }
    out
}

#[cfg(test)]
mod tests;
