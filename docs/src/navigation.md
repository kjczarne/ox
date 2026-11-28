# Switcher, palette and outline

## Quick switcher

Ctrl+O (`switcher:open`) finds notes by name, path or alias as you type, with your recently opened notes first.

| Type | Finds |
| --- | --- |
| `grant` | Notes whose name, path or alias matches, letters in order |
| `proj/grant` | Matches against the path |
| `alpha#plans` | Headings named like "plans" in notes matching "alpha" |
| `#plans` | Headings everywhere |

| Keys | Opens |
| --- | --- |
| Enter | In the current pane (or beside a pinned one) |
| Ctrl+Enter | In a new tab |
| Shift+Enter | In a split |
| Alt+Enter | Creates a note with the typed name |
| Ctrl+N / Ctrl+P, ↓ / ↑ | Move through the list |

If nothing matches, Enter creates the note.

## Command palette

Ctrl+P or F1 (`palette:open`) lists every command with its ID and hotkey, the ones you used recently first. Type part of a name or an ID (`daily:`) to filter. The [command list](commands.md) has them all.

**Help: explain a command** (`help:command`) opens the palette again to pick a command, then shows what it does, its keys and its ID in a window; **Run** runs it and **Another command…** picks the next one. Plugins' commands have help too.

## Outline

The **Outline** tab in the right sidebar lists the active note's headings, follows the cursor, and filters as you type in its box. Click a heading, or select it with the arrow keys and press Enter, to jump there. `outline:focus` puts the cursor in its filter.

`outline:jump` (Ctrl+Shift+O) does the same as a switcher: type part of a heading and press Enter.
