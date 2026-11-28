# The window

```text
┌ Files │ Search ▣┐┌ ‹ › pinned pane ────┐┌ ‹ › main pane ───────┐┌ Outline │ Backlinks │ Tags │ Agent ▣┐
│ file tree       ││ today's daily note   ││ the note you work on ││ panels about the active note       │
│                 ││                      ││                      ││                                    │
├ Calendar ───────┤│                      ││                      │├ Graph ─────────────────────────────┤
│ November 2026   ││                      ││                      ││ (a second section, if you add one) │
└─────────────────┘└──────────────────────┘└──────────────────────┘└────────────────────────────────────┘
 ▣ NORMAL                                  ● 1 ▲ 2   Projects/Grant.md   saved   12:4   830 words   notes ▣
```

- **Left sidebar:** the file tree and search, with the [calendar](daily.md#the-calendar) below them.
- **Panes:** one or more panes, side by side or stacked, each with tabs. The ‹ and › buttons at the left of each tab bar go back and forward through the notes that tab has shown. A pinned pane keeps its note while you navigate elsewhere; see [Panes, tabs and workspaces](panes.md).
- **Right sidebar:** the outline, backlinks, local graph and tag tree for the active note, and the [agent chat](agent-chat.md).
- **Status bar:** the Vim mode, keys of a chord you have started, problems in the note (click to list them), the path, whether it is saved, the cursor position and the word count.

The ▣ buttons hide and show the sidebars: the one at the right end of each sidebar's tab row, and the ones at either end of the status bar (which also bring a hidden sidebar back). Each sidebar is a set of panels you can rearrange by dragging their tabs; see [Sidebars](panes.md#sidebars).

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
| Alt+← / Alt+→ | Back and forward in the tab's history (⌘[ and ⌘] on a Mac) |

If your vault came from Obsidian, your Obsidian hotkeys apply as well. The [command list](commands.md) shows every command and its default keys.

## Themes

`theme:toggle` switches between light and dark. Ox starts with your system's choice and remembers what you pick. Fonts and each theme's colours are in [Settings → Appearance](settings.md#appearance).
