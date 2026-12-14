//! The queries (OX-150, OX-155, OX-156): an entity's log, its lineage, and the results matrix.
//! They are written over [`Records`], so they answer the same from Ox's index as from a tree
//! read into memory.

use crate::Logbook;
use crate::config::Depth;
use crate::date;
use crate::id;
use crate::kinds::RecordType;
use crate::tree::{Records, ResultValue, Row};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

fn type_of(lb: &Logbook, row: &Row) -> Option<RecordType> {
    lb.kinds.record_type(row.kind_name())
}

/// What an entry's date sorts by: its instant, then its ID.
fn when(row: &Row) -> (Option<(i64, u32)>, &str) {
    (
        row.date.as_deref().and_then(date::instant),
        id::ulid_of(&row.id),
    )
}

/// The sealed entry that supersedes `id`, if any (the first, should there be more).
pub fn superseded_by(recs: &dyn Records, id: &str) -> Option<String> {
    recs.referring(id, "supersedes")
        .into_iter()
        .filter(Row::is_sealed)
        .map(|r| r.id)
        .min_by(|a, b| id::ulid_of(a).cmp(id::ulid_of(b)))
}

/// The entities one generation down from `id`: derived from it, or produced by an entry about
/// it.
pub fn children(lb: &Logbook, recs: &dyn Records, id: &str) -> Vec<Row> {
    let mut out: Vec<Row> = recs.referring(id, "derived_from");
    for e in recs.referring(id, "subjects") {
        if type_of(lb, &e) == Some(RecordType::Entry) {
            out.extend(recs.referring(&e.id, "produced_by"));
        }
    }
    out.retain(|r| type_of(lb, r) != Some(RecordType::Entry));
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.dedup_by(|a, b| a.id == b.id);
    out
}

/// What to put in a log.
#[derive(Clone, Debug, Default)]
pub struct LogOptions {
    /// How many generations of descendants; the logbook's `[log] depth` when `None`.
    pub depth: Option<Depth>,
    /// Entry kinds, by name; all when empty.
    pub kinds: Vec<String>,
    /// Drafts too, not only sealed entries.
    pub drafts: bool,
}

/// One entry in an entity's log.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LogItem {
    pub entry: Row,
    /// The entity it is about: the one asked for, or a descendant.
    pub via: String,
    /// Generations below the entity asked for: 0 when about it directly.
    pub generation: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<String>,
    pub results: Vec<ResultValue>,
}

/// An entity's log (Hydrox's FR-15): the entries about it and, to `depth`, about what was
/// derived from it, newest first by `date`.
pub fn log(
    lb: &Logbook,
    recs: &dyn Records,
    id: &str,
    opts: &LogOptions,
) -> Result<Vec<LogItem>, String> {
    let root = recs
        .get(id)
        .ok_or_else(|| format!("no record has the ID `{id}`"))?;
    if type_of(lb, &root) == Some(RecordType::Entry) {
        return Err(format!(
            "{id} is an entry: a log is an entity's, so open one of its subjects"
        ));
    }
    let depth = opts.depth.unwrap_or(lb.config.log.depth);
    // The entity and its descendants, each at its nearest generation.
    let mut order: Vec<(String, u32)> = vec![(id.to_string(), 0)];
    let mut seen: HashSet<String> = HashSet::from([id.to_string()]);
    let mut queue = VecDeque::from([(id.to_string(), 0u32)]);
    while let Some((e, g)) = queue.pop_front() {
        if !depth.reaches(g + 1) {
            continue;
        }
        for c in children(lb, recs, &e) {
            if seen.insert(c.id.clone()) {
                order.push((c.id.clone(), g + 1));
                queue.push_back((c.id, g + 1));
            }
        }
    }
    let mut items: Vec<LogItem> = Vec::new();
    let mut have: HashSet<String> = HashSet::new();
    for (e, g) in &order {
        for row in recs.referring(e, "subjects") {
            if type_of(lb, &row) != Some(RecordType::Entry)
                || !(row.is_sealed() || opts.drafts)
                || (!opts.kinds.is_empty() && !opts.kinds.iter().any(|k| k == row.kind_name()))
                || !have.insert(row.id.clone())
            {
                continue;
            }
            items.push(LogItem {
                superseded_by: superseded_by(recs, &row.id),
                results: recs.results(&row.id),
                via: e.clone(),
                generation: *g,
                entry: row,
            });
        }
    }
    items.sort_by(|a, b| when(&b.entry).cmp(&when(&a.entry)));
    Ok(items)
}

/// A record in a lineage, and its generation: negative above the record asked for, positive
/// below. An entry has the generation of what it produced.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LineageNode {
    pub record: Row,
    pub generation: i32,
}

/// A reference in a lineage: `from` refers to `to` under `key`.
#[derive(Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualifier: Option<String>,
}

/// An entity's ancestors and descendants, with the entries that produced them.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Lineage {
    pub nodes: Vec<LineageNode>,
    pub edges: Vec<Edge>,
}

/// An entity's lineage (Hydrox's FR-6, FR-18), `depth` generations up and down.
pub fn lineage(
    lb: &Logbook,
    recs: &dyn Records,
    id: &str,
    depth: Depth,
) -> Result<Lineage, String> {
    let root = recs
        .get(id)
        .ok_or_else(|| format!("no record has the ID `{id}`"))?;
    if type_of(lb, &root) == Some(RecordType::Entry) {
        return Err(format!("{id} is an entry: a lineage is an entity's"));
    }
    let mut nodes: BTreeMap<String, LineageNode> = BTreeMap::new();
    let mut edges: BTreeSet<Edge> = BTreeSet::new();
    let edge = |from: &str, to: &str, key: &str, q: Option<&str>| Edge {
        from: from.into(),
        to: to.into(),
        key: key.into(),
        qualifier: q.map(str::to_string),
    };
    nodes.insert(
        id.to_string(),
        LineageNode {
            record: root.clone(),
            generation: 0,
        },
    );
    // Up: parents, and the entries that produced them from their subjects.
    let mut queue = VecDeque::from([(root.clone(), 0i32)]);
    while let Some((e, g)) = queue.pop_front() {
        if !depth.reaches((-g) as u32 + 1) {
            continue;
        }
        let mut up: Vec<(Row, Edge)> = Vec::new();
        for r in e.refs.iter().filter(|r| r.key == "derived_from") {
            if let Some(p) = recs.get(&r.id) {
                up.push((
                    p,
                    edge(&e.id, &r.id, "derived_from", r.qualifier.as_deref()),
                ));
            }
        }
        if let Some(by) = e.refs.iter().find(|r| r.key == "produced_by")
            && let Some(entry) = recs.get(&by.id)
        {
            edges.insert(edge(&e.id, &entry.id, "produced_by", None));
            for s in entry.refs.iter().filter(|r| r.key == "subjects") {
                if let Some(p) = recs.get(&s.id) {
                    up.push((
                        p,
                        edge(&entry.id, &s.id, "subjects", s.qualifier.as_deref()),
                    ));
                }
            }
            nodes.entry(entry.id.clone()).or_insert(LineageNode {
                record: entry,
                generation: g,
            });
        }
        for (p, ed) in up {
            edges.insert(ed);
            if !nodes.contains_key(&p.id) {
                nodes.insert(
                    p.id.clone(),
                    LineageNode {
                        record: p.clone(),
                        generation: g - 1,
                    },
                );
                queue.push_back((p, g - 1));
            }
        }
    }
    // Down: what was derived from it, and the entries about it that produced something.
    let mut queue = VecDeque::from([(root, 0i32)]);
    while let Some((e, g)) = queue.pop_front() {
        if !depth.reaches(g as u32 + 1) {
            continue;
        }
        let mut down: Vec<Row> = Vec::new();
        for c in recs.referring(&e.id, "derived_from") {
            let q = c
                .refs
                .iter()
                .find(|r| r.key == "derived_from" && r.id == e.id)
                .and_then(|r| r.qualifier.clone());
            edges.insert(edge(&c.id, &e.id, "derived_from", q.as_deref()));
            down.push(c);
        }
        for entry in recs.referring(&e.id, "subjects") {
            if type_of(lb, &entry) != Some(RecordType::Entry) {
                continue;
            }
            let made = recs.referring(&entry.id, "produced_by");
            if made.is_empty() {
                continue;
            }
            let role = entry
                .refs
                .iter()
                .find(|r| r.key == "subjects" && r.id == e.id)
                .and_then(|r| r.qualifier.clone());
            edges.insert(edge(&entry.id, &e.id, "subjects", role.as_deref()));
            for m in made {
                edges.insert(edge(&m.id, &entry.id, "produced_by", None));
                down.push(m);
            }
            nodes.entry(entry.id.clone()).or_insert(LineageNode {
                record: entry,
                generation: g + 1,
            });
        }
        for c in down {
            if !nodes.contains_key(&c.id) {
                nodes.insert(
                    c.id.clone(),
                    LineageNode {
                        record: c.clone(),
                        generation: g + 1,
                    },
                );
                queue.push_back((c, g + 1));
            }
        }
    }
    let mut nodes: Vec<LineageNode> = nodes.into_values().collect();
    nodes.sort_by(|a, b| {
        a.generation
            .cmp(&b.generation)
            .then(a.record.id.cmp(&b.record.id))
    });
    Ok(Lineage {
        nodes,
        edges: edges.into_iter().collect(),
    })
}

/// What to put in a matrix.
#[derive(Clone, Debug, Default)]
pub struct MatrixOptions {
    /// Entity kinds, by name; every entity kind when empty.
    pub entity_kinds: Vec<String>,
    /// Entry kinds whose results count; all when empty.
    pub entry_kinds: Vec<String>,
    /// Measures, in the order of the columns; when empty, every measure that has a value.
    pub measures: Vec<String>,
    /// Only entities with this tag.
    pub tag: Option<String>,
}

/// A measure's column.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Column {
    pub measure: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// A cell: the latest value from a sealed entry that nothing supersedes.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Cell {
    pub value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualifier: Option<String>,
    pub entry: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct MatrixRow {
    pub entity: Row,
    /// One per column.
    pub cells: Vec<Option<Cell>>,
}

/// Entities by measures (Hydrox's FR-16).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Matrix {
    pub columns: Vec<Column>,
    pub rows: Vec<MatrixRow>,
}

/// Each measure's latest value about an entity, with the entry it came from.
type Latest = BTreeMap<String, (Row, ResultValue)>;

/// The results matrix: for each entity, each measure's latest value from a sealed entry that
/// nothing supersedes. Entities without a value are left out.
pub fn matrix(lb: &Logbook, recs: &dyn Records, opts: &MatrixOptions) -> Matrix {
    let kinds: Vec<String> = if opts.entity_kinds.is_empty() {
        let mut names: Vec<String> = lb
            .kinds
            .iter()
            .filter(|k| k.record_type == RecordType::Entity)
            .map(|k| k.name.clone())
            .collect();
        names.dedup();
        names
    } else {
        opts.entity_kinds.clone()
    };
    let mut entries: HashMap<String, Option<Row>> = HashMap::new();
    let mut counts = |id: &str| -> Option<Row> {
        entries
            .entry(id.to_string())
            .or_insert_with(|| {
                let row = recs.get(id)?;
                let ok = row.is_sealed()
                    && type_of(lb, &row) == Some(RecordType::Entry)
                    && (opts.entry_kinds.is_empty()
                        || opts.entry_kinds.iter().any(|k| k == row.kind_name()))
                    && superseded_by(recs, id).is_none();
                ok.then_some(row)
            })
            .clone()
    };
    let mut found: Vec<(Row, Latest)> = Vec::new();
    let mut units: BTreeMap<String, Option<String>> = BTreeMap::new();
    for entity in recs.of_kinds(&kinds) {
        if let Some(t) = &opts.tag
            && !entity.tags.contains(t)
        {
            continue;
        }
        let mut cells = Latest::new();
        for v in recs.results_about(&entity.id) {
            if !opts.measures.is_empty() && !opts.measures.contains(&v.measure) {
                continue;
            }
            let Some(entry) = counts(&v.entry) else {
                continue;
            };
            let newer = cells
                .get(&v.measure)
                .is_none_or(|(e, _)| when(&entry) > when(e));
            if newer {
                units.entry(v.measure.clone()).or_insert(v.unit.clone());
                cells.insert(v.measure.clone(), (entry, v));
            }
        }
        if !cells.is_empty() {
            found.push((entity, cells));
        }
    }
    let measures: Vec<String> = if opts.measures.is_empty() {
        units.keys().cloned().collect()
    } else {
        opts.measures.clone()
    };
    let columns = measures
        .iter()
        .map(|m| Column {
            measure: m.clone(),
            unit: units.get(m).cloned().flatten(),
        })
        .collect();
    let rows = found
        .into_iter()
        .map(|(entity, mut cells)| MatrixRow {
            cells: measures
                .iter()
                .map(|m| {
                    cells.remove(m).map(|(e, v)| Cell {
                        value: v.value,
                        unit: v.unit,
                        qualifier: v.qualifier,
                        entry: e.id,
                        date: e.date,
                    })
                })
                .collect(),
            entity,
        })
        .collect();
    Matrix { columns, rows }
}

impl Matrix {
    /// The matrix as CSV: the entity's ID, label and kind, then a column for each measure,
    /// headed with its unit. A qualifier other than `=` is written before its value (`<0.1`).
    pub fn to_csv(&self) -> String {
        let mut w = csv::Writer::from_writer(Vec::new());
        let mut head = vec!["id".to_string(), "label".into(), "kind".into()];
        head.extend(self.columns.iter().map(|c| match &c.unit {
            Some(u) => format!("{} ({u})", c.measure),
            None => c.measure.clone(),
        }));
        let _ = w.write_record(&head);
        for r in &self.rows {
            let mut line = vec![
                r.entity.id.clone(),
                r.entity.label.clone().unwrap_or_default(),
                r.entity.kind.clone(),
            ];
            line.extend(r.cells.iter().map(|c| match c {
                None => String::new(),
                Some(c) => {
                    let v = match &c.value {
                        Value::String(s) => s.clone(),
                        v => v.to_string(),
                    };
                    match c.qualifier.as_deref() {
                        None | Some("=") => v,
                        Some(q) => format!("{q}{v}"),
                    }
                }
            }));
            let _ = w.write_record(&line);
        }
        String::from_utf8(w.into_inner().unwrap_or_default()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
