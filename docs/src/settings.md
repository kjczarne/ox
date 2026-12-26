# Settings and plugins

Ctrl+, (`settings:open`) opens Settings. Every change is saved at once to `.ox/config.toml`, keeping any comments you wrote there, so you can also edit the file by hand. A value that would not load (a word where a number belongs) is refused with a message.

| Section | Has |
| --- | --- |
| Editor | Vim, line numbers, line wrapping, readable line length, tab size, autosave delay |
| Appearance | Fonts, text and heading sizes, and the colours of each theme; see [Appearance](#appearance) |
| Tasks | What moving a task later does to the tasks waiting for it, and how many levels the task editor's graph shows each way; see [Dependencies](tasks.md#dependencies) |
| Plugins | Each plugin's switch, and a link to its options |
| People | Your teammates: the names they go by, their GitHub login, team, hours a week and time away; see [Team planning](team.md#people) |
| Tags and schemas | The [tag registry](tags.md) and the loaded [schemas](schemas.md), and the problems list |
| Agents | The [agent chat](agent-chat.md): whether Ollama answers, the agent new conversations start with, each harness found or not with a **Check** button, and harnesses you add yourself (kept on this computer); the [MCP server](mcp.md)'s status, a button to register Ox with Claude Code, and the command it runs |
| Files and hotkeys | Opens `.ox/config.toml`, the hotkeys file and the vimrc; imports Obsidian hotkeys; reloads them all |
| Plugin options | One page per plugin that is on |

Esc closes Settings.

## Plugins

Plugins are optional features built into Ox. Each can be switched off, which removes its code blocks (they show as code), its commands and its tabs (they offer to switch it back on).

| Plugin | Adds | On by default |
| --- | --- | --- |
| Agent chat | A chat panel for an AI agent on a local model in Ollama; see [Agent chat](agent-chat.md) | yes |
| Banners | An image across the top of a note, from its frontmatter as Obsidian's Banners plugin writes it; see [Banners](banners.md) | yes |
| Calendar | A month calendar in the left sidebar; see [Daily notes](daily.md#the-calendar) | yes |
| Database | Tables and cards over notes' properties: Obsidian Bases' `.base` files, `base` blocks and embeds; see [Databases](database.md) | yes |
| Deadline timeline | The `timeline` block and the Deadlines tab; see [Deadline timeline](timeline.md) | yes |
| Export | Exports to Markdown, HTML and PDF; see [Exporting notes](export.md) | yes |
| Kanban | Boards in the Obsidian Kanban plugin's format, tied to the deadline timeline; see [Kanban boards](kanban.md) | yes |
| Logbook | The record bar, the Log panel, the matrix, `logbook` and `logbook-matrix` blocks and the commands for logbooks; see [Logbooks](logbook.md). A logbook's rules hold with it off | yes |
| Mermaid diagrams | Draws `mermaid` blocks as diagrams, with a theme, look and layout; see [Mermaid diagrams](views.md#mermaid-diagrams) | yes |
| Notebooks | Cell commands for Jupyter notebooks, and their settings; see [Notebooks](notebooks.md) | yes |
| 3DMD (depth) | Notes shown, exported and read by agents at a level of detail; see [Depth (3DMD)](depth.md) | yes |
| Citations | Citations from Zotero or a `.bib` file, shown formatted, with the reference on hover; see [Citations](citations.md) | yes |
| Syncthing | Syncthing's status in the status bar, scans after saves, and its conflict copies in the compare view; see [Syncing with Syncthing](syncthing.md) | no |
| Git | Commit, pull and push the vault's repository, with its changed files and conflicts in the compare view; see [Syncing with Git](git.md) | no |
| GitHub | GitHub Projects and issue searches as tasks, edited both ways, with a project board and notes tied to items; see [GitHub Projects](github.md) | no |
| Team | Assignees, estimates and hours a week: the Team tab with load, queue and triage, and lanes by person on the timeline; see [Team planning](team.md) | yes |
| Templates | Inserting templates, notes from templates and folder templates; see [Templates](daily.md#templates) | yes |
| Terminal | Terminal tabs and Claude Code beside your notes; see [Terminal](terminal.md) | yes |

A build of Ox can leave plugins out altogether; see [A lighter build](install.md#a-lighter-build). Settings lists those under **Not in this build**, and keeps their options in the vault.

A vault can also have plugins that are not built in, listed under **From this vault**. Each runs with full access once you allow it on the device; see [Plugins of your own](plugins.md).

A plugin's switch and options are a table in `.ox/config.toml`:

```toml
[plugins.timeline]
enabled = true
days_after = 14

[plugins.terminal]
enabled = false
```

Each plugin's options are listed on its page and in the [configuration reference](config.md#plugins). On a plugin's options page, the ↺ button next to a changed option puts it back to the default. An option marked *Kept on this device only* (Syncthing's address and API key, Git's token and author, GitHub's token and address, your name in logbooks) is saved outside the vault, so each device has its own.

## Appearance

Settings → Appearance sets the fonts and colours for the vault, saved under `[appearance]` in `.ox/config.toml`:

- **Interface font**, **Text font** and **Code font:** a font installed on your computer, by name (`IBM Plex Sans`), or a CSS list (`"Iowan Old Style", Georgia, serif`). A sample beside each field shows the font in use.
- **Text size:** the size of note text.
- **Heading sizes:** the size of each heading level, in em (relative to the note text: 1.6em is 1.6 times as large) or in pixels; choose the unit beside the number, and the size is converted to it. A sample shows each one, and ↺ goes back to Ox's size. Both themes use the same sizes.
- **Colours:** the background, the sidebars and status bar, the text, the accent (links, tags, selection) and each of the six heading levels, separately for the light and the dark theme. Shades for hover, borders and selection follow from the colours you pick. A colour changes on screen while you choose it and is saved when you close the picker; ↺ goes back to Ox's colour, and **Reset light colours** or **Reset dark colours** clears a whole theme.

`theme:toggle` switches between the two themes; Ox remembers which one you use.

## Editing the files directly

`config:open-config` opens `.ox/config.toml` (creating it from your current settings if it does not exist), `config:open-keymap` the [hotkeys](keys.md) and `config:open-vimrc` the vimrc. Saving them applies the change at once; if a file has a mistake, a notice says where, and the rest still loads.
