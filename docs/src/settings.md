# Settings and plugins

Ctrl+, (`settings:open`) opens Settings. Every change is saved at once to `.ox/config.toml`, keeping any comments you wrote there, so you can also edit the file by hand. A value that would not load (a word where a number belongs) is refused with a message.

| Section | Has |
| --- | --- |
| Editor | Vim, line numbers, line wrapping, readable line length, tab size, autosave delay |
| Plugins | Each plugin's switch, and a link to its options |
| Tags and schemas | The [tag registry](tags.md) and the loaded [schemas](schemas.md), and the problems list |
| Claude Code | The [MCP server](mcp.md)'s status, a button to register Ox with Claude Code, and the command it runs |
| Files and hotkeys | Opens `.ox/config.toml`, the hotkeys file and the vimrc; imports Obsidian hotkeys; reloads them all |
| Plugin options | One page per plugin that is on |

Esc closes Settings.

## Plugins

Plugins are optional features built into Ox. Each can be switched off, which removes its code blocks (they show as code), its commands and its tabs (they offer to switch it back on).

| Plugin | Adds | On by default |
| --- | --- | --- |
| Deadline timeline | The `timeline` block and the Deadlines tab; see [Deadline timeline](timeline.md) | yes |
| Terminal | Terminal tabs and Claude Code beside your notes; see [Terminal](terminal.md) | yes |

A plugin's switch and options are a table in `.ox/config.toml`:

```toml
[plugins.timeline]
enabled = true
days_after = 14

[plugins.terminal]
enabled = false
```

Each plugin's options are listed on its page and in the [configuration reference](config.md#plugins). On a plugin's options page, the ↺ button next to a changed option puts it back to the default.

## Editing the files directly

`config:open-config` opens `.ox/config.toml` (creating it from your current settings if it does not exist), `config:open-keymap` the [hotkeys](keys.md) and `config:open-vimrc` the vimrc. Saving them applies the change at once; if a file has a mistake, a notice says where, and the rest still loads.
