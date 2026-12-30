//! Hotkeys: `.ox/keymap.toml`, and the importer from Obsidian's `.obsidian/hotkeys.json`.

use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// Obsidian command IDs with an Ox equivalent. Also used by the vimrc's `obcommand`.
pub const OBSIDIAN_COMMANDS: &[(&str, &str)] = &[
    ("app:open-settings", "settings:open"),
    ("app:toggle-left-sidebar", "sidebar:toggle-left"),
    ("app:toggle-right-sidebar", "sidebar:toggle-right"),
    ("app:go-back", "nav:back"),
    ("app:go-forward", "nav:forward"),
    ("app:delete-file", "file:delete"),
    ("command-palette:open", "palette:open"),
    ("switcher:open", "switcher:open"),
    ("workspace:split-horizontal", "pane:split-down"),
    ("workspace:split-vertical", "pane:split-right"),
    ("workspace:close", "tab:close"),
    ("workspace:close-others", "tab:close-others"),
    ("workspace:undo-close-pane", "tab:reopen"),
    ("workspace:new-tab", "tab:new"),
    ("workspace:next-tab", "tab:next"),
    ("workspace:previous-tab", "tab:prev"),
    ("workspace:toggle-pin", "pane:toggle-pin"),
    ("workspace:copy-path", "file:copy-path"),
    ("workspace:edit-file-title", "file:rename"),
    ("editor:focus-left", "pane:focus-left"),
    ("editor:focus-right", "pane:focus-right"),
    ("editor:focus-top", "pane:focus-up"),
    ("editor:focus-bottom", "pane:focus-down"),
    ("editor:toggle-fold", "fold:toggle"),
    ("editor:toggle-checklist-status", "editor:toggle-checkbox"),
    // The 3DMD plugin.
    ("threedmd:depth-set", "depth:set"),
    ("threedmd:depth-increase", "depth:deeper"),
    ("threedmd:depth-decrease", "depth:shallower"),
    ("threedmd:depth-reset", "depth:all"),
    ("editor:fold-all", "fold:all"),
    ("editor:unfold-all", "fold:unfold-all"),
    ("editor:insert-wikilink", "editor:insert-wikilink"),
    ("editor:follow-link", "editor:follow-link"),
    ("editor:open-link-in-new-leaf", "editor:follow-link-tab"),
    ("editor:open-link-in-new-split", "editor:follow-link-split"),
    ("editor:save-file", "file:save"),
    ("obsidian-go-to-line:go-to-line", "editor:go-to-line"),
    ("note-composer:extract-heading", "editor:extract-heading"),
    ("file-explorer:new-file", "file:new"),
    ("file-explorer:new-file-in-new-pane", "file:new"),
    ("file-explorer:reveal-active-file", "file:reveal"),
    ("file-explorer:open", "filetree:focus"),
    ("file-explorer:move-file", "file:move"),
    ("outline:open", "outline:focus"),
    ("daily-notes", "daily:today"),
    ("daily-notes:goto-prev", "daily:prev"),
    ("daily-notes:goto-next", "daily:next"),
    ("periodic-notes:open-daily-note", "daily:today"),
    ("periodic-notes:prev-daily-note", "daily:prev"),
    ("periodic-notes:next-daily-note", "daily:next"),
    ("insert-template", "template:insert"),
    ("templater-obsidian:insert-templater", "template:insert"),
    ("theme:use-light", "theme:light"),
    ("theme:use-dark", "theme:dark"),
    ("theme:toggle-light-dark", "theme:toggle"),
    ("open-with-default-app:open", "file:open-external"),
    ("markdown:toggle-preview", "view:toggle-reading"),
    ("editor:toggle-source", "view:toggle-source"),
    ("global-search:open", "search:open"),
    ("omnisearch:show-modal", "search:open"),
    ("graph:open", "graph:focus"),
    ("graph:open-local", "graph:focus"),
    ("backlink:open", "backlinks:focus"),
    ("backlink:open-backlinks", "backlinks:focus"),
    ("tag-pane:open", "tags:focus"),
    ("workspaces:open-modal", "workspace:load"),
    ("workspaces:save-and-load", "workspace:load"),
    ("workspaces:save", "workspace:save"),
];

pub fn obsidian_to_ox(id: &str) -> Option<&'static str> {
    OBSIDIAN_COMMANDS
        .iter()
        .find(|(o, _)| *o == id)
        .map(|(_, x)| *x)
}

#[derive(Serialize, Debug, Default)]
pub struct Keymap {
    /// "ox" (.ox/keymap.toml), "obsidian" (imported on the fly) or "none".
    pub source: &'static str,
    pub bindings: BTreeMap<String, Vec<String>>,
    pub errors: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Import {
    pub bindings: BTreeMap<String, Vec<String>>,
    /// Obsidian commands that had hotkeys but no Ox equivalent, with their chords.
    pub skipped: Vec<(String, Vec<String>)>,
}

fn obsidian_chord(hk: &Value) -> Option<String> {
    let key = hk.get("key")?.as_str()?;
    let mods: Vec<&str> = hk
        .get("modifiers")
        .and_then(Value::as_array)
        .map(|m| m.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut out: Vec<&str> = ["Mod", "Ctrl", "Alt", "Shift", "Meta"]
        .into_iter()
        .filter(|m| mods.contains(m))
        .collect();
    out.push(key);
    Some(out.join("+"))
}

pub fn import_obsidian(json: &str) -> Result<Import, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("hotkeys.json: {e}"))?;
    let obj = v.as_object().ok_or("hotkeys.json: expected an object")?;
    let mut imp = Import::default();
    for (id, hks) in obj {
        let chords: Vec<String> = hks
            .as_array()
            .map(|a| a.iter().filter_map(obsidian_chord).collect())
            .unwrap_or_default();
        if chords.is_empty() {
            continue;
        }
        match obsidian_to_ox(id) {
            Some(ox) => {
                let entry = imp.bindings.entry(ox.to_string()).or_default();
                for c in chords {
                    if !entry.contains(&c) {
                        entry.push(c);
                    }
                }
            }
            None => imp.skipped.push((id.clone(), chords)),
        }
    }
    Ok(imp)
}

fn quote(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

pub fn keymap_toml(
    bindings: &BTreeMap<String, Vec<String>>,
    skipped: &[(String, Vec<String>)],
    header: &str,
) -> String {
    let mut out = String::from(
        "# Ox keymap: command ID = chord or list of chords.\n\
         # Modifiers: Mod (Ctrl on Linux and Windows, Cmd on macOS), Ctrl, Alt, Shift, Meta.\n\
         # A sequence is chords separated by spaces (\"Mod+K Mod+S\"). An empty list removes a default.\n\
         # Every command and its ID is listed in the command palette (palette:open).\n",
    );
    if !header.is_empty() {
        out.push_str(&format!("# {header}\n"));
    }
    out.push_str("\n[bindings]\n");
    for (id, chords) in bindings {
        let list: Vec<String> = chords.iter().map(|c| quote(c)).collect();
        out.push_str(&format!("{} = [{}]\n", quote(id), list.join(", ")));
    }
    if !skipped.is_empty() {
        out.push_str("\n# Obsidian hotkeys with no Ox command yet:\n");
        for (id, chords) in skipped {
            out.push_str(&format!("#   {id} = {}\n", chords.join(", ")));
        }
    }
    out
}

pub fn parse_keymap(text: &str) -> Keymap {
    let mut km = Keymap {
        source: "ox",
        ..Default::default()
    };
    let table: toml::Table = match toml::from_str(text) {
        Ok(t) => t,
        Err(e) => {
            km.errors.push(format!(".ox/keymap.toml: {e}"));
            return km;
        }
    };
    let add = |id: &str, v: &toml::Value, km: &mut Keymap| match v {
        toml::Value::String(s) => {
            km.bindings.insert(id.to_string(), vec![s.clone()]);
        }
        toml::Value::Array(a) => {
            let mut chords = Vec::new();
            for item in a {
                match item.as_str() {
                    Some(s) => chords.push(s.to_string()),
                    None => km
                        .errors
                        .push(format!(".ox/keymap.toml: {id}: chords must be strings")),
                }
            }
            km.bindings.insert(id.to_string(), chords);
        }
        _ => km.errors.push(format!(
            ".ox/keymap.toml: {id}: expected a string or a list of strings"
        )),
    };
    for (k, v) in &table {
        if k == "bindings" {
            if let Some(t) = v.as_table() {
                for (id, v) in t {
                    add(id, v, &mut km);
                }
            }
        } else {
            add(k, v, &mut km);
        }
    }
    km
}

/// The effective user keymap: `.ox/keymap.toml`, else Obsidian's hotkeys imported in memory.
pub fn load(root: &Path) -> Keymap {
    if let Ok(text) = std::fs::read_to_string(root.join(".ox/keymap.toml")) {
        return parse_keymap(&text);
    }
    if let Ok(json) = std::fs::read_to_string(root.join(".obsidian/hotkeys.json")) {
        return match import_obsidian(&json) {
            Ok(imp) => Keymap {
                source: "obsidian",
                bindings: imp.bindings,
                errors: vec![],
            },
            Err(e) => Keymap {
                source: "obsidian",
                errors: vec![e],
                ..Default::default()
            },
        };
    }
    Keymap {
        source: "none",
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOTKEYS: &str = r#"{
        "daily-notes:goto-prev": [{"modifiers": ["Alt", "Ctrl"], "key": "S"}],
        "periodic-notes:prev-daily-note": [{"modifiers": ["Ctrl", "Alt"], "key": "S"}],
        "editor:focus-left": [{"modifiers": ["Ctrl", "Mod"], "key": "ArrowLeft"}, {"modifiers": ["Alt"], "key": "H"}],
        "excalidraw:open": [{"modifiers": ["Alt"], "key": "G"}],
        "editor:delete-paragraph": [],
        "workspace:undo-close-pane": [{"modifiers": ["Mod", "Shift"], "key": "T"}],
        "command-palette:open": [{"modifiers": ["Mod"], "key": "P"}, {"modifiers": [], "key": "F1"}]
    }"#;

    #[test]
    fn imports_and_roundtrips() {
        let imp = import_obsidian(HOTKEYS).unwrap();
        assert_eq!(imp.bindings["daily:prev"], vec!["Ctrl+Alt+S"]);
        assert_eq!(
            imp.bindings["pane:focus-left"],
            vec!["Mod+Ctrl+ArrowLeft", "Alt+H"]
        );
        assert_eq!(imp.bindings["palette:open"], vec!["Mod+P", "F1"]);
        assert_eq!(imp.bindings["tab:reopen"], vec!["Mod+Shift+T"]);
        assert_eq!(
            imp.skipped,
            vec![("excalidraw:open".to_string(), vec!["Alt+G".to_string()])]
        );
        let text = keymap_toml(&imp.bindings, &imp.skipped, "Imported from Obsidian");
        let km = parse_keymap(&text);
        assert!(km.errors.is_empty(), "{:?}", km.errors);
        assert_eq!(km.bindings, imp.bindings);
        assert!(text.contains("#   excalidraw:open = Alt+G"));
    }

    #[test]
    fn keymap_errors() {
        let km = parse_keymap("[bindings]\n\"a:b\" = 3\n\"c:d\" = \"Mod+X\"\n\"e:f\" = []\n");
        assert_eq!(km.errors.len(), 1);
        assert_eq!(km.bindings["c:d"], vec!["Mod+X"]);
        assert!(km.bindings["e:f"].is_empty());
        assert_eq!(parse_keymap("[bindings").errors.len(), 1);
    }
}
