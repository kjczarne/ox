//! Fuzzy matching for the quick switcher and link completion: file names, paths, aliases and
//! headings. `note#heading` restricts heading search to matching notes; `#heading` searches
//! headings in every note.

use crate::index::{FileEntry, FileKind, Index};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Serialize, Clone, Debug)]
pub struct Hit {
    /// "file", "alias", "heading", "title" (the frontmatter's) or "id" (`[links] id_key`).
    pub kind: &'static str,
    pub path: String,
    pub file_kind: FileKind,
    /// The note's link name.
    pub name: String,
    /// Alias or heading text, for those kinds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub score: u32,
    /// Matched character positions in `detail` (alias, heading) or `name` (file).
    pub indices: Vec<u32>,
    /// Matched positions in `path` when the path matched better than the name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub path_indices: Vec<u32>,
}

pub struct Options<'a> {
    pub limit: usize,
    pub headings: bool,
    pub aliases: bool,
    /// Only notes (Markdown and HTML), not attachments.
    pub notes_only: bool,
    /// Recently opened paths, most recent first; they rank first for an empty query.
    pub recent: &'a [String],
}

impl Default for Options<'_> {
    fn default() -> Self {
        Options {
            limit: 50,
            headings: true,
            aliases: true,
            notes_only: false,
            recent: &[],
        }
    }
}

struct Scored<'a> {
    entry: &'a FileEntry,
    kind: &'static str,
    sub: usize,
    score: u32,
    by_path: bool,
    /// For an "id" hit: the ID.
    id: Option<String>,
}

fn pattern(q: &str) -> Pattern {
    Pattern::parse(q, CaseMatching::Smart, Normalization::Smart)
}

fn hit(s: &Scored, pat: &Pattern, m: &mut Matcher) -> Hit {
    let e = s.entry;
    let note = e.note.as_deref();
    let mut indices = Vec::new();
    let mut path_indices = Vec::new();
    let (detail, level, line) = match s.kind {
        "alias" => {
            let a = &e.alias_u32[s.sub];
            pat.indices(a.slice(..), m, &mut indices);
            (note.map(|n| n.aliases[s.sub].clone()), None, None)
        }
        "title" => {
            let t = note.and_then(|n| n.title.clone()).unwrap_or_default();
            let mut buf = Vec::new();
            pat.indices(Utf32Str::new(&t, &mut buf), m, &mut indices);
            (Some(t), None, None)
        }
        "id" => {
            // A prefix of the ID: its first characters.
            indices.extend(0..s.sub as u32);
            (s.id.clone(), None, None)
        }
        "heading" => {
            let h = note.map(|n| &n.headings[s.sub]);
            if !pat.atoms.is_empty() {
                pat.indices(e.heading_u32[s.sub].slice(..), m, &mut indices);
            }
            (
                h.map(|h| h.text.clone()),
                h.map(|h| h.level),
                h.map(|h| h.line),
            )
        }
        _ => {
            if s.by_path {
                m.config = Config::DEFAULT.match_paths();
                pat.indices(e.path_u32.slice(..), m, &mut path_indices);
                m.config = Config::DEFAULT;
            } else {
                pat.indices(e.name_u32.slice(..), m, &mut indices);
            }
            (None, None, None)
        }
    };
    indices.sort_unstable();
    indices.dedup();
    path_indices.sort_unstable();
    path_indices.dedup();
    Hit {
        kind: s.kind,
        path: e.path.clone(),
        file_kind: e.kind,
        name: e.name().to_string(),
        detail,
        level,
        line,
        score: s.score,
        indices,
        path_indices,
    }
}

fn rank(mut scored: Vec<Scored>, limit: usize) -> Vec<Scored> {
    scored.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.entry.path.len().cmp(&b.entry.path.len()))
            .then_with(|| a.entry.path.cmp(&b.entry.path))
            .then_with(|| a.sub.cmp(&b.sub))
    });
    scored.truncate(limit);
    scored
}

fn score_name(
    e: &FileEntry,
    pat: &Pattern,
    m: &mut Matcher,
    path_m: &mut Matcher,
) -> Option<(u32, bool)> {
    let name = pat.score(e.name_u32.slice(..), m).map(|s| s + s / 4);
    let path = if e.path.contains('/') {
        pat.score(e.path_u32.slice(..), path_m)
    } else {
        None
    };
    match (name, path) {
        (Some(n), Some(p)) if p > n => Some((p, true)),
        (Some(n), _) => Some((n, false)),
        (None, Some(p)) => Some((p, true)),
        (None, None) => None,
    }
}

pub fn query(index: &Index, q: &str, opts: &Options) -> Vec<Hit> {
    let mut m = Matcher::new(Config::DEFAULT);
    let mut path_m = Matcher::new(Config::DEFAULT.match_paths());
    let q = q.trim_start();
    // Sidecars open through their notes.
    let eligible = |e: &&FileEntry| (!opts.notes_only || e.kind.is_note()) && !e.is_sidecar();

    if q.is_empty() {
        let recent: HashMap<&str, usize> = opts
            .recent
            .iter()
            .enumerate()
            .map(|(i, p)| (p.as_str(), i))
            .collect();
        let mut files: Vec<&FileEntry> = index.files.values().filter(eligible).collect();
        files.sort_by_key(|e| {
            (
                recent.get(e.path.as_str()).copied().unwrap_or(usize::MAX),
                -e.mtime_ms,
            )
        });
        files.truncate(opts.limit);
        return files
            .into_iter()
            .map(|e| Hit {
                kind: "file",
                path: e.path.clone(),
                file_kind: e.kind,
                name: e.name().to_string(),
                detail: None,
                level: None,
                line: None,
                score: 0,
                indices: vec![],
                path_indices: vec![],
            })
            .collect();
    }

    // `note#heading` and `#heading`
    if opts.headings
        && let Some((note_q, head_q)) = q.split_once('#')
    {
        let hp = pattern(head_q);
        let np = pattern(note_q);
        let mut scored = Vec::new();
        for e in index.files.values().filter(|e| e.kind.is_note()) {
            let base = if note_q.trim().is_empty() {
                0
            } else {
                match score_name(e, &np, &mut m, &mut path_m) {
                    Some((s, _)) => s,
                    None => continue,
                }
            };
            for (i, h) in e.heading_u32.iter().enumerate() {
                let hs = if head_q.trim().is_empty() {
                    Some(0)
                } else {
                    hp.score(h.slice(..), &mut m)
                };
                if let Some(hs) = hs {
                    scored.push(Scored {
                        entry: e,
                        kind: "heading",
                        sub: i,
                        score: base + hs,
                        by_path: false,
                        id: None,
                    });
                }
            }
        }
        let ranked = rank(scored, opts.limit);
        return ranked.iter().map(|s| hit(s, &hp, &mut m)).collect();
    }

    let pat = pattern(q);
    let mut scored = Vec::new();
    let mut headings = Vec::new();
    let long_enough = q.chars().count() >= 3;
    let id_q = if index.links_config().id_key.is_empty() {
        String::new()
    } else {
        q.trim().to_lowercase()
    };
    for e in index.files.values().filter(eligible) {
        if let Some((s, by_path)) = score_name(e, &pat, &mut m, &mut path_m) {
            // Attachments rank below notes.
            let s = if e.kind.is_note() { s } else { s * 3 / 4 };
            scored.push(Scored {
                entry: e,
                kind: "file",
                sub: 0,
                score: s,
                by_path,
                id: None,
            });
        }
        if opts.aliases {
            for (i, a) in e.alias_u32.iter().enumerate() {
                if let Some(s) = pat.score(a.slice(..), &mut m) {
                    scored.push(Scored {
                        entry: e,
                        kind: "alias",
                        sub: i,
                        score: s + s / 4,
                        by_path: false,
                        id: None,
                    });
                }
            }
        }
        if let Some(t) = e.note.as_ref().and_then(|n| n.title.as_deref())
            && t != e.name()
        {
            let mut buf = Vec::new();
            if let Some(s) = pat.score(Utf32Str::new(t, &mut buf), &mut m) {
                scored.push(Scored {
                    entry: e,
                    kind: "title",
                    sub: 0,
                    score: s + s / 4,
                    by_path: false,
                    id: None,
                });
            }
        }
        // An ID by its first characters, before anything fuzzy.
        if id_q.len() >= 2
            && let Some(id) = index.id_of(&e.path)
            && id.to_lowercase().starts_with(&id_q)
        {
            scored.push(Scored {
                entry: e,
                kind: "id",
                sub: id_q.chars().count(),
                score: u32::MAX / 2 - id.len() as u32,
                by_path: false,
                id: Some(id),
            });
        }
        if opts.headings && long_enough {
            for (i, h) in e.heading_u32.iter().enumerate() {
                if let Some(s) = pat.score(h.slice(..), &mut m) {
                    headings.push(Scored {
                        entry: e,
                        kind: "heading",
                        sub: i,
                        score: s / 2,
                        by_path: false,
                        id: None,
                    });
                }
            }
        }
    }
    // Headings fill at most a third of the list so they never crowd out file names.
    let heading_cap = (opts.limit / 3).max(1);
    let headings = rank(headings, heading_cap);
    scored.extend(headings);
    let ranked = rank(scored, opts.limit);
    ranked.iter().map(|s| hit(s, &pat, &mut m)).collect()
}

/// Score a single string against a query (used by callers that rank their own lists).
pub fn score_one(q: &str, s: &str) -> Option<u32> {
    let mut m = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    pattern(q).score(Utf32Str::new(s, &mut buf), &mut m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{FileEntry, parse_file};

    fn idx() -> Index {
        let mut idx = Index::default();
        let notes = [
            ("Daily/2026-11-26.md", "# 2026-11-26\n## Work Log\n"),
            (
                "Projects/Ox Editor.md",
                "---\naliases: [Hydrox client]\n---\n# Ox\n## Quick switcher\n",
            ),
            ("Projects/Hydrox.md", "# Hydrox\n"),
            ("Images/ox.png", ""),
        ];
        for (p, t) in notes {
            idx.insert(FileEntry::new(p.into(), 0, 0, None, parse_file(p, t)));
        }
        idx
    }

    #[test]
    fn names_aliases_headings() {
        let idx = idx();
        let hits = query(&idx, "ox ed", &Options::default());
        assert_eq!(hits[0].path, "Projects/Ox Editor.md");
        let hits = query(&idx, "hydrox", &Options::default());
        assert_eq!(hits[0].path, "Projects/Hydrox.md");
        assert!(
            hits.iter()
                .any(|h| h.kind == "alias" && h.detail.as_deref() == Some("Hydrox client"))
        );
        let hits = query(&idx, "switcher", &Options::default());
        assert_eq!(hits[0].kind, "heading");
        assert_eq!(hits[0].line, Some(4));
        let hits = query(&idx, "ox#quick", &Options::default());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].detail.as_deref(), Some("Quick switcher"));
        let hits = query(&idx, "#work", &Options::default());
        assert_eq!(hits[0].path, "Daily/2026-11-26.md");
        let hits = query(
            &idx,
            "ox",
            &Options {
                notes_only: true,
                ..Default::default()
            },
        );
        assert!(hits.iter().all(|h| h.file_kind != FileKind::Image));
    }

    #[test]
    fn ox_139_notes_are_found_by_id_and_by_title() {
        let mut idx = Index::default();
        idx.set_links(&crate::config::LinksConfig {
            id_key: "id".into(),
            property_keys: vec![],
        });
        for (p, t) in [
            (
                "samples/b7.md",
                "---\nid: SMP-01JD7\ntitle: Sample B7\n---\n",
            ),
            ("samples/b8.md", "---\nid: SMP-01JD8\n---\n"),
            ("Smp notes.md", "# Notes\n"),
        ] {
            idx.insert(FileEntry::new(p.into(), 0, 0, None, parse_file(p, t)));
        }
        let hits = query(&idx, "smp-01jd7", &Options::default());
        assert_eq!(
            (hits[0].kind, hits[0].path.as_str()),
            ("id", "samples/b7.md")
        );
        assert_eq!(hits[0].detail.as_deref(), Some("SMP-01JD7"));
        assert_eq!(hits[0].indices.len(), 9);
        let hits = query(&idx, "smp-01", &Options::default());
        assert_eq!(hits.iter().filter(|h| h.kind == "id").count(), 2);
        let hits = query(&idx, "sample b7", &Options::default());
        assert_eq!(
            (hits[0].kind, hits[0].detail.as_deref()),
            ("title", Some("Sample B7"))
        );
    }

    #[test]
    fn empty_query_uses_recent() {
        let idx = idx();
        let recent = vec!["Projects/Hydrox.md".to_string()];
        let hits = query(
            &idx,
            "",
            &Options {
                recent: &recent,
                ..Default::default()
            },
        );
        assert_eq!(hits[0].path, "Projects/Hydrox.md");
        assert_eq!(hits.len(), 4);
    }
}
