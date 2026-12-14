//! The link graph (cached per index version), local graphs, backlinks with context, unlinked
//! mentions and tag counts.

use crate::index::{FileKind, Index, link_name};
use crate::links;
use crate::search::{LineMatch, unlinked_ranges};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::Path;

/// One link, seen from one end: the file at the other end, the line it is on in its source,
/// and its type: the frontmatter key it is under, None in the body.
#[derive(Clone, Debug, PartialEq)]
pub struct Hop {
    pub path: String,
    pub line: u32,
    pub key: Option<String>,
}

/// The line of a link by ID under `[links] property_keys`: somewhere in the frontmatter, found
/// when the source is read (`backlinks`).
pub const IN_FRONTMATTER: u32 = u32::MAX;

#[derive(Default)]
pub struct LinkGraph {
    /// Source → its links.
    pub out: HashMap<String, Vec<Hop>>,
    /// Target → the links to it, by source.
    pub inc: HashMap<String, Vec<Hop>>,
    /// Source → link targets that resolve to no file.
    pub unresolved: HashMap<String, Vec<String>>,
}

impl LinkGraph {
    fn add(&mut self, src: &str, target: String, line: u32, key: Option<String>) {
        self.out.entry(src.to_string()).or_default().push(Hop {
            path: target.clone(),
            line,
            key: key.clone(),
        });
        self.inc.entry(target).or_default().push(Hop {
            path: src.to_string(),
            line,
            key,
        });
    }
}

/// Whether a hop's type is among `types` ("" stands for links in the body).
fn typed(hop: &Hop, types: Option<&[String]>) -> bool {
    types.is_none_or(|t| t.iter().any(|t| t == hop.key.as_deref().unwrap_or("")))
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
                Some(t) => g.add(src, t, l.line, l.key.clone()),
                None => {
                    let v = g.unresolved.entry(src.clone()).or_default();
                    if !v.contains(&l.target) {
                        v.push(l.target.clone());
                    }
                }
            }
        }
        // Frontmatter values that are notes' IDs, under `[links] property_keys`.
        for (key, t) in index.property_links(n, src) {
            if t != *src {
                g.add(src, t, IN_FRONTMATTER, Some(key));
            }
        }
        // A citation links to its literature note, when there is one.
        for c in &n.cites {
            if let Some(t) = index.resolve_cite(&c.key, src) {
                g.add(src, t, c.line, None);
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
    /// The types of the links from source to target: frontmatter keys, "" for the body.
    pub types: Vec<String>,
}

pub struct LocalOptions<'a> {
    pub depth: u32,
    pub tag: Option<&'a str>,
    pub folder: Option<&'a str>,
    pub unresolved: bool,
    pub attachments: bool,
    pub max_nodes: usize,
    /// Only links of these types: frontmatter keys, "" for links in the body. All when None.
    pub types: Option<&'a [String]>,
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
    let mut edges: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    while let Some(p) = q.pop_front() {
        let d = depth_of[&p];
        let mut neighbours: Vec<(String, bool, String)> = Vec::new();
        for h in g.out.get(&p).into_iter().flatten() {
            if typed(h, o.types) {
                neighbours.push((h.path.clone(), true, h.key.clone().unwrap_or_default()));
            }
        }
        for h in g.inc.get(&p).into_iter().flatten() {
            if typed(h, o.types) {
                neighbours.push((h.path.clone(), false, h.key.clone().unwrap_or_default()));
            }
        }
        for (n, outgoing, ty) in neighbours {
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
            let pair = if outgoing {
                (p.clone(), n.clone())
            } else {
                (n.clone(), p.clone())
            };
            edges.entry(pair).or_default().insert(ty);
        }
        if o.unresolved
            && d < o.depth
            && typed(
                &Hop {
                    path: String::new(),
                    line: 0,
                    key: None,
                },
                o.types,
            )
        {
            for t in g.unresolved.get(&p).into_iter().flatten() {
                let id = format!("?{t}");
                if !depth_of.contains_key(&id) && order.len() < o.max_nodes {
                    depth_of.insert(id.clone(), d + 1);
                    order.push(id.clone());
                }
                edges
                    .entry((p.clone(), id))
                    .or_default()
                    .insert(String::new());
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
    let edges = edges
        .into_iter()
        .filter(|((s, t), _)| depth_of.contains_key(s) && depth_of.contains_key(t))
        .map(|((source, target), types)| Edge {
            source,
            target,
            types: types.into_iter().collect(),
        })
        .collect();
    (nodes, edges)
}

#[derive(Serialize, Debug)]
pub struct MentionFile {
    pub path: String,
    pub items: Vec<LineMatch>,
    /// For backlinks: the types of its links to the note, frontmatter keys, "" for the body.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
}

fn utf16(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// Notes linking to `path`, with the lines that hold the links.
pub fn backlinks(root: &Path, index: &Index, g: &LinkGraph, path: &str) -> Vec<MentionFile> {
    let mut by_src: BTreeMap<String, (Vec<u32>, BTreeSet<String>)> = BTreeMap::new();
    for h in g.inc.get(path).into_iter().flatten() {
        if h.path != path {
            let e = by_src.entry(h.path.clone()).or_default();
            e.0.push(h.line);
            e.1.insert(h.key.clone().unwrap_or_default());
        }
    }
    let id = index.id_of(path);
    let mut out = Vec::new();
    for (src, (mut lines, types)) in by_src {
        let Ok(text) = std::fs::read_to_string(root.join(&src)) else {
            continue;
        };
        let text = crate::notebook::note_text(src.as_str(), &text);
        // A link by ID in the frontmatter: the first line there that holds the ID.
        let mut id_line = None;
        if lines.contains(&IN_FRONTMATTER) {
            lines.retain(|l| *l != IN_FRONTMATTER);
            let fm_end = crate::parse::find_frontmatter(&text).map_or(0, |(_, _, _, n)| n);
            id_line = id.as_deref().and_then(|id| {
                text.split('\n')
                    .take(fm_end as usize)
                    .position(|l| l.contains(id))
                    .map(|l| l as u32)
            });
            lines.extend(id_line);
        }
        lines.sort();
        lines.dedup();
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
            if id_line == Some(l)
                && let Some(id) = &id
                && let Some(at) = raw.find(id.as_str())
            {
                ranges.push((utf16(&raw[..at]), utf16(&raw[..at + id.len()])));
            }
            ranges.sort();
            items.push(LineMatch {
                line: l,
                text: raw.chars().take(400).collect(),
                ranges,
                output: false,
            });
        }
        out.push(MentionFile {
            path: src,
            items,
            types: types.into_iter().collect(),
        });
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
                types: Vec::new(),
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
            types: None,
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
    fn ox_140_typed_links_in_backlinks_and_the_local_graph() {
        let d = tempfile::tempdir().unwrap();
        let files = [
            (
                "lots/b1.md",
                "---\nid: LOT-1\nderived_from: [VHH-1]\nsource: \"[[Supplier]]\"\n---\nSee [[a1]].\n",
            ),
            ("vhh/a1.md", "---\nid: VHH-1\n---\n# Clone A1\n"),
            (
                "runs/r1.md",
                "---\nsubjects:\n  - {ref: LOT-1, role: sample}\n---\nAbout [[b1]].\n",
            ),
            ("Supplier.md", "# Supplier\n"),
        ];
        let mut i = Index::default();
        i.set_links(&crate::config::LinksConfig {
            id_key: "id".into(),
            property_keys: vec!["derived_from".into(), "subjects".into()],
        });
        for (p, t) in files {
            std::fs::create_dir_all(d.path().join(p).parent().unwrap()).unwrap();
            std::fs::write(d.path().join(p), t).unwrap();
            i.insert(FileEntry::new(p.into(), 0, 0, None, parse_file(p, t)));
        }
        let g = build(&i);
        // The clone: linked from the lot's frontmatter by ID, and from its body by name.
        let bl = backlinks(d.path(), &i, &g, "vhh/a1.md");
        assert_eq!(bl.len(), 1);
        assert_eq!(bl[0].types, ["", "derived_from"]);
        let lines: Vec<u32> = bl[0].items.iter().map(|m| m.line).collect();
        assert_eq!(
            lines,
            [2, 5],
            "the ID's line in the frontmatter, then the body's"
        );
        assert_eq!(bl[0].items[0].ranges, [(15, 20)]);
        // The lot: from the run, by ID under `subjects` and by name in the body.
        let bl = backlinks(d.path(), &i, &g, "lots/b1.md");
        assert_eq!(bl[0].types, ["", "subjects"]);
        assert_eq!(bl[0].items[0].line, 2);
        let o = |types: Option<&'static [String]>| LocalOptions {
            depth: 2,
            tag: None,
            folder: None,
            unresolved: false,
            attachments: false,
            max_nodes: 100,
            types,
        };
        let (nodes, edges) = local(&i, &g, "lots/b1.md", &o(None));
        assert_eq!(nodes.len(), 4);
        let e = edges.iter().find(|e| e.target == "vhh/a1.md").unwrap();
        assert_eq!(e.types, ["", "derived_from"]);
        // Lineage only: the frontmatter keys, not the body or `source`.
        static LINEAGE: std::sync::LazyLock<Vec<String>> =
            std::sync::LazyLock::new(|| vec!["derived_from".into(), "subjects".into()]);
        let (nodes, edges) = local(&i, &g, "lots/b1.md", &o(Some(LINEAGE.as_slice())));
        let ids: Vec<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["lots/b1.md", "vhh/a1.md", "runs/r1.md"]);
        assert!(edges.iter().all(|e| e.types.iter().all(|t| !t.is_empty())));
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
