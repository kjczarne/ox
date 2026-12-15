//! A logbook's settings, `.logbook/config.toml` (OX-145). The file also marks the folder as a
//! logbook: strictness comes from it, not from any switch in Ox.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DIR: &str = ".logbook";
pub const FILE: &str = ".logbook/config.toml";

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub ids: Ids,
    pub log: Log,
    pub paths: Paths,
    pub blobs: Blobs,
    pub timestamps: Timestamps,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Ids {
    /// The prefix of entries whose kind names none.
    pub entry_prefix: String,
}

impl Default for Ids {
    fn default() -> Self {
        Ids {
            entry_prefix: "EXP".into(),
        }
    }
}

/// How far an entity's log reaches into what was derived from it (Hydrox's FR-15).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Depth {
    #[default]
    All,
    N(u32),
}

impl Depth {
    pub fn parse(s: &str) -> Option<Depth> {
        match s.trim() {
            "all" => Some(Depth::All),
            n => n.parse().ok().map(Depth::N),
        }
    }

    /// Whether `d` generations down are within reach.
    pub fn reaches(self, d: u32) -> bool {
        match self {
            Depth::All => true,
            Depth::N(n) => d <= n,
        }
    }
}

impl Serialize for Depth {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Depth::All => s.serialize_str("all"),
            Depth::N(n) => s.serialize_u32(*n),
        }
    }
}

impl<'de> Deserialize<'de> for Depth {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            N(u32),
            S(String),
        }
        match Repr::deserialize(d)? {
            Repr::N(n) => Ok(Depth::N(n)),
            Repr::S(s) => Depth::parse(&s)
                .ok_or_else(|| serde::de::Error::custom("depth is a number or \"all\"")),
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Log {
    pub depth: Depth,
}

/// Where new records go: templates with `{kind}`, `{id}`, `{prefix}`, `{label}`, `{date}`,
/// `{year}` and `{month}`, relative to the logbook. A kind's template in `kinds` comes first,
/// then `entity` or `entry`. Records can be moved anywhere afterwards: the logbook finds them by
/// their frontmatter, not their path.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Paths {
    pub entity: String,
    pub entry: String,
    pub kinds: BTreeMap<String, String>,
}

impl Default for Paths {
    fn default() -> Self {
        Paths {
            entity: "{kind}/{id}.md".into(),
            entry: "{kind}/{id}.md".into(),
            kinds: BTreeMap::new(),
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Blobs {
    /// The blob store: relative to the logbook, or absolute. Git ignores it.
    pub dir: String,
}

impl Default for Blobs {
    fn default() -> Self {
        Blobs {
            dir: ".logbook/blobs".into(),
        }
    }
}

/// Trusted timestamps for sealed entries (OX-164): RFC 3161 authorities, tried in order.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Timestamps {
    pub authorities: Vec<String>,
}

/// The placeholders a path template may use.
pub const PLACEHOLDERS: &[&str] = &["kind", "id", "prefix", "label", "date", "year", "month"];

/// What fills a path template's placeholders.
#[derive(Clone, Debug, Default)]
pub struct PathVars<'a> {
    pub kind: &'a str,
    pub id: &'a str,
    pub label: Option<&'a str>,
    /// `YYYY-MM-DD`: an entry's date, or the day an entity is made.
    pub date: &'a str,
}

impl Paths {
    /// The template for a new record of `kind` (a name, without the version).
    pub fn template(&self, kind: &str, entity: bool) -> &str {
        match self.kinds.get(kind) {
            Some(t) => t,
            None if entity => &self.entity,
            None => &self.entry,
        }
    }
}

/// Check a path template: known placeholders, relative, inside the logbook, a Markdown file.
pub fn check_template(t: &str) -> Result<(), String> {
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        let Some(j) = rest[i..].find('}') else {
            return Err(format!("`{t}`: a `{{` is not closed"));
        };
        let name = &rest[i + 1..i + j];
        if !PLACEHOLDERS.contains(&name) {
            return Err(format!(
                "`{t}`: `{{{name}}}` is not a placeholder; there is {}",
                PLACEHOLDERS
                    .iter()
                    .map(|p| format!("{{{p}}}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        rest = &rest[i + j + 1..];
    }
    if t.starts_with('/') || t.contains('\\') || t.split('/').any(|c| c == ".." || c.is_empty()) {
        return Err(format!(
            "`{t}`: a path inside the logbook, with `/` between folders"
        ));
    }
    if t.split('/').any(|c| c.starts_with('.')) {
        return Err(format!("`{t}`: records are not kept in hidden folders"));
    }
    if !t.ends_with(".md") {
        return Err(format!("`{t}`: a record is a Markdown file, ending `.md`"));
    }
    Ok(())
}

/// A file name's worth of `s`: what file systems refuse becomes `-`.
fn file_safe(s: &str) -> String {
    let out: String = s
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|#^[]".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    out.trim().trim_start_matches('.').trim().to_string()
}

/// Fill in a path template.
pub fn expand(t: &str, v: &PathVars) -> String {
    let prefix = crate::id::prefix_of(v.id).unwrap_or("");
    let label = v
        .label
        .map(file_safe)
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| v.id.to_string());
    let year = v.date.get(0..4).unwrap_or("");
    let month = v.date.get(5..7).unwrap_or("");
    t.replace("{kind}", v.kind)
        .replace("{id}", v.id)
        .replace("{prefix}", prefix)
        .replace("{label}", &label)
        .replace("{date}", v.date)
        .replace("{year}", year)
        .replace("{month}", month)
}

impl Config {
    /// Read `.logbook/config.toml`, and check what TOML's types cannot.
    pub fn parse(text: &str) -> Result<Config, String> {
        let c: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        if !crate::id::is_prefix(&c.ids.entry_prefix) {
            return Err(format!(
                "ids.entry_prefix: `{}` can't be an ID prefix: capital letters and digits, from a letter, at most 16",
                c.ids.entry_prefix
            ));
        }
        for t in [&c.paths.entity, &c.paths.entry]
            .into_iter()
            .chain(c.paths.kinds.values())
        {
            check_template(t).map_err(|e| format!("paths: {e}"))?;
        }
        for k in c.paths.kinds.keys() {
            if !crate::kinds::is_name(k) {
                return Err(format!("paths.kinds: `{k}` can't name a kind"));
            }
        }
        if c.blobs.dir.trim().is_empty() {
            return Err("blobs.dir: empty".into());
        }
        for a in &c.timestamps.authorities {
            if !(a.starts_with("https://") || a.starts_with("http://")) {
                return Err(format!(
                    "timestamps.authorities: `{a}` is not an http(s) address"
                ));
            }
        }
        Ok(c)
    }
}

/// The file `ox logbook init` writes: every setting, at its default, explained.
pub const TEMPLATE: &str = r#"# A logbook (Ox): records of entities and the entries about them, checked strictly.
# This file marks the folder as a logbook. See Ox's guide, "Logbook".

[ids]
# The ID prefix of entries whose kind names none.
entry_prefix = "EXP"

[log]
# How far an entity's log reaches into what was derived from it: 0, a number of
# generations, or "all".
depth = "all"

[paths]
# Where new records go, relative to the logbook. Placeholders: {kind} {id} {prefix}
# {label} {date} {year} {month}. A kind's line under [paths.kinds] comes first. Records
# can be moved anywhere afterwards: they are found by their frontmatter, not their path.
entity = "{kind}/{id}.md"
entry = "{kind}/{id}.md"

[paths.kinds]
# lot = "lots/{year}/{id}.md"

[blobs]
# The blob store for attachments and result tables, written once by SHA-256. Git ignores it;
# `ox logbook lfs` keeps it in the repository through Git LFS instead. An absolute path puts
# it in a folder of its own, such as a synced one.
dir = ".logbook/blobs"

[timestamps]
# RFC 3161 timestamp authorities, tried in order when an entry is sealed, for example
# ["https://tsa.example.org/tsr"]. A token goes in .logbook/timestamps/<ID>.tsr; offline, it is
# asked for at the next commit. Keep the authorities' CA certificates beside the tokens, as
# .logbook/timestamps/<name>.pem: `ox logbook verify` checks each token's signature with them.
authorities = []
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ox_145_the_template_is_the_default() {
        assert_eq!(Config::parse(TEMPLATE).unwrap(), Config::default());
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn ox_145_path_templates_are_checked_and_filled_in() {
        let v = PathVars {
            kind: "lot",
            id: "LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC",
            label: Some("B7 / pool: 2"),
            date: "2026-11-20",
        };
        assert_eq!(
            expand("{kind}/{year}/{month}/{prefix}-{label}-{date}.md", &v),
            "lot/2026/11/LOT-B7 - pool- 2-2026-11-20.md"
        );
        assert_eq!(
            expand(
                "{label}.md",
                &PathVars {
                    label: Some("  "),
                    ..v.clone()
                }
            ),
            "LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC.md"
        );
        let c = Config::default();
        assert_eq!(c.paths.template("lot", true), "{kind}/{id}.md");
        for bad in [
            "{kind}/{name}.md",
            "/abs/{id}.md",
            "../{id}.md",
            "a//{id}.md",
            ".hidden/{id}.md",
            "{id}.txt",
            "{id",
        ] {
            assert!(check_template(bad).is_err(), "{bad}");
        }
        assert!(
            Config::parse("[paths]\nentity = \"{id}.txt\"\n")
                .unwrap_err()
                .contains("Markdown")
        );
        assert!(
            Config::parse("[ids]\nentry_prefix = \"exp\"\n")
                .unwrap_err()
                .contains("prefix")
        );
        assert!(Config::parse("[timestamps]\nauthorities = [\"tsa.example\"]\n").is_err());
    }

    #[test]
    fn ox_145_reads_depths_and_refuses_unknown_keys() {
        let c = Config::parse("[log]\ndepth = 2\n[paths.kinds]\nlot = \"lots/{id}.md\"\n").unwrap();
        assert_eq!(c.log.depth, Depth::N(2));
        assert_eq!(c.paths.kinds["lot"], "lots/{id}.md");
        assert!(Config::parse("[log]\ndepth = \"deep\"\n").is_err());
        assert!(Config::parse("[nope]\n").is_err());
        assert!(Depth::N(1).reaches(1) && !Depth::N(1).reaches(2) && Depth::All.reaches(99));
    }
}
