# Commands

Every command can be run from the palette (Ctrl+P), bound to keys in `.ox/keymap.toml`, mapped in the vimrc with `exmap`, or run with `:ox command:id`. The keys shown are Ox's defaults; your imported Obsidian hotkeys add to them.

## Finding and opening

| ID | Command | Keys |
| --- | --- | --- |
| `palette:open` | Open command palette | Ctrl+P, F1 |
| `switcher:open` | Quick switcher: open a note | Ctrl+O |
| `outline:jump` | Jump to heading in this note | Ctrl+Shift+O |
| `search:open` | Search in all notes (with the selected text) | Ctrl+Shift+F |
| `filetree:focus` | Focus file tree | Ctrl+Shift+E |
| `outline:focus` | Focus outline | |
| `backlinks:focus`, `graph:focus`, `tags:focus` | Show backlinks, local graph, tags | |
| `sidebar:toggle-left`, `sidebar:toggle-right` | Toggle the sidebars | |
| `nav:back`, `nav:forward` | Back and forward in the tab's history | Ctrl+Alt+←, Ctrl+Alt+→ |

## Notes and files

| ID | Command | Keys |
| --- | --- | --- |
| `file:new` | New note (next to the current one, by default) | Ctrl+N |
| `file:new-folder` | New folder | |
| `file:rename` | Rename note, updating links | F2 |
| `file:move` | Move note to a folder, updating links | |
| `file:delete` | Move note to trash | |
| `file:save`, `file:save-all` | Save, save all | Ctrl+S |
| `file:reload` | Reload from disk (discard unsaved edits) | |
| `file:keep-mine` | Keep my version (overwrite the file on disk) | |
| `file:compare` | Compare my unsaved version with the file on disk | |
| `file:copy-path` | Copy file path | |
| `file:reveal` | Reveal in file tree | |
| `file:open-external` | Open with default app | |

## Editing

| ID | Command | Keys |
| --- | --- | --- |
| `editor:follow-link` | Follow link under cursor | Alt+Enter |
| `editor:follow-link-tab` | Follow link in a new tab | |
| `editor:follow-link-split` | Follow link in a split | Ctrl+Alt+Enter |
| `editor:insert-wikilink` | Insert wikilink | |
| `editor:go-to-line` | Go to line | |
| `fold:toggle`, `fold:all`, `fold:unfold-all` | Folding | |
| `view:toggle-source` | Live preview ↔ Markdown source | Ctrl+E |
| `view:toggle-reading` | Toggle reading view | |
| `template:insert` | Insert template | |
| `frontmatter:insert-required` | Insert the schema's required frontmatter keys | |

## Panes and tabs

| ID | Command | Keys |
| --- | --- | --- |
| `pane:split-right`, `pane:split-down` | Split | Ctrl+\\, Ctrl+Shift+\\ |
| `pane:focus-left`, `-right`, `-up`, `-down` | Focus the neighbouring pane | |
| `pane:focus-next` | Focus next pane | |
| `pane:close`, `pane:close-others` | Close panes | |
| `pane:toggle-pin` | Pin or unpin pane | |
| `tab:new`, `tab:close` | New tab, close tab | Ctrl+T, Ctrl+W |
| `tab:next`, `tab:prev` | Switch tabs | Ctrl+Tab, Ctrl+Shift+Tab |
| `tab:close-others` | Close other tabs in this pane | |
| `workspace:save`, `workspace:load`, `workspace:delete` | Named layouts | |

## Daily work

| ID | Command | Keys |
| --- | --- | --- |
| `daily:today` | Open today's daily note | |
| `daily:prev`, `daily:next` | Previous, next daily note | |
| `timeline:open` | Open the Deadlines tab | |
| `timeline:insert-block` | Insert a deadline timeline block | |

## Tags, schemas and problems

| ID | Command |
| --- | --- |
| `tags:init-registry` | Create the tag registry (`.ox/tags.yaml`) from the tags in use |
| `problems:note` | Show problems in this note |
| `problems:vault` | Show problems in every note |

## Terminal

| ID | Command |
| --- | --- |
| `terminal:open` | Open a terminal |
| `terminal:claude` | Start Claude Code in a terminal |
| `terminal:focus` | Focus the terminal |
| `terminal:send-context` | Send the note and selection to the terminal |

## Settings and appearance

| ID | Command | Keys |
| --- | --- | --- |
| `settings:open` | Open settings | Ctrl+, |
| `settings:plugins` | Open settings at the plugins | |
| `config:open-config` | Edit configuration (`.ox/config.toml`) | |
| `config:open-keymap` | Edit hotkeys (`.ox/keymap.toml`) | |
| `config:open-vimrc` | Edit vimrc | |
| `config:reload` | Reload configuration, keymap and vimrc | |
| `keymap:import-obsidian` | Import hotkeys from Obsidian | |
| `keymap:show-conflicts` | Show hotkey conflicts | |
| `theme:toggle`, `theme:light`, `theme:dark` | Theme | |

The timeline and terminal commands exist while their plugins are on.
