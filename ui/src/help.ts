// Help text for commands, shown by "Help: explain a command" (help:command). A command can also
// carry its own `help`; plugins' commands do. Text: paragraphs separated by blank lines;
// `backticks` mark keys, IDs and file names.

export const HELP: Record<string, string> = {
  // Finding things
  "palette:open": "Lists every command. Type to filter by name or ID; commands you ran recently come first. Enter runs the highlighted one.\n\nEvery command has an ID (shown on the right) that you can bind to a key in `.ox/keymap.toml` or run from the vimrc.",
  "switcher:open": "Opens a note by name, alias or heading. Type part of a name; `note#heading` or `#heading` finds headings.\n\nEnter opens in the current tab, `Ctrl+Enter` in a new tab, `Shift+Enter` in a split, and `Alt+Enter` creates a note named as typed.",
  "outline:jump": "Lists the headings of the open note to jump to one. Type to filter.",
  "search:open": "Opens the Search panel with the selected text, if any. Words match anywhere; quote a phrase for an exact match.\n\nFilters: `tag:#name`, `path:Folder/`, `file:name`, `kind:html`, `field=value` (frontmatter), and `-word` to leave notes out. The Replace button changes text in the notes found.",
  "file:open-by-name": "Opens a note by its name (used by vimrc mappings and links). Not shown in the palette.",

  // Notes and files
  "file:new": "Asks for a name and creates a note, in the folder set under Files (the active note's folder by default). A name with `/` is a path from the vault's root.\n\nWith the Templates plugin's folder templates, the note starts from its folder's template.",
  "file:new-folder": "Asks for a folder name and creates it.",
  "file:rename": "Renames the open note or moves it to another path, and updates every link to it in other notes.",
  "file:move": "Moves the open note to a folder you pick, updating links to it.",
  "file:delete": "Moves the open note to `.trash` in the vault. Nothing is deleted for good.",
  "file:save": "Saves the open note now. Notes also save on their own a moment after you stop typing (Settings → Editor → Autosave delay).",
  "file:save-all": "Saves every note with unsaved changes.",
  "file:reload": "Throws away unsaved changes in the open note and reads it again from disk.",
  "file:keep-mine": "When a note changed on disk while you were editing it, keeps your version and writes it over the file.",
  "file:compare": "Shows your unsaved version beside the file on disk, to take changes from either side.",
  "file:copy-path": "Copies the open note's path in the vault to the clipboard.",
  "file:reveal": "Shows the open note in the file tree, opening its folders.",
  "file:open-external": "Opens the open file with your system's default app (a PDF reader, an image viewer…).",

  // Panes and tabs
  "pane:split-right": "Opens the current note again in a new pane to the right.",
  "pane:split-down": "Opens the current note again in a new pane below.",
  "pane:close": "Closes the active pane and its tabs. A pane that holds a panel's tab stays open: move the panel back to a sidebar first (panel:move-to-sidebar).",
  "pane:close-others": "Closes every pane except the active one, and those holding a panel's tab.",
  "pane:toggle-pin": "Pins or unpins the active pane. A pinned pane keeps its note: links followed from it open in another pane. Ox pins today's daily note on the left at startup.",
  "pane:toggle-zoom": "Zooms the active pane to fill the window, as tmux does, hiding the other panes; again shows them where they were. Moving to another pane, or splitting one, unzooms.",
  "pane:focus-left": "Moves to the pane on the left.",
  "pane:focus-right": "Moves to the pane on the right.",
  "pane:focus-up": "Moves to the pane above.",
  "pane:focus-down": "Moves to the pane below.",
  "pane:focus-next": "Moves to the next pane, in order.",
  "tab:new": "Opens an empty tab in the active pane, pinned or not. The next note you open goes into it.",
  "tab:close": "Closes the active tab. A panel's tab does not close: move it back to a sidebar (panel:move-to-sidebar), or turn off the plugin it comes from.",
  "tab:close-others": "Closes the other tabs in the active pane, except panels' tabs.",
  "tab:reopen":
    "Reopens the tab closed last, in its pane at its place (or in the pane notes open in, if that pane has closed): a note where you left it, with its back and forward history, or a view as it was. Again for the one closed before it, up to 30. A note deleted since is passed over. Ctrl+Shift+T, as in Obsidian.",
  "tab:move-left": "Moves the active tab one place to the left in its tab bar. With the mouse, drag the tab along the tab bar.",
  "tab:move-right": "Moves the active tab one place to the right in its tab bar.",
  "tab:split-right": "Moves the active tab into a new pane on the right, halving the pane it was in. Unlike Split right, the note is not shown twice.\n\nWith the mouse, drag the tab onto the right part of a pane; dropping it on a pane's left, top or bottom part works the same way, and dropping it in the middle moves it into that pane's tab bar.",
  "tab:split-down": "Moves the active tab into a new pane below, halving the pane it was in.",
  "tab:next": "Shows the next tab in the active pane.",
  "tab:prev": "Shows the previous tab in the active pane.",
  "nav:back": "Goes back to the note this tab showed before, like a browser's back button. Each tab keeps its own history.\n\nKeys: `Alt+←` (`⌘[` on a Mac) or `Ctrl+Alt+←`, the mouse's back button, or the ‹ button at the left of the tab bar.",
  "nav:forward": "Goes forward again after going back.\n\nKeys: `Alt+→` (`⌘]` on a Mac) or `Ctrl+Alt+→`, the mouse's forward button, or the › button at the left of the tab bar.",

  // Sidebars
  "sidebar:toggle-left": "Shows or hides the left sidebar. The button at the left end of the status bar does the same.",
  "sidebar:toggle-right": "Shows or hides the right sidebar. The button at the right end of the status bar does the same.",
  "sidebar:toggle-both": "Hides both sidebars for more room, or shows them again.",
  "sidebar:show-left": "Shows the left sidebar.",
  "sidebar:hide-left": "Hides the left sidebar.",
  "sidebar:show-right": "Shows the right sidebar.",
  "sidebar:hide-right": "Hides the right sidebar.",
  "sidebar:reset": "Puts every panel back where it started: Files and Search on the left with the Calendar below, Outline, Backlinks, Graph, Tags and Agent on the right. Panels in tabs stay there.\n\nTo arrange panels yourself, drag a panel's tab to another sidebar, or to the foot of a sidebar to open a second section below.",
  "panel:move-to-tab": "Moves a sidebar panel into the active pane as a tab: pick which. The Agent chat gets a whole pane, or the outline a pane beside the note.\n\nA panel's tab does not close. Move it back with panel:move-to-sidebar, or turn off the plugin it comes from. You can also drag a panel's tab from a sidebar onto a pane, and back.",
  "panel:move-to-sidebar": "Moves the panel in the active tab back to the sidebar it first appears in, at the end of its tabs. With another tab active, it moves the one panel in a tab, or asks which when there are more.",
  "filetree:focus": "Shows the file tree and moves the keyboard to it. Arrow keys move, Enter opens, and typing filters.",
  "outline:focus": "Shows the outline of the open note and moves the keyboard to its filter.",
  "backlinks:focus": "Shows the notes that link to the open note, and (when expanded) the notes that mention its name without linking.",
  "graph:focus": "Shows the local graph: the open note, the notes it links to and the notes that link to it. Drag to move, scroll to zoom, click a note to open it.",
  "tags:focus": "Shows every tag with how often it is used, nested by `/`. Click a tag to search for it.",

  // Editing
  "editor:follow-link": "Opens the link under the cursor in the current tab. A wikilink to a note that does not exist creates it.",
  "editor:follow-link-tab": "Opens the link under the cursor in a new tab.",
  "editor:follow-link-split": "Opens the link under the cursor in a split to the right.",
  "editor:insert-wikilink": "Inserts `[[]]` (around the selection, if any) and suggests notes to link to.",
  "editor:go-to-line": "Asks for a line number and moves the cursor there.",
  "table:insert": "Inserts an empty table (a header and one row, two columns) at the cursor, with a blank line either side, and in live preview starts editing its first cell.",
  "table:edit": "Edits the table cell the cursor is in, in place, in live preview: the cell shows its Markdown and the rest of the table stays rendered. Tab and Shift+Tab move to the next and previous cell (Tab in the last cell adds a row), Enter to the cell below (adding a row at the bottom), the arrow keys across cells and out of the table, and Escape back to the cell's text. The table's text is lined up as you type. Clicking a cell does the same.",
  "table:tab": "Opens the table the cursor is in (or the cell being edited) in a tab of its own (Table tab plugin): a grid of its cells as written, every row of it whatever the depth, with depth tags (3DMD) in the cells and a Depth column for the tags after rows (`{d2}` shows as 2). Click a cell or press Enter to edit it; Tab, Enter and the arrows move, right-click or m gives the row and column commands, Ctrl+Z or u undoes, o opens the note at the table. What is typed goes into the note as you type, lined up as in place, and the note's editors follow. Rendered tables have a button for it too.",
  "table:format": "Lines up the table the cursor is in: pipes at both ends, a space either side of every cell, and every column as wide as its widest cell, placed by the column's alignment. Only the lines that change are rewritten.",
  "table:row-above": "Inserts an empty row above the cursor's row of the table (below the header, if the cursor is in it).",
  "table:row-below": "Inserts an empty row below the cursor's row of the table.",
  "table:delete-row": "Deletes the cursor's row of the table. The header row stays.",
  "table:move-row-up": "Swaps the cursor's row of the table with the row above it. The header row does not move.",
  "table:move-row-down": "Swaps the cursor's row of the table with the row below it.",
  "table:column-left": "Inserts an empty column to the left of the cursor's column of the table.",
  "table:column-right": "Inserts an empty column to the right of the cursor's column of the table.",
  "table:delete-column": "Deletes the cursor's column of the table. A table keeps at least one column.",
  "table:move-column-left": "Swaps the cursor's column of the table, with its alignment, with the column to its left.",
  "table:move-column-right": "Swaps the cursor's column of the table, with its alignment, with the column to its right.",
  "table:align-left": "Aligns the cursor's column of the table to the left (`:---` in its separator).",
  "table:align-center": "Centers the cursor's column of the table (`:---:` in its separator).",
  "table:align-right": "Aligns the cursor's column of the table to the right (`---:` in its separator).",
  "table:align-none": "Removes the alignment of the cursor's column of the table (`---` in its separator), so it shows as the default.",
  "notebook:run-cell": "Runs the notebook's code cell the cursor is in, in the notebook's kernel (Ctrl+Enter). The notebook is saved first, the kernel starts if it is not running, and the outputs show under the cell as they come and are saved into the notebook when the cell finishes.",
  "notebook:run-cell-next": "Runs the code cell the cursor is in and moves to the next cell, adding a code cell after the last one (Shift+Enter in a code cell).",
  "notebook:run-all": "Runs every code cell of the notebook, in order. After a cell raises an error, the cells after it are not run, as in Jupyter.",
  "notebook:run-above": "Runs the code cells above the one the cursor is in, for example to get back the variables they set.",
  "notebook:run-below": "Runs the code cell the cursor is in and every code cell below it.",
  "notebook:interrupt": "Stops the cell that is running, as Ctrl+C would (KeyboardInterrupt in Python). The cells queued after it are not run.",
  "notebook:restart": "Stops the notebook's kernel and starts a new one: every variable and import is gone. Outputs stay until the cells run again.",
  "notebook:restart-run-all": "Restarts the kernel and runs every code cell, so the outputs come from a clean run from top to bottom.",
  "notebook:shutdown-kernel": "Stops the notebook's kernel. It starts again when you next run a cell; closing the notebook's last tab also stops it.",
  "notebook:clear-outputs": "Removes the outputs and run numbers of every code cell and saves the notebook.",
  "notebook:choose-kernel": "Picks the kernel the notebook runs in, from the Jupyter kernels installed on this computer, and records it in the notebook (metadata.kernelspec), as Jupyter does.",
  "depth:set": "Shows the note at a level of detail (3DMD depth tags: {d1}, {d2}…): a picker lists depth 1 (where untagged text shows alone, if nothing is tagged 1) and the depths the note's tags use, and content tagged deeper is hidden in this tab. Alt+D.",
  "depth:deeper": "Shows the note one level of detail deeper (more of what is tagged with depths); past its deepest level, all of it.",
  "depth:shallower": "Shows the note one level of detail shallower: content tagged deeper than the new depth is hidden.",
  "depth:all": "Shows all of the note again, with its depth tags dimmed.",
  "citations:insert": "Picks a reference from the library (Zotero, or the `.bib` or CSL JSON file set in `[citations]`) and inserts a Pandoc citation, `[@key]`, at the cursor. Inside a citation already, the reference is added to it: `[@a; @b]`. Typing `[@` completes the same way.",
  "citations:open-note": "Opens the literature note of the citation at the cursor (asking which, when it cites several), or of a reference you pick. A reference without one gets it, made from the literature note template in the notes folder (`References/@key`).",
  "citations:open-in-zotero": "Shows the citation at the cursor (or a reference you pick) in Zotero, with a `zotero://select` link. Zotero must be installed.",
  "citations:reload": "Reads the reference library again and says where it comes from and how many references it has. Ox reads it again by itself when Zotero's database or the library file changes.",
  "banners:add": "Puts a banner across the top of the open note: pick an image from the vault (or type an image's https:// address), written into the frontmatter as Obsidian's Banners plugin does, `banner: \"![[image.jpg]]\"`. Drag the image to choose which part of it shows (`banner_y`, 0 for its top to 1 for its bottom).",
  "banners:remove": "Takes the banner off the open note: its `banner`, `banner_x`, `banner_y`, `banner_icon` and `banner_lock` keys.",
  "banners:toggle-lock": "Locks the banner's position (`banner_lock: true`), so dragging the image no longer moves it, or unlocks it.",
  "database:freeze-columns": "Opens the Freeze menu of the database table in the active tab: tick the columns that should stay in view as the table scrolls sideways. Frozen columns come first in the table, in the view's order, and the choice is saved in the base (`frozenColumns` in the view, Ox's own key: Obsidian ignores it). Also the Freeze button above the table.",
  "syncthing:scan": "Asks Syncthing to scan the vault's folder now, rather than at its next scan. Ox already has it scan each note a moment after saving it (the plugin's \"Scan after each save\"); this covers changes made outside Ox.",
  "syncthing:conflicts": "Lists Syncthing's conflict copies (`Note.sync-conflict-20261201-120000-ABCDEFG.md`, made when two devices changed a note before syncing) and opens the one you pick beside its note in the compare view. Keep the note (with any changes taken from the copy), or use the copy; either way the copy goes to `.trash`. A copy whose note is gone can make it again.\n\nWhile the Syncthing plugin is on, conflict copies stay out of the file tree, search, the switcher and queries; the status bar counts them.",
  "syncthing:open": "Opens Syncthing's own web page (its address from the plugin's options, or from Syncthing's settings on this computer), for what Ox does not show: devices, ignore patterns, file versions. On Android, open the Syncthing app instead.",
  "git:sync": "Syncs every repository the Git plugin syncs, one after another: saves every open note, commits every change in each with the message from its template (`vault backup: {{date}} {{time}}`), pulls the remote's commits (your commits are replayed on top of them, as `git pull --rebase` does) and pushes. One notice sums them up. If a note changed both here and on the remote, that repository's sync stops there: resolve the conflicts (`git:conflicts`) and it finishes, push and all. Ox's own files for this machine (`.ox/index.sqlite`, `.ox/workspace.json`) are never committed.",
  "git:sync-repo": "Syncs one repository: the one the Git panel's focus is in, else the active note's; with several and neither, it asks which. Commits every change in its folder, pulls and pushes, as `git:sync` does for all of them.",
  "git:commit": "Commits every change in one repository (the active note's, or the one the Git panel's focus is in; it asks when it cannot tell), with a message you can edit (the template's to start with). Nothing is pulled or pushed.",
  "git:pull": "Fetches the remote's commits and brings the branch up to them, replaying your commits on top, in one repository (the active note's, else it asks). Changes not committed yet must be committed first (or use `git:sync`, which does all three).",
  "git:push": "Pushes one repository's commits to its remote (the active note's repository, else it asks). A branch that has no upstream yet gets `origin`'s branch of the same name.",
  "git:changes": "Lists the files changed since the last commit in one repository. A changed note opens beside its committed version in the compare view, where you can take parts back or go back to it; a new note opens; a deleted one can be restored. The Git panel lists them too.",
  "git:conflicts": "Opens the files a pull left in conflict, one at a time, in the compare view: your version on the left, which you can edit, the remote's on the right; what did not clash is in both already. Keep the left side, or use the remote's. When the last is settled, the pull carries on, and a sync that stopped for the conflicts pushes.",
  "git:abort": "Gives up a pull that stopped at conflicts: the branch goes back to how it was before it, your commits as they were, the remote's not taken in.",
  "git:panel": "Shows the Git panel and moves the focus into it: every repository with its branch, Sync, Pull and Push, a box for the commit message (Ctrl+Enter commits), its conflicts, its changed files and its last commits. j and k move through the rows, Enter opens (Ctrl+Enter in a new tab), h and l fold and unfold a repository.",
  "agents:changes": "Lists the notes agents changed, through MCP (Claude Code and the like) or the agent chat, with the agent's name and when, newest first: this device's record, in `.ox/agents.json`. The Git plugin's next commit of a note names the agent in a `Co-authored-by:` trailer and lists the note in its message, and the record of it is cleared; without Git, changes are kept for 90 days.",
  "git:history": "Lists the active note's commits, newest first: the message, who made it (as the vault's `.mailmap` names them) and with whom (its `Co-authored-by:` trailers), and when. Pick one to see what it changed in the compare view, the note before it on the left and after it on the right, and go back to that version if you like (as a change to commit). Changes not committed yet are at the top. Works with the `git` program and with Ox's own Git.",
  "git:blame": "Switches on or off, in the active tab, a narrow gutter that says who wrote each line, as the last commit has it: a bar in the person's colour, their initials where the author changes, and the commit on hover. Lines changed since the last commit are yours. Click a line to see what its commit changed. It stays on for each note opened in the tab; after a commit, a pull or a sync it is asked again. Colours come from the person's name, or from `[people.\"Name\"] color` in `.ox/config.toml`.",
  "git:line-history": "Shows what last changed the line at the cursor: its commit's change to the note in the compare view, or, for a line not committed yet, the note beside its last commit.",
  "git:add-repo": "Adds a folder of the vault to the repositories the Git plugin syncs: folders with a `.git` are offered first, and any folder inside a repository will do (only its files are committed). The list is kept in the vault's `.ox/config.toml`; when the first folder is added to a vault whose root is a repository, the root stays on the list.",
  "git:remove-repo": "Takes a repository off the Git plugin's list. Its folder and repository stay as they are; Ox just stops syncing it.",
  "git:repo-options": "Opens one repository's own options: its name, commit message, automatic sync and which Git to use (kept in the vault), and its HTTPS user name, token and author (kept on this device). Empty fields take the plugin's.",
  "depth:repair": "Renders the note at the tab's depth into a new note beside it, and puts a request in the agent chat to smooth the transitions that dropping the deeper detail left abrupt. The note itself is not changed.",
  "notebook:unpair": "Makes a paired note's outputs notebook (the .ipynb beside it) a notebook of its own: it stops following the note, shows in the switcher and search, and can be edited. Run from the note or from the notebook.",
  "notebook:to-note":
    "Makes the open notebook a note: Analysis.ipynb becomes Analysis.md, with its text and jupyter: naming its kernel, and _Analysis.ipynb beside it, which keeps its outputs. Links to the notebook go to the note. The note runs as the notebook did.",
  "notebook:to-notebook":
    "Makes the open note that runs (with jupyter: in its frontmatter, or a .qmd with code cells) a notebook of its own: Report.md becomes Report.ipynb, with the note's text as cells and the outputs; the outputs notebook beside it goes to the trash. Links to the note go to the notebook.",
  "notebook:split-cell": "In a notebook, starts a new cell at the cursor's line, of the same kind as the cell it was in. Inside a code cell, the code above and below the cursor become two code cells.",
  "notebook:merge-cell": "In a notebook, joins the cell the cursor is in onto the cell above. Two code cells become one block of code; otherwise the blank line between them goes.",
  "notebook:insert-code-below": "In a notebook, adds an empty code cell below the cell the cursor is in, and puts the cursor in it.",
  "notebook:insert-markdown-below": "In a notebook, adds an empty Markdown cell below the cell the cursor is in, and puts the cursor in it.",
  "notebook:to-code": "Makes the notebook cell the cursor is in a code cell: its text goes inside a code fence.",
  "notebook:to-markdown": "Makes the notebook cell the cursor is in a Markdown cell: a code cell's fence goes and its outputs are dropped when the notebook is saved.",
  "notebook:to-raw": "Makes the notebook cell the cursor is in a raw cell, which Jupyter shows and exports as it is, without running or rendering it.",
  "notebook:next-cell": "Moves the cursor to the start of the next cell of the notebook (inside a code cell, its first line of code).",
  "notebook:prev-cell": "Moves the cursor to the start of the previous cell of the notebook.",
  "editor:toggle-checkbox": "Makes the lines the selection touches into tasks: a line becomes `- [ ] line`, a list item gets a checkbox, and a task is completed or reopened as clicking its checkbox does (with a done date in your task format, and the next occurrence of a recurring task). Ctrl+L, as in Obsidian.",
  "fold:toggle": "Folds or unfolds the heading or list item at the cursor.",
  "fold:all": "Folds every heading in the note.",
  "fold:unfold-all": "Unfolds everything in the note.",
  "view:toggle-source": "Switches the open Markdown note between live preview (formatting shown as you write) and plain Markdown source. For an HTML note, between the rendered page and its source.",
  "view:toggle-reading": "Switches the open note between live preview and reading view, where nothing can be changed by accident.",
  "frontmatter:insert-required": "Adds the frontmatter keys the note's schema requires and the note lacks, with empty values to fill in.",

  // Daily notes
  "daily:today": "Opens today's daily note in the active pane, creating it from the daily template if it does not exist. In a pinned pane showing a daily note (or an empty tab) it changes in place; in a pinned pane showing another note, it opens in a new tab there.",
  "daily:prev": "Opens the daily note before the one shown (or before today).",
  "daily:next": "Opens the daily note after the one shown.",

  // Problems, tags and schemas
  "problems:note": "Lists the open note's problems: frontmatter that is not valid YAML, keys that do not match its schema, undeclared tags.",
  "problems:vault": "Checks every note and lists their problems, to jump to each.",
  "tags:init-registry": "Creates `.ox/tags.yaml` listing the tags in use, so you can describe them and Ox can warn about tags that are not in it. Opens the file if it exists.",

  // Workspaces
  "workspace:save": "Saves the current arrangement of panes, tabs and sidebars under a name, to come back to later.",
  "workspace:load": "Switches to a saved workspace. The one you leave is saved first.",
  "workspace:delete": "Deletes a saved workspace.",

  // Appearance and settings
  "theme:toggle": "Switches between the light and dark theme. Their colours and fonts can be changed in Settings → Appearance.",
  "theme:light": "Uses the light theme.",
  "theme:dark": "Uses the dark theme.",
  "settings:open": "Opens Settings: editor options, appearance (fonts and colours), plugins and their options, agents, and the configuration files.",
  "settings:plugins": "Opens Settings at the list of plugins, to turn them on or off.",
  "config:reload": "Reads `.ox/config.toml`, `.ox/keymap.toml` and the vimrc again. Ox does this by itself when they change on disk.",
  "config:open-config": "Opens `.ox/config.toml`, where every setting lives, to edit it by hand. Comments are kept when Settings changes it.",
  "config:open-keymap": "Opens `.ox/keymap.toml`, where you bind keys to command IDs, e.g. `\"daily:today\" = \"Mod+D\"`.",
  "config:open-vimrc": "Opens the vimrc (`.ox/vimrc`, or Obsidian's `.obsidian.vimrc`) with your Vim mappings.",
  "keymap:import-obsidian": "Copies your hotkeys from Obsidian (`.obsidian/hotkeys.json`) into `.ox/keymap.toml`, for the commands Ox has.",
  "keymap:show-conflicts": "Lists keys bound to more than one command.",

  // Help
  "help:command": "Pick a command to read what it does, its keys and its ID. Enter runs it from the help window.",

  // Plugins: timeline
  "timeline:open": "Opens the Deadlines view: open tasks as bars from their start or scheduled date to their due date. Drag a bar to reschedule (with Undo); dependencies show as arrows. Press c (or the Calendar button) for a month calendar of the same tasks.",
  "capture:quick": "Opens a small box over whatever is open, to put a thought, a task or a link into the inbox without leaving what you are doing. Enter captures it as a note of its own in the inbox folder (`Inbox/2026-12-07 14.03.md`, with `captured:` and `source:` in its frontmatter); Shift+Enter starts a new line, and a line that begins with `[ ]` becomes a task. Paste or drop a picture (or choose one) to capture it too, beside the note. The tabs stay as they were. From outside Ox: `ox capture`, `ox-desktop --capture`, sharing into Ox on Android, and the MCP `capture` tool.",
  "review:inbox": "Opens the review: what waits in the inbox, in the folders added in the plugin's settings, and the open tasks left in daily notes older than a week, one item at a time. One key each: t makes it a task in a note (with a scheduled or due date), x marks it done (under the Work Log of the day it was captured), c marks it cancelled, [-] (a task where it is; a capture under that Work Log), m moves it under a heading of a note, n makes it a note of its own, s skips it, d deletes it (a task is marked cancelled, as with c), e edits it first, u undoes the last action and o opens its note. Select a part of an item to act on that part alone. Notes found by the item's words, and the last places used, are offered first. Reaching the end finishes the review, which every device then knows.",
  "reminders:list": "Lists the open tasks with a reminder ([remind:: 2026-12-10 09:00]), soonest first, with when each comes. Enter opens the task's note at its line; Ctrl+Enter opens it in a new tab.",
  "reminders:set": "Sets the reminder on the task at the cursor: type a time such as 10m, 2h, 14:30, tomorrow 9am, fri or 2026-12-10 09:00, and Ox writes [remind:: …] on the line. An empty answer removes the reminder.",
  "reminders:open-last": "Opens the note of the reminder shown last (that is still open), at the task's line.",
  "reminders:complete-last": "Completes the task of the reminder shown last, as clicking its checkbox would (a recurring task gets its next occurrence, with the reminder moved along).",
  "reminders:snooze-last": "Snoozes the reminder shown last: asks until when (10m, 1h, tomorrow 9am…; the Snooze for setting is the default) and rewrites its [remind:: …].",
  "reminders:test": "Shows a test reminder in Ox and as a notification from the system, asking the browser for leave to show notifications if it has not been given.",
  "timeline:insert-block": "Inserts a `timeline` block at the cursor: a deadline timeline around the note's date, as used in daily notes.",

  // Comments
  "comment:add": "Comments on the selected text, or at the cursor when nothing is selected. A box asks for your words: Enter adds the comment, Shift+Enter starts a new line, Esc cancels.\n\nThe comment is a footnote labelled `c1`, `c2`…: the text gets a highlight (`==text==[^c1]`) and the footnote, at the end of the note, says who wrote it and when (`[^c1]: **Your Name**, 2026-12-07 14:03: …`), so Obsidian shows it too. Your name is the one Git commits under. Text already highlighted keeps its highlight; a selection over several lines gets the reference alone.\n\nIn an HTML note, comment in its source (`Ctrl+E`); in a notebook, on a Markdown cell (its comments go at the cell's end). Undo takes it out again.",
  "comment:reply": "Replies to the comment at the cursor (on its highlight, its marker or its footnote, or the nearest on the line). The reply goes at the end of the thread's footnote, as an indented `- **Your Name**, time: …` line.\n\nIn the Comments panel, `r` replies to the selected thread.",
  "comment:edit": "Changes your own words in the comment at the cursor: your last reply in the thread, or the comment itself if you wrote it. The time stays as it was.\n\nIn the Comments panel, `e` does the same.",
  "comment:resolve": "Resolves the comment at the cursor: takes the thread out of the note, with its reference, its footnote and the highlight Ox added (a highlight that was there before stays). Git keeps the history, and undo brings it back.\n\nIn the Comments panel, `x` resolves the selected thread.",
  "comment:next": "Moves to the next comment in the note, selecting the text it is on; after the last, it starts again from the first.",
  "comment:prev": "Moves to the previous comment in the note; before the first, it goes to the last.",
  "comment:panel": "Shows the Comments panel with the note's threads, in the order they come, and moves to it. `j`/`k` move between them, `Enter` goes to one, `r` replies, `e` edits your own remark, `x` resolves, and `Esc` goes back to the note.\n\nWhile the panel's plugin is on, live preview folds the comments' footnotes into one line at the end of the note.",
  "comment:all": "Shows every comment in the vault in the Comments panel, newest first. Type after `/` to find words, authors or notes; `Enter` opens the note at the comment, `Ctrl+Enter` in a new tab.",

  // Plugins: terminal and agents
  "terminal:open": "Opens a terminal in the vault's folder, where the Terminal plugin's options say (a split to the right by default).",
  "terminal:claude": "Opens a terminal and starts Claude Code in it. Claude Code reaches Ox through its MCP server: add it once in Settings → Agents.",
  "terminal:focus": "Moves to the terminal, opening one if there is none.",
  "terminal:send-context": "Types the open note's path, and the selected lines if any, into the last terminal, ready for a question to Claude Code.",
  "agent:show": "Shows the Agent chat panel and moves to its question box. The agent is Ox's own on a model in Ollama, or a harness such as Hermes, Claude Code or OpenCode; it looks things up with Ox's note tools and asks before changing anything.",
  "agent:new": "Starts a new conversation. With more than one agent on this computer (Ollama, Hermes, Claude Code, OpenCode…), asks which. The conversation you leave is kept in .ox/chats/, and goes on answering if it was.",
  "agent:new-with": "Starts a new conversation with an agent you pick: Ox's own on Ollama, or a harness found on this computer (Hermes, Claude Code, OpenCode, or one added in Settings → Agents).",
  "agent:history": "Opens an earlier conversation, newest first, by its title, agent, model and date; Enter opens it, Shift+Enter deletes it (asking first). Conversations are kept in .ox/chats/: synced with the vault, never committed.",
  "agent:model": "Picks the model for this conversation from a list: Ollama's models for Ox's own agent, the harness's own for Hermes, Claude Code and the like. The same as the small menu below the question box; the choice is remembered for the next conversation.",
  "agent:rename": "Renames the conversation (the title at the top of the panel and in agent:history). Double-clicking the title does the same.",
  "agent:delete": "Deletes the conversation shown, asking first: its file in .ox/chats/ is removed and a new or earlier conversation is shown.",
  "agent:stop": "Stops the agent's answer at once, even while it is waiting on its model; a request for permission still open is refused. The conversation says it was stopped.",
  "agent:ask-selection": "Shows the Agent chat ready to ask about the selected text (the selection always goes along with a question).",

  // Plugins: calendar, templates, export
  "calendar:show": "Shows the Calendar panel. Days with a daily note have dots; click a day to open its note in the active tab (Ctrl+click for a new tab).",
  "template:insert": "Picks a template (from the templates folder or `.ox/templates/`) and inserts it at the cursor, replacing any selection.\n\nPlaceholders: `{{title}}`, `{{date}}`, `{{time}}`, `{{date:YYYY-MM-DD}}`, `{{date+1d}}`, `{{yesterday}}`, `{{tomorrow}}`, `{{folder}}`, `{{path}}`, `{{selection}}`, `{{clipboard}}`, `{{prompt:Question|default}}` (asks you), and `{{cursor}}` (where the cursor goes).",
  "template:new-note": "Picks a template, asks for a name and creates a note from the template, with the cursor at `{{cursor}}` if the template has one.",
  "database:new": "Creates a database (a `.base` file, as in Obsidian Bases) for the open note's folder: a table and a cards view of its notes, with the properties they use most as columns. In a view, click a column's name to sort and use Group to group (both are saved in the base), and double-click a cell to change that property in its note. Change the filters and columns with Edit (or Ctrl+E), which shows its YAML.",
  "database:insert-block": "Inserts a `base` block at the cursor: a table of the notes in this note's folder, shown inside the note. Its YAML is a base's: `filters`, `formulas`, `properties` and `views`.",
  "kanban:new": "Creates a Kanban board (in the Obsidian Kanban plugin's format) with To Do, In Progress and Done lists, and opens it. Cards are tasks: give one a due date and it appears on the deadline timeline.",
  "kanban:timeline": "Opens the deadline timeline beside the board, showing the board's cards with dates, one lane per list. Ctrl+click a bar there to come back to its card.",
  "export:note": "Exports the open note: GitHub-Flavored Markdown, CommonMark, HTML or PDF, to your Downloads folder (or the folder in the Export plugin's options).\n\nLinks become relative links, embedded notes are copied in, callouts become alerts or quotes, and task and query blocks become lists of their results.",
  "export:gfm": "Exports the open note as GitHub-Flavored Markdown with the Export plugin's options, without asking.",
  "export:commonmark": "Exports the open note as CommonMark with the Export plugin's options, without asking.",
  "export:html": "Exports the open note as one self-contained HTML file, with images, maths and diagrams inside it. Task, query and timeline blocks are drawn as they look in the note (as pictures: nothing in them can be clicked).",
  "sendto:run":
    "Runs a program on the open note with the options kept under the program's name in its frontmatter, such as `pandoc:` with `to: revealjs` and `output: \"${this.stem}.html\"`. It runs in the note's folder, with the note's file last, after the note is saved.\n\nA command line this device has not run, or one whose options changed, is shown first: Enter runs it. Only the programs in the Send to plugin's options may run (Pandoc, unless you change them). Programs set up for every note, such as Render with Quarto, are offered too. With more than one to choose from, a list shows each with its command line: type to narrow it, Enter runs the one selected. A notice says how it went, with Open for the file it wrote and Output for what it printed.",
  "export:pdf": "Exports the open note as a PDF, printed by Chrome or Chromium. Without either, the print dialog opens so you can choose Save as PDF.",
  "quarto:render":
    "Renders the open note with Quarto (`quarto render Talk.qmd`, in the note's folder), after it is saved. Quarto reads the formats and options from the note's frontmatter; options under a `quarto:` key are passed too, as Send to passes them (`quarto: {to: pdf}`).\n\nIt goes through Send to: a command line this device has not run is shown first, and Enter runs it. A notice says how it went, with Open for the file Quarto wrote and Output for what it printed. Needs Quarto installed (or its path in the Quarto plugin's options).",
  "quarto:render-project":
    "Renders the Quarto project the open note is in: `quarto render` in the folder holding `_quarto.yml` (the nearest one above the note). Shown first the first time, as Send to does.",
  "quarto:preview":
    "Runs `quarto preview` on the open note in a terminal beside it. Quarto opens your browser and renders the note again each time it is saved. Close the terminal (or press Ctrl+C in it) to stop. Needs the Terminal plugin.",
  "lint:note":
    "Saves the note and runs the Markdown linter set in the Lint plugin's options on it (markdownlint-cli2 unless you choose another), from the vault's root, so it finds the vault's config files. Each problem is underlined on its line, with the rule and its message when you hover; the status bar counts them. The first run on this device shows the command line: Ox asks once for every note, and again if the linter's command or arguments change. Also offered in Send note to a program as Lint the note.",
  "lint:next": "Moves the cursor to the next problem the linter marked in this note, after the cursor, and says what it is. After the last, it goes back to the first.",
  "lint:previous": "Moves the cursor to the problem the linter marked before the cursor, and says what it is. Before the first, it goes to the last.",
  "lint:clear": "Takes the linter's marks off this note. They come back the next time it is linted.",
  "lint:fix":
    "Saves the note and lets the linter fix what it can in the file (its fix arguments, --fix to start with). The note shows the fixed text, and one undo takes the fixes back. Then it is linted again, to show what is left.",
  "logbook:init":
    "Makes a folder a logbook: its `.logbook/` folder, with the config and, if you pick a starter pack (biologics, ml), the pack's kinds of entity and entry. Records go in the folder from then on, under the logbook's rules: an entity's identity never changes, a sealed entry never changes or goes, and links in sealed entries are kept from breaking. The same as `ox logbook init`.",
  "logbook:new-entity":
    "Makes a new entity (a thing the logbook keeps entries about: a clone, a lot, a dataset) in the open note's logbook, or one you pick. Choose its kind, then give its identity, the keys that make it what it is, as YAML on one line (`{batch: B12}`): it never changes afterwards, and two entities with the same identity are refused. A name is optional. The new record opens, with its bar above it.",
  "logbook:new-entry":
    "Makes a new draft entry (a record of something done: an assay, a run, a note). With an entity open, the kinds offered are those about such an entity, and the entity is its subject. When the logbook has an entry of the kind already, it offers to start from the newest: its parameters and protocol, not its subjects or results. Write the entry, add results, attach files (`logbook:attach`), then seal it (`logbook:seal`).",
  "logbook:derive":
    "Makes a new entity derived from the open one: a mutant of a clone, a lot of a construct. Choose how it is derived (the kind's relations: humanized_from, matured_from…), then edit the identity, which starts as the parent's: it must differ from it. Its `derived_from` names the parent, so the parent's log can include what is derived from it.",
  "logbook:seal":
    "Seals the open draft entry, after asking: its status becomes sealed and it never changes again, in Ox or by any tool (the gate refuses such a commit). Sealing is refused while the entry has errors; links in it must be by ID (`[[VHH-…]]`), so renames never touch it. To correct a sealed entry, make one that supersedes it (`logbook:supersede`). When the logbook names a timestamp authority, sealing also asks it for the entry's token, and the bar shows when it was timestamped; offline, the token is asked for at the next commit.",
  "logbook:timestamp":
    "Asks the timestamp authorities the logbooks name (`[timestamps] authorities` in `.logbook/config.toml`) for the tokens of the sealed entries still waiting for one: those sealed offline, or while an authority could not be reached. A token is an RFC 3161 timestamp: a signature by an outside authority that the entry existed, as sealed, at that time. It goes in `.logbook/timestamps/` and never changes; `ox logbook verify` checks it. A commit asks for waiting tokens too. The same as `ox logbook timestamp`.",
  "logbook:supersede":
    "Corrects the open sealed entry: asks why, then makes a new draft entry that starts as a copy of it (its kind, subjects, parameters, results and text), whose `supersedes` names the old one and gives the reason. Fix it and seal it; once it is sealed, the old one shows as superseded, in its bar and in every log.",
  "logbook:attach":
    "Attaches a file you choose to the open draft entry. The file goes into the logbook's blob store, named by its SHA-256 (`sha256:…`), and the entry names it; a CSV file can be the entry's result table instead. A sealed entry's files never change, since their names are their contents' hashes. Click a file in the record bar, or a `sha256:` link, to see it.",
  "logbook:copy-id":
    "Copies the open record's ID (`VHH-01J…`). A link by ID (`[[VHH-01J…]]`) never breaks, whatever the record's file is called; a sealed entry must link that way.",
  "logbook:log":
    "Shows the Log panel. For an entity: its entries, newest first, with their results, and, as deep as you choose, the entries about what was derived from it. For any other note: the notes that link to it from their properties (a meeting note's `project: \"[[Alpha]]\"`), as the log of the project. Middle-click or Ctrl+click opens an entry in a new tab.",
  "logbook:lineage":
    "Shows the local graph of the open record with only its `derived_from` and `produced_by` links: where an entity came from and what came from it.",
  "logbook:matrix":
    "Opens the Matrix: entities by measures, each cell the latest sealed value (KD, Tm), a click away from the entry it came from. Choose the kinds of entity and entry, the measures and a tag; Copy CSV copies the table. A `logbook-matrix` block shows the same in a note.",
  "logbook:import":
    "Opens the Plate import view: a plate export (CSV or TSV, or a spreadsheet: XLSX, XLS, ODS) made into a draft entry of a kind with a result table, such as a binding run. Choose the file, from the disk or the vault; Ox finds the header row and guesses which column is the subject and which are measures from their names, and shows each column with its first values and what it is taken as, to change. Subjects are found by ID or by their label in the logbook. Problems are named by row and column; fix the file, or leave out the rows that have them. The entry gets its subjects, the table of results, and the file itself attached, as where the values came from. `ox logbook import` does the same from a terminal.",
  "lint:terminal":
    "Runs the linter on the note's folder or the whole vault (you choose) in a terminal beside the note, for a report on many notes. Each note's path and line in the report is a link: click it to open the note at that line. Needs the Terminal plugin.",
  "lint:write-config":
    "Writes .markdownlint.jsonc at the vault's root, a starting config for markdownlint-cli2 and rumdl that turns off the rules that clash with notes (tags at the top, a title in the frontmatter, long lines, HTML, bare URLs, depth tags in tables), with a comment on each. Never written over a linter config the vault has.",
};
