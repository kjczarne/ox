//! The strict YAML loader (Hydrox's NFR-5, OX-148). Frontmatter is read event by event with
//! YAML 1.2's core schema, and what a lenient loader accepts silently is refused: anchors and
//! aliases, tags, more than one document, duplicate keys, unquoted timestamps, and numbers that
//! JSON cannot hold (`.inf`, `.nan`, integers past 64 bits). YAML 1.1's implicit types never
//! apply: `NO` is the string "NO", and `2026-11-20` must be quoted.
//!
//! The result is JSON-shaped (`serde_json::Value`), as schemas see it, with the place of every
//! key and list item, so a schema's problem can be shown on its line.

use crate::rules::{Problem, Rule};
use regex::Regex;
use serde_json::{Map, Number, Value};
use std::collections::BTreeMap;
use std::sync::LazyLock;
use yaml_rust2::parser::{Event, MarkedEventReceiver, Parser};
use yaml_rust2::scanner::{Marker, TScalarStyle};

/// What a plain (unquoted) scalar means under the core schema.
#[derive(Debug, Clone, PartialEq)]
pub enum Plain {
    Null,
    Bool(bool),
    Int(Number),
    Float(Number),
    /// Looks like a date or time: must be quoted.
    Timestamp,
    /// A number JSON cannot hold.
    BadNumber,
    Str,
}

static INT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[-+]?[0-9]+$").unwrap());
static OCT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^0o[0-7]+$").unwrap());
static HEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^0x[0-9a-fA-F]+$").unwrap());
static FLOAT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[-+]?(\.[0-9]+|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?$").unwrap());
static SPECIAL_FLOAT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([-+]?\.(inf|Inf|INF)|\.(nan|NaN|NAN))$").unwrap());
/// YAML 1.1's timestamp, loosely: a date, optionally followed by a time.
static TIMESTAMP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{1,2}-[0-9]{1,2}([Tt ].*)?$").unwrap());

/// Resolve a plain scalar under YAML 1.2's core schema.
pub fn resolve_plain(s: &str) -> Plain {
    match s {
        "" | "~" | "null" | "Null" | "NULL" => return Plain::Null,
        "true" | "True" | "TRUE" => return Plain::Bool(true),
        "false" | "False" | "FALSE" => return Plain::Bool(false),
        _ => {}
    }
    if INT.is_match(s) {
        return match s.parse::<i64>() {
            Ok(n) => Plain::Int(n.into()),
            Err(_) => match s.trim_start_matches('+').parse::<u64>() {
                Ok(n) => Plain::Int(n.into()),
                Err(_) => Plain::BadNumber,
            },
        };
    }
    if OCT.is_match(s) {
        return i64::from_str_radix(&s[2..], 8).map_or(Plain::BadNumber, |n| Plain::Int(n.into()));
    }
    if HEX.is_match(s) {
        return i64::from_str_radix(&s[2..], 16).map_or(Plain::BadNumber, |n| Plain::Int(n.into()));
    }
    if FLOAT.is_match(s) {
        return match s.parse::<f64>().ok().and_then(Number::from_f64) {
            Some(n) => Plain::Float(n),
            None => Plain::BadNumber,
        };
    }
    if SPECIAL_FLOAT.is_match(s) {
        return Plain::BadNumber;
    }
    if TIMESTAMP.is_match(s) {
        return Plain::Timestamp;
    }
    Plain::Str
}

#[derive(Default)]
struct Recorder(Vec<(Event, Marker)>);

impl MarkedEventReceiver for Recorder {
    fn on_event(&mut self, ev: Event, mark: Marker) {
        self.0.push((ev, mark));
    }
}

/// An error from the loader: the rule, a message, and a 0-based line and column in `text`.
fn err(rule: Rule, msg: impl Into<String>, m: &Marker) -> Problem {
    Problem::new(rule, "", msg).at(m.line().saturating_sub(1), m.col())
}

/// Where each value sits: a JSON pointer (`/subjects/0/ref`) to a 0-based line and column. A
/// key's place is the key's own, and a list item's is where the item starts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Places(BTreeMap<String, (usize, usize)>);

impl Places {
    /// The place of `pointer`, or of the nearest value above it that has one (a missing key is
    /// reported at its mapping).
    pub fn find(&self, pointer: &str) -> Option<(usize, usize)> {
        let mut p = pointer;
        loop {
            if let Some(at) = self.0.get(p) {
                return Some(*at);
            }
            if p.is_empty() {
                return None;
            }
            p = p.rsplit_once('/').map(|(a, _)| a).unwrap_or("");
        }
    }

    /// Every place shifted down by `lines`, for YAML that starts lower in a file.
    pub fn shifted(mut self, lines: usize) -> Places {
        for v in self.0.values_mut() {
            v.0 += lines;
        }
        self
    }
}

/// A key as a JSON pointer token (RFC 6901).
pub fn pointer_token(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// Load `text` strictly. An empty document is `null`. The problem's path is empty; callers
/// fill it in, and shift its line by where the YAML starts in the file.
pub fn load(text: &str) -> Result<Value, Problem> {
    load_placed(text).map(|(v, _)| v)
}

/// [`load`], with the place of every value.
pub fn load_placed(text: &str) -> Result<(Value, Places), Problem> {
    let mut rec = Recorder::default();
    let mut parser = Parser::new_from_str(text);
    if let Err(e) = parser.load(&mut rec, true) {
        return Err(err(Rule::YamlSyntax, e.info(), e.marker()));
    }
    let events = rec.0;
    let starts: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|(_, (e, _))| matches!(e, Event::DocumentStart))
        .map(|(i, _)| i)
        .collect();
    if starts.len() > 1 {
        return Err(err(
            Rule::YamlDocuments,
            "the frontmatter holds more than one YAML document",
            &events[starts[1]].1,
        ));
    }
    let Some(&start) = starts.first() else {
        return Ok((Value::Null, Places::default()));
    };
    let mut b = Builder {
        ev: &events,
        i: start + 1,
        places: Places::default(),
    };
    if matches!(b.ev.get(b.i), Some((Event::DocumentEnd, _)) | None) {
        return Ok((Value::Null, b.places));
    }
    let v = b.node("")?;
    Ok((v, b.places))
}

struct Builder<'a> {
    ev: &'a [(Event, Marker)],
    i: usize,
    places: Places,
}

impl Builder<'_> {
    fn check(&self, anchor: usize, tag: bool, m: &Marker) -> Result<(), Problem> {
        if anchor != 0 {
            return Err(err(
                Rule::YamlAnchor,
                "anchors and aliases are not allowed: write the value out",
                m,
            ));
        }
        if tag {
            return Err(err(Rule::YamlTag, "tags (`!…`) are not allowed", m));
        }
        Ok(())
    }

    fn place(&mut self, ptr: &str, m: &Marker) {
        self.places
            .0
            .entry(ptr.to_string())
            .or_insert((m.line().saturating_sub(1), m.col()));
    }

    fn node(&mut self, ptr: &str) -> Result<Value, Problem> {
        let Some((ev, m)) = self.ev.get(self.i) else {
            return Ok(Value::Null);
        };
        self.place(ptr, m);
        self.i += 1;
        match ev {
            Event::Alias(_) => Err(err(
                Rule::YamlAnchor,
                "anchors and aliases are not allowed: write the value out",
                m,
            )),
            Event::Scalar(s, style, anchor, tag) => {
                self.check(*anchor, tag.is_some(), m)?;
                scalar(s, *style, m)
            }
            Event::SequenceStart(anchor, tag) => {
                self.check(*anchor, tag.is_some(), m)?;
                let mut out = Vec::new();
                loop {
                    match self.ev.get(self.i) {
                        Some((Event::SequenceEnd, _)) => {
                            self.i += 1;
                            return Ok(Value::Array(out));
                        }
                        None => return Ok(Value::Array(out)),
                        _ => {
                            let child = format!("{ptr}/{}", out.len());
                            out.push(self.node(&child)?);
                        }
                    }
                }
            }
            Event::MappingStart(anchor, tag) => {
                self.check(*anchor, tag.is_some(), m)?;
                let mut out = Map::new();
                loop {
                    match self.ev.get(self.i) {
                        Some((Event::MappingEnd, _)) => {
                            self.i += 1;
                            return Ok(Value::Object(out));
                        }
                        None => return Ok(Value::Object(out)),
                        Some((Event::Scalar(k, _, anchor, tag), km)) => {
                            self.check(*anchor, tag.is_some(), km)?;
                            let key = k.clone();
                            let child = format!("{ptr}/{}", pointer_token(&key));
                            self.place(&child, km);
                            self.i += 1;
                            let v = self.node(&child)?;
                            if out.contains_key(&key) {
                                return Err(err(
                                    Rule::YamlDuplicateKey,
                                    format!("the key `{key}` appears twice"),
                                    km,
                                ));
                            }
                            out.insert(key, v);
                        }
                        Some((Event::Alias(_), km)) => {
                            return Err(err(
                                Rule::YamlAnchor,
                                "anchors and aliases are not allowed: write the value out",
                                km,
                            ));
                        }
                        Some((_, km)) => {
                            return Err(err(
                                Rule::YamlSyntax,
                                "keys must be plain text, not lists or mappings",
                                km,
                            ));
                        }
                    }
                }
            }
            _ => Ok(Value::Null),
        }
    }
}

fn scalar(s: &str, style: TScalarStyle, m: &Marker) -> Result<Value, Problem> {
    if style != TScalarStyle::Plain {
        return Ok(Value::String(s.to_string()));
    }
    Ok(match resolve_plain(s) {
        Plain::Null => Value::Null,
        Plain::Bool(b) => Value::Bool(b),
        Plain::Int(n) | Plain::Float(n) => Value::Number(n),
        Plain::Timestamp => {
            return Err(err(
                Rule::YamlTimestamp,
                format!("`{s}` looks like a date or time: quote it (\"{s}\")"),
                m,
            ));
        }
        Plain::BadNumber => {
            return Err(err(
                Rule::YamlNumber,
                format!(
                    "`{s}` is not a number that can be kept exactly: quote it, or write a finite number"
                ),
                m,
            ));
        }
        Plain::Str => Value::String(s.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rule(text: &str) -> Rule {
        load(text).unwrap_err().rule
    }

    #[test]
    fn ox_148_reads_the_core_schema() {
        let v = load(
            "a: 1\nb: -2.5\nc: true\nd: ~\ne: NO\nf: yes\ng: \"2026-11-20\"\nh: [x, 'y']\ni: {j: k}\nk: 0x1F\nl: 1e3\n",
        )
        .unwrap();
        assert_eq!(
            v,
            json!({"a": 1, "b": -2.5, "c": true, "d": null, "e": "NO", "f": "yes", "g": "2026-11-20",
                   "h": ["x", "y"], "i": {"j": "k"}, "k": 31, "l": 1000.0})
        );
        assert_eq!(load("").unwrap(), Value::Null);
        assert_eq!(load("# only a comment\n").unwrap(), Value::Null);
    }

    #[test]
    fn ox_148_refuses_anchors_aliases_and_tags() {
        assert_eq!(rule("a: &x 1\nb: *x\n"), Rule::YamlAnchor);
        assert_eq!(rule("a: &x\n  b: 1\n"), Rule::YamlAnchor);
        assert_eq!(rule("a: !!str 1\n"), Rule::YamlTag);
        assert_eq!(rule("a: !custom x\n"), Rule::YamlTag);
        assert_eq!(rule("a: !!set {x}\n"), Rule::YamlTag);
    }

    #[test]
    fn ox_148_refuses_several_documents_and_duplicate_keys() {
        assert_eq!(rule("a: 1\n---\nb: 2\n"), Rule::YamlDocuments);
        let p = load("a: 1\nb: 2\na: 3\n").unwrap_err();
        assert_eq!(p.rule, Rule::YamlDuplicateKey);
        assert_eq!(p.line, Some(2));
    }

    #[test]
    fn ox_148_refuses_unquoted_timestamps_and_inexact_numbers() {
        let p = load("x: 1\ndate: 2026-11-20T14:30:00-05:00\n").unwrap_err();
        assert_eq!(p.rule, Rule::YamlTimestamp);
        assert_eq!(p.line, Some(1));
        assert_eq!(rule("d: 2026-11-20\n"), Rule::YamlTimestamp);
        assert_eq!(rule("n: .inf\n"), Rule::YamlNumber);
        assert_eq!(rule("n: .NaN\n"), Rule::YamlNumber);
        assert_eq!(
            rule("n: 123456789012345678901234567890\n"),
            Rule::YamlNumber
        );
        // Quoted, they are strings.
        assert_eq!(
            load("d: '2026-11-20'\n").unwrap(),
            json!({"d": "2026-11-20"})
        );
    }

    #[test]
    fn ox_148_knows_where_each_value_is() {
        let (_, places) =
            load_placed("id: X\nsubjects:\n  - ref: A\n    role: sample\n  - {ref: B}\na/b: 1\n")
                .unwrap();
        assert_eq!(places.find("/id"), Some((0, 0)));
        assert_eq!(places.find("/subjects"), Some((1, 0)));
        assert_eq!(places.find("/subjects/0/role"), Some((3, 4)));
        assert_eq!(places.find("/subjects/1"), Some((4, 4)));
        // A missing key is placed at its mapping.
        assert_eq!(places.find("/subjects/1/role"), Some((4, 4)));
        assert_eq!(places.find("/a~1b"), Some((5, 0)));
        assert_eq!(places.shifted(1).find("/id"), Some((1, 0)));
    }

    #[test]
    fn ox_148_reports_syntax_errors_with_a_place() {
        let p = load("a: [1, 2\nb: 3\n").unwrap_err();
        assert_eq!(p.rule, Rule::YamlSyntax);
        assert!(p.line.is_some());
        assert_eq!(rule("[a]: 1\n"), Rule::YamlSyntax);
    }
}
