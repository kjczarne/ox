# Panes, tabs and workspaces

## Panes and tabs

Split the active pane with `pane:split-right` (Ctrl+\\) or `pane:split-down` (Ctrl+Shift+\\); each pane has its own tabs. Drag the border between panes to resize them.

| Command | Keys | Does |
| --- | --- | --- |
| `pane:focus-left` / `-right` / `-up` / `-down` | `Ctrl-w h/l/k/j` in Vim | Move to the neighbouring pane |
| `pane:focus-next` | `Ctrl-w w` | Next pane |
| `pane:close` / `pane:close-others` | `Ctrl-w q` / `Ctrl-w o` | Close panes |
| `pane:toggle-zoom` | Alt+Z | Zoom the active pane to fill the window, or show every pane again |
| `tab:new` / `tab:close` | Ctrl+T / Ctrl+W | New tab, close tab |
| `tab:next` / `tab:prev` | Ctrl+Tab / Ctrl+Shift+Tab, `gt` / `gT` | Switch tabs |
| `tab:close-others` | | Close the other tabs in the pane |
| `tab:reopen` | Ctrl+Shift+T | Reopen the tab closed last |

Middle-click a tab to close it. Ctrl+Shift+T (`tab:reopen`, as in Obsidian) brings back the tab closed last: in its pane at its place (or in the pane notes open in, if its pane has closed too), the note where you left it, with its back and forward history. Press it again for the one closed before that, up to 30; a note deleted since is passed over. In a browser app window, if Ctrl+Shift+T reopens one of the browser's own tabs instead, use the palette there (*Reopen closed tab*), or the desktop app. When a pane has more tabs than its tab bar can show, the bar scrolls to keep the active tab in view as you move between tabs; scroll it with the mouse wheel to see the others.

A tab shows its note where you left it: switch to another tab and back, or move the tab to another pane, and the same lines are in view with the cursor where it was. Boards and databases come back scrolled as they were, too: a wide table still moved sideways, a list of cards still moved down.

### Zooming a pane

Zoom the active pane with `pane:toggle-zoom` (Alt+Z), or the corners button at the right of its tab bar, and it fills the space the panes share, as tmux zooms a pane. The other panes are hidden, and keep their notes, sizes and places. Zoom again, with the same key or button, to bring them back as they were.

While a pane is zoomed, its button is highlighted. The other panes come back when you:

- move to another pane (`pane:focus-left` and the rest; Alt+H and its neighbours, if you had them in Obsidian), unless there is no pane that way;
- split a pane, or drop a tab onto the edge of one;
- open a note that goes to another pane, as notes opened from a pinned pane do;
- close the zoomed pane.

The zoom is saved with the workspace, so a pane zoomed when you quit is zoomed when you come back. The sidebars are not part of it: `sidebar:toggle-both` hides them too. On a phone the one pane fills the screen already, so there is nothing to zoom.

### Moving tabs

Drag a tab to move it:

- **Along its tab bar** to change the order. A line shows where it will go.
- **Onto another pane's tab bar** to move it into that pane at that spot.
- **Onto a pane:** the part of the pane the tab would take is highlighted. Near an edge (the outer quarter on each side), that half of the pane: dropping there splits the pane in two, with the tab in the new half. In the middle, the whole pane: the tab joins that pane's tabs.

A tab keeps its note, history and unsaved edits when it moves, and a pane left without tabs closes. Files dragged from the file tree can be dropped on a pane the same way, to open them there or in a new half.

From the keyboard, `tab:move-left` and `tab:move-right` change the order, and `tab:split-right` and `tab:split-down` move the active tab into a new pane beside or below. Unlike `pane:split-right`, which shows the note twice, these move it.

### Opening in a new tab

Wherever a click opens a note, a **middle-click** opens it in a new tab in the same pane instead, and so does Ctrl+click in most places:

- links in live preview, reading view and source mode, and in rendered task lists and queries (also **Open in new tab** in their right-click menu, and `gF` in Vim);
- the file tree (which also has **Open in new tab** in its right-click menu), search results, linked mentions and the local graph;
- rows in the quick switcher and other pickers (Ctrl+Enter from the keyboard);
- note names and cards in [databases](database.md), days on the calendar, bars on the timeline, links in the agent chat;
- cards on [Kanban boards](kanban.md), which open the note they link to (their ⋯ menu also has **Open in new tab** and **Open to the right**).

Alt+click opens a link, or a note in a database, in a split instead.

## Back and forward

Each tab remembers the notes it has shown. Go back and forward with:

- the ‹ and › buttons at the left of the pane's tab bar,
- Alt+← and Alt+→ (⌘[ and ⌘] on a Mac), or Ctrl+Alt+← and Ctrl+Alt+→ where your desktop does not take them for switching workspaces,
- the back and forward buttons on a mouse that has them.

The commands are `nav:back` and `nav:forward`. Obsidian's "Navigate back" and "Navigate forward" hotkeys map to them.

## Pinned panes

Pin a pane with the pin icon in its tab bar or `pane:toggle-pin`. Notes you open from a pinned pane (by link, switcher or file tree) go to another pane, splitting one off if there is none, so the pinned note stays put.

A new tab (Ctrl+T) opens in the active pane, pinned or not, and the next note you open fills it there: an empty tab has nothing to keep. Daily notes (`daily:today`, `daily:prev`, `daily:next`) also open in the active pane: in its current tab, or, in a pinned pane showing another note, in a new tab there.

The default layout pins today's daily note on the left. `daily:prev` and `daily:next` in a pinned daily-note pane move that pane to the other day, and when you start Ox on a new day, a pinned daily note moves forward to today.

## Sidebars

Each sidebar holds panels as tabs: Files, Search and the Calendar on the left; Outline, Backlinks, Graph, Tags and the Agent chat on the right. A sidebar can be split into a top and a bottom section, each with its own tabs, so two panels show at once. The calendar starts in a section below the file tree.

- **Move a panel:** drag its tab along the tab row to reorder it, onto another section or the other sidebar to move it there. While you drag, each section shows where the panel would go.
- **Open a section below:** drag a panel's tab to **Open below** at the foot of a sidebar with one section. For example, drag Graph there to keep the outline on top and the local graph underneath.
- **Resize:** drag the line between the two sections, or a sidebar's edge.
- **Close a section:** move its last panel elsewhere.
- **Hide a sidebar:** its ▣ button at the right end of the top tab row, the ▣ buttons at the ends of the status bar, or `sidebar:toggle-left` and `sidebar:toggle-right`. `sidebar:toggle-both` hides both for more room.

The arrangement is saved with the workspace. `sidebar:reset` puts every panel back in its first place.

## Panels in tabs

Any sidebar panel can move into a pane, where it is a tab like a note's: the Agent chat beside the note it talks about, the graph across a whole pane, the outline in a column of its own.

- **Into a tab:** drag the panel's tab from the sidebar onto a pane. The middle of the pane, or its tab bar, adds it there as a tab; an edge splits the pane and puts it in the new one. Or run `panel:move-to-tab` (*Move a panel to a tab*), pick the panel, and it opens as a tab in the active pane.
- **Back to a sidebar:** drag its tab onto a sidebar, to the place you drop it. Or run `panel:move-to-sidebar` (*Move panel back to the sidebar*) with the tab active, and it goes to the end of its own sidebar's tabs. With no panel tab active, the command takes the one panel in a tab, or asks which when there are more.

A panel tab does not close. It has no ×, and Ctrl+W, a middle-click and *Close other tabs* leave it where it is. The pane holding it stays too: `pane:close` says why instead, and `pane:close-others` closes only the other panes. To take the panel away, move it back to a sidebar, or turn its plugin off in **Settings → Plugins**. A plugin turned on again brings its panel back to its sidebar.

Panels about the note you are reading (Outline, Backlinks, the local graph, Comments, the Agent chat's note) follow the note shown last before you switched to the panel's tab. A note you open from a panel tab, by a link or from the file tree, goes to another pane, or to a new tab beside the panel when it is alone in the only pane.

Panel tabs are saved with the workspace and come back in their tabs, not in a sidebar. `sidebar:reset` leaves them where they are. On the phone the commands do the moving, as tabs are not dragged there; the panel shows in the one pane's tabs instead of a drawer.

## Workspaces

Ox saves your layout (panes, tabs, sizes, sidebars, theme) as you work, and restores it when you open the vault again.

You can also keep named layouts:

| Command | Does |
| --- | --- |
| `workspace:save` | Saves the current layout under a name |
| `workspace:load` | Switches to a saved layout, first saving the one you leave |
| `workspace:delete` | Deletes a saved layout |

If you had Obsidian hotkeys for workspaces, they work for these.
