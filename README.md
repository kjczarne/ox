<img src="assets/logo/ox-mark.svg" alt="The Ox logo: an aurochs head" width="96">

# Ox

A keyboard-first editor for a folder of Markdown and HTML notes, built to replace Obsidian for daily work, and to keep strict, auditable records in chosen folders (logbooks). The goals, requirements and milestones are in [memory/DESIGN_DOC.md](memory/DESIGN_DOC.md).

This version covers milestones **M1** (editor and navigation), **M2** (rendering), **M3** (daily work) and **M4** (schemas and agents). It opens an existing Obsidian vault in place, without migrating anything.

**The user guide** is in [docs/src](docs/src/SUMMARY.md); `make docs` builds it as a website in `target/docs/` (`make docs-serve` to browse it with live reload). This README is the project overview.

## Status against the design doc

| Area | In this version | Requirements |
| --- | --- | --- |
| Editing | CodeMirror 6 with full Vim mode; a vimrc with `map`/`nmap`/`imap`/`vmap`/`noremap`, `exmap` to Ox commands; folding by heading and list; `[[` completion for notes, aliases, `#headings` and `#^blocks`; a pasted image, or an image file copied in a file manager, is saved where Obsidian would put it (`Pasted image …png`, in the attachment folder) and embedded at the cursor | OX-1, OX-2, OX-4, OX-5 |
| Live preview | Formatting, links, tags, callouts, KaTeX math, Mermaid, tables, images, embeds and checkboxes render in place; the lines or blocks under the cursor show source. Source view and reading view are one key away | OX-3 |
| Tables | Wide tables scroll sideways instead of squeezing their columns. In live preview a cell is edited where it is (click it, or `table:edit`), with Tab, Enter and the arrow keys moving between cells; the table's text is lined up underneath as Obsidian's table editor writes it, rewriting only the lines that change. Commands and a right-click menu insert, delete, move and align rows and columns. A table can also be edited in a tab of its own (▦, `table:tab`), every row and depth tag as written, with a Depth column for the tags after rows; there rows and columns are dragged by their handles, or moved with Shift and an arrow | OX-82–84, OX-109, OX-132 |
| Code-block renderers | `tasks`, `query`, `timeline`, `mermaid` and `math` blocks render; other languages show as highlighted code (`dataviewjs` as JavaScript) | OX-6 |
| HTML | HTML blocks in Markdown and `.html` notes render in sandboxed iframes, mounted only near the viewport, with heights cached by content hash; scripts only after opt-in. `![[report.html]]` embeds one | OX-8, OX-9, OX-10 |
| Links | Rename and move update wikilinks and Markdown links across the vault; follow links by clicking them, or with Alt+Enter or `gf`; an embedded image opens in a tab with a middle-click or Ctrl+click, and its right-click menu opens it in a split, the default app or the file tree | OX-4, OX-21 |
| Navigation | Split panes, tabs you drag to reorder or onto half of a pane to split it, pinned panes, a pane zoomed to fill the window and back (Alt+Z, as in tmux), focus by direction, back and forward (buttons in each tab bar, Alt+arrows, mouse buttons), quick switcher, command palette with help for every command, outline, file tree | OX-12, OX-14 to OX-17, OX-21, OX-85–86 |
| Sidebars | Panels as tabs in sidebars of one or two sections; drag panels between sections and sidebars; hide either sidebar with buttons or commands; the arrangement is saved with the workspace. Any panel moves into a pane as a tab that does not close (the Agent chat beside your notes), and back to its sidebar by dragging or a command ([docs/src/panes.md](docs/src/panes.md#panels-in-tabs)) | OX-12, OX-128 to OX-131 |
| Workspaces | Save, load and delete named layouts; the default layout pins today's daily note on the left | OX-13 |
| Hotkeys | Every action is a command with a stable ID; `.ox/keymap.toml`; Obsidian's `hotkeys.json` is imported automatically; conflicts are reported | OX-16 |
| Backlinks, graph, tags | Linked and unlinked mentions; a local graph to depth 3, filtered by tag or folder; a nested tag tree with counts | OX-18, OX-19, OX-31 |
| Daily notes, templates | Today, previous and next (including notes filed in subfolders); a month calendar in the sidebar; a Templates plugin: insert, new note from a template, folder templates, `{{title}}`, `{{date}}` and `{{time}}` with formats and date arithmetic, `{{prompt:…}}`, `{{cursor}}`, `{{selection}}` and more. Templates with `ox-template: jinja` use Jinja: conditions, loops, includes and macros, questions and choices, and the vault's notes, tasks and queries | OX-22, OX-23, OX-52–55 |
| Tasks | Every task is indexed in the Tasks emoji format or the Dataview format your vault uses; `tasks` blocks accept the Tasks query language; complete, reschedule and edit from results; recurring tasks get their next occurrence | OX-24 to OX-27 |
| Queries | `query` blocks: a Dataview-like language over notes, tasks, fields, tags and links, with a sandboxed `VIEW` script for custom HTML | OX-24, OX-28 |
| Deadline timeline | A `timeline` block for the daily note and a Deadlines tab: bars from start to due, lateness, lanes, finished work, recurrences, dependency arrows; drag or use keys to reschedule, with Undo. The tab also shows the same tasks as a month calendar, and each layer says how many tasks it has | OX-29, OX-87–88 |
| Reminders | `[remind:: 2026-12-10 09:00]` on a task: when the time comes (Ox open), a notice with Open, Done and Snooze, and a notification from the system in the desktop app and browsers (not yet on Android); set from the task editor or `reminders:set` with times such as `2h` or `tomorrow 9am`; a recurring task's reminder moves with its date ([docs/src/reminders.md](docs/src/reminders.md)) | OX-89–91 |
| Capture and review | A thought, a task or a picture into an inbox folder, a note per capture, from anywhere: `capture:quick` (Alt+C), `ox capture`, `ox-desktop --capture` for a desktop shortcut, the MCP `capture` tool, and Android's Share menu and launcher shortcut. A weekly review (`review:inbox`) goes through the inbox, chosen folders and old daily notes' open tasks, one key per item: a task in a note with a date, done or cancelled into the day's Work Log (an old task: marked where it is), moved under a heading, a note of its own, skipped or deleted; parts of an item go separately, and everything can be undone. The status bar counts what waits and says when a review is due, with a notification from the system (on Android, whether Ox is open or not) ([docs/src/inbox.md](docs/src/inbox.md)) | OX-100 to OX-103 |
| Comments | Remarks on a note's words, kept in the note as footnotes labelled `c1`, `c2`… with who wrote them and when (`==words==[^c1]`, `[^c1]: **Name**, 2026-12-07 14:03: …`, replies indented under them), so Obsidian shows them too; HTML notes in Pandoc's footnote markup, a notebook's Markdown cells at the cell's end. `comment:add` on the selection or at the cursor, reply, edit your own, resolve (the reference, footnote and Ox's highlight go; undo brings them back), next and previous. In live preview, the words in their author's colour with a marker of their initials, the thread on hover, the footnotes folded; ordinary footnotes as superscripts. A Comments panel with the note's threads or the vault's, newest first. Agents comment and reply through MCP, and resolve only if allowed; exports leave comments out unless kept ([docs/src/comments.md](docs/src/comments.md)) | OX-104 to OX-108 |
| Settings, plugins | A Settings dialog (`Mod+,`) for editor options, appearance (fonts, text and heading sizes, and each theme's colours down to the heading levels) and plugins; each plugin can be switched on and off and configured, stored in `.ox/config.toml` | part of OX-7 |
| Databases | Obsidian Bases: `.base` files, `base` blocks and embeds open as tables and cards, with filters, formulas, sorting and grouping evaluated by the core in Bases' expression language; sorting, grouping and frozen columns (which stay in view as a wide table scrolls sideways) are saved into the base from the view, and property cells are edited in place, written to each note's frontmatter | beyond the design doc |
| Kanban | Boards in the Obsidian Kanban plugin's format (read and written unchanged): drag cards and lists, complete lists, due dates; cards are tasks on the deadline timeline, and a board opens the timeline with one lane per list | beyond the design doc |
| Depth (3DMD) | [3DMarkdown](https://github.com/kjczarne/3dmd) depth tags: a tab shows a note at a level of detail (deeper blocks and text hidden, Alt+D), exports and agents' `read_note` work at a depth, `.3dmd` files are notes; rendering tested against the reference implementation | OX-47–51 |
| Citations | References from Zotero (read from a copy of its database, with Better BibTeX's keys) or a `.bib` or CSL JSON file: `[@key]` and `[[@key]]` links show as formatted citations (APA, or any CSL style), with the reference and abstract on hover; `[@` and `[[@` complete from the library; following one makes its literature note from the Citations plugin's template; citations are backlinks; exports format them with a bibliography, or write Pandoc citations and a CSL JSON file | OX-56–60 |
| Banners | An image across the top of a note, edge to edge, from the frontmatter Obsidian's Banners plugin writes (`banner: "![[image.jpg]]"`, `banner_y` for which part shows); drag the image to move the crop, written back into `banner_y`; add, remove and lock from the palette ([docs/src/banners.md](docs/src/banners.md)) | OX-79 to OX-81 |
| Notebooks | Jupyter notebooks (`.ipynb`) are notes: Markdown cells with links, tags, tasks and headings; code cells with their saved outputs (text, pandas tables, images, Plotly charts); edited as one document with cell commands, and saved back cell by cell in the file's own layout; outputs are searchable. Cells run in your installed Jupyter kernels (Ctrl+Enter, Shift+Enter, run all, interrupt, restart), with outputs streaming in and saved into the notebook. A Markdown note with `jupyter:` in its frontmatter runs too: its Python blocks are cells, its outputs go in a notebook beside it that Ox keeps (`_Report.ipynb`: out of the switcher and search, moved and trashed with the note), and edited blocks show *code changed* ([memory/NOTEBOOKS.md](memory/NOTEBOOKS.md)). Exports carry the outputs, with Quarto's `#\|` options (`echo`, `output`, `include`, `eval`); a labelled cell's outputs embed in any note (`![[Analysis.ipynb#^fig-load]]`); a notebook converts to a note with its outputs beside it, and back. ipywidgets work as in JupyterLab (sliders, `interact`, Output widgets, linked widgets), anywidgets such as Plotly's `FigureWidget` in sandboxed frames, and widget state is saved in the notebook so widgets show without a kernel | OX-115 to OX-121; widgets OX-61 to OX-63 |
| Export | A note as GitHub-Flavored Markdown, CommonMark, self-contained HTML (typeset maths, drawn diagrams, embedded images, and task, query and timeline blocks drawn as in the note) or PDF (printed by headless Chrome), from the app or `ox export`; Obsidian syntax and query blocks become plain Markdown; notebooks and notes that run export with their outputs | OX-11 |
| Send to | Run Pandoc (or another program you allow) on a note with the options kept under its name in the frontmatter (`pandoc: {to: revealjs, output: "${this.stem}.html"}`), in the note's folder: from the app (`sendto:run`), `ox send-to` or agents (`send_to`); a command line new to this device is shown first. Programs set up for every note (Quarto's render, a linter) are offered beside the note's own, picked from a list with their command lines ([docs/src/send-to.md](docs/src/send-to.md)) | OX-110 to OX-114, OX-133 |
| Quarto | `.qmd` files are notes ([docs/src/quarto.md](docs/src/quarto.md)), and Quarto's and Pandoc's syntax works in every note: braced code cells, attributes, fenced divs and callout divs, cross-references (`@fig-growth` as "Figure 1", completed from the note's labels), shortcodes (`include` as a link, `embed`, `meta`, `kbd`, `video`), drawn in live preview and HTML exports. The Quarto plugin renders a note or its project with `quarto` through Send to's approvals, previews it in a terminal, and draws `{{< var >}}` and tabsets. A `.qmd` with code cells runs in a Jupyter kernel for its language, outputs in `_Talk.ipynb` | OX-122 to OX-127 |
| Lint | A command-line Markdown linter (markdownlint-cli2, rumdl, or another you install) on the open note, its problems marked on their lines and counted in the status bar, next and previous, fixed with one undo to take the fixes back, on save if you like; a starting `.markdownlint.jsonc` with the rules that clash with notes off; a folder or the vault in a terminal, whose `path:line` links open the note. Through Send to: asked once on this device ([docs/src/lint.md](docs/src/lint.md)) | OX-134 to OX-138 |
| Search | Full-text search with `tag:`, `path:`, `file:`, `kind:` and `field=value` filters, ranked by an SQLite FTS5 index; search and replace across notes | OX-30 |
| Tags and schemas | A tag registry (`.ox/tags.yaml`) for completion and warnings; frontmatter schemas (JSON Schema 2020-12 in YAML) chosen by `kind:` or folder and tag rules; inline diagnostics, key and value completion, hover docs, inserting required keys; a list of every problem in the vault | OX-32 to OX-34, most of OX-35 |
| Agents | An MCP server with the 12 tools of OX-36 and two for references (OX-60), reached by Claude Code through `ox mcp`; `ox mcp install` and a Settings button register it; a terminal plugin runs Claude Code beside your notes. An Agent panel ([docs/src/agent-chat.md](docs/src/agent-chat.md)) chats with Ox's own agent on local models in Ollama, or with a harness (Hermes, Claude Code, OpenCode, or any other ACP agent) that Ox starts and talks to over the Agent Client Protocol, giving it Ox's MCP tools; each change it asks for is shown as a diff to allow or refuse, and files it writes go through Ox's save path. Every answer ends with a reason (a cut stream, a full context window, a silent Ollama and Stop are said, never left hanging), answers run in the core and are picked up again after a reload, conversations are kept in `.ox/chats/` (synced, never committed) and go on later, and the model and mode menus sit small under the question box | OX-36 to OX-38, OX-40, OX-166 to OX-172 |
| External edits | Clean notes reload; a change on disk to a note with unsaved edits is merged when it touches other lines, and otherwise opens a side-by-side compare | OX-39 |
| Android | The same app on a phone ([docs/src/android.md](docs/src/android.md)), built and installed by hand: it reads the vault where Syncthing or Git keeps it (All files access), in one pane with drawers and a bar along the bottom; the editor's settings and the layout are the phone's own; it looks again for other apps' changes when it comes back to the front. No terminal, Jupyter kernels or PDF export there. What runs where: [docs/src/platforms.md](docs/src/platforms.md) | OX-64 to OX-68 |
| Syncthing | A Syncthing plugin ([docs/src/syncthing.md](docs/src/syncthing.md)): the vault's folder in the status bar (up to date, syncing, offline, paused, or what is wrong), a scan of each note Ox writes so changes leave at once, and Syncthing's conflict copies kept out of the tree and search, each opened beside its note in the compare view. The address and API key stay on each device (read from Syncthing's own settings on a computer) | OX-69 to OX-73 |
| Git | A Git plugin ([docs/src/git.md](docs/src/git.md)): the vault's root or folders of it, each its own repository (or a folder of a bigger one), listed in the vault's `.ox/config.toml` with their own settings; a Git panel with each one's branch, Sync, Pull and Push, a commit box, conflicts, changed files and last commits; the branch, changes and commits to push or pull in the status bar; sync (commit, pull with rebase, push) of every repository in one command or on a timer; changed files and conflicts in the compare view, the sync finishing when the conflicts are resolved. The `git` program on a computer (your own credentials), and Ox's own Git (libgit2, HTTPS with a token per repository kept on the device) on Android | OX-74 to OX-78, OX-92 to OX-95 |
| Who wrote what | No accounts: you are your Git identity ([docs/src/authorship.md](docs/src/authorship.md)). A note's history, each commit's change in the compare view; who wrote each line in a gutter, by person's colour and initials, your uncommitted lines as yours; `.mailmap` and `Co-authored-by:` shown; notes agents write through MCP or the agent chat recorded, listed, and named in the next commit's trailer. Nothing written into notes | OX-96 to OX-99 |
| Logbooks | Folders of records that keep what was recorded ([docs/src/logbook.md](docs/src/logbook.md)): entities with an identity that never changes, and entries about them, sealed when done and corrected by entries that supersede them, checked as you type and on save, with renames and trashing refused where they would change a sealed entry. A bar above each record, a Log panel (also the log of any note, from the notes that link to it in their properties), a results matrix, `logbook` and `logbook-matrix` blocks, files in a blob store by hash, `ox logbook` on the command line and tools for agents; links by ID and typed links in the frontmatter, for any note. Shared through Git: the gate before each commit and push in the Git panel, as Git hooks (`ox-gate hook install`) and as a required CI check, with the reasons for a refusal listed by rule. Trusted timestamps (RFC 3161 tokens) for sealed entries, shown in the bar; signed commits; `ox logbook verify` over the Git history, its signatures and tokens; the blob store through Git LFS. Plate exports (CSV or a spreadsheet) imported as a draft entry with its result table, in the Plate import view or with `ox logbook import` | OX-139 to OX-165 (proposal 15) |
| Not yet | A problems pane in the sidebar (OX-35, a palette list exists), plugins from outside Ox (OX-7) | |

Open decisions from the design doc:

- **Fork ZenNotes or build:** this version is built from scratch. ZenNotes was not evaluated.
- **Tauri or Electron:** the Tauri 2 shell builds and runs on Fedora 45 (WebKitGTK 2.54). The M0 measurement below (50 large HTML blocks in one note) passes in Chromium; it has not yet been repeated inside WebKitGTK. `ox` also opens the same UI in a Chromium app window, so Electron remains a drop-in fallback.

Measured on a real vault of several thousand notes (release build): cold index 30 ms (target under 5 s); first full-text index build 0.2 s, later starts 4 ms; quick switcher 2 to 6 ms (target under 50 ms); search about 10 ms; each `tasks` block about 1 ms. A note with 50 large HTML blocks over 1,500 lines scrolls at 60 fps with at most 2 frames mounted, and typing in it takes 9 ms per keystroke at the median and under 13 ms at worst (target under 16 ms). These are headless-Chrome numbers without a GPU.

## Quick start

Requirements: Rust 1.85 or newer, Node 22.6 or newer, and Chrome or Chromium (for the app window and the end-to-end tests).

```sh
make                         # builds ui/ and a release `ox` with the UI embedded
target/release/ox ~/notes    # opens the vault in an app window
```

`ox VAULT` serves the editor on `127.0.0.1` and opens it with `google-chrome --app` (or another Chromium, or the default browser). The first run indexes the vault, builds the full-text index in `.ox/index.sqlite` in the background, reads the Obsidian settings it understands, and creates `.ox/workspace.json` for the layout. If the vault uses daily notes, today's note is created from its template and pinned on the left.

### Desktop app (Tauri)

The desktop shell in [desktop/](desktop/) runs the same UI in a native window with `ox-core` in-process. On Fedora it needs the WebKitGTK development packages:

```sh
sudo dnf install webkit2gtk4.1-devel libsoup3-devel javascriptcoregtk4.1-devel gtk3-devel
make desktop
desktop/target/release/ox-desktop ~/notes
```

On Debian or Ubuntu, install `libwebkit2gtk-4.1-dev` instead. In a browser app window, Ctrl+W, Ctrl+T and Ctrl+N are kept by the browser, so use `:q` or the palette there. The desktop app has no such limit. Without a vault on its command line, the desktop app opens the vault it opened last, or asks for one.

### Android app

The same shell builds an Android app (`desktop/gen/android`), with the Android SDK, NDK and a JDK 21 in your home folder ([docs/src/android.md](docs/src/android.md)):

```sh
make android-key                                    # once: your signing key, in ~/.config/ox/
make android                                        # a release APK for a phone (arm64)
make android ANDROID_TARGET=x86_64 ANDROID_PROFILE=--debug   # a debug APK for the emulator
```

## Using an Obsidian vault

Ox reads these Obsidian settings and never writes to `.obsidian/`:

| Obsidian file | Used for |
| --- | --- |
| `.obsidian/daily-notes.json`, periodic-notes plugin settings | Daily note folder, format and template |
| `.obsidian/templates.json` | Templates folder, date and time formats |
| `.obsidian/app.json` | Vim mode, line numbers, tab size, readable line length, new note location, where pasted images go |
| `.obsidian/hotkeys.json` | Hotkeys, until `.ox/keymap.toml` exists |
| `.obsidian.vimrc` (or the vimrc plugin's file name) | Vim mappings, until `.ox/vimrc` exists |
| `.obsidian/plugins/obsidian-tasks-plugin/data.json` | Task format (Dataview or emoji), custom statuses and what clicking them does, presets, done and cancelled dates, global filter and query |
| `.obsidian/plugins/obsidian-banners/data.json` | Banners' height, style, frontmatter key and drag modifier |

Ox's own files live in `.ox/`, which is hidden from the file tree and the switcher:

| File | Purpose |
| --- | --- |
| `.ox/config.toml` | Settings. Keys you set override the Obsidian-derived defaults. |
| `.ox/keymap.toml` | Hotkeys: `"command:id" = ["Chord", …]` |
| `.ox/vimrc` | Vim mappings |
| `.ox/workspace.json` | Pane layout, open tabs, sidebars, theme, named workspaces |
| `.ox/index.sqlite` | Full-text index, and the records of any logbooks. A cache: delete it any time, or run `ox index --rebuild`. Exclude it from sync. |
| `.ox/templates/` | Extra templates, in addition to the configured templates folder |

`ox init VAULT` writes `config.toml` and `keymap.toml` from the current settings, so you can edit them. The palette commands "Edit configuration", "Edit hotkeys" and "Edit vimrc" create and open the same files. Changes take effect when you save.

Ox only writes notes you edit, task lines you change from a query, notes whose links a rename updates, and notes a search-and-replace changes. Saving an unchanged note writes nothing. Deleting moves files to the vault's `.trash/` folder.

## Views

Markdown notes open in **live preview**: markup is hidden and the result shows, except on the lines your selection touches (and only while the editor has focus), so you edit the source exactly where you are. Clicking a rendered link follows it (middle-click or Ctrl+click opens a new tab, as it does for notes in the file tree, search, backlinks, the graph, databases, the calendar and the timeline); clicking a tag searches for it; clicking a checkbox completes the task. Rendered blocks (diagrams, task lists, queries, tables, HTML, embeds) show an `</>` button on hover that moves the cursor into their source.

**Tables** keep their columns readable and scroll sideways when they are wider than the note. Click a cell to edit it in place: it shows its Markdown, Tab, Enter and the arrow keys move between cells, and the table's text is lined up underneath as you type. Only the lines that change are rewritten. `table:edit` does the same from the keyboard, and the `table:` commands (and a cell's right-click menu) insert, delete, move and align rows and columns. The **▦** button on a rendered table (or `table:tab`) opens it in a tab of its own, a grid of every row as written: a table with depth tags, drawn at the note's depth and not edited in place, is edited there cell by cell, its tags kept. In the tab, a row or column is dragged to another place by its handle, or moved with Shift and an arrow key ([docs/src/tables.md](docs/src/tables.md)).

`view:toggle-source` (Ctrl+E) switches between live preview and plain Markdown; `view:toggle-reading` switches to **reading view**, where everything renders and the note is read-only. Your Obsidian hotkeys for "Toggle reading view" and "Toggle source mode" are imported for these.

**HTML** follows the design's four rules. Every HTML block, and every embedded or opened `.html` note, renders in its own `<iframe sandbox>`. Frames mount only near the viewport and unmount (leaving a placeholder of the same height) when you scroll away. Heights are cached by content hash, so nothing re-renders while you type elsewhere. The block under the cursor shows its source. Scripts are off unless the HTML contains `<!-- ox:scripts -->` or the note's frontmatter has `scripts: true`. A frame without scripts cannot run any code. A frame with scripts runs in an opaque origin and can reach neither the vault, the app nor the session token.

**Embeds:** `![[note]]`, `![[note#heading]]` and `![[note#^block]]` show the note or section (nested up to three levels); `![[image.png|300]]` shows an image at that width; `![[report.html]]` shows the report in a frame.

## Tasks

A task is any list item with a checkbox: `- [ ] text`, `1. [/] text`, also inside callouts. Fields are read in both formats: Dataview (`[due:: 2026-12-01]`, `[scheduled:: …]`, `[start:: …]`, `[completion:: …]`, `[cancelled:: …]`, `[priority:: high]`, `[repeat:: every week]`) and emoji (`📅 ⏳ 🛫 ➕ ✅ ❌ 🔁 🔺⏫🔼🔽⏬`). Edits keep the format a line already uses; new fields use the format set in the Tasks plugin (yours is Dataview). Ox also reads its own `[remind:: 2026-12-10 09:00]`, for [reminders](docs/src/reminders.md).

A `tasks` block takes the Tasks plugin's query language. A block in a template, where `{{date}}` is still a placeholder, does not parse until the template is filled in (the Tasks plugin rejects it too). Supported:

| Kind | Statements |
| --- | --- |
| Status | `done`, `not done`, `status.type is …`, `is recurring`, `is blocked`, `is blocking`, `exclude sub-items` |
| Dates | `due`/`scheduled`/`starts`/`done`/`created`/`cancelled`/`happens` with `on`, `before`, `after`, `on or before`, `on or after`, `in`; `has … date`, `no … date`; `has reminder`, `no reminder`. Dates: `2026-11-27`, ranges, `today`, `tomorrow`, `in 2 weeks`, `3 days ago`, `next week`, `this month`, `next monday`, and `this.date` (the note's own date) |
| Text | `path`, `filename`, `folder`, `root`, `description`, `heading`, `status.name`, `recurrence` with `includes`, `does not include`, `regex matches`; `tags include …` (parent tags include their children); `priority is above medium` |
| Logic | `(a) AND (b)`, `OR`, `XOR`, `NOT`, nested |
| Output | `sort by …` and `group by …` (with `reverse`), `limit`, `limit groups`, `show tree`, `hide …`/`show …`, `short mode`, `explain`, `preset name`, `{{query.file.path}}` and the other placeholders |

`filter by function` takes JavaScript in the Tasks plugin; Ox supports only `task.status.symbol === 'x'` and `task.file.folder === query.file.folder` and reports anything else as an error in place. Results sort like the Tasks plugin, by its urgency score.

In results, click a checkbox to complete a task (with its done date; a recurring task gets its next occurrence above it), ✎ to edit it, and ⏩ to move its due or scheduled date (`tomorrow`, `+3d`, `+1w`, or a date). Changes are written to the task's own note, and every task list updates.

The task editor (✎, or a click on a timeline row) has fields for the description, status, priority, recurrence, the start, scheduled and due dates, and a reminder, and shows the exact line it will write. Dates accept `2026-12-01`, `today`, `tomorrow`, `+3d`, `-1d`, `2w` and weekday names (`fri`); the reminder also takes times (`tomorrow 9am`, `2h`). Enter saves, Esc cancels.

## Queries

A `query` block runs a Dataview-like query over the index:

````markdown
```query
TABLE status, due, length(file.inlinks) AS "Backlinks"
FROM #project AND "Projects" AND -[[Archive]]
WHERE status != "done" AND due <= this.date + dur(2 weeks)
SORT due ASC
GROUP BY file.folder
LIMIT 20
```
````

`TABLE [WITHOUT ID] fields`, `LIST [field]` or `TASK`, then any of `FROM` (`#tag`, `"folder"`, `[[note]]` for notes linking to it, `outgoing([[note]])`, with `and`, `or` and `-`), `WHERE`, `SORT`, `GROUP BY` and `LIMIT`. Fields are frontmatter keys, `key:: value` fields in the note, `file.*` (`name`, `path`, `folder`, `link`, `mtime`, `day`, `tags`, `aliases`, `outlinks`, `inlinks`, `frontmatter`, `size`) and, in `TASK` queries, task fields (`text`, `description`, `status`, `completed`, `checked`, `due`, `scheduled`, `start`, `completion`, `priority`, `tags`, `heading`, `line`, `urgency`, and `[key:: value]` fields on the task). `this` is the note the query is in, and `this.date` is its daily-note date or frontmatter `date`. Functions: `date()`, `dur()`, `contains()`, `icontains()`, `startswith()`, `endswith()`, `lower()`, `upper()`, `length()`, `default()`, `choice()`, `regextest()`, `replace()`, `split()`, `join()`, `round()`, `min()`, `max()`, `sum()`, `sort()`, `reverse()`, `dateformat()`, `link()`, `number()`, `string()`, `typeof()`.

Add a line `VIEW` and JavaScript after it to render the result yourself. The script runs in a sandboxed frame, gets an `ox` object (`ox.tasks`, `ox.rows`, `ox.this`, `ox.open()`, `ox.edit()`, `ox.toggle()`, date and DOM helpers) and returns an element or HTML. [docs/src/examples/deadline-timeline-query.md](docs/src/examples/deadline-timeline-query.md) shows a deadline timeline written this way.

## Deadline timeline

The deadline timeline plugin (on by default; see [Settings and plugins](#settings-and-plugins)) draws open tasks as bars from their start or scheduled date to their due date. In a note it is a block of a few lines:

````markdown
```timeline
not done
path does not include Projects/Chores.md
window 3 days before, 3 weeks after
```
````

The block is centred on the note's date (a daily note's date, or frontmatter `date`), and counts "days left" from that date; elsewhere it is centred on today. It lists every open task due by the window's end (however late), coloured late, today, soon (3 days), this week (7 days) or later, and shows tasks due after the window as chips underneath. Cancelled tasks never show.

Lines it understands, on top of the Tasks query language (filters, `sort by`, and `group by`, which becomes lanes):

| Line | Effect |
| --- | --- |
| `window 3 days before, 3 weeks after` | The days around the centre date (also `window 10 days after`) |
| `bar from earliest` / `start` / `scheduled` | Where bars start (default: the earlier of start and scheduled) |
| `show done`, `show scheduled`, `show recurrences` | Finished tasks with how late they were, scheduled-only tasks, the next dates of recurring tasks |
| `hide dependencies` | No arrows between tasks with `id` and `dependsOn` |
| `later chips 8` / `hide later` | How many tasks due after the window to list |

On a timeline, click a task to edit it, Ctrl/Cmd-click to open its note at the line, and drag a bar's ends to change its start or due date (or its middle to move both). With the timeline focused: `j`/`k` select, `h`/`l` move the due date a day, `H`/`L` move the start, `Enter` edits, `x` completes, `o` opens, `Esc` returns to the editor. Every change is written at once and shows a notice with Undo; repeated changes to one task share one Undo, which goes back to where it started.

Tasks that wait for an unfinished task (`dependsOn`) are dimmed with ⛔, and an arrow joins each task to the tasks waiting for it; the arrow is red when the waiting task starts before the other is due.

`timeline:open` opens the **Deadlines** tab for looking further ahead: zoom by days, weeks or months, move with `[` and `]` (`t` for today, `+`/`-` to zoom), group into lanes by tag, note, folder or priority, show or hide finished tasks, recurrences, scheduled-only tasks and dependency arrows (each with how many it has in the dates shown), and filter with text, a `#tag` or a Tasks line (`/` focuses the filter). **Calendar** (or `c`) shows the same tasks as a month: each on the day it is due, finished ones on the day they were done, recurring ones on their next dates too; `[` and `]` move by month, the arrows or `hjkl` by day, Enter goes into a day's tasks. The tab keeps its settings in the workspace.

## Settings and plugins

`settings:open` (`Mod+,`) opens Settings: editor options, appearance, plugins, agents, and the configuration files. Each change is written to `.ox/config.toml` at once, keeping the file's comments, so the file can still be edited by hand. Values that would not load (a word where a number belongs) are refused.

Under **Plugins**, each plugin has a switch and, when on, an Options page. A plugin's switch and settings are a table in `.ox/config.toml`:

```toml
[plugins.timeline]
enabled = true
days_after = 21       # the window after the note's date, unless a block says otherwise
later_chips = 8
bar_from = "earliest" # or "start", "scheduled"
query = "path does not include Archive"  # lines added to every timeline
drag = true
arrows = true
dim_blocked = true
default_zoom = "week" # the Deadlines tab: "day", "week" or "month"
```

Built-in plugins: 3DMD (depth), Agent chat, Banners, Calendar, Citations, Comments, Database, Deadline timeline, Export, Git and Syncthing (both off until switched on), Inbox and review, Kanban, Notebooks, Quarto, Reminders, Table tab, Templates and Terminal. A switched-off plugin's blocks show as code, its commands and sidebar panels go, and its tabs offer to switch it back on. Plugins are built into Ox for now; the same interface (code-block renderers, commands, sidebar panels, views that are not files, file views, editor extensions, completions, links to notes not yet made, and status bar items) is what outside plugins will use.

## Tags and schemas

**Tag registry.** `.ox/tags.yaml` declares the tags you mean to use, with descriptions:

```yaml
todo: Things to do
todo/later: Put off until later
lab: Research group
```

Typing `#` offers registered tags first (then the other tags in use, by count), and a tag whose top-level namespace is not in the file gets a warning, inline and in the problems list. Without the file there are no warnings. `tags:init-registry` (or Settings → Tags and schemas) writes a starting file from the tags in use, with their counts, for you to prune and describe.

**Schemas.** A schema is a JSON Schema (2020-12) written in YAML or JSON, in `.ox/schemas/` (more folders with `[schemas] dirs`). `project.yaml` is the schema for notes with `kind: project`, and `sample@1.2.yaml` for `kind: sample@1.2` (`kind: sample` takes the highest version), as a logbook's records name their kinds. Notes without `kind` can get one by rule:

```toml
[[schemas.rules]]
folder = "Projects/**"   # a path glob; a plain folder name means everything in it
schema = "project"

[[schemas.rules]]
tag = "meeting"           # notes with #meeting or a tag under it
schema = "meeting"
```

Every note also gets base checks: valid YAML, `tags` and `aliases` are lists of strings (or one string), and dates parse (`date: 2026-02-30` is an error). Values containing `{{` are left alone, so templates are not flagged.

In the editor, problems are underlined as you type (hover for the message); the status bar counts them, and clicking the count lists them. In frontmatter, completion offers the schema's keys (required ones first), enum and boolean values, tags under `tags:` and schema names under `kind:`; hovering a key shows its description and type. `frontmatter:insert-required` adds the missing required keys, with the schema's defaults. `problems:vault` lists every problem in the vault to jump to; `ox validate [NOTE]` prints them (and exits 1 if there are any).

## Claude Code and MCP

Ox has an MCP server, so Claude Code (or any MCP client) can work with your notes and with what you have open. Its tools: `search`, `read_note`, `list_notes`, `outline`, `backlinks`, `query` (the query language above), `query_tasks` (the Tasks language), `get_active_note` and `get_selection` (the note you were last in, with unsaved edits), `open_note`, `write_note` (create, overwrite with the hash from `read_note`, or append; only `.md` and `.html`, never hidden folders), `capture` (into your inbox), `comments`, `add_comment` and `reply_comment` (comments under the agent's name; `resolve_comment` only if you allow it), `validate` and `send_to` (a note to an allowed program with its frontmatter's options; a command line new to this device is put to you in Ox first). In a vault with a logbook, five more: `logbook_describe`, `logbook_log`, `logbook_matrix`, `logbook_draft_entry` and `logbook_seal_entry`, with which an agent records entries as itself, for you, never in your name. Notes are named by path or as a wikilink would name them.

Register Ox with Claude Code once per vault, from Settings → Claude Code (**Add**) or:

```sh
ox mcp install --vault ~/notes        # claude mcp add --scope local ox -- …/ox mcp --vault ~/notes
ox mcp install --scope user           # for Claude Code started anywhere
ox mcp install --dry-run              # print the command instead
```

Claude Code then starts `ox mcp`, which finds the running Ox for the vault (through a private file in `$XDG_RUNTIME_DIR/ox/`) and passes every request to it, so agents see the open editor and write through the same core: a note Claude writes appears in Ox at once, and a change to an open note merges with your unsaved edits (see below). When Ox is not running, `ox mcp` answers from the vault directly, and the editor tools say that Ox is not open. The running Ox serves MCP on 127.0.0.1 with a random token, and refuses requests from web pages.

The protocol is implemented in `ox-core` rather than with the `rmcp` SDK the design doc suggests: Ox only needs tools, the core is synchronous, and `ox mcp` can then forward messages unchanged to the running Ox.

**Terminal.** The terminal plugin (on by default) opens shells in tabs, in the vault folder: `terminal:open`, and `terminal:claude`, which starts Claude Code in a split beside the note. `terminal:send-context` pastes the active note (as `@path`) and the selected lines into the last terminal you used. Terminals keep running when you switch tabs, end when you close the tab, and reattach (with recent output) after a reload. In a terminal, Ctrl+letter goes to the shell (Ctrl+C, Ctrl+W, Ctrl+R…); F1, `Mod+,`, Alt chords and your pane-focus keys still reach Ox, and Ctrl+Shift+C and V copy and paste. The plugin's options set the shell, the Claude Code command, where new terminals open, the font size and the scrollback.

## External edits

A note open without unsaved edits reloads when its file changes. With unsaved edits, Ox reads the new version and merges it in when the two touch different lines (with a line between them), so an agent can append to the daily note you are typing in. Otherwise the tab shows a conflict: **Compare** opens both versions side by side (yours on the left, editable, with arrows that take a change from disk), and **Keep the left side** saves the result; you can also keep your version or reload from disk. `file:compare` opens the comparison at any time.

## Search, backlinks, graph and tags

**Search** (Ctrl+Shift+F, left sidebar) matches text anywhere in a word, like Obsidian, and ranks results by the full-text index. Combine words, `"phrases"`, `-excluded`, `tag:#todo` (includes child tags), `path:Projects`, `file:alpha`, `kind:html` and `field=value` (frontmatter or `key::` fields). Results show the matching lines; click one to open the note there. **Replace** replaces text (literally or by regex) in every note the search found, after a preview and a confirmation.

The right sidebar has **Outline**, **Backlinks** (linked mentions with the linking line; unlinked mentions on demand), **Graph** (the note's neighbourhood to depth 3, filtered by tag or folder, optionally with missing notes; click a node to open it, drag to arrange, scroll to zoom) and **Tags** (the tag tree with note counts; click a tag to search for it).

## Workspaces

`workspace:save` saves the current layout under a name; `workspace:load` switches to a saved one (first updating the one you leave, as Obsidian's "save and load" does); `workspace:delete` removes one. Your Obsidian workspace hotkeys are imported for these. On startup, a pinned daily note moves forward to today.

## Keyboard

Every action is a command. The palette (Ctrl+P) lists each command with its ID and hotkey, recently used first.

**Quick switcher** (Ctrl+O): type part of a name, path or alias. `note#heading` searches the headings of matching notes, and `#heading` searches headings everywhere. Enter opens the note; Ctrl+Enter opens it in a new tab; Shift+Enter opens it in a split; Alt+Enter creates a note with the typed name.

**Pinned panes:** pin a pane (the pin icon, or `pane:toggle-pin`) and the switcher, links and the file tree never replace its note. They open in another pane instead, and Ox splits one off if needed. Daily note commands run in a pinned daily-note pane move that pane to the other day.

**Pane zoom:** Alt+Z (`pane:toggle-zoom`, or the corners button in a pane's tab bar) zooms the active pane to fill the window, as tmux does, hiding the other panes without changing them; again brings them back as they were. Moving to another pane, or splitting one, unzooms. The zoom is saved with the workspace.

**Vim:** everything `@replit/codemirror-vim` supports (motions, operators, text objects, registers, marks, macros, visual block, `:s`, `/`), plus:

| Keys | Action |
| --- | --- |
| `gf` | Follow the link under the cursor |
| `gt` / `gT` | Next / previous tab |
| `za` `zc` `zo` `zM` `zR` | Toggle, close and open the fold; fold all; unfold all |
| `Ctrl-w` `h` `j` `k` `l` / `v` `s` / `q` / `w` / `o` | Focus a pane / split / close / next pane / close other panes |
| `:w` `:wa` `:q` `:wq` `:x` | Save, save all, close the tab |
| `:e name` | Open a note by name (creates it if missing); `:e` alone reloads |
| `:sp` `:vs` `:tabnew` `:bn` `:bp` | Splits and tabs |
| `:ox command:id` | Run any Ox command |

**File tree** (Ctrl+Shift+E): `j`/`k` move; `h`/`l` collapse and expand; Enter or `o` opens; `s` opens in a split; `t` opens in a tab; `n` creates a note and `N` a folder; `r` renames; `m` moves; `d` moves to trash; `y` copies the path; `/` filters; Esc returns to the editor. You can also drag files onto folders.

### vimrc

```vim
" .ox/vimrc
let mapleader = " "
set clipboard=unnamedplus
nmap j gj
nmap k gk
exmap today daily:today          " run an Ox command
exmap back obcommand app:go-back " or an Obsidian command ID that Ox maps
nmap <leader>t :today<CR>
```

### keymap.toml

```toml
[bindings]
"daily:prev" = ["Ctrl+Alt+S"]
"pane:focus-left" = ["Alt+H"]
"switcher:open" = ["Mod+O", "Mod+K Mod+O"]  # a two-chord sequence
"tab:close" = []                            # remove a default
```

`Mod` is Ctrl on Linux and Windows and Cmd on macOS. Obsidian hotkeys recorded as Ctrl+Mod on a Mac collapse to plain Ctrl elsewhere. When that collides with another binding, the binding written for the current platform wins. Real conflicts appear when Ox starts and under `keymap:show-conflicts`.

### Commands

| ID | Command | Default |
| --- | --- | --- |
| `palette:open` | Open command palette | `Mod+P`, `F1` |
| `help:command` | Explain a command picked in the palette | |
| `switcher:open` | Quick switcher | `Mod+O` |
| `search:open` | Search in all notes (with the selected text) | `Mod+Shift+F` |
| `outline:jump` | Jump to heading in this note | `Mod+Shift+O` |
| `outline:focus` / `backlinks:focus` / `graph:focus` / `tags:focus` | Right sidebar panes | |
| `filetree:focus` | Focus file tree | `Mod+Shift+E` |
| `view:toggle-source` / `view:toggle-reading` | Live preview ↔ source; live preview ↔ reading | `Mod+E` |
| `file:new` / `file:new-folder` | New note / folder | `Mod+N` |
| `file:rename` / `file:move` | Rename / move, updating links | `F2` |
| `file:delete` | Move to `.trash/` | |
| `file:save` / `file:save-all` | Save | `Mod+S` |
| `file:reload` / `file:keep-mine` | Resolve a conflict with the version on disk | |
| `file:copy-path` / `file:reveal` / `file:open-external` | Path, file tree, default app | |
| `pane:split-right` / `pane:split-down` | Split | `Mod+\`, `Mod+Shift+\` |
| `pane:focus-left` / `-right` / `-up` / `-down` / `-next` | Move focus between panes | |
| `pane:close` / `pane:close-others` / `pane:toggle-pin` | Panes | |
| `pane:toggle-zoom` | Zoom the active pane to fill the window, or show every pane again | `Alt+Z` |
| `tab:new` / `tab:close` / `tab:close-others` | Tabs | `Mod+T`, `Mod+W` |
| `tab:reopen` | Reopen the tab closed last, where it was | `Mod+Shift+T` |
| `tab:move-left` / `tab:move-right` / `tab:split-right` / `tab:split-down` | Move a tab along its bar or into a new pane (also by dragging the tab) | |
| `tab:next` / `tab:prev` | Cycle tabs | `Ctrl+Tab`, `Ctrl+Shift+Tab` |
| `nav:back` / `nav:forward` | History of the current tab (also ‹ › in each tab bar and the mouse's side buttons) | `Alt+←`, `Alt+→` (`⌘[`, `⌘]` on macOS), `Mod+Alt+←`, `Mod+Alt+→` |
| `editor:follow-link` / `-tab` / `-split` | Follow the link under the cursor | `Alt+Enter`, `Mod+Alt+Enter` |
| `editor:insert-wikilink` / `editor:go-to-line` | Editing | |
| `editor:toggle-checkbox` | Make the line a task, or complete or reopen it | `Mod+L` |
| `table:insert` / `table:edit` / `table:format` | Insert a table; edit the cell under the cursor in place; line up the table's text | |
| `table:tab` | Edit the table in a tab of its own, every row and depth tag as written (Table tab plugin) | |
| `table:row-above` / `row-below` / `delete-row` / `move-row-up` / `move-row-down` | Rows of the table under the cursor | |
| `table:column-left` / `column-right` / `delete-column` / `move-column-left` / `move-column-right` | Columns of the table under the cursor | |
| `table:align-left` / `align-center` / `align-right` / `align-none` | The column's alignment | |
| `fold:toggle` / `fold:all` / `fold:unfold-all` | Folding | |
| `daily:today` / `daily:prev` / `daily:next` | Daily notes | |
| `template:insert` / `template:new-note` | Insert a template at the cursor; new note from a template (templates plugin) | |
| `calendar:show` | The calendar panel (calendar plugin) | |
| `export:note` / `export:gfm` / `export:commonmark` / `export:html` / `export:pdf` | Export the note (export plugin) | |
| `sendto:run` | Run a program on the note with the options in its frontmatter, or one offered for every note; asks which when there are several (Send to plugin) | |
| `quarto:render` / `render-project` / `preview` | Render the note, or its Quarto project, with Quarto; preview it in a terminal (Quarto plugin) | |
| `lint:note` / `next` / `previous` / `fix` / `clear` / `terminal` / `write-config` | Lint the note and mark its problems; go to them; fix them; a folder or the vault in a terminal; a starting config (Lint plugin) | |
| `agent:show` / `agent:new` / `new-with` / `history` / `model` / `rename` / `delete` / `stop` / `ask-selection` | Agent chat: show it, start a conversation (with an agent you pick), open an earlier one, choose the model, rename or delete the conversation, stop the answer, ask about the selection (agent plugin) | |
| `database:new` / `database:insert-block` / `freeze-columns` | A database for the folder; a `base` block; columns that stay in view as a table scrolls sideways (database plugin) | |
| `kanban:new` / `kanban:timeline` | A new board; the board on the timeline (Kanban plugin) | |
| `depth:set` / `deeper` / `shallower` / `all` / `repair` | A note at a level of detail (3DMD plugin) | `Alt+D` (set) |
| `citations:insert` / `open-note` / `open-in-zotero` / `reload` | Cite a reference; open its literature note; show it in Zotero; read the library again (citations plugin) | |
| `banners:add` / `remove` / `toggle-lock` | Give the note a banner from the vault's images (or an address); take it out; lock its position (Banners plugin) | |
| `syncthing:scan` / `conflicts` / `open` | Have Syncthing scan the vault now; resolve its conflict copies in the compare view; open its web page (Syncthing plugin) | |
| `git:sync` / `sync-repo` / `commit` / `pull` / `push` / `changes` / `conflicts` / `abort` | Commit, pull and push every repository in one go, or one; each step alone; changed files and conflicts in the compare view; give up a stopped pull (Git plugin) | |
| `git:panel` / `add-repo` / `remove-repo` / `repo-options` | The Git panel; add a folder of the vault to sync, stop syncing one, its own options | |
| `git:history` / `blame` / `line-history` | A note's commits, each one's change in the compare view; who wrote each line, a gutter on or off; what last changed the line at the cursor | |
| `logbook:init` / `new-entity` / `new-entry` / `derive` | Make a folder a logbook; a new entity, a new draft entry (about the open entity), an entity derived from the open one (Logbook plugin) | |
| `logbook:seal` / `supersede` / `timestamp` / `attach` / `copy-id` | Seal the open draft entry (and ask for its timestamp token); correct a sealed one with a new draft; ask for the tokens of sealed entries waiting for one; attach a file to a draft; copy the record's ID | |
| `logbook:log` / `lineage` / `matrix` / `import` | The Log panel (an entity's entries, or the notes that link to a note from their properties); the graph of `derived_from` and `produced_by`; the results matrix; the Plate import view (a plate export as a draft entry with its result table) | |
| `agents:changes` | Notes agents changed through MCP or the agent chat, not committed yet | |
| `notebook:run-cell` / `run-all` / `interrupt` / `restart` / `choose-kernel` … | Running notebook cells in a Jupyter kernel | `Mod+Enter`, `Shift+Enter` in a notebook |
| `notebook:split-cell` / `merge-cell` / `insert-code-below` / `to-code` … | Notebook cells (Notebooks plugin) | |
| `notebook:to-note` / `to-notebook` / `unpair` | A notebook made a note with its outputs beside it, and back; a note's outputs made a notebook of its own (Notebooks plugin) | |
| `workspace:save` / `workspace:load` / `workspace:delete` | Named layouts | |
| `sidebar:toggle-left` / `sidebar:toggle-right` / `sidebar:toggle-both` | Hide or show sidebars (also the buttons at the ends of the status bar) | |
| `sidebar:show-left` / `-hide-left` / `-show-right` / `-hide-right` / `sidebar:reset` | Sidebars | |
| `panel:move-to-tab` / `panel:move-to-sidebar` | A sidebar panel into the active pane as a tab that does not close, and back | |
| `theme:toggle` / `theme:light` / `theme:dark` | Theme | |
| `settings:open` / `settings:plugins` | Settings | `Mod+,` |
| `timeline:open` / `timeline:insert-block` | Deadlines tab; insert a `timeline` block (deadline timeline plugin) | |
| `reminders:list` / `set` / `open-last` / `complete-last` / `snooze-last` / `test` | Open tasks with reminders; set one on the task at the cursor; the task of the reminder shown last; a test reminder (Reminders plugin) | |
| `capture:quick` | Capture a thought, a task or a picture into the inbox, over whatever is open (Inbox plugin) | Alt+C |
| `review:inbox` | Review the inbox: one key per item, to put each where it belongs (Inbox plugin) | |
| `comment:add` / `reply` / `edit` / `resolve` / `next` / `prev` / `panel` / `all` | Comment on the selection; reply to, edit or resolve the comment at the cursor; go between comments; the Comments panel, for the note or the vault (Comments plugin) | |
| `frontmatter:insert-required` | Add the schema's missing required keys | |
| `problems:note` / `problems:vault` | Problems in this note / in every note | |
| `tags:init-registry` | Write `.ox/tags.yaml` from the tags in use | |
| `terminal:open` / `terminal:claude` / `terminal:focus` / `terminal:send-context` | Terminals (terminal plugin) | |
| `file:compare` | Compare unsaved edits with the file on disk | |
| `config:open-config` / `config:open-keymap` / `config:open-vimrc` / `config:reload` | Configuration | |
| `keymap:import-obsidian` / `keymap:show-conflicts` | Hotkeys | |

## Command line

```text
ox [VAULT]                     open the vault in an app window (same as serve --open)
ox serve [VAULT] [--port 7700] [--open] [--token T] [--ui-dir DIR]
ox index [VAULT] [--rebuild] [--json] [--unresolved]   index statistics; rebuild .ox/index.sqlite
ox search QUERY [-v VAULT]     full-text search with filters, with timing
ox find QUERY [-v VAULT]       search like the quick switcher, with timing
ox init [VAULT] [--force]      write .ox/config.toml and .ox/keymap.toml
ox rpc METHOD [JSON] [-v VAULT]  call one core method, e.g. ox rpc tasks.query '{"query":"not done"}'
ox validate [NOTE] [-v VAULT] [--json] [--range OLD..NEW]   frontmatter, schema, tag and logbook problems
                               (exit 1 if any); --range runs the Logbook's gate over Git commits
ox logbook init|list|describe|new|derive|attach|import|seal|timestamp|supersede|log|lineage|matrix|fmt|verify|lfs|hook …
                               the Logbook: records of entities and entries (ox logbook --help)
ox-gate validate|fmt|verify|hook
                               the Logbook's checks alone, for Git hooks and CI
ox capture [TEXT…] [-v VAULT] [--file FILE]   text, stdin or a picture into the inbox
ox export NOTE [-f gfm|commonmark|html|pdf] [-o FILE|-] [-v VAULT]   export a note
ox send-to PROGRAM NOTE [-v VAULT] [--dry-run] [-- EXTRA…]   run a program with the note's options for it
ox mcp [-v VAULT]              the MCP server on stdin/stdout (what Claude Code runs)
ox mcp install [-v VAULT] [--scope local|user|project] [--dry-run]   register it with Claude Code
ox mcp status [-v VAULT]       whether an Ox is running for the vault
```

## Architecture

```text
crates/ox-core   vault and save path, parsers (Markdown, HTML, YAML, tasks), in-memory index,
                 link resolution and rename rewriting, tasks and the Tasks query language,
                 the deadline timeline, the query language, full-text search (SQLite FTS5), link graph, daily notes,
                 tag registry, schemas and note checks, the MCP server, terminal sessions, export,
                 the Agent panel's conversations (the Ollama agent loop, an ACP client for
                 harnesses, history in .ox/chats/), Obsidian Bases (expressions and views), 3DMD depth rendering,
                 Jupyter notebooks
                 (read and written losslessly through a Markdown text view) and their Jupyter
                 kernels (ZeroMQ in Rust; a kernel per notebook, outputs written as cells finish),
                 templates, hotkey import, file watcher, and the RPC dispatcher every client uses
crates/ox-cli    the `ox` binary: CLI commands and `ox serve` (WebSocket JSON-RPC + UI)
ui/              TypeScript + SolidJS + CodeMirror 6 + Vim; live preview, renderers, panes,
                 settings and plugins (ui/src/plugins.ts, ui/src/plugins/)
desktop/         Tauri 2 shell: the same UI in a native window, ox-core in-process; the desktop
                 app, and the Android app (desktop/gen/android, with ox-core's `desktop`
                 feature off: no terminal, Jupyter kernels or opening other apps)
```

The UI talks to the core through one method table ([crates/ox-core/src/rpc.rs](crates/ox-core/src/rpc.rs)). In the desktop app the transport is a Tauri command; with `ox serve` it is a WebSocket. Either way the editor, the CLI and (later) the MCP server share one save path and one index. Saves carry the hash of the version they were based on, so a file changed on disk is never silently overwritten; task edits from query results also check that the line still reads what was shown.

The metadata index is held in memory and rebuilt on start (about 30 ms for several thousand notes). The full-text index in `.ox/index.sqlite` is a cache kept in step with saves and file-system events; it rebuilds itself if it is missing or damaged, so deleting it changes no results. A logbook's records have tables of their own in the same file, kept the same way (about a second to build for 100,000 records, a tenth of that to open again).

`ox serve` listens on 127.0.0.1 only. A random token in the URL fragment is required to open the WebSocket, and connections from other origins are refused. See [Views](#views) for how HTML and query views are sandboxed.

## Development

```sh
make test              # everything below
cargo test             # core (356 tests, and one with a real kernel: see kernel.rs): parser, links, rename, tasks and task edits, task
                       # queries, the timeline and its layers, reminders, queries, search, graph, daily notes, templates,
                       # hotkeys, config and settings writes, tag registry, schemas, note checks,
                       # MCP tools and transports, instance discovery, terminal sessions,
                       # export, the agent's conversations (against a pretend Ollama: answers, tools,
                       # permissions, cut streams, a full context, too many rounds, silence, Stop,
                       # picking up mid-answer, history kept, renamed and deleted) and the ACP client
                       # (against a stand-in agent: options and modes, Ox's MCP server, writes through
                       # the vault refused after a change, Stop, a crash, going on after a restart,
                       # sign-in, plans, titles and usage), Bases expressions
                       # and views, writing bases and frontmatter properties, Kanban card dates,
                       # notebooks (byte-for-byte round trips, cell edits, links, search in outputs),
                       # kernels (found as Jupyter finds them; cells run in a stand-in kernel),
                       # paired notes (sidecars matched, kept, moved; outputs searched with the note),
                       # 3DMD (rendering against the reference implementation's output, spec 1.0, export at a depth),
                       # Jinja templates (placeholders translated, questions, lookups, errors by line),
                       # citations (Pandoc syntax, a Zotero database, BibLaTeX and CSL JSON, APA and IEEE,
                       # literature notes, backlinks, queries, export, the reference tools),
                       # ipywidgets (state from both sides, Output widgets capturing, saved state;
                       # relayed through a stand-in widget kernel), rescans and settings per device,
                       # Syncthing (its settings file, conflict names, the vault's folder; status, scans
                       # and scans after writes against a stand-in for its API; conflict copies kept
                       # out of the index while the plugin is on), Git (the git program and libgit2
                       # through the same round trip against local repositories, conflicts resolved,
                       # a vault in a folder of a repository, several repositories in folders of the
                       # vault and one inside another, the list written into the settings, libgit2's
                       # HTTPS with a token against git http-backend; a note's history, a commit's
                       # change, blame, .mailmap and co-authors through both), who you are without Git,
                       # agents' changes recorded (named over MCP) and named in commits,
                       # the inbox (captures with pictures, from the CLI and the capture window,
                       # the review's actions and their undo, the work log, when a review is due),
                       # comments (golden cases shared with the UI; add, reply, edit and resolve round
                       # trips byte for byte, highlights kept, CRLF, notebook cells, HTML notes, what
                       # is refused; exports without them; agents' tools and the setting),
                       # Send to (options to arguments in the order written, variables, which programs
                       # may run, approvals, runs with a time limit, the RPC, agents asked in Ox,
                       # programs for every note, the linter at the vault's root asked about once,
                       # on a folder for a terminal), the Lint plugin's starting config,
                       # Quarto (.qmd links and renames, attributes, labels and numbering, includes,
                       # HTML and Markdown exports, quarto through Send to, .qmd kernels), notebook
                       # outputs in exports, embeds by label, converting notebooks and notes,
                       # the Banners plugin's settings from Obsidian, pasted
                       # images (the attachment folder, names that do not clash, the link),
                       # links by ID and in the frontmatter, typed in backlinks and the graph,
                       # checks on save, sealed notes, locked keys and the rules for renames,
                       # moves and trashing, schemas one folder down; property edits on records
                       # by the Logbook's writer, the Logbook's tools for agents and who they record as,
                       # the record bar, the log of any note, blobs shown, entries from the last one;
                       # the Logbook's gate before commits and pushes in the Git plugin, through both
                       # backends, and a remote's refusal read back; commits signed through both
                       # backends, waiting timestamp tokens taken with a commit, blobs refused without Git LFS;
                       # plate exports previewed and imported, from the vault or as bytes;
                       # the Logbook's rules in crates/ox-logbook (104 tests): strict YAML,
                       # the canonical writer, kinds, the gate, Git ranges, the hooks, queries, blobs,
                       # making records, kinds described, agents' tools, timestamp tokens against a test
                       # authority, signatures and verify over the history, Git LFS pointers, plate exports
                       # read from CSV and XLSX, mapped and checked by row; ox-gate (4 tests) against throwaway
                       # Git repositories, its hooks run by git and a server; and Hydrox's acceptance list
                       # through ox logbook and ox validate (14 tests in crates/ox-cli/tests), Ox running and not
cd ui && npm test      # UI (193 tests): chords, fuzzy matching, links, outline, Obsidian syntax,
                       # inline rendering, tables, date input, timeline dates and labels, the Deadlines
                       # calendar, reminders (when they come, what they say, times typed), merging,
                       # sidebar panels (and panels in tabs), moving tabs and drop zones, pane zoom, closed tabs reopened, the calendar, templates (and a
                       # Jinja template's rounds of questions),
                       # appearance, help coverage, Kanban boards (read and written unchanged),
                       # database cells, sorting and cell edits, notebook cells (the cell map
                       # through edits, split, merge, kinds, undo), paired notes' blocks and hashes,
                       # terminal colours, outputs, 3DMD lines and depths, citations in notes,
                       # widgets (maths in labels, buffers, safe addresses, outputs kept on reload),
                       # one pane on a phone, the Syncthing and Git plugins' status (one repository
                       # or several), which repository holds a note, conflict lists,
                       # who wrote each line now (matched to the last commit's), people's colours and initials
                       # and conflict markers, banners (the frontmatter read and written a line at a
                       # time, the crop dragged), pasted images (which are saved, the embeds), pipe
                       # tables (lined up as Obsidian writes them, wide characters, escaped pipes,
                       # cells under the cursor, rows and columns moved and swapped, only changed lines rewritten, depth tags after rows),
                       # the table tab (a note's tables found and found again, the Depth column,
                       # where a dragged row or column lands, scrolling at the edges),
                       # the review (a selection's place, where things go, dates typed, the status item),
                       # comments (read as the core reads them; at the cursor, next and previous; whose
                       # remarks are yours, times, the vault's list, a notebook's cells),
                       # Send to's notices and when it asks which program, the Lint plugin (markdownlint-cli2's
                       # and rumdl's lines, a pattern of one's own, marks kept with their lines through edits),
                       # links to notes in a terminal, Quarto's syntax (fences, attributes, divs, labels,
                       # shortcodes, includes) and plugin (render output, variables, tabsets),
                       # locked frontmatter keys, backlinks grouped by link type, the Logbook plugin
                       # (logs, the record bar and its timestamp, blocks, the matrix, blobs, identities to fill in,
                       # a plate import's mapping, problems and rows), the Agent panel (events in order and
                       # gaps, stop reasons, tool labels, permission keys, diffs, history rows, model menus)
cd ui && npm run e2e   # 184 end-to-end tests in headless Chrome against a throwaway vault
                       # (needs `cargo build` and `npm run build`)
```

`make docs` builds the user guide from `docs/src/` with mdBook (installed into `.tools/` on first use).

For UI work with hot reload, run `cargo run -- serve VAULT --port 7700 --token dev` and `npm run dev` in `ui/`, then open http://localhost:5173/#token=dev.

## Licence

AGPL-3.0-or-later. See [LICENSE](LICENSE).
