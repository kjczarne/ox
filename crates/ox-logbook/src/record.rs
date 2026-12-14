//! Records: finding them, reading them strictly, and what they refer to (OX-145, Hydrox's
//! FR-27). A Markdown file in a logbook, outside hidden folders such as `.logbook/`, whose
//! frontmatter has `id` and `kind` is a record, wherever it sits. Other files are ordinary
//! notes, and the Logbook leaves them alone.

use crate::canon;
use crate::frontmatter;
use crate::hash;
use crate::links::{self, Link};
use crate::rules::{Problem, Rule};
use crate::yaml::{self, Places};
use serde::Serialize;
use serde_json::{Map, Value};

/// The frontmatter keys that refer to other records, by ID. Ox reads them as typed links.
pub const REF_KEYS: &[&str] = &[
    "subjects",
    "derived_from",
    "produced_by",
    "produces",
    "supersedes",
    "protocol",
];

/// A reference from one record to another: the key it is under, the ID, a subject's role or a
/// parent's relation, and where it is.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    pub key: &'static str,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualifier: Option<String>,
    pub pointer: String,
}

/// A record, read.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// Its path, relative to the logbook's root.
    pub path: String,
    /// `id` as written: a string, or a non-string value's JSON (which the gate refuses).
    pub id: String,
    /// `kind` as written.
    pub kind: String,
    pub fm: Map<String, Value>,
    /// Where each value is, by 0-based line in the file.
    pub places: Places,
    /// The SHA-256 of the file's bytes.
    pub hash: String,
    /// The links in its body and frontmatter (for LB209 and LB210).
    pub links: Vec<Link>,
    /// Whether the file is in canonical form (LB109).
    pub canonical: bool,
}

/// What a file is, to the Logbook.
#[derive(Clone, Debug, PartialEq)]
pub enum Parsed {
    /// An ordinary note, or not Markdown.
    NotRecord,
    Record(Box<Record>),
    /// It means to be a record (its frontmatter has `id` and `kind` lines) but can't be read:
    /// the problem, and the ID as far as it can be made out.
    Broken {
        id: Option<String>,
        problem: Problem,
    },
}

/// Whether a path (relative to the logbook, with `/`) can hold a record: Markdown, and not in
/// a hidden folder.
pub fn is_record_path(path: &str) -> bool {
    path.ends_with(".md") && !path.split('/').any(|c| c.starts_with('.'))
}

/// A top-level `key:` line's value, read leniently, for a file that can't be read strictly.
fn top_line<'a>(yaml: &'a str, key: &str) -> Option<&'a str> {
    yaml.lines().find_map(|l| {
        let v = l.strip_prefix(key)?.strip_prefix(':')?;
        let v = v.split(" #").next().unwrap_or("").trim();
        Some(v.trim_matches(|c| c == '"' || c == '\''))
    })
}

/// Read a file as a record. `path` is relative to the logbook's root.
pub fn parse(path: &str, text: &str) -> Parsed {
    if !is_record_path(path) {
        return Parsed::NotRecord;
    }
    let Some(split) = frontmatter::split(text) else {
        // An opening fence with no closing one: a record whose frontmatter was broken.
        let open = text
            .strip_prefix("---\n")
            .or_else(|| text.strip_prefix("---\r\n"));
        if let Some(rest) = open
            && top_line(rest, "id").is_some()
            && top_line(rest, "kind").is_some()
        {
            return Parsed::Broken {
                id: top_line(rest, "id").map(str::to_string),
                problem: Problem::new(
                    Rule::FrontmatterMapping,
                    path,
                    "the frontmatter has no closing `---` line",
                )
                .at(0, 0),
            };
        }
        return Parsed::NotRecord;
    };
    match yaml::load_placed(split.yaml) {
        Err(mut p) => {
            let (id, kind) = (top_line(split.yaml, "id"), top_line(split.yaml, "kind"));
            if id.is_none() || kind.is_none() {
                return Parsed::NotRecord;
            }
            p.path = path.to_string();
            p.line = p.line.map(|l| l + split.yaml_line);
            Parsed::Broken {
                id: id.map(str::to_string),
                problem: p,
            }
        }
        Ok((Value::Object(fm), places)) => {
            let (Some(id), Some(kind)) = (fm.get("id"), fm.get("kind")) else {
                return Parsed::NotRecord;
            };
            let s = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
            Parsed::Record(Box::new(Record {
                path: path.to_string(),
                id: s(id),
                kind: s(kind),
                hash: hash::sha256(text.as_bytes()),
                links: {
                    let places = places.clone().shifted(split.yaml_line);
                    let mut l = links::in_frontmatter(&fm, &places);
                    let body_line = text[..text.len() - split.body.len()].lines().count();
                    l.extend(links::in_body(split.body, body_line));
                    l
                },
                canonical: canon::document(&fm, split.body) == text,
                places: places.shifted(split.yaml_line),
                fm,
            }))
        }
        Ok(_) => Parsed::NotRecord,
    }
}

impl Record {
    fn str(&self, key: &str) -> Option<&str> {
        self.fm.get(key).and_then(Value::as_str)
    }

    pub fn label(&self) -> Option<&str> {
        self.str("label")
    }

    pub fn status(&self) -> Option<&str> {
        self.str("status")
    }

    /// An entry whose status is `sealed`. It never changes again.
    pub fn is_sealed(&self) -> bool {
        self.status() == Some("sealed")
    }

    /// An entry's `date`, as written.
    pub fn date(&self) -> Option<&str> {
        self.str("date")
    }

    /// The kind's name, without its version.
    pub fn kind_name(&self) -> &str {
        self.kind.split('@').next().unwrap_or(&self.kind)
    }

    /// The 0-based line of the value at `pointer`, or of the nearest value above it.
    pub fn line_of(&self, pointer: &str) -> Option<usize> {
        self.places.find(pointer).map(|(l, _)| l)
    }

    /// Every reference to another record, in the order of [`REF_KEYS`], then of the file.
    pub fn refs(&self) -> Vec<Ref> {
        let mut out = Vec::new();
        for key in REF_KEYS {
            let Some(v) = self.fm.get(*key) else {
                continue;
            };
            let one = |id: &Value, qualifier: Option<&Value>, pointer: String| {
                id.as_str().filter(|s| !s.is_empty()).map(|id| Ref {
                    key,
                    id: id.to_string(),
                    qualifier: qualifier.and_then(Value::as_str).map(str::to_string),
                    pointer,
                })
            };
            match v {
                Value::String(_) => out.extend(one(v, None, format!("/{key}"))),
                Value::Array(items) => {
                    for (i, item) in items.iter().enumerate() {
                        let r = match (key, item) {
                            (&"subjects", Value::Object(o)) => o
                                .get("ref")
                                .and_then(|id| one(id, o.get("role"), format!("/{key}/{i}/ref"))),
                            (&"derived_from", Value::Object(o)) => o.get("id").and_then(|id| {
                                one(id, o.get("relation"), format!("/{key}/{i}/id"))
                            }),
                            (_, Value::String(_)) => one(item, None, format!("/{key}/{i}")),
                            _ => None,
                        };
                        out.extend(r);
                    }
                }
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = "---\nid: EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC\nkind: binding_bli@1\nstatus: sealed\ndate: \"2026-11-20T14:30:00-05:00\"\nprotocol: PROT-01JC7M3Q9V2K8T5N1R4W6X0YB\nsubjects:\n  - {ref: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC, role: sample}\n  - {ref: LOT-01JD84Q1V7K3M9R2T5N8W6X0BC, role: reference}\nproduces: []\nsupersedes: null\n---\n# Binding\n";

    fn record(path: &str, text: &str) -> Record {
        match parse(path, text) {
            Parsed::Record(r) => *r,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn ox_145_records_are_found_by_their_frontmatter_anywhere() {
        let r = record("any/folder/at/all.md", ENTRY);
        assert_eq!(r.id, "EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC");
        assert_eq!(r.kind_name(), "binding_bli");
        assert!(r.is_sealed());
        assert_eq!(r.date(), Some("2026-11-20T14:30:00-05:00"));
        assert_eq!(r.hash, hash::sha256(ENTRY.as_bytes()));
        assert_eq!(r.line_of("/subjects/1/role"), Some(8));
        assert_eq!(r.line_of("/id"), Some(1));
        // Not records: no id or kind, not Markdown, in a hidden folder, no frontmatter.
        assert_eq!(
            parse("n.md", "---\ntitle: x\nid: A\n---\n"),
            Parsed::NotRecord
        );
        assert_eq!(parse("n.txt", ENTRY), Parsed::NotRecord);
        assert_eq!(parse(".logbook/x.md", ENTRY), Parsed::NotRecord);
        assert_eq!(parse("a/.trash/x.md", ENTRY), Parsed::NotRecord);
        assert_eq!(parse("n.md", "# just a note\n"), Parsed::NotRecord);
        assert_eq!(parse("n.md", "---\n- a\n- b\n---\n"), Parsed::NotRecord);
        // An ordinary note may use what records refuse.
        assert_eq!(
            parse("n.md", "---\na: &x 1\nb: *x\n---\n"),
            Parsed::NotRecord
        );
    }

    #[test]
    fn ox_148_a_record_that_cannot_be_read_strictly_is_broken() {
        let text = "---\nid: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC\nkind: lot@1\nmade: 2026-11-20\n---\n";
        match parse("lots/a.md", text) {
            Parsed::Broken { id, problem } => {
                assert_eq!(id.as_deref(), Some("LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC"));
                assert_eq!(problem.rule, Rule::YamlTimestamp);
                assert_eq!(problem.path, "lots/a.md");
                assert_eq!(problem.line, Some(3), "the file's line, not the YAML's");
            }
            other => panic!("{other:?}"),
        }
        let open = "---\nid: \"LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC\"\nkind: lot@1\n# no closing fence\n";
        match parse("a.md", open) {
            Parsed::Broken { id, problem } => {
                assert_eq!(id.as_deref(), Some("LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC"));
                assert_eq!(problem.rule, Rule::FrontmatterMapping);
            }
            other => panic!("{other:?}"),
        }
        // A non-string ID is still a record, for the gate to refuse.
        let r = record("a.md", "---\nid: 12\nkind: lot@1\n---\n");
        assert_eq!(r.id, "12");
    }

    #[test]
    fn ox_150_references_are_typed_by_their_key() {
        let r = record("e.md", ENTRY);
        let all = r.refs();
        let refs: Vec<(&str, &str, Option<&str>, &str)> = all
            .iter()
            .map(|r| {
                (
                    r.key,
                    &r.id[..4],
                    r.qualifier.as_deref(),
                    r.pointer.as_str(),
                )
            })
            .collect();
        assert_eq!(
            refs,
            [
                ("subjects", "LOT-", Some("sample"), "/subjects/0/ref"),
                ("subjects", "LOT-", Some("reference"), "/subjects/1/ref"),
                ("protocol", "PROT", None, "/protocol"),
            ]
        );
        let e = record(
            "v.md",
            "---\nid: VHH-01JDAX3K9Q7M2V8T4N6R0P5W1C\nkind: vhh@1\nderived_from:\n  - {id: VHH-01JD9TQ2M8K4R7V1N5C3X6P0WB, relation: humanized_from}\nproduced_by: EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC\n---\n",
        );
        let refs = e.refs();
        assert_eq!(refs[0].key, "derived_from");
        assert_eq!(refs[0].qualifier.as_deref(), Some("humanized_from"));
        assert_eq!(refs[1].key, "produced_by");
        assert_eq!(refs[1].pointer, "/produced_by");
    }
}
