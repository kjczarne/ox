//! Finding a note's YAML frontmatter: a first line `---`, then YAML, then a line `---` (or
//! `...`). The body is everything after, byte for byte.

/// A note split into its frontmatter and body.
#[derive(Debug, Clone, PartialEq)]
pub struct Split<'a> {
    /// The YAML between the fences.
    pub yaml: &'a str,
    /// The 0-based line where the YAML starts in the file (1: after the opening fence).
    pub yaml_line: usize,
    /// Everything after the closing fence's line.
    pub body: &'a str,
}

/// Split `text`, or `None` when it has no frontmatter.
pub fn split(text: &str) -> Option<Split<'_>> {
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))?;
    let yaml_start = text.len() - rest.len();
    let mut off = yaml_start;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if trimmed == "---" || trimmed == "..." {
            return Some(Split {
                yaml: &text[yaml_start..off],
                yaml_line: 1,
                body: &text[off + line.len()..],
            });
        }
        off += line.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ox_145_splits_frontmatter_from_the_body() {
        let s = split("---\nid: X\n---\n# Body\n").unwrap();
        assert_eq!(s.yaml, "id: X\n");
        assert_eq!(s.body, "# Body\n");
        let s = split("---\r\na: 1\r\n---\r\nbody").unwrap();
        assert_eq!(s.yaml, "a: 1\r\n");
        assert_eq!(s.body, "body");
        assert_eq!(split("---\n---\n").unwrap().yaml, "");
        assert!(split("# No frontmatter\n").is_none());
        assert!(split("---\nunclosed: true\n").is_none());
        assert_eq!(split("---\na: 1\n...\nrest").unwrap().body, "rest");
    }
}
