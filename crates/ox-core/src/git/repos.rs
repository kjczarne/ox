//! The repositories the Git plugin syncs: folders of the vault, listed in the vault root's
//! `.ox/config.toml` (`[[plugins.git.repos]]`). With no list, the vault's root is the one
//! repository, as before there were lists. Each folder may be the top of its own repository or a
//! folder inside a bigger one (Ox then commits only that folder's files), and may set its own
//! commit message, automatic sync and backend; what it does not set comes from `[plugins.git]`.
//! Its HTTPS user name, token and author stay on the device (`[plugins.git.device."<folder>"]`
//! in the device's own settings file), falling back to the plugin's.
//!
//! Only the vault root's `.ox` is read: a `.ox` folder inside a repository's folder (someone
//! opened that repository as a vault of its own) is one of that repository's files.

use super::{Auto, Settings};
use crate::config::Config;
use serde::Serialize;
use serde_json::{Value, json};
use std::path::Path;

/// The keys a repository may set for itself in the vault (`[[plugins.git.repos]]`).
pub const REPO_KEYS: &[&str] = &[
    "name",
    "commit_message",
    "backend",
    "auto_sync",
    "sync_on_start",
    "sync_when_hidden",
];

/// The keys a repository may set for itself on the device (`[plugins.git.device."<folder>"]`).
pub const DEVICE_REPO_KEYS: &[&str] = &["username", "token", "author_name", "author_email"];

/// One repository the plugin syncs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Repo {
    /// Its folder in the vault: "" for the root, else `Group/Shared` (no slashes at the ends).
    pub folder: String,
    /// Its name in the panel: its own, else the folder's last part (the vault's for the root).
    pub name: String,
    /// In `[[plugins.git.repos]]` (false: the vault's root, with no list).
    pub listed: bool,
    /// Automatic sync, its own or the plugin's.
    pub auto: Auto,
    /// The plugin's settings with this repository's own over them.
    #[serde(skip)]
    pub settings: Settings,
}

impl Repo {
    /// A path in this repository's folder, as a vault path.
    pub fn vault_path(&self, rel: &str) -> String {
        if self.folder.is_empty() {
            rel.to_string()
        } else {
            format!("{}/{rel}", self.folder)
        }
    }

    /// A vault path as a path in this repository's folder (None: not in it).
    pub fn rel_path<'a>(&self, path: &'a str) -> Option<&'a str> {
        if self.folder.is_empty() {
            return Some(path);
        }
        path.strip_prefix(self.folder.as_str())?.strip_prefix('/')
    }

    /// Whether a vault path (a file or a folder) is in this repository's folder.
    pub fn holds(&self, path: &str) -> bool {
        self.folder.is_empty() || path == self.folder || self.rel_path(path).is_some()
    }
}

/// A folder as the list keeps it: no slashes at the ends, no `.` or `..`, nothing hidden.
/// None: not a folder of the vault.
pub fn norm_folder(f: &str) -> Option<String> {
    let f = f.trim().trim_matches('/');
    if f.is_empty() {
        return Some(String::new());
    }
    if f.contains('\\')
        || f.split('/')
            .any(|s| s.is_empty() || s == "." || s == ".." || s.starts_with('.'))
    {
        return None;
    }
    Some(f.to_string())
}

fn folder_name(folder: &str, vault_name: &str) -> String {
    match folder.rsplit('/').next() {
        Some(n) if !n.is_empty() => n.to_string(),
        _ => vault_name.to_string(),
    }
}

/// A repository's own value for a key, else the plugin's.
fn own<'a>(entry: Option<&'a Value>, plugin: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    let set = |v: Option<&'a Value>| {
        v.and_then(|t| t.get(key))
            .filter(|x| !x.is_null() && x.as_str().is_none_or(|s| !s.trim().is_empty()))
    };
    set(entry).or_else(|| set(plugin))
}

fn auto_of(entry: Option<&Value>, plugin: Option<&Value>) -> Auto {
    let flag = |k: &str| {
        own(entry, plugin, k)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    Auto {
        every: own(entry, plugin, "auto_sync")
            .and_then(Value::as_f64)
            .map(|m| m.clamp(0.0, 1440.0) as u32)
            .unwrap_or(0),
        on_start: flag("sync_on_start"),
        when_hidden: flag("sync_when_hidden"),
    }
}

/// The repositories the plugin syncs, in the list's order.
pub fn list(cfg: &Config, vault_name: &str) -> Vec<Repo> {
    let plugin = cfg.plugins.get("git");
    let base = super::settings(cfg);
    let device = plugin.and_then(|t| t.get("device"));
    let make = |folder: String, entry: Option<&Value>, listed: bool| {
        let mut s = base.clone();
        let text = |k: &str| {
            own(entry, None, k)
                .and_then(Value::as_str)
                .map(|x| x.trim().to_string())
        };
        if let Some(m) = text("commit_message") {
            s.message = m;
        }
        if let Some(b) =
            text("backend").filter(|b| matches!(b.as_str(), "auto" | "git" | "library"))
        {
            s.backend = b;
        }
        let mine = device.and_then(|d| d.get(&folder));
        let dev = |k: &str| {
            mine.and_then(|m| m.get(k))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
        };
        if let Some(x) = dev("username") {
            s.username = x;
        }
        if let Some(x) = dev("token") {
            s.token = x;
        }
        if let Some(x) = dev("author_name") {
            s.author_name = x;
        }
        if let Some(x) = dev("author_email") {
            s.author_email = x;
        }
        Repo {
            name: text("name").unwrap_or_else(|| folder_name(&folder, vault_name)),
            auto: auto_of(entry, plugin),
            folder,
            listed,
            settings: s,
        }
    };
    match plugin.and_then(|t| t.get("repos")) {
        Some(Value::Array(entries)) => {
            let mut out: Vec<Repo> = vec![];
            for e in entries {
                let Some(folder) = e
                    .get("folder")
                    .and_then(Value::as_str)
                    .and_then(norm_folder)
                else {
                    continue;
                };
                if out.iter().any(|r| r.folder == folder) {
                    continue;
                }
                out.push(make(folder, Some(e), true));
            }
            out
        }
        _ => vec![make(String::new(), None, false)],
    }
}

/// What the vault's settings say for one repository alone, and what the device keeps for it
/// (secrets only as whether they are set), for its options.
pub fn own_settings(cfg: &Config, folder: &str) -> Value {
    let plugin = cfg.plugins.get("git");
    let entry = plugin
        .and_then(|t| t.get("repos"))
        .and_then(Value::as_array)
        .and_then(|a| {
            a.iter().find(|e| {
                e.get("folder")
                    .and_then(Value::as_str)
                    .and_then(norm_folder)
                    .as_deref()
                    == Some(folder)
            })
        });
    let mut vault = serde_json::Map::new();
    for k in REPO_KEYS {
        if let Some(v) = entry.and_then(|e| e.get(*k)) {
            vault.insert(k.to_string(), v.clone());
        }
    }
    let mine = plugin
        .and_then(|t| t.get("device"))
        .and_then(|d| d.get(folder));
    let mut device = serde_json::Map::new();
    for k in DEVICE_REPO_KEYS {
        if let Some(v) = mine.and_then(|m| m.get(*k)).and_then(Value::as_str) {
            device.insert(
                k.to_string(),
                if *k == "token" {
                    json!(!v.is_empty())
                } else {
                    json!(v)
                },
            );
        }
    }
    json!({ "vault": vault, "device": device })
}

/// Folders of the vault that hold a repository's `.git` (a folder, or a file as in a worktree
/// or submodule), and "" when the vault's root is in a repository. Hidden folders are skipped.
pub fn candidates(root: &Path) -> Vec<String> {
    let mut out = vec![];
    if root.ancestors().any(|d| d.join(".git").exists()) {
        out.push(String::new());
    }
    let walk = walkdir::WalkDir::new(root)
        .min_depth(1)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !e.file_name().to_string_lossy().starts_with('.'));
    for e in walk.flatten() {
        if e.file_type().is_dir() && e.path().join(".git").exists() {
            let rel = e.path().strip_prefix(root).unwrap_or(e.path());
            let rel: Vec<String> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect();
            out.push(rel.join("/"));
        }
    }
    out
}

/// The vault's `.ox/config.toml` with one repository added, changed or taken off the list.
/// `values` are its own settings (`REPO_KEYS`; null removes one). When the list is made, a
/// vault whose root is in a repository keeps it: the root goes first, so adding a folder never
/// stops the root from syncing. Taking the last one off leaves an empty list (`repos = []`), so
/// the root does not come back on its own.
pub fn with_repo(
    current: Option<&str>,
    folder: &str,
    values: &serde_json::Map<String, Value>,
    remove: bool,
    root_in_repo: bool,
) -> Result<String, String> {
    use toml_edit::{ArrayOfTables, DocumentMut, Item, Table};
    for k in values.keys() {
        if !REPO_KEYS.contains(&k.as_str()) {
            return Err(format!("{k} is not a setting a repository can have"));
        }
    }
    let folder = norm_folder(folder).ok_or_else(|| format!("{folder:?} is not a folder"))?;
    let folder = folder.as_str();
    let text = current.unwrap_or("").to_string();
    let mut doc: DocumentMut = text.parse().map_err(|e| format!(".ox/config.toml: {e}"))?;
    let plugins = doc
        .entry("plugins")
        .or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        })
        .as_table_mut()
        .ok_or("plugins is not a table in .ox/config.toml")?;
    let git = plugins
        .entry("git")
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_mut()
        .ok_or("plugins.git is not a table in .ox/config.toml")?;
    let had_list = git.contains_key("repos");
    let mut list = match git.remove("repos") {
        Some(Item::ArrayOfTables(a)) => a,
        Some(Item::Value(toml_edit::Value::Array(a))) if a.is_empty() => ArrayOfTables::new(),
        Some(Item::Value(toml_edit::Value::Array(a))) => {
            // Written inline by hand: as tables from now on.
            let mut out = ArrayOfTables::new();
            for v in a.iter() {
                if let Some(t) = v.as_inline_table() {
                    out.push(t.clone().into_table());
                }
            }
            out
        }
        None => ArrayOfTables::new(),
        Some(_) => return Err("plugins.git.repos is not a list in .ox/config.toml".into()),
    };
    let matches = |t: &Table| {
        t.get("folder")
            .and_then(|i| i.as_str())
            .and_then(norm_folder)
            .as_deref()
            == Some(folder)
    };
    if !had_list && root_in_repo && !folder.is_empty() && !remove {
        let mut t = Table::new();
        t.insert("folder", toml_edit::value(""));
        list.push(t);
    }
    if remove {
        list.retain(|t| !matches(t));
    } else {
        let found = list.iter().position(matches);
        let at = match found {
            Some(i) => i,
            None => {
                let mut t = Table::new();
                t.insert("folder", toml_edit::value(folder));
                list.push(t);
                list.len() - 1
            }
        };
        let t = list.get_mut(at).expect("found or added");
        // In a fixed order (the name first), whatever order they came in.
        for (k, v) in REPO_KEYS
            .iter()
            .filter_map(|k| values.get(*k).map(|v| (*k, v)))
        {
            match v {
                Value::Null => {
                    t.remove(k);
                }
                Value::String(s) if s.trim().is_empty() => {
                    t.remove(k);
                }
                Value::String(s) => {
                    t.insert(k, toml_edit::value(s.as_str()));
                }
                Value::Bool(b) => {
                    t.insert(k, toml_edit::value(*b));
                }
                Value::Number(n) => match n.as_i64() {
                    Some(i) => {
                        t.insert(k, toml_edit::value(i));
                    }
                    None => {
                        t.insert(k, toml_edit::value(n.as_f64().unwrap_or(0.0)));
                    }
                },
                _ => return Err(format!("{k}: unsupported value {v}")),
            }
        }
    }
    if list.is_empty() {
        git.insert("repos", toml_edit::value(toml_edit::Array::new()));
    } else {
        git.insert("repos", Item::ArrayOfTables(list));
    }
    let out = doc.to_string();
    toml::from_str::<toml::Table>(&out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// This device's settings file with one repository's own user name, token and author set
/// (an empty or null value removes it, so the plugin's applies).
pub fn with_device(
    current: Option<&str>,
    folder: &str,
    values: &serde_json::Map<String, Value>,
) -> Result<String, String> {
    use toml_edit::{DocumentMut, Item, Table};
    for k in values.keys() {
        if !DEVICE_REPO_KEYS.contains(&k.as_str()) {
            return Err(format!("{k} is not a device setting a repository can have"));
        }
    }
    let mut doc: DocumentMut = current
        .unwrap_or("")
        .parse()
        .map_err(|e| format!("this device's settings: {e}"))?;
    let mut t: &mut Table = doc.as_table_mut();
    for name in ["plugins", "git", "device"] {
        t = t
            .entry(name)
            .or_insert_with(|| {
                let mut nt = Table::new();
                nt.set_implicit(true);
                Item::Table(nt)
            })
            .as_table_mut()
            .ok_or_else(|| format!("{name} is not a table in this device's settings"))?;
    }
    let mine = t
        .entry(folder)
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_mut()
        .ok_or("the repository's device settings are not a table")?;
    for (k, v) in values {
        match v.as_str().map(str::trim) {
            Some(s) if !s.is_empty() => {
                mine.insert(k, toml_edit::value(s));
            }
            _ => {
                mine.remove(k);
            }
        }
    }
    if mine.is_empty() {
        t.remove(folder);
    }
    let out = doc.to_string();
    toml::from_str::<toml::Table>(&out).map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(text: &str) -> Config {
        let t: toml::Value = toml::from_str(text).unwrap();
        let mut c = Config::default();
        let mut merged = toml::Value::try_from(&c).unwrap();
        crate::config::merge(&mut merged, t);
        c = merged.try_into().unwrap();
        c
    }

    #[test]
    fn with_no_list_the_root_is_the_one_repository() {
        let c = cfg("[plugins.git]\nenabled = true\ncommit_message = \"m\"\nauto_sync = 5\n");
        let r = list(&c, "vault");
        assert_eq!(r.len(), 1);
        assert_eq!(
            (r[0].folder.as_str(), r[0].name.as_str(), r[0].listed),
            ("", "vault", false)
        );
        assert_eq!(r[0].settings.message, "m");
        assert_eq!(r[0].auto.every, 5);
    }

    #[test]
    fn listed_folders_with_their_own_settings_over_the_plugins() {
        let c = cfg(r#"
[plugins.git]
enabled = true
commit_message = "plugin's"
sync_on_start = true
token = "ignored here, kept on the device"

[[plugins.git.repos]]
folder = "/Group/Shared/"
name = "Team"
commit_message = "team: {{date}}"
auto_sync = 15

[[plugins.git.repos]]
folder = "Daily"
sync_on_start = false

[[plugins.git.repos]]
folder = "../outside"

[[plugins.git.repos]]
folder = "Daily"
name = "again"

[plugins.git.device."Group/Shared"]
token = "team-token"
"#);
        let r = list(&c, "vault");
        let folders: Vec<&str> = r.iter().map(|r| r.folder.as_str()).collect();
        assert_eq!(
            folders,
            ["Group/Shared", "Daily"],
            "bad and repeated folders are dropped"
        );
        assert_eq!(r[0].name, "Team");
        assert_eq!(r[0].settings.message, "team: {{date}}");
        assert_eq!(
            (r[0].auto.every, r[0].auto.on_start),
            (15, true),
            "what a repository does not set comes from the plugin"
        );
        assert_eq!(r[0].settings.token, "team-token");
        assert_eq!(r[1].name, "Daily");
        assert_eq!(r[1].settings.message, "plugin's");
        assert!(!r[1].auto.on_start);
        let own = own_settings(&c, "Group/Shared");
        assert_eq!(own["vault"]["name"], "Team");
        assert_eq!(own["device"]["token"], true, "secrets only as set or not");
    }

    #[test]
    fn an_empty_list_syncs_nothing() {
        let c = cfg("[plugins.git]\nenabled = true\nrepos = []\n");
        assert!(list(&c, "v").is_empty());
    }

    #[test]
    fn folders_are_normalised_and_hidden_ones_refused() {
        assert_eq!(norm_folder(" /a/b/ ").as_deref(), Some("a/b"));
        assert_eq!(norm_folder("").as_deref(), Some(""));
        for bad in ["a/../b", ".git", "a/.ox", "a//b", "a\\b", "./a"] {
            assert_eq!(norm_folder(bad), None, "{bad}");
        }
    }

    #[test]
    fn paths_in_and_out_of_a_repository() {
        let c = cfg("[[plugins.git.repos]]\nfolder = \"My Projects\"\n");
        let r = &list(&c, "v")[0];
        assert_eq!(r.vault_path("a.md"), "My Projects/a.md");
        assert_eq!(r.rel_path("My Projects/x/a.md"), Some("x/a.md"));
        assert_eq!(r.rel_path("My Projects2/a.md"), None);
        assert!(r.holds("My Projects") && !r.holds("My"));
    }

    #[test]
    fn adding_changing_and_removing_keeps_the_rest_of_the_file() {
        let start =
            "# My settings\n\n[plugins.git]\nenabled = true # on\n\n[appearance]\ntext_size = 14\n";
        let mut values = serde_json::Map::new();
        values.insert("name".into(), json!("Team"));
        values.insert("auto_sync".into(), json!(15));
        let one = with_repo(Some(start), "Group/Shared", &values, false, false).unwrap();
        assert!(one.starts_with("# My settings\n"), "{one}");
        assert!(one.contains("enabled = true # on"), "{one}");
        assert!(one.contains("[appearance]\ntext_size = 14"), "{one}");
        assert!(
            one.contains("[[plugins.git.repos]]\nfolder = \"Group/Shared\"\nname = \"Team\"\nauto_sync = 15\n"),
            "{one}"
        );
        assert!(
            !one.contains("folder = \"\""),
            "the root was not in a repository"
        );
        // A change, and a key taken away.
        let mut change = serde_json::Map::new();
        change.insert("auto_sync".into(), Value::Null);
        change.insert("commit_message".into(), json!("team {{date}}"));
        let two = with_repo(Some(&one), "Group/Shared/", &change, false, false).unwrap();
        assert!(!two.contains("auto_sync"), "{two}");
        assert!(two.contains("commit_message = \"team {{date}}\""), "{two}");
        assert_eq!(two.matches("[[plugins.git.repos]]").count(), 1);
        // Off the list: an empty list stays, so the root does not come back.
        let three = with_repo(
            Some(&two),
            "Group/Shared",
            &serde_json::Map::new(),
            true,
            false,
        )
        .unwrap();
        assert!(three.contains("repos = []"), "{three}");
        assert!(list(&cfg(&three), "v").is_empty());
        assert!(three.contains("[appearance]\ntext_size = 14"), "{three}");
        // Not a repository's setting.
        let mut bad = serde_json::Map::new();
        bad.insert("token".into(), json!("x"));
        assert!(with_repo(Some(start), "a", &bad, false, false).is_err());
    }

    #[test]
    fn making_the_list_keeps_a_root_in_a_repository() {
        let out = with_repo(None, "Shared", &serde_json::Map::new(), false, true).unwrap();
        let r = list(&cfg(&out), "v");
        let folders: Vec<&str> = r.iter().map(|r| r.folder.as_str()).collect();
        assert_eq!(folders, ["", "Shared"]);
        // Once there is a list, it is what it says.
        let out = with_repo(Some(&out), "", &serde_json::Map::new(), true, true).unwrap();
        let out = with_repo(Some(&out), "Other", &serde_json::Map::new(), false, true).unwrap();
        let folders: Vec<String> = list(&cfg(&out), "v")
            .into_iter()
            .map(|r| r.folder)
            .collect();
        assert_eq!(folders, ["Shared", "Other"]);
    }

    #[test]
    fn device_settings_per_repository() {
        let mut values = serde_json::Map::new();
        values.insert("token".into(), json!("t1"));
        values.insert("username".into(), json!("me"));
        let start = "# This computer\n[plugins.git]\ntoken = \"plugin-wide\"\n";
        let one = with_device(Some(start), "My Projects", &values).unwrap();
        assert!(one.contains("token = \"plugin-wide\""), "{one}");
        assert!(
            one.contains("[plugins.git.device.\"My Projects\"]"),
            "{one}"
        );
        let mut clear = serde_json::Map::new();
        clear.insert("token".into(), json!(""));
        clear.insert("username".into(), Value::Null);
        let two = with_device(Some(&one), "My Projects", &clear).unwrap();
        assert!(!two.contains("My Projects"), "{two}");
        assert!(two.starts_with("# This computer\n"));
    }
}
