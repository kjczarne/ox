//! Frontmatter schemas (OX-33): JSON Schema 2020-12, written in YAML (or JSON), in the folders
//! named by `[schemas] dirs` (default `.ox/schemas/`). `name.yaml` or `name@version.yaml` is the
//! schema for notes with `kind: name` or `kind: name@version` (the Logbook's convention), and so
//! is `name/version.yaml` one folder down (OX-144), as a logbook lays out its kinds. Notes
//! without `kind` get the schema of the first `[[schemas.rules]]` entry whose folder glob or tag
//! matches; other notes are open-ended and only get the base checks in `lint`.

use crate::config::{SchemaRule, SchemasConfig};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

pub struct Schema {
    pub name: String,
    pub version: Option<String>,
    /// Vault-relative path of the schema file.
    pub file: String,
    pub json: Value,
    validator: Option<jsonschema::Validator>,
    /// Why the schema could not be compiled.
    pub error: Option<String>,
}

impl Schema {
    /// `name@version`, or `name`.
    pub fn id(&self) -> String {
        match &self.version {
            Some(v) => format!("{}@{v}", self.name),
            None => self.name.clone(),
        }
    }
}

#[derive(Default)]
pub struct Schemas {
    pub list: Vec<Schema>,
    /// Files that could not be read or parsed.
    pub errors: Vec<String>,
}

/// How a note's schema was chosen.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Selection {
    /// `name@version` of the schema.
    pub id: String,
    pub file: String,
    /// "kind", or the matching rule ("folder Projects/**", "tag #meeting").
    pub reason: String,
}

/// One schema violation, located by a JSON pointer into the frontmatter.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Problem {
    pub pointer: String,
    pub message: String,
    /// The key the problem is about (for a missing key, the missing key).
    pub key: Option<String>,
}

fn version_key(v: &str) -> Vec<u64> {
    v.split(['.', '-'])
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

/// A path glob as a regex: `**` crosses folders, `*` and `?` do not. A pattern without glob
/// characters matches the folder and everything in it.
pub fn glob_regex(pattern: &str) -> Regex {
    let p = pattern.trim().trim_start_matches('/');
    let p = if p.contains(['*', '?']) {
        p.to_string()
    } else {
        format!("{}/**", p.trim_end_matches('/'))
    };
    let mut re = String::from("^");
    let chars: Vec<char> = p.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' if chars.get(i + 1) == Some(&'*') => {
                if chars.get(i + 2) == Some(&'/') {
                    re.push_str("(?:.*/)?");
                    i += 3;
                } else {
                    re.push_str(".*");
                    i += 2;
                }
                continue;
            }
            '*' => re.push_str("[^/]*"),
            '?' => re.push_str("[^/]"),
            c => re.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    re.push('$');
    Regex::new(&re).unwrap_or_else(|_| Regex::new("^$").unwrap())
}

fn rule_matches(rule: &SchemaRule, path: &str, tags: &[String]) -> Option<String> {
    if let Some(f) = &rule.folder
        && glob_regex(f).is_match(path)
    {
        return Some(format!("folder {f}"));
    }
    if let Some(t) = &rule.tag {
        let t = t.trim_start_matches('#').to_lowercase();
        let prefix = format!("{t}/");
        if tags.iter().any(|x| {
            let x = x.to_lowercase();
            x == t || x.starts_with(&prefix)
        }) {
            return Some(format!("tag #{t}"));
        }
    }
    None
}

/// Schema files in a folder: `name.yaml`, `name@version.yaml`, and `name/version.yaml` one
/// folder down (as a logbook lays out its kinds). Each with its vault path, name and version.
fn schema_files(
    root: &Path,
    rel_dir: &str,
) -> Vec<(String, std::path::PathBuf, String, Option<String>)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root.join(rel_dir)) else {
        return out;
    };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    let split = |fname: &str| -> Option<String> {
        let (stem, ext) = fname.rsplit_once('.')?;
        (matches!(ext, "yaml" | "yml" | "json") && !stem.starts_with('.')).then(|| stem.to_string())
    };
    for p in paths {
        let Some(fname) = p.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        if p.is_dir() {
            if fname.starts_with('.') {
                continue;
            }
            let Ok(inner) = std::fs::read_dir(&p) else {
                continue;
            };
            let mut files: Vec<_> = inner
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            files.sort();
            for f in files {
                let Some(vname) = f.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if let Some(version) = split(vname) {
                    let file = format!("{rel_dir}/{fname}/{vname}");
                    out.push((file, f.clone(), fname.clone(), Some(version)));
                }
            }
        } else if let Some(stem) = split(&fname) {
            let (name, version) = match stem.split_once('@') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None => (stem.clone(), None),
            };
            out.push((format!("{rel_dir}/{fname}"), p, name, version));
        }
    }
    out
}

impl Schema {
    /// A schema from its JSON, compiled (`error` says why it could not be).
    pub fn new(name: String, version: Option<String>, file: String, json: Value) -> Schema {
        let compiled = jsonschema::options()
            .with_draft(jsonschema::Draft::Draft202012)
            .should_validate_formats(true)
            .build(&json);
        let (validator, error) = match compiled {
            Ok(v) => (Some(v), None),
            Err(e) => (None, Some(e.to_string())),
        };
        Schema {
            name,
            version,
            file,
            json,
            validator,
            error,
        }
    }
}

impl Schemas {
    pub fn load(root: &Path, cfg: &SchemasConfig) -> Schemas {
        let mut out = Schemas::default();
        for dir in &cfg.dirs {
            let rel_dir = dir.trim_matches('/');
            for (file, abs, name, version) in schema_files(root, rel_dir) {
                let text = match std::fs::read_to_string(&abs) {
                    Ok(t) => t,
                    Err(e) => {
                        out.errors.push(format!("{file}: {e}"));
                        continue;
                    }
                };
                let json = if file.ends_with(".json") {
                    serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())
                } else {
                    crate::parse::parse_yaml(&text)
                };
                let json = match json {
                    Ok(v) if v.is_object() => v,
                    Ok(_) => {
                        out.errors
                            .push(format!("{file}: a schema must be a mapping"));
                        continue;
                    }
                    Err(e) => {
                        out.errors.push(format!("{file}: {e}"));
                        continue;
                    }
                };
                out.add(Schema::new(name, version, file, json));
            }
        }
        out
    }

    /// Add a schema, read from a file or made by a core module (a logbook's kinds).
    pub fn add(&mut self, schema: Schema) {
        if let Some(e) = &schema.error {
            self.errors.push(format!("{}: {e}", schema.file));
        }
        self.list.push(schema);
    }

    /// The schema for `kind`: `name@version` exactly, or for `name` the unversioned file, else
    /// the highest version.
    pub fn get(&self, kind: &str) -> Option<&Schema> {
        let kind = kind.trim();
        match kind.split_once('@') {
            Some((n, v)) => self
                .list
                .iter()
                .find(|s| s.name == n && s.version.as_deref() == Some(v)),
            None => self
                .list
                .iter()
                .find(|s| s.name == kind && s.version.is_none())
                .or_else(|| {
                    self.list
                        .iter()
                        .filter(|s| s.name == kind)
                        .max_by_key(|s| version_key(s.version.as_deref().unwrap_or("")))
                }),
        }
    }

    /// Choose a note's schema. `Err` names a `kind` or rule schema that does not exist.
    pub fn select(
        &self,
        cfg: &SchemasConfig,
        path: &str,
        fm: Option<&Value>,
        tags: &[String],
    ) -> Result<Option<(&Schema, Selection)>, String> {
        let sel = |s: &Schema, reason: String| Selection {
            id: s.id(),
            file: s.file.clone(),
            reason,
        };
        if let Some(kind) = fm.and_then(|f| f.get("kind")).and_then(Value::as_str)
            && !kind.trim().is_empty()
        {
            return match self.get(kind) {
                Some(s) => Ok(Some((s, sel(s, "kind".into())))),
                None => Err(format!(
                    "No schema for kind `{kind}` (looked in {})",
                    cfg.dirs.join(", ")
                )),
            };
        }
        for rule in &cfg.rules {
            if let Some(reason) = rule_matches(rule, path, tags) {
                return match self.get(&rule.schema) {
                    Some(s) => Ok(Some((s, sel(s, reason)))),
                    None => Err(format!(
                        "No schema `{}` for the rule \"{reason}\" in .ox/config.toml",
                        rule.schema
                    )),
                };
            }
        }
        Ok(None)
    }
}

/// Validate frontmatter against a schema.
pub fn validate(schema: &Schema, fm: &Value) -> Vec<Problem> {
    let Some(v) = &schema.validator else {
        return vec![Problem {
            pointer: String::new(),
            message: format!(
                "The schema {} does not compile: {}",
                schema.file,
                schema.error.as_deref().unwrap_or("?")
            ),
            key: None,
        }];
    };
    let mut out: Vec<Problem> = v
        .iter_errors(fm)
        .map(|e| {
            let pointer = e.instance_path().as_str().to_string();
            let top = pointer
                .trim_start_matches('/')
                .split('/')
                .next()
                .filter(|s| !s.is_empty())
                .map(unescape);
            match e.kind() {
                jsonschema::error::ValidationErrorKind::Required { property } => {
                    let key = property.as_str().unwrap_or("").to_string();
                    let at = if pointer.is_empty() {
                        String::new()
                    } else {
                        format!(" in `{}`", pointer.trim_start_matches('/'))
                    };
                    Problem {
                        message: format!("Missing required key `{key}`{at}"),
                        key: Some(key),
                        pointer,
                    }
                }
                jsonschema::error::ValidationErrorKind::AdditionalProperties { unexpected } => {
                    let first = unexpected.first().cloned();
                    Problem {
                        message: format!(
                            "Unexpected key{} {}",
                            if unexpected.len() == 1 { "" } else { "s" },
                            unexpected
                                .iter()
                                .map(|k| format!("`{k}`"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        pointer: match &first {
                            Some(k) => format!("{pointer}/{k}"),
                            None => pointer,
                        },
                        key: first,
                    }
                }
                _ => Problem {
                    message: match &top {
                        Some(_) => format!("`{}`: {e}", pointer.trim_start_matches('/')),
                        None => e.to_string(),
                    },
                    key: top,
                    pointer,
                },
            }
        })
        .collect();
    out.dedup();
    out
}

fn unescape(s: &str) -> String {
    s.replace("~1", "/").replace("~0", "~")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn setup() -> (tempfile::TempDir, Schemas, SchemasConfig) {
        let dir = tempfile::tempdir().unwrap();
        let s = dir.path().join(".ox/schemas");
        std::fs::create_dir_all(&s).unwrap();
        std::fs::write(
            s.join("project.yaml"),
            "type: object\nrequired: [status, owner]\nproperties:\n  status:\n    description: Where the project stands\n    enum: [planned, active, done]\n  owner: {type: string}\n  due: {type: string, format: date}\n",
        )
        .unwrap();
        std::fs::write(s.join("sample@1.0.yaml"), "type: object\nrequired: [id]\n").unwrap();
        std::fs::write(s.join("sample@1.2.yaml"), "type: object\nrequired: [id, target]\nadditionalProperties: false\nproperties: {id: {}, target: {}, kind: {}}\n").unwrap();
        std::fs::write(s.join("broken.yaml"), "type: [\n").unwrap();
        std::fs::write(s.join("bad.yaml"), "type: wrong\n").unwrap();
        let cfg = SchemasConfig {
            dirs: vec![".ox/schemas".into()],
            rules: vec![
                SchemaRule {
                    folder: Some("Projects/**".into()),
                    tag: None,
                    schema: "project".into(),
                },
                SchemaRule {
                    folder: None,
                    tag: Some("#meeting".into()),
                    schema: "meeting".into(),
                },
            ],
        };
        let schemas = Schemas::load(dir.path(), &cfg);
        (dir, schemas, cfg)
    }

    #[test]
    fn loads_and_picks_versions() {
        let (_d, s, _) = setup();
        assert_eq!(s.list.len(), 4, "{:?}", s.errors);
        assert_eq!(s.errors.len(), 2, "{:?}", s.errors);
        assert_eq!(s.get("sample").unwrap().id(), "sample@1.2");
        assert_eq!(s.get("sample@1.0").unwrap().id(), "sample@1.0");
        assert!(s.get("sample@9").is_none());
        assert_eq!(s.get("project").unwrap().file, ".ox/schemas/project.yaml");
    }

    #[test]
    fn ox_144_schemas_one_folder_down_are_name_and_version() {
        let (d, _, cfg) = setup();
        let lot = d.path().join(".ox/schemas/lot");
        std::fs::create_dir_all(&lot).unwrap();
        std::fs::write(lot.join("1.yaml"), "type: object\nrequired: [batch]\n").unwrap();
        std::fs::write(
            lot.join("2.yaml"),
            "type: object\nrequired: [batch, site]\n",
        )
        .unwrap();
        std::fs::write(lot.join("notes.txt"), "not a schema\n").unwrap();
        let s = Schemas::load(d.path(), &cfg);
        assert_eq!(s.get("lot").unwrap().id(), "lot@2", "the highest version");
        assert_eq!(s.get("lot@1").unwrap().file, ".ox/schemas/lot/1.yaml");
        let fm = serde_json::json!({"kind": "lot@2", "batch": "B1"});
        let (schema, _) = s
            .select(&cfg, "lots/b1.md", Some(&fm), &[])
            .unwrap()
            .unwrap();
        let problems = validate(schema, &fm);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].key.as_deref(), Some("site"));
    }

    #[test]
    fn selection_by_kind_then_rules() {
        let (_d, s, cfg) = setup();
        let pick = |path: &str, fm: Value, tags: &[&str]| {
            let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
            s.select(&cfg, path, Some(&fm), &tags)
                .map(|o| o.map(|(_, sel)| (sel.id, sel.reason)))
        };
        assert_eq!(
            pick("Lab/x.md", json!({"kind": "sample@1.0"}), &[]),
            Ok(Some(("sample@1.0".into(), "kind".into())))
        );
        assert_eq!(
            pick("Projects/Grant/plan.md", json!({}), &[]),
            Ok(Some(("project".into(), "folder Projects/**".into())))
        );
        assert_eq!(pick("x.md", json!({}), &[]), Ok(None));
        assert!(
            pick("x.md", json!({"kind": "nope"}), &[])
                .unwrap_err()
                .contains("nope")
        );
        assert!(
            pick("x.md", json!({}), &["meeting/weekly"])
                .unwrap_err()
                .contains("meeting")
        );
    }

    #[test]
    fn problems_name_the_key() {
        let (_d, s, _) = setup();
        let p = validate(
            s.get("project").unwrap(),
            &json!({"status": "paused", "due": "2026-13-45"}),
        );
        let msgs: Vec<&str> = p.iter().map(|p| p.message.as_str()).collect();
        assert!(msgs.contains(&"Missing required key `owner`"), "{msgs:?}");
        assert!(
            p.iter()
                .any(|p| p.key.as_deref() == Some("status") && p.pointer == "/status"),
            "{p:?}"
        );
        assert!(p.iter().any(|p| p.key.as_deref() == Some("due")), "{p:?}");
        let p = validate(
            s.get("sample").unwrap(),
            &json!({"id": "SMP-1", "target": "x", "extra": 1}),
        );
        assert_eq!(p.len(), 1);
        assert_eq!(
            (p[0].message.as_str(), p[0].key.as_deref()),
            ("Unexpected key `extra`", Some("extra"))
        );
    }

    #[test]
    fn globs() {
        assert!(glob_regex("Projects/**").is_match("Projects/a/b.md"));
        assert!(glob_regex("Projects").is_match("Projects/a.md"));
        assert!(!glob_regex("Projects").is_match("ProjectsX/a.md"));
        assert!(glob_regex("Meetings/*.md").is_match("Meetings/w1.md"));
        assert!(!glob_regex("Meetings/*.md").is_match("Meetings/2026/w1.md"));
        assert!(
            glob_regex("**/notes.md").is_match("notes.md")
                && glob_regex("**/notes.md").is_match("a/b/notes.md")
        );
    }
}
