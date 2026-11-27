# The window

```text
┌ Files │ Search ┐┌ pinned pane ─────────┐┌ main pane ───────────┐┌ Outline │ Backlinks │ Graph │ Tags ┐
│ file tree      ││ today's daily note   ││ the note you work on ││ panes about the active note       │
│ or search      ││                      ││                      ││                                   │
└────────────────┘└──────────────────────┘└──────────────────────┘└───────────────────────────────────┘
 NORMAL                                   ● 1 ▲ 2   Projects/Grant.md   saved   12:4   830 words   notes
```

- **Left sidebar:** the file tree, or search. `sidebar:toggle-left` hides it.
- **Panes:** one or more panes, side by side or stacked, each with tabs. A pinned pane keeps its note while you navigate elsewhere; see [Panes, tabs and workspaces](panes.md).
- **Right sidebar:** the outline, backlinks, local graph and tag tree for the active note. `sidebar:toggle-right` hides it.
- **Status bar:** the Vim mode, keys of a chord you have started, problems in the note (click to list them), the path, whether it is saved, the cursor position and the word count.

Notices appear in the bottom right. Some have a button, such as **Undo** after a task change. Click a notice to dismiss it.

## Getting around by keyboard

| Keys | Does |
| --- | --- |
| Ctrl+P or F1 | Command palette: every command, with its hotkey |
| Ctrl+O | Quick switcher: open a note |
| Ctrl+, | Settings |
| Ctrl+Shift+F | Search |
| Ctrl+Shift+E | File tree |
| Ctrl+Shift+O | Jump to a heading in this note |
| Ctrl+E | Live preview ↔ Markdown source |

If your vault came from Obsidian, your Obsidian hotkeys apply as well. The [command list](commands.md) shows every command and its default keys.

## Themes

`theme:toggle` switches between light and dark. Ox starts with your system's choice and remembers what you pick.
