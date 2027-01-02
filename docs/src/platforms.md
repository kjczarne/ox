# Where Ox runs

Ox runs the same editor and the same core in three ways:

- **App window or browser:** `ox VAULT` opens Ox in a Chrome or Chromium app window, and `ox serve` serves it to any browser on the same computer. See [Install and run](install.md).
- **Desktop app:** `ox-desktop`, a native window (Tauri, WebKitGTK on Linux) with the core inside it. See [The desktop app](install.md#the-desktop-app).
- **Android:** an app for phones and tablets, installed by hand. See [Ox on Android](android.md).

Most of Ox is plain code over files and works the same everywhere. What differs is what needs programs beside Ox (Chrome, Zotero, Jupyter, a shell) or a large screen and a keyboard.

## Feature parity

**Yes**: works. **No**: not on this platform (the reason follows). **Planned**: agreed, being built. **Proposed**: written up, not agreed yet.

On Android, *Yes* means the same core and the same editor as on the desktop. Checked on an Android 16 emulator: choosing the vault, reading and editing notes with the on-screen keyboard, saving into the vault's folder, and changes made by another app showing when Ox comes back.

| Feature | App window, browser | Desktop app | Android |
| --- | --- | --- | --- |
| Editing, live preview, maths, callouts | Yes | Yes | Yes |
| Mermaid diagrams, with a theme, look and layout ([Mermaid diagrams](views.md#mermaid-diagrams)) | Yes | Yes | Yes |
| Vim mode and the vimrc | Yes | Yes | Yes: off by default (on-screen keyboard), can be switched on |
| HTML blocks and `.html` notes, sandboxed | Yes | Yes | Yes |
| Links, embeds, renames | Yes | Yes | Yes |
| Links to web pages, mail and Zotero ([Links](links.md#links-out-of-the-vault)) | Yes, in a new browser tab | Yes, in the default browser, mail app or Zotero | Web pages and mail, in the phone's apps; not yet from inside HTML notes and query views |
| Wide tables scroll sideways ([Tables](tables.md#wide-tables)) | Yes | Yes | Yes, with a sideways swipe |
| Editing table cells in place ([Tables](tables.md#editing-cells-in-place)) | Yes | Yes | Yes: tap a cell, and press and hold for the menu. Tab and the arrow keys need a keyboard; Enter moves down |
| A table in a tab of its own, depth tags and all ([Tables](tables.md#a-table-in-a-tab-of-its-own)) | Yes | Yes | Yes: the ▦ button shows without hovering; tap a cell to edit it, use the buttons above the grid to add and delete rows and columns, and drag a row or column by its handle with a finger (a tap on a handle opens its menu) |
| Pasting images into a note ([Pasting images](editing.md#pasting-images)) | Yes, screenshots, images copied from a page and image files copied in a file manager | Yes, the same: the app reads a file manager's copy from the clipboard itself, as WebKitGTK does not show it to the page | Not checked yet: the same code, if the keyboard's clipboard hands Ox the image |
| Panes, tabs and sidebars | Yes | Yes | One pane with its tabs, and the sidebars as drawers |
| Zooming a pane ([Panes](panes.md#zooming-a-pane)) | Yes | Yes | No: the one pane fills the screen already |
| Panels in tabs: a sidebar panel moved into a pane as a tab that does not close, and back ([Panes](panes.md#panels-in-tabs)) | Yes | Yes | Yes: by the commands, as the phone does not drag tabs |
| Hotkeys and the command palette | Yes; the browser keeps Ctrl+W, Ctrl+T and Ctrl+N | Yes | The palette and a bar along the bottom; hotkeys with a keyboard attached |
| Workspaces (saved layouts) | Yes | Yes | Yes; the phone keeps a layout of its own |
| Settings | Yes, in the vault (`.ox/config.toml`) | Yes, in the vault | The vault's, with the editor's and appearance settings kept per device |
| Backlinks, graph, tags, outline | Yes | Yes | Yes, in the drawers |
| Search and replace | Yes | Yes | Yes |
| Daily notes and templates (with Jinja) | Yes | Yes | Yes |
| Notes from templates made by agents over MCP (`new_note_from_template`, [Claude Code and MCP](mcp.md)) | Yes | Yes | No: Claude Code does not run on the phone |
| Tasks, queries, deadline timeline ([Deadline timeline](timeline.md)) | Yes | Yes | Yes |
| Task dependencies: suggestions and commands for writing them, the task editor's Waits for and Blocks, checks for unknown and shared IDs and loops, a critical path (P20) | Yes | Yes | Yes |
| Waiting tasks pushed along when a task moves later on the timeline or in the task editor (P20) | Yes; Shift+drag moves one task alone | Yes, the same | Yes, by the setting alone, as a finger has no Shift |
| A task graph: in the task editor, with Back and Forward, and as a Graph layout in the Deadlines tab and in `timeline` blocks (P20) | Yes | Yes | Yes: laid out top to bottom at phone width, panned and zoomed with a finger |
| Reminders on tasks, `[remind:: …]` ([Reminders](reminders.md)) | Yes, while Ox is open: a notice in Ox, and from the system once the browser allows it | Yes, while Ox is open: a notice in Ox and from the system | A notice in Ox while it is open; not from the system yet, as Android's webview has no web notifications |
| Kanban boards, databases (Bases) | Yes | Yes | Yes |
| Depth (3DMD) | Yes | Yes | Yes |
| Citations from a `.bib` or CSL JSON file | Yes | Yes | Yes |
| Banners: an image across the top of a note ([Banners](banners.md)) | Yes | Yes | Yes; the image is not dragged with a finger: set `banner_y` in the frontmatter |
| Citations from Zotero's database | Yes | Yes | No: Zotero does not run on the phone; export a `.bib` file with Better BibTeX instead |
| Notebooks: open, edit, saved outputs, widgets from their saved state | Yes | Yes | Yes |
| Notebooks: running cells, live widgets | Yes, with Jupyter kernels installed | Yes, with Jupyter kernels installed | No: no Jupyter kernels on the phone |
| Export to Markdown and HTML | Yes | Yes | Yes |
| Export to PDF | Yes, with Chrome or Chromium installed | Yes, with Chrome or Chromium installed | No: it prints with Chrome |
| Send a note to a program with options from its frontmatter, or to one offered for every note, picked from a list ([Sending a note to a program](send-to.md)) | Yes, with the program installed on the computer serving Ox | Yes, with the program installed | No: the phone runs no other programs |
| `.qmd` files as notes | Yes | Yes | Yes |
| Quarto and Pandoc syntax in notes: fenced divs, Quarto callouts, attributes, cross-references, shortcodes, tabsets | Yes | Yes | Yes |
| Rendering with Quarto | Yes, with Quarto installed on the computer serving Ox | Yes, with Quarto installed | No: Quarto does not run on the phone |
| Previewing with Quarto | Yes, with Quarto installed and the Terminal plugin on | Yes, with Quarto installed and the Terminal plugin on | No: no Quarto and no terminal on the phone |
| Running `.qmd` cells; `#\| eval: false` | Yes, with Jupyter kernels installed | Yes, with Jupyter kernels installed | No: no Jupyter kernels on the phone; saved outputs show |
| Notebook outputs in exports, embeds of a cell by its label, converting notebooks and notes | Yes | Yes | Yes (exports in Markdown and HTML, as above) |
| Tags registry and frontmatter schemas | Yes | Yes | Yes |
| Agent chat (Ollama) | Yes | Yes | Yes, with Ollama on another computer, its address in the plugin's settings (checked on the emulator against a stand-in) |
| Agent chat: turns that end with a reason, re-attaching after a reload ([Agent chat](agent-chat.md#when-an-answer-stops-early)) | Yes | Yes | Yes |
| Agent chat: conversations kept in `.ox/chats/`, the history ([Agent chat](agent-chat.md#conversations)) | Yes | Yes | Yes |
| Agent chat: harnesses (Hermes, Claude Code, OpenCode, any ACP agent) over the Agent Client Protocol ([Agent chat](agent-chat.md#harnesses-hermes-claude-code-opencode)) | Yes: they run on the computer serving Ox | Yes | No: the harnesses do not run on the phone; a harness's conversation synced from a computer opens read-only |
| Agent chat: notes-only conversations with Ox's own agent, which sees only the notes you choose (P21) | Yes | Yes | Yes: Ox limits the tools itself |
| Agent chat: notes-only conversations with a harness, in a sandbox that hides the vault (P21) | Yes: Linux with bubblewrap, on the computer serving Ox; refused elsewhere, and for Hermes, whose tools run in its gateway | Yes: Linux with bubblewrap; refused on macOS and Windows, and for Hermes | No: the harnesses do not run on the phone |
| MCP server for Claude Code | Yes | Yes | No: Claude Code does not run on the phone |
| Terminal | Yes | Yes | No |
| Changes from other apps | Yes, as they happen | Yes, as they happen | Yes: read again when the app comes back to the front, and every minute |
| Opening files and links in other apps | Yes | Yes | Not yet |
| Syncthing plugin: sync status, scans after saves, conflict copies ([Syncing with Syncthing](syncthing.md)) | Yes: Syncthing's address and key read from its settings on the computer | Yes, the same | Yes: its API key set in the plugin's options; its status at the foot of the Files drawer, conflicts compared in one column; `syncthing:open` cannot open the Syncthing app yet |
| Git plugin: status, sync, commit, pull and push, changed files and conflicts ([Syncing with Git](git.md)) | Yes, through the `git` program (your own credentials), or Ox's own Git where it is missing | Yes, the same | Yes, through Ox's own Git (libgit2): SSH remotes with the phone's own key, HTTPS ones with a token in the plugin's options |
| Cloning a repository from the welcome screen ([Cloning a repository](git.md#cloning-a-repository), P27) | No: `ox` opens a folder that is there; clone with `git` | Yes, through the `git` program, or Ox's own Git where it is missing | Yes, through Ox's own Git, over SSH or HTTPS |
| Git over SSH with a key of the device's own (`git:ssh`, [SSH keys and servers](git.md#ssh-keys-and-servers), P27) | Yes, where the `git` program is missing; with it, your own keys | Yes, the same | Yes; Ed25519 only |
| Finding the vault among Syncthing's folders on the welcome screen ([Setting it up](syncthing.md#setting-it-up), P27) | No: there is no welcome screen | Yes: Syncthing's key read from its settings on the computer | Yes, with its API key |
| Git: several repositories in folders of the vault, or one folder of a repository ([Several repositories](git.md#several-repositories)) | Yes | Yes | Yes, each with its own token in its options; each put on the phone once with a Git app or copied |
| Git panel: each repository's buttons, commit box, changes, conflicts and last commits ([The Git panel](git.md#the-git-panel)) | Yes, in the right sidebar | Yes, the same | Yes, in the Panels drawer |
| `ox gitignore`: `.ox/.gitignore` for each machine's own files, kept up to date, and the ones Git already tracks ([Files Ox uses](files.md#in-git)) | Yes | Yes, with the `ox` command line built beside it (`make`) | No: there is no command line on the phone. Ox's Git leaves these files out by itself there; run `ox gitignore` once on a computer for the `git` program |
| Quick capture into an inbox, and reviewing it ([Capture and review](inbox.md)) | Yes: the capture box (Alt+C), `ox capture` and the review | Yes: also `ox-desktop --capture`, a small window for a GNOME keyboard shortcut. A file copied in a file manager pastes into the box, read from the clipboard by the app | Yes: also from other apps' Share menu, the launcher's Capture and Review shortcuts, and a photo from the camera (sharing a picture and the camera not checked yet) |
| Review reminders ([When a review is due](inbox.md#when-a-review-is-due)) | Yes: the status bar, and a notice and a notification while Ox is open | Yes, the same | Yes: a notification from the system at the review time, whether Ox is open or not |
| Who wrote what: a note's history, who wrote each line, `.mailmap`, agents named in commits ([Who wrote what](authorship.md)) | Yes: history and lines need the note in a repository the Git plugin syncs; agents' changes are recorded without Git | Yes, the same | Yes, through Ox's own Git; with no hover, a tap on a line of the gutter shows what its commit changed |
| Comments in Markdown notes, HTML notes (in their source) and notebooks' Markdown cells, a Comments panel, agents' comments over MCP ([Comments](comments.md)) | Yes | Yes | Yes: the panel in the Panels drawer; with no hover, a tap on a comment's marker shows its thread there |
| Comments on code: a notebook's code cells and a paired note's code blocks, kept in the cell's metadata ([Comments](comments.md#notebooks-and-code)) | Yes | Yes | Yes |
| Assignees, estimates and people: queries, the task editor, timeline lanes by person ([Team planning](team.md)) | Yes | Yes | Yes |
| GitHub Projects and issue searches as task sources, edited both ways, with a project board ([GitHub Projects](github.md)) | Yes: a token, or the `gh` program's | Yes, the same | Yes: a token in the plugin's options, as the `gh` program is not there; each device keeps its own copy |
| The Team tab: load against capacity, a queue with a forecast, triage ([Team planning](team.md#the-team-tab)) | Yes | Yes | Yes: Load shows one person at a time, checked at phone size in Chrome |
| Microsoft Planner's basic plans as a task source beside GitHub (P19) | No: shelved, not to be built until further notice | No, the same | No, the same |
| Links by ID, and links in the frontmatter (Obsidian's `"[[…]]"` properties and keys of IDs), typed by their key in backlinks and the local graph (P15) | Yes | Yes | Yes: the same core and editor, not yet checked on the phone |
| Checks on save; sealed notes and locked keys: read-only, saves refused, and renames, moves and trashing refused where they would change a sealed note's links (P15) | Yes | Yes | Yes: the same core and editor, not yet checked on the phone |
| Logbook: strict schemas, the gate's checks on save, sealed entries, renames and trashing refused where they would change a sealed entry, all kept with the plugin off; new entities and entries, and sealing, with it on or with `ox logbook` (P15) | Yes | Yes | No: Android is left out of P15 for now. The rules are the core's, so they hold there too, unchecked |
| Logbook views: an entity's log (and any note's, by date), lineage in the local graph, the results matrix, `logbook` and `logbook-matrix` blocks (P15) | Yes | Yes | No: Android is left out of P15 for now |
| Logbook tools for agents over MCP: kinds described, an entity's log, the matrix, entries drafted and sealed as the agent, for you ([Claude Code and MCP](mcp.md#logbooks), P15) | Yes | Yes | No: Claude Code does not run on the phone |
| A logbook shared through Git: the gate before each commit and push in the Git panel, through either backend, with a refusal's reasons listed by rule; Git hooks and a CI job with `ox-gate` ([Sharing a logbook through Git](logbook.md#sharing-a-logbook-through-git), P15, phase B) | Yes | Yes | No: Android is left out of P15 for now. The gate is the core's, and runs through libgit2 as Android's Git does, so it holds there too, unchecked on the phone |
| A logbook's trusted timestamps: a token asked for when an entry is sealed, the waiting ones at each commit or with `logbook:timestamp`, and shown in the record bar ([Timestamps and signatures](logbook.md#when-and-by-whom-timestamps-and-signatures), P15, phase B) | Yes | Yes | No: Android is left out of P15 for now. Checking a token's signature needs the `openssl` program |
| Signed commits in a repository that holds a logbook, and `ox logbook verify` over its history (P15, phase B) | Yes | Yes | No: Android is left out of P15 for now. With the library backend, SSH keys only |
| A logbook's blob store kept by Git LFS (`ox logbook lfs`), and its commit refused without it ([Files in Git](logbook.md#files-in-git-git-lfs), P15, phase B) | Yes, with the git program backend and `git-lfs` | Yes, with the git program backend and `git-lfs` | No: the library backend, the phone's, has no Git LFS |
| A logbook's plate import: a CSV or TSV file or a spreadsheet (XLSX, XLS, ODS) as a draft entry with its result table, in the Plate import view or with `ox logbook import` ([Importing a plate export](logbook.md#importing-a-plate-export), P15, phase B) | Yes | Yes | No: Android is left out of P15 for now. The reader is the core's, built for the phone too, unchecked there |
| Linting a note with a command-line Markdown linter, its problems marked on the note, and fixing it ([Linting notes](lint.md)) | Yes, with the linter installed on the computer serving Ox | Yes, with the linter installed | No: the phone runs no other programs |
| Linting a folder or the vault in a terminal, its `file:line` links opening the note ([Linting notes](lint.md#a-folder-or-the-vault-in-a-terminal)) | Yes, with the linter installed and the Terminal plugin on | Yes, the same | No: no linter and no terminal on the phone |
| Outside plugins from `.ox/extensions/`, with full access, each allowed on the device first ([Plugins of your own](plugins.md)) | Yes | Yes | Yes: allowed on the phone itself. A plugin that needs programs, or a wide window, does not work there |
| `ox plugin` commands and the skill for writing plugins ([Command line](cli.md#plugins)) | Yes | Yes, with the `ox` command line built beside it | No: there is no command line on the phone |
| Builds that leave out chosen plugins ([A lighter build](install.md#a-lighter-build), P23) | Yes (`make ox`) | Yes (`make desktop`) | Yes (`make android`) |
| [Flashcards](flashcards.md): writing cards in notes, reviewing them with spaced repetition, decks, cramming and statistics | Yes | Yes | Yes: offline, with large grade buttons and, if switched on, swipes |
| A daily reminder that [flashcards](flashcards.md) are due | Yes: while Ox is open | Yes: while Ox is open | Yes: a notification from the system, whether Ox is open or not |
| Definition lists, spans (`[text]{.class}`) and sound (`![[word.mp3]]`) drawn in notes ([Quarto](quarto.md#spans)) | Yes | Yes: sound needs the system's GStreamer plugins for its format | Yes |
| Converting Anki packages to [flashcards](flashcards.md#anki) and back, with Refinery, a separate program | Yes | Yes | No: a command-line program, and the phone runs no other programs. Converted notes sync to it |
| Metadata on a note's sections, in a `meta` block under a heading ([Metadata on sections](sections.md)) | Yes | Yes | Yes |
| [Calendar](calendar.md) views of a day, 3 days, 5 days and a week, with events from list items, notes and sections of notes, and times on tasks | Yes | Yes | Yes: day and 3 days first; the month shows dots, with the selected day's items below |
| Late and coming-up tasks under today, a list by day, and a calendar block in notes | Yes | Yes | Yes |
| Moving, resizing and making calendar items by dragging | Yes | Yes | Yes: press and hold a box to drag it, tap it for handles |
| The day's meetings as headings in a new daily note, or its events as a work log, from its template | Yes | Yes | Yes |
| Reminders of events | Yes: while Ox is open | Yes: while Ox is open | Yes: a notice in Ox while it is open, as for tasks |
| [Calendars from Outlook or Google](calendar.md#calendars-from-outlook-google-and-elsewhere) shown read-only, with notes on their meetings | Yes: added on each device, as the address is a secret | Yes: the same | Yes: the same; fetched while Ox is open |
| `.ics` files imported and exported | Yes | Yes | Yes |

The vault itself is the same folder everywhere; Ox keeps nothing about your notes outside it except, on Android, the settings for that device, and on every device how to reach Syncthing there, its Git token and its SSH key.
