//! Metadata on a note's sections (P26): a `meta` code block of YAML right under a heading is
//! that section's frontmatter. `key=value` attributes on the heading itself
//! (`## Sync {startTime=14:00}`) are its short form. The parser (parse.rs) fills `Section`s;
//! this changes one key at a time, leaving every other line as it was.

use crate::parse::{self, ParsedNote};
use serde::Serialize;
use serde_json::{Map, Value};

/// The language of the block that holds a section's metadata.
pub const LANG: &str = "meta";

/// One heading's section: down to the next heading of its level or higher.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Section {
    /// The heading's zero-based line, and its level and text (without attributes).
    pub line: u32,
    pub level: u8,
    pub title: String,
    /// The heading's line as it reads.
    pub raw: String,
    /// The line after its last.
    pub end: u32,
    /// Its metadata: the block's keys, then the heading's attributes. `None` without any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<Value>,
    /// The block's lines, fences included.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block: Option<(u32, u32)>,
    /// Byte range of the block's YAML.
    #[serde(skip)]
    pub yaml: Option<(usize, usize)>,
    /// Why the block does not read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Something is written in it besides headings and metadata.
    pub has_text: bool,
}

impl Section {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.meta
            .as_ref()?
            .as_object()?
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    }
}

/// The block's keys, with the heading's attributes it does not have.
pub(crate) fn merge(block: Option<Value>, attrs: &[(String, String)]) -> Option<Value> {
    let mut m = match block {
        Some(Value::Object(m)) => m,
        Some(Value::Null) | None => Map::new(),
        Some(other) => return Some(other),
    };
    for (k, v) in attrs {
        if !m.keys().any(|x| x.eq_ignore_ascii_case(k)) {
            m.insert(k.clone(), Value::String(v.clone()));
        }
    }
    (!m.is_empty()).then_some(Value::Object(m))
}

/// The section whose heading is at `line`.
pub fn at(note: &ParsedNote, line: u32) -> Option<&Section> {
    note.sections.iter().find(|s| s.line == line)
}

/// The innermost section a line is in.
pub fn around(note: &ParsedNote, line: u32) -> Option<&Section> {
    note.sections
        .iter()
        .rev()
        .find(|s| s.line <= line && line < s.end)
}

/// Set (or with `null`, remove) keys of the section whose heading is at `line`. A key is
/// changed where it is, on the heading or in the block; a new one goes in the block, made if
/// there is none. `None` when no heading is there, or its block does not read.
pub fn set(text: &str, line: u32, values: &[(&str, Value)]) -> Option<String> {
    let mut text = text.to_string();
    for (key, value) in values {
        text = set_one(&text, line, key, value)?;
    }
    Some(text)
}

fn set_one(text: &str, line: u32, key: &str, value: &Value) -> Option<String> {
    let note = parse::parse_markdown(text);
    let s = at(&note, line)?;
    if s.error.is_some() {
        return None;
    }
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let in_block = |k: &str| {
        s.yaml.is_some_and(|(a, b)| {
            parse::parse_yaml(&text[a..b])
                .ok()
                .and_then(|v| {
                    v.as_object()
                        .map(|m| m.keys().any(|x| x.eq_ignore_ascii_case(k)))
                })
                .unwrap_or(false)
        })
    };
    if !in_block(key) && s.get(key).is_some() {
        return Some(set_attr(text, line, key, value));
    }
    let yaml = (!value.is_null()).then(|| crate::yamlw::from_json(value));
    if let Some((a, b)) = s.yaml {
        let inner = format!("---{nl}{}---{nl}", &text[a..b]);
        let next = crate::yamlw::set_property(&inner, key, yaml.as_ref());
        let next = next
            .strip_prefix("---")
            .and_then(|t| t.strip_prefix(nl))
            .and_then(|t| t.strip_suffix(nl))
            .and_then(|t| t.strip_suffix("---"))?;
        return Some(format!("{}{next}{}", &text[..a], &text[b..]));
    }
    let Some(y) = yaml else {
        return Some(text.to_string());
    };
    let one = crate::yamlw::set_property("---\n---\n", key, Some(&y));
    let one = one.trim_start_matches("---\n").trim_end_matches("---\n");
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let cr = if nl == "\r\n" { "\r" } else { "" };
    let i = line as usize;
    if nl == "\r\n" && !lines[i].ends_with('\r') {
        lines[i].push('\r');
    }
    let mut block = vec![cr.to_string(), format!("```{LANG}{cr}")];
    block.extend(one.trim_end().split('\n').map(|l| format!("{l}{cr}")));
    block.push(format!("```{cr}"));
    // What follows keeps a blank line before it.
    match lines.get(i + 1) {
        Some(l) if l.trim().is_empty() => {}
        _ => block.push(String::new() + if i + 1 < lines.len() { cr } else { "" }),
    }
    lines.splice(i + 1..i + 1, block);
    Some(lines.join("\n"))
}

/// Change or remove one attribute of the heading at `line`.
fn set_attr(text: &str, line: u32, key: &str, value: &Value) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let l = &mut lines[line as usize];
    let re = regex::Regex::new(&format!(
        r#"(?i)(\s*)\b({})=("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|[^\s}}]+)"#,
        regex::escape(key)
    ))
    .unwrap();
    let Some(open) = l.rfind('{') else {
        return text.to_string();
    };
    let (head, attrs) = l.split_at(open);
    let attrs = match value {
        Value::Null => re.replace(attrs, "").into_owned(),
        v => {
            let v = match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            let v = v.replace('\\', "\\\\").replace('"', "\\\"");
            re.replace(attrs, |c: &regex::Captures| {
                format!("{}{}=\"{v}\"", &c[1], &c[2])
            })
            .into_owned()
        }
    };
    let next = if attrs
        .trim_end()
        .trim_start_matches('{')
        .trim_end_matches('}')
        .trim()
        .is_empty()
    {
        let cr = if attrs.ends_with('\r') { "\r" } else { "" };
        format!("{}{cr}", head.trim_end())
    } else {
        format!("{head}{attrs}").replacen("{ ", "{", 1)
    };
    *l = next;
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_markdown;
    use serde_json::json;

    const DAY: &str = "---\ntags: [daily]\n---\n# Day\n\n## Project meeting\n\n```meta\nstartTime: \"14:00\"   # sharp\nattendees: [\"[[Jane Doe]]\"]\ntags: [work/launch]\n```\n\n- Moved the launch\n\n### Next\n\n## Weekly sync {#sync startTime=\"09:30\" .event}\n\n## Work Log\nDone things\n";

    #[test]
    fn a_meta_block_under_a_heading_is_its_sections() {
        let n = parse_markdown(DAY);
        let s: Vec<_> = n
            .sections
            .iter()
            .map(|s| (s.title.as_str(), s.line, s.end, s.has_text))
            .collect();
        assert_eq!(
            s,
            [
                ("Day", 3, 22, true),
                ("Project meeting", 5, 17, true),
                ("Next", 15, 17, false),
                ("Weekly sync", 17, 19, false),
                ("Work Log", 19, 22, true),
            ]
        );
        assert_eq!(n.sections[1].get("starttime"), Some(&json!("14:00")));
        assert_eq!(n.sections[1].block, Some((7, 11)));
        assert_eq!(n.sections[3].meta, Some(json!({ "startTime": "09:30" })));
        assert!(n.sections[0].meta.is_none() && n.sections[2].meta.is_none());
        // Its tags and links count for the note, each link by its key; its keys do not.
        assert_eq!(n.tags, ["daily", "work/launch"]);
        let l = n.links.iter().find(|l| l.target == "Jane Doe").unwrap();
        assert_eq!((l.key.as_deref(), l.line), (Some("attendees"), 9));
        assert!(n.frontmatter.unwrap().get("startTime").is_none());
    }

    #[test]
    fn only_right_under_a_heading() {
        for t in [
            "```meta\na: 1\n```\n",
            "# H\ntext\n```meta\na: 1\n```\n",
            "# H\n```meta\na: 1\n```\n```meta\nb: 2\n```\n",
        ] {
            let n = parse_markdown(t);
            assert_eq!(n.stray_meta.len(), 1, "{t}");
            assert!(n.sections.iter().all(|s| s.get("b").is_none()));
        }
        let n = parse_markdown("# H\n\n```meta\na: [1\n```\n");
        assert!(n.sections[0].error.is_some() && n.sections[0].meta.is_none());
        // Not closed: not metadata.
        assert!(
            parse_markdown("# H\n```meta\na: 1\n").sections[0]
                .meta
                .is_none()
        );
    }

    #[test]
    fn a_setext_heading_has_one_too() {
        let n = parse_markdown("Intro\n\nMeeting\n---\n```meta\na: 1\n```\n");
        assert_eq!(n.sections[0].get("a"), Some(&json!(1)));
        assert!(!n.sections[0].has_text);
    }

    #[test]
    fn a_key_is_changed_where_it_is() {
        let t = set(
            DAY,
            5,
            &[("startTime", json!("15:00")), ("date", json!("2027-01-13"))],
        )
        .unwrap();
        assert_eq!(
            t,
            DAY.replace("startTime: \"14:00\"   # sharp", "startTime: \"15:00\"")
                .replace(
                    "tags: [work/launch]\n```",
                    "tags: [work/launch]\ndate: 2027-01-13\n```"
                )
        );
        let t = set(DAY, 17, &[("startTime", json!("10:00"))]).unwrap();
        assert_eq!(t, DAY.replace("startTime=\"09:30\"", "startTime=\"10:00\""));
        let t = set(DAY, 17, &[("startTime", Value::Null)]).unwrap();
        assert_eq!(t, DAY.replace(" startTime=\"09:30\"", ""));
        assert_eq!(
            set("## A {b=c}\nx", 0, &[("b", Value::Null)]).unwrap(),
            "## A\nx"
        );
        assert_eq!(set(DAY, 6, &[("a", json!(1))]), None);
        assert_eq!(
            set("# H\n\n```meta\na: [1\n```\n", 0, &[("b", json!(1))]),
            None
        );
    }

    #[test]
    fn a_block_is_made_when_there_is_none() {
        assert_eq!(
            set(
                "## A\n\ntext\n",
                0,
                &[("startTime", json!("14:00")), ("endTime", json!("15:00"))]
            )
            .unwrap(),
            "## A\n\n```meta\nstartTime: \"14:00\"\nendTime: \"15:00\"\n```\n\ntext\n"
        );
        assert_eq!(
            set("## A\ntext", 0, &[("a", json!(1))]).unwrap(),
            "## A\n\n```meta\na: 1\n```\n\ntext"
        );
        assert_eq!(
            set("## A", 0, &[("a", json!(1))]).unwrap(),
            "## A\n\n```meta\na: 1\n```\n"
        );
        let crlf = set("## A\r\n\r\ntext\r\n", 0, &[("a", json!(1))]).unwrap();
        assert_eq!(crlf, "## A\r\n\r\n```meta\r\na: 1\r\n```\r\n\r\ntext\r\n");
        assert_eq!(
            set(&crlf, 0, &[("a", json!(2))]).unwrap(),
            crlf.replace("a: 1", "a: 2")
        );
        assert_eq!(set("## A\n", 0, &[("a", Value::Null)]).unwrap(), "## A\n");
    }
}
