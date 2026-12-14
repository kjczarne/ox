//! The gate (OX-145 to OX-153): the rules of `docs/format-spec.md` for one record, for a change
//! to one file, and for a tree. `source` adds a range of commits. Every problem names its rule.

use crate::Logbook;
use crate::canon;
use crate::config;
use crate::frontmatter;
use crate::hash;
use crate::id;
use crate::kinds::{self, ENTITY_LOCKED, Kind, RecordType, ValueType};
use crate::record::{self, Parsed, Record};
use crate::rules::{Problem, Rule, Severity};
use crate::tree::{Records, Row, Tree};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::LazyLock;

/// Where timestamp tokens are kept, under a logbook's root.
pub const TIMESTAMPS: &str = ".logbook/timestamps";

/// The rules whose problems make Ox refuse a save: they protect what never changes.
pub const REFUSING: &[Rule] = &[
    Rule::SealedChanged,
    Rule::SealedDeleted,
    Rule::LockedKey,
    Rule::SchemaChanged,
    Rule::TimestampChanged,
];

static DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})(\.[0-9]+)?(Z|[+-]([0-9]{2}):([0-9]{2}))$",
    )
    .unwrap()
});

/// Whether `s` is an entry's `date`: an RFC 3339 date and time, with seconds and an offset.
pub fn is_date(s: &str) -> bool {
    let Some(c) = DATE.captures(s) else {
        return false;
    };
    let n = |i: usize| {
        c.get(i)
            .map_or(0, |m| m.as_str().parse::<u32>().unwrap_or(u32::MAX))
    };
    let (y, mo, d) = (n(1), n(2), n(3));
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match mo {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d) && n(4) <= 23 && n(5) <= 59 && n(6) <= 60 && n(9) <= 23 && n(10) <= 59
}

/// The rule for a schema problem, by where it is.
fn rule_for(pointer: &str) -> Rule {
    match pointer.split('/').nth(1).unwrap_or("") {
        "status" => Rule::Status,
        "date" => Rule::Date,
        "recorded_by" => Rule::RecordedBy,
        "subjects" => Rule::Subjects,
        "results" => Rule::Results,
        "results_table" => Rule::ResultsTable,
        "supersedes" | "reason" => Rule::Supersedes,
        "produces" | "produced_by" => Rule::Produces,
        "derived_from" if pointer.ends_with("/relation") => Rule::RelationUnknown,
        _ => Rule::Schema,
    }
}

/// Whether a record is an entity or an entry: by its kind, or, for an unknown kind, by its keys.
fn type_of(lb: &Logbook, kind_name: &str, fm: Option<&Map<String, Value>>) -> Option<RecordType> {
    lb.kinds.record_type(kind_name).or_else(|| {
        let fm = fm?;
        if fm.contains_key("status") {
            Some(RecordType::Entry)
        } else if fm.contains_key("identity") {
            Some(RecordType::Entity)
        } else {
            None
        }
    })
}

fn named(row: &Row) -> String {
    match &row.label {
        Some(l) => format!("{} ({l})", row.id),
        None => row.id.clone(),
    }
}

fn list(items: &[String]) -> String {
    items
        .iter()
        .map(|s| format!("`{s}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

struct Check<'a> {
    lb: &'a Logbook,
    recs: &'a dyn Records,
    rec: &'a Record,
    out: Vec<Problem>,
}

impl Check<'_> {
    fn at(&mut self, rule: Rule, pointer: &str, msg: impl Into<String>) -> &mut Problem {
        let line = self.rec.line_of(pointer).unwrap_or(0);
        let mut p = Problem::new(rule, &self.rec.path, msg).at(line, 0);
        if !pointer.is_empty() {
            p = p.pointer(pointer);
        }
        self.out.push(p);
        self.out.last_mut().unwrap()
    }

    fn fm(&self) -> &Map<String, Value> {
        &self.rec.fm
    }

    fn str_at(&self, key: &str) -> Option<&str> {
        self.rec.fm.get(key).and_then(Value::as_str)
    }

    fn items(&self, key: &str) -> Vec<Value> {
        self.rec
            .fm
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }

    /// A reference at `ptr` to `id`: it must name a record (LB207) of type `want` (LB208), of
    /// one of `kinds` when any are given (else `wrong_kind`).
    fn target(
        &mut self,
        ptr: &str,
        id: &str,
        want: RecordType,
        kinds: &[String],
        wrong_kind: Rule,
        what: &str,
    ) -> Option<Row> {
        let Some(row) = self.recs.get(id) else {
            self.at(
                Rule::ReferenceUnresolved,
                ptr,
                format!("no record has the ID `{id}`"),
            );
            return None;
        };
        match type_of(self.lb, row.kind_name(), None) {
            Some(t) if t != want => {
                self.at(
                    Rule::ReferenceKind,
                    ptr,
                    format!(
                        "{} is an {}: {what} is an {}",
                        named(&row),
                        t.as_str(),
                        want.as_str()
                    ),
                );
                return None;
            }
            _ => {}
        }
        if !kinds.is_empty() && !kinds.iter().any(|k| k == row.kind_name()) {
            self.at(
                wrong_kind,
                ptr,
                format!(
                    "{} is a `{}`; {what} is one of {}",
                    named(&row),
                    row.kind_name(),
                    list(kinds)
                ),
            );
        }
        Some(row)
    }

    fn recorded_by(&mut self) {
        let Some(Value::Object(m)) = self.fm().get("recorded_by").cloned() else {
            return;
        };
        let has = |k: &str| {
            m.get(k)
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
        };
        match m.get("type").and_then(Value::as_str) {
            Some("human") => {
                if !has("user") {
                    self.at(
                        Rule::RecordedBy,
                        "/recorded_by",
                        "a person's record names them: add `user`",
                    );
                }
                for k in ["agent", "model", "on_behalf_of"] {
                    if m.contains_key(k) {
                        self.at(
                            Rule::RecordedBy,
                            &format!("/recorded_by/{k}"),
                            format!(
                                "`{k}` is for agents; this record is a person's (`type: human`)"
                            ),
                        );
                    }
                }
            }
            Some("agent") => {
                for (k, why) in [
                    ("agent", "the agent or tool"),
                    ("model", "its model and version"),
                    ("on_behalf_of", "the person it acts for"),
                ] {
                    if !has(k) {
                        self.at(
                            Rule::RecordedBy,
                            "/recorded_by",
                            format!("an agent's record names {why}: add `{k}`"),
                        );
                    }
                }
                if m.contains_key("user") {
                    self.at(
                        Rule::RecordedBy,
                        "/recorded_by/user",
                        "`user` is for people: an agent names its person in `on_behalf_of`",
                    );
                }
            }
            _ => {}
        }
    }

    fn entity(&mut self, kind: &Kind) {
        let me = self.rec.id.clone();
        if let Some(identity) = self.fm().get("identity").filter(|v| v.is_object()).cloned() {
            let computed = hash::identity_hash(&identity);
            match identity.get("identity_hash").and_then(Value::as_str) {
                None => {
                    self.at(
                        Rule::IdentityHash,
                        "/identity",
                        "`identity.identity_hash` is missing: `ox logbook fmt` fills it in",
                    );
                }
                Some(h) if h != computed => {
                    self.at(
                        Rule::IdentityHash,
                        "/identity/identity_hash",
                        format!(
                            "the identity hashes to {computed}, not {h}. An identity never changes once the entity is made; `ox logbook fmt` sets the hash of a new one"
                        ),
                    );
                }
                _ => {}
            }
            let mut earlier: Vec<String> = self
                .recs
                .with_identity(&kind.name, &computed)
                .iter()
                .filter(|r| id::minted_before(&r.id, &me))
                .map(named)
                .collect();
            earlier.dedup();
            if !earlier.is_empty() {
                self.at(
                    Rule::IdentityDuplicate,
                    "/identity",
                    format!(
                        "{} has the same identity: an entity is made once. Use it, or derive a new entity from it",
                        earlier.join(", ")
                    ),
                );
            }
        }
        for (i, item) in self.items("derived_from").iter().enumerate() {
            let ptr = format!("/derived_from/{i}");
            if kind.relations.is_empty() {
                self.at(
                    Rule::RelationUnknown,
                    &format!("{ptr}/relation"),
                    format!(
                        "`{}` lists no relations, so its entities are derived from nothing",
                        kind.kind_ref()
                    ),
                );
            }
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            if id == me {
                self.at(
                    Rule::ReferenceKind,
                    &format!("{ptr}/id"),
                    "an entity can't be derived from itself",
                );
                continue;
            }
            self.target(
                &format!("{ptr}/id"),
                id,
                RecordType::Entity,
                &[],
                Rule::ReferenceKind,
                "a parent",
            );
        }
        if let Some(by) = self.str_at("produced_by").map(str::to_string)
            && let Some(row) = self.target(
                "/produced_by",
                &by,
                RecordType::Entry,
                &[],
                Rule::ReferenceKind,
                "what produced it",
            )
            && !row.refs_under("produces").any(|p| p == me)
        {
            self.at(
                Rule::Produces,
                "/produced_by",
                format!("{} doesn't list this entity under `produces`", named(&row)),
            );
        }
    }

    fn entry(&mut self, kind: &Kind) {
        let me = self.rec.id.clone();
        if let Some(d) = self.str_at("date")
            && !is_date(d)
        {
            let d = d.to_string();
            self.at(
                Rule::Date,
                "/date",
                format!(
                    "`{d}` is not a date and time with its offset: write it as \"2026-11-20T14:30:00-05:00\""
                ),
            );
        }
        // Subjects.
        let mut seen = HashSet::new();
        let mut subjects = HashSet::new();
        for (i, s) in self.items("subjects").iter().enumerate() {
            let ptr = format!("/subjects/{i}/ref");
            let Some(id) = s.get("ref").and_then(Value::as_str) else {
                continue;
            };
            subjects.insert(id.to_string());
            let role = s.get("role").and_then(Value::as_str).unwrap_or("");
            if !seen.insert((id.to_string(), role.to_string())) {
                self.at(
                    Rule::Subjects,
                    &ptr,
                    format!(
                        "`{id}` is a subject twice{}",
                        if role.is_empty() {
                            String::new()
                        } else {
                            format!(" as `{role}`")
                        }
                    ),
                );
                continue;
            }
            self.target(
                &ptr,
                id,
                RecordType::Entity,
                &kind.subjects.kinds,
                Rule::Subjects,
                "a subject",
            );
        }
        // The protocol.
        if let Some(p) = self.str_at("protocol").map(str::to_string) {
            self.target(
                "/protocol",
                &p,
                RecordType::Entity,
                &kind.protocol.kinds,
                Rule::ReferenceKind,
                "a protocol",
            );
        }
        // What it produced.
        let mut produced = HashSet::new();
        for (i, p) in self.items("produces").iter().enumerate() {
            let ptr = format!("/produces/{i}");
            let Some(id) = p.as_str() else {
                continue;
            };
            if !produced.insert(id.to_string()) {
                self.at(Rule::Produces, &ptr, format!("`{id}` is listed twice"));
                continue;
            }
            if kind.produces.is_empty() {
                self.at(
                    Rule::Produces,
                    &ptr,
                    format!("`{}` entries produce nothing", kind.kind_ref()),
                );
                continue;
            }
            if let Some(row) = self.target(
                &ptr,
                id,
                RecordType::Entity,
                &kind.produces,
                Rule::Produces,
                "what it produces",
            ) && !row.refs_under("produced_by").any(|b| b == me)
            {
                self.at(
                    Rule::Produces,
                    &ptr,
                    format!("{}'s `produced_by` is not this entry", named(&row)),
                );
            }
        }
        // Corrections.
        let reason = self.str_at("reason").is_some_and(|r| !r.trim().is_empty());
        match self.str_at("supersedes").map(str::to_string) {
            Some(t) => {
                if !reason {
                    self.at(
                        Rule::Supersedes,
                        "/supersedes",
                        "a correction says why: add `reason`",
                    );
                }
                if t == me {
                    self.at(
                        Rule::Supersedes,
                        "/supersedes",
                        "an entry can't supersede itself",
                    );
                } else if let Some(row) = self.target(
                    "/supersedes",
                    &t,
                    RecordType::Entry,
                    &[],
                    Rule::ReferenceKind,
                    "what it supersedes",
                ) {
                    if !row.is_sealed() {
                        self.at(
                            Rule::Supersedes,
                            "/supersedes",
                            format!(
                                "{} is a draft: edit it rather than supersede it",
                                named(&row)
                            ),
                        );
                    }
                    if row.kind_name() != self.rec.kind_name() {
                        self.at(
                            Rule::Supersedes,
                            "/supersedes",
                            format!(
                                "{} is a `{}` entry: a correction is of the same kind",
                                named(&row),
                                row.kind_name()
                            ),
                        );
                    }
                    if self.rec.is_sealed() {
                        let mut before: Vec<String> = self
                            .recs
                            .referring(&t, "supersedes")
                            .iter()
                            .filter(|r| r.is_sealed() && id::minted_before(&r.id, &me))
                            .map(named)
                            .collect();
                        before.dedup();
                        if !before.is_empty() {
                            self.at(
                                Rule::Supersedes,
                                "/supersedes",
                                format!(
                                    "`{t}` is already superseded by {}: supersede that entry instead",
                                    before.join(", ")
                                ),
                            );
                        }
                    }
                }
            }
            None if reason => {
                self.at(
                    Rule::Supersedes,
                    "/reason",
                    "`reason` explains a correction: it goes with `supersedes`",
                );
            }
            None => {}
        }
        // Results.
        for (i, r) in self.items("results").iter().enumerate() {
            let ptr = format!("/results/{i}");
            if let Some(s) = r.get("subject").and_then(Value::as_str)
                && !subjects.contains(s)
            {
                self.at(
                    Rule::Results,
                    &format!("{ptr}/subject"),
                    format!("`{s}` is not a subject of this entry"),
                );
            }
            let Some((name, m)) = r
                .get("measure")
                .and_then(Value::as_str)
                .and_then(|n| kind.measures.get_key_value(n))
            else {
                continue;
            };
            if let Some(u) = r.get("unit").and_then(Value::as_str)
                && u != m.unit
            {
                self.at(
                    Rule::Results,
                    &format!("{ptr}/unit"),
                    format!("`{name}` is in `{}`, not `{u}`", m.unit),
                );
            }
            let v = r.get("value").cloned().unwrap_or(Value::Null);
            let ok_type = match m.value_type {
                ValueType::Number => v.is_number(),
                ValueType::String => v.is_string(),
                ValueType::Boolean => v.is_boolean(),
            };
            let vp = format!("{ptr}/value");
            if !ok_type {
                let want = match m.value_type {
                    ValueType::Number => "a number",
                    ValueType::String => "text",
                    ValueType::Boolean => "true or false",
                };
                self.at(Rule::Results, &vp, format!("`{name}` is {want}"));
            } else if let Some(x) = v.as_f64() {
                if let Some(min) = m.min
                    && x < min
                {
                    self.at(
                        Rule::Results,
                        &vp,
                        format!("`{name}` is at least {min}, not {x}"),
                    );
                }
                if let Some(max) = m.max
                    && x > max
                {
                    self.at(
                        Rule::Results,
                        &vp,
                        format!("`{name}` is at most {max}, not {x}"),
                    );
                }
            }
        }
        if self.fm().contains_key("results_table") && kind.results_row.is_none() {
            self.at(
                Rule::ResultsTable,
                "/results_table",
                format!("`{}` entries have no result table", kind.kind_ref()),
            );
        }
    }

    fn links(&mut self, entry: bool) {
        let sealed = entry && self.rec.is_sealed();
        for l in self.rec.links.clone() {
            let place = |p: Problem| p.at(l.line, 0);
            if l.is_id() {
                if sealed && self.recs.get(&l.target).is_none() {
                    self.out.push(place(Problem::new(
                        Rule::LinkDangling,
                        &self.rec.path,
                        format!("[[{}]] names no record", l.target),
                    )));
                }
                continue;
            }
            if l.has_folder() {
                let mut p = Problem::new(
                    Rule::LinkFolder,
                    &self.rec.path,
                    format!(
                        "`{}` names a folder: link by the file's name alone, so moving the file never breaks the link",
                        l.target
                    ),
                );
                if sealed {
                    p = p.severity(Severity::Error);
                }
                self.out.push(place(p));
            }
            if sealed && !self.recs.resolves(&l.target, &self.rec.path) {
                self.out.push(place(Problem::new(
                    Rule::LinkDangling,
                    &self.rec.path,
                    format!(
                        "`{}` names no file: was it renamed or deleted outside Ox?",
                        l.target
                    ),
                )));
            }
        }
    }
}

/// A record's problems, against its logbook's kinds and its other records.
pub fn check_record(lb: &Logbook, recs: &dyn Records, rec: &Record) -> Vec<Problem> {
    let mut c = Check {
        lb,
        recs,
        rec,
        out: Vec::new(),
    };
    if !id::is_id(&rec.id) {
        c.at(
            Rule::IdFormat,
            "/id",
            format!(
                "`{}` is not an ID: a prefix of capitals and digits, `-`, and a ULID (`ox logbook new` mints one)",
                rec.id
            ),
        );
    }
    let others: Vec<String> = recs
        .paths(&rec.id)
        .into_iter()
        .filter(|p| *p != rec.path)
        .collect();
    if !others.is_empty() {
        c.at(
            Rule::IdDuplicate,
            "/id",
            format!(
                "{} also has the ID `{}`: an ID is never reused",
                list(&others),
                rec.id
            ),
        );
    }
    if !rec.canonical {
        c.at(
            Rule::NotCanonical,
            "",
            "not in canonical form: `ox logbook fmt` rewrites it (saving it in Ox does too)",
        );
    }
    let kind = match lb.kinds.resolve(&rec.kind) {
        Ok(k) => k,
        Err(msg) => {
            c.at(Rule::KindUnknown, "/kind", msg);
            c.recorded_by();
            let entry = type_of(lb, rec.kind_name(), Some(&rec.fm)) == Some(RecordType::Entry);
            c.links(entry);
            return c.out;
        }
    };
    if let Some(p) = id::prefix_of(&rec.id)
        && p != kind.prefix
    {
        c.at(
            Rule::IdPrefix,
            "/id",
            format!(
                "`{}` IDs start `{}-`, not `{p}-`",
                kind.kind_ref(),
                kind.prefix
            ),
        );
    }
    for v in kind.validate(&Value::Object(rec.fm.clone())) {
        if v.pointer == "/id" {
            continue; // LB201 says it better.
        }
        let rule = rule_for(&v.pointer);
        c.at(rule, &v.pointer, v.message);
    }
    c.recorded_by();
    match kind.record_type {
        RecordType::Entity => c.entity(kind),
        RecordType::Entry => c.entry(kind),
    }
    c.links(kind.record_type == RecordType::Entry);
    c.out
}

fn is_sealed_entry(lb: &Logbook, r: &Record) -> bool {
    r.is_sealed() && type_of(lb, r.kind_name(), Some(&r.fm)) != Some(RecordType::Entity)
}

/// The value of a locked key, as compared: an identity without its hash.
fn locked_value(fm: &Map<String, Value>, key: &str) -> Option<Value> {
    let mut v = fm.get(key).cloned()?;
    if key == "identity"
        && let Some(m) = v.as_object_mut()
    {
        m.remove("identity_hash");
    }
    Some(v)
}

/// A change to a record: `old` as it was, and `new` as it is now (at any path), or `None` when it
/// is gone.
pub fn check_change(lb: &Logbook, old: &Record, new: Option<&Record>) -> Vec<Problem> {
    let mut out = Vec::new();
    if is_sealed_entry(lb, old) {
        match new {
            None => out.push(Problem::new(
                Rule::SealedDeleted,
                &old.path,
                format!("{} is sealed: a sealed entry is never deleted", old.id),
            )),
            Some(n) if n.hash != old.hash => out.push(
                Problem::new(
                    Rule::SealedChanged,
                    &n.path,
                    format!(
                        "{} is sealed and never changes: to correct it, supersede it with a new entry",
                        old.id
                    ),
                )
                .at(0, 0),
            ),
            Some(_) => {}
        }
        return out;
    }
    let entity = type_of(lb, old.kind_name(), Some(&old.fm)) == Some(RecordType::Entity);
    if let (true, Some(n)) = (entity, new) {
        for key in ENTITY_LOCKED {
            if locked_value(&old.fm, key) != locked_value(&n.fm, key) {
                let line = n.line_of(&format!("/{key}")).unwrap_or(0);
                out.push(
                    Problem::new(
                        Rule::LockedKey,
                        &n.path,
                        format!(
                            "`{key}` is locked: an entity's `{key}` never changes. To change what it is, derive a new entity from it"
                        ),
                    )
                    .at(line, 0)
                    .pointer(format!("/{key}")),
                );
            }
        }
    }
    out
}

/// A logbook-relative path's kind, if it is a kind file: `name@N`.
pub fn kind_of_file(path: &str) -> Option<String> {
    let rest = path.strip_prefix(kinds::SCHEMAS)?.strip_prefix('/')?;
    let mut parts = rest.split('/');
    let (_, name, file) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let v = file.strip_suffix(".yaml")?;
    Some(format!("{name}@{v}"))
}

/// A record's text as the Logbook writes it: an entity's identity hash filled in, and the
/// frontmatter in canonical form. Other files are returned as they are; a record that can't be
/// read is an error, for a person to fix.
pub fn format(lb: &Logbook, path: &str, text: &str) -> Result<String, Problem> {
    let r = match record::parse(path, text) {
        Parsed::NotRecord => return Ok(text.to_string()),
        Parsed::Broken { problem, .. } => return Err(problem),
        Parsed::Record(r) => r,
    };
    let mut fm = r.fm.clone();
    if type_of(lb, r.kind_name(), Some(&fm)) == Some(RecordType::Entity)
        && let Some(identity) = fm.get_mut("identity").and_then(Value::as_object_mut)
    {
        let h = hash::identity_hash(&Value::Object(identity.clone()));
        identity.insert("identity_hash".into(), Value::String(h));
    }
    let body = frontmatter::split(text).map_or("", |s| s.body);
    Ok(canon::document(&fm, body))
}

/// What Ox's check on save decides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Verdict {
    pub problems: Vec<Problem>,
    /// The save must not happen.
    pub refused: bool,
    /// The text to write instead (the canonical form), when it differs.
    pub text: Option<String>,
}

impl Verdict {
    fn decide(mut self, sealing: bool) -> Verdict {
        let protect = self.problems.iter().any(|p| REFUSING.contains(&p.rule));
        let sealing_with_errors = sealing && self.problems.iter().any(Problem::is_error);
        self.refused = protect || sealing_with_errors;
        self
    }
}

/// Ox's check before it writes `path` (relative to the logbook's root): the new text, and the
/// text on disk if there is one. Drafts and entities with problems are saved, with their
/// problems; what never changes is protected, and an entry is sealed only without errors.
pub fn check_save(
    lb: &Logbook,
    recs: &dyn Records,
    path: &str,
    old: Option<&str>,
    new: &str,
) -> Verdict {
    let mut v = Verdict::default();
    let changed = old.is_some_and(|o| o != new);
    if path == config::FILE {
        if let Err(e) = config::Config::parse(new) {
            v.problems.push(Problem::new(Rule::ConfigInvalid, path, e));
        }
        return v;
    }
    if path.starts_with(&format!("{}/", kinds::SCHEMAS)) {
        if let Some(k) = kind_of_file(path) {
            if let Err(p) = kinds::parse_kind(path, new, &lb.config) {
                v.problems.push(p);
            }
            if changed && let Some(row) = recs.using_kind(&k) {
                v.problems.push(Problem::new(
                    Rule::SchemaChanged,
                    path,
                    format!(
                        "`{k}` is used by {}: a kind never changes once used. Add its next version instead",
                        named(&row)
                    ),
                ));
            }
        }
        return v.decide(false);
    }
    if path.starts_with(&format!("{TIMESTAMPS}/")) {
        if changed {
            v.problems.push(Problem::new(
                Rule::TimestampChanged,
                path,
                "a timestamp token is written once and never changes",
            ));
        }
        return v.decide(false);
    }
    let old_rec = old.and_then(|o| match record::parse(path, o) {
        Parsed::Record(r) => Some(*r),
        _ => None,
    });
    let was_sealed = old_rec.as_ref().is_some_and(|o| is_sealed_entry(lb, o));
    // A sealed entry is never rewritten, not even into canonical form.
    let text = if was_sealed {
        new.to_string()
    } else {
        match format(lb, path, new) {
            Ok(t) => t,
            Err(p) => {
                v.problems.push(p);
                new.to_string()
            }
        }
    };
    match record::parse(path, &text) {
        Parsed::Record(r) => {
            v.problems.extend(check_record(lb, recs, &r));
            if let Some(o) = &old_rec {
                v.problems.extend(check_change(lb, o, Some(&r)));
            }
            if text != new {
                v.text = Some(text);
            }
            let sealing = is_sealed_entry(lb, &r) && !was_sealed;
            v.decide(sealing)
        }
        Parsed::Broken { problem, .. } => {
            if v.problems.is_empty() {
                v.problems.push(problem);
            }
            if let Some(o) = &old_rec
                && was_sealed
            {
                v.problems
                    .extend(check_change(lb, o, None).into_iter().map(|mut p| {
                        p.rule = Rule::SealedChanged;
                        p.name = Rule::SealedChanged.name();
                        p.path = path.to_string();
                        p
                    }));
            }
            v.decide(false)
        }
        Parsed::NotRecord => {
            if let Some(o) = &old_rec
                && was_sealed
            {
                v.problems.push(Problem::new(
                    Rule::SealedChanged,
                    path,
                    format!(
                        "{} is sealed and never changes, nor stops being a record",
                        o.id
                    ),
                ));
            }
            v.decide(false)
        }
    }
}

/// Ox's check before it deletes `path` (or moves it to the trash).
pub fn check_delete(lb: &Logbook, recs: &dyn Records, path: &str, old: &str) -> Verdict {
    let mut v = Verdict::default();
    if let Some(k) = kind_of_file(path) {
        if let Some(row) = recs.using_kind(&k) {
            v.problems.push(Problem::new(
                Rule::SchemaChanged,
                path,
                format!(
                    "`{k}` is used by {}: a kind file a record uses is never deleted",
                    named(&row)
                ),
            ));
        }
    } else if path.starts_with(&format!("{TIMESTAMPS}/")) {
        v.problems.push(Problem::new(
            Rule::TimestampChanged,
            path,
            "a timestamp token is never deleted",
        ));
    } else if let Parsed::Record(r) = record::parse(path, old) {
        v.problems.extend(check_change(lb, &r, None));
    }
    v.decide(false)
}

/// Every problem in a logbook's files, read into a tree: the config and kinds, records that
/// can't be read, and every record's rules.
pub fn check_tree(lb: &Logbook, tree: &Tree) -> Vec<Problem> {
    let mut out = lb.problems.clone();
    out.extend(tree.broken.iter().map(|b| b.problem.clone()));
    for r in &tree.records {
        out.extend(check_record(lb, tree, r));
    }
    sort(&mut out);
    out
}

/// Problems in file order: by path, then line, then code.
pub fn sort(problems: &mut [Problem]) {
    problems.sort_by(|a, b| {
        (&a.path, a.line, a.rule.code(), &a.message).cmp(&(
            &b.path,
            b.line,
            b.rule.code(),
            &b.message,
        ))
    });
}

#[cfg(test)]
mod tests;
