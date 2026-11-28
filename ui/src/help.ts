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
  "pane:close": "Closes the active pane and its tabs.",
  "pane:close-others": "Closes every pane except the active one.",
  "pane:toggle-pin": "Pins or unpins the active pane. A pinned pane keeps its note: links followed from it open in another pane. Ox pins today's daily note on the left at startup.",
  "pane:focus-left": "Moves to the pane on the left.",
  "pane:focus-right": "Moves to the pane on the right.",
  "pane:focus-up": "Moves to the pane above.",
  "pane:focus-down": "Moves to the pane below.",
  "pane:focus-next": "Moves to the next pane, in order.",
  "tab:new": "Opens an empty tab in the active pane, pinned or not. The next note you open goes into it.",
  "tab:close": "Closes the active tab.",
  "tab:close-others": "Closes the other tabs in the active pane.",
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
  "sidebar:reset": "Puts every panel back where it started: Files and Search on the left with the Calendar below, Outline, Backlinks, Graph, Tags and Agent on the right.\n\nTo arrange panels yourself, drag a panel's tab to another sidebar, or to the foot of a sidebar to open a second section below.",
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
  "notebook:unpair": "Makes a paired note's outputs notebook (the .ipynb beside it) a notebook of its own: it stops following the note, shows in the switcher and search, and can be edited. Run from the note or from the notebook.",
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
  "timeline:open": "Opens the Deadlines view: open tasks as bars from their start or scheduled date to their due date. Drag a bar to reschedule (with Undo); dependencies show as arrows.",
  "timeline:insert-block": "Inserts a `timeline` block at the cursor: a deadline timeline around the note's date, as used in daily notes.",

  // Plugins: terminal and agents
  "terminal:open": "Opens a terminal in the vault's folder, where the Terminal plugin's options say (a split to the right by default).",
  "terminal:claude": "Opens a terminal and starts Claude Code in it. Claude Code reaches Ox through its MCP server: add it once in Settings → Agents.",
  "terminal:focus": "Moves to the terminal, opening one if there is none.",
  "terminal:send-context": "Types the open note's path, and the selected lines if any, into the last terminal, ready for a question to Claude Code.",
  "agent:show": "Shows the Agent chat panel and moves to its question box. The agent runs on a model in Ollama and looks things up with Ox's note tools.",
  "agent:new": "Starts a new conversation with the agent.",
  "agent:stop": "Stops the agent's answer.",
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
  "export:pdf": "Exports the open note as a PDF, printed by Chrome or Chromium. Without either, the print dialog opens so you can choose Save as PDF.",
};
