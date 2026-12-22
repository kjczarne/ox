---
aliases:
  - Panels in tabs
tags:
  - ox
  - proposals
  - panes
created: 2026-12-11
updated: 2026-12-22
status: implemented
---

# P16. Panels in tabs

Proposed on 2026-12-11, from the user's request: the Agent plugin has only a side panel; it would help to move a panel out of the sidebar as if it were a tab, and a panel moved into a tab should not close (to be rid of it, the plugin is turned off).

**Status: implemented** on 2026-12-11, and added to [the design document](../DESIGN_DOC.md) as OX-128–131. Agreed the same day (16.4): every panel can go into a tab, and a pane holding a panel tab does not close. Built as planned, with the differences in 16.6.

## 16.1 Today

- **In Ox:**
  - **Panels** live only in the sidebars (`ui/src/sidebars.ts`): each sidebar holds one or two sections of panel tabs, and a panel is dragged between sections and between the sidebars. The built-in panels are Files, Search, Outline, Backlinks, Graph and Tags; plugins add the Agent chat, the Calendar, Comments and Git (`registerPanel`). A plugin's panel hides while its plugin is off and keeps its place for when it comes back.
  - **Tabs** live in panes (`ui/src/layout.ts`). Besides files, a tab can hold a plugin view, opened as the path `ox:<view-id>` (the terminal, the review, a table tab, the deadlines). Every tab closes (×, middle-click, `tab:close`, `:q`), and a closed tab can be reopened.
  - **Following the active note:** Outline, Backlinks, Graph and Comments read the active tab. The Agent reads "the last note you were in" (`activeNoteEditor` in `bridge.ts`), so it already works beside a note in another pane.
  - So the Agent chat can only be as wide as a sidebar, and it shares the right sidebar with the panels about the note.
- **In Obsidian:** a sidebar view (the outline, backlinks, a local graph, a plugin's view) is dragged out of the sidebar into the main area, where it is a tab like a note's, and dragged back. There it closes like any tab; reopening it is a command. Views about a note follow the last note that was active, not the view itself.

## 16.2 Proposal

**A panel is in one place at a time:** a sidebar section or a tab. In a tab it is the same panel, drawn by the same `render()`; the tab's path is `ox:panel:<id>`, so it is saved with the workspace like any tab.

- **Moving a panel into a tab:**
  - Drag its tab from the sidebar onto a pane: onto the pane's tab bar (at that place), its middle (a tab at the end) or one of its halves (a new pane on that side), as tabs and files from the tree drop today.
  - `panel:move-to-tab` asks which panel (any panel now in a sidebar) and puts it in the active pane.
- **Moving it back:** drag the tab onto a sidebar section (or **Open below**), or `panel:move-to-sidebar`, which sends the active tab's panel back to the sidebar it first appears in.
- **It does not close:**
  - The tab has no × and middle-click does nothing.
  - `tab:close` (Ctrl+W, `:q`) leaves it and says how it goes: back to a sidebar, or by turning its plugin off.
  - `tab:close-others` keeps it, and it is never in `tab:reopen`'s list.
  - **Its pane does not close** while it holds the panel: `pane:close` leaves the pane as it is and says why, and `pane:close-others` closes only the panes without a panel tab.
  - **Turning the plugin off removes the tab.** Turned on again, the panel comes back in its sidebar. A saved workspace holding a panel whose plugin is off drops that tab when it loads.
- **It is never replaced by a note.** A note opened while a panel tab is active (a link in the Agent's answer, the switcher) goes to another pane, as from a pinned pane, or, with one pane, to a new tab beside it. Back and forward do nothing in a panel tab.
- **Panels about the note follow the note.** While their own tab is active, Outline, Backlinks, Graph and Comments show the note last active, as the Agent does; so an outline in a pane beside the note keeps showing it.
- **Showing a panel** (`agent:show`, `outline:focus`, `calendar:show`, a click on a comment's marker) brings its tab forward instead of opening a sidebar.
- **`sidebar:reset`** puts the sidebars back as they were at first; panels in tabs stay there.
- **On a phone** there is one pane: the commands move a panel in and out (the phone does not drag tabs), and a panel tab fills the screen like a note, which suits the Agent chat.

## 16.3 Steps

1. **Panel tabs in the layout and the sidebars:** the `ox:panel:` path; closing the tab or its pane refused; notes never opened over a panel tab; moving a panel into a tab and back; turning a plugin off; restoring a workspace. Unit tests in `ui/test/unit/layout.test.ts` and `sidebars.test.ts`. 0.5 day.
2. **The editor:** a panel drawn in a pane, its tab without ×, dragging between the sidebars and the panes, the two commands with help text, the panels about the note following the last note, showing a panel in its tab. 0.5 day.
3. **Checks and documents:** end-to-end checks (dragging the Agent out and back, Ctrl+W and `pane:close`, turning the plugin off and on, a link from the chat, a workspace reload, phone size); a check in WebKitGTK; the guide (`panes.md`, `agent-chat.md`, `commands.md`), the parity table, the README. 0.5 day.

## 16.4 Decisions

Taken on 2026-12-11:

| Question | Answer |
| --- | --- |
| Which panels can go into a tab | All of them. A built-in panel has no plugin to turn off, so it leaves a tab only by going back to a sidebar. |
| How a panel tab goes away | Back to a sidebar by dragging or `panel:move-to-sidebar`, and removed when its plugin is turned off. |
| Closing the pane that holds it | The pane does not close while it holds a panel tab; a notice says why. (Recommended was moving the panel tab into the neighbouring pane.) |
| Where a note opened from a panel tab goes | Another pane if there is one, else a new tab beside the panel. |
| A plugin turned off and on again | Its panel comes back in its sidebar. |
| `sidebar:reset` | Resets the sidebars only; panels in tabs stay. |

## 16.5 Risks

- **Panels drawn for a sidebar's width** get a whole pane: lists and the chat stretch. The Agent's messages keep a readable width; the graph already sizes itself to its box.
- **A panel that reads the active tab** shows nothing while its own tab is active. The built-in ones and the plugins' are changed to follow the last note; a plugin written later must do the same, so the plugin API should offer "the note in context" rather than leave plugins to read the active tab.
- **A panel is drawn afresh when it moves**, as when a sidebar switches tabs: state kept inside the panel's components is lost. The Agent keeps its conversation outside the panel already; the others keep little.
- **A tab that cannot close** must never strand the user: its pane stays, so it can always be moved back to a sidebar by command (the phone too), and loading a workspace without it puts the panel back in its sidebar.

## 16.6 As built

- **"The note in context"** is one function, `noteTab()` in `ui/src/layout.ts`, with `notePath()` and `noteEditor()` in `ui/src/actions.ts` for panels to read: the active tab, or, while a panel's tab is active, the note tab shown last. Besides Outline, Backlinks, Graph and Comments, the Calendar (the day it marks), Git (the note's repository), the file tree (revealing the note) and the Agent read it. A heading picked in the outline, or a comment in the Comments panel, brings that note forward first, so the jump is seen.
- **A note opened from a panel's tab** goes to the pane notes go to from a pinned pane; the pane holding a panel is passed over while another unpinned pane exists.
- **The status bar** shows no path while a panel's tab is active.
- **The Agent chat** in a tab keeps its messages and its box at the readable width, centred; its box takes the focus when the tab is shown.
- **A workspace that names the same panel twice** (written by hand, say) keeps the first tab only.
- **`movePanelToSplit`** puts a panel into an empty pane rather than splitting it, as files dropped there do.
- **Found while testing:** a key the editor held while its note loaded (an Escape pressed just after Ox starts) was pressed again once the note showed, and closed a palette opened in between. The window's keymap now lets such a replayed key through, as it did when the key was first pressed. And a dialog closed after its editor made way for a fresh one (as a note that finished loading does) puts the focus in the active pane, not nowhere.
- **Also found while testing:** the layout is saved after a pause of 1.5 seconds, so a change made just before Ox closed or reloaded (a panel moved, then the window closed) was lost. A save still waiting is now made when the page goes away or is hidden.
- **And:** at phone size a notebook's buttons made the page wider than the screen, which zoomed the whole page out and put the foot of a drawer behind the bottom bar. They now wrap onto a second line. The phone's drawers still share the sidebars' shown-or-hidden setting, so a layout saved at phone size brings the desktop's sidebars back hidden; that is left as it was.
