//! Keeping links correct when files move: given the index before and after a set of moves,
//! compute the text edits that make every link point where it pointed before.

use crate::index::{BARE_LINK_EXTS, Index, link_name, parent};
use crate::parse::{Link, LinkKind, ParsedNote, percent_encode_path};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// Resolve a link of either kind as written in note `from`.
pub fn resolve_link(index: &Index, link: &Link, from: &str) -> Option<String> {
    match link.kind {
        LinkKind::Wiki => index.resolve(&link.target, from),
        LinkKind::Markdown => resolve_markdown(index, &link.target, from),
        LinkKind::Include => resolve_include(index, &link.target, from),
    }
}

/// The Quarto project a note is in: the nearest folder above it holding `_quarto.yml`.
pub fn project_root<'a>(index: &Index, from: &'a str) -> Option<&'a str> {
    let mut dir = parent(from);
    loop {
        let yml = if dir.is_empty() {
            "_quarto.yml".to_string()
        } else {
            format!("{dir}/_quarto.yml")
        };
        if index.files.contains_key(&yml) {
            return Some(dir);
        }
        if dir.is_empty() {
            return None;
        }
        dir = parent(dir);
    }
}

/// A shortcode's path, `{{< include _intro.qmd >}}`: relative to the note, or with a leading
/// `/` to the Quarto project (the vault when there is none). No lookup by name, as in Quarto.
pub fn resolve_include(index: &Index, target: &str, from: &str) -> Option<String> {
    let p = include_path(index, target, from)?;
    index.files.contains_key(&p).then_some(p)
}

fn include_path(index: &Index, target: &str, from: &str) -> Option<String> {
    match target.strip_prefix('/') {
        Some(rest) => crate::index::join_normalize(project_root(index, from).unwrap_or(""), rest),
        None => crate::index::join_normalize(parent(from), target),
    }
}

/// Markdown links are relative to the note first, then fall back to wikilink-style lookup.
pub fn resolve_markdown(index: &Index, target: &str, from: &str) -> Option<String> {
    if !target.starts_with('/')
        && let Some(p) = crate::index::join_normalize(parent(from), target)
        && index.files.contains_key(&p)
    {
        return Some(p);
    }
    index.resolve(target, from)
}

/// A Markdown link as a plain relative (or vault-absolute) path, without name lookup.
fn resolve_markdown_strict(index: &Index, target: &str, from: &str) -> Option<String> {
    let dir = if target.starts_with('/') {
        ""
    } else {
        parent(from)
    };
    let p = crate::index::join_normalize(dir, target)?;
    index.files.contains_key(&p).then_some(p)
}

/// Relative path from folder `from_dir` to file `to`.
pub fn relative_path(from_dir: &str, to: &str) -> String {
    let a: Vec<&str> = from_dir.split('/').filter(|s| !s.is_empty()).collect();
    let b: Vec<&str> = to.split('/').filter(|s| !s.is_empty()).collect();
    let mut common = 0;
    while common < a.len() && common + 1 < b.len() && a[common] == b[common] {
        common += 1;
    }
    let mut out: Vec<&str> = std::iter::repeat_n("..", a.len() - common).collect();
    out.extend(&b[common..]);
    out.join("/")
}

fn new_link_text(new: &Index, link: &Link, src_new: &str, target_new: &str) -> String {
    match link.kind {
        LinkKind::Wiki => {
            let had_md = link.target.to_lowercase().ends_with(".md");
            let with_ext = |s: &str| {
                if had_md && target_new.ends_with(".md") {
                    format!("{s}.md")
                } else {
                    s.to_string()
                }
            };
            let path_form = with_ext(target_new.strip_suffix(".md").unwrap_or(target_new));
            let mut cands = Vec::new();
            // A bare `[[Report]]` that found `Report.qmd` (or `.html`, `.ipynb`) stays bare.
            let old_base = link.target.rsplit('/').next().unwrap_or(&link.target);
            let bare = (!old_base.contains('.'))
                .then(|| target_new.rsplit_once('.'))
                .flatten()
                .filter(|(_, ext)| BARE_LINK_EXTS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
                .map(|(stem, _)| stem);
            if !link.target.contains('/') {
                if let Some(stem) = bare {
                    cands.push(link_name(stem).to_string());
                }
                cands.push(with_ext(link_name(target_new)));
            }
            if let Some(stem) = bare {
                cands.push(stem.to_string());
            }
            cands.push(path_form.clone());
            cands
                .into_iter()
                .find(|c| new.resolve(c, src_new).as_deref() == Some(target_new))
                .unwrap_or(path_form)
        }
        LinkKind::Markdown => {
            let rel = if link.target.starts_with('/') {
                format!("/{target_new}")
            } else {
                relative_path(parent(src_new), target_new)
            };
            if link.angle {
                rel
            } else {
                percent_encode_path(&rel)
            }
        }
        LinkKind::Include => {
            let rel = if link.target.starts_with('/') {
                let root = project_root(new, src_new).unwrap_or("");
                match target_new.strip_prefix(root) {
                    Some(r) if root.is_empty() => format!("/{r}"),
                    Some(r) if r.starts_with('/') => r.to_string(),
                    _ => relative_path(parent(src_new), target_new),
                }
            } else {
                relative_path(parent(src_new), target_new)
            };
            let text = format!("{rel}{}", link.subpath.as_deref().unwrap_or(""));
            if !link.angle && text.contains(char::is_whitespace) {
                format!("\"{text}\"")
            } else {
                text
            }
        }
    }
}

/// A link that may need rewriting after a move, captured against the index before the move.
#[derive(Debug, Clone)]
pub struct Pending {
    pub src_old: String,
    pub src_new: String,
    pub link: Link,
    pub target_old: String,
}

/// Lowercase basenames (without `.md`) that could name one of the moved files.
fn moved_names(moves: &HashMap<String, String>) -> HashSet<String> {
    moves.keys().map(|p| link_name(p).to_lowercase()).collect()
}

fn could_target(link: &Link, names: &HashSet<String>) -> bool {
    let lower = link.target.to_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(&lower);
    let base = base.strip_suffix(".md").unwrap_or(base);
    names.contains(base)
        || (!base.contains('.')
            && BARE_LINK_EXTS
                .iter()
                .any(|ext| names.contains(&format!("{base}.{ext}"))))
}

fn collect_note_with(
    old: &Index,
    moves: &HashMap<String, String>,
    names: &HashSet<String>,
    src_old: &str,
    note: &ParsedNote,
    out: &mut Vec<Pending>,
) {
    let src_new = moves
        .get(src_old)
        .cloned()
        .unwrap_or_else(|| src_old.to_string());
    let src_moved = src_new != src_old;
    for link in &note.links {
        if link.target.is_empty() || (!src_moved && !could_target(link, names)) {
            continue; // [[#heading]] points at the note itself
        }
        // A link by ID finds its note wherever it moves: it never changes.
        if link.kind == LinkKind::Wiki && old.by_id(&link.target, src_old).is_some() {
            continue;
        }
        let Some(target_old) = resolve_link(old, link, src_old) else {
            continue;
        };
        if !src_moved && !moves.contains_key(&target_old) {
            continue;
        }
        out.push(Pending {
            src_old: src_old.to_string(),
            src_new: src_new.clone(),
            link: link.clone(),
            target_old,
        });
    }
}

/// Phase one, against the index before the moves: every link that might need rewriting.
pub fn collect(old: &Index, moves: &HashMap<String, String>) -> Vec<Pending> {
    let names = moved_names(moves);
    let mut out = Vec::new();
    for (src, entry) in &old.files {
        if let Some(note) = &entry.note {
            collect_note_with(old, moves, &names, src, note, &mut out);
        }
    }
    out
}

/// Phase two, against the index after the moves: the edits per note (keyed by its new path).
pub fn finish(
    new: &Index,
    moves: &HashMap<String, String>,
    pending: &[Pending],
) -> BTreeMap<String, Vec<Edit>> {
    let mut out: BTreeMap<String, Vec<Edit>> = BTreeMap::new();
    for p in pending {
        let target_new = moves
            .get(&p.target_old)
            .cloned()
            .unwrap_or_else(|| p.target_old.clone());
        let still = match p.link.kind {
            LinkKind::Wiki => resolve_link(new, &p.link, &p.src_new),
            LinkKind::Markdown => resolve_markdown_strict(new, &p.link.target, &p.src_new),
            LinkKind::Include => resolve_include(new, &p.link.target, &p.src_new),
        };
        if still.as_deref() == Some(target_new.as_str()) {
            continue;
        }
        let text = new_link_text(new, &p.link, &p.src_new, &target_new);
        out.entry(p.src_new.clone()).or_default().push(Edit {
            start: p.link.target_start,
            end: p.link.target_end,
            text,
        });
    }
    out
}

/// Both phases for a single note (the old and new indexes must both be available).
pub fn plan_note(
    old: &Index,
    new: &Index,
    moves: &HashMap<String, String>,
    src_old: &str,
    note: &ParsedNote,
) -> Vec<Edit> {
    let mut pending = Vec::new();
    collect_note_with(old, moves, &moved_names(moves), src_old, note, &mut pending);
    finish(new, moves, &pending)
        .into_values()
        .next()
        .unwrap_or_default()
}

pub fn apply_edits(text: &str, edits: &[Edit]) -> String {
    let mut sorted: Vec<&Edit> = edits.iter().collect();
    sorted.sort_by_key(|e| std::cmp::Reverse(e.start));
    let mut out = text.to_string();
    for e in sorted {
        if e.end <= out.len() && out.is_char_boundary(e.start) && out.is_char_boundary(e.end) {
            out.replace_range(e.start..e.end, &e.text);
        }
    }
    out
}

/// Backlinks: every link in the vault that resolves to `path`.
pub fn backlinks<'a>(index: &'a Index, path: &str) -> Vec<(&'a str, &'a Link)> {
    let mut out = Vec::new();
    for (src, entry) in &index.files {
        let Some(note) = &entry.note else { continue };
        for link in &note.links {
            if !link.target.is_empty() && resolve_link(index, link, src).as_deref() == Some(path) {
                out.push((src.as_str(), link));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{FileEntry, parse_file};

    fn build(files: &[(&str, &str)]) -> Index {
        build_with(&Default::default(), files)
    }

    fn build_with(links: &crate::config::LinksConfig, files: &[(&str, &str)]) -> Index {
        let mut idx = Index::default();
        idx.set_links(links);
        for (p, t) in files {
            idx.insert(FileEntry::new(p.to_string(), 0, 0, None, parse_file(p, t)));
        }
        idx
    }

    fn run(files: &[(&str, &str)], moves: &[(&str, &str)]) -> HashMap<String, String> {
        run_with(&Default::default(), files, moves)
    }

    fn run_with(
        links: &crate::config::LinksConfig,
        files: &[(&str, &str)],
        moves: &[(&str, &str)],
    ) -> HashMap<String, String> {
        let old = build_with(links, files);
        let moves: HashMap<String, String> = moves
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let moved: Vec<(String, String)> = files
            .iter()
            .map(|(p, t)| {
                (
                    moves.get(*p).cloned().unwrap_or_else(|| p.to_string()),
                    t.to_string(),
                )
            })
            .collect();
        let new = build_with(
            links,
            &moved
                .iter()
                .map(|(p, t)| (p.as_str(), t.as_str()))
                .collect::<Vec<_>>(),
        );
        let mut out = HashMap::new();
        for (p, t) in files {
            let Some(note) = parse_file(p, t) else {
                continue;
            };
            let edits = plan_note(&old, &new, &moves, p, &note);
            let np = moves.get(*p).cloned().unwrap_or_else(|| p.to_string());
            out.insert(np, apply_edits(t, &edits));
        }
        out
    }

    #[test]
    fn rename_updates_bare_links_to_other_kinds() {
        // Bare links to `.qmd`, `.3dmd`, `.html` and `.ipynb` files were missed on rename.
        let files = [
            (
                "A.md",
                "[[Talk]] [[Talk.qmd]] [[Talk|slides]] ![[Survey]] [[page]] [[Growth]]",
            ),
            ("Talk.qmd", "# Talk"),
            ("Survey.3dmd", "# Survey"),
            ("page.html", "<p>x</p>"),
            ("Growth.ipynb", ""),
        ];
        let out = run(
            &files,
            &[
                ("Talk.qmd", "Talks/Keynote.qmd"),
                ("Survey.3dmd", "Survey 2.3dmd"),
                ("page.html", "web/home.html"),
                ("Growth.ipynb", "Growth report.ipynb"),
            ],
        );
        assert_eq!(
            out["A.md"],
            "[[Keynote]] [[Keynote.qmd]] [[Keynote|slides]] ![[Survey 2]] [[home]] [[Growth report]]"
        );
    }

    #[test]
    fn rename_updates_include_shortcodes() {
        let files = [
            ("_quarto.yml", "project:\n  type: website\n"),
            (
                "Talks/Talk.qmd",
                "{{< include _intro.qmd >}}\n{{< include /shared/_refs.md >}}\n{{< embed \"nb.ipynb#fig-a\" >}}\n",
            ),
            ("Talks/_intro.qmd", "Hello"),
            ("shared/_refs.md", "Refs"),
            ("Talks/nb.ipynb", ""),
        ];
        let out = run(
            &files,
            &[
                ("Talks/_intro.qmd", "Talks/parts/_opening.qmd"),
                ("shared/_refs.md", "common/_refs.md"),
                ("Talks/nb.ipynb", "Talks/growth nb.ipynb"),
            ],
        );
        assert_eq!(
            out["Talks/Talk.qmd"],
            "{{< include parts/_opening.qmd >}}\n{{< include /common/_refs.md >}}\n{{< embed \"growth nb.ipynb#fig-a\" >}}\n"
        );
        // Moving the note keeps its includes pointing at the same files.
        let out = run(&files, &[("Talks/Talk.qmd", "Old/Talks/Talk.qmd")]);
        assert_eq!(
            out["Old/Talks/Talk.qmd"],
            "{{< include ../../Talks/_intro.qmd >}}\n{{< include /shared/_refs.md >}}\n{{< embed \"../../Talks/nb.ipynb#fig-a\" >}}\n"
        );
    }

    #[test]
    fn ox_139_links_by_id_never_change_on_a_move() {
        let links = crate::config::LinksConfig {
            id_key: "id".into(),
            property_keys: vec![],
        };
        let files = [
            ("A.md", "[[SMP-1]] [[SMP-1|sample B7]] [[Old]]"),
            ("Old.md", "---\nid: SMP-1\n---\n# Sample\n"),
        ];
        let out = run_with(&links, &files, &[("Old.md", "elsewhere/New.md")]);
        assert_eq!(out["A.md"], "[[SMP-1]] [[SMP-1|sample B7]] [[New]]");
        let idx = build_with(&links, &files);
        assert_eq!(idx.resolve("SMP-1", "A.md").as_deref(), Some("Old.md"));
        assert_eq!(idx.id_of("Old.md").as_deref(), Some("SMP-1"));
    }

    #[test]
    fn ox_140_frontmatter_links_follow_a_rename() {
        let files = [
            (
                "A.md",
                "---\nrelated: \"[[Old]]\"\nsources:\n  - \"[[Old|first]]\"\n---\n[[Old]]\n",
            ),
            ("Old.md", "# Old"),
        ];
        let out = run(&files, &[("Old.md", "New.md")]);
        assert_eq!(
            out["A.md"],
            "---\nrelated: \"[[New]]\"\nsources:\n  - \"[[New|first]]\"\n---\n[[New]]\n"
        );
    }

    #[test]
    fn rename_updates_wikilinks() {
        let files = [
            (
                "A.md",
                "x [[Old]] [[Old#H|alias]] ![[Old]] [[Old.md]] [[dir/Other]]",
            ),
            ("Old.md", "self [[#H]]"),
            ("dir/Other.md", "[[Old]]"),
        ];
        let out = run(&files, &[("Old.md", "New Name.md")]);
        assert_eq!(
            out["A.md"],
            "x [[New Name]] [[New Name#H|alias]] ![[New Name]] [[New Name.md]] [[dir/Other]]"
        );
        assert_eq!(out["dir/Other.md"], "[[New Name]]");
        assert_eq!(out["New Name.md"], "self [[#H]]");
    }

    #[test]
    fn ambiguous_names_get_paths() {
        let files = [("A.md", "[[Old]]"), ("Old.md", ""), ("x/Note.md", "")];
        let out = run(&files, &[("Old.md", "y/Note.md")]);
        assert_eq!(out["A.md"], "[[y/Note]]");
    }

    #[test]
    fn markdown_links_and_moved_sources() {
        let files = [
            ("notes/A.md", "[t](../Old%20One.md#sec) [u](<B.md>) [[B]]"),
            ("Old One.md", "[back](notes/A.md)"),
            ("notes/B.md", ""),
        ];
        let out = run(
            &files,
            &[
                ("Old One.md", "archive/Old One.md"),
                ("notes/A.md", "deep/er/A.md"),
            ],
        );
        assert_eq!(
            out["deep/er/A.md"],
            "[t](../../archive/Old%20One.md#sec) [u](<../../notes/B.md>) [[B]]"
        );
        assert_eq!(out["archive/Old One.md"], "[back](../deep/er/A.md)");
    }

    #[test]
    fn folder_move_keeps_name_links() {
        let files = [
            ("Root.md", "[[Inner]] [[proj/Inner]]"),
            ("proj/Inner.md", "[[Root]]"),
        ];
        let out = run(&files, &[("proj/Inner.md", "archive/proj/Inner.md")]);
        // `proj/Inner` still resolves (path suffix), so it is left alone.
        assert_eq!(out["Root.md"], "[[Inner]] [[proj/Inner]]");
        assert_eq!(out["archive/proj/Inner.md"], "[[Root]]");
    }

    #[test]
    fn relative_paths() {
        assert_eq!(relative_path("a/b", "a/c/d.md"), "../c/d.md");
        assert_eq!(relative_path("", "x.md"), "x.md");
        assert_eq!(relative_path("a", "a/x.md"), "x.md");
        assert_eq!(relative_path("a", "x.md"), "../x.md");
    }

    #[test]
    fn backlinks_found() {
        let idx = build(&[
            ("A.md", "[[B]] [b](B.md)"),
            ("B.md", "[[#self]]"),
            ("C.md", "[[b]]"),
        ]);
        let bl: Vec<_> = backlinks(&idx, "B.md")
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        assert_eq!(bl, vec!["A.md", "A.md", "C.md"]);
    }
}
