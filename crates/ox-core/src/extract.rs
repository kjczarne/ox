//! A section taken out of its note into a note of its own (OX-245), with a link left in its
//! place. Links that pointed into the section follow it, from any note, and the footnotes and
//! comments its text refers to go with it.

use crate::eventedit::{Done, Drafts};
use crate::index::{FileKind, Index, link_name};
use crate::links::{self, Edit, Pending};
use crate::parse::{self, LinkKind, ParsedNote};
use crate::vault::{Error, Result, Vault};
use crate::{sections, yamlw};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

#[derive(Deserialize, Debug, Clone)]
pub struct Extract {
    /// The note, and the heading's zero-based line and text as they read.
    pub path: String,
    pub line: u32,
    pub raw: String,
    /// The new note's path.
    pub to: String,
}

/// Move the section under a heading, subsections included, to a new note. The heading becomes
/// its first line, at level 1, and those below it move up as much.
pub fn section(v: &Vault, x: &Extract) -> Result<Done> {
    for p in [&x.path, &x.to] {
        if FileKind::from_path(p) != FileKind::Markdown {
            return Err(Error::Invalid(format!("{p} is not a Markdown note")));
        }
    }
    if v.root().join(&x.to).exists() {
        return Err(Error::Exists(x.to.clone()));
    }
    let mut d = Drafts::new(v);
    let text = d.read(&x.path)?;
    let note = parse::parse_markdown(&text);
    let sec = sections::at(&note, x.line)
        .filter(|s| s.raw.trim_end() == x.raw.trim_end())
        .ok_or_else(|| Error::Invalid(format!("{} changed: try again", x.path)))?;
    let lines_in = sec.line..sec.end;

    // Links first: an edit stays within its line, so the lines stay where they are.
    let mut edits = Vec::new();
    {
        let idx = v.index();
        for l in &note.links {
            let inside = lines_in.contains(&l.line);
            let here = l.target.is_empty()
                || links::resolve_link(&idx, l, &x.path).as_deref() == Some(x.path.as_str());
            let into = l
                .subpath
                .as_deref()
                .and_then(|s| subpath_line(&note, s))
                .is_some_and(|at| lines_in.contains(&at));
            let (from, target) = match (here, into, inside) {
                // To the section: `[[#Sub]]` within it stays.
                (true, true, true) if l.target.is_empty() => continue,
                (true, true, _) => (if inside { &x.to } else { &x.path }, &x.to),
                // From it, to the rest of the note.
                (true, false, true) if l.target.is_empty() && l.subpath.is_some() => {
                    (&x.to, &x.path)
                }
                // From it, to anywhere else: only what no longer finds its file.
                (_, _, true) if !l.target.is_empty() => {
                    edits.extend(moved(&idx, l, &x.path, &x.to));
                    continue;
                }
                _ => continue,
            };
            edits.push(Edit {
                start: l.target_start,
                end: l.target_end,
                text: link_to(&idx, l, from, target),
            });
        }
    }
    let edited = links::apply_edits(&text, &edits);
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = edited
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();

    let foot = Footnotes::of(&lines);
    let range = sec.line as usize..(sec.end as usize).min(lines.len());
    let (moves, copies, back) = foot.divide(&range);

    // The new note.
    let mut body: Vec<String> = vec![];
    let shift = sec.level.saturating_sub(1) as usize;
    let headings: HashSet<usize> = note.headings.iter().map(|h| h.line as usize).collect();
    let block = sec.block.filter(|_| sec.error.is_none());
    let underline = !lines[range.start].trim_start().starts_with('#');
    for i in range.clone() {
        let l = lines[i];
        if back.contains(&i) || block.is_some_and(|(a, b)| (a as usize..=b as usize).contains(&i)) {
            continue;
        }
        if i == range.start && underline {
            body.push(format!("# {}", l.trim()));
        } else if i == range.start + 1 && underline {
            // The line under the heading made it one.
        } else if headings.contains(&i) && l.trim_start().starts_with('#') {
            body.push(l.trim_start()[shift..].to_string());
        } else {
            body.push(l.to_string());
        }
    }
    // Where the metadata was, one blank line is enough.
    if block.is_some() {
        while body.len() > 2 && body[1].trim().is_empty() && body[2].trim().is_empty() {
            body.remove(1);
        }
    }
    let mut new = body.join("\n").trim_end().to_string();
    let with: Vec<&str> = moves.union(&copies).map(|&i| lines[i]).collect();
    if !with.is_empty() {
        new = format!("{new}\n\n{}", with.join("\n").trim_end());
    }
    new.push('\n');
    new = with_metadata(v, x, sec, block, &lines, new);
    d.set(&x.to, new.replace('\n', nl));

    // What stays, with a link where the section was.
    let mut end = range.end;
    while end > range.start + 1 && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    let link = {
        let idx = v.index();
        format!("[[{}]]", wiki_name(&idx, &x.to))
    };
    let mut rest: Vec<&str> = vec![];
    for (i, l) in lines.iter().enumerate() {
        if i == range.start {
            if rest.last().is_some_and(|p| !p.trim().is_empty()) && !headings.contains(&(i - 1)) {
                rest.push("");
            }
            rest.push(&link);
            if end < lines.len() && !lines[end].trim().is_empty() {
                rest.push("");
            }
        }
        if !(range.start..end).contains(&i) && !moves.contains(&i) {
            rest.push(l);
        }
    }
    if !moves.is_empty() || !back.is_empty() {
        while rest.last().is_some_and(|l| l.trim().is_empty()) {
            rest.pop();
        }
        if !back.is_empty() {
            rest.push("");
            rest.extend(back.iter().map(|&i| lines[i]));
        }
        rest.push("");
    }
    d.set(&x.path, rest.join(nl));

    let skipped = follow(v, x, &note, &lines_in, &mut d)?;
    let mut done = d.done(&x.to, 0)?;
    done.skipped = skipped;
    Ok(done)
}

/// Links in other notes to the section, or into it, go to the new note. Returns the notes whose
/// links stay as they are, because a logbook looks after them.
fn follow(
    v: &Vault,
    x: &Extract,
    note: &ParsedNote,
    section: &std::ops::Range<u32>,
    d: &mut Drafts,
) -> Result<Vec<String>> {
    let into = |idx: &Index, from: &str, l: &parse::Link| {
        l.kind != LinkKind::Include
            && l.subpath
                .as_deref()
                .and_then(|s| subpath_line(note, s))
                .is_some_and(|at| section.contains(&at))
            && links::resolve_link(idx, l, from).as_deref() == Some(x.path.as_str())
    };
    let from: Vec<String> = {
        let idx = v.index();
        let mut from: Vec<String> = idx
            .files
            .iter()
            .filter(|(p, _)| **p != x.path && FileKind::from_path(p) == FileKind::Markdown)
            .filter(|(p, e)| {
                e.note
                    .as_ref()
                    .is_some_and(|n| n.links.iter().any(|l| into(&idx, p, l)))
            })
            .map(|(p, _)| p.clone())
            .collect();
        from.sort();
        from
    };
    let mut skipped = vec![];
    for p in from {
        if !v.guards_for(&p).is_empty() {
            skipped.push(p);
            continue;
        }
        let text = d.read(&p)?;
        let edits: Vec<Edit> = {
            let idx = v.index();
            parse::parse_markdown(&text)
                .links
                .iter()
                .filter(|l| into(&idx, &p, l))
                .map(|l| Edit {
                    start: l.target_start,
                    end: l.target_end,
                    text: link_to(&idx, l, &p, &x.to),
                })
                .collect()
        };
        d.set(&p, links::apply_edits(&text, &edits));
    }
    Ok(skipped)
}

/// The section's metadata as the note's: the YAML of its block, as written. An event keeps its
/// day, which in a daily note is the note's.
fn with_metadata(
    v: &Vault,
    x: &Extract,
    sec: &sections::Section,
    block: Option<(u32, u32)>,
    lines: &[&str],
    new: String,
) -> String {
    let mut new = new;
    let mut out = String::new();
    if let Some((a, b)) = block {
        out = lines[a as usize + 1..b as usize].join("\n");
        if !out.is_empty() {
            out.push('\n');
        }
    }
    let event = ["startTime", "allDay"].iter().any(|k| sec.get(k).is_some());
    let mut keys: Vec<(String, Value)> = vec![];
    if event {
        // Keys on the heading itself mean nothing at the top of a note.
        let own = parse::parse_yaml(&out).unwrap_or(Value::Null);
        for (k, val) in sec.meta.iter().flat_map(|m| m.as_object()).flatten() {
            let in_block = own
                .as_object()
                .is_some_and(|m| m.keys().any(|o| o.eq_ignore_ascii_case(k)));
            if !in_block && let Some(t) = sections::set(&new, 0, &[(k, Value::Null)]) {
                new = t;
                keys.push((k.clone(), val.clone()));
            }
        }
        if sec.get("date").is_none()
            && let Some(day) = v.note_date(&x.path)
        {
            keys.push(("date".into(), json!(day.to_string())));
        }
    }
    if out.is_empty() && keys.is_empty() {
        return new;
    }
    let mut all = format!("---\n{out}---\n\n{new}");
    for (k, val) in keys {
        all = yamlw::set_property(&all, &k, Some(&yamlw::from_json(&val)));
    }
    all
}

/// The line a `#heading` or `#^block` of a note is at, as following the link finds it.
fn subpath_line(note: &ParsedNote, subpath: &str) -> Option<u32> {
    let sub = subpath.trim_start_matches('#');
    if let Some(id) = sub.strip_prefix('^') {
        return note
            .blocks
            .iter()
            .find(|b| b.id.eq_ignore_ascii_case(id.trim()))
            .map(|b| b.line);
    }
    let norm = |s: &str| {
        s.to_lowercase()
            .split(|c: char| c.is_whitespace() || "#|^:[]".contains(c))
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let want = norm(sub.rsplit('#').next().unwrap_or(sub));
    note.headings
        .iter()
        .find(|h| norm(&h.text) == want || h.id.as_deref() == Some(sub))
        .map(|h| h.line)
}

/// A note's name for a wikilink, which may not be in the index yet: its path when another note
/// has the name.
fn wiki_name(idx: &Index, path: &str) -> String {
    let name = link_name(path);
    if idx.paths_named(name).iter().any(|p| p != path) {
        path.strip_suffix(".md").unwrap_or(path).to_string()
    } else {
        name.to_string()
    }
}

/// What a link in `from` says to reach `target`.
fn link_to(idx: &Index, l: &parse::Link, from: &str, target: &str) -> String {
    if l.kind == LinkKind::Wiki {
        return wiki_name(idx, target);
    }
    let rel = links::relative_path(crate::index::parent(from), target);
    if l.angle {
        rel
    } else {
        parse::percent_encode_path(&rel)
    }
}

/// The edit for a link that moves from one note to another and would no longer find its file.
fn moved(idx: &Index, l: &parse::Link, from: &str, to: &str) -> Vec<Edit> {
    let Some(target_old) = links::resolve_link(idx, l, from) else {
        return vec![];
    };
    let p = Pending {
        src_old: from.to_string(),
        src_new: to.to_string(),
        link: l.clone(),
        target_old,
    };
    links::finish(idx, &HashMap::new(), &[p])
        .into_values()
        .flatten()
        .collect()
}

static DEF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ {0,3}\[\^([^\]\s]+)\]:").unwrap());
static REF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\^([^\]\s]+)\]").unwrap());
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ {0,3}(`{3,}|~{3,})").unwrap());

/// Where a note's footnotes are, comments among them.
#[derive(Default)]
struct Footnotes {
    /// Label, and the definition's lines.
    defs: Vec<(String, std::ops::Range<usize>)>,
    /// Line and label.
    refs: Vec<(usize, String)>,
}

impl Footnotes {
    fn of(lines: &[&str]) -> Footnotes {
        let mut f = Footnotes::default();
        let mut fence: Option<String> = None;
        let mut i = 0;
        while i < lines.len() {
            let l = lines[i];
            if let Some(open) = &fence {
                let t = l.trim();
                if t.len() >= open.len() && t.chars().all(|c| open.starts_with(c)) {
                    fence = None;
                }
                i += 1;
                continue;
            }
            if let Some(c) = FENCE.captures(l) {
                fence = Some(c[1].to_string());
                i += 1;
                continue;
            }
            let mut end = i + 1;
            if let Some(c) = DEF.captures(l) {
                // Its indented lines are its own, also after a blank one.
                let mut j = i + 1;
                while j < lines.len() {
                    if lines[j].starts_with("  ") || lines[j].starts_with('\t') {
                        end = j + 1;
                    } else if !lines[j].trim().is_empty() {
                        break;
                    }
                    j += 1;
                }
                f.defs.push((c[1].to_string(), i..end));
            }
            for (k, l) in lines.iter().enumerate().take(end).skip(i) {
                let label = DEF.find(l).map_or(0, |m| m.end());
                f.refs.extend(
                    REF.captures_iter(&l[label..])
                        .map(|c| (k, c[1].to_string())),
                );
            }
            i = end;
        }
        f
    }

    /// The labels some lines use, and those that their footnotes use.
    fn used(&self, by: impl Fn(usize) -> bool) -> HashSet<&str> {
        let in_def = |k: usize| self.defs.iter().any(|(_, r)| r.contains(&k));
        let mut out: HashSet<&str> = self
            .refs
            .iter()
            .filter(|(k, _)| by(*k) && !in_def(*k))
            .map(|(_, l)| l.as_str())
            .collect();
        loop {
            let more: Vec<&str> = self
                .defs
                .iter()
                .filter(|(l, _)| out.contains(l.as_str()))
                .flat_map(|(_, r)| self.refs.iter().filter(|(k, _)| r.contains(k)))
                .map(|(_, l)| l.as_str())
                .filter(|l| !out.contains(l))
                .collect();
            if more.is_empty() {
                return out;
            }
            out.extend(more);
        }
    }

    /// The lines of footnotes that go along with the section, those copied because the rest
    /// uses them too, and those in the section that only the rest uses, which stay behind.
    fn divide(
        &self,
        section: &std::ops::Range<usize>,
    ) -> (BTreeSet<usize>, BTreeSet<usize>, BTreeSet<usize>) {
        let inside = self.used(|k| section.contains(&k));
        let outside = self.used(|k| !section.contains(&k));
        let (mut moves, mut copies, mut back) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        for (label, r) in &self.defs {
            let l = label.as_str();
            let to = match (
                section.contains(&r.start),
                inside.contains(l),
                outside.contains(l),
            ) {
                (false, true, false) => &mut moves,
                (false, true, true) => &mut copies,
                (true, false, true) => &mut back,
                _ => continue,
            };
            to.extend(r.clone());
        }
        (moves, copies, back)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, Arc<Vault>) {
        let d = tempfile::tempdir().unwrap();
        for (p, t) in files {
            let f = d.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, t).unwrap();
        }
        let v = Vault::open(d.path()).unwrap();
        (d, v)
    }
    fn read(v: &Vault, p: &str) -> String {
        v.read(p).unwrap().content
    }
    fn take(v: &Vault, path: &str, heading: &str, to: &str) -> Result<Done> {
        let line = read(v, path)
            .lines()
            .position(|l| l == heading)
            .expect(heading) as u32;
        section(
            v,
            &Extract {
                path: path.into(),
                line,
                raw: heading.into(),
                to: to.into(),
            },
        )
    }

    #[test]
    fn a_section_becomes_a_note_and_a_link() {
        let src = "# Trip\n\nIntro\n\n## Packing\n\n- Tent\n\n### Food\n\n```sh\n# not a heading\n```\n\n## Route\n\nNorth\n";
        let (_d, v) = vault(&[("Trip.md", src)]);
        let done = take(&v, "Trip.md", "## Packing", "Packing.md").unwrap();
        assert_eq!(done.created.as_deref(), Some("Packing.md"));
        assert_eq!(
            read(&v, "Packing.md"),
            "# Packing\n\n- Tent\n\n## Food\n\n```sh\n# not a heading\n```\n"
        );
        assert_eq!(
            read(&v, "Trip.md"),
            "# Trip\n\nIntro\n\n[[Packing]]\n\n## Route\n\nNorth\n"
        );
        // What Undo does.
        v.commit_lines(&v.stage_lines(&done.undo).unwrap()).unwrap();
        assert_eq!(read(&v, "Trip.md"), src);
        // Never over a note that is there, and only the heading that was meant.
        assert!(matches!(
            take(&v, "Trip.md", "## Route", "Packing.md"),
            Err(Error::Exists(_))
        ));
        let stale = Extract {
            path: "Trip.md".into(),
            line: 4,
            raw: "## Route".into(),
            to: "Route.md".into(),
        };
        assert!(section(&v, &stale).is_err());
        assert_eq!(read(&v, "Trip.md"), src);
    }

    #[test]
    fn tight_text_underlined_headings_and_line_ends() {
        let (_d, v) = vault(&[
            ("A.md", "Text\nPacking\n---\nTent\n# Next\n"),
            ("B.md", "# B\r\n## Packing\r\nTent\r\n## Last\r\nx"),
        ]);
        // A paragraph right above an underlined heading is part of it.
        let n = parse::parse_markdown("One\n\nPacking\n---\nTent\n# Next\n");
        assert_eq!(n.sections[0].line, 2);
        v.write("A.md", "One\n\nPacking\n---\nTent\n# Next\n", None, true)
            .unwrap();
        take(&v, "A.md", "Packing", "P1.md").unwrap();
        assert_eq!(read(&v, "P1.md"), "# Packing\nTent\n");
        assert_eq!(read(&v, "A.md"), "One\n\n[[P1]]\n\n# Next\n");
        take(&v, "B.md", "## Packing", "P2.md").unwrap();
        assert_eq!(read(&v, "P2.md"), "# Packing\r\nTent\r\n");
        assert_eq!(read(&v, "B.md"), "# B\r\n[[P2]]\r\n\r\n## Last\r\nx");
        take(&v, "B.md", "## Last", "P3.md").unwrap();
        assert_eq!(read(&v, "B.md"), "# B\r\n[[P2]]\r\n\r\n[[P3]]");
    }

    #[test]
    fn links_follow_the_section() {
        let (_d, v) = vault(&[
            (
                "Work/Trip.md",
                "# Trip\n\nSee [[#Food]], [[#Route]] and [food](#Food).\n\n## Packing\n\nAfter [[#Route]], [[#Food|eat]], ![](img/tent.png), [[Map]]. ^list\n\n### Food\n\n## Route\n",
            ),
            ("Work/img/tent.png", "x"),
            ("Work/Map.md", "m"),
            (
                "Other.md",
                "[[Trip#Packing]] ![[Trip#^list]] [[Trip#Packing#Food|f]] [[Trip#Route]] [[Trip]] [p](Work/Trip.md#Food)\n",
            ),
        ]);
        let done = take(&v, "Work/Trip.md", "## Packing", "Lists/Packing list.md").unwrap();
        assert_eq!(
            read(&v, "Lists/Packing list.md"),
            "# Packing\n\nAfter [[Trip#Route]], [[#Food|eat]], ![](../Work/img/tent.png), [[Map]]. ^list\n\n## Food\n"
        );
        assert_eq!(
            read(&v, "Work/Trip.md"),
            "# Trip\n\nSee [[Packing list#Food]], [[#Route]] and [food](../Lists/Packing%20list.md#Food).\n\n[[Packing list]]\n\n## Route\n"
        );
        assert_eq!(
            read(&v, "Other.md"),
            "[[Packing list#Packing]] ![[Packing list#^list]] [[Packing list#Packing#Food|f]] [[Trip#Route]] [[Trip]] [p](Lists/Packing%20list.md#Food)\n"
        );
        assert_eq!(done.undo.len(), 2);
    }

    #[test]
    fn a_name_another_note_has_is_linked_by_its_path() {
        let (_d, v) = vault(&[("A.md", "## Notes\nx\n"), ("Old/Notes.md", "")]);
        take(&v, "A.md", "## Notes", "New/Notes.md").unwrap();
        assert_eq!(read(&v, "A.md"), "[[New/Notes]]\n");
    }

    #[test]
    fn footnotes_and_comments_go_along() {
        let (_d, v) = vault(&[(
            "A.md",
            "# A\n\nOne[^1] and two[^both].\n\n## S\n\n==Three==[^c1], [^both] `x`.\n\n## T\n\nFour[^4]\n\n[^1]: First.\n[^both]: Both.\n[^c1]: **Ana**, 2026-12-07 09:12: Sure?\n    - **Bo**, 2026-12-07 09:13: Yes.\n[^4]: Fourth.\n",
        )]);
        take(&v, "A.md", "## S", "S.md").unwrap();
        assert_eq!(
            read(&v, "S.md"),
            "# S\n\n==Three==[^c1], [^both] `x`.\n\n[^both]: Both.\n[^c1]: **Ana**, 2026-12-07 09:12: Sure?\n    - **Bo**, 2026-12-07 09:13: Yes.\n"
        );
        assert_eq!(
            read(&v, "A.md"),
            "# A\n\nOne[^1] and two[^both].\n\n[[S]]\n\n## T\n\nFour[^4]\n\n[^1]: First.\n[^both]: Both.\n[^4]: Fourth.\n"
        );
        // The last section holds the note's footnotes: those of the rest stay in the note.
        take(&v, "A.md", "## T", "T.md").unwrap();
        assert_eq!(read(&v, "T.md"), "# T\n\nFour[^4]\n\n[^4]: Fourth.\n");
        assert_eq!(
            read(&v, "A.md"),
            "# A\n\nOne[^1] and two[^both].\n\n[[S]]\n\n[[T]]\n\n[^1]: First.\n[^both]: Both.\n"
        );
    }

    #[test]
    fn metadata_becomes_the_notes() {
        let (_d, v) = vault(&[(
            "Daily/2027-01-12.md",
            "# Tuesday\n\n## Launch\n\n```meta\nstartTime: \"14:00\" # sharp\nwith: [\"[[Ana]]\"]\n```\n\n- Moved\n\n## Sync {startTime=\"09:30\" .x}\n\n## Plain\n\n```meta\nowner: Bo\n```\nText\n",
        )]);
        let p = "Daily/2027-01-12.md";
        std::fs::create_dir_all(v.root().join(".ox")).unwrap();
        std::fs::write(
            v.root().join(".ox/config.toml"),
            "[daily]\nfolder = \"Daily\"\n",
        )
        .unwrap();
        v.reload_config();
        take(&v, p, "## Launch", "Launch.md").unwrap();
        assert_eq!(
            read(&v, "Launch.md"),
            "---\nstartTime: \"14:00\" # sharp\nwith: [\"[[Ana]]\"]\ndate: 2027-01-12\n---\n\n# Launch\n\n- Moved\n"
        );
        take(&v, p, "## Sync {startTime=\"09:30\" .x}", "Sync.md").unwrap();
        assert_eq!(
            read(&v, "Sync.md"),
            "---\nstartTime: \"09:30\"\ndate: 2027-01-12\n---\n\n# Sync {.x}\n"
        );
        take(&v, p, "## Plain", "Plain.md").unwrap();
        assert_eq!(
            read(&v, "Plain.md"),
            "---\nowner: Bo\n---\n\n# Plain\n\nText\n"
        );
        assert_eq!(
            read(&v, p),
            "# Tuesday\n\n[[Launch]]\n\n[[Sync]]\n\n[[Plain]]\n"
        );
    }
}
