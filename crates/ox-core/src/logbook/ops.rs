//! What `ox logbook` and the `logbook.*` RPC methods do (OX-159): making a logbook, making,
//! deriving, sealing and superseding records, formatting them, and the log, lineage, matrix,
//! description and verification. Records are made by `ox-logbook`'s writer (`make`) and
//! written through Ox's save path, where the Logbook's guard checks them as it checks the
//! editor's saves. Paths in what these return are the vault's.

use super::{Book, Reader};
use crate::vault::{Error, Result, Vault};
use ox_logbook::config::Depth;
use ox_logbook::make::{self, Fields};
use ox_logbook::query::{self, Lineage, LogItem, LogOptions, Matrix, MatrixOptions};
use ox_logbook::record::{self, Parsed, Record};
use ox_logbook::rules::Problem;
use ox_logbook::source;
use ox_logbook::{Logbook, blobs, gate, packs};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// A record written: its ID and vault path, its problems after the write, and any other
/// record the write changed (the entry that produces a new entity).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Written {
    pub id: String,
    pub path: String,
    pub problems: Vec<Problem>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
    /// The blob attached, by `logbook.attach`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blob: Option<String>,
    /// A sealed entry's timestamp token, by `logbook.seal`: when, or that it waits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamp: Option<super::timestamps::Stamp>,
}

/// Which logbook: one holding a folder of the vault, or else the only one.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct At {
    pub at: Option<String>,
}

/// A new record, or a derived entity.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct NewP {
    pub at: Option<String>,
    /// For a new record, its kind (`name@N` or a name); for a derived entity, another kind than
    /// the parent's.
    pub kind: String,
    pub label: Option<String>,
    pub date: Option<String>,
    pub set: Map<String, Value>,
    /// More keys as `ox logbook --set` takes them, `KEY=VALUE` with the value in YAML (the
    /// editor's prompts): over `set`.
    pub fields: Vec<String>,
    pub body: Option<String>,
    /// The person recording it: Git's name for them when not given.
    pub user: Option<String>,
    /// A draft entry that produces it: the entity's `produced_by`, and the entry's `produces`.
    pub produced_by: Option<String>,
    /// For a derived entity: the parent's ID and the relation.
    pub parent: Option<String>,
    pub relation: Option<String>,
    /// For an entry: an entry of the same kind to start from, whose `params` and `protocol`
    /// it takes (Hydrox's FR-14), under `set` and `fields`.
    pub from: Option<String>,
    /// Who records it, when not the user: an agent, set by Ox's tools for agents. Never taken
    /// from a caller's params.
    #[serde(skip)]
    pub recorded_by: Option<Value>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct SupersedeP {
    pub id: String,
    pub reason: String,
    pub label: Option<String>,
    pub date: Option<String>,
    pub set: Map<String, Value>,
    /// As `NewP`'s.
    pub fields: Vec<String>,
    pub body: Option<String>,
    pub user: Option<String>,
}

/// A file attached to a draft entry: a file of the vault, or its bytes (base64) and name.
/// Never a path outside the vault, so a caller reaches no file it could not already read.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct AttachP {
    pub id: String,
    pub path: Option<String>,
    pub data: Option<String>,
    pub name: Option<String>,
    /// As the entry's result table, rather than in its attachments.
    pub table: bool,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct LogP {
    pub id: String,
    /// `0`, a number of generations, or `all`; the logbook's `[log] depth` when not given.
    pub depth: Option<String>,
    pub kinds: Vec<String>,
    pub drafts: bool,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct MatrixP {
    pub at: Option<String>,
    pub entity_kinds: Vec<String>,
    pub entry_kinds: Vec<String>,
    pub measures: Vec<String>,
    pub tag: Option<String>,
}

pub(super) fn invalid(e: impl Into<String>) -> Error {
    Error::Invalid(e.into())
}

/// RFC 3339, to the second, in local time with its offset.
pub fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

/// `set`, with `KEY=VALUE` fields over it, each value read as YAML as `ox logbook --set` reads it.
pub(super) fn with_fields(
    set: &Map<String, Value>,
    fields: &[String],
) -> Result<Map<String, Value>> {
    let mut out = set.clone();
    for kv in fields {
        let (k, v) = kv
            .split_once('=')
            .ok_or_else(|| invalid(format!("`{kv}`: give KEY=VALUE")))?;
        out.insert(k.trim().to_string(), make::parse_value(v));
    }
    Ok(out)
}

fn parse_depth(d: Option<&str>) -> Result<Option<Depth>> {
    d.map(|s| Depth::parse(s).ok_or_else(|| invalid(format!("depth `{s}`: 0, a number or all"))))
        .transpose()
}

/// Problems with logbook paths, as vault paths.
fn in_vault(book: &Book, mut problems: Vec<Problem>) -> Vec<Problem> {
    for p in &mut problems {
        p.path = book.vault_path(&p.path);
    }
    problems
}

/// The logbook holding the folder `at` (or the file), or else the only one.
pub fn book_at(books: &[Book], at: Option<&str>) -> Result<Book> {
    if let Some(at) = at.map(|a| a.trim_matches('/')) {
        let probe = if at.is_empty() {
            "x".to_string()
        } else {
            format!("{at}/x")
        };
        return books
            .iter()
            .filter(|b| b.rel(&probe).is_some() || b.dir == at)
            .max_by_key(|b| b.dir.len())
            .cloned()
            .ok_or_else(|| invalid(format!("no logbook holds \"{at}\"")));
    }
    match books {
        [] => Err(invalid(
            "the vault has no logbook: `ox logbook init` makes one",
        )),
        [one] => Ok(one.clone()),
        many => Err(invalid(format!(
            "the vault has {} logbooks ({}): say which, with --in",
            many.len(),
            many.iter()
                .map(|b| if b.dir.is_empty() {
                    "/"
                } else {
                    b.dir.as_str()
                })
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

impl Vault {
    /// The logbook holding the folder `at` (or the file), or else the only one.
    pub fn logbook_at(&self, at: Option<&str>) -> Result<Book> {
        book_at(&self.logbooks(), at)
    }

    /// `recorded_by` for a person: the name given, else Git's name for them.
    pub fn logbook_person(&self, user: Option<&str>, path: Option<&str>) -> Result<Value> {
        Ok(make::person(&self.logbook_user(user, path)?))
    }

    /// The name the logbook knows the user by: as given, else `[plugins.logbook] user` (a
    /// setting of the device: `config::DEVICE_KEYS`), else Git's name for them (through
    /// `.mailmap`).
    pub fn logbook_user(&self, user: Option<&str>, path: Option<&str>) -> Result<String> {
        let set = self
            .config()
            .plugins
            .get("logbook")
            .and_then(|p| p.get("user"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let name = [user.map(str::to_string), set]
            .into_iter()
            .flatten()
            .map(|u| u.trim().to_string())
            .find(|u| !u.is_empty())
            .unwrap_or_else(|| crate::people::me(self, path).name);
        if name.trim().is_empty() {
            return Err(invalid(
                "Ox does not know your name: set it in Git (git config user.name) or as the Logbook plugin's user, or give it with --user",
            ));
        }
        Ok(name)
    }

    /// Whether the Logbook plugin is on (`[plugins.logbook] enabled`, on unless set off): its
    /// tools for agents are offered then. The protection of records holds either way.
    pub fn logbook_plugin_on(&self) -> bool {
        self.config()
            .plugins
            .get("logbook")
            .and_then(|p| p.get("enabled"))
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    /// A record read: its logbook, vault path, parsed record and text.
    fn logbook_record(&self, id: &str) -> Result<(Book, String, Record, String)> {
        let (book, path) = self.logbook_find(id)?;
        let text = self.read(&path)?.content;
        let rel = book.rel(&path).unwrap_or(&path).to_string();
        match record::parse(&rel, &text) {
            Parsed::Record(r) => Ok((book, path, *r, text)),
            Parsed::Broken { problem, .. } => Err(invalid(format!("{path}: {}", problem.message))),
            Parsed::NotRecord => Err(invalid(format!("{path} is no longer a record"))),
        }
    }

    /// A record's problems, as the gate finds them now.
    pub(super) fn logbook_problems(&self, book: &Book, path: &str) -> Vec<Problem> {
        let Ok(text) = std::fs::read_to_string(self.root().join(path)) else {
            return Vec::new();
        };
        let rel = book.rel(path).unwrap_or(path);
        let found = match record::parse(rel, &text) {
            Parsed::Record(r) => self
                .with_records(book, |recs| {
                    let mut p = gate::check_record(&book.lb, recs, &r);
                    p.extend(blobs::check_entry(
                        &book.lb,
                        &blobs::Store::of(&book.lb),
                        &r,
                        false,
                        ox_logbook::rules::Severity::Warning,
                    ));
                    p
                })
                .unwrap_or_default(),
            Parsed::Broken { problem, .. } => vec![problem],
            Parsed::NotRecord => Vec::new(),
        };
        let mut found = in_vault(book, found);
        gate::sort(&mut found);
        found
    }

    /// Make `dir` (a folder of the vault, "" for the vault itself) a logbook, with the starter
    /// packs named. Returns the files written.
    pub fn logbook_init(&self, dir: &str, pack_names: &[String]) -> Result<Vec<String>> {
        let dir = dir.trim_matches('/');
        let root = self.root().join(dir);
        if Logbook::is_root(&root) {
            return Err(Error::Exists(format!(
                "{}: it is a logbook already",
                if dir.is_empty() { "the vault" } else { dir }
            )));
        }
        let names: Vec<&str> = pack_names.iter().map(String::as_str).collect();
        let files = packs::init_files(&names).map_err(invalid)?;
        // The disk, not the index, says whether the folder is there: one made a moment ago may
        // not be indexed yet, and is read now, as the watcher would, so the logbook is found.
        if !dir.is_empty() {
            if !root.is_dir() {
                match self.create_folder(dir) {
                    Err(Error::Exists(_)) | Ok(_) => {}
                    Err(e) => return Err(e),
                }
            } else if !self.index().folders.contains(dir) {
                self.handle_fs_events([root.clone()]);
            }
        }
        // The logbook's own files are hidden, so Ox's save path does not write them.
        let mut written = Vec::new();
        for (p, text) in &files {
            let abs = root.join(p);
            if let Some(parent) = abs.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&abs, text)?;
            written.push(if dir.is_empty() {
                p.clone()
            } else {
                format!("{dir}/{p}")
            });
        }
        // Ox's index and the machine's other files stay out of Git, for the `git` program too:
        // two clones of a logbook would otherwise conflict over the index. The block is the one
        // `ox gitignore` keeps up to date.
        let ignore = self.root().join(crate::git::ignore::FILE);
        if !ignore.exists() {
            std::fs::create_dir_all(self.root().join(".ox"))?;
            std::fs::write(&ignore, crate::git::ignore::block())?;
            written.push(crate::git::ignore::FILE.into());
        }
        self.find_logbooks(true);
        Ok(written)
    }

    /// Write a made record, and the entry that produces it if one does.
    pub(super) fn logbook_write_made(
        &self,
        book: &Book,
        made: make::Made,
        producer: Option<(String, String)>,
    ) -> Result<Written> {
        self.logbook_refuse_unfixable(book, &made)?;
        let path = book.vault_path(&made.path);
        self.create(&path, &made.text)?;
        let mut also = Vec::new();
        if let Some((entry_path, entry_text)) = producer {
            self.write(&entry_path, &entry_text, None, false)?;
            also.push(entry_path);
        }
        Ok(Written {
            id: made.id,
            problems: self.logbook_problems(book, &path),
            path,
            also,
            blob: None,
            stamp: None,
        })
    }

    /// A new entity whose identity is another's is refused, naming the other: an entity is
    /// made once (Hydrox's acceptance list). The editor shows the same rule as an error while
    /// a draft is typed, and saves it. So is a new entity with an error in its identity, which
    /// is locked from the start and could never be put right. (What it is derived from and
    /// produced by are checked as written: the entry that produces it lists it only after.)
    fn logbook_refuse_unfixable(&self, book: &Book, made: &make::Made) -> Result<()> {
        let Parsed::Record(rec) = record::parse(&made.path, &made.text) else {
            return Ok(());
        };
        let entity = book
            .lb
            .kinds
            .resolve(&rec.kind)
            .is_ok_and(|k| k.record_type == ox_logbook::kinds::RecordType::Entity);
        let locked = |p: &Problem| {
            entity
                && p.is_error()
                && p.pointer
                    .as_deref()
                    .and_then(|ptr| ptr.strip_prefix("/identity"))
                    .is_some_and(|tail| tail.is_empty() || tail.starts_with('/'))
        };
        let dups: Vec<Problem> = self
            .with_records(book, |recs| gate::check_record(&book.lb, recs, &rec))?
            .into_iter()
            .filter(|p| p.rule == ox_logbook::rules::Rule::IdentityDuplicate || locked(p))
            .map(|p| Problem {
                path: book.vault_path(&p.path),
                ..p
            })
            .collect();
        match dups.first() {
            None => Ok(()),
            Some(p) => Err(Error::Refused(crate::guard::Refusal {
                code: p.rule.code(),
                message: format!(
                    "{} can't be made: {} ({}){}",
                    rec.kind,
                    p.message,
                    p.rule.code(),
                    if p.rule == ox_logbook::rules::Rule::IdentityDuplicate {
                        ""
                    } else {
                        ". An entity's identity never changes, so it must be right when it is made"
                    }
                ),
                data: json!({ "problems": dups }),
            })),
        }
    }

    /// The draft entry `entry` with the new entity `id` in its `produces`, checked before
    /// anything is written.
    fn logbook_producer(&self, book: &Book, entry: &str, id: &str) -> Result<(String, String)> {
        let (eb, path, rec, text) = self.logbook_record(entry)?;
        if eb.dir != book.dir {
            return Err(invalid(format!("{entry} is in another logbook")));
        }
        let updated = make::add_produced(&book.lb, &rec, &text, id).map_err(invalid)?;
        Ok((path, updated))
    }

    /// A new record, or with `parent`, an entity derived from it.
    pub fn logbook_new(&self, p: &NewP) -> Result<Written> {
        let mut fields = Fields {
            kind: p.kind.clone(),
            label: p.label.clone(),
            date: p.date.clone(),
            set: with_fields(&p.set, &p.fields)?,
            body: p.body.clone(),
        };
        if let Some(from) = &p.from {
            for (k, v) in self.logbook_template(from, &p.kind)? {
                fields.set.entry(k).or_insert(v);
            }
        }
        if let Some(e) = &p.produced_by {
            fields
                .set
                .insert("produced_by".into(), Value::String(e.clone()));
        }
        let (book, made) = match &p.parent {
            Some(parent) => {
                let (book, path, rec, _) = self.logbook_record(parent)?;
                let by = match &p.recorded_by {
                    Some(by) => by.clone(),
                    None => self.logbook_person(p.user.as_deref(), Some(&path))?,
                };
                let made = make::derive(&book.lb, &rec, p.relation.as_deref(), &fields, by, &now())
                    .map_err(invalid)?;
                (book, made)
            }
            None => {
                if p.kind.is_empty() {
                    return Err(invalid("name the kind of record to make"));
                }
                let book = self.logbook_at(p.at.as_deref())?;
                let by = match &p.recorded_by {
                    Some(by) => by.clone(),
                    None => self.logbook_person(p.user.as_deref(), Some(&book.vault_path("x")))?,
                };
                let made = make::new_record(&book.lb, &fields, by, &now()).map_err(invalid)?;
                (book, made)
            }
        };
        let producer = match &p.produced_by {
            Some(e) => Some(self.logbook_producer(&book, e, &made.id)?),
            None => None,
        };
        self.logbook_write_made(&book, made, producer)
    }

    /// What a new entry of `kind` takes from the entry `from` (OX-154): its `params` and
    /// `protocol`, the way the work was done, and not what it was about or found.
    fn logbook_template(&self, from: &str, kind: &str) -> Result<Vec<(String, Value)>> {
        let (book, _, rec, _) = self.logbook_record(from)?;
        let same = |a: &str| a.split('@').next().unwrap_or(a).to_string();
        let k = make::find_kind(&book.lb, kind).map_err(invalid)?;
        if same(&rec.kind) != k.name {
            return Err(invalid(format!(
                "{from} is a {}, not a {}: start from an entry of the same kind",
                rec.kind, k.name
            )));
        }
        Ok(["params", "protocol"]
            .into_iter()
            .filter_map(|key| rec.fm.get(key).map(|v| (key.to_string(), v.clone())))
            .collect())
    }

    /// Seal a draft entry, and ask the logbook's timestamp authority for its token (OX-164):
    /// offline, it waits. Refused, with its problems, when it has errors.
    pub fn logbook_seal(&self, id: &str) -> Result<Written> {
        let (book, path, rec, text) = self.logbook_record(id)?;
        let sealed = make::seal(&book.lb, &rec, &text).map_err(invalid)?;
        self.write(&path, &sealed, None, false)?;
        let asked = self.logbook_timestamp_in(vec![book.clone()], std::slice::from_ref(&rec.id));
        let mut stamp = self.logbook_stamp(&book, &rec.id);
        if let Some(s) = &mut stamp {
            s.error = match asked {
                Ok(a) => a.error,
                Err(e) => Some(e.to_string()),
            };
        }
        Ok(Written {
            id: rec.id,
            problems: self.logbook_problems(&book, &path),
            path,
            also: Vec::new(),
            blob: None,
            stamp,
        })
    }

    /// A file put in the blob store and attached to a draft entry. The entry is checked
    /// before the blob is stored, so a refusal stores nothing.
    pub fn logbook_attach(&self, p: &AttachP) -> Result<Written> {
        use base64::Engine;
        let (book, path, rec, text) = self.logbook_record(&p.id)?;
        let (bytes, name) = match (&p.path, &p.data) {
            (Some(f), None) => {
                let name = f.rsplit('/').next().unwrap_or(f).to_string();
                (self.read_bytes(f)?, p.name.clone().unwrap_or(name))
            }
            (None, Some(d)) => (
                base64::engine::general_purpose::STANDARD
                    .decode(d.trim())
                    .map_err(|e| invalid(format!("the file's bytes are not base64: {e}")))?,
                p.name
                    .clone()
                    .filter(|n| !n.trim().is_empty())
                    .ok_or_else(|| invalid("name the file"))?,
            ),
            _ => {
                return Err(invalid(
                    "give the file: a path in the vault, or its bytes and name",
                ));
            }
        };
        let addr = ox_logbook::hash::sha256(&bytes);
        let updated =
            make::attach(&book.lb, &rec, &text, &addr, &name, p.table).map_err(invalid)?;
        blobs::Store::of(&book.lb)
            .put(&bytes)
            .map_err(|e| invalid(format!("storing the blob: {e}")))?;
        self.write(&path, &updated, None, false)?;
        Ok(Written {
            id: rec.id,
            problems: self.logbook_problems(&book, &path),
            path,
            also: Vec::new(),
            blob: Some(addr),
            stamp: None,
        })
    }

    /// A draft that supersedes a sealed entry.
    pub fn logbook_supersede(&self, p: &SupersedeP) -> Result<Written> {
        let (book, path, rec, text) = self.logbook_record(&p.id)?;
        let by = self.logbook_person(p.user.as_deref(), Some(&path))?;
        let fields = Fields {
            kind: String::new(),
            label: p.label.clone(),
            date: p.date.clone(),
            set: with_fields(&p.set, &p.fields)?,
            body: p.body.clone(),
        };
        let made =
            make::supersede(&book.lb, &rec, &text, &p.reason, &fields, by).map_err(invalid)?;
        self.logbook_write_made(&book, made, None)
    }

    /// Rewrite a logbook's records into canonical form through the save path (sealed entries
    /// never), or with `check`, only list those that are not. Returns their paths.
    pub fn logbook_fmt(&self, at: Option<&str>, check: bool) -> Result<Vec<String>> {
        let books: Vec<Book> = match at {
            Some(_) => vec![self.logbook_at(at)?],
            None => self.logbooks().to_vec(),
        };
        let mut out = Vec::new();
        for book in &books {
            let paths: Vec<String> = {
                let idx = self.index();
                idx.files
                    .keys()
                    .filter(|p| {
                        self.logbook_of(p).is_some_and(|b| b.dir == book.dir)
                            && book.rel(p).is_some_and(record::is_record_path)
                    })
                    .cloned()
                    .collect()
            };
            for path in paths {
                let text = self.read(&path)?.content;
                let rel = book.rel(&path).unwrap_or(&path);
                match record::parse(rel, &text) {
                    Parsed::Record(r) if !r.is_sealed() => {}
                    _ => continue,
                }
                let Ok(formatted) = gate::format(&book.lb, rel, &text) else {
                    continue;
                };
                if formatted != text {
                    if !check {
                        self.write(&path, &formatted, None, false)?;
                    }
                    out.push(path);
                }
            }
        }
        Ok(out)
    }

    /// An entity's log: its entries and its descendants', newest first.
    pub fn logbook_log(&self, p: &LogP) -> Result<Vec<LogItem>> {
        log(self, p)
    }

    /// An entity's ancestors and descendants.
    pub fn logbook_lineage(&self, id: &str, depth: Option<&str>) -> Result<Lineage> {
        lineage(self, id, depth)
    }

    /// Entities by measures, each cell the latest value not superseded.
    pub fn logbook_matrix(&self, p: &MatrixP) -> Result<Matrix> {
        matrix(self, p)
    }

    /// The logbook's kinds in prose (`{text}`), or as JSON.
    pub fn logbook_describe(
        &self,
        at: Option<&str>,
        kind: Option<&str>,
        json: bool,
    ) -> Result<Value> {
        describe(self, at, kind, json)
    }

    /// Keep a logbook's blob store with Git LFS (OX-164): `.logbook/.gitattributes` gives its
    /// blobs to Git LFS, and `.logbook/.gitignore` no longer keeps the store out of Git. The
    /// files written, and whether `git lfs` is installed here. A store outside the logbook
    /// travels as a synced folder instead.
    pub fn logbook_lfs(&self, at: Option<&str>) -> Result<Value> {
        let book = self.logbook_at(at)?;
        let dir = book.lb.config.blobs.dir.trim_end_matches('/');
        if dir != ".logbook/blobs" {
            return Err(invalid(format!(
                "The blob store is at {dir}: Git LFS keeps a store inside the logbook, at .logbook/blobs. A store elsewhere travels as a folder synced some other way"
            )));
        }
        let mut files = Vec::new();
        let attrs_path = book.vault_path(".logbook/.gitattributes");
        let attrs_file = self.root().join(&attrs_path);
        let attrs = std::fs::read_to_string(&attrs_file).unwrap_or_default();
        if !blobs::kept_by_lfs(&attrs) {
            let text = if attrs.is_empty() || attrs.ends_with('\n') {
                format!("{attrs}{}", blobs::LFS_ATTRIBUTES)
            } else {
                format!("{attrs}\n{}", blobs::LFS_ATTRIBUTES)
            };
            std::fs::write(&attrs_file, text)?;
            files.push(attrs_path);
        }
        let ignore_path = book.vault_path(".logbook/.gitignore");
        let ignore_file = self.root().join(&ignore_path);
        let ignore = std::fs::read_to_string(&ignore_file).unwrap_or_default();
        if ignore
            .lines()
            .any(|l| l.trim() == "blobs/" || l.trim() == "blobs")
        {
            let kept: String = ignore
                .lines()
                .filter(|l| {
                    let t = l.trim();
                    t != "blobs/" && t != "blobs" && !t.starts_with("# The blob store")
                })
                .map(|l| format!("{l}\n"))
                .collect();
            std::fs::write(&ignore_file, format!("{}{kept}", blobs::LFS_GITIGNORE))?;
            files.push(ignore_path);
        }
        let installed = std::process::Command::new("git")
            .args(["lfs", "version"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        Ok(json!({ "files": files, "installed": installed }))
    }

    /// Every rule over a logbook's files (or every logbook's), every blob its records name,
    /// every token, and the history: the problems, and whether there was a history.
    pub fn logbook_verify(&self, at: Option<&str>) -> Result<(Vec<Problem>, bool)> {
        verify(self, at)
    }

    /// The problems of the logbooks' own files, their config and kinds, which a note's lint
    /// does not cover (`ox validate`).
    pub fn logbook_setting_problems(&self) -> Vec<Problem> {
        let mut out = Vec::new();
        for b in self.logbooks().iter() {
            out.extend(in_vault(b, b.lb.problems.clone()));
        }
        out
    }
}

/// An entity's log: its entries and its descendants', newest first.
pub fn log(r: &impl Reader, p: &LogP) -> Result<Vec<LogItem>> {
    let (book, _) = r.find(&p.id)?;
    let opts = LogOptions {
        depth: parse_depth(p.depth.as_deref())?,
        kinds: p.kinds.clone(),
        drafts: p.drafts,
    };
    let mut items = r
        .records(&book, |recs| query::log(&book.lb, recs, &p.id, &opts))?
        .map_err(invalid)?;
    for i in &mut items {
        i.entry.path = book.vault_path(&i.entry.path);
    }
    Ok(items)
}

/// An entity's ancestors and descendants.
pub fn lineage(r: &impl Reader, id: &str, depth: Option<&str>) -> Result<Lineage> {
    let (book, _) = r.find(id)?;
    let depth = parse_depth(depth)?.unwrap_or(Depth::All);
    let mut l = r
        .records(&book, |recs| query::lineage(&book.lb, recs, id, depth))?
        .map_err(invalid)?;
    for n in &mut l.nodes {
        n.record.path = book.vault_path(&n.record.path);
    }
    Ok(l)
}

/// Entities by measures, each cell the latest value not superseded.
pub fn matrix(r: &impl Reader, p: &MatrixP) -> Result<Matrix> {
    let book = book_at(&r.books(), p.at.as_deref())?;
    let opts = MatrixOptions {
        entity_kinds: p.entity_kinds.clone(),
        entry_kinds: p.entry_kinds.clone(),
        measures: p.measures.clone(),
        tag: p.tag.clone(),
    };
    r.records(&book, |recs| query::matrix(&book.lb, recs, &opts))
}

/// The newest record of a kind, by date and then ID: the entry a new one starts from (OX-154).
pub fn last(
    r: &impl Reader,
    at: Option<&str>,
    kind: &str,
) -> Result<Option<ox_logbook::tree::Row>> {
    let book = book_at(&r.books(), at)?;
    let name = make::find_kind(&book.lb, kind)
        .map_err(invalid)?
        .name
        .clone();
    r.records(&book, |recs| {
        recs.of_kinds(&[name]).into_iter().max_by(|a, b| {
            let when = |x: &ox_logbook::tree::Row| {
                (
                    x.date.as_deref().and_then(ox_logbook::date::instant),
                    ox_logbook::id::ulid_of(&x.id).to_string(),
                )
            };
            when(a).cmp(&when(b))
        })
    })
}

/// The logbook's kinds in prose (`{text}`), or as JSON.
pub fn describe(
    r: &impl Reader,
    at: Option<&str>,
    kind: Option<&str>,
    json: bool,
) -> Result<Value> {
    let book = book_at(&r.books(), at)?;
    if json {
        ox_logbook::describe::describe_json(&book.lb, kind).map_err(invalid)
    } else {
        let text = ox_logbook::describe::describe(&book.lb, kind).map_err(invalid)?;
        Ok(json!({ "text": text }))
    }
}

/// Every rule over a logbook's files (or every logbook's), every blob its records name and
/// every timestamp token, and its repository's history: each commit, signed, and its
/// signature (OX-164). The problems, and whether there was a history to check.
pub fn verify(r: &impl Reader, at: Option<&str>) -> Result<(Vec<Problem>, bool)> {
    match at {
        Some(_) => {
            let book = book_at(&r.books(), at)?;
            let (found, history) =
                source::verify_dir(&r.root().join(&book.dir)).map_err(invalid)?;
            let found = found
                .into_iter()
                .map(|mut p| {
                    if !book.dir.is_empty() {
                        p.path = format!("{}/{}", book.dir, p.path);
                    }
                    p
                })
                .collect();
            Ok((found, history))
        }
        None => source::verify_dir(r.root()).map_err(invalid),
    }
}

/// The logbooks, their kinds and the problems of their config and kind files.
pub fn list(r: &impl Reader) -> Value {
    json!(
        r.books()
            .iter()
            .map(|b| json!({
                "dir": b.dir,
                "kinds": b.lb.kinds.iter().map(|k| json!({
                    "kind": k.kind_ref(),
                    "type": k.record_type.as_str(),
                    "title": k.title,
                })).collect::<Vec<_>>(),
                "problems": in_vault(b, b.lb.problems.clone()),
            }))
            .collect::<Vec<_>>()
    )
}

/// The methods that only read: what `ox logbook` answers from the tables alone when no Ox is
/// running. `None` for the others.
pub fn dispatch_read(r: &impl Reader, method: &str, p: Value) -> Option<Result<Value>> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct IdP {
        id: String,
        depth: Option<String>,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct DescribeP {
        at: Option<String>,
        kind: Option<String>,
        json: bool,
    }
    let answer = || -> Result<Value> {
        Ok(match method {
            "logbook.list" => list(r),
            "logbook.log" => ser(&log(r, &params::<LogP>(p)?)?),
            "logbook.lineage" => {
                let p: IdP = params(p)?;
                ser(&lineage(r, &p.id, p.depth.as_deref())?)
            }
            "logbook.matrix" => {
                let m = matrix(r, &params::<MatrixP>(p)?)?;
                let csv = m.to_csv();
                let mut out = ser(&m);
                out["csv"] = Value::String(csv);
                out
            }
            "logbook.describe" => {
                let p: DescribeP = params(p)?;
                describe(r, p.at.as_deref(), p.kind.as_deref(), p.json)?
            }
            "logbook.last" => {
                let p: DescribeP = params(p)?;
                let kind = p.kind.as_deref().unwrap_or_default();
                ser(&last(r, p.at.as_deref(), kind)?)
            }
            "logbook.verify" => {
                let p: At = params(p)?;
                let (problems, history) = verify(r, p.at.as_deref())?;
                let mut out = ox_logbook::rules::to_json(&problems);
                out["history"] = Value::Bool(history);
                out
            }
            _ => unreachable!(),
        })
    };
    is_read(method).then(answer)
}

/// Whether a `logbook.*` method only reads.
pub fn is_read(method: &str) -> bool {
    matches!(
        method,
        "logbook.list"
            | "logbook.log"
            | "logbook.lineage"
            | "logbook.matrix"
            | "logbook.describe"
            | "logbook.last"
            | "logbook.verify"
    )
}

fn params<T: serde::de::DeserializeOwned + Default>(p: Value) -> Result<T> {
    if p.is_null() {
        return Ok(T::default());
    }
    serde_json::from_value(p).map_err(|e| invalid(format!("bad params: {e}")))
}

/// The `logbook.*` RPC methods.
pub fn dispatch(
    v: &Vault,
    method: &str,
    p: Value,
) -> std::result::Result<Value, crate::rpc::RpcError> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct IdP {
        id: String,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct InitP {
        dir: String,
        packs: Vec<String>,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct FmtP {
        at: Option<String>,
        check: bool,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct NoteP {
        path: String,
        depth: Option<String>,
    }
    let answer = || -> Result<Value> {
        if let Some(read) = dispatch_read(v, method, p.clone()) {
            return read;
        }
        Ok(match method {
            "logbook.init" => {
                let p: InitP = params(p)?;
                json!({ "files": v.logbook_init(&p.dir, &p.packs)? })
            }
            "logbook.new" => ser(&v.logbook_new(&params::<NewP>(p)?)?),
            "logbook.derive" => {
                let p: NewP = params(p)?;
                if p.parent.is_none() {
                    return Err(invalid("name the parent entity to derive from"));
                }
                ser(&v.logbook_new(&p)?)
            }
            "logbook.seal" => ser(&v.logbook_seal(&params::<IdP>(p)?.id)?),
            // The tokens of sealed entries still waiting for one (OX-164): `ids`, or all.
            "logbook.timestamp" => {
                #[derive(Deserialize, Default)]
                #[serde(default)]
                struct StampP {
                    at: Option<String>,
                    ids: Vec<String>,
                }
                let p: StampP = params(p)?;
                ser(&v.logbook_timestamp(p.at.as_deref(), &p.ids)?)
            }
            "logbook.supersede" => ser(&v.logbook_supersede(&params::<SupersedeP>(p)?)?),
            "logbook.attach" => ser(&v.logbook_attach(&params::<AttachP>(p)?)?),
            // Plate import (OX-165): what a file would make, and making it.
            "logbook.import_preview" => {
                v.logbook_import_preview(&params::<super::import::ImportP>(p)?)?
            }
            "logbook.import" => ser(&v.logbook_import(&params::<super::import::ImportP>(p)?)?),
            "logbook.lfs" => {
                let p: At = params(p)?;
                v.logbook_lfs(p.at.as_deref())?
            }
            "logbook.fmt" => {
                let p: FmtP = params(p)?;
                json!({ "paths": v.logbook_fmt(p.at.as_deref(), p.check)? })
            }
            // For the editor (OX-161): the note's record bar, or null for a note that is no
            // record; and the log of a note outside any logbook (OX-155).
            "logbook.bar" => ser(&v.logbook_bar(&params::<NoteP>(p)?.path)?),
            "logbook.blob" => {
                #[derive(Deserialize, Default)]
                #[serde(default)]
                struct BlobP {
                    address: String,
                    from: String,
                }
                let p: BlobP = params(p)?;
                ser(&v.logbook_blob(&p.address, &p.from)?)
            }
            "logbook.packs" => json!(
                ox_logbook::packs::PACKS
                    .iter()
                    .map(|p| json!({ "name": p.name, "description": p.description }))
                    .collect::<Vec<_>>()
            ),
            "logbook.note_log" => {
                let p: NoteP = params(p)?;
                let depth = parse_depth(p.depth.as_deref())?.unwrap_or(Depth::N(0));
                ser(&v.note_log(&p.path, depth))
            }
            other => return Err(Error::NotFound(format!("method {other}"))),
        })
    };
    answer().map_err(crate::rpc::RpcError::from)
}

fn ser<T: Serialize>(x: &T) -> Value {
    serde_json::to_value(x).unwrap_or(Value::Null)
}
