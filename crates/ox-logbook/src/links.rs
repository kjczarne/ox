//! Links in a record, for the rules on links (LB209, LB210): wiki links (`[[…]]`, `![[…]]`) and
//! Markdown links (`[…](…)`) in the body, and wiki links in the frontmatter's strings, as
//! Obsidian's properties hold them. Code blocks and code spans hold none. Links are for people;
//! only references (`record::REF_KEYS`) are data.

use crate::id;
use crate::yaml::{self, Places};
use regex::Regex;
use serde_json::{Map, Value};
use std::sync::LazyLock;

/// A link: its target as written (without `#heading`, `^block` or `|text`), and its 0-based
/// line in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub target: String,
    pub line: usize,
}

impl Link {
    /// A link to a record by its ID, which never changes.
    pub fn is_id(&self) -> bool {
        id::is_id(&self.target)
    }

    /// A link that names a folder as well as a file, which a move can break.
    pub fn has_folder(&self) -> bool {
        self.target.contains('/')
    }
}

static WIKI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"!?\[\[([^\[\]]+?)\]\]").unwrap());
static MD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"!?\[[^\[\]]*\]\(\s*(<[^>]*>|[^)\s]+)(\s+"[^"]*")?\s*\)"#).unwrap()
});
static CODE_SPAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(`+)[^`].*?(`+)").unwrap());

fn wiki_target(inner: &str) -> Option<String> {
    let t = inner.split('|').next().unwrap_or("");
    let t = t.split(['#', '^']).next().unwrap_or("").trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn md_target(raw: &str) -> Option<String> {
    let t = raw.trim_start_matches('<').trim_end_matches('>');
    if t.starts_with('#') || t.contains("://") || t.starts_with("mailto:") {
        return None;
    }
    let t = t.split('#').next().unwrap_or("");
    let t = percent_decode(t);
    (!t.is_empty()).then_some(t)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(h) = s.get(i + 1..i + 3)
            && let Ok(v) = u8::from_str_radix(h, 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The links in a note's body, which starts at 0-based line `first_line` of the file.
pub fn in_body(body: &str, first_line: usize) -> Vec<Link> {
    let mut out = Vec::new();
    let mut fence: Option<String> = None;
    for (i, line) in body.lines().enumerate() {
        let t = line.trim_start();
        let marker: String = t.chars().take_while(|c| *c == '`' || *c == '~').collect();
        if let Some(f) = &fence {
            if marker.len() >= f.len()
                && marker.starts_with(&f[..1])
                && t[marker.len()..].trim().is_empty()
            {
                fence = None;
            }
            continue;
        }
        if marker.len() >= 3
            && (marker.chars().all(|c| c == '`') || marker.chars().all(|c| c == '~'))
        {
            fence = Some(marker);
            continue;
        }
        let line = CODE_SPAN.replace_all(line, "");
        let at = first_line + i;
        for c in WIKI.captures_iter(&line) {
            if let Some(t) = wiki_target(&c[1]) {
                out.push(Link {
                    target: t,
                    line: at,
                });
            }
        }
        for c in MD.captures_iter(&line) {
            if let Some(t) = md_target(&c[1]) {
                out.push(Link {
                    target: t,
                    line: at,
                });
            }
        }
    }
    out
}

/// The wiki links in the frontmatter's strings, each on its value's line.
pub fn in_frontmatter(fm: &Map<String, Value>, places: &Places) -> Vec<Link> {
    let mut out = Vec::new();
    fn walk(v: &Value, ptr: String, places: &Places, out: &mut Vec<Link>) {
        match v {
            Value::String(s) => {
                for c in WIKI.captures_iter(s) {
                    if let Some(t) = wiki_target(&c[1]) {
                        let line = places.find(&ptr).map_or(0, |(l, _)| l);
                        out.push(Link { target: t, line });
                    }
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    walk(x, format!("{ptr}/{i}"), places, out);
                }
            }
            Value::Object(m) => {
                for (k, x) in m {
                    walk(x, format!("{ptr}/{}", yaml::pointer_token(k)), places, out);
                }
            }
            _ => {}
        }
    }
    for (k, v) in fm {
        walk(v, format!("/{}", yaml::pointer_token(k)), places, &mut out);
    }
    // In file order, whatever order the map keeps.
    out.sort_by(|a, b| a.line.cmp(&b.line).then(a.target.cmp(&b.target)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(body: &str) -> Vec<(String, usize)> {
        in_body(body, 10)
            .into_iter()
            .map(|l| (l.target, l.line))
            .collect()
    }

    #[test]
    fn ox_145_finds_wiki_and_markdown_links_outside_code() {
        let body = "See [[Plate reader protocol]] and ![[gel.png|300]].\n\
                    A [[methods/Buffer prep#Recipe|recipe]] and [notes](Lab%20notes.md#top).\n\
                    ```\n[[not a link]]\n```\n\
                    `[[nor this]]` but [[LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC|lot B]]\n\
                    [site](https://example.org) [here](#heading) [[#Only a heading]]\n\
                    ~~~~\n[[x]]\n~~~\n[[still code]]\n~~~~\n[[after]]\n";
        assert_eq!(
            targets(body),
            [
                ("Plate reader protocol".into(), 10),
                ("gel.png".into(), 10),
                ("methods/Buffer prep".into(), 11),
                ("Lab notes.md".into(), 11),
                ("LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC".into(), 15),
                ("after".into(), 22),
            ]
        );
        let l = &in_body(
            "[[methods/Buffer prep]] [[LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC]]",
            0,
        );
        assert!(l[0].has_folder() && !l[0].is_id());
        assert!(l[1].is_id() && !l[1].has_folder());
    }

    #[test]
    fn ox_145_finds_wiki_links_in_frontmatter_strings() {
        let (v, places) = yaml::load_placed(
            "params:\n  method: \"[[Plate reader protocol]]\"\nlist:\n  - \"[[a/b]]\"\n",
        )
        .unwrap();
        let fm = v.as_object().unwrap();
        let l = in_frontmatter(fm, &places.shifted(1));
        assert_eq!(
            l,
            [
                Link {
                    target: "Plate reader protocol".into(),
                    line: 2
                },
                Link {
                    target: "a/b".into(),
                    line: 4
                },
            ]
        );
    }
}
