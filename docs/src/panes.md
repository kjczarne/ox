# Panes, tabs and workspaces

## Panes and tabs

Split the active pane with `pane:split-right` (Ctrl+\\) or `pane:split-down` (Ctrl+Shift+\\); each pane has its own tabs. Drag the border between panes to resize them.

| Command | Keys | Does |
| --- | --- | --- |
| `pane:focus-left` / `-right` / `-up` / `-down` | `Ctrl-w h/l/k/j` in Vim | Move to the neighbouring pane |
| `pane:focus-next` | `Ctrl-w w` | Next pane |
| `pane:close` / `pane:close-others` | `Ctrl-w q` / `Ctrl-w o` | Close panes |
| `tab:new` / `tab:close` | Ctrl+T / Ctrl+W | New tab, close tab |
| `tab:next` / `tab:prev` | Ctrl+Tab / Ctrl+Shift+Tab, `gt` / `gT` | Switch tabs |
| `tab:close-others` | | Close the other tabs in the pane |

Middle-click a tab to close it.

## Pinned panes

Pin a pane with the pin icon in its tab bar or `pane:toggle-pin`. Notes you open from a pinned pane (by link, switcher or file tree) go to another pane, splitting one off if there is none, so the pinned note stays put.

The default layout pins today's daily note on the left. `daily:prev` and `daily:next` in a pinned daily-note pane move that pane to the other day, and when you start Ox on a new day, a pinned daily note moves forward to today.

## Workspaces

Ox saves your layout (panes, tabs, sizes, sidebars, theme) as you work, and restores it when you open the vault again.

You can also keep named layouts:

| Command | Does |
| --- | --- |
| `workspace:save` | Saves the current layout under a name |
| `workspace:load` | Switches to a saved layout, first saving the one you leave |
| `workspace:delete` | Deletes a saved layout |

If you had Obsidian hotkeys for workspaces, they work for these.
