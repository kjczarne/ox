# Ox

Ox is a keyboard-first editor for a folder of Markdown and HTML notes. It opens an existing Obsidian vault in place, with no import step, and keeps working with the same files, so Obsidian and Ox can be used side by side while you switch.

What it does:

- **Writing:** CodeMirror with full Vim mode and your vimrc, live preview, wikilinks with completion, and renames that update links across the vault.
- **HTML as a note format:** `.html` files and HTML blocks inside Markdown render in sandboxed frames, so agent-written reports sit next to your notes without slowing the editor.
- **Finding things:** a quick switcher, a command palette with a hotkey for every command, an outline, full-text search, backlinks, a local graph and a tag tree.
- **Daily work:** daily notes and templates, tasks in the Obsidian Tasks format with a compatible `tasks` block, a Dataview-like `query` block, and a deadline timeline.
- **Structure:** a tag registry and frontmatter schemas, with completion and inline problems.
- **Agents:** an MCP server, so Claude Code can read your notes and see what you have open, and a terminal to run Claude Code beside your notes.

Ox keeps its own settings in a `.ox/` folder in the vault. It reads a few Obsidian settings (daily notes, templates, hotkeys, the Tasks plugin's format) and never writes to `.obsidian/`.

## How to read this guide

[Install and run](install.md) and [Open your vault](vault.md) get you started. The rest is organised by what you are doing; [Commands](commands.md), [Command line](cli.md) and the [Configuration reference](config.md) list everything in one place.

Keys are written for Linux and Windows. `Mod` means Ctrl there and Cmd on macOS.
