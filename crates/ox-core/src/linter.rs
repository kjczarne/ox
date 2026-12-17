//! The Lint plugin's linter config (proposal 17). A command-line Markdown linter (markdownlint-cli2,
//! rumdl) reads its rules from config files at the vault's root, and several of its rules fire
//! on ordinary notes: Obsidian's and Ox's syntax is not CommonMark, and notes are not READMEs.
//! `write_starting_config` writes `.markdownlint.jsonc` (which rumdl reads too) with those rules
//! turned off, a comment on each saying why, and only where the vault has no linter config yet.
//! The linter itself runs through Send to (`sendto.rs`: the `lint` and `lint-fix` programs).

use crate::sendto::Problem;
use crate::vault::Vault;

/// The file the starting config is written to.
pub const STARTING: &str = ".markdownlint.jsonc";

/// The config files markdownlint-cli2 and rumdl read at a folder's root, in the order they look.
/// A `.cjs` or `.mjs` file is JavaScript the linter runs.
pub const CONFIG_FILES: &[&str] = &[
    ".markdownlint-cli2.jsonc",
    ".markdownlint-cli2.yaml",
    ".markdownlint-cli2.cjs",
    ".markdownlint-cli2.mjs",
    ".markdownlint.jsonc",
    ".markdownlint.json",
    ".markdownlint.yaml",
    ".markdownlint.yml",
    ".markdownlint.cjs",
    ".markdownlint.mjs",
    ".rumdl.toml",
    "rumdl.toml",
    ".config/rumdl.toml",
];

/// The starting config: markdownlint's rules, with the ones that clash with notes off.
pub const STARTING_CONFIG: &str = r#"// Markdown lint rules for these notes, written by Ox ("Lint: write a starting config").
// markdownlint-cli2 and rumdl both read this file, for every folder below it; each skips
// the rules it does not have. The rules turned off or changed here fire on ordinary notes:
// Obsidian's syntax is not CommonMark, and notes are not README files. Change any of them as
// you like; Ox never writes over this file.
// The rules: https://github.com/DavidAnson/markdownlint#rules--aliases and https://rumdl.dev
{
  // Every rule not named here is on.
  "default": true,

  // Line length: in most notes a paragraph is one line.
  "MD013": false,

  // A line of tags at the top of a note (#garden #ideas) reads as a heading without its space.
  "MD018": false,

  // The same heading in different sections, as in a log or a daily note, is fine; twice
  // under one heading is not.
  "MD024": { "siblings_only": true },

  // A title: in the frontmatter is not a heading, so the note's # Heading is not a second one.
  "MD025": { "front_matter_title": "" },

  // Two callouts one after the other are two quotes with a blank line between them.
  "MD028": false,

  // A list straight after a line of text ("To buy:"), and the replies under a comment, which
  // Ox writes with no blank line before them.
  "MD032": false,

  // HTML in a note (<mark>, <br>, <details>) is part of Markdown as notes use it.
  "MD033": false,

  // Obsidian makes a link of a bare URL.
  "MD034": false,

  // A note need not start with a heading.
  "MD041": false,

  // In tables, a depth tag after a row's closing pipe (| dates | 2 |{d2}) and the alias of a
  // [[Note|alias]] read as one more cell.
  "MD055": false,
  "MD056": false,

  // rumdl: a Markdown link to a note by its name alone ([Alpha](Alpha.md)), which Obsidian
  // finds in any folder. Ox marks links that lead nowhere itself.
  "MD057": false,

  // The depth tag after a row's closing pipe again: its fix would move the tag into a cell.
  "MD060": false,

  // rumdl: text straight after the frontmatter, as Obsidian and templates write it.
  "MD071": false
}
"#;

/// The linter config at the vault's root, if there is one.
pub fn config_file(v: &Vault) -> Option<&'static str> {
    CONFIG_FILES
        .iter()
        .copied()
        .find(|f| v.root().join(f).is_file())
}

/// Write the starting config at the vault's root, unless the vault has a linter config of its
/// own (never written over). Returns the file written.
pub fn write_starting_config(v: &Vault) -> Result<&'static str, Problem> {
    if let Some(f) = config_file(v) {
        return Err(Problem::new(
            "exists",
            format!("The vault has a linter config already, {f}: Ox does not write over it"),
        ));
    }
    let path = v.root().join(STARTING);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut f| std::io::Write::write_all(&mut f, STARTING_CONFIG.as_bytes()))
        .map_err(|e| Problem::new("failed", format!("Could not write {STARTING}: {e}")))?;
    Ok(STARTING)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// JSON with its `//` comments taken out (the starting config has none inside strings).
    fn without_comments(s: &str) -> String {
        s.lines()
            .map(|l| l.split_once("//").map_or(l, |(a, _)| a))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_starting_config_is_json_with_comments() {
        let j: serde_json::Value =
            serde_json::from_str(&without_comments(STARTING_CONFIG)).unwrap();
        assert_eq!(j["default"], true);
        for off in [
            "MD013", "MD018", "MD028", "MD032", "MD033", "MD034", "MD041", "MD055", "MD056",
            "MD057", "MD060", "MD071",
        ] {
            assert_eq!(j[off], false, "{off}");
        }
        assert_eq!(j["MD024"]["siblings_only"], true);
        assert_eq!(j["MD025"]["front_matter_title"], "");
        // Every rule is explained by the comment above it.
        let lines: Vec<&str> = STARTING_CONFIG.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if l.trim_start().starts_with("\"MD") && !lines[i - 1].trim_start().starts_with("\"MD")
            {
                assert!(lines[i - 1].trim_start().starts_with("//"), "{l}");
            }
        }
    }

    #[test]
    fn written_once_and_never_over_a_config() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Note.md"), "# Note\n").unwrap();
        let v = Vault::open(dir.path()).unwrap();
        assert_eq!(config_file(&v), None);
        assert_eq!(write_starting_config(&v).unwrap(), STARTING);
        assert_eq!(
            std::fs::read_to_string(dir.path().join(STARTING)).unwrap(),
            STARTING_CONFIG
        );
        assert_eq!(config_file(&v), Some(STARTING));
        let e = write_starting_config(&v).unwrap_err();
        assert!(e.code == "exists" && e.message.contains(STARTING), "{e}");
        // Nor beside another linter's config.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".config")).unwrap();
        std::fs::write(dir.path().join(".config/rumdl.toml"), "[global]\n").unwrap();
        let v = Vault::open(dir.path()).unwrap();
        assert_eq!(write_starting_config(&v).unwrap_err().code, "exists");
        assert!(!dir.path().join(STARTING).exists());
    }
}
