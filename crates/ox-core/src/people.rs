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

    /// A name with no address (`[assignee:: joe]`): the name and address a line naming it as
    /// the commit's name shows, else the line whose proper name it is. Empty: none knows it.
    pub fn resolve_name(&self, name: &str) -> (String, String) {
        let n = name.trim().to_lowercase();
        let by_commit = self
            .entries
            .iter()
            .rev()
            .find(|x| x.commit_name.as_deref() == Some(n.as_str()));
        let by_proper = || {
            self.entries
                .iter()
                .rev()
                .find(|x| x.name.as_ref().is_some_and(|p| p.to_lowercase() == n))
        };
        match by_commit.or_else(by_proper) {
            Some(x) => (
                x.name.clone().unwrap_or_else(|| name.to_string()),
                x.email.clone().unwrap_or_else(|| x.commit_email.clone()),
            ),
            None => (String::new(), String::new()),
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

// ---------------------------------------------------------------------------------------------
// The roster (proposal 14): `[people."Name"]` as a list of teammates, and one person's many names.

use crate::config::{Config, PersonConfig};
use chrono::NaiveDate;
use std::collections::HashMap;

/// Someone in `[people."Name"]`, with their hours and time away read.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Member {
    pub name: String,
    pub color: String,
    pub aliases: Vec<String>,
    pub github: String,
    pub email: String,
    pub team: String,
    /// Hours a week, as written (`30h`); empty: the team's default.
    pub capacity: String,
    /// The ranges of `away`, first and last day included.
    #[serde(skip)]
    pub away: Vec<(NaiveDate, NaiveDate)>,
    /// `away` as written, for the settings page.
    #[serde(rename = "away")]
    pub away_text: Vec<String>,
    /// Whether this is who Ox runs as (`people.me`).
    pub me: bool,
}

/// The people Ox knows: the roster in the settings, who you are, and `.mailmap`. A name written
/// in `[assignee:: …]`, a GitHub login or an address resolves to one person through their name,
/// `aliases`, `github` and `email`, then `.mailmap`, without regard to case. A name nobody's
/// entry knows is still a person, under the name as written.
#[derive(Debug, Clone, Default)]
pub struct Roster {
    pub members: Vec<Member>,
    /// Your name, as the roster has it (else as Git has it); empty: unknown.
    pub me: String,
    lookup: HashMap<String, usize>,
    mailmap: Mailmap,
}

/// A day or a range of days in `away`: `2026-12-24` or `2026-12-22..2027-01-02`.
pub fn parse_away(s: &str) -> Option<(NaiveDate, NaiveDate)> {
    let d = |x: &str| NaiveDate::parse_from_str(x.trim(), "%Y-%m-%d").ok();
    match s.split_once("..") {
        Some((a, b)) => {
            let (a, b) = (d(a)?, d(b)?);
            Some((a.min(b), a.max(b)))
        }
        None => d(s).map(|x| (x, x)),
    }
}

/// Warnings for a person's entry that will not be used as written.
pub fn check_person(name: &str, p: &PersonConfig) -> Vec<String> {
    let mut out = vec![];
    for a in &p.away {
        if parse_away(a).is_none() {
            out.push(format!(
                "people.{name:?}.away: {a:?} is not a date (2026-12-24) or a range \
                 (2026-12-22..2027-01-02)"
            ));
        }
    }
    if !p.capacity.trim().is_empty() && crate::team::parse_hours(&p.capacity, 8.0).is_none() {
        out.push(format!(
            "people.{name:?}.capacity: {:?} is not hours a week, like 30h",
            p.capacity
        ));
    }
    out
}

/// A name as written in a field: `[[Jane Doe]]`, `[[People/Jane Doe|Jane]]` and `@janedoe` are
/// `Jane Doe`, `Jane Doe` and `janedoe`.
pub fn bare_name(s: &str) -> String {
    let s = s.trim();
    let s = match s.strip_prefix("[[").and_then(|r| r.strip_suffix("]]")) {
        Some(inner) => {
            let target = inner.split('|').next().unwrap_or(inner);
            let target = target.split('#').next().unwrap_or(target);
            target.rsplit('/').next().unwrap_or(target)
        }
        None => s,
    };
    let s = s.strip_prefix('@').unwrap_or(s);
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Roster {
    /// The roster from the settings, with `me` (who Git says you are) joined to their entry by
    /// address or name.
    pub fn new(cfg: &Config, me: &Person, mailmap: Mailmap) -> Roster {
        let mut r = Roster {
            mailmap,
            ..Default::default()
        };
        for (name, p) in &cfg.people {
            r.members.push(Member {
                name: name.clone(),
                color: p.color.clone(),
                aliases: p.aliases.clone(),
                github: p.github.trim().trim_start_matches('@').to_string(),
                email: p.email.trim().to_string(),
                team: p.team.trim().to_string(),
                capacity: p.capacity.trim().to_string(),
                away: p.away.iter().filter_map(|a| parse_away(a)).collect(),
                away_text: p.away.clone(),
                me: false,
            });
        }
        // Names first, then aliases, logins and addresses: a name wins over another's alias.
        for (i, m) in r.members.iter().enumerate() {
            r.lookup.insert(m.name.to_lowercase(), i);
        }
        for (i, m) in r.members.iter().enumerate() {
            let keys = m
                .aliases
                .iter()
                .map(|a| a.trim().to_lowercase())
                .chain([m.github.to_lowercase(), m.email.to_lowercase()]);
            for k in keys.filter(|k| !k.is_empty()) {
                r.lookup.entry(k).or_insert(i);
            }
        }
        if !me.name.is_empty() || !me.email.is_empty() {
            let found = [me.email.to_lowercase(), me.name.to_lowercase()]
                .into_iter()
                .filter(|k| !k.is_empty())
                .find_map(|k| r.lookup.get(&k).copied());
            match found {
                Some(i) => {
                    r.members[i].me = true;
                    r.me = r.members[i].name.clone();
                }
                None => r.me = me.name.clone(),
            }
        }
        r
    }

    /// A roster of the settings alone (tests, and where Git is not asked).
    pub fn from_config(cfg: &Config) -> Roster {
        Roster::new(cfg, &Person::default(), Mailmap::default())
    }

    /// The same roster, with `me` set to a name.
    pub fn with_me(mut self, name: &str) -> Roster {
        let canonical = self.resolve(name);
        for m in &mut self.members {
            m.me = m.name == canonical;
        }
        self.me = canonical;
        self
    }

    /// The entry for a name, login or address.
    pub fn find(&self, name: &str) -> Option<&Member> {
        let n = bare_name(name).to_lowercase();
        if n == "me" {
            return self.members.iter().find(|m| m.me);
        }
        if let Some(&i) = self.lookup.get(&n) {
            return Some(&self.members[i]);
        }
        // `.mailmap`: a name or address in commits, shown as another.
        let (proper, email) = if n.contains('@') {
            self.mailmap.resolve("", &n)
        } else {
            self.mailmap.resolve_name(&n)
        };
        [email.to_lowercase(), proper.to_lowercase()]
            .iter()
            .filter(|k| !k.is_empty() && **k != n)
            .find_map(|k| self.lookup.get(k))
            .map(|&i| &self.members[i])
    }

    /// The name a person goes by: their entry's, else `.mailmap`'s, else as written (`me` is
    /// you). Empty for an empty name.
    pub fn resolve(&self, name: &str) -> String {
        let bare = bare_name(name);
        if bare.is_empty() {
            return bare;
        }
        if bare.eq_ignore_ascii_case("me") && !self.me.is_empty() {
            return self.me.clone();
        }
        if let Some(m) = self.find(&bare) {
            return m.name.clone();
        }
        let (proper, _) = self.mailmap.resolve_name(&bare.to_lowercase());
        if !proper.is_empty() && proper.to_lowercase() != bare.to_lowercase() {
            return proper;
        }
        bare
    }

    /// The people of a team (empty: everyone in the roster).
    pub fn team(&self, team: &str) -> Vec<&Member> {
        let t = team.trim().to_lowercase();
        self.members
            .iter()
            .filter(|m| t.is_empty() || m.team.to_lowercase() == t)
            .collect()
    }

    /// The teams named in the roster, in order of first appearance.
    pub fn teams(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for m in &self.members {
            if !m.team.is_empty() && !out.iter().any(|t| t.eq_ignore_ascii_case(&m.team)) {
                out.push(m.team.clone());
            }
        }
        out
    }
}

/// The keys a person's entry may have.
pub const PERSON_KEYS: &[&str] = &[
    "color", "aliases", "github", "email", "team", "capacity", "away",
];

/// `.ox/config.toml` with one person's entry changed (`values` by `PERSON_KEYS`; null, "" or
/// an empty list removes a key), renamed to `rename`, or removed. Comments and the rest of the
/// file are kept. The `config.set` writer takes dotted names only, and a person's name has
/// spaces: this writes `[people."Jane Doe"]`.
pub fn with_person(
    current: Option<&str>,
    name: &str,
    values: &serde_json::Map<String, serde_json::Value>,
    rename: Option<&str>,
    remove: bool,
) -> Result<String, String> {
    use serde_json::Value;
    use toml_edit::{Array, DocumentMut, Item, Table};
    let name = name.trim();
    if name.is_empty() || name.contains(['\n', '\r']) {
        return Err("a person needs a name".into());
    }
    for k in values.keys() {
        if !PERSON_KEYS.contains(&k.as_str()) {
            return Err(format!("{k} is not something a person has"));
        }
    }
    let mut doc: DocumentMut = current
        .unwrap_or("")
        .parse()
        .map_err(|e| format!(".ox/config.toml: {e}"))?;
    let people = doc
        .entry("people")
        .or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        })
        .as_table_mut()
        .ok_or("people is not a table in .ox/config.toml")?;
    if remove {
        people.remove(name);
    } else {
        let mut entry = match people.remove(name) {
            Some(Item::Table(t)) => t,
            Some(Item::Value(toml_edit::Value::InlineTable(t))) => t.into_table(),
            Some(_) => return Err(format!("people.{name:?} is not a table")),
            None => Table::new(),
        };
        for k in PERSON_KEYS {
            let Some(v) = values.get(*k) else { continue };
            match v {
                Value::Null => {
                    entry.remove(k);
                }
                Value::String(s) if s.trim().is_empty() => {
                    entry.remove(k);
                }
                Value::String(s) if matches!(*k, "aliases" | "away") => {
                    let mut a = Array::new();
                    for x in s.split(',').map(str::trim).filter(|x| !x.is_empty()) {
                        a.push(x);
                    }
                    entry.insert(k, toml_edit::value(a));
                }
                Value::String(s) => {
                    entry.insert(k, toml_edit::value(s.trim()));
                }
                Value::Array(list) => {
                    let mut a = Array::new();
                    for x in list {
                        let x = x.as_str().ok_or_else(|| format!("{k}: a list of text"))?;
                        if !x.trim().is_empty() {
                            a.push(x.trim());
                        }
                    }
                    if a.is_empty() {
                        entry.remove(k);
                    } else {
                        entry.insert(k, toml_edit::value(a));
                    }
                }
                _ => return Err(format!("{k}: unsupported value {v}")),
            }
        }
        let new_name = rename
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(name);
        if new_name != name && people.contains_key(new_name) {
            return Err(format!("there is already someone called {new_name:?}"));
        }
        people.insert(new_name, Item::Table(entry));
    }
    let out = doc.to_string();
    let cfg: Config = {
        let t: toml::Table = toml::from_str(&out).map_err(|e| e.to_string())?;
        let mut merged = toml::Value::try_from(Config::default()).map_err(|e| e.to_string())?;
        crate::config::merge(&mut merged, toml::Value::Table(t));
        merged.try_into().map_err(|e| e.to_string())?
    };
    let who = rename
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(name);
    if let Some(p) = cfg.people.get(who) {
        if !p.color.is_empty() && !crate::config::is_hex_color(&p.color) {
            return Err(format!("{:?} is not a colour like #2a9d8f", p.color));
        }
        if let Some(w) = check_person(who, p).into_iter().next() {
            return Err(w);
        }
    }
    Ok(out)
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

    #[test]
    fn the_roster_knows_people_by_any_of_their_names() {
        let cfg: Config = toml::from_str(
            "[people.\"Jane Doe\"]\naliases = [\"Jane\", \"JD\"]\ngithub = \"janedoe\"\n\
             email = \"jane@example.com\"\nteam = \"Platform\"\ncapacity = \"24h\"\n\
             away = [\"2026-12-22..2027-01-02\", \"2026-12-10\"]\n\n\
             [people.\"Joe Developer\"]\nteam = \"Apps\"\n",
        )
        .unwrap();
        let me = Person {
            name: "jane".into(),
            email: "Jane@Example.com".into(),
            from: "git",
        };
        let r = Roster::new(&cfg, &me, Mailmap::parse(MAP));
        // Me, joined by address.
        assert_eq!(r.me, "Jane Doe");
        assert!(r.members.iter().find(|m| m.name == "Jane Doe").unwrap().me);
        for n in [
            "jane",
            "JD",
            "@janedoe",
            "[[Jane Doe]]",
            "[[People/Jane Doe|J]]",
            "me",
            "jane@example.com",
        ] {
            assert_eq!(r.resolve(n), "Jane Doe", "{n}");
        }
        // `.mailmap`: a commit name shown as the proper one, which is in the roster.
        assert_eq!(r.resolve("joe"), "Joe Developer");
        // Nobody's: as written.
        assert_eq!(r.resolve("  Pat  Smith "), "Pat Smith");
        assert_eq!(r.resolve(""), "");
        let jane = r.find("jd").unwrap();
        assert_eq!(jane.away.len(), 2);
        assert_eq!(jane.capacity, "24h");
        assert_eq!(r.teams(), vec!["Platform", "Apps"]);
        assert_eq!(r.team("platform").len(), 1);
        assert_eq!(r.team("").len(), 2);
        // Without Git, `me` is whoever is named.
        let r = Roster::from_config(&cfg).with_me("Joe Developer");
        assert_eq!(r.resolve("me"), "Joe Developer");
    }

    #[test]
    fn away_and_capacity_are_checked() {
        assert_eq!(
            parse_away("2027-01-02..2026-12-22"),
            Some((
                NaiveDate::from_ymd_opt(2026, 12, 22).unwrap(),
                NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()
            ))
        );
        assert_eq!(parse_away("next week"), None);
        let p = PersonConfig {
            away: vec!["soon".into()],
            capacity: "lots".into(),
            ..Default::default()
        };
        assert_eq!(check_person("X", &p).len(), 2);
    }

    #[test]
    fn people_are_written_under_their_quoted_names() {
        let start = "# My settings\n[editor]\nvim = true\n\n[people.\"Jane Doe\"]\ncolor = \"#2a9d8f\" # hers\n";
        let v = |j: serde_json::Value| j.as_object().unwrap().clone();
        let out = with_person(
            Some(start),
            "Jane Doe",
            &v(serde_json::json!({ "github": "janedoe", "aliases": "Jane, JD", "away": ["2026-12-24"] })),
            None,
            false,
        )
        .unwrap();
        assert!(
            out.starts_with("# My settings\n[editor]\nvim = true\n"),
            "{out}"
        );
        assert!(out.contains("color = \"#2a9d8f\" # hers"), "{out}");
        assert!(out.contains("aliases = [\"Jane\", \"JD\"]"), "{out}");
        let cfg: Config = toml::from_str(&out).unwrap();
        assert_eq!(cfg.people["Jane Doe"].github, "janedoe");
        assert_eq!(cfg.people["Jane Doe"].away, vec!["2026-12-24"]);
        // A new person, then a rename, then a removal.
        let out = with_person(
            Some(&out),
            "Pat Smith",
            &v(serde_json::json!({ "team": "Apps" })),
            None,
            false,
        )
        .unwrap();
        assert!(
            out.contains("[people.\"Pat Smith\"]\nteam = \"Apps\""),
            "{out}"
        );
        let out = with_person(
            Some(&out),
            "Pat Smith",
            &v(serde_json::json!({})),
            Some("Pat Q. Smith"),
            false,
        )
        .unwrap();
        let cfg: Config = toml::from_str(&out).unwrap();
        assert!(cfg.people.contains_key("Pat Q. Smith") && !cfg.people.contains_key("Pat Smith"));
        assert!(
            with_person(
                Some(&out),
                "Pat Q. Smith",
                &v(serde_json::json!({})),
                Some("Jane Doe"),
                false
            )
            .is_err()
        );
        let out = with_person(
            Some(&out),
            "Jane Doe",
            &v(serde_json::json!({})),
            None,
            true,
        )
        .unwrap();
        let cfg: Config = toml::from_str(&out).unwrap();
        assert_eq!(cfg.people.len(), 1);
        // Values that would not load are refused.
        for bad in [
            serde_json::json!({ "color": "red" }),
            serde_json::json!({ "away": ["soon"] }),
            serde_json::json!({ "capacity": "lots" }),
            serde_json::json!({ "salary": "1" }),
        ] {
            assert!(
                with_person(None, "X", &v(bad.clone()), None, false).is_err(),
                "{bad}"
            );
        }
    }
}
