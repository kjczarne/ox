//! The Logbook's tables in `.ox/index.sqlite` (the architecture's section 5), beside Ox's full
//! text, on a connection of their own. Paths are the vault's; `logbook` is the logbook's folder
//! ("" for the vault's root). [`View`] answers [`Records`] for one logbook, with paths relative
//! to it, as [`ox_logbook::tree::Tree`] does in memory.

use super::Book;
use crate::index::Index;
use ox_logbook::record::{REF_KEYS, Ref};
use ox_logbook::tree::{Records, ResultValue, Row};
use rayon::prelude::*;
use rusqlite::types::{ToSql, Value as SqlValue};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

/// The tables' layout, under its own key in `meta`: a change of layout rebuilds them, and
/// leaves the full text alone.
const SCHEMA_KEY: &str = "lb_schema";
const SCHEMA_VERSION: &str = "2";

const TABLES: &[&str] = &["lb_files", "lb_records", "lb_refs", "lb_results"];

const DDL: &str = "
CREATE TABLE lb_files(path TEXT PRIMARY KEY, logbook TEXT NOT NULL, hash TEXT NOT NULL);
CREATE TABLE lb_records(
  path TEXT PRIMARY KEY, logbook TEXT NOT NULL, id TEXT NOT NULL, kind TEXT NOT NULL,
  kind_name TEXT NOT NULL, status TEXT, date TEXT, label TEXT, identity_hash TEXT,
  hash TEXT NOT NULL, tags TEXT NOT NULL, recorded_by TEXT,
  results_table TEXT, table_read INTEGER NOT NULL);
CREATE INDEX lb_records_id ON lb_records(logbook, id);
CREATE INDEX lb_records_kind ON lb_records(logbook, kind_name, identity_hash);
CREATE INDEX lb_records_table ON lb_records(results_table) WHERE results_table IS NOT NULL;
CREATE TABLE lb_refs(
  src TEXT NOT NULL, ord INTEGER NOT NULL, key TEXT NOT NULL, dst TEXT NOT NULL,
  qualifier TEXT, pointer TEXT NOT NULL, PRIMARY KEY (src, ord));
CREATE INDEX lb_refs_dst ON lb_refs(dst, key);
CREATE TABLE lb_results(
  entry_path TEXT NOT NULL, ord INTEGER NOT NULL, entry TEXT NOT NULL, subject TEXT NOT NULL,
  measure TEXT NOT NULL, value TEXT NOT NULL, unit TEXT, qualifier TEXT,
  source TEXT NOT NULL, PRIMARY KEY (entry_path, ord));
CREATE INDEX lb_results_entry ON lb_results(entry);
CREATE INDEX lb_results_subject ON lb_results(subject, measure);
";

/// What one file adds to the tables. A file that is not a record adds only its hash, so it is
/// not read again until it changes.
#[derive(Clone, Debug, Default)]
pub struct Indexed {
    pub row: Option<Row>,
    /// `results`, then the result table's rows when it was read.
    pub results: Vec<ResultValue>,
    /// The blob of its result table, if it names one.
    pub table: Option<String>,
    /// Whether that table was read (it may not be in the store yet).
    pub table_read: bool,
}

/// A file the tables hold: its vault path, its logbook's folder and Ox's hash of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub path: String,
    pub logbook: String,
    pub hash: String,
}

pub struct LbIndex {
    conn: Connection,
}

impl LbIndex {
    /// Open the tables in the index file, creating them if need be.
    pub fn open(path: &Path) -> rusqlite::Result<LbIndex> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        Self::init(Connection::open(path)?, false)
    }

    /// Open the index file with the tables made anew.
    pub fn open_fresh(path: &Path) -> rusqlite::Result<LbIndex> {
        Self::init(Connection::open(path)?, true)
    }

    /// Tables in memory, for when the index file can't hold them.
    pub fn in_memory() -> rusqlite::Result<LbIndex> {
        Self::init(Connection::open_in_memory()?, false)
    }

    fn init(mut conn: Connection, fresh: bool) -> rusqlite::Result<LbIndex> {
        // The full-text index writes the same file from another connection.
        conn.busy_timeout(Duration::from_secs(10))?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        conn.execute_batch("CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT);")?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: Option<String> = tx
            .query_row("SELECT value FROM meta WHERE key = ?1", [SCHEMA_KEY], |r| {
                r.get(0)
            })
            .optional()?;
        if fresh || version.as_deref() != Some(SCHEMA_VERSION) {
            for t in TABLES {
                tx.execute_batch(&format!("DROP TABLE IF EXISTS {t};"))?;
            }
            tx.execute_batch(DDL)?;
            tx.execute(
                "INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)",
                [SCHEMA_KEY, SCHEMA_VERSION],
            )?;
        }
        tx.commit()?;
        Ok(LbIndex { conn })
    }

    /// Bring the tables up to date with `files`, every Markdown file in a logbook. A file is read again when its hash or its logbook
    /// changed, or when its result table's blob has arrived since (`has_blob(address, logbook)`).
    /// `read` gives what a file adds; `None` (it has gone) leaves it for the next sync. Returns
    /// the number of files read.
    pub fn sync(
        &mut self,
        files: &[Listed],
        read: impl Fn(&str) -> Option<Indexed> + Sync,
        has_blob: impl Fn(&str, &str) -> bool,
    ) -> rusqlite::Result<usize> {
        let existing: HashMap<String, (String, String)> = {
            let mut stmt = self
                .conn
                .prepare("SELECT path, logbook, hash FROM lb_files")?;
            stmt.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
                .collect::<Result<_, _>>()?
        };
        let arrived: HashSet<String> = {
            let mut stmt = self.conn.prepare(
                "SELECT path, logbook, results_table FROM lb_records
                 WHERE results_table IS NOT NULL AND table_read = 0",
            )?;
            stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .filter_map(|r| r.ok())
            .filter(|(_, lb, addr)| has_blob(addr, lb))
            .map(|(p, _, _)| p)
            .collect()
        };
        let wanted: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
        let changed: Vec<&Listed> = files
            .iter()
            .filter(|f| {
                arrived.contains(&f.path)
                    || existing
                        .get(&f.path)
                        .is_none_or(|(lb, h)| *lb != f.logbook || *h != f.hash)
            })
            .collect();
        // Reading and parsing is the slow part: in parallel, outside the transaction.
        let read_in: Vec<(&Listed, Option<Indexed>)> =
            changed.par_iter().map(|f| (*f, read(&f.path))).collect();
        let tx = self.conn.transaction()?;
        for path in existing.keys() {
            if !wanted.contains(path.as_str()) {
                delete(&tx, path)?;
            }
        }
        for (f, indexed) in &read_in {
            delete(&tx, &f.path)?;
            if let Some(i) = indexed {
                put(&tx, &f.path, &f.logbook, &f.hash, i)?;
            }
        }
        tx.commit()?;
        Ok(read_in.len())
    }

    /// One file, read again.
    pub fn update(
        &mut self,
        path: &str,
        logbook: &str,
        hash: &str,
        i: &Indexed,
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        delete(&tx, path)?;
        put(&tx, path, logbook, hash, i)?;
        tx.commit()
    }

    /// One file, gone (or no longer in a logbook).
    pub fn remove(&mut self, path: &str) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        delete(&tx, path)?;
        tx.commit()
    }

    /// Where the records with `id` are, in any logbook: (logbook, vault path), by path.
    pub fn locate(&self, id: &str) -> rusqlite::Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT logbook, path FROM lb_records WHERE id = ?1 ORDER BY path")?;
        stmt.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    }

    /// A logbook's sealed entries: (ID, vault path), by path.
    pub fn sealed(&self, logbook: &str) -> rusqlite::Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, path FROM lb_records WHERE logbook = ?1 AND status = 'sealed' ORDER BY path",
        )?;
        stmt.query_map([logbook], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    }

    /// The entries whose result table is the blob `addr`.
    pub fn naming_blob(&self, addr: &str) -> rusqlite::Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM lb_records WHERE results_table = ?1")?;
        stmt.query_map([addr], |r| r.get(0))?.collect()
    }

    /// The number of records.
    pub fn count(&self) -> usize {
        self.conn
            .query_row("SELECT count(*) FROM lb_records", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap_or(0) as usize
    }

    /// Every row of every table, sorted, one line each.
    pub fn dump(&self) -> rusqlite::Result<Vec<String>> {
        let mut out = Vec::new();
        for t in TABLES {
            let mut stmt = self
                .conn
                .prepare(&format!("SELECT * FROM {t} ORDER BY 1, 2"))?;
            let n = stmt.column_count();
            let rows = stmt.query_map([], |r| {
                let mut cols = vec![t.to_string()];
                for i in 0..n {
                    cols.push(match r.get::<_, SqlValue>(i)? {
                        SqlValue::Null => "∅".to_string(),
                        SqlValue::Integer(x) => x.to_string(),
                        SqlValue::Real(x) => x.to_string(),
                        SqlValue::Text(s) => s,
                        SqlValue::Blob(b) => format!("{b:?}"),
                    });
                }
                Ok(cols.join(" | "))
            })?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// The records of one logbook, as the gate and the queries ask for them.
    pub fn view<'a>(&'a self, book: &'a Book, index: Option<&'a Index>) -> View<'a> {
        View {
            conn: &self.conn,
            book,
            index,
        }
    }
}

fn delete(c: &Connection, path: &str) -> rusqlite::Result<()> {
    c.prepare_cached("DELETE FROM lb_files WHERE path = ?1")?
        .execute([path])?;
    c.prepare_cached("DELETE FROM lb_records WHERE path = ?1")?
        .execute([path])?;
    c.prepare_cached("DELETE FROM lb_refs WHERE src = ?1")?
        .execute([path])?;
    c.prepare_cached("DELETE FROM lb_results WHERE entry_path = ?1")?
        .execute([path])?;
    Ok(())
}

fn put(c: &Connection, path: &str, logbook: &str, hash: &str, i: &Indexed) -> rusqlite::Result<()> {
    c.prepare_cached("INSERT INTO lb_files(path, logbook, hash) VALUES (?1, ?2, ?3)")?
        .execute(params![path, logbook, hash])?;
    let Some(row) = &i.row else {
        return Ok(());
    };
    c.prepare_cached(
        "INSERT INTO lb_records(path, logbook, id, kind, kind_name, status, date, label,
           identity_hash, hash, tags, recorded_by, results_table, table_read)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )?
    .execute(params![
        path,
        logbook,
        row.id,
        row.kind,
        row.kind_name(),
        row.status,
        row.date,
        row.label,
        row.identity_hash,
        row.hash,
        serde_json::to_string(&row.tags).unwrap_or_else(|_| "[]".into()),
        row.recorded_by.as_ref().map(serde_json::Value::to_string),
        i.table,
        i.table_read,
    ])?;
    let mut refs = c.prepare_cached(
        "INSERT INTO lb_refs(src, ord, key, dst, qualifier, pointer)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (ord, r) in row.refs.iter().enumerate() {
        refs.execute(params![
            path,
            ord as i64,
            r.key,
            r.id,
            r.qualifier,
            r.pointer
        ])?;
    }
    let mut results = c.prepare_cached(
        "INSERT INTO lb_results(entry_path, ord, entry, subject, measure, value, unit,
           qualifier, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?;
    for (ord, v) in i.results.iter().enumerate() {
        results.execute(params![
            path,
            ord as i64,
            v.entry,
            v.subject,
            v.measure,
            v.value.to_string(),
            v.unit,
            v.qualifier,
            if v.table { "table" } else { "inline" },
        ])?;
    }
    Ok(())
}

/// One logbook's records in the tables, with paths relative to the logbook. A query that
/// fails answers as if nothing matched, and says why on stderr.
pub struct View<'a> {
    conn: &'a Connection,
    book: &'a Book,
    /// Ox's index, for links; none when the tables are read without the vault, for questions
    /// that never ask whether a link resolves.
    index: Option<&'a Index>,
}

const COLS: &str = "path, id, kind, status, date, label, identity_hash, hash, tags, recorded_by";

const RESULT_COLS: &str = "s.entry, s.subject, s.measure, s.value, s.unit, s.qualifier, s.source";

impl View<'_> {
    /// The records matching `cond` (on `lb_records`, with `?1` the logbook), by path.
    fn rows(&self, cond: &str, args: &[&dyn ToSql]) -> Vec<Row> {
        self.select(
            &format!("FROM lb_records WHERE logbook = ?1 AND ({cond})"),
            args,
        )
    }

    /// The records a `FROM … WHERE …` clause gives (`?1` the logbook), by path.
    fn select(&self, from_where: &str, args: &[&dyn ToSql]) -> Vec<Row> {
        let sql = format!("SELECT {COLS} {from_where} ORDER BY path");
        let mut all: Vec<&dyn ToSql> = vec![&self.book.dir];
        all.extend_from_slice(args);
        let found = (|| -> rusqlite::Result<Vec<Row>> {
            let mut stmt = self.conn.prepare_cached(&sql)?;
            let rows = stmt
                .query_map(all.as_slice(), |r| {
                    let path: String = r.get(0)?;
                    let tags: String = r.get(8)?;
                    let by: Option<String> = r.get(9)?;
                    Ok(Row {
                        path: self.book.rel(&path).unwrap_or(&path).to_string(),
                        id: r.get(1)?,
                        kind: r.get(2)?,
                        status: r.get(3)?,
                        date: r.get(4)?,
                        label: r.get(5)?,
                        identity_hash: r.get(6)?,
                        hash: r.get(7)?,
                        tags: serde_json::from_str(&tags).unwrap_or_default(),
                        recorded_by: by.and_then(|b| serde_json::from_str(&b).ok()),
                        refs: Vec::new(),
                    })
                })?
                .collect::<rusqlite::Result<Vec<Row>>>()?;
            if rows.len() <= 1 {
                return rows
                    .into_iter()
                    .map(|mut row| {
                        row.refs = self.refs(&self.book.vault_path(&row.path))?;
                        Ok(row)
                    })
                    .collect();
            }
            // Many rows (the records of a kind): their references in one query, not one each.
            let mut refs = self.refs_of(from_where, &all)?;
            Ok(rows
                .into_iter()
                .map(|mut row| {
                    row.refs = refs
                        .remove(&self.book.vault_path(&row.path))
                        .unwrap_or_default();
                    row
                })
                .collect())
        })();
        found.unwrap_or_else(|e| {
            eprintln!("ox: the Logbook's tables: {e}");
            Vec::new()
        })
    }

    /// The references of every record a `FROM … WHERE …` clause gives, by vault path.
    fn refs_of(
        &self,
        from_where: &str,
        args: &[&dyn ToSql],
    ) -> rusqlite::Result<std::collections::HashMap<String, Vec<Ref>>> {
        let sql = format!(
            "SELECT r.src, r.key, r.dst, r.qualifier, r.pointer FROM lb_refs r
             WHERE r.src IN (SELECT path {from_where}) ORDER BY r.src, r.ord"
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let rows = stmt.query_map(args, |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        let mut out: std::collections::HashMap<String, Vec<Ref>> = Default::default();
        for r in rows {
            let (src, key, id, qualifier, pointer) = r?;
            if let Some(key) = REF_KEYS.iter().copied().find(|k| *k == key) {
                out.entry(src).or_default().push(Ref {
                    key,
                    id,
                    qualifier,
                    pointer,
                });
            }
        }
        Ok(out)
    }

    fn refs(&self, path: &str) -> rusqlite::Result<Vec<Ref>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT key, dst, qualifier, pointer FROM lb_refs WHERE src = ?1 ORDER BY ord",
        )?;
        let rows = stmt.query_map([path], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (key, id, qualifier, pointer) = r?;
            if let Some(key) = REF_KEYS.iter().copied().find(|k| *k == key) {
                out.push(Ref {
                    key,
                    id,
                    qualifier,
                    pointer,
                });
            }
        }
        Ok(out)
    }

    /// The results matching `cond` (on `lb_results s`): `results`, then the tables' rows, by
    /// the entry's path, as a tree gives them.
    fn results_where(&self, cond: &str, arg: &str) -> Vec<ResultValue> {
        let sql = format!(
            "SELECT {RESULT_COLS} FROM lb_results s JOIN lb_records r ON r.path = s.entry_path
             WHERE r.logbook = ?1 AND {cond}
             ORDER BY s.source = 'table', s.entry_path, s.ord"
        );
        let found = (|| -> rusqlite::Result<Vec<ResultValue>> {
            let mut stmt = self.conn.prepare_cached(&sql)?;
            stmt.query_map(params![self.book.dir, arg], |r| {
                let value: String = r.get(3)?;
                let source: String = r.get(6)?;
                Ok(ResultValue {
                    entry: r.get(0)?,
                    subject: r.get(1)?,
                    measure: r.get(2)?,
                    value: serde_json::from_str(&value).unwrap_or_default(),
                    unit: r.get(4)?,
                    qualifier: r.get(5)?,
                    table: source == "table",
                })
            })?
            .collect()
        })();
        found.unwrap_or_else(|e| {
            eprintln!("ox: the Logbook's tables: {e}");
            Vec::new()
        })
    }
}

impl Records for View<'_> {
    fn get(&self, id: &str) -> Option<Row> {
        self.rows("id = ?2", &[&id]).into_iter().next()
    }

    fn paths(&self, id: &str) -> Vec<String> {
        self.rows("id = ?2", &[&id])
            .into_iter()
            .map(|r| r.path)
            .collect()
    }

    fn referring(&self, id: &str, key: &str) -> Vec<Row> {
        // From the references to the records: SQLite would otherwise read every record of the
        // logbook (by the index that starts with it) for each call, which the log and the
        // matrix make once an entry.
        self.select(
            "FROM lb_refs CROSS JOIN lb_records ON path = src
             WHERE dst = ?2 AND key = ?3 AND logbook = ?1",
            &[&id, &key],
        )
    }

    fn with_identity(&self, name: &str, hash: &str) -> Vec<Row> {
        self.rows("kind_name = ?2 AND identity_hash = ?3", &[&name, &hash])
    }

    fn using_kind(&self, kind: &str) -> Option<Row> {
        self.rows("kind = ?2", &[&kind]).into_iter().next()
    }

    fn resolves(&self, target: &str, from: &str) -> bool {
        self.index
            .is_none_or(|i| i.resolve(target, &self.book.vault_path(from)).is_some())
    }

    fn results(&self, entry: &str) -> Vec<ResultValue> {
        self.results_where("s.entry = ?2", entry)
    }

    fn results_about(&self, subject: &str) -> Vec<ResultValue> {
        self.results_where("s.subject = ?2", subject)
    }

    fn of_kinds(&self, names: &[String]) -> Vec<Row> {
        let mut out: Vec<Row> = names
            .iter()
            .flat_map(|n| self.rows("kind_name = ?2", &[n]))
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out.dedup_by(|a, b| a.id == b.id);
        out
    }

    fn sealed_results_about(&self, names: &[String]) -> Vec<(ResultValue, Row)> {
        // One query: asked once an entity and once an entry, the matrix of 80,000 lots took
        // ten seconds.
        let kinds = (0..names.len())
            .map(|i| format!("?{}", i + 2))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT {RESULT_COLS}, e.path, e.kind, e.status, e.date, e.label, e.identity_hash,
                    e.hash, e.tags, e.recorded_by
             FROM lb_results s JOIN lb_records e ON e.path = s.entry_path
             WHERE e.logbook = ?1 AND e.status = 'sealed'
               AND s.subject IN (SELECT id FROM lb_records
                                 WHERE logbook = ?1 AND kind_name IN ({kinds}))
               AND NOT EXISTS (SELECT 1 FROM lb_refs x CROSS JOIN lb_records y ON y.path = x.src
                               WHERE x.dst = e.id AND x.key = 'supersedes'
                                 AND y.logbook = ?1 AND y.status = 'sealed')
             ORDER BY s.subject, s.source = 'table', s.entry_path, s.ord"
        );
        let mut args: Vec<&dyn ToSql> = vec![&self.book.dir];
        args.extend(names.iter().map(|n| n as &dyn ToSql));
        let found = (|| -> rusqlite::Result<Vec<(ResultValue, Row)>> {
            let mut stmt = self.conn.prepare_cached(&sql)?;
            stmt.query_map(args.as_slice(), |r| {
                let value: String = r.get(3)?;
                let source: String = r.get(6)?;
                let path: String = r.get(7)?;
                let tags: String = r.get(14)?;
                let by: Option<String> = r.get(15)?;
                let v = ResultValue {
                    entry: r.get(0)?,
                    subject: r.get(1)?,
                    measure: r.get(2)?,
                    value: serde_json::from_str(&value).unwrap_or_default(),
                    unit: r.get(4)?,
                    qualifier: r.get(5)?,
                    table: source == "table",
                };
                let entry = Row {
                    path: self.book.rel(&path).unwrap_or(&path).to_string(),
                    id: v.entry.clone(),
                    kind: r.get(8)?,
                    status: r.get(9)?,
                    date: r.get(10)?,
                    label: r.get(11)?,
                    identity_hash: r.get(12)?,
                    hash: r.get(13)?,
                    tags: serde_json::from_str(&tags).unwrap_or_default(),
                    recorded_by: by.and_then(|b| serde_json::from_str(&b).ok()),
                    refs: Vec::new(),
                };
                Ok((v, entry))
            })?
            .collect()
        })();
        found.unwrap_or_else(|e| {
            eprintln!("ox: the Logbook's tables: {e}");
            Vec::new()
        })
    }
}
