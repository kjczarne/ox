# Commands

Every command can be run from the palette (Ctrl+P), bound to keys in `.ox/keymap.toml`, mapped in the vimrc with `exmap`, or run with `:ox command:id`. The keys shown are Ox's defaults; your imported Obsidian hotkeys add to them.

To read what a command does inside Ox, run **Help: explain a command** (`help:command`) and pick the command; the help window shows its keys and can run it.

## Finding and opening

| ID | Command | Keys |
| --- | --- | --- |
| `palette:open` | Open command palette | Ctrl+P, F1 |
| `help:command` | Help: explain a command | |
| `switcher:open` | Quick switcher: open a note | Ctrl+O |
| `outline:jump` | Jump to heading in this note | Ctrl+Shift+O |
| `search:open` | Search in all notes (with the selected text) | Ctrl+Shift+F |
| `filetree:focus` | Focus file tree | Ctrl+Shift+E |
| `outline:focus` | Focus outline | |
| `backlinks:focus`, `graph:focus`, `tags:focus` | Show backlinks, local graph, tags | |
| `sidebar:toggle-left`, `sidebar:toggle-right` | Show or hide a sidebar (also the buttons at the ends of the status bar) | |
| `sidebar:show-left`, `sidebar:hide-left`, `sidebar:show-right`, `sidebar:hide-right` | Show or hide one sidebar | |
| `sidebar:toggle-both` | Hide both sidebars, or show them again | |
| `sidebar:reset` | Put every panel back in its first place (a panel in a tab stays there) | |
| `panel:move-to-tab` | Move a sidebar panel into the active pane as a tab that does not close (or drag its tab onto a pane) | |
| `panel:move-to-sidebar` | Move the panel in the active tab (or one picked) back to its sidebar (or drag its tab onto a sidebar) | |
| `nav:back`, `nav:forward` | Back and forward in the tab's history (also the ‹ › buttons and the mouse's side buttons) | Alt+←, Alt+→ (⌘[ and ⌘] on a Mac), Ctrl+Alt+←, Ctrl+Alt+→ |

## Notes and files

| ID | Command | Keys |
| --- | --- | --- |
| `file:new` | New note (next to the current one, by default) | Ctrl+N |
| `template:new-note` | New note from template | |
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
| `editor:follow-link-tab` | Follow link in a new tab | `gF` in Vim |
| `editor:follow-link-split` | Follow link in a split | Ctrl+Alt+Enter |
| `editor:insert-wikilink` | Insert wikilink | |
| `editor:toggle-checkbox` | Toggle checkbox: make the line a task, or complete or reopen it | Ctrl+L |
| `editor:go-to-line` | Go to line | |
| `fold:toggle`, `fold:all`, `fold:unfold-all` | Folding | |
| `view:toggle-source` | Live preview ↔ Markdown source | Ctrl+E |
| `view:toggle-reading` | Toggle reading view | |
| `template:insert` | Insert template at the cursor | |
| `editor:extract-heading` | Extract this heading into a new note, with a link in its place | |
| `section:edit-metadata` | Edit this section's metadata | |
| `frontmatter:insert-required` | Insert the schema's required frontmatter keys | |

## Tables

On the table cell being edited, or the table the cursor is in. See [Tables](tables.md).

| ID | Command | Keys |
| --- | --- | --- |
| `table:insert` | Insert table | |
| `table:edit` | Edit table cells (in place, in live preview) | |
| `table:tab` | Table: edit in a tab of its own, every row and depth tag as written (Table tab plugin) | |
| `table:format` | Format table (line up its columns) | |
| `table:row-above`, `table:row-below`, `table:delete-row` | Table: insert row above or below, delete row | |
| `table:move-row-up`, `table:move-row-down` | Table: move row up or down | |
| `table:column-left`, `table:column-right`, `table:delete-column` | Table: insert column left or right, delete column | |
| `table:move-column-left`, `table:move-column-right` | Table: move column left or right | |
| `table:align-left`, `table:align-center`, `table:align-right`, `table:align-none` | Table: align column, or remove its alignment | |

## Panes and tabs

| ID | Command | Keys |
| --- | --- | --- |
| `pane:split-right`, `pane:split-down` | Split | Ctrl+\\, Ctrl+Shift+\\ |
| `pane:focus-left`, `-right`, `-up`, `-down` | Focus the neighbouring pane | |
| `pane:focus-next` | Focus next pane | |
| `pane:close`, `pane:close-others` | Close panes (not one holding a panel tab) | |
| `pane:toggle-pin` | Pin or unpin pane | |
| `pane:toggle-zoom` | Zoom the active pane to fill the window, or show every pane again | Alt+Z |
| `tab:new`, `tab:close` | New tab, close tab (not a panel's) | Ctrl+T, Ctrl+W |
| `tab:next`, `tab:prev` | Switch tabs | Ctrl+Tab, Ctrl+Shift+Tab |
| `tab:close-others` | Close other tabs in this pane, keeping panel tabs | |
| `tab:reopen` | Reopen the tab closed last, where it was; again for the one before it | Ctrl+Shift+T |
| `tab:move-left`, `tab:move-right` | Move the tab along its tab bar (or drag it) | |
| `tab:split-right`, `tab:split-down` | Move the tab into a new pane on the right or below (or drag it onto a pane's half) | |
| `workspace:save`, `workspace:load`, `workspace:delete` | Named layouts | |

## Daily work

| ID | Command | Keys |
| --- | --- | --- |
| `daily:today` | Open today's daily note | |
| `daily:prev`, `daily:next` | Previous, next daily note | |
| `timeline:open` | Open the Deadlines tab | |
| `timeline:calendar` | Open the [calendar](calendar.md) | |
| `timeline:calendar-day`, `timeline:calendar-3`, `timeline:calendar-5`, `timeline:calendar-week`, `timeline:calendar-month`, `timeline:calendar-list` | Open it as a day, 3 days, the working week, a week, a month, a list | |
| `events:take-notes` | Take notes on the meeting at the cursor, or one of the day's | |
| `events:add-sections` | Add a heading to the daily note for each of the day's meetings that has none | |
| `events:from-heading` | Make the section at the cursor an event | |
| `events:to-note` | Make the event at the cursor a note | |
| `events:from-subscription` | Make a note, or a section in the daily note, from a meeting of a [subscribed calendar](calendar.md#calendars-from-outlook-google-and-elsewhere) | |
| `events:import-ics` | Import the events of an `.ics` file | |
| `events:export-ics` | Export the note's events, or the vault's, to an `.ics` file | |
| `calendars:add` | Show a calendar from Outlook, Google or another address, read-only | |
| `calendars:edit` | Change a subscribed calendar, or take it out | |
| `calendars:refresh` | Fetch the subscribed calendars now | |
| `timeline:insert-block` | Insert a deadline timeline block | |
| `tasks:wait-for` | Make the task at the cursor wait for another (picked by description; it is given an ID if it has none) | |
| `tasks:block` | Make another task wait for the one at the cursor | |
| `tasks:graph` | Show the task at the cursor's graph: the Deadlines tab as a graph, around it | |
| `reminders:list` | Show reminders (open tasks with `[remind:: …]`, soonest first) | |
| `reminders:set` | Set a reminder on this task | |
| `reminders:open-last`, `reminders:complete-last`, `reminders:snooze-last` | Open, complete or snooze the task of the reminder shown last | |
| `reminders:test` | Show a test reminder, in Ox and from the system | |
| `capture:quick` | Quick capture into the inbox ([Capture and review](inbox.md)) | Alt+C |
| `review:inbox` | Review the inbox: one key for each item | |
| `flashcards:review` | Review flashcards ([Flashcards](flashcards.md)) | |
| `flashcards:open` | Flashcards: decks | |
| `flashcards:stats` | Flashcards: statistics | |
| `flashcard:new`, `flashcard:new-both` | New flashcard, or a two-way one | |
| `flashcard:cloze` | Flashcard: leave the selection out (cloze) | |
| `flashcard:from-list` | Flashcards from the selected list | |
| `flashcard:new-id` | Give the flashcard a new ID | |
| `calendar:show` | Show the calendar | |
| `kanban:new` | New Kanban board | |
| `kanban:timeline` | Show this board on the timeline | |
| `database:new` | New database for this folder | |
| `database:insert-block` | Insert database block | |
| `database:freeze-columns` | Database: freeze columns (the Freeze menu of the table in the active tab) | |

## Team and GitHub

| ID | Title | Default keys |
| --- | --- | --- |
| `team:open` | Open the Team tab: load, queue and triage | |
| `task:assign` | Assign this task to someone (each listed with their free hours that week) | `a` in the Team tab and on boards |
| `task:estimate` | Set this task's estimate | `e` in the Team tab and on boards |
| `github:sync` | GitHub: pull and push now | |
| `github:add-project` | GitHub: add a project, with how its fields map to Ox's | |
| `github:add-search` | GitHub: add an issue search | |
| `github:remove` | GitHub: take a project or search out of Ox (nothing changes on GitHub) | |
| `github:open-board` | GitHub: a project as a board | |
| `github:open-item` | GitHub: open the item at the cursor, or the note's, on GitHub | |
| `github:new-item` | GitHub: new item in a project | |
| `github:task-to-item` | GitHub: turn the task at the cursor into an item | |
| `github:link-note` | GitHub: tie this note to an item (`gh_ticket`) | |
| `github:pending` | GitHub: edits not pushed yet, and conflicts | |

The Team commands need the Team plugin ([Team planning](team.md)); the GitHub ones need the GitHub plugin ([GitHub Projects](github.md)).

## Comments

| ID | Title | Default keys |
| --- | --- | --- |
| `comment:add` | Comment on the selection, or at the cursor | |
| `comment:reply` | Reply to the comment at the cursor | |
| `comment:edit` | Edit your words in the comment at the cursor | |
| `comment:resolve` | Resolve the comment at the cursor: its reference, footnote and highlight go | |
| `comment:next`, `comment:prev` | Go to the next or previous comment | |
| `comment:panel` | Show the Comments panel with the note's threads | |
| `comment:all` | Show every comment in the vault | |

These need the Comments plugin; see [Comments](comments.md).

## Citations

| Command | Does | Default key |
| --- | --- | --- |
| `citations:insert` | Cite a reference from the library: `[@key]` | |
| `citations:open-note` | Open the literature note of the citation at the cursor, making it from the template if need be | |
| `citations:open-in-zotero` | Show the citation's reference in Zotero | |
| `citations:reload` | Read the reference library again | |

See [Citations](citations.md).

## Banners

| ID | Title | Default keys |
| --- | --- | --- |
| `banners:add` | Banners: add or change the note's banner (an image from the vault, or an `https://` address) | |
| `banners:remove` | Banners: remove the note's banner | |
| `banners:toggle-lock` | Banners: lock or unlock the banner's position | |

See [Banners](banners.md).

## Syncthing

| ID | Title | Default keys |
| --- | --- | --- |
| `syncthing:scan` | Scan the vault now | |
| `syncthing:conflicts` | Resolve conflict copies: each beside its note in the compare view | |
| `syncthing:open` | Open Syncthing's web page | |

These need the Syncthing plugin; see [Syncing with Syncthing](syncthing.md).

## Git

| ID | Title | Default keys |
| --- | --- | --- |
| `git:sync` | Sync every repository: commit every change, pull and push | |
| `git:sync-repo` | Sync one repository (the panel's, else the active note's) | |
| `git:commit` | Commit every change in one repository, with a message | |
| `git:pull`, `git:push` | Pull the remote's commits; push | |
| `git:changes` | Changed files, each beside its committed version | |
| `git:conflicts` | Resolve the files a pull left in conflict | |
| `git:abort` | Give up a pull stopped at conflicts | |
| `git:panel` | Show the Git panel | |
| `git:add-repo`, `git:remove-repo` | Add a folder of the vault to the repositories to sync; stop syncing one | |
| `git:repo-options` | A repository's own options | |
| `git:ssh` | This device's SSH key for Ox's own Git, and the remote's server to check and accept | |
| `git:history` | The active note's commits; each one's change in the compare view | |
| `git:blame` | Who wrote each line: a gutter, on or off in this tab | |
| `git:line-history` | What last changed the line at the cursor | |

These need the Git plugin; see [Syncing with Git](git.md).

## Logbook

| Command | Action | Default |
| --- | --- | --- |
| `logbook:init` | Make a folder a logbook, with a starter pack's kinds | |
| `logbook:new-entity` | A new entity: its kind, identity and name | |
| `logbook:new-entry` | A new draft entry, about the open entity if there is one | |
| `logbook:derive` | A new entity derived from the open one | |
| `logbook:seal` | Seal the open draft entry, and ask for its timestamp token | |
| `logbook:supersede` | Correct the open sealed entry with a new draft that supersedes it | |
| `logbook:timestamp` | Ask for the timestamp tokens of the sealed entries waiting for one | |
| `logbook:attach` | Attach a file to the open draft entry, or make it its result table | |
| `logbook:copy-id` | Copy the open record's ID | |
| `logbook:log` | Show the Log panel: an entity's entries, or the notes that link to a note from their properties | |
| `logbook:lineage` | The local graph of `derived_from` and `produced_by` links | |
| `logbook:matrix` | Open the matrix: entities by measures | |
| `logbook:import` | Import a plate export (CSV or a spreadsheet) as a draft entry with its result table | |

These need the Logbook plugin; see [Logbooks](logbook.md).

## Depth (3DMD)

| ID | Title | Default keys |
| --- | --- | --- |
| `depth:set` | Show the note at a depth | Alt+D |
| `depth:deeper`, `depth:shallower` | Show more or less detail | |
| `depth:all` | Show all of the note | |
| `depth:repair` | Render at this depth into a new note and smooth it with the agent | |

## Notebooks

| ID | Title | Default keys |
| --- | --- | --- |
| `notebook:run-cell` | Run the cell | Ctrl+Enter in a notebook |
| `notebook:run-cell-next` | Run the cell and go to the next | Shift+Enter in a code cell |
| `notebook:run-all`, `notebook:run-above`, `notebook:run-below` | Run all cells, those above, this one and those below | |
| `notebook:interrupt`, `notebook:restart`, `notebook:restart-run-all` | Interrupt or restart the kernel | |
| `notebook:shutdown-kernel` | Shut the kernel down | |
| `notebook:clear-outputs` | Clear all outputs | |
| `notebook:choose-kernel` | Choose the kernel | |
| `notebook:unpair` | Make a note's outputs notebook a notebook of its own | |
| `notebook:to-note` | Make the notebook a note, its outputs beside it | |
| `notebook:to-notebook` | Make the note a notebook of its own | |
| `notebook:split-cell` | Split the cell at the cursor | |
| `notebook:merge-cell` | Merge the cell with the one above | |
| `notebook:insert-code-below`, `notebook:insert-markdown-below` | Insert a code or Markdown cell below | |
| `notebook:to-code`, `notebook:to-markdown`, `notebook:to-raw` | Change the cell's kind | |
| `notebook:next-cell`, `notebook:prev-cell` | Go to the next or previous cell | |

## Export

| ID | Command |
| --- | --- |
| `export:note` | Export note… (choose the format and options) |
| `export:gfm` | Export note as GitHub-Flavored Markdown |
| `export:commonmark` | Export note as CommonMark |
| `export:html` | Export note as HTML |
| `export:pdf` | Export note as PDF |
| `sendto:run` | Send note to a program… (with the options in its frontmatter, or one offered for every note, picked from a list; see [Sending a note to a program](send-to.md)) |

## Quarto

| ID | Command |
| --- | --- |
| `quarto:render` | Render the note with Quarto (see [Quarto documents](quarto.md#rendering-and-previewing)) |
| `quarto:render-project` | Render the note's Quarto project |
| `quarto:preview` | Preview the note with Quarto in a terminal |

## Lint

| ID | Command |
| --- | --- |
| `lint:note` | Lint the note (with the linter set in the Lint plugin; see [Linting notes](lint.md)) |
| `lint:next` | Lint: next problem |
| `lint:previous` | Lint: previous problem |
| `lint:fix` | Lint: fix the note (one undo takes the fixes back) |
| `lint:clear` | Lint: clear the note's problems |
| `lint:terminal` | Lint a folder or the vault in a terminal |
| `lint:write-config` | Lint: write a starting config (`.markdownlint.jsonc`, never over one that exists) |

## Tags, schemas and problems

| ID | Command |
| --- | --- |
| `tags:init-registry` | Create the tag registry (`.ox/tags.yaml`) from the tags in use |
| `problems:note` | Show problems in this note |
| `problems:vault` | Show problems in every note |
| `agents:changes` | Notes agents changed (through MCP or the agent chat), not committed yet; see [Who wrote what](authorship.md#agents) |

## Agents and terminal

| ID | Command |
| --- | --- |
| `agent:show` | Show the agent chat |
| `agent:new` | Start a new conversation (asks which agent when there is more than one) |
| `agent:new-with` | Start a new conversation with an agent you pick: Ollama, Hermes, Claude Code, OpenCode or your own |
| `agent:new-on-note` | Start a conversation whose agent sees only the open note ([notes-only](agent-chat.md#notes-only-conversations)) |
| `agent:new-on-notes` | Start a conversation whose agent sees only the notes you choose in a picker |
| `agent:add-note` | Add the open note (or one you pick) to the notes-only conversation |
| `agent:remove-note` | Take a note off the notes-only conversation |
| `agent:history` | Open an earlier conversation; Shift+Enter deletes it |
| `agent:model` | Choose the conversation's model |
| `agent:rename` | Rename the conversation |
| `agent:delete` | Delete the conversation |
| `agent:stop` | Stop the agent's answer |
| `agent:ask-selection` | Ask the agent about the selection |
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

Commands from plugins (calendar, templates, export, Send to, Lint, agent chat, deadline timeline, reminders, Kanban, database and terminal) exist while their plugins are on.
