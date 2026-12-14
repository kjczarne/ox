//! The canonical writer (Hydrox's NFR-6, OX-148): one way to write a record's frontmatter, so
//! identical content gives identical bytes and diffs stay clean. What it writes, the strict
//! loader reads back to the same value.
//!
//! - **Key order:** the record's known keys first, in a fixed order (`TOP`); known nested
//!   mappings (subjects, results…) in theirs; every other key sorted.
//! - **Layout:** block style, two spaces of indent, a list indented under its key. A list of
//!   plain values is written on one line (`tags: [a, b]`), and so is a mapping of plain values
//!   inside a list (`- {ref: LOT-…, role: sample}`). Empty lists and mappings are `[]` and `{}`.
//! - **Scalars:** plain when YAML would read them back as the same string, otherwise
//!   double-quoted with escapes. Dates and times are always quoted (the loader refuses them
//!   bare). Numbers as JSON writes them; `null`, `true`, `false`.

use crate::frontmatter;
use crate::rules::Problem;
use crate::yaml::{self, Plain};
use regex::Regex;
use serde_json::{Map, Value};
use std::sync::LazyLock;

/// Top-level keys, in order. Entities use the first part, entries the second; `aliases` and
/// `tags` (kept for Obsidian) close the list.
pub const TOP: &[&str] = &[
    "id",
    "kind",
    "label",
    "status",
    "date",
    "recorded_by",
    "identity",
    "derived_from",
    "produced_by",
    "properties",
    "protocol",
    "subjects",
    "params",
    "results",
    "results_table",
    "attachments",
    "produces",
    "supersedes",
    "reason",
    "aliases",
    "tags",
];

/// The order of keys in a mapping that is the value of `parent` (or an item of its list).
fn order(parent: &str) -> &'static [&'static str] {
    match parent {
        "" => TOP,
        "derived_from" => &["id", "relation"],
        "subjects" => &["ref", "role"],
        "results" => &[
            "subject",
            "measure",
            "value",
            "unit",
            "qualifier",
            "derived",
            "provenance",
        ],
        "results_table" => &["blob", "format", "columns_schema"],
        "attachments" => &["blob", "name"],
        "recorded_by" => &["type", "user", "agent", "model", "on_behalf_of"],
        _ => &[],
    }
}

/// The keys of `m` in canonical order. In `identity`, `identity_hash` comes last.
fn keys<'a>(m: &'a Map<String, Value>, parent: &str) -> Vec<&'a String> {
    let known = order(parent);
    let mut out: Vec<&String> = known
        .iter()
        .filter_map(|k| m.get_key_value(*k).map(|(k, _)| k))
        .collect();
    let mut rest: Vec<&String> = m.keys().filter(|k| !known.contains(&k.as_str())).collect();
    rest.sort();
    if parent == "identity"
        && let Some(i) = rest.iter().position(|k| *k == "identity_hash")
    {
        let h = rest.remove(i);
        rest.push(h);
    }
    out.extend(rest);
    out
}

fn is_scalar(v: &Value) -> bool {
    !matches!(v, Value::Array(_) | Value::Object(_))
}

fn flat_list(v: &[Value]) -> bool {
    v.iter().all(is_scalar)
}

fn flat_map(m: &Map<String, Value>) -> bool {
    m.values().all(is_scalar)
}

/// What YAML 1.1 readers (PyYAML, older tools) would read as something other than a string:
/// `yes`, `off`, `1:20`, `1_000`, `0b101`, `=`. Records are written so those read them right too.
static YAML11: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(y|Y|yes|Yes|YES|n|N|no|No|NO|on|On|ON|off|Off|OFF|=|[-+]?[0-9][0-9_]*(:[0-5]?[0-9])+(\.[0-9_]*)?|[-+]?[0-9][0-9_]*_[0-9_]*(\.[0-9_]*)?|[-+]?0b[01_]+)$",
    )
    .unwrap()
});

/// Characters some readers take as line breaks or ignore.
fn invisible(c: char) -> bool {
    c.is_control() || matches!(c, '\u{85}' | '\u{2028}' | '\u{2029}' | '\u{feff}')
}

/// Whether `s` can be written without quotes and read back as the same string.
fn plain_ok(s: &str, flow: bool) -> bool {
    if s.is_empty() || s != s.trim() {
        return false;
    }
    if yaml::resolve_plain(s) != Plain::Str || YAML11.is_match(s) {
        return false;
    }
    let first = s.chars().next().unwrap();
    if "-?:,[]{}#&*!|>'\"%@`".contains(first) {
        return false;
    }
    if s.ends_with(':') || s.contains(": ") || s.contains(" #") {
        return false;
    }
    if s.chars().any(invisible) {
        return false;
    }
    if flow && s.contains([',', '[', ']', '{', '}', ':']) {
        return false;
    }
    true
}

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if invisible(c) => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A string, plain or quoted.
pub fn string(s: &str, flow: bool) -> String {
    if plain_ok(s, flow) {
        s.to_string()
    } else {
        quote(s)
    }
}

fn scalar(v: &Value, flow: bool) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => string(s, flow),
        _ => unreachable!("not a scalar"),
    }
}

fn flow_list(v: &[Value]) -> String {
    let items: Vec<String> = v.iter().map(|x| scalar(x, true)).collect();
    format!("[{}]", items.join(", "))
}

fn flow_map(m: &Map<String, Value>, parent: &str) -> String {
    let items: Vec<String> = keys(m, parent)
        .into_iter()
        .map(|k| format!("{}: {}", string(k, true), scalar(&m[k.as_str()], true)))
        .collect();
    format!("{{{}}}", items.join(", "))
}

/// The value after `key:` on its line, or after `- `: a scalar or a one-line collection, or
/// `None` when the value takes lines of its own.
fn inline(v: &Value, parent: &str) -> Option<String> {
    match v {
        Value::Array(a) if a.is_empty() => Some("[]".into()),
        Value::Object(m) if m.is_empty() => Some("{}".into()),
        Value::Array(a) if flat_list(a) => Some(flow_list(a)),
        Value::Array(_) | Value::Object(_) => None,
        _ => Some(scalar(v, false)),
    }
    .or_else(|| match v {
        // A mapping of plain values written as a list item.
        Value::Object(m) if parent.ends_with("[]") && flat_map(m) => {
            Some(flow_map(m, parent.trim_end_matches("[]")))
        }
        _ => None,
    })
}

fn map(out: &mut String, m: &Map<String, Value>, indent: usize, parent: &str) {
    let pad = " ".repeat(indent);
    for k in keys(m, parent) {
        let v = &m[k.as_str()];
        let key = string(k, false);
        match inline(v, k) {
            Some(s) => out.push_str(&format!("{pad}{key}: {s}\n")),
            None => {
                out.push_str(&format!("{pad}{key}:\n"));
                value(out, v, indent + 2, k);
            }
        }
    }
}

fn value(out: &mut String, v: &Value, indent: usize, parent: &str) {
    match v {
        Value::Object(m) => map(out, m, indent, parent),
        Value::Array(a) => {
            let pad = " ".repeat(indent);
            let item_parent = format!("{parent}[]");
            for item in a {
                match inline(item, &item_parent) {
                    Some(s) => out.push_str(&format!("{pad}- {s}\n")),
                    None => match item {
                        Value::Object(m) => {
                            // The first key on the dash's line, the rest under it.
                            let mut inner = String::new();
                            map(&mut inner, m, indent + 2, parent);
                            let body = inner.trim_start_matches(' ');
                            out.push_str(&format!("{pad}- {body}"));
                        }
                        Value::Array(_) => {
                            let mut inner = String::new();
                            value(&mut inner, item, indent + 2, &item_parent);
                            let body = inner.trim_start_matches(' ');
                            out.push_str(&format!("{pad}- {body}"));
                        }
                        _ => unreachable!(),
                    },
                }
            }
        }
        _ => out.push_str(&format!("{}{}\n", " ".repeat(indent), scalar(v, false))),
    }
}

/// The canonical YAML of a frontmatter mapping (without fences).
pub fn frontmatter(fm: &Map<String, Value>) -> String {
    let mut out = String::new();
    map(&mut out, fm, 0, "");
    out
}

/// A whole note: canonical frontmatter between fences, then `body` as it is.
pub fn document(fm: &Map<String, Value>, body: &str) -> String {
    format!("---\n{}---\n{body}", frontmatter(fm))
}

/// Rewrite a note's frontmatter in canonical form, keeping its body byte for byte
/// (`ox logbook fmt`). Fails when the frontmatter breaks the strict loader's rules, since those
/// are for a person to fix. A note without frontmatter is returned unchanged.
pub fn format(text: &str) -> Result<String, Problem> {
    let Some(s) = frontmatter::split(text) else {
        return Ok(text.to_string());
    };
    let v = yaml::load(s.yaml).map_err(|mut p| {
        p.line = p.line.map(|l| l + s.yaml_line);
        p
    })?;
    let fm = match v {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        _ => {
            return Err(Problem::new(
                crate::rules::Rule::FrontmatterMapping,
                "",
                "the frontmatter must be a mapping of keys to values",
            )
            .at(s.yaml_line, 0));
        }
    };
    Ok(document(&fm, s.body))
}

/// Whether a note is already in canonical form.
pub fn is_canonical(text: &str) -> bool {
    format(text).is_ok_and(|t| t == text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn ox_148_writes_entries_in_one_fixed_form() {
        let fm = obj(json!({
            "supersedes": null,
            "produces": [],
            "results": [{"value": 4.2, "unit": "nM", "qualifier": "=", "measure": "KD", "subject": "LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC"}],
            "subjects": [{"role": "sample", "ref": "LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC"}],
            "params": {"temperature_C": 25, "instrument": "Plate reader 7"},
            "recorded_by": {"on_behalf_of": "ada", "type": "agent", "agent": "plate-ingest", "model": "m-1"},
            "date": "2026-11-20T14:30:00-05:00",
            "status": "sealed",
            "kind": "binding_bli@1",
            "id": "EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC",
            "zeta": "last",
            "tags": ["campaign-12", "bli"],
        }));
        assert_eq!(
            frontmatter(&fm),
            "id: EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC
kind: binding_bli@1
status: sealed
date: \"2026-11-20T14:30:00-05:00\"
recorded_by:
  type: agent
  agent: plate-ingest
  model: m-1
  on_behalf_of: ada
subjects:
  - {ref: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC, role: sample}
params:
  instrument: Plate reader 7
  temperature_C: 25
results:
  - {subject: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC, measure: KD, value: 4.2, unit: nM, qualifier: \"=\"}
produces: []
supersedes: null
tags: [campaign-12, bli]
zeta: last
"
        );
    }

    #[test]
    fn ox_148_writes_entities_with_the_identity_hash_last() {
        let fm = obj(json!({
            "properties": {"tags": ["x"], "notes": "line one\nline two"},
            "identity": {"identity_hash": "sha256:00", "chains": [{"role": "VHH", "aa": "ACDEFGHIKLMNPQRSTVWY"}]},
            "derived_from": [{"relation": "humanized_from", "id": "VHH-01JD9TQ2M8K4R7V1N5C3X6P0WB"}],
            "produced_by": null,
            "label": "clone B7",
            "kind": "vhh@1",
            "id": "VHH-01JDAX3K9Q7M2V8T4N6R0P5W1C",
            "recorded_by": {"user": "ada", "type": "human"},
        }));
        assert_eq!(
            frontmatter(&fm),
            "id: VHH-01JDAX3K9Q7M2V8T4N6R0P5W1C
kind: vhh@1
label: clone B7
recorded_by:
  type: human
  user: ada
identity:
  chains:
    - {aa: ACDEFGHIKLMNPQRSTVWY, role: VHH}
  identity_hash: sha256:00
derived_from:
  - {id: VHH-01JD9TQ2M8K4R7V1N5C3X6P0WB, relation: humanized_from}
produced_by: null
properties:
  notes: \"line one\\nline two\"
  tags: [x]
"
        );
    }

    #[test]
    fn ox_148_quotes_only_what_would_read_back_differently() {
        for (s, want) in [
            ("plain words", "plain words"),
            ("NO", "\"NO\""),
            ("yes", "\"yes\""),
            ("Norway", "Norway"),
            ("1:20", "\"1:20\""),
            ("1_000", "\"1_000\""),
            ("true", "\"true\""),
            ("null", "\"null\""),
            ("42", "\"42\""),
            ("4.2", "\"4.2\""),
            ("2026-11-20", "\"2026-11-20\""),
            ("", "\"\""),
            (" padded", "\" padded\""),
            ("a: b", "\"a: b\""),
            ("#tag", "\"#tag\""),
            ("x #y", "\"x #y\""),
            ("- dash", "\"- dash\""),
            ("say \"hi\"", "say \"hi\""),
            ("=", "\"=\""),
            ("https://example.org/a", "https://example.org/a"),
            ("ünïcode", "ünïcode"),
        ] {
            assert_eq!(string(s, false), want, "{s:?}");
        }
        assert_eq!(string("a,b", true), "\"a,b\"");
        assert_eq!(string("a,b", false), "a,b");
    }

    #[test]
    fn ox_148_what_it_writes_reads_back_the_same() {
        let cases = [
            json!({"a": "NO", "b": "true", "c": 1, "d": -0.5, "e": 1e21, "f": null, "g": [1, "x", null, true],
                   "h": {"i": {"j": [{"k": "l", "m": ["n", "o"]}, [1, 2], []]}}, "p": "", "q": "line\nbreak\t\"quoted\"",
                   "r": [{"s": 1, "t": {"u": 2}}], "v": ["a,b", "c: d", "[e]", "{f}"], "w": {}, "x y": "spaced key",
                   "2026-01-01": "date key", "z": "ünïcode \u{1}"}),
            json!({}),
        ];
        for c in cases {
            let fm = obj(c.clone());
            let text = frontmatter(&fm);
            let back = yaml::load(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
            let back = if back.is_null() { json!({}) } else { back };
            assert_eq!(back, c, "\n{text}");
            // And writing it again gives the same bytes.
            assert_eq!(frontmatter(back.as_object().unwrap()), text);
        }
    }

    #[test]
    fn ox_148_format_keeps_the_body_and_refuses_what_a_person_must_fix() {
        let t =
            "---\nkind: note@1\nid: EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC\n---\n# Body\n\nkept: as is\n";
        let f = format(t).unwrap();
        assert_eq!(
            f,
            "---\nid: EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC\nkind: note@1\n---\n# Body\n\nkept: as is\n"
        );
        assert!(is_canonical(&f) && !is_canonical(t));
        let bad = format("---\na: &x 1\n---\n").unwrap_err();
        assert_eq!(bad.rule, crate::rules::Rule::YamlAnchor);
        assert_eq!(bad.line, Some(1), "the line in the file");
        assert_eq!(format("no frontmatter").unwrap(), "no frontmatter");
    }

    #[test]
    fn ox_148_the_format_specs_records_are_canonical() {
        let spec = include_str!("../docs/format-spec.md");
        let mut n = 0;
        for block in spec.split("```").skip(1).step_by(2) {
            let Some((_, body)) = block.split_once('\n') else {
                continue;
            };
            if !body.starts_with("---\nid:") {
                continue;
            }
            n += 1;
            let formatted = format(body).unwrap();
            assert_eq!(
                formatted, body,
                "an example in format-spec.md is not canonical"
            );
        }
        assert_eq!(n, 4, "the spec's record examples");
    }
}
