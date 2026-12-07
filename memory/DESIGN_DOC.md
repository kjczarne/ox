---
aliases:
  - Ox editor MVP requirements
tags:
  - ox
  - hydrox
  - requirements
created: 2026-11-26
updated: 2026-12-07
status: draft
---

# Ox Editor MVP Design Document

## Purpose and scope

Ox is a personal, keyboard-first editor for a folder of Markdown and HTML files. It replaces Obsidian for one user's daily work and is the editor client for Hydrox repositories. It is a separate project from Hydrox: Hydrox is strict (validation gate, immutability, signatures), Ox is permissive. They share one thing, the schema format.

**Why build it:** Obsidian is closed source, renders HTML embeds poorly (the HTML embed plugin slows the whole app), and limits what can be changed. HTML is now a common output format for AI agents, while Markdown stays faster to write. Ox treats both as first-class and is fully modifiable.

**Primary user story:** "With today's daily note pinned in the left pane, I jump with the quick switcher or the outline to any note in the main pane. I edit it with Vim keys, see a rendered agent-written HTML report inline without lag, get schema hints on its frontmatter, and ask Claude Code about the note I have open, all without touching the mouse."

**Users:** one, the author, initially. Design for a single desktop user on Linux first (Fedora), Windows and macOS second.

**In scope for MVP:** open an existing Obsidian vault in place; CodeMirror 6 editor with full Vim mode and vimrc; hybrid Markdown + HTML documents with fast, sandboxed HTML rendering; split panes with a pinned pane; quick switcher, command palette, and a hotkey for every command; outline, backlinks, local graph; daily notes and templates; nested tags with an optional registry; schema-aware frontmatter; tasks with a query block compatible with the Tasks plugin; full-text search; MCP server and terminal pane for Claude Code; Hydrox pairing.

**Non-goals for MVP:** a Properties-style frontmatter form (frontmatter stays YAML text), sync (Git or Syncthing do this), mobile apps, Canvas, Excalidraw editing, publishing, a plugin marketplace, real-time collaboration, encryption of individual notes.

**Prior art:** [ZenNotes](https://github.com/ZenNotes/zennotes) (MIT) is the closest existing app: CodeMirror 6, full Vim mode, a first-party MCP server, Obsidian vault compatibility. Ox follows the same path but adds HTML as a first-class format, schemas and Hydrox pairing. Because ZenNotes is MIT-licensed, Ox can fork it or borrow from it and still ship under AGPL-3.0. Evaluate it first (see Open decisions).

## The vault Ox must open

Ox opens an existing Obsidian vault as it is. The requirements below come from what such vaults commonly hold.

| Observation | Consequence for Ox |
| --- | --- |
| Thousands of Markdown notes; daily notes in a folder, made from a template | Open the vault in place with no migration; index it fast. |
| Notes built from query blocks: `tasks` blocks, and `dataviewjs` views that draw custom HTML from tasks | Tasks are first-class: index the Tasks emoji syntax (📅 ⏳ 🛫 ✅ 🔁, priorities), support a compatible `tasks` query block, and let a query feed a custom HTML view. |
| Templates that fill in little more than a date and a title | Templates need variables (date, title) and nothing more for MVP. |
| Nested tags, several levels deep | Hierarchical tags with a tree view and prefix queries. |
| Custom hotkeys for moving between notes and panes, splitting, folding and switching views | Every action is a command; every command can take a hotkey; layouts can be saved. |
| Vim keys, with a vimrc (the `obsidian-vimrc-support` plugin) | Vim mode plus a vimrc with `map`, `nmap`, `imap` and mapping to commands. |
| Code-block renderers (`tasks`, `dataview`, `kanban` and others), Mermaid, `$$` math and callouts | Code-block renderers are an extension point; Mermaid, KaTeX and callouts are built in; the rest come later or degrade to plain code. |
| Kanban boards in the Kanban plugin's Markdown format | Kanban files open as Markdown in MVP; a board view comes later. |
| AI agents working on the vault beside the editor | MCP server with live editor state, and a terminal pane for Claude Code. |

## Content model

Files in the vault are the only source of truth; Ox's index can always be deleted and rebuilt.

- **Markdown notes (`.md`).** CommonMark + GFM (tables, task lists, strikethrough, footnotes) + the Obsidian extensions in use: wikilinks `[[note#heading|alias]]`, block references `^id`, embeds `![[note]]` and `![[image.png]]`, callouts, `$…$` and `$$…$$` math, `%%comments%%`, nested `#tags`. YAML frontmatter at the top.
- **Raw HTML inside Markdown.** CommonMark already allows HTML blocks and inline HTML. Ox renders HTML blocks rather than stripping them, so a note can mix quick Markdown with HTML where layout matters.
- **HTML documents (`.html`).** First-class notes: they appear in the switcher, can be linked with `[[report.html]]` and embedded with `![[report.html]]`, and open in a rendered view with a toggle to the source (edited with the same Vim editor). Their metadata sits in a YAML block inside `<script type="application/yaml" id="frontmatter">…</script>` so the file stays valid HTML and Ox indexes it like Markdown frontmatter.
- **Frontmatter is YAML text.** No property form. Ox adds completion, hover docs and inline errors from schemas (see Schemas and tags).

**HTML rendering rules** (this is where Obsidian's plugin slows down):

1. Every HTML block or embedded HTML document renders in its own sandboxed `<iframe srcdoc>` (no same-origin access, scripts allowed only if the file or block opts in), so its CSS and JS cannot affect the editor.
2. Iframes mount only when they scroll into view and unmount (leaving a sized placeholder) when they scroll away. A note with 50 large embeds keeps typing latency at the target.
3. Rendered HTML is cached by content hash; an unchanged block is never re-rendered on keystrokes elsewhere in the note.
4. The block under the cursor shows its source; others show the rendered result (live preview, as Obsidian does for Markdown).

## Functional requirements

Priority: **M** = MVP, **S** = soon after, **L** = later.

**Editing**

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-1 | CodeMirror 6 editor with Vim mode via `@replit/codemirror-vim`: motions, operators, text objects, registers, marks, macros, visual block, ex commands. | M |
| OX-2 | A vimrc file (`.ox/vimrc`, falling back to `.obsidian.vimrc`) supporting `map`, `nmap`, `imap`, `vmap`, `noremap` and `exmap <name> <command-id>`, so Vim keys can trigger any Ox command. | M |
| OX-3 | Live preview: Markdown formatting, wikilinks, embeds, callouts, math (KaTeX) and Mermaid render in place; the line or block under the cursor shows source. A key toggles pure source view and pure reading view. | M |
| OX-4 | Wikilink, heading and block-reference completion as you type `[[`; renaming a note updates links to it across the vault. | M |
| OX-5 | Folding by heading and list; fold-all and toggle-fold as commands. | M |
| OX-6 | Code-block renderers: a fenced block whose language has a registered renderer shows the renderer's output. Built in: `tasks`, `mermaid`, `query`. Unknown languages show as highlighted code. | M |
| OX-7 | Extension API for renderers, commands and panes, written in TypeScript and loaded from `.ox/extensions/`. First users: code-block renderers that Obsidian plugins provide, and a Kanban board view. | S |

**HTML**

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-8 | Render HTML blocks in Markdown and `.html` documents following the four HTML rendering rules. | M |
| OX-9 | `.html` files are notes: indexed, linkable, embeddable, searchable (text content), with YAML metadata in the `frontmatter` script block. | M |
| OX-10 | Scripts in HTML run only when the block or file opts in (`<!-- ox:scripts -->` or a frontmatter flag), and always inside the sandbox. | M |
| OX-11 | "Save as HTML" for any Markdown note, producing a standalone file with styles inlined. | S |

**Navigation and layout**

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-12 | Split panes (horizontal and vertical), tabs per pane, focus movement between panes by command. A pane can be **pinned** so navigation never replaces its note. | M |
| OX-13 | Workspaces: save and restore named layouts, including which note is pinned where. Default layout: today's daily note pinned left, main pane right. | M |
| OX-14 | Quick switcher: fuzzy match over file names, aliases and headings; under 50 ms per keystroke on a vault of thousands of notes; open in current pane, new split or new tab. | M |
| OX-15 | Command palette listing every command with its hotkey; fuzzy search; recently used first. | M |
| OX-16 | Every action is a command with a stable ID (`pane:split-right`, `daily:prev`, …). Hotkeys are defined in `.ox/keymap.toml`; any command can take any key or chord; conflicts are reported. An importer converts `.obsidian/hotkeys.json` for commands that have an Ox equivalent. | M |
| OX-17 | Outline pane for the active note: headings tree, click or keyboard to jump, follows the cursor, filter by text. A command opens a fuzzy jump-to-heading list (outline as a switcher). | M |
| OX-18 | Backlinks pane: linked and unlinked mentions of the active note. | M |
| OX-19 | Local graph pane: the active note's links and backlinks to a chosen depth, filtered by tag or folder; click to open. | M |
| OX-20 | Global graph view. | L |
| OX-21 | File tree pane with create, rename and move (links updated). | M |

**Daily notes and templates**

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-22 | Daily notes: open today's note (created from a template if missing), previous and next daily note, configurable folder and date format. | M |
| OX-23 | Templates with variables `{{date}}`, `{{title}}`, `{{time}}` and date arithmetic, plus inserting a template into the current note. | M |
| OX-24 | Queries can refer to the note they sit in (`this.date`, `this.file`), so a template need not bake the date into each query. | M |

**Tasks and queries**

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-25 | Index every task line with status, text, tags, Tasks emoji fields (📅 due, ⏳ scheduled, 🛫 start, ✅ done, ❌ cancelled, ➕ created, 🔁 recurrence, priority markers), file and line. | M |
| OX-26 | A `tasks` query block that accepts the Tasks plugin statements in common use (`not done`, `due/scheduled on or before`, `path includes/does not include`, `tags include`, `sort by`, `group by`, `show tree`, `preset hide_date_fields`). Unsupported statements show an error in place, not a blank block. | M |
| OX-27 | Toggle, reschedule and edit a task from a query result; the change is written back to the source line. Completing a recurring task writes the next occurrence. | M |
| OX-28 | A `query` block over the index (notes, tasks, frontmatter fields, tags, links) returning a table or list, and a view mode where a sandboxed script turns the result into HTML. This replaces `dataview` and `dataviewjs`, including the daily deadline timeline. | M |
| OX-29 | Built-in deadline timeline view, so the daily template needs no script. | S |

**Search, tags and schemas**

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-30 | Full-text search across Markdown and HTML text with filters (`tag:`, `path:`, `kind:`, `field=value`) and a search-and-replace across files. | M |
| OX-31 | Nested tags from both `#inline` tags and frontmatter `tags`. Tag pane shows the tree with counts; a parent tag query includes its children. | M |
| OX-32 | Optional tag registry `.ox/tags.yaml`: declared namespaces (e.g. `todo/`, `lab/`) with descriptions. Completion offers registered tags first; an undeclared top-level namespace gets a warning (not an error). | M |
| OX-33 | Schemas: JSON Schema 2020-12 in YAML. A note's schema is chosen by its frontmatter `kind: name@version` (Hydrox convention) or, failing that, by rules in `.ox/config.toml` (folder glob or tag → schema). Notes with no matching schema are open-ended and only get base checks (valid YAML, `tags` is a list of strings, dates parse). | M |
| OX-34 | Schema-aware frontmatter editing: key and value completion, enum choices, hover docs from `description`, inline diagnostics, and a command to insert all required keys. | M |
| OX-35 | A problems pane listing every schema and link error in the vault. | S |

**Agents**

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-36 | MCP server (stdio and local HTTP) with tools: `search`, `read_note`, `list_notes`, `outline`, `backlinks`, `query`, `query_tasks`, `get_active_note`, `get_selection`, `open_note`, `write_note`, `validate`. Writes go through the same save path as the editor. | M |
| OX-37 | `ox mcp install` writes the Claude Code configuration (`claude mcp add`) for the current vault. | M |
| OX-38 | Terminal pane (xterm.js + a PTY) so Claude Code runs inside Ox next to the note; a command sends the active note path and selection to it. | M |
| OX-39 | External edits (by an agent or Git) reload open notes without losing unsaved changes; a conflict shows both versions. | M |
| OX-40 | Chat pane built on the Claude Agent SDK, with the active note, selection and pinned daily note as context. | S |

**Hydrox pairing**

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-41 | If the vault contains `.hydrox/`, Ox reads `.hydrox/config.yaml` and `.hydrox/schemas/` and uses them for OX-33 and OX-34. `.hydrox/` and `.ox/` are hidden from the file tree and switcher. | M |
| OX-42 | Wikilinks and the switcher resolve Hydrox IDs (`[[SMP-01JD…]]`) by frontmatter `id`, not file name, so records can live anywhere. | M |
| OX-43 | "New record" command: pick a kind, mint a `<PREFIX>-<ULID>` ID from Hydrox's prefixes, fill required keys, place the file by Hydrox's path template. | M |
| OX-44 | Recorded experiments (`status: recorded`) and frozen entity fields open read-only, with a "supersede" command that creates the correcting record. | M |
| OX-45 | On save of a Hydrox record, Ox runs `hydrox fmt` (canonical serializer) and `hydrox validate` on the file and shows the result inline. Ox never writes record frontmatter in another format. | M |
| OX-46 | Entity timeline pane from the Hydrox index or API. | S |

**Depth (3DMD)** — added 2026-11-28 from proposal 3 in [PROPOSALS.md](PROPOSALS.md), when it was implemented.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-47 | Depth-tagged Markdown ([3DMarkdown](https://github.com/kjczarne/3dmd) spec 1.0): block tags (`{dN}`, `{depth=N}`), spans (`{sdN}`…`{e}`) and inline tags are read in `.md` and `.3dmd` notes; `.3dmd` files are notes. Rendering at depth N matches the reference implementation, threedmd 1.0 (tested against its output): a trailing tag reaches back no further than its list item, heading or table row; inline tags and spans apply inside tagged blocks; inline code and TeX math, like fenced code, are never read for tags. | S |
| OX-48 | A tab shows a note at a depth, chosen from depth 1 and the depths the note's tags use (status bar, `depth:set` on Alt+D, deeper, shallower, all) and saved with the workspace. In live preview and reading view deeper content and the tags are hidden, the selection's lines show their source; in source view and at "all" everything shows, tags dimmed. A rendered table shows the rows and text the depth shows, never its tags (at "all" too); a table with tags is edited in its text, not cell by cell (live preview's `tableText` facet, which the 3DMD plugin answers). | S |
| OX-49 | Export at a depth (the tab's depth, a choice in the export dialog, `ox export --depth N`); a tagged note exported without one is exported whole without its tags. Agents read at a depth (`read_note`'s `depth`). Search snippets leave the tags out. | S |
| OX-50 | `depth:repair`: the note rendered at the tab's depth into a new note, with a request to the agent chat to smooth the transitions; the note itself is never changed. | L |
| OX-51 | Plugins add editor extensions (`registerEditorExtension`, in a compartment of every editor, removed when the plugin is switched off) and status bar items (`registerStatusItem`). | S |

**Templates with logic** — added 2026-11-28 from proposal 1 in [PROPOSALS.md](PROPOSALS.md), when it was implemented.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-52 | A template with `ox-template: jinja` in its frontmatter renders with MiniJinja (Jinja2 syntax: conditions, loops, filters, `include`, macros); the key, and a frontmatter holding only the key, is left out of the note. Templates without the key keep OX-23's placeholders, untouched. Obsidian placeholders inside a Jinja template are translated first, so adding the key is the whole upgrade. | S |
| OX-53 | A Jinja template reads the vault: the note it is for (`this`), other notes (`note()`, `files()` by folder and tag), tasks (`tasks()`) and query rows (`query()`), run through the same RPC methods as the editor's blocks; dates with Moment.js formats and offsets. It loads other templates only from the templates folder and `.ox/templates/`, and reaches nothing else. | S |
| OX-54 | Questions: `prompt()` and `choose()` are asked by the editor in rounds, until the template asks nothing new; the clipboard is read only if the template uses it. When Ox renders on its own (a new daily note), each question takes its default. | S |
| OX-55 | A template is rendered in full before any note is made: a mistake shows a notice naming the template and line and makes no note, and a template that runs too long is stopped. | S |

**Citations** — added 2026-11-28 from proposal 2 in [PROPOSALS.md](PROPOSALS.md), when it was implemented.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-56 | A reference library: Zotero's database, always read from a copy (Zotero's file is never opened), with keys from Better BibTeX's database, then Zotero's Citation Key field, else made as Better BibTeX makes them; or a BibLaTeX, BibTeX or CSL JSON file when one is set and exists. Read again when its files change; first settings from the Citations plugin. | S |
| OX-57 | Pandoc citations (`[@key]`, with prefixes, locators, suffixes and `-@`) and links to literature notes (`[[@key]]`, when the key is in the library) are citations: shown in live preview and reading view as a CSL style writes them (APA by default, 80 styles by name or a `.csl` file), with the reference and abstract on hover; unknown keys underlined; `[@` and `[[@` complete from the library. Plugins add completions and handle links to notes not yet made (`registerCompletionSource`, `registerLinkHandler`). | S |
| OX-58 | Literature notes: following a citation, or a link to a missing literature note, or `citations:open-note`, opens it, making it from the Citations plugin's template and variables (or Ox's own); a reference opens in Zotero with a `zotero://` link. | S |
| OX-59 | A citation links to its literature note for backlinks, the graph and queries (`FROM [[@key]]`, `file.inlinks`). HTML and PDF exports format citations and add the references (at the end or a `[bibliography]` line); Markdown exports write Pandoc citations and the cited references as CSL JSON beside the file. | S |
| OX-60 | MCP and agent chat tools `find_reference` and `get_reference`, so agents cite by key from the library. | S |

**ipywidgets in notebooks** — added 2026-12-01 from proposal 4 in [PROPOSALS.md](PROPOSALS.md), when it was implemented. Notebooks themselves ([NOTEBOOKS.md](NOTEBOOKS.md)) get their IDs when that plan is finished.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-61 | The core relays a kernel's comm messages both ways, in order and with their binary buffers (`kernel` events, `kernel.comm`). ipywidgets 8's own widgets (base, controls, Output) render under their cells in Ox's page, one model per widget per notebook, so views in several outputs and panes stay in step and `jslink` works; what code inside an Output widget prints goes to the widget, not the cell. The widget code loads in its own chunk the first time a notebook needs it. The HTML of HTML widgets and descriptions is sanitised; widgets from other packages, and from ipywidgets 7, show a message. | S |
| OX-62 | anywidget widgets (among them Plotly's `FigureWidget`) run in a sandboxed frame per view, their code from the kernel never in Ox's page; anywidget's model API is relayed by messages, and a frame starting late replays the model's changes since it was made. Escape goes back to the note and Ox's chords work from inside the frame. | S |
| OX-63 | Widget state is saved: the core keeps it from the messages it relays and writes the widgets shown in outputs (with what they refer to, and the links between them) into `metadata.widgets` whenever it writes the notebook and when the kernel stops; anywidget code is left out. With no kernel, widgets show from the saved state; a page opened while the kernel runs gets every widget from the kernel. | S |

**Ox on Android** — added 2026-12-01 from proposal 5 in [PROPOSALS.md](PROPOSALS.md), when it was implemented. What works on each platform is in the guide's parity table (`docs/src/platforms.md`).

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-64 | An Android app built from the desktop shell (Tauri 2), installed by hand and signed with the user's own key (`make android`, `make android-key`). It reads the vault as a folder in shared storage, with All files access asked for on the first start; the vault is chosen in the app and remembered. | S |
| OX-65 | The core's `desktop` feature (off on Android) holds what needs a desktop: the terminal, running Jupyter kernels, opening other apps. The core says what it can do (`vault.info`'s `features`), and the UI leaves out the rest (the terminal plugin, notebooks' run buttons, PDF export). | S |
| OX-66 | A phone layout below 700 px wide: one pane, the sidebars as drawers that close when a note opens, a bar along the bottom (files, the switcher, today, search, the palette, panels), and on a touch screen no focusing of the editor on its own, so the keyboard comes up only when the user taps into a note. | S |
| OX-67 | A device with a folder of its own (the Android app) keeps its own `[editor]` and `[appearance]` settings and its layout there, over the vault's; Vim starts off on a phone. Other settings stay in the vault. | S |
| OX-68 | `vault.rescan` finds changes the watcher missed (sizes and modification times against the index, new and removed files and folders, Ox's settings files) and applies them as the watcher would; on Android the UI asks for it when the app comes back to the front and every minute. | S |

**A Syncthing plugin** — added 2026-12-02 from proposal 6 in [PROPOSALS.md](PROPOSALS.md), when it was implemented. Syncthing does the syncing; the plugin makes it visible and quicker from Ox, the same on the desktop and on Android (the core talks to Syncthing, `syncthing.rs`).

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-69 | Settings that say how to reach a program on a device (`config::DEVICE_KEYS`: Syncthing's address and API key) never go into the vault: Settings writes them to the device folder (Android) or to this computer's `~/.config/ox/device.toml`, and in `.ox/config.toml` they are ignored with a warning. A plugin's option can be marked as kept on the device, and as a secret (shown as dots). | S |
| OX-70 | The core finds Syncthing on the device (the plugin's address and key, else Syncthing's own `config.xml` on a computer), calls its REST API over HTTP or HTTPS (Syncthing's own certificate accepted only on the device's own address, also after Syncthing redirects plain HTTP), and finds the vault's folder by its path (the folder that is the vault or holds it) or by an ID. `syncthing.status` reports the folder's state, what is left to sync, the devices online, failed files and conflict copies, or what keeps it from asking (not set up, not running, wrong key, vault not shared). | S |
| OX-71 | A status item says how the vault syncs (up to date, syncing with what is left, scanning, no devices online, paused, the problem), in the warning colour for conflicts and problems, with details on hover; clicking it opens the conflicts, the plugin's options or Syncthing's web page. Plugins' status items carry a level; on a phone they show at the foot of the Files drawer, with a mark on Files when one asks for attention. | S |
| OX-72 | Every note Ox writes, moves or deletes (from the editor, agents, MCP, task edits) is scanned by Syncthing a moment later, writes close together in one scan, unless switched off; `syncthing:scan` scans the vault. | S |
| OX-73 | Syncthing's conflict copies are known to the core whether indexed or not; while the plugin is on they stay out of the index (tree, search, switcher, backlinks, queries) and come back when it is switched off. `syncthing:conflicts` opens each beside its note in the compare view (one column with buttons per change at phone width): the note kept as edited, or the copy's version taken, based on the version compared, and the copy moved to `.trash`; a copy whose note is gone can make it again. | S |

**A Git plugin** — added 2026-12-02 from proposal 7 in [PROPOSALS.md](PROPOSALS.md), when it was implemented. The repository and its remote are set up outside Ox; the plugin commits, pulls and pushes it (the core's `git/`).

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-74 | Two backends with the same operations (status, commit, fetch, rebase onto the upstream, push, a file as committed, resolve, continue, abort): the `git` program in the vault's folder, with the user's own settings and credentials and never a prompt (no terminal, prompts off, time limits), and libgit2 in the core where there is no program (Android), its HTTPS through ureq with a token and user name kept on the device. Only the vault's files are staged (it may be a folder of a bigger repository), never `.ox/index.sqlite*` or `.ox/workspace.json`. | S |
| OX-75 | `git:sync` saves open notes, commits every change with a templated message (`{{date}}`, `{{time}}`, `{{hostname}}`, `{{numFiles}}`), pulls (fetch, then fast-forward or rebase local commits) and pushes, setting an upstream on `origin` when there is none; `git:commit`, `git:pull` (refused with uncommitted changes) and `git:push` do one step each. One operation at a time; the vault is read again after any that changes files. | S |
| OX-76 | A status item: the branch, files changed, commits to push and pull, conflicts, work under way, or the problem; details on hover (upstream, the repository's folder, the last operation); click for the changed files, the conflicts or the options. Each of the Git and Syncthing plugins warns when the other syncs the vault without `.git` left out of Syncthing. | S |
| OX-77 | Conflicts from a pull stop it with markers in the files; nothing is committed until they are resolved. Each opens in the compare view, yours against the remote's, with only the clashing parts differing; keeping either side (or a merge) stages it, the rebase carries on after the last, and a sync that stopped for them pushes. `git:abort` gives the pull up. Changed files open beside their committed version, to go back to it; a deleted one can be restored. | S |
| OX-78 | Automatic sync, off by default: every N minutes, when Ox opens, and when it goes to the background or closes; quiet unless it did something or failed. | S |

**Banners** — added 2026-12-03, asked for directly rather than proposed. An image across the top of a note, in the frontmatter of Obsidian's Banners plugin, so a banner set in either app shows in both (`ui/src/plugins/banners/`).

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-79 | A note whose frontmatter has `banner` (a link to an image in the vault, a path, or an `https://` address) shows the image across the top of its editor in live preview: from one edge of the editor to the other, over the gutters and past the readable line width, flush with its top, the image covering the banner and cropped by `banner_x` and `banner_y` (0 to 1, the middle by default); `banner_icon` sits across its lower edge, and a missing image says which. Not in source view, embeds or exports. The banner is a block widget without margins, so the editor's heights stay right and Vim's j and k are not thrown off by it. | S |
| OX-80 | Dragging the image (with a mouse or pen, holding the key the options name, if any) moves the crop and, when let go, writes `banner_y` or `banner_x` into the frontmatter in the editor, rewriting only that line, so Undo takes it back; `banner_lock: true` stops it. `banners:add` sets the image from the vault's images or an address, `banners:remove` takes out every banner key (and a frontmatter left empty), `banners:toggle-lock` writes or removes `banner_lock`. | S |
| OX-81 | The plugin's options (height, at most 45% of the window; solid or fading into the page; the frontmatter key; the drag modifier) start from the Banners plugin's settings in `.obsidian/plugins/obsidian-banners/data.json`. | S |

**Tables** — added 2026-12-03, asked for directly rather than proposed. Pipe tables that stay readable when they are wide, and whose cells are edited where they are rendered, with the table's text lined up underneath the way Obsidian's table editor writes it. Tables written in Obsidian mostly are already, with pipes at both ends (`ui/src/editor/tablemodel.ts`, `ui/src/editor/tablegrid.ts`). Lining a table up rewrites rows whose padding changes, beyond the cell that was typed in: that is what was asked for, and it happens only to a table being edited.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-82 | A rendered table (live preview and reading view) makes each column as wide as its widest cell, up to a readable width where longer cells wrap, and scrolls sideways when it is wider than the note instead of squeezing its columns; the note around it keeps its width. | S |
| OX-83 | In live preview, clicking a cell (or `table:edit` with the cursor in the table's text) edits it in place: the cell shows its Markdown, and the rest of the table stays rendered. What is typed goes into the note as it is typed, with the table lined up: pipes at both ends; a space either side of every cell; columns as wide as their widest cell, with East Asian wide characters and emoji counted twice; cells placed by the column's alignment; dashes as wide as the column. Only the lines that change are rewritten, and a table nobody edits stays as written. A typed `\|` is written `\\|`. Tab and Shift+Tab move across cells (Tab in the last cell adds a row); Enter moves down (adding a row at the bottom); the arrow keys move across cells and out of the table; Escape goes back to the note (below the table, or to the cell's text when editing began there; with Vim, in Normal mode). Clicking a link or tag in a cell follows it. Not in reading view, embeds or source view, nor in a table with 3DMD depth tags (OX-48). | S |
| OX-84 | Commands work on the cell being edited, or on the table under the cursor in its text: insert a table; format it; insert, delete and move rows and columns (the header row stays first, and a table keeps one column); set or remove a column's alignment. Each lines the table up and leaves the cursor in its cell. A right-click menu on a cell offers the same. | S |

**Pane zoom** — added 2026-12-03, asked for directly rather than proposed. One pane fills the workspace for a while and the layout comes back as it was, as tmux's zoom does (`zoomedLeafId` in `ui/src/layout.ts`). Obsidian has no zoom command whose hotkey could be imported; Alt+Z follows tmux's `z`, beside Alt+H/J/K/L for moving between panes.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-85 | `pane:toggle-zoom` (Alt+Z by default), or a button in a pane's tab bar, zooms the active pane: it fills the space the panes share, and the other panes are hidden, keeping their tabs, editors, sizes and places; zooming again shows them as they were. The sidebars are left as they are. With one pane there is nothing to hide: the command says so, and the button is not shown. Not on a phone, where the one pane fills the screen already. | S |
| OX-86 | A zoom ends, as in tmux, when another pane becomes the active one (moving by direction or to the next pane, or a note opened in another pane, as from a pinned pane), when a pane is split or a tab dropped onto a pane's edge, and when the zoomed pane closes; moving by direction where there is no pane leaves the zoom on. The zoom is saved with the workspace and restored with it. | S |

**Deadline calendar** — added 2026-12-07, asked for directly rather than proposed. The Deadlines tab's layer toggles seemed to do nothing. Finished really did nothing: the core never applied `show done`. The others worked, but on the user's vault they had nothing to show in the dates in view (its one open recurring task and its one open task with `dependsOn` have no due date, and no open task is scheduled only), so they looked broken too. A month calendar of the same tasks was asked for at the same time (`ui/src/plugins/timeline/calendar.ts`, `calendar-model.ts`).

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-87 | The Deadlines tab shows its tasks as a month calendar as well as a timeline (Calendar, or `c`): an open task on the day it is due, a task with a scheduled date and no due date on that date, a finished task on the day it was done, and a recurring task on its next dates too, each placed once however many lanes it is in, what is due first on each day. The filter and layers apply; weeks start where the calendar plugin starts them. Arrows or `hjkl` move by day (into the next month at the edges), `[` and `]` by month, `t` to today; Enter goes into a day's tasks, where Enter edits, `x` completes and `o` opens. A click edits a task, Ctrl+click opens its note at the task, a middle click opens it in a new tab. | S |
| OX-88 | A timeline (block or tab) leaves finished tasks out unless `show done` is given (the tab's Finished). Each of the tab's layers (Finished, Recurrences, Scheduled only, Dependencies) shows how many tasks or arrows it has in the dates shown, whether it is on or not, and is dimmed when it has none. | S |

**Reminders** — added 2026-12-07, asked for directly rather than proposed: a Reminders plugin that notifies of a task when it has `[remind:: {{date}}]`. `remind` is Ox's own field, so it does not decide a line's task format, and other apps keep it as text (`crates/ox-core/src/reminders.rs`, `ui/src/plugins/reminders/`).

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-89 | A task's `[remind:: 2026-12-10]` or `[remind:: 2026-12-10 14:30]` (or `(remind:: …)`, `T` between date and time) is read with its other fields: taken out of the description, shown as ⏰ in task lists (`hide reminder` hides it), and filtered with `has reminder` and `no reminder`. A placeholder never filled in (`{{date}}`) stays text. The task editor and `reminders:set` set, change or remove it in place, from times such as `10m`, `2h`, `14:30`, `tomorrow 9am`, `fri` or a date. When a recurring task is completed, its next occurrence's reminder keeps its distance from the task's date. | S |
| OX-90 | While Ox is open, an open task's reminder comes at its time (a date alone: at the time set for dates, 09:00 by default) as a notice that stays until dealt with, saying when the task is due, with Open, Done (as a click on its checkbox) and Snooze (rewriting the field, 15 minutes on by default). It also comes as a notification from the system: in the desktop app (WebKitGTK, which the app lets show them) and in browsers that allow it; not on Android, whose webview has none. Each reminder comes once on a device; one missed while Ox was closed comes when Ox opens, if it was due within the last 7 days (a setting). More than three at once share one notice. | S |
| OX-91 | `reminders:list` lists the open tasks with reminders, soonest first, opening the chosen one; `reminders:open-last`, `complete-last` and `snooze-last` act on the reminder shown last; `reminders:test` shows a test reminder (and asks a browser for leave to notify). The status bar shows the time of the next reminder due within a day. | S |

## Architecture

```mermaid
flowchart LR
    subgraph UI["Webview (TypeScript)"]
        ED[CodeMirror 6<br/>+ Vim]
        PANES[Panes: outline, backlinks,<br/>local graph, tags, terminal]
        HTML[Sandboxed iframes<br/>lazy, cached]
        CMD[Command registry<br/>keymap, vimrc]
    end
    subgraph CORE["ox-core (Rust)"]
        W[File watcher]
        P[Parser: Markdown, HTML,<br/>YAML, tasks]
        IDX[(SQLite + FTS5<br/>index, rebuildable)]
        SCH[JSON Schema<br/>validator]
        MCP[MCP server]
    end
    FS[(Vault folder<br/>.md .html assets<br/>.ox/ .hydrox/)]
    CC[Claude Code]
    HX[hydrox CLI]
    ED <--> CMD
    UI <-->|IPC| CORE
    W --> P --> IDX
    FS --> W
    CORE -->|save| FS
    MCP --> IDX
    CC <-->|MCP| MCP
    CORE -->|fmt, validate| HX
```

- **Headless core, thin UI.** `ox-core` owns files, parsing, the index, schemas and the MCP server, and runs either inside the desktop app or as `ox serve` without a UI. Agents and the editor use the same core, so they see the same index and the same save path.
- **Desktop shell:** Tauri 2 (Rust backend, system webview). It is lighter than Electron and the Rust core is shared with the CLI. The risk is Linux: Tauri uses WebKitGTK there, which is slower and less consistent than Chromium. Test the HTML rendering rules on Fedora in M0; if WebKitGTK fails the targets, move the same TypeScript UI to Electron and keep the Rust core as a sidecar.
- **Index:** SQLite with FTS5, holding notes, headings, links, tags, tasks, frontmatter fields and Hydrox IDs. Rebuilt incrementally from file-watch events; `ox index --rebuild` reproduces it.
- **Config lives in `.ox/`:** `config.toml`, `keymap.toml`, `vimrc`, `tags.yaml`, `schemas/`, `templates/` (or a configured folder such as `Templates/`), `extensions/`, `workspace.json`. As with `.hydrox/`, the dot-directory keeps infrastructure out of the way.
- **Obsidian coexistence:** Ox ignores `.obsidian/` except for one-time imports (hotkeys, vimrc, daily-note settings). Both apps can open the same vault during the switch-over.

## Non-functional requirements

| ID | Requirement |
| --- | --- |
| ONFR-1 | Cold index of a vault of 5,000 notes under 5 s; incremental update after a save under 50 ms. |
| ONFR-2 | Keystroke-to-paint under 16 ms (p95) in a note with 20 HTML blocks and 1,000 lines. |
| ONFR-3 | Open a note under 100 ms; quick switcher results under 50 ms per keystroke. |
| ONFR-4 | Idle memory under 300 MB with the default layout. |
| ONFR-5 | Ox never rewrites a file the user did not edit; saving an unchanged note produces identical bytes. |
| ONFR-6 | Works offline; no network calls except those an extension or agent makes. |
| ONFR-7 | Licence AGPL-3.0, matching Hydrox. |

**Recommended stack**

| Layer | Choice | Why |
| --- | --- | --- |
| Shell | Tauri 2 (fallback Electron) | Small footprint; Rust core shared with CLI and MCP |
| Editor | CodeMirror 6 + `@replit/codemirror-vim` | Same engine as Obsidian; maintained Vim mode |
| UI | TypeScript + SolidJS, one CSS file with variables | Fine-grained updates without a virtual DOM; small |
| Markdown | `lezer-markdown` in the editor; `pulldown-cmark` + `comrak`-style extensions in the core | One grammar per side, both CommonMark-compliant |
| HTML text extraction | `html5ever` | For search and `.html` frontmatter |
| YAML | `serde_yaml`-compatible YAML 1.2 loader, safe mode | Matches Hydrox NFR-5 |
| Schemas | `jsonschema` crate (core), `ajv` (editor hints) | Both support 2020-12 |
| Index | SQLite + FTS5 via `rusqlite` | Same choice as Hydrox |
| Math, diagrams | KaTeX, Mermaid | Already used in the vault |
| Terminal | xterm.js + `portable-pty` | Claude Code inside Ox |
| Agents | `rmcp` (official Rust MCP SDK) | Standard tool interface |

## Milestones

Each milestone ends with Ox usable for something real, so daily use starts early and drives priorities.

1. **M0 Spike (1 week):** evaluate ZenNotes against this document; build a Tauri + CodeMirror 6 + Vim prototype that opens the vault and renders a note with 50 HTML blocks. Decide fork-or-build and Tauri-or-Electron from measurements.
2. **M1 Editor and navigation:** open vault, file tree, editing with Vim and vimrc, command registry, keymap, command palette, quick switcher, splits and pinned pane, outline, wikilink completion and rename. Covers OX-1, OX-2, OX-4, OX-5, OX-12, OX-14–17, OX-21. *Ox can now replace Obsidian for writing.*
3. **M2 Rendering:** live preview, callouts, math, Mermaid, HTML blocks and `.html` documents under the four rendering rules. Covers OX-3, OX-6, OX-8–10.
4. **M3 Daily work:** index, daily notes, templates, tasks index and `tasks` block, `query` block with HTML view, backlinks, local graph, tags, search, workspaces. Covers OX-13, OX-18, OX-19, OX-22–28, OX-30, OX-31. *The daily note works without Obsidian.*
5. **M4 Schemas and agents:** tag registry, schemas and frontmatter hints, MCP server, Claude Code install, terminal pane, external-edit handling. Covers OX-32–34, OX-36–39.
6. **M5 Hydrox:** OX-41–45, timed to follow Hydrox M1 (format and gate).

After M4, features are proposed in [PROPOSALS.md](PROPOSALS.md) (or a file of their own) and added here when built:

- **Depth (3DMD):** OX-47–51, built 2026-11-28 (proposal 3). Brought to spec 1.0 on 2026-12-04, when the reference and the spec settled where they had differed; the same day, rendered tables were made to follow the depth, and depth 1 (the untagged text) was offered in every tagged note.
- **Templates with logic:** OX-52–55, built 2026-11-28 (proposal 1).
- **Citations:** OX-56–60, built 2026-11-28 (proposal 2).
- **ipywidgets in notebooks:** OX-61–63, built 2026-12-01 (proposal 4). Widgets in exports wait for exports of notebook outputs (step 5 of [NOTEBOOKS.md](NOTEBOOKS.md)).
- **Ox on Android:** OX-64–68, built 2026-12-01 (proposal 5); checked on an Android 16 emulator, not yet on the user's phone.
- **Syncthing plugin:** OX-69–73, built 2026-12-02 (proposal 6); checked against Syncthing 2.1.7 (two instances syncing a scratch vault, over HTTP and HTTPS), in WebKitGTK, on the Android 16 emulator against a stand-in, and with a stand-in for its API in the tests; not yet with Syncthing-Fork on the user's phone.
- **Git plugin:** OX-74–78, built 2026-12-02 (proposal 7); both backends tested against local repositories and libgit2's HTTPS against `git http-backend` with a token, fetched from GitHub over HTTPS, and checked in WebKitGTK and on the Android 16 emulator.
- **Banners:** OX-79–81, built 2026-12-03 (asked for directly); checked on a copy of a vault note with a banner in headless Chrome, at phone width, and in WebKitGTK (dragged there with GTK mouse events); not yet on the Android emulator.
- **Tables:** OX-82–84, built 2026-12-03 (asked for directly). Checked on copies of vault notes with wide tables (up to 16 columns) in headless Chrome; at phone width with CodeMirror on Chrome's EditContext, as on Android; in WebKitGTK with GTK clicks and keys, Shift+Tab included; and on the Android 16 emulator, with taps, key events, a long press for the menu and a sideways swipe. Not yet on the user's phone.
- **Pane zoom:** OX-85–86, built 2026-12-03 (asked for directly). Checked in headless Chrome (Alt+Z, the button, the palette, moving to other panes, a split, a reload) and in WebKitGTK with GTK keys and clicks; the phone shows no button.
- **Deadline calendar:** OX-87–88, built 2026-12-07 (asked for directly). Checked in headless Chrome at desktop and phone width, and the layer toggles in WebKitGTK with GTK clicks.
- **Reminders:** OX-89–91, built 2026-12-07 (asked for directly). Checked in headless Chrome (notices, buttons, the list, `reminders:set`, a reminder coming on the minute, system notifications) and in WebKitGTK, off screen, on a private session bus: there notification permission is asked only from a click or a key, the app grants it, and the notification goes to `org.freedesktop.Notifications`. Not yet in the desktop app itself, nor on Android, where reminders come only inside Ox.

**Acceptance tests (end-to-end):**

- [ ] Open a vault with no `.ox/` folder; the index completes under 5 s and the switcher finds any note by name, alias or heading.
- [ ] Imported hotkeys work: daily previous/next, focus left/right, split, toggle sidebars, open command palette.
- [ ] `exmap` in the vimrc maps a Vim key sequence to `daily:today`.
- [ ] Today's daily note opens pinned in the left pane; opening notes from the switcher never replaces it.
- [ ] A daily template's `tasks` blocks show the same tasks as Obsidian's Tasks plugin on the same day.
- [ ] Completing a task from a query result updates its source line; a 🔁 task gets its next occurrence.
- [ ] The deadline timeline renders from a `query` block with an HTML view script.
- [ ] A note with 50 large HTML blocks scrolls smoothly and typing stays under 16 ms per keystroke.
- [ ] `![[report.html]]` embeds an agent-written HTML report; its scripts run only after opt-in and cannot read the vault.
- [ ] Typing `#to` offers `todo/later`, `todo/learning`, … from the registry; `#nonsense/x` gets a warning.
- [ ] In a Hydrox repo, a sample record with a missing required key shows an inline error naming the key; saving runs `hydrox fmt` and the bytes match Hydrox's canonical form.
- [ ] `[[SMP-01JD…]]` opens the record wherever it sits in the tree.
- [ ] Claude Code, via MCP, reads the active note and selection and writes a reply note that appears in Ox without a reload.
- [ ] Delete `.ox/index.sqlite` and rebuild; switcher, backlinks and task queries return the same results.

## Open decisions

- [ ] Fork ZenNotes or build from scratch using it as a reference (decide after the M0 spike).
- [ ] Tauri vs Electron, decided by WebKitGTK measurements on Fedora in M0.
- [ ] How `.html` files store metadata: the `<script type="application/yaml">` block proposed above, or sidecar `.yaml` files.
- [x] Replacement for Obsidian Sync across devices: Syncthing or Git, both to be supported (decided 2026-12-01, with proposal 5); Ox reads the folder either keeps, and plugins that make each easier to use from the Ox window are proposals 6 (Syncthing, built 2026-12-02 as OX-69–73) and 7 (Git, built 2026-12-02 as OX-74–78).
- [ ] Which code-block renderers to port first once the extension API exists.
- [ ] Whether Ox's own schemas live in `.ox/schemas/` only, or Ox adopts `.hydrox/schemas/` as the single location even in non-Hydrox vaults.

