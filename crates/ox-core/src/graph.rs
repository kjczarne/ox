//! The link graph (cached per index version), local graphs, backlinks with context, unlinked
//! mentions and tag counts.

use crate::index::{FileKind, Index, link_name};
use crate::links;
use crate::search::{LineMatch, unlinked_ranges};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;

#[derive(Default)]
pub struct LinkGraph {
    /// Source → (target, line).
    pub out: HashMap<String, Vec<(String, u32)>>,
    /// Target → (source, line).
    pub inc: HashMap<String, Vec<(String, u32)>>,
    /// Source → link targets that resolve to no file.
    pub unresolved: HashMap<String, Vec<String>>,
}

pub fn build(index: &Index) -> LinkGraph {
    let mut g = LinkGraph::default();
    for (src, e) in &index.files {
        let Some(n) = &e.note else { continue };
        for l in &n.links {
            if l.target.is_empty() {
                continue;
            }
            match links::resolve_link(index, l, src) {
                Some(t) => {
                    g.out
                        .entry(src.clone())
                        .or_default()
                        .push((t.clone(), l.line));
                    g.inc.entry(t).or_default().push((src.clone(), l.line));
                }
                None => {
                    let v = g.unresolved.entry(src.clone()).or_default();
                    if !v.contains(&l.target) {
                        v.push(l.target.clone());
                    }
                }
            }
        }
        // A citation links to its literature note, when there is one.
        for c in &n.cites {
            if let Some(t) = index.resolve_cite(&c.key, src) {
                g.out
                    .entry(src.clone())
                    .or_default()
                    .push((t.clone(), c.line));
                g.inc.entry(t).or_default().push((src.clone(), c.line));
            }
        }
    }
    g
}

#[derive(Serialize, Debug)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub depth: u32,
    /// False for link targets that do not exist yet.
    pub exists: bool,
    pub kind: Option<FileKind>,
}

#[derive(Serialize, Debug, PartialEq, Eq, Hash, Clone)]
pub struct Edge {
    pub source: String,
    pub target: String,
}

pub struct LocalOptions<'a> {
    pub depth: u32,
    pub tag: Option<&'a str>,
    pub folder: Option<&'a str>,
    pub unresolved: bool,
    pub attachments: bool,
    pub max_nodes: usize,
}

/// The note's neighbourhood: links and backlinks up to `depth` steps away.
pub fn local(index: &Index, g: &LinkGraph, root: &str, o: &LocalOptions) -> (Vec<Node>, Vec<Edge>) {
    let tag = o
        .tag
        .map(|t| t.trim_start_matches('#').to_lowercase())
        .filter(|t| !t.is_empty());
    let folder = o
        .folder
        .map(|f| f.trim_matches('/').to_lowercase())
        .filter(|f| !f.is_empty());
    let keep = |p: &str| -> bool {
        let Some(e) = index.get(p) else { return false };
        if !o.attachments && !e.kind.is_note() {
            return false;
        }
        if let Some(f) = &folder
            && !p.to_lowercase().starts_with(&format!("{f}/"))
        {
            return false;
        }
        if let Some(t) = &tag {
            let ok = e.note.as_ref().is_some_and(|n| {
                n.tags.iter().any(|x| {
                    let x = x.to_lowercase();
                    x == *t || x.starts_with(&format!("{t}/"))
                })
            });
            if !ok {
                return false;
            }
        }
        true
    };
    let mut depth_of: HashMap<String, u32> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut q = VecDeque::new();
    depth_of.insert(root.to_string(), 0);
    order.push(root.to_string());
    q.push_back(root.to_string());
    let mut edges: HashSet<Edge> = HashSet::new();
    while let Some(p) = q.pop_front() {
        let d = depth_of[&p];
        let mut neighbours: Vec<(String, bool)> = Vec::new();
        for (t, _) in g.out.get(&p).into_iter().flatten() {
            neighbours.push((t.clone(), true));
        }
        for (s, _) in g.inc.get(&p).into_iter().flatten() {
            neighbours.push((s.clone(), false));
        }
        for (n, outgoing) in neighbours {
            if n == p || !keep(&n) {
                continue;
            }
            let known = depth_of.contains_key(&n);
            if !known {
                if d >= o.depth || order.len() >= o.max_nodes {
                    continue;
                }
                depth_of.insert(n.clone(), d + 1);
                order.push(n.clone());
                q.push_back(n.clone());
            }
            let e = if outgoing {
                Edge {
                    source: p.clone(),
                    target: n.clone(),
                }
            } else {
                Edge {
                    source: n.clone(),
                    target: p.clone(),
                }
            };
            edges.insert(e);
        }
        if o.unresolved && d < o.depth {
            for t in g.unresolved.get(&p).into_iter().flatten() {
                let id = format!("?{t}");
                if !depth_of.contains_key(&id) && order.len() < o.max_nodes {
                    depth_of.insert(id.clone(), d + 1);
                    order.push(id.clone());
                }
                edges.insert(Edge {
                    source: p.clone(),
                    target: id,
                });
            }
        }
    }
    let nodes = order
        .into_iter()
        .map(|id| {
            let depth = depth_of[&id];
            match id.strip_prefix('?') {
                Some(t) => Node {
                    name: t.to_string(),
                    id,
                    depth,
                    exists: false,
                    kind: None,
                },
                None => Node {
                    name: link_name(&id).to_string(),
                    kind: index.get(&id).map(|e| e.kind),
                    id,
                    depth,
                    exists: true,
                },
            }
        })
        .collect();
    let mut edges: Vec<Edge> = edges.into_iter().collect();
    edges.sort_by(|a, b| (&a.source, &a.target).cmp(&(&b.source, &b.target)));
    (nodes, edges)
}

#[derive(Serialize, Debug)]
pub struct MentionFile {
    pub path: String,
    pub items: Vec<LineMatch>,
}

fn utf16(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// Notes linking to `path`, with the lines that hold the links.
pub fn backlinks(root: &Path, index: &Index, g: &LinkGraph, path: &str) -> Vec<MentionFile> {
    let mut by_src: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for (src, line) in g.inc.get(path).into_iter().flatten() {
        if src != path {
            by_src.entry(src.clone()).or_default().push(*line);
        }
    }
    let mut out = Vec::new();
    for (src, mut lines) in by_src {
        lines.sort();
        lines.dedup();
        let Ok(text) = std::fs::read_to_string(root.join(&src)) else {
            continue;
        };
        let text = crate::notebook::note_text(src.as_str(), &text);
        let note = index.get(&src).and_then(|e| e.note.clone());
        let line_starts: Vec<usize> = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        let all: Vec<&str> = text.split('\n').collect();
        let mut items = Vec::new();
        for l in lines {
            let Some(raw) = all.get(l as usize) else {
                continue;
            };
            let raw = raw.trim_end_matches('\r');
            let start = line_starts[l as usize];
            let mut ranges = Vec::new();
            if let Some(n) = &note {
                for c in n.cites.iter().filter(|c| c.line == l) {
                    if index.resolve_cite(&c.key, &src).as_deref() == Some(path)
                        && c.start >= start
                        && c.end <= start + raw.len()
                    {
                        ranges.push((utf16(&raw[..c.start - start]), utf16(&raw[..c.end - start])));
                    }
                }
                for link in n.links.iter().filter(|k| k.line == l) {
                    if links::resolve_link(index, link, &src).as_deref() == Some(path)
                        && link.start >= start
                        && link.end <= start + raw.len()
                    {
                        ranges.push((
                            utf16(&raw[..link.start - start]),
                            utf16(&raw[..link.end - start]),
                        ));
                    }
                }
            }
            items.push(LineMatch {
                line: l,
                text: raw.chars().take(400).collect(),
                ranges,
                output: false,
            });
        }
        out.push(MentionFile { path: src, items });
    }
    out
}

/// Plain-text mentions of the note's name or aliases that are not links.
pub fn unlinked(root: &Path, index: &Index, path: &str, candidates: &[String]) -> Vec<MentionFile> {
    let mut names: Vec<String> = vec![link_name(path).to_string()];
    if let Some(n) = index.get(path).and_then(|e| e.note.as_ref()) {
        names.extend(n.aliases.iter().cloned());
    }
    names.retain(|n| n.chars().count() >= 3);
    if names.is_empty() {
        return vec![];
    }
    let lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let mut out = Vec::new();
    for src in candidates {
        if src == path || !index.get(src).is_some_and(|e| e.kind == FileKind::Markdown) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join(src)) else {
            continue;
        };
        let text = crate::notebook::note_text(src, &text);
        let tl = text.to_lowercase();
        if !lower.iter().any(|n| tl.contains(n.as_str())) {
            continue;
        }
        let mut items = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let mut ranges: Vec<(usize, usize)> = names
                .iter()
                .flat_map(|n| unlinked_ranges(line, n))
                .collect();
            if ranges.is_empty() {
                continue;
            }
            ranges.sort();
            ranges.dedup();
            items.push(LineMatch {
                line: i as u32,
                text: line.chars().take(400).collect(),
                ranges,
                output: false,
            });
        }
        if !items.is_empty() {
            out.push(MentionFile {
                path: src.clone(),
                items,
            });
        }
    }
    out
}

#[derive(Serialize, Debug, PartialEq)]
pub struct TagCount {
    pub tag: String,
    /// Notes with this tag or any tag under it.
    pub count: usize,
    /// Notes with exactly this tag.
    pub direct: usize,
}

pub fn tag_counts(index: &Index) -> Vec<TagCount> {
    let mut total: BTreeMap<String, usize> = BTreeMap::new();
    let mut direct: BTreeMap<String, usize> = BTreeMap::new();
    for e in index.files.values() {
        let Some(n) = &e.note else { continue };
        let mut seen: HashSet<String> = HashSet::new();
        let mut own: HashSet<String> = HashSet::new();
        for t in &n.tags {
            own.insert(t.clone());
            let parts: Vec<&str> = t.split('/').collect();
            for i in 1..=parts.len() {
                seen.insert(parts[..i].join("/"));
            }
        }
        for t in seen {
            *total.entry(t).or_default() += 1;
        }
        for t in own {
            *direct.entry(t).or_default() += 1;
        }
    }
    total
        .into_iter()
        .map(|(tag, count)| TagCount {
            direct: direct.get(&tag).copied().unwrap_or(0),
            tag,
            count,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{FileEntry, parse_file};

    fn idx() -> Index {
        let mut i = Index::default();
        for (p, t) in [
            ("A.md", "#proj/x links [[B]] and [[Ghost]]"),
            ("B.md", "#proj [[C]]"),
            ("C.md", "#other [[D]]"),
            ("D.md", "end"),
            ("E.md", "[[A]] #proj/x/y"),
        ] {
            i.insert(FileEntry::new(p.into(), 0, 0, None, parse_file(p, t)));
        }
        i
    }

    #[test]
    fn local_graphs() {
        let i = idx();
        let g = build(&i);
        let o = |depth| LocalOptions {
            depth,
            tag: None,
            folder: None,
            unresolved: false,
            attachments: false,
            max_nodes: 100,
        };
        let (nodes, edges) = local(&i, &g, "A.md", &o(1));
        let ids: Vec<_> = nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, vec!["A.md", "B.md", "E.md"]);
        assert_eq!(edges.len(), 2);
        let (nodes, _) = local(&i, &g, "A.md", &o(2));
        assert_eq!(nodes.len(), 4);
        let (nodes, _) = local(
            &i,
            &g,
            "A.md",
            &LocalOptions {
                tag: Some("#proj"),
                ..o(3)
            },
        );
        assert_eq!(
            nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            vec!["A.md", "B.md", "E.md"]
        );
        let (nodes, _) = local(
            &i,
            &g,
            "A.md",
            &LocalOptions {
                unresolved: true,
                ..o(1)
            },
        );
        assert!(nodes.iter().any(|n| n.id == "?Ghost" && !n.exists));
    }

    #[test]
    fn tags() {
        let t = tag_counts(&idx());
        let get = |n: &str| t.iter().find(|x| x.tag == n).map(|x| (x.count, x.direct));
        assert_eq!(get("proj"), Some((3, 1)));
        assert_eq!(get("proj/x"), Some((2, 1)));
        assert_eq!(get("proj/x/y"), Some((1, 1)));
    }
}
