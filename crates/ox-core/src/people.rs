//! Who people are (proposal 9). There are no accounts: you are who Git's settings say you are,
//! the repository's or this machine's `user.name` and `user.email`, else the Git plugin's
//! author settings (on Android). One person's several names and addresses are joined by the
//! vault's `.mailmap`, as Git does. Their colours, for their lines and comments, are in
//! `.ox/config.toml` (`[people."Name"] color`). Nothing about who wrote what is written into
//! notes: Git keeps it.

use crate::vault::Vault;
use serde::Serialize;
use std::path::Path;

/// Someone, as Ox shows them.
#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct Person {
    pub name: String,
    pub email: String,
    /// Where it came from: "git" (the repository's or this machine's Git settings), "ox" (the
    /// Git plugin's author settings), or "" (nowhere: unknown).
    pub from: &'static str,
}

/// One line of a `.mailmap`: the name and address to show for a name and address in commits.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    name: Option<String>,
    email: Option<String>,
    /// Lowercase.
    commit_name: Option<String>,
    /// Lowercase.
    commit_email: String,
}

/// A `.mailmap` (`git help gitmailmap`): one person under several names or addresses.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mailmap {
    entries: Vec<Entry>,
}

impl Mailmap {
    /// The four forms Git reads:
    ///
    /// ```text
    /// Proper Name <commit@email>
    /// <proper@email> <commit@email>
    /// Proper Name <proper@email> <commit@email>
    /// Proper Name <proper@email> Commit Name <commit@email>
    /// ```
    pub fn parse(text: &str) -> Mailmap {
        let mut entries = vec![];
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut rest = line;
            let mut pairs: Vec<(Option<String>, String)> = vec![];
            while pairs.len() < 2 {
                let Some(open) = rest.find('<') else { break };
                let Some(len) = rest[open..].find('>') else {
                    break;
                };
                let name = rest[..open].trim();
                let email = rest[open + 1..open + len].trim();
                pairs.push((
                    (!name.is_empty()).then(|| name.to_string()),
                    email.to_string(),
                ));
                rest = &rest[open + len + 1..];
            }
            let entry = match pairs.as_slice() {
                [(Some(name), email)] => Entry {
                    name: Some(name.clone()),
                    email: None,
                    commit_name: None,
                    commit_email: email.to_lowercase(),
                },
                [(name, email), (commit_name, commit_email)] => Entry {
                    name: name.clone(),
                    email: Some(email.clone()),
                    commit_name: commit_name.as_ref().map(|n| n.to_lowercase()),
                    commit_email: commit_email.to_lowercase(),
                },
                _ => continue,
            };
            entries.push(entry);
        }
        Mailmap { entries }
    }

    /// Add another file's lines; where both say something of one address, its lines win.
    pub fn extend(&mut self, other: Mailmap) {
        self.entries.extend(other.entries);
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The name and address to show for those in a commit. A line naming the commit's name as
    /// well as its address comes before one naming the address only; of equals, the last.
    pub fn resolve(&self, name: &str, email: &str) -> (String, String) {
        let (n, e) = (name.to_lowercase(), email.to_lowercase());
        let best = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, x)| {
                x.commit_email == e && x.commit_name.as_ref().is_none_or(|cn| *cn == n)
            })
            .max_by_key(|(i, x)| (x.commit_name.is_some(), *i));
        match best {
            Some((_, x)) => (
                x.name.clone().unwrap_or_else(|| name.to_string()),
                x.email.clone().unwrap_or_else(|| email.to_string()),
            ),
            None => (name.to_string(), email.to_string()),
        }
    }

    /// `Name <email>` as the mailmap shows it.
    pub fn resolve_line(&self, who: &str) -> String {
        match who.rsplit_once('<') {
            Some((name, rest)) => {
                let email = rest.trim_end().trim_end_matches('>');
                let (n, e) = self.resolve(name.trim(), email.trim());
                if e.is_empty() {
                    n
                } else {
                    format!("{n} <{e}>")
                }
            }
            None => who.trim().to_string(),
        }
    }

    /// The names and addresses in commits shown as the mailmap says.
    pub fn apply(&self, commits: &mut [crate::git::Commit]) {
        if self.is_empty() {
            return;
        }
        for c in commits {
            (c.author, c.email) = self.resolve(&c.author, &c.email);
            for co in &mut c.coauthors {
                *co = self.resolve_line(co);
            }
        }
    }
}

/// The vault's `.mailmap`, and the one at the top of the repository `top` (where Git reads
/// it), when that is another folder.
pub fn mailmap(v: &Vault, top: Option<&Path>) -> Mailmap {
    let read = |p: &Path| std::fs::read_to_string(p.join(".mailmap")).unwrap_or_default();
    let mut m = Mailmap::parse(&read(v.root()));
    if let Some(t) = top {
        let same = match (t.canonicalize(), v.root().canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => t == v.root(),
        };
        if !same {
            m.extend(Mailmap::parse(&read(t)));
        }
    }
    m
}

/// Who you are, for the note at `path` (its repository's Git settings) or for the vault: Git's
/// settings, else the Git plugin's author settings, as `.mailmap` shows them.
pub fn me(v: &Vault, path: Option<&str>) -> Person {
    let id = crate::git::identity(v, path);
    let m = mailmap(v, id.top.as_deref());
    let (name, email, from) = match id.git {
        Some((n, e)) => (n, e, "git"),
        None if !id.author.0.is_empty() => (id.author.0, id.author.1, "ox"),
        None => return Person::default(),
    };
    let (name, email) = m.resolve(&name, &email);
    Person { name, email, from }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = "\
# The team
Jane Doe <jane@example.com>
Jane Doe <jane@example.com> <jdoe@old.example.com>
<jane@example.com> <JANE@laptop.local>
Joe Developer <joe@example.com> joe <shared@example.com>
Ann Other <ann@example.com> Ann <shared@example.com>
";

    #[test]
    fn the_four_forms_of_a_mailmap_line() {
        let m = Mailmap::parse(MAP);
        // A name for an address.
        assert_eq!(
            m.resolve("jane", "jane@example.com"),
            ("Jane Doe".into(), "jane@example.com".into())
        );
        // A name and address for another address.
        assert_eq!(
            m.resolve("J. Doe", "jdoe@old.example.com"),
            ("Jane Doe".into(), "jane@example.com".into())
        );
        // An address only, matched without regard to case; the name stays.
        assert_eq!(
            m.resolve("Jane on the laptop", "jane@Laptop.local"),
            ("Jane on the laptop".into(), "jane@example.com".into())
        );
        // One address shared by two people, told apart by the name in the commit.
        assert_eq!(
            m.resolve("Joe", "shared@example.com"),
            ("Joe Developer".into(), "joe@example.com".into())
        );
        assert_eq!(
            m.resolve("ann", "shared@example.com"),
            ("Ann Other".into(), "ann@example.com".into())
        );
        // Someone else at the shared address, and an address not in the file: as they are.
        assert_eq!(
            m.resolve("Bob", "shared@example.com"),
            ("Bob".into(), "shared@example.com".into())
        );
        assert_eq!(
            m.resolve("Zed", "zed@example.com"),
            ("Zed".into(), "zed@example.com".into())
        );
        assert_eq!(
            m.resolve_line("jdoe <jdoe@old.example.com>"),
            "Jane Doe <jane@example.com>"
        );
    }

    #[test]
    fn later_lines_win_and_bad_ones_are_skipped() {
        let mut m = Mailmap::parse("Old Name <a@x>\nno address here\n<only@one>\n");
        m.extend(Mailmap::parse("New Name <a@x>\n"));
        assert_eq!(m.resolve("a", "a@x").0, "New Name");
        assert_eq!(m.entries.len(), 2);
        assert!(Mailmap::parse("# nothing\n\n").is_empty());
    }
}
