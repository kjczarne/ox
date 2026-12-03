# Open your vault

A vault is a folder of notes. Point Ox at it:

```sh
ox ~/notes
```

The first time, Ox:

1. indexes every note (well under a second for a vault of 5,000 notes),
2. builds a full-text index in `.ox/index.sqlite` in the background,
3. reads the Obsidian settings it understands (below),
4. if the vault has daily notes, creates today's note from its template and pins it on the left.

Your layout is saved in `.ox/workspace.json` as you work, and restored next time.

## What Ox takes from Obsidian

Ox reads these files and never writes to `.obsidian/`:

| Obsidian file | Used for |
| --- | --- |
| `.obsidian/daily-notes.json`, the Periodic Notes plugin's settings | Daily note folder, file name format and template |
| `.obsidian/templates.json` | Templates folder, date and time formats |
| `.obsidian/app.json` | Vim mode, line numbers, tab size, readable line length, where new notes go, where pasted images go |
| `.obsidian/hotkeys.json` | Hotkeys, until you create `.ox/keymap.toml` |
| `.obsidian.vimrc` (or the vimrc plugin's file) | Vim mappings, until you create `.ox/vimrc` |
| `.obsidian/plugins/obsidian-tasks-plugin/data.json` | Task format (Dataview or emoji), custom statuses, presets, done and cancelled dates, the global filter and global query |
| `.obsidian/plugins/obsidian-banners/data.json` | Banners' height, style, frontmatter key and drag modifier |

Settings you change in Ox go to `.ox/config.toml` and override what came from Obsidian. See [Settings and plugins](settings.md).

## What Ox writes

Ox writes only:

- notes you edit (saving an unchanged note writes nothing),
- task lines you change from a task list, a query or the timeline,
- notes whose links a rename updates,
- notes a search-and-replace changes,
- notes an agent writes through [MCP](mcp.md),
- its own files in `.ox/`.

Deleting a note moves it to the vault's `.trash/` folder.

## Using Ox and Obsidian together

Both can have the vault open at once. When Obsidian (or Git, or an agent) changes a note you have open, Ox reloads it, or merges the change with your unsaved edits; see [Changes from outside Ox](external-edits.md).

Code blocks that only Obsidian plugins understand (`dataviewjs`, `kanban` and others) show as code in Ox. Ox's own blocks (`query`, `timeline`) show as code in Obsidian.

If you sync the vault, leave `.ox/index.sqlite` out: it is a cache that Ox rebuilds.
