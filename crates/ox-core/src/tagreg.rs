//! The tag registry (OX-32): `.ox/tags.yaml` declares tag namespaces, with descriptions.
//! Completion offers registered tags first; a tag whose top-level namespace is not declared gets
//! a warning. Without the file there is no registry and no warnings.
//!
//! ```yaml
//! todo: Things to do
//! todo/later: Put off until later
//! lab: Research group
//! ```
//!
//! A plain list (`- todo`) also works. Tags are matched without regard to case, as in Obsidian.

use crate::graph::TagCount;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

pub const PATH: &str = ".ox/tags.yaml";

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct TagRegistry {
    /// Declared tags (without `#`) and their descriptions, in file order.
    pub tags: Vec<(String, String)>,
    /// Top-level namespaces, lowercase.
    pub namespaces: BTreeSet<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The top-level part of a tag: `todo` for `todo/later/moving`.
pub fn namespace(tag: &str) -> &str {
    let t = tag.trim_start_matches('#');
    t.split('/').next().unwrap_or(t)
}

impl TagRegistry {
    pub fn load(root: &Path) -> Option<TagRegistry> {
        let text = std::fs::read_to_string(root.join(PATH)).ok()?;
        Some(Self::parse(&text))
    }

    pub fn parse(text: &str) -> TagRegistry {
        let mut reg = TagRegistry::default();
        let value = match crate::parse::parse_yaml(text) {
            Ok(v) => v,
            Err(e) => {
                reg.error = Some(format!("{PATH}: {e}"));
                return reg;
            }
        };
        let mut add = |tag: &str, desc: String| {
            let tag = tag.trim().trim_start_matches('#').trim_end_matches('/');
            if !tag.is_empty() && !reg.tags.iter().any(|(t, _)| t.eq_ignore_ascii_case(tag)) {
                reg.namespaces.insert(namespace(tag).to_lowercase());
                reg.tags.push((tag.to_string(), desc));
            }
        };
        match value {
            Value::Object(map) => {
                for (k, v) in map {
                    let desc = match v {
                        Value::String(s) => s,
                        Value::Object(o) => o
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        _ => String::new(),
                    };
                    add(&k, desc);
                }
            }
            Value::Array(items) => {
                for item in items {
                    if let Some(s) = item.as_str() {
                        add(s, String::new());
                    }
                }
            }
            Value::Null => {}
            _ => reg.error = Some(format!("{PATH}: expected a mapping of tag: description")),
        }
        reg
    }

    /// Whether the tag's top-level namespace is declared.
    pub fn declares(&self, tag: &str) -> bool {
        self.namespaces.contains(&namespace(tag).to_lowercase())
    }

    pub fn description(&self, tag: &str) -> Option<&str> {
        let t = tag.trim_start_matches('#');
        self.tags
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(t))
            .map(|(_, d)| d.as_str())
    }
}

/// A starting `.ox/tags.yaml` from the tags in use: every namespace, and the tags under it used
/// in at least `min_uses` notes, with counts as comments.
pub fn generate(counts: &[TagCount], min_uses: usize) -> String {
    let mut out = String::from(
        "# Tag registry for Ox: declared namespaces get no warning, and completion offers these\n\
         # tags first. Add a description after the colon. Tags are matched without regard to case.\n",
    );
    let mut namespaces: Vec<&TagCount> = counts.iter().filter(|c| !c.tag.contains('/')).collect();
    namespaces.sort_by_key(|a| a.tag.to_lowercase());
    let mut seen = BTreeSet::new();
    for ns in namespaces {
        if !seen.insert(ns.tag.to_lowercase()) {
            continue;
        }
        out.push_str(&format!(
            "\n{}: \"\"  # {} notes\n",
            yaml_key(&ns.tag),
            ns.count
        ));
        let prefix = format!("{}/", ns.tag.to_lowercase());
        let mut kids: Vec<&TagCount> = counts
            .iter()
            .filter(|c| c.tag.to_lowercase().starts_with(&prefix) && c.count >= min_uses)
            .collect();
        kids.sort_by(|a, b| a.tag.cmp(&b.tag));
        for k in kids {
            out.push_str(&format!("{}: \"\"  # {}\n", yaml_key(&k.tag), k.count));
        }
    }
    out
}

fn yaml_key(tag: &str) -> String {
    if tag
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '/' | '_' | '-'))
        && !tag.starts_with(|c: char| c.is_ascii_digit())
    {
        tag.to_string()
    } else {
        format!("\"{}\"", tag.replace('"', "\\\""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_maps_and_lists() {
        let r = TagRegistry::parse(
            "todo: Things to do\ntodo/later: Put off\nLAB:\n  description: Research group\n",
        );
        assert!(r.error.is_none());
        assert_eq!(r.tags.len(), 3);
        assert!(
            r.declares("todo/later/moving") && r.declares("#lab/seminar") && r.declares("Todo")
        );
        assert!(!r.declares("nonsense/x"));
        assert_eq!(r.description("todo/later"), Some("Put off"));
        assert_eq!(r.description("lab"), Some("Research group"));
        let r = TagRegistry::parse("- todo\n- '#lab'\n");
        assert!(r.declares("lab/x") && r.declares("todo"));
        assert!(TagRegistry::parse("todo: [").error.is_some());
        assert!(TagRegistry::parse("42").error.is_some());
    }

    #[test]
    fn generates_from_counts() {
        let c = |tag: &str, count| TagCount {
            tag: tag.into(),
            count,
            direct: count,
        };
        let text = generate(
            &[
                c("todo", 30),
                c("todo/later", 20),
                c("todo/rare", 1),
                c("lab", 5),
                c("2024", 3),
            ],
            2,
        );
        let r = TagRegistry::parse(&text);
        assert!(r.error.is_none(), "{text}");
        assert_eq!(
            r.tags.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(),
            ["2024", "lab", "todo", "todo/later"]
        );
        assert!(text.contains("todo: \"\"  # 30 notes"), "{text}");
    }
}
