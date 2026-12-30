//! Flashcards (P24): the vault's cards, found in its notes as they are indexed (`format.rs`),
//! their IDs and problems. Scheduling and progress are in `review.rs`, which a build without the
//! Flashcards plugin leaves out with the FSRS crate (the `flashcards` feature).

pub mod format;
#[cfg(feature = "flashcards")]
pub mod review;

use crate::config::Config;
use crate::index::{Index, note_stem};
use crate::lint::{Diagnostic, Severity};
use crate::parse::ParsedNote;
use crate::vault::{Error, LineEdit, Result, Vault};
use format::Card;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// Where progress is kept, a log for each device (`review.rs`). Committed with the vault.
pub const DIR: &str = ".ox/flashcards";

/// `[plugins.flashcards]`: the settings the core reads.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Percent of cards to remember when they come up.
    pub retention: f64,
    /// Days.
    pub max_interval: i32,
    pub new_per_day: usize,
    pub reviews_per_day: usize,
    /// The hour a day starts.
    pub day_start: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            retention: 90.0,
            max_interval: 3650,
            new_per_day: 20,
            reviews_per_day: 200,
            day_start: 4,
        }
    }
}

impl Settings {
    pub fn from_config(cfg: &Config) -> Settings {
        let mut s: Settings = cfg
            .plugins
            .get("flashcards")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        s.retention = s.retention.clamp(70.0, 97.0);
        s.max_interval = s.max_interval.clamp(1, 36500);
        s.day_start = s.day_start.clamp(0, 23);
        s
    }
}

pub(crate) fn enabled(cfg: &Config) -> bool {
    cfg.plugins
        .get("flashcards")
        .and_then(|p| p.get("enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// How to write cards, for agents: the skill in the repository, without its frontmatter.
pub fn guide() -> &'static str {
    let skill = include_str!("../../../../skills/ox-flashcards/SKILL.md");
    skill
        .strip_prefix("---\n")
        .and_then(|s| s.split_once("\n---\n"))
        .map_or(skill, |(_, body)| body.trim_start())
}

/// The vault's decks with how many cards each has, by name.
pub fn decks(v: &Vault) -> Vec<(String, usize)> {
    let mut n = std::collections::BTreeMap::new();
    for e in &cards(v).cards {
        *n.entry(e.deck.clone()).or_insert(0) += 1;
    }
    n.into_iter().collect()
}

/// A card in the vault.
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub card: Card,
    pub deck: String,
    /// The note's tags and the card's own.
    pub tags: Vec<String>,
    /// An earlier card has its ID: not reviewed until it is given one of its own.
    pub duplicate: bool,
}

/// The vault's cards, by path and line.
#[derive(Default)]
pub struct CardSet {
    pub cards: Vec<Entry>,
    by_id: HashMap<String, usize>,
}

impl CardSet {
    pub fn by_id(&self, id: &str) -> Option<&Entry> {
        self.by_id.get(id).map(|&i| &self.cards[i])
    }
}

/// The set of cards for an index version, and what `review.rs` keeps.
#[derive(Default)]
pub struct State {
    set: parking_lot::Mutex<Option<(u64, String, Arc<CardSet>)>>,
    #[cfg(feature = "flashcards")]
    pub(crate) book: parking_lot::Mutex<review::Book>,
}

/// A note's own deck: its frontmatter's `deck`, else its name.
fn note_deck(note: &ParsedNote, path: &str) -> String {
    note.frontmatter
        .as_ref()
        .and_then(|f| match f.get("deck")? {
            Value::String(s) => format::deck_name(s),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .unwrap_or_else(|| note_stem(path).to_string())
}

fn entries(note: &ParsedNote, path: &str) -> Vec<Entry> {
    if note.flashcards.is_empty() {
        return vec![];
    }
    let deck = note_deck(note, path);
    note.flashcards
        .iter()
        .map(|c| {
            let mut tags = note.tags.clone();
            tags.extend(c.tags.iter().filter(|t| !note.tags.contains(t)).cloned());
            Entry {
                path: path.to_string(),
                deck: c.deck.clone().unwrap_or_else(|| deck.clone()),
                tags,
                card: c.clone(),
                duplicate: false,
            }
        })
        .collect()
}

/// Cards in templates are not cards yet.
fn in_templates(cfg: &Config, path: &str) -> bool {
    let f = cfg.templates.folder.trim_matches('/');
    !f.is_empty() && path.strip_prefix(f).is_some_and(|r| r.starts_with('/'))
}

fn build(idx: &Index, cfg: &Config) -> CardSet {
    let mut set = CardSet::default();
    for e in idx.files.values() {
        let Some(note) = e.note.as_ref().filter(|n| !n.flashcards.is_empty()) else {
            continue;
        };
        if e.is_sidecar() || in_templates(cfg, &e.path) {
            continue;
        }
        for mut c in entries(note, &e.path) {
            if let Some(id) = &c.card.id {
                match set.by_id.entry(id.clone()) {
                    std::collections::hash_map::Entry::Occupied(_) => c.duplicate = true,
                    std::collections::hash_map::Entry::Vacant(v) => {
                        v.insert(set.cards.len());
                    }
                }
            }
            set.cards.push(c);
        }
    }
    set
}

/// The vault's cards, as its notes are now.
pub fn cards(v: &Vault) -> Arc<CardSet> {
    let cfg = v.config();
    let idx = v.index();
    let mut kept = v.flashcards.set.lock();
    if let Some((version, templates, set)) = kept.as_ref()
        && *version == idx.version
        && *templates == cfg.templates.folder
    {
        return set.clone();
    }
    let set = Arc::new(build(&idx, &cfg));
    *kept = Some((idx.version, cfg.templates.folder.clone(), set.clone()));
    set
}

/// A new ID: six characters, a letter first, that no card has.
pub fn new_id(taken: impl Fn(&str) -> bool) -> String {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz23456789";
    loop {
        let r = uuid::Uuid::new_v4().as_u128();
        let mut id = String::new();
        let mut n = r;
        for i in 0..6 {
            let m = if i == 0 { 26 } else { CHARS.len() as u128 };
            id.push(CHARS[(n % m) as usize] as char);
            n /= m;
        }
        if !taken(&id) {
            return id;
        }
    }
}

/// Which card is meant: by its ID, or by its note and question while it has none.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct CardRef {
    pub id: Option<String>,
    pub path: String,
    pub line: u32,
    pub front: String,
}

/// The card `r` names with its ID and its clozes' numbers written, if it lacked any: the ID.
/// The note is written through the normal save path, once for each card.
pub fn finish(v: &Vault, r: &CardRef) -> Result<String> {
    let set = cards(v);
    let e = match &r.id {
        Some(id) => set.by_id(id),
        None => set
            .cards
            .iter()
            .filter(|e| e.path == r.path && e.card.id.is_none() && e.card.front == r.front)
            .min_by_key(|e| e.card.line.abs_diff(r.line)),
    }
    .ok_or_else(|| Error::NotFound(format!("the flashcard in {}", r.path)))?;
    if !e.card.unfinished() {
        return Ok(e.card.id.clone().unwrap_or_default());
    }
    let id = match &e.card.id {
        Some(id) => id.clone(),
        None => new_id(|id| set.by_id(id).is_some()),
    };
    let text = v.read(&e.path)?.content;
    let expect: Vec<String> = text
        .split('\n')
        .skip(e.card.line as usize)
        .take((e.card.end - e.card.line + 1) as usize)
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();
    // The index may be behind the file by a moment: only the lines it knows are changed.
    let now = format::read(&text).0;
    if !now.contains(&e.card) {
        return Err(Error::Invalid(format!("{} changed: try again", e.path)));
    }
    let staged = v.stage_lines(&[LineEdit {
        path: e.path.clone(),
        line: e.card.line,
        new: e.card.finished(&expect, &id),
        expect,
    }])?;
    v.commit_lines(&staged)?;
    Ok(id)
}

/// A note's problems with its cards, for the editor: cards that are not, and IDs that another
/// card has (`note` may be newer than the index).
pub fn lint_note(v: &Vault, path: &str, note: &ParsedNote) -> Vec<Diagnostic> {
    if note.flashcards.is_empty() && note.flashcard_problems.is_empty() {
        return vec![];
    }
    let cfg = v.config();
    if !enabled(&cfg) || in_templates(&cfg, path) {
        return vec![];
    }
    let at = |line: u32, code: &str, message: String| Diagnostic {
        line,
        col: 0,
        end_line: line,
        end_col: u32::MAX,
        severity: Severity::Warning,
        message,
        source: "flashcards",
        key: None,
        code: Some(code.to_string()),
    };
    let mut out: Vec<Diagnostic> = note
        .flashcard_problems
        .iter()
        .map(|p| at(p.line, p.code, p.message().to_string()))
        .collect();
    let set = cards(v);
    let mut seen: HashMap<&str, u32> = HashMap::new();
    for c in &note.flashcards {
        let Some(id) = c.id.as_deref() else { continue };
        let first = match seen.get(id) {
            Some(line) => Some(format!("line {}", line + 1)),
            // The first card with an ID in the vault, unless it is one of this note's.
            None => set
                .by_id(id)
                .filter(|e| e.path.as_str() < path)
                .map(|e| e.path.clone()),
        };
        seen.entry(id).or_insert(c.line);
        if let Some(first) = first {
            out.push(at(
                c.line,
                "duplicate-id",
                format!(
                    "The flashcard ID {id} is already used ({first}): this card is not reviewed until it has its own"
                ),
            ));
        }
    }
    out
}

pub fn dispatch(v: &Vault, method: &str, p: Value) -> Result<Value> {
    if method == "flashcards.new_id" {
        let set = cards(v);
        return Ok(json!({ "id": new_id(|id| set.by_id(id).is_some()) }));
    }
    #[cfg(feature = "flashcards")]
    return review::dispatch(v, method, p);
    #[cfg(not(feature = "flashcards"))]
    {
        let _ = p;
        Err(Error::Invalid(format!(
            "{method}: the Flashcards plugin is not in this build of Ox"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, Arc<Vault>) {
        let d = tempfile::tempdir().unwrap();
        for (p, t) in files {
            let f = d.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, t).unwrap();
        }
        let v = Vault::open(d.path()).unwrap();
        v.set_computer_dir(Some(d.path().join(".computer")));
        (d, v)
    }

    #[test]
    fn decks_tags_and_repeated_ids() {
        let (_d, v) = vault(&[
            (
                "B.md",
                "---\ndeck: spanish / verbs\ntags: [es]\n---\n::: {.flashcard #a}\nq\n. . .\na\n:::\n",
            ),
            (
                "Words.qmd",
                "::: {.flashcard #a}\nq2\n. . .\na\n:::\n\n::: {.flashcard deck=x tags=\"t u\"}\nq3\n. . .\na\n:::\n",
            ),
            ("Templates/Card.md", "::: {.flashcard}\nq\n. . .\na\n:::\n"),
            (".ox/config.toml", "[templates]\nfolder = \"Templates\"\n"),
        ]);
        let set = cards(&v);
        let got: Vec<_> = set
            .cards
            .iter()
            .map(|e| (e.deck.as_str(), e.tags.join(","), e.duplicate))
            .collect();
        assert_eq!(
            got,
            [
                ("spanish/verbs", "es".to_string(), false),
                ("Words", String::new(), true),
                ("x", "t,u".to_string(), false)
            ]
        );
        assert_eq!(set.by_id("a").unwrap().path, "B.md");
        let found = v.lint("Words.qmd", None).unwrap().diagnostics;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code.as_deref(), Some("duplicate-id"));
        assert!(found[0].message.contains("B.md"), "{}", found[0].message);
        assert!(v.lint("B.md", None).unwrap().diagnostics.is_empty());
        assert!(
            v.lint("Templates/Card.md", None)
                .unwrap()
                .diagnostics
                .is_empty()
        );
    }

    #[test]
    fn a_card_gets_its_id_and_nothing_else_changes() {
        let text =
            "# T\r\n\r\n::: {.flashcard}\r\n[a]{.cloze} [b]{.cloze}\r\n:::\r\n\r\nrest  \r\n";
        let (d, v) = vault(&[("N.md", text)]);
        let r = CardRef {
            path: "N.md".into(),
            line: 0,
            front: "[a]{.cloze} [b]{.cloze}".into(),
            ..Default::default()
        };
        let id = finish(&v, &r).unwrap();
        assert!(id.len() == 6 && id.starts_with(|c: char| c.is_ascii_lowercase()));
        let now = std::fs::read_to_string(d.path().join("N.md")).unwrap();
        assert_eq!(
            now,
            text.replace("{.flashcard}", &format!("{{.flashcard #{id}}}"))
                .replace("[a]{.cloze}", "[a]{.cloze n=1}")
                .replace("[b]{.cloze}", "[b]{.cloze n=2}")
        );
        // Again: nothing to write.
        let r = CardRef {
            id: Some(id.clone()),
            ..Default::default()
        };
        assert_eq!(finish(&v, &r).unwrap(), id);
        assert_eq!(std::fs::read_to_string(d.path().join("N.md")).unwrap(), now);
    }
}
