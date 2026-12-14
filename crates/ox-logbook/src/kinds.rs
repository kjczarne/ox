//! Kinds: what a logbook's records may be (OX-146, Hydrox's FR-1 and FR-2).
//!
//! A kind is one YAML file per version, `.logbook/schemas/entity/<name>/<N>.yaml` or
//! `.logbook/schemas/entry/<name>/<N>.yaml`, and a record names it as `kind: <name>@<N>`. A kind
//! file holds a few keys of the Logbook's own (an entity's ID prefix and relations; an entry's
//! subjects, measures and what it may produce) around JSON Schemas (2020-12) for the parts that
//! vary by kind: an entity's `identity` and `properties`, an entry's `params` and the rows of its
//! result table. From it the registry generates one schema for a record's whole frontmatter,
//! which the gate validates against and which Ox offers for completion and hover.
//!
//! `docs/format-spec.md` describes the file format; the starter packs (`packs.rs`) are examples.

use crate::config::Config;
use crate::hash;
use crate::id;
use crate::rules::{Problem, Rule};
use crate::yaml;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

/// Where kind files live, under a logbook's root.
pub const SCHEMAS: &str = ".logbook/schemas";

/// The keys of an entity that never change once it is made (Hydrox's FR-7): changing what an
/// entity is means a new entity, `derived_from` this one.
pub const ENTITY_LOCKED: &[&str] = &["id", "kind", "identity", "derived_from", "produced_by"];

/// The qualifiers a result may carry.
pub const QUALIFIERS: &[&str] = &["=", "<", ">", "<=", ">=", "~"];

static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9_]{0,63}$").unwrap());
static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[1-9][0-9]{0,5}$").unwrap());

/// The two kinds of record.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "lowercase")]
pub enum RecordType {
    /// A thing with a permanent ID.
    Entity,
    /// What happened to entities; sealed, it never changes.
    Entry,
}

impl RecordType {
    pub fn as_str(self) -> &'static str {
        match self {
            RecordType::Entity => "entity",
            RecordType::Entry => "entry",
        }
    }

    fn from_dir(s: &str) -> Option<RecordType> {
        match s {
            "entity" => Some(RecordType::Entity),
            "entry" => Some(RecordType::Entry),
            _ => None,
        }
    }
}

/// Split `name@N` into the name and the version.
pub fn parse_ref(kind: &str) -> Option<(&str, u32)> {
    let (name, v) = kind.split_once('@')?;
    if !NAME.is_match(name) || !VERSION.is_match(v) {
        return None;
    }
    Some((name, v.parse().ok()?))
}

/// Whether `s` can name a kind.
pub fn is_name(s: &str) -> bool {
    NAME.is_match(s)
}

/// What an entry kind allows as subjects.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Subjects {
    /// Entity kinds, by name (any version). Empty: any entity.
    pub kinds: Vec<String>,
    /// The roles a subject may have. Empty: any, or none.
    pub roles: Vec<String>,
    /// The fewest subjects an entry has.
    pub min: u32,
    /// The most, if limited.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
}

impl Default for Subjects {
    fn default() -> Self {
        Subjects {
            kinds: Vec::new(),
            roles: Vec::new(),
            min: 1,
            max: None,
        }
    }
}

/// What an entry kind allows as its protocol.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Protocol {
    /// Entity kinds, by name. Empty: any entity.
    pub kinds: Vec<String>,
    /// Whether an entry must name one.
    pub required: bool,
}

/// The type of a measure's values.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ValueType {
    #[default]
    Number,
    String,
    Boolean,
}

/// A measure an entry kind records: its unit, and the range of its values.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Measure {
    /// The unit every value is in (UCUM where one exists; `1` for none).
    pub unit: String,
    #[serde(default, rename = "type")]
    pub value_type: ValueType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EntityFile {
    title: Option<String>,
    description: Option<String>,
    prefix: String,
    #[serde(default)]
    relations: Vec<String>,
    identity: Option<Value>,
    properties: Option<Value>,
    #[serde(rename = "$defs")]
    defs: Option<Map<String, Value>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryFile {
    title: Option<String>,
    description: Option<String>,
    prefix: Option<String>,
    #[serde(default)]
    subjects: Subjects,
    #[serde(default)]
    protocol: Protocol,
    params: Option<Value>,
    #[serde(default)]
    measures: BTreeMap<String, Measure>,
    results_row: Option<Value>,
    #[serde(default)]
    produces: Vec<String>,
    #[serde(rename = "$defs")]
    defs: Option<Map<String, Value>>,
}

/// One version of one kind.
#[derive(Clone)]
pub struct Kind {
    pub name: String,
    pub version: u32,
    pub record_type: RecordType,
    /// The kind file, relative to the logbook's root.
    pub file: String,
    /// The SHA-256 of the kind file's bytes.
    pub hash: String,
    pub title: Option<String>,
    pub description: Option<String>,
    /// The prefix of the IDs of its records.
    pub prefix: String,
    /// An entity's allowed `derived_from` relations.
    pub relations: Vec<String>,
    /// An entity's `identity` schema, as written.
    pub identity: Value,
    /// An entity's `properties` schema, as written.
    pub properties: Value,
    pub subjects: Subjects,
    pub protocol: Protocol,
    /// An entry's `params` schema, as written.
    pub params: Value,
    pub measures: BTreeMap<String, Measure>,
    /// The schema of one row of an entry's result table, when it may have one.
    pub results_row: Option<Value>,
    /// The entity kinds an entry may produce, by name.
    pub produces: Vec<String>,
    /// Shared definitions, `#/$defs/…` from any of the schemas above.
    pub defs: Map<String, Value>,
    /// The schema of a record's whole frontmatter, which the gate validates against.
    pub schema: Value,
    validator: jsonschema::Validator,
    row_validator: Option<jsonschema::Validator>,
}

impl std::fmt::Debug for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kind")
            .field("kind", &self.kind_ref())
            .field("record_type", &self.record_type)
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

/// A schema's complaint about a value: where (a JSON pointer) and what.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Violation {
    pub pointer: String,
    pub message: String,
}

impl Kind {
    /// `name@N`.
    pub fn kind_ref(&self) -> String {
        format!("{}@{}", self.name, self.version)
    }

    /// The frontmatter's problems against the kind's schema. An entity's `identity_hash` is not
    /// part of its identity schema, and is checked by the gate.
    pub fn validate(&self, fm: &Value) -> Vec<Violation> {
        let stripped;
        let fm = match fm.pointer("/identity/identity_hash") {
            Some(_) if self.record_type == RecordType::Entity => {
                let mut c = fm.clone();
                if let Some(id) = c.get_mut("identity").and_then(Value::as_object_mut) {
                    id.remove("identity_hash");
                }
                stripped = c;
                &stripped
            }
            _ => fm,
        };
        violations(&self.validator, fm)
    }

    /// A result-table row's problems against the kind's row schema.
    pub fn validate_row(&self, row: &Value) -> Vec<Violation> {
        match &self.row_validator {
            Some(v) => violations(v, row),
            None => vec![Violation {
                pointer: String::new(),
                message: format!("{} has no result table", self.kind_ref()),
            }],
        }
    }

    /// The columns of the kind's result table, from its row schema's `properties`, and those
    /// it requires.
    pub fn row_columns(&self) -> Option<(Vec<String>, Vec<String>)> {
        let row = self.results_row.as_ref()?;
        let row = resolve_local(row, &self.defs);
        let cols = row
            .get("properties")
            .and_then(Value::as_object)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        let req = row
            .get("required")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        Some((cols, req))
    }

    /// The schema Ox offers in the editor: the validation schema, with `identity_hash` in an
    /// entity's identity, described.
    pub fn editor_schema(&self) -> Value {
        let mut s = self.schema.clone();
        if self.record_type == RecordType::Entity
            && let Some(id) = s.pointer_mut("/properties/identity")
        {
            inject_identity_hash(id);
        }
        s
    }

    /// The keys a record of this kind may never change, sealed or not.
    pub fn locked_keys(&self) -> &'static [&'static str] {
        match self.record_type {
            RecordType::Entity => ENTITY_LOCKED,
            RecordType::Entry => &[],
        }
    }
}

/// `#/$defs/name`, followed once, for reading a schema's shape (not for validating).
fn resolve_local<'a>(s: &'a Value, defs: &'a Map<String, Value>) -> &'a Value {
    match s.get("$ref").and_then(Value::as_str) {
        Some(r) => r
            .strip_prefix("#/$defs/")
            .and_then(|n| defs.get(n))
            .unwrap_or(s),
        None => s,
    }
}

fn inject_identity_hash(identity: &mut Value) {
    if identity == &Value::Bool(true) {
        *identity = json!({"type": "object"});
    }
    if let Some(o) = identity.as_object_mut() {
        let props = o
            .entry("properties")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(p) = props.as_object_mut() {
            p.insert(
                "identity_hash".into(),
                json!({
                    "type": "string",
                    "pattern": "^sha256:[0-9a-f]{64}$",
                    "description": "The SHA-256 of the identity's canonical JSON, without this key. `ox logbook fmt` fills it in."
                }),
            );
        }
    }
}

fn violations(v: &jsonschema::Validator, instance: &Value) -> Vec<Violation> {
    use jsonschema::error::ValidationErrorKind as K;
    let mut out: Vec<Violation> = v
        .iter_errors(instance)
        .map(|e| {
            let pointer = e.instance_path().as_str().to_string();
            match e.kind() {
                K::Required { property } => {
                    let key = property.as_str().unwrap_or("").to_string();
                    let p = format!("{pointer}/{}", yaml::pointer_token(&key));
                    // Placed at the missing key, so it is reported under that key's rule; its
                    // line is the mapping's.
                    Violation {
                        message: format!("`{}` is required", p.trim_start_matches('/')),
                        pointer: p,
                    }
                }
                K::AdditionalProperties { unexpected } => {
                    let first = unexpected.first().cloned().unwrap_or_default();
                    Violation {
                        message: format!(
                            "unexpected key{} {}",
                            if unexpected.len() == 1 { "" } else { "s" },
                            unexpected
                                .iter()
                                .map(|k| format!("`{k}`"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        pointer: format!("{pointer}/{}", yaml::pointer_token(&first)),
                    }
                }
                _ => {
                    let at = pointer.trim_start_matches('/');
                    let msg = e.to_string();
                    Violation {
                        message: if at.is_empty() {
                            msg
                        } else {
                            format!("`{at}`: {msg}")
                        },
                        pointer,
                    }
                }
            }
        })
        .collect();
    out.sort_by(|a, b| a.pointer.cmp(&b.pointer).then(a.message.cmp(&b.message)));
    out.dedup();
    out
}

/// A logbook's schemas never reach outside the logbook: a `$ref` to anything but the kind
/// file itself is refused, so the gate gives the same answer offline as online.
struct NoFetch;

impl jsonschema::Retrieve for NoFetch {
    fn retrieve(
        &self,
        uri: &jsonschema::Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        Err(format!(
            "{}: a kind's schemas may only refer to its own `$defs`",
            uri.as_str()
        )
        .into())
    }
}

fn compile(schema: &Value) -> Result<jsonschema::Validator, String> {
    jsonschema::options()
        .with_draft(jsonschema::Draft::Draft202012)
        .should_validate_formats(true)
        .with_retriever(NoFetch)
        .build(schema)
        .map_err(|e| e.to_string())
}

const DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

fn id_schema(description: &str) -> Value {
    json!({"type": "string", "pattern": id::PATTERN, "description": description})
}

fn nullable_id(description: &str) -> Value {
    json!({"type": ["string", "null"], "pattern": id::PATTERN, "description": description})
}

fn names_schema(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "string"}, "description": description})
}

fn recorded_by() -> Value {
    json!({
        "type": "object",
        "description": "Who recorded it: `{type: human, user}`, or `{type: agent, agent, model, on_behalf_of}`.",
        "required": ["type"],
        "additionalProperties": false,
        "properties": {
            "type": {"enum": ["human", "agent"]},
            "user": {"type": "string", "description": "The person, as the logbook knows them."},
            "agent": {"type": "string", "description": "The agent or tool."},
            "model": {"type": "string", "description": "The agent's model and version."},
            "on_behalf_of": {"type": "string", "description": "The person the agent acts for."}
        }
    })
}

fn or_object(s: Option<Value>) -> Value {
    s.unwrap_or_else(|| json!({"type": "object"}))
}

/// The default row of a result table: one result per row, in the shape of `results`.
fn default_row(measures: &BTreeMap<String, Measure>) -> Value {
    json!({
        "type": "object",
        "required": ["subject", "measure", "value", "unit"],
        "additionalProperties": false,
        "properties": {
            "subject": {"type": "string", "pattern": id::PATTERN},
            "measure": {"enum": measures.keys().collect::<Vec<_>>()},
            "value": {"type": ["number", "string", "boolean"]},
            "unit": {"type": "string"},
            "qualifier": {"enum": QUALIFIERS},
            "derived": {"type": "boolean"},
            "provenance": {"type": "string"}
        }
    })
}

fn entity_schema(k: &Kind) -> Value {
    let relation = if k.relations.is_empty() {
        json!({"type": "string"})
    } else {
        json!({"enum": k.relations})
    };
    json!({
        "$schema": DIALECT,
        "title": k.title.clone().unwrap_or_else(|| k.name.clone()),
        "description": k.description.clone().unwrap_or_default(),
        "type": "object",
        "required": ["id", "kind", "recorded_by", "identity"],
        "additionalProperties": false,
        "properties": {
            "id": id_schema(&format!("The entity's permanent ID, `{}-` and a ULID.", k.prefix)),
            "kind": {"const": k.kind_ref(), "description": "The entity's kind and its version."},
            "label": {"type": "string", "description": "A short name for people; need not be unique."},
            "recorded_by": recorded_by(),
            "identity": k.identity,
            "derived_from": {
                "type": "array",
                "description": "The entities this one was made from, each with how.",
                "items": {
                    "type": "object",
                    "required": ["id", "relation"],
                    "additionalProperties": false,
                    "properties": {"id": id_schema("The parent entity."), "relation": relation}
                }
            },
            "produced_by": nullable_id("The entry that produced it."),
            "properties": k.properties,
            "aliases": names_schema("Other names for the entity."),
            "tags": names_schema("Tags.")
        },
        "$defs": k.defs
    })
}

fn entry_schema(k: &Kind) -> Value {
    let role = if k.subjects.roles.is_empty() {
        json!({"type": "string"})
    } else {
        json!({"enum": k.subjects.roles})
    };
    let mut subjects = json!({
        "type": "array",
        "description": "The entities the entry is about, each with its role.",
        "minItems": k.subjects.min,
        "items": {
            "type": "object",
            "required": ["ref"],
            "additionalProperties": false,
            "properties": {"ref": id_schema("An entity."), "role": role}
        }
    });
    if let Some(max) = k.subjects.max {
        subjects["maxItems"] = json!(max);
    }
    let measure = if k.measures.is_empty() {
        json!({"type": "string"})
    } else {
        json!({"enum": k.measures.keys().collect::<Vec<_>>()})
    };
    let mut results = json!({
        "type": "array",
        "description": "Results: one value of one measure for one subject each.",
        "items": {
            "type": "object",
            "required": ["subject", "measure", "value", "unit"],
            "additionalProperties": false,
            "properties": {
                "subject": id_schema("A subject of this entry."),
                "measure": measure,
                "value": {"type": ["number", "string", "boolean"]},
                "unit": {"type": "string"},
                "qualifier": {"enum": QUALIFIERS},
                "derived": {"type": "boolean", "description": "Calculated from other results, not measured."},
                "provenance": {"type": "string", "description": "Where the value comes from: a fit, a file, a cell."}
            }
        }
    });
    if k.measures.is_empty() {
        results["maxItems"] = json!(0);
    }
    let mut required = vec!["id", "kind", "status", "date", "recorded_by", "subjects"];
    if k.protocol.required {
        required.push("protocol");
    }
    json!({
        "$schema": DIALECT,
        "title": k.title.clone().unwrap_or_else(|| k.name.clone()),
        "description": k.description.clone().unwrap_or_default(),
        "type": "object",
        "required": required,
        "additionalProperties": false,
        "properties": {
            "id": id_schema(&format!("The entry's permanent ID, `{}-` and a ULID.", k.prefix)),
            "kind": {"const": k.kind_ref(), "description": "The entry's kind and its version."},
            "label": {"type": "string", "description": "A short title for people."},
            "status": {"enum": ["draft", "sealed"], "description": "`draft` while it is written; `sealed`, it never changes."},
            "date": {"type": "string", "description": "When it was done: an ISO 8601 date and time with its offset, quoted."},
            "recorded_by": recorded_by(),
            "protocol": nullable_id("The protocol followed."),
            "subjects": subjects,
            "params": k.params,
            "results": results,
            "results_table": {
                "type": "object",
                "description": "A table of results in the blob store.",
                "required": ["blob", "format", "columns_schema"],
                "additionalProperties": false,
                "properties": {
                    "blob": {"type": "string", "pattern": "^sha256:[0-9a-f]{64}$"},
                    "format": {"enum": ["csv"]},
                    "columns_schema": {"const": format!("{}#/results_row", k.kind_ref())}
                }
            },
            "attachments": {
                "type": "array",
                "description": "Files in the blob store.",
                "items": {
                    "type": "object",
                    "required": ["blob", "name"],
                    "additionalProperties": false,
                    "properties": {
                        "blob": {"type": "string", "pattern": "^sha256:[0-9a-f]{64}$"},
                        "name": {"type": "string"}
                    }
                }
            },
            "produces": {
                "type": "array",
                "description": "The entities this entry made, each with `produced_by` this entry.",
                "items": id_schema("An entity.")
            },
            "supersedes": nullable_id("The sealed entry this one corrects."),
            "reason": {"type": "string", "description": "Why this entry supersedes another."},
            "aliases": names_schema("Other names for the entry."),
            "tags": names_schema("Tags.")
        },
        "$defs": k.defs
    })
}

fn bad(file: &str, msg: impl Into<String>) -> Problem {
    Problem::new(Rule::SchemaInvalid, file, msg)
}

/// Read one kind file. `file` is its path under the logbook's root, which names the kind.
pub fn parse_kind(file: &str, text: &str, cfg: &Config) -> Result<Kind, Problem> {
    let rest = file
        .strip_prefix(SCHEMAS)
        .and_then(|r| r.strip_prefix('/'))
        .ok_or_else(|| bad(file, format!("kind files live under {SCHEMAS}/")))?;
    let parts: Vec<&str> = rest.split('/').collect();
    let (rt, name, version) = match parts.as_slice() {
        [t, n, v] => (*t, *n, *v),
        _ => {
            return Err(bad(
                file,
                "a kind file is `entity/<name>/<version>.yaml` or `entry/<name>/<version>.yaml`",
            ));
        }
    };
    let record_type = RecordType::from_dir(rt)
        .ok_or_else(|| bad(file, format!("`{rt}` is neither `entity` nor `entry`")))?;
    if !NAME.is_match(name) {
        return Err(bad(
            file,
            format!(
                "`{name}` can't name a kind: lower-case letters, digits and `_`, from a letter"
            ),
        ));
    }
    let version = version
        .strip_suffix(".yaml")
        .filter(|v| VERSION.is_match(v))
        .and_then(|v| v.parse::<u32>().ok())
        .ok_or_else(|| {
            bad(
                file,
                "the file's name is the kind's version: `1.yaml`, `2.yaml`…",
            )
        })?;
    let value = yaml::load(text).map_err(|mut p| {
        p.path = file.to_string();
        p
    })?;
    if !value.is_object() {
        return Err(bad(file, "a kind file is a mapping"));
    }
    let de = |e: serde_json::Error| bad(file, e.to_string());
    let mut k = Kind {
        name: name.to_string(),
        version,
        record_type,
        file: file.to_string(),
        hash: hash::sha256(text.as_bytes()),
        title: None,
        description: None,
        prefix: String::new(),
        relations: Vec::new(),
        identity: json!({"type": "object"}),
        properties: json!({"type": "object"}),
        subjects: Subjects::default(),
        protocol: Protocol::default(),
        params: json!({"type": "object"}),
        measures: BTreeMap::new(),
        results_row: None,
        produces: Vec::new(),
        defs: Map::new(),
        schema: Value::Null,
        validator: compile(&json!(true)).expect("the true schema compiles"),
        row_validator: None,
    };
    match record_type {
        RecordType::Entity => {
            let f: EntityFile = serde_json::from_value(value).map_err(de)?;
            k.title = f.title;
            k.description = f.description;
            k.prefix = f.prefix;
            k.relations = f.relations;
            k.identity = or_object(f.identity);
            k.properties = or_object(f.properties);
            k.defs = f.defs.unwrap_or_default();
            for r in &k.relations {
                if !NAME.is_match(r) {
                    return Err(bad(
                        file,
                        format!("`{r}` can't name a relation: lower-case letters, digits and `_`"),
                    ));
                }
            }
        }
        RecordType::Entry => {
            let f: EntryFile = serde_json::from_value(value).map_err(de)?;
            k.title = f.title;
            k.description = f.description;
            k.prefix = f.prefix.unwrap_or_else(|| cfg.ids.entry_prefix.clone());
            k.subjects = f.subjects;
            k.protocol = f.protocol;
            k.params = or_object(f.params);
            k.measures = f.measures;
            k.results_row = match f.results_row {
                Some(r) => Some(r),
                None if !k.measures.is_empty() => Some(default_row(&k.measures)),
                None => None,
            };
            k.produces = f.produces;
            k.defs = f.defs.unwrap_or_default();
            if let Some(max) = k.subjects.max
                && max < k.subjects.min
            {
                return Err(bad(file, "`subjects.max` is less than `subjects.min`"));
            }
            for (name, m) in &k.measures {
                if let (Some(a), Some(b)) = (m.min, m.max)
                    && a > b
                {
                    return Err(bad(
                        file,
                        format!("measure `{name}`: `min` is more than `max`"),
                    ));
                }
                if m.unit.trim().is_empty() {
                    return Err(bad(
                        file,
                        format!("measure `{name}` has no unit (write `1` for none)"),
                    ));
                }
            }
        }
    }
    if !id::is_prefix(&k.prefix) {
        return Err(bad(
            file,
            format!(
                "`{}` can't be an ID prefix: capital letters and digits, from a letter, at most 16",
                k.prefix
            ),
        ));
    }
    k.schema = match record_type {
        RecordType::Entity => entity_schema(&k),
        RecordType::Entry => entry_schema(&k),
    };
    k.validator =
        compile(&k.schema).map_err(|e| bad(file, format!("the schemas don't compile: {e}")))?;
    if let Some(row) = &k.results_row {
        let s = json!({"$schema": DIALECT, "$defs": k.defs, "allOf": [row]});
        k.row_validator = Some(
            compile(&s).map_err(|e| bad(file, format!("`results_row` doesn't compile: {e}")))?,
        );
    }
    Ok(k)
}

/// Every kind of a logbook.
#[derive(Clone, Default, Debug)]
pub struct Kinds {
    by_name: BTreeMap<String, BTreeMap<u32, Kind>>,
}

impl Kinds {
    /// Read kind files given as (path under the logbook's root, text). Files under
    /// `.logbook/schemas/` that aren't YAML (a README, say) are passed over. A kind file with
    /// problems is left out, and its problems returned.
    pub fn from_files<'a>(
        files: impl IntoIterator<Item = (&'a str, &'a str)>,
        cfg: &Config,
    ) -> (Kinds, Vec<Problem>) {
        let mut out = Kinds::default();
        let mut problems = Vec::new();
        let mut types: BTreeMap<String, RecordType> = BTreeMap::new();
        for (file, text) in files {
            if !(file.ends_with(".yaml") || file.ends_with(".yml") || file.ends_with(".json")) {
                continue;
            }
            match parse_kind(file, text, cfg) {
                Ok(k) => {
                    if let Some(t) = types.get(&k.name)
                        && *t != k.record_type
                    {
                        problems.push(bad(
                            file,
                            format!(
                                "`{}` is already an {} kind: a name is one or the other",
                                k.name,
                                t.as_str()
                            ),
                        ));
                        continue;
                    }
                    types.insert(k.name.clone(), k.record_type);
                    out.by_name
                        .entry(k.name.clone())
                        .or_default()
                        .insert(k.version, k);
                }
                Err(p) => problems.push(p),
            }
        }
        problems.extend(out.cross_check());
        (out, problems)
    }

    /// Read a logbook's kind files from disk.
    pub fn load(root: &Path, cfg: &Config) -> (Kinds, Vec<Problem>) {
        let mut files: Vec<(String, String)> = Vec::new();
        let mut problems = Vec::new();
        let dir = root.join(SCHEMAS);
        let mut stack = vec![dir.clone()];
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                let Ok(rel) = p.strip_prefix(root) else {
                    continue;
                };
                let rel = rel.to_string_lossy().replace('\\', "/");
                if p.is_dir() {
                    stack.push(p);
                } else {
                    match std::fs::read_to_string(&p) {
                        Ok(t) => files.push((rel, t)),
                        Err(e) => problems.push(bad(&rel, e.to_string())),
                    }
                }
            }
        }
        files.sort();
        let (kinds, more) =
            Kinds::from_files(files.iter().map(|(a, b)| (a.as_str(), b.as_str())), cfg);
        problems.extend(more);
        (kinds, problems)
    }

    /// What the kinds say of each other: entity kinds of different names have different
    /// prefixes, and what an entry kind names exists.
    fn cross_check(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        let mut prefixes: BTreeMap<&str, &str> = BTreeMap::new();
        for k in self.iter() {
            if k.record_type != RecordType::Entity {
                continue;
            }
            match prefixes.get(k.prefix.as_str()) {
                Some(other) if *other != k.name => problems.push(bad(
                    &k.file,
                    format!(
                        "the prefix `{}` is also `{other}`'s: each entity kind has its own",
                        k.prefix
                    ),
                )),
                _ => {
                    prefixes.insert(&k.prefix, &k.name);
                }
            }
        }
        for k in self.iter() {
            if k.record_type != RecordType::Entry {
                continue;
            }
            if let Some(other) = prefixes.get(k.prefix.as_str()) {
                problems.push(bad(
                    &k.file,
                    format!("the prefix `{}` is the entity kind `{other}`'s", k.prefix),
                ));
            }
            let named = k
                .subjects
                .kinds
                .iter()
                .map(|n| ("subjects.kinds", n))
                .chain(k.protocol.kinds.iter().map(|n| ("protocol.kinds", n)))
                .chain(k.produces.iter().map(|n| ("produces", n)));
            for (key, n) in named {
                if self.record_type(n) != Some(RecordType::Entity) {
                    problems.push(bad(
                        &k.file,
                        format!("`{key}` names `{n}`, which is not an entity kind here"),
                    ));
                }
            }
        }
        problems
    }

    /// The kind `name@N`.
    pub fn get(&self, kind: &str) -> Option<&Kind> {
        let (name, v) = parse_ref(kind)?;
        self.by_name.get(name)?.get(&v)
    }

    /// The kind `name@N`, or why there is none (for LB203).
    pub fn resolve(&self, kind: &str) -> Result<&Kind, String> {
        let Some((name, v)) = parse_ref(kind) else {
            return Err(format!(
                "`{kind}` is not a kind: write `name@version`, such as `sample@1`"
            ));
        };
        match self.by_name.get(name) {
            None => Err(format!(
                "there is no kind `{name}` in this logbook ({SCHEMAS}/)"
            )),
            Some(vs) => vs.get(&v).ok_or_else(|| {
                let have: Vec<String> = vs.keys().map(|n| format!("{name}@{n}")).collect();
                format!("`{kind}` has no kind file; there is {}", have.join(", "))
            }),
        }
    }

    /// The newest version of `name`.
    pub fn latest(&self, name: &str) -> Option<&Kind> {
        self.by_name.get(name)?.values().next_back()
    }

    /// Whether `name` is an entity kind or an entry kind.
    pub fn record_type(&self, name: &str) -> Option<RecordType> {
        Some(self.by_name.get(name)?.values().next()?.record_type)
    }

    /// The entity kind whose IDs start with `prefix`.
    pub fn entity_by_prefix(&self, prefix: &str) -> Option<&Kind> {
        self.iter()
            .rev()
            .find(|k| k.record_type == RecordType::Entity && k.prefix == prefix)
    }

    /// Every kind, by name, then version.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Kind> {
        self.by_name.values().flat_map(|vs| vs.values())
    }

    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VHH: &str = r##"title: VHH
prefix: VHH
relations: [humanized_from]
identity:
  type: object
  required: [chains]
  additionalProperties: false
  properties:
    chains:
      type: array
      minItems: 1
      items: {$ref: "#/$defs/chain"}
properties:
  type: object
  properties:
    target: {type: string}
$defs:
  chain:
    type: object
    required: [aa]
    additionalProperties: false
    properties:
      role: {type: string}
      aa: {type: string, pattern: "^[ACDEFGHIKLMNPQRSTVWY]+$"}
"##;

    const LOT: &str = "prefix: LOT\nrelations: [expressed_from, purified_from]\nidentity:\n  type: object\n  required: [batch]\n  properties:\n    batch: {type: string}\n";

    const BLI: &str = r#"title: Binding by BLI
subjects:
  kinds: [lot, vhh]
  roles: [sample, reference]
params:
  type: object
  properties:
    temperature_C: {type: number}
measures:
  KD: {unit: nM, min: 0}
produces: []
"#;

    fn kinds() -> Kinds {
        let (k, p) = Kinds::from_files(
            [
                (".logbook/schemas/entity/vhh/1.yaml", VHH),
                (".logbook/schemas/entity/lot/1.yaml", LOT),
                (".logbook/schemas/entry/binding_bli/1.yaml", BLI),
                (
                    ".logbook/schemas/entry/binding_bli/README.md",
                    "# not a kind",
                ),
            ],
            &Config::default(),
        );
        assert!(p.is_empty(), "{p:?}");
        k
    }

    #[test]
    fn ox_146_kinds_resolve_by_name_and_version() {
        let k = kinds();
        let vhh = k.get("vhh@1").unwrap();
        assert_eq!(vhh.record_type, RecordType::Entity);
        assert_eq!(vhh.prefix, "VHH");
        assert_eq!(vhh.locked_keys(), ENTITY_LOCKED);
        let bli = k.get("binding_bli@1").unwrap();
        assert_eq!(bli.record_type, RecordType::Entry);
        assert_eq!(bli.prefix, "EXP", "entries take the config's prefix");
        assert!(k.get("vhh@2").is_none());
        assert!(k.resolve("vhh@2").unwrap_err().contains("vhh@1"));
        assert!(k.resolve("vhh").unwrap_err().contains("name@version"));
        assert!(k.resolve("plasmid@1").unwrap_err().contains("no kind"));
        assert_eq!(k.latest("lot").unwrap().kind_ref(), "lot@1");
        assert_eq!(k.entity_by_prefix("LOT").unwrap().name, "lot");
        assert_eq!(k.iter().count(), 3);
    }

    #[test]
    fn ox_146_validates_a_whole_entity() {
        let k = kinds();
        let vhh = k.get("vhh@1").unwrap();
        let good = json!({
            "id": "VHH-01JDAX3K9Q7M2V8T4N6R0P5W1C", "kind": "vhh@1", "label": "clone A1",
            "recorded_by": {"type": "human", "user": "ana"},
            "identity": {"chains": [{"role": "VHH", "aa": "QVQLQESGGG"}], "identity_hash": "sha256:00"},
            "derived_from": [{"id": "VHH-01JD9TQ2M8K4R7V1N5C3X6P0WB", "relation": "humanized_from"}],
            "produced_by": null, "properties": {"target": "AG-1"}, "aliases": ["A1"]
        });
        assert_eq!(vhh.validate(&good), vec![]);
        let mut bad = good.clone();
        bad["identity"]["chains"][0]["aa"] = json!("QVQL-1");
        bad["derived_from"][0]["relation"] = json!("cloned_from");
        bad["colour"] = json!("blue");
        let v = vhh.validate(&bad);
        let ptrs: Vec<&str> = v.iter().map(|v| v.pointer.as_str()).collect();
        assert_eq!(
            ptrs,
            [
                "/colour",
                "/derived_from/0/relation",
                "/identity/chains/0/aa"
            ],
            "{v:?}"
        );
        let mut missing = good.clone();
        missing.as_object_mut().unwrap().remove("recorded_by");
        let v = vhh.validate(&missing);
        assert_eq!(v[0].pointer, "/recorded_by");
        assert!(v[0].message.contains("`recorded_by` is required"), "{v:?}");
    }

    #[test]
    fn ox_146_validates_a_whole_entry() {
        let k = kinds();
        let bli = k.get("binding_bli@1").unwrap();
        let good = json!({
            "id": "EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC", "kind": "binding_bli@1", "status": "draft",
            "date": "2026-11-20T14:30:00-05:00", "recorded_by": {"type": "human", "user": "ana"},
            "subjects": [{"ref": "LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC", "role": "sample"}],
            "params": {"temperature_C": 25},
            "results": [{"subject": "LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC", "measure": "KD", "value": 4.2, "unit": "nM", "qualifier": "="}],
            "produces": [], "supersedes": null
        });
        assert_eq!(bli.validate(&good), vec![]);
        let mut bad = good.clone();
        bad["status"] = json!("recorded");
        bad["subjects"][0]["role"] = json!("bystander");
        bad["results"][0]["measure"] = json!("IC50");
        bad["params"]["temperature_C"] = json!("warm");
        let ptrs: Vec<String> = bli.validate(&bad).into_iter().map(|v| v.pointer).collect();
        assert_eq!(
            ptrs,
            [
                "/params/temperature_C",
                "/results/0/measure",
                "/status",
                "/subjects/0/role"
            ]
        );
        let mut none = good.clone();
        none["subjects"] = json!([]);
        assert_eq!(bli.validate(&none)[0].pointer, "/subjects");
    }

    #[test]
    fn ox_153_result_rows_default_to_the_shape_of_results() {
        let k = kinds();
        let bli = k.get("binding_bli@1").unwrap();
        let (cols, req) = bli.row_columns().unwrap();
        assert!(cols.contains(&"subject".to_string()) && cols.contains(&"provenance".to_string()));
        assert_eq!(req, ["subject", "measure", "value", "unit"]);
        let row = json!({"subject": "LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC", "measure": "KD", "value": 3.9, "unit": "nM"});
        assert_eq!(bli.validate_row(&row), vec![]);
        let row =
            json!({"subject": "LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC", "measure": "KD", "value": 3.9});
        assert_eq!(bli.validate_row(&row).len(), 1);
        assert!(k.get("vhh@1").unwrap().row_columns().is_none());
    }

    #[test]
    fn ox_146_the_editor_schema_describes_the_identity_hash() {
        let k = kinds();
        let s = k.get("vhh@1").unwrap().editor_schema();
        assert!(
            s.pointer("/properties/identity/properties/identity_hash")
                .is_some()
        );
        assert!(
            k.get("vhh@1")
                .unwrap()
                .schema
                .pointer("/properties/identity/properties/identity_hash")
                .is_none()
        );
    }

    fn one(file: &str, text: &str) -> Problem {
        let (_, p) = Kinds::from_files([(file, text)], &Config::default());
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].rule, Rule::SchemaInvalid);
        p[0].clone()
    }

    #[test]
    fn ox_146_refuses_bad_kind_files() {
        let e = ".logbook/schemas/entity";
        assert!(
            one(&format!("{e}/Vhh/1.yaml"), "prefix: V\n")
                .message
                .contains("can't name")
        );
        assert!(
            one(&format!("{e}/vhh/v1.yaml"), "prefix: V\n")
                .message
                .contains("version")
        );
        assert!(
            one(&format!("{e}/vhh/0.yaml"), "prefix: V\n")
                .message
                .contains("version")
        );
        assert!(
            one(".logbook/schemas/thing/vhh/1.yaml", "prefix: V\n")
                .message
                .contains("neither")
        );
        assert!(
            one(&format!("{e}/vhh/1.yaml"), "prefix: V\ncolour: blue\n")
                .message
                .contains("colour")
        );
        assert!(
            one(&format!("{e}/vhh/1.yaml"), "relations: []\n")
                .message
                .contains("prefix")
        );
        assert!(
            one(&format!("{e}/vhh/1.yaml"), "prefix: v-1\n")
                .message
                .contains("prefix")
        );
        assert!(
            one(
                &format!("{e}/vhh/1.yaml"),
                "prefix: V\nidentity: {type: nothing}\n"
            )
            .message
            .contains("compile")
        );
        // A `$ref` outside the kind file is never fetched.
        let p = one(
            &format!("{e}/vhh/1.yaml"),
            "prefix: V\nidentity: {$ref: \"https://example.org/s.json\"}\n",
        );
        assert!(p.message.contains("compile"), "{p}");
        // The strict loader applies to kind files too, with its own rules.
        let (_, p) = Kinds::from_files(
            [(".logbook/schemas/entity/vhh/1.yaml", "prefix: &p V\n")],
            &Config::default(),
        );
        assert_eq!(p[0].rule, Rule::YamlAnchor);
        assert_eq!(p[0].path, ".logbook/schemas/entity/vhh/1.yaml");
        let x = ".logbook/schemas/entry/x/1.yaml";
        assert!(
            one(x, "measures: {KD: {unit: nM, min: 5, max: 1}}\n")
                .message
                .contains("min")
        );
        assert!(
            one(x, "measures: {KD: {unit: \"\"}}\n")
                .message
                .contains("unit")
        );
        assert!(
            one(x, "subjects: {min: 2, max: 1}\n")
                .message
                .contains("max")
        );
        assert!(
            one(x, "produces: [lot]\n")
                .message
                .contains("not an entity kind")
        );
    }

    #[test]
    fn ox_146_names_and_prefixes_do_not_clash() {
        let (k, p) = Kinds::from_files(
            [
                (".logbook/schemas/entity/lot/1.yaml", LOT),
                (".logbook/schemas/entity/batch/1.yaml", LOT),
                (".logbook/schemas/entry/lot/1.yaml", "subjects: {min: 0}\n"),
                (
                    ".logbook/schemas/entry/note/1.yaml",
                    "prefix: LOT\nsubjects: {min: 0}\n",
                ),
            ],
            &Config::default(),
        );
        let msgs: Vec<&str> = p.iter().map(|p| p.message.as_str()).collect();
        assert_eq!(p.len(), 3, "{msgs:?}");
        assert!(msgs[0].contains("already an entity kind"));
        assert!(
            msgs.iter()
                .any(|m| m.contains("also `batch`'s") || m.contains("also `lot`'s"))
        );
        assert!(msgs.iter().any(|m| m.contains("entity kind `")));
        assert!(k.get("lot@1").is_some());
    }
}
