//! Writing YAML the way Obsidian does (its `yaml` library's defaults): block style, sequences
//! indented under their key, strings plain unless they need double quotes. Used to save
//! `.base` files after a change in a view, and to change one property in a note's frontmatter
//! while leaving every other line as it was.

use serde_yaml_ng::{Mapping, Value};

/// A whole document.
pub fn emit(v: &Value) -> String {
    let mut out = String::new();
    match v {
        Value::Mapping(m) => map(&mut out, m, 0),
        Value::Sequence(s) => seq(&mut out, s, 0),
        other => {
            out.push_str(&scalar(other));
            out.push('\n');
        }
    }
    out
}

fn pad(n: usize) -> String {
    " ".repeat(n)
}

fn map(out: &mut String, m: &Mapping, indent: usize) {
    for (k, v) in m {
        out.push_str(&pad(indent));
        entry(out, &key(k), v, indent);
    }
}

/// `key: value`, or `key:` and the value's block below it (the key is already written).
fn entry(out: &mut String, k: &str, v: &Value, indent: usize) {
    out.push_str(k);
    out.push(':');
    match v {
        Value::Mapping(m) if !m.is_empty() => {
            out.push('\n');
            map(out, m, indent + 2);
        }
        Value::Sequence(s) if !s.is_empty() => {
            out.push('\n');
            seq(out, s, indent + 2);
        }
        Value::Mapping(_) => out.push_str(" {}\n"),
        Value::Sequence(_) => out.push_str(" []\n"),
        Value::Null => out.push('\n'),
        Value::Tagged(t) => {
            out.push(' ');
            out.push_str(&scalar(&t.value));
            out.push('\n');
        }
        s => {
            out.push(' ');
            out.push_str(&scalar(s));
            out.push('\n');
        }
    }
}

fn seq(out: &mut String, s: &[Value], indent: usize) {
    for item in s {
        out.push_str(&pad(indent));
        out.push_str("- ");
        match item {
            Value::Mapping(m) if !m.is_empty() => {
                // The first entry on the dash's line, the rest under it.
                let mut first = true;
                for (k, v) in m {
                    if !first {
                        out.push_str(&pad(indent + 2));
                    }
                    first = false;
                    entry(out, &key(k), v, indent + 2);
                }
            }
            Value::Sequence(inner) if !inner.is_empty() => {
                let mut sub = String::new();
                seq(&mut sub, inner, indent + 2);
                out.push_str(sub.trim_start());
            }
            Value::Mapping(_) => out.push_str("{}\n"),
            Value::Sequence(_) => out.push_str("[]\n"),
            v => {
                out.push_str(&scalar(v));
                out.push('\n');
            }
        }
    }
}

fn key(k: &Value) -> String {
    match k {
        Value::String(s) => string(s),
        other => scalar(other),
    }
}

/// A scalar as YAML.
pub fn scalar(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => string(s),
        Value::Tagged(t) => scalar(&t.value),
        _ => String::new(),
    }
}

/// A string, plain when YAML would read it back as the same string, else double-quoted.
pub fn string(s: &str) -> String {
    if plain_ok(s) {
        s.to_string()
    } else {
        let mut out = String::from("\"");
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '\r' => out.push_str("\\r"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\x{:02x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }
}

fn plain_ok(s: &str) -> bool {
    if s.is_empty() || s != s.trim() || s.contains(['\n', '\r', '\t']) {
        return false;
    }
    let first = s.chars().next().unwrap();
    if "-?:,[]{}#&*!|>'\"%@`".contains(first) {
        // `-x` and `?x` and `:x` are plain when not followed by a space, but keep it simple.
        if !(matches!(first, '-' | '?' | ':')
            && s.len() > 1
            && !s[1..].starts_with(' ')
            && s.parse::<f64>().is_err())
        {
            return false;
        }
    }
    if s.contains(": ") || s.contains(" #") || s.ends_with(':') {
        return false;
    }
    // Would read back as something else: a boolean, null or a number.
    let l = s.to_ascii_lowercase();
    if matches!(
        l.as_str(),
        "true" | "false" | "null" | "~" | "yes" | "no" | "on" | "off" | ".inf" | "-.inf" | ".nan"
    ) {
        return false;
    }
    // YAML 1.1 reads `14:00` as a number (in base 60), so a time is quoted.
    if s.contains(':')
        && s.split(':')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    if s.parse::<f64>().is_ok() || (s.starts_with("0x") && i64::from_str_radix(&s[2..], 16).is_ok())
    {
        return false;
    }
    true
}

/// A JSON value from the editor as YAML.
pub fn from_json(v: &serde_json::Value) -> Value {
    serde_yaml_ng::to_value(v).unwrap_or(Value::Null)
}

/// Set (or with `None`, remove) one top-level property in a note's frontmatter, leaving the
/// other lines as they are. A note without frontmatter gets one.
pub fn set_property(text: &str, name: &str, value: Option<&Value>) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let block_as = |k: &str, v: &Value| -> String {
        let mut out = String::new();
        entry(&mut out, k, v, 0);
        out.trim_end_matches('\n').to_string()
    };
    let block = |v: &Value| block_as(&string(name), v);
    let has_fm = lines.first().is_some_and(|l| l.trim_end() == "---");
    let close = if has_fm {
        lines
            .iter()
            .skip(1)
            .position(|l| l.trim_end() == "---" || l.trim_end() == "...")
            .map(|i| i + 1)
    } else {
        None
    };
    let Some(close) = close else {
        let Some(v) = value else {
            return text.to_string();
        };
        return format!("---{nl}{}{nl}---{nl}{text}", block(v).replace('\n', nl));
    };
    // The key's line, then the lines that belong to it (indented, or a sequence at its level).
    let is_key = |l: &str| -> bool {
        let Some((k, _)) = l.split_once(':') else {
            return false;
        };
        if l.starts_with([' ', '\t', '-', '#']) {
            return false;
        }
        let k = k.trim().trim_matches(['"', '\'']);
        k == name || k.eq_ignore_ascii_case(name)
    };
    let start = (1..close).find(|&i| is_key(lines[i]));
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match start {
        Some(i) => {
            let mut end = i + 1;
            while end < close
                && (lines[end].starts_with([' ', '\t'])
                    || lines[end].starts_with("- ")
                    || lines[end] == "-")
                && !lines[end].trim().is_empty()
            {
                end += 1;
            }
            // Keep the key as it is written (its case, its quotes).
            let written = lines[i]
                .split_once(':')
                .map(|(k, _)| k.trim_end())
                .unwrap_or(name);
            let replacement: Vec<String> = match value {
                Some(v) => block_as(written, v)
                    .split('\n')
                    .map(str::to_string)
                    .collect(),
                None => vec![],
            };
            out.splice(i..end, replacement);
        }
        None => {
            if let Some(v) = value {
                out.splice(close..close, block(v).split('\n').map(str::to_string));
            }
        }
    }
    out.join(nl)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = r#"filters:
  and:
    - file.name.startsWith("DKM O")
    - "!domains.isEmpty()"
properties:
  note.cro:
    displayName: cros
views:
  - type: table
    name: Table
    filters:
      and:
        - file.inFolder("Shared/Orders")
        - file.ext == "md"
    order:
      - file.name
      - Prep-time(min)
      - Cost efficiency
    sort:
      - property: file.name
        direction: DESC
    columnSize:
      note.order: 182
  - type: cards
    name: Cards
    groupOrder:
      - null
      - "[[Ann Lee]]"
"#;

    #[test]
    fn bases_round_trip_unchanged() {
        let v: Value = serde_yaml_ng::from_str(BASE).unwrap();
        assert_eq!(emit(&v), BASE);
    }

    #[test]
    fn strings_quote_only_when_needed() {
        for (s, want) in [
            ("plain words", "plain words"),
            ("file.ext == \"md\"", "file.ext == \"md\""),
            ("[[Link]]", "\"[[Link]]\""),
            ("a: b", "\"a: b\""),
            ("true", "\"true\""),
            ("12", "\"12\""),
            ("2026-11-28", "2026-11-28"),
            ("#tag", "\"#tag\""),
            ("", "\"\""),
            ("-x", "-x"),
        ] {
            assert_eq!(string(s), want, "{s}");
        }
    }

    #[test]
    fn one_property_changes_and_the_rest_stays() {
        let note = "---\ntags: [a, b]\nstatus: draft   # keep me\nowners:\n  - Ann\n  - Bo\nrating: 3\n---\n# Note\n";
        let set = |k: &str, v: serde_json::Value| set_property(note, k, Some(&from_json(&v)));
        assert_eq!(
            set("status", serde_json::json!("done")),
            "---\ntags: [a, b]\nstatus: done\nowners:\n  - Ann\n  - Bo\nrating: 3\n---\n# Note\n"
        );
        assert_eq!(
            set("owners", serde_json::json!(["Cy"])),
            "---\ntags: [a, b]\nstatus: draft   # keep me\nowners:\n  - Cy\nrating: 3\n---\n# Note\n"
        );
        assert_eq!(
            set("Rating", serde_json::json!(4)),
            "---\ntags: [a, b]\nstatus: draft   # keep me\nowners:\n  - Ann\n  - Bo\nrating: 4\n---\n# Note\n",
            "names match without case, as in bases"
        );
        assert_eq!(
            set("due", serde_json::json!("2026-12-01")),
            "---\ntags: [a, b]\nstatus: draft   # keep me\nowners:\n  - Ann\n  - Bo\nrating: 3\ndue: 2026-12-01\n---\n# Note\n"
        );
        assert_eq!(
            set_property(note, "owners", None),
            "---\ntags: [a, b]\nstatus: draft   # keep me\nrating: 3\n---\n# Note\n"
        );
        assert_eq!(
            set_property("# Bare\n", "done", Some(&Value::Bool(true))),
            "---\ndone: true\n---\n# Bare\n"
        );
        assert_eq!(
            set_property(
                "---\na: 1\n---\n",
                "link",
                Some(&Value::String("[[X]]".into()))
            ),
            "---\na: 1\nlink: \"[[X]]\"\n---\n"
        );
        assert_eq!(
            set_property(
                "---\r\na: 1\r\n---\r\n",
                "a",
                Some(&Value::Number(2.into()))
            ),
            "---\r\na: 2\r\n---\r\n"
        );
        let seq_at_key_level = "---\ntags:\n- x\n- y\nb: 1\n---\n";
        assert_eq!(
            set_property(
                seq_at_key_level,
                "tags",
                Some(&from_json(&serde_json::json!(["z"])))
            ),
            "---\ntags:\n  - z\nb: 1\n---\n"
        );
    }
}
