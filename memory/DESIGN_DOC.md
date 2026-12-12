---
aliases:
  - Ox editor MVP requirements
tags:
  - ox
  - hydrox
  - requirements
created: 2026-11-26
updated: 2026-12-11
status: draft
---

# Ox Editor MVP Design Document

## Purpose and scope

Ox is a personal, keyboard-first editor for a folder of Markdown and HTML files. It replaces Obsidian for one user's daily work and is the editor client for Hydrox repositories (Hydrox's design is kept outside this repository). It is a separate project from Hydrox: Hydrox is strict (validation gate, immutability, signatures), Ox is permissive. They share one thing, the schema format.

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
| OX-12 | Split panes (horizontal and vertical), tabs per pane, focus movement between panes by command. A pane can be **pinned** so navigation never replaces its note. `tab:reopen` (Ctrl+Shift+T, Obsidian's `workspace:undo-close-pane`) reopens the tab closed last in its pane at its place, with its history, mode and view, the note where it was left (added 2026-12-07). | M |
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

**Notebooks** — added 2026-12-08 from [NOTEBOOKS.md](NOTEBOOKS.md), when its last step was built (as part of proposal 13, [QUARTO.md](QUARTO.md)). Reports with code in them, run inside Ox, with their outputs kept: Jupyter notebooks (`.ipynb`) as notes, and Markdown notes whose code blocks run, their outputs in a notebook beside them. The core reads and writes the files and runs the kernels (`notebook.rs`, `kernel.rs`); the Notebooks plugin holds the commands.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-115 | A Jupyter notebook (nbformat 4) is a note: edited as Markdown text, its Markdown cells as they are, code cells as fences in the kernel's language, a first raw cell holding YAML as the frontmatter, other raw cells as `raw` fences, with the cell map (kinds, ids, lines) kept beside the text, never in it. Writing keeps the file's own layout (key order, indent, final newline), cell ids, metadata, attachments, outputs and unknown fields: files from Jupyter, VS Code and Colab round-trip byte for byte. Links, tags, tasks and headings come from Markdown cells; `[[Analysis]]` finds `Analysis.ipynb` when there is no `Analysis.md`; task edits, renames, search and replace and property edits work on notebooks. Cells split, merge, insert and change kind from commands and the divider's menu. Older formats are refused with how to upgrade them. | S |
| OX-116 | A code cell's saved outputs show under it: printed text and errors in their colours (carriage returns settled as Jupyter does), images, Markdown, LaTeX, JSON, pandas tables as Ox's tables, Plotly charts (plotly.js loaded the first time, no network), other HTML in a sandboxed frame; long text folds (`output_lines`). Search finds text in outputs, marked **output**, unless the note's `search-outputs: false` or the plugin's `search_outputs` leaves them out. | S |
| OX-117 | Kernels (desktop app and browser): found where Jupyter finds them and in `kernel_dirs`, chosen per notebook (`metadata.kernelspec`); run the cell (Ctrl+Enter), run and go on (Shift+Enter), run all, above or below, interrupt, restart, shut down and clear outputs; runs queue, outputs stream in and are written into the notebook as each cell finishes, and the toolbar shows the kernel's state. Each kernel runs in its own process group, stopped with Ox (and found and stopped on the next start if Ox died). | S |
| OX-118 | A Markdown note with `jupyter:` in its frontmatter (Quarto's or Jupytext's form) runs: its code blocks in the kernel's language are its cells, with the bars and commands a notebook's have. Outputs go in a notebook beside it, `_Report.ipynb` for `Report.md` (named `Report.ipynb` until 2026-12-08; opening a vault renames such a sidecar when its `metadata.ox.paired` names the note and the new name is free), rebuilt from the note when cells run and when its last tab closes, outputs matched to blocks by label, text and place, and shown dimmed as *code changed* once the block's code differs from what made them. The sidecar is kept out of the way (greyed under its note in the file tree, read-only when opened, out of the switcher, backlinks, tags and tasks; search hits in its outputs are the note's), moves and goes to the trash with its note, and is never overwritten silently: a notebook of its own in its place, or a sidecar edited outside Ox, is asked about. `notebook:unpair`, or taking `jupyter:` out (which asks), makes it a notebook of its own. | S |
| OX-119 | Exports of a notebook or a note that runs put each cell's saved outputs after its code, with Quarto's cell options applied (`#\| echo: false` leaves the code out, `output: false` the outputs, `include: false` both, `output: asis` prints text as Markdown, `eval: false` cells have none): in HTML and PDF as Ox shows them (images as data URIs, HTML without its scripts, `#\|` lines not shown, Plotly charts drawn by the editor when exported from the app, else their saved picture or a line), in Markdown as code blocks, with images written to a folder beside the export (`Note_files/output-1.png`). Widgets export as their text. | S |
| OX-120 | Embeds by label: `![[Analysis.ipynb#^fig-load]]` and Quarto's `{{< embed Analysis.ipynb#fig-load >}}` (`echo=true` adds the code) show the saved outputs of the cell labelled `fig-load` (`#\| label: fig-load`) in a notebook, or in a note that runs (from its sidecar), in live preview, following when the cell runs again, and in exports. | S |
| OX-121 | `notebook:to-note` makes the open notebook a note that runs (`Analysis.md`, its text with `jupyter:` naming its kernel, and `_Analysis.ipynb` beside it with the outputs); `notebook:to-notebook` makes a note that runs a notebook of its own (`Report.ipynb`, its text as cells and its outputs kept; the sidecar goes to the trash). Links follow; both ask first. | S |

**ipywidgets in notebooks** — added 2026-12-01 from proposal 4 in [PROPOSALS.md](PROPOSALS.md), when it was implemented. Notebooks themselves are OX-115–121 above.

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
| OX-109 | A table in a tab of its own (the Table tab plugin, on by default; added 2026-12-07, asked for directly): the ▦ button on a rendered table in live preview, beside *Edit source*, or `table:tab` with the cursor in it, opens `ox:table` (**Table · Note**), a grid of the table as written whatever the note's depth: every row, cells' depth tags drawn dimmed, and in a note that uses depth tags a Depth column for the tag after a row's closing pipe (`2` typed is written `{d2}`; the header row takes none). Cells are edited as in place (OX-83's keys), plus arrows or `hjkl`, `g`/`G`, Enter/`i`/`a`/F2, `u`/Ctrl+Z and Ctrl+R/Ctrl+Shift+Z, `m` or right-click for OX-84's menu, `o` for the note; the `table:*` commands act on its current cell while it is the active tab. The tab is one more view of the note's document (an editor never shown, with its own undo history), so its typing is saved as the note's is and the note's tabs follow it; the table is followed through edits around it, and the tab remembers it by its place and header. A tag after a row's closing pipe is the row's, not a cell, wherever tables are lined up. | S |
| OX-132 | Rows and columns moved in the Table tab (added 2026-12-11, asked for directly): Shift+↑/↓ or `K`/`J` move the current row, Shift+←/→ or `H`/`L` the current column with its alignment (Alt+←/→ stay back and forward). Each body row has a handle to its left and each column one above it: dragged (by mouse, pen or finger), the row or column goes to the gap under the pointer, shown by a line, in one change to undo, and the grid scrolls at its edges; Escape drops the drag, and a click, right-click or tap on a handle (or a finger held on it) opens OX-84's menu for that row or column. The header row has no handle, and the Depth column, the tag after each row, neither moves nor takes column commands. | S |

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

**Git: chosen folders, several repositories, and a panel** — added 2026-12-07 from proposal 11 in [PROPOSALS.md](PROPOSALS.md), when it was implemented. It extends the Git plugin (OX-74–78): each repository is a folder of the vault (`crates/ox-core/src/git/repos.rs`, `ui/src/plugins/git/panel.tsx`).

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-92 | The repositories the Git plugin syncs are folders of the vault, listed in the vault root's `.ox/config.toml` as `[[plugins.git.repos]]` (with no list, the vault's root; an empty list, none): a folder at the top of its own repository, or a folder inside a bigger one (only its files committed). Each may set its own name, commit message, automatic sync and backend over `[plugins.git]`'s, and on the device its own HTTPS user name, token and author (`[plugins.git.device."<folder>"]`, never in the vault). Only the root's `.ox` is read. A repository never stages another listed repository's folder or any folder with its own `.git`, nor `.ox/index.sqlite*` and `.ox/workspace.json` at any depth; a submodule's pointer is left alone. Paths are vault paths to the editor; a path belongs to the listed repository with the longest folder that holds it. One operation at a time in each repository; their statuses are asked at once; the watcher ignores `.git` at any depth. | S |
| OX-93 | `git.repos` lists the repositories with their own settings and the folders with a `.git` not listed; `git.repos.set` adds one (keeping the root first when the list is made in a vault whose root is a repository), changes its settings or takes it off, rewriting only `[[plugins.git.repos]]` in the file (and the device's own file for its device settings). `git.log` gives a repository's, a folder's or a file's last commits through both backends. | S |
| OX-94 | `git:sync` syncs every repository in turn, summed up in one notice; `git:sync-repo`, `git:commit`, `git:pull`, `git:push`, `git:changes`, `git:conflicts` and `git:abort` act on the repository the Git panel's focus is in, else the active note's, asking when there are several and neither says; `git:add-repo`, `git:remove-repo` and `git:repo-options` manage the list. Automatic sync runs per repository, from its own settings or the plugin's. The status item reads as before with one repository; with several it sums them up (`Git: 2 repos · 3 changed · ↑1`), the worst first, a line each on hover; a click shows the Git panel. | S |
| OX-95 | The Git panel (`git:panel`), in the right sidebar beside the outline and in the Panels drawer on a phone: Sync all and Add repository at the top; for each repository its name, branch and commits to push and pull, Sync, Pull and Push and a menu (give up the pull, its options, stop syncing it), a commit box (Ctrl+Enter, the template's message when empty), its conflicts, its changed files (lettered; click to compare with the last commit, middle-click or Ctrl+click in a new tab, a menu to go back to the last commit or restore), its last ten commits with author and time, and the last operation and any problem. `j`/`k`, `g`/`G`, Enter, Ctrl+Enter, `h`/`l` move, open and fold. | S |

**Who wrote what** — added 2026-12-07 from proposal 9 in [PROPOSALS.md](PROPOSALS.md), when it was implemented. No accounts: who you are is your Git identity, and Git keeps the record; Ox adds the agents' changes Git cannot see. Nothing about authorship is written into notes (no `contributors:`; `authors:` is never touched). `crates/ox-core/src/people.rs`, `agent_changes.rs`, `ui/src/plugins/git/history.tsx`, `gutter.ts`, `blame.ts`, `ui/src/people.ts`.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-96 | Who you are (`people.me`, for a note or the vault): the Git settings of the repository holding the note (its own, then the machine's), else the machine's `~/.gitconfig` (read without a repository, so the vault need not be in Git), else the Git plugin's author settings (the repository's own, then the plugin's; on Android). One person's several names and addresses are joined by `.mailmap` (Git's four line forms; the vault root's and the repository top's), applied to history, blame, the panel's last commits and you. A person's colour is `[people."Name"] color` (bad colours dropped with a warning), else one of eight hues picked from their name, stepped for the light and dark themes and checked for colour blindness against each background; initials and names go with it, so colour is never alone. | S |
| OX-97 | `git:history`: the active note's commits, newest first (message, author, `Co-authored-by:` co-authors, when), with its changes not committed yet at the top; a commit opens read-only in the compare view, the note before it (its first parent's) on the left and after it on the right (one column, the old lines in red, on a phone), with **Go back to this version** (written as a change, through the open editor) and **Back to the history**. `git.log` carries co-authors; `git.version {path, id}` gives the note at a commit and before it, through both backends; a commit id must be hexadecimal. Escape closes the compare view. | S |
| OX-98 | `git:blame`: a gutter, on or off per tab (and kept for each note opened in it), with a bar in each line's author's colour, their initials where the author changes, and the commit on hover; lines changed since the last commit, saved or not, are yours. `git.blame` blames the note as its last commit has it (both backends) and sends that text, which the editor matches to the note now (a Myers line diff, again 300 ms after edits, the marks moving with the text meanwhile). A click on a line, or `git:line-history` at the cursor, shows what its commit changed, or the note beside its last commit. After any Git operation the gutter asks again. | S |
| OX-99 | Agents' changes: each note written through MCP `write_note` is recorded with the agent's name (its `clientInfo` title or name, from the `ox mcp` bridge's `X-Ox-Agent` header or the HTTP session `Mcp-Session-Id` that `initialize` began; else "agent") and the time, as is each the agent chat writes (under its model's name), in `.ox/agents.json` (the device folder on Android), never committed, the newest 1000 for 90 days. A commit of those notes lists each agent's notes in its message and names the agent in a `Co-authored-by: name <slug@agents.invalid>` trailer (not twice), then clears their record; `git.status` gives each changed note's agents, shown in the Git panel; `agents:changes` lists the notes agents changed. | S |

**Capture and review** — added 2026-12-07 from proposal 8 in [PROPOSALS.md](PROPOSALS.md), when it was implemented. Notes taken elsewhere land in one inbox, quickly, from anywhere, and a weekly review puts each where it belongs; it stays a review, not a task manager: tasks go where tasks already live, in the Tasks format. `crates/ox-core/src/inbox.rs`, `ui/src/plugins/inbox/`, the desktop shell's capture window, and `CapturePlugin.kt` and `ReviewAlarm.kt` in the Android project.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-100 | A capture is a note of its own in the inbox folder (`[plugins.inbox] folder`, `Inbox`), named by its minute (`2026-12-07 14.03.md`, then ` 2`…), with `captured:` (`YYYY-MM-DDTHH:MM`) and `source:` in its frontmatter; a line that begins with `[ ]` or `[x]` becomes a task; a picture or file goes into the attachment folder under the same name and is embedded first. Ways in: `capture:quick` (Alt+C), a box over whatever is open (Enter, Shift+Enter, a picture pasted, dropped or chosen; the tabs untouched); `ox capture [TEXT] [--file F] [--source S]` (or stdin) and `ox-desktop --capture [VAULT]` (a small window that closes after), both writing the files directly without opening the vault, never over a file; the MCP `capture` tool (the agent as source, recorded as the agent's change); on Android, the Share menu (text, links, pictures) and a launcher shortcut, which open the box with what came. | S |
| OX-101 | `review:inbox` opens the review (`ox:review`): the inbox (oldest capture first), the folders in `sources`, then the open tasks (Tasks' global filter applied) in daily notes older than `daily_tasks_after` days (7; a task under another open task goes with it), one item at a time. Keys: `t` a task in a note (a note and heading picked, then *When?* — `fri`, `due fri`, both; written as the Tasks plugin writes it, with the global filter and created date if set); `x` done (`- [x] … ✅` dated the capture's day, under the `work_log` heading of that day's daily note, made from its template, the heading added at the end if missing; a daily note's task done in place); `c` cancelled (`- [-] … ❌`, or the Dataview field, the same way: a daily note's task in place, else under that day's `work_log` heading; added 2026-12-07, asked for directly); `m` under a heading of a note (or at its end); `n` a note of its own (folder and name from the first line, a template optional; a whole note keeps its frontmatter); `s` skip, Shift+S back; `d` to the trash (a daily note's task cancelled in place, as `c`); `e` edit first; `u` undo; `o` open. Selecting part of an item acts on that part alone. Places offered: the last eight used, then notes found by full-text search on the item's longest words, then anything typed (`note#heading`; Alt+Enter a new note). | S |
| OX-102 | Each action (`review.act`) writes where the item goes, then takes it out of where it was (the rest of a note, or the note to the trash when nothing is left), through the save path, rewriting only those lines (inserted after the last line of the heading's section, outside code blocks and frontmatter, line endings kept); a note whose hash, or a task line that, changed since it was listed is skipped with a notice; if the second write fails the first is put back. `review.undo` puts every file back as it was if none changed since (a trashed note's copy in `.trash` removed). | S |
| OX-103 | The cycle: the last review's date in `.ox/review.toml` (in the vault, for every device), written when the review reaches its end; a review is due weekly on `review_day` at `review_time` (Monday 09:00; `never` turns it off), counting one done up to three days before. A status item counts what waits (nothing when nothing waits) and says *review due* (as a warning, which marks the Files button on a phone); a click starts the review. When one falls due with something waiting, a notice with **Start** comes once per due time, with a notification from the system while Ox is open (`system`); on Android, the system's notification at the review time from an alarm, whether Ox is open or not, set again after a restart or an update; tapping it starts the review. Bad settings (a folder outside the vault, a day, a time) are refused when saved. | S |

**Comments** — added 2026-12-07 from proposal 10 in [PROPOSALS.md](PROPOSALS.md), when it was implemented. A comment is a footnote, so it reads in Obsidian and any Markdown tool; who wrote it comes from proposal 9.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-104 | A comment is a footnote labelled `c` and a number (the next free one; ordinary footnotes keep theirs): the reference after the words it is on, highlighted (`==words==[^c1]`), or inside a highlight that was there before (`==words[^c1]==`, which resolving leaves), or alone (at the cursor; after a selection over several lines or one holding `==`); the definition `[^c1]: **Name**, YYYY-MM-DD HH:MM: words` (local time) with replies as indented `- **Name**, time: words` items and further lines indented, at the end of the note after any definitions there. HTML notes: `<mark>words</mark><a class="comment-ref" href="#c1" id="c1-ref"><sup>c1</sup></a>` and a `<section class="comments">` (before the `</body>` line, else at the end) holding `<div class="comment" id="c1">` with a `<p>` per remark (`class="reply"`, `<br>` for line breaks, escaped). A notebook's Markdown cell keeps its threads at the cell's end. `comments.edit {path, text, op}` works on the editor's text (unsaved edits and all) and returns the changes in editor offsets, signed by `people.me`: `add` (refused in frontmatter, code blocks, inline code, a comment's definition, an HTML tag, a note with an unclosed code fence, with no words, or with no name), `reply`, `edit` (a remark's words; the time kept), `resolve` (the reference, the definition, the highlight Ox added and the blank line it leaves; an HTML section with its last thread). Only the lines changed are rewritten (CRLF kept); add then resolve gives the note back byte for byte. `comments.list` gives a note's threads (their words, the reference's line or none when it is gone, the definition's line), `comments.all` every thread in the vault, newest remark first. The UI reads threads with a parser that agrees with the core's on shared golden cases. | S |
| OX-105 | In live preview a comment's reference is a marker with its author's initials, its words highlighted in their colour (proposal 9's), mixed into the page so the text keeps its ink; hovering either shows the thread (each remark's author, colour, time and words) with Reply, Resolve and Panel; a click on the marker shows the thread in the panel. While the Comments plugin is on, comment definitions fold, consecutive ones together, into *💬 N comments* (the panel) and *as written* (the cursor into them, which shows them as text). Ordinary footnotes are drawn as superscripts with their text on hover, `^[inline]` ones as an asterisk. | S |
| OX-106 | The Comments plugin (on by default): `comment:add` (a box quoting the selection: Enter adds, Shift+Enter a new line, Esc cancels), `comment:reply`, `comment:edit` (your last remark in the thread, by your name from `people.me`), `comment:resolve`, `comment:next` and `comment:prev` (round the note, selecting the words), `comment:panel` and `comment:all`. Every change goes through the editor as one undoable transaction, asked again if the note changed meanwhile (a new comment is refused instead). The panel (right sidebar; the Panels drawer on a phone) lists the note's threads in their order, the one under the cursor marked, or every thread in the vault, newest first, found by words, authors or note; each with its words, remarks (initials, colour, name, short time) and Reply, Edit (yours) and Resolve. Keys: `j`/`k`, `g`/`G`, Enter (Ctrl+Enter or middle-click: a new tab), `r`, `e`, `x`, `/`, Esc; in a reply box Enter sends. An HTML note shown rendered is listed as saved, and commenting on it points to its source; only the editor a tab shows is ever written to. | S |
| OX-107 | Agents through MCP: `comments` (a note's threads), `add_comment` (a passage quoted exactly, within one line, `nth` for which occurrence), `reply_comment` and `resolve_comment`, under the agent's name (as OX-99 names it) and recorded as its change. Resolving is refused unless `[plugins.comments] agents_resolve` is on (off by default). | S |
| OX-108 | Exports leave comments out (references, definitions and the highlights Ox added; one there before stays, embedded notes' too) unless kept: the export box's and the plugin's *Keep comments*, `comments` in `export.render`, `ox export --comments`. | S |

**Send to** — added 2026-12-08 from proposal 12 in [PROPOSALS.md](PROPOSALS.md), when it was implemented. A note keeps the options for a program in its frontmatter, under the program's name, so the command that turns it into slides or a PDF lives with it (rather than in a code block in the body, to copy into a terminal). The core builds and runs the command line (`crates/ox-core/src/sendto.rs`).

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-110 | A note's options for a program are a mapping under the program's name in its frontmatter (`pandoc: {to: revealjs, output: "${this.stem}.html"}`). They become its command-line options in the order written (the YAML is read again from disk, not the index's sorted JSON): one letter `-K`, longer `--key`, a key starting with `-` as written; `true` the option alone, `false` or empty nothing, a value after it as its own argument, a list the option once per item, a mapping the option once per entry as `key=value` (an empty entry `key` alone); deeper nesting is an error naming the option; `true`, empty or `{}` for the program itself: no options. Values may use `${this.stem}`, `${this.name}`, `${this.ext}`, `${this.path}`, `${this.folder}`, `${vault}`, `${today}` and `${this.<key>}` (a plain frontmatter value); `$${` is a literal `${`, an unknown variable an error listing the known ones, a leading `~/` the home folder. The program runs in the note's folder: the program's `command` (default its name), its `args`, the options, any extra arguments, then the note's file name; it reads the note as it is. `output` (or `o`) names its output file. | S |
| OX-111 | The Send to plugin (`[plugins.sendto]`, on by default) decides which programs may run, wherever the request comes from: those in `allowed` (one per line; `"pandoc"` unless set) or with a table of their own (`[plugins.sendto.programs.<name>]`: `command`, `args`, `timeout`, default 300 s), or any program on `PATH` with `allow_all`; never a name with a folder in it or one starting with `-` or `.`. With the plugin off, nothing runs. A key holding options that names a program on `PATH` but is not allowed is listed as refused, with how to allow it. | S |
| OX-112 | `ox send-to PROGRAM NOTE [-v VAULT] [--dry-run] [-- EXTRA…]` prints the command line (`cd FOLDER && …`) and runs it with the terminal's input and output, exiting with its status; `--dry-run` only prints it. Allowed programs only; nothing is asked. A program that cannot be found says to set `command` to its full path. | S |
| OX-113 | `sendto:run` (desktop app and browser; not on Android, `features().send_to`) saves the note (with autosave on), lists the programs it has options for (`sendto.programs`), asks which when there are several, and shows a command line this device has not run, or whose options changed, with its folder: **Run** (Enter) or **Don't run** (Escape). Approvals are per device, of the program, command, folder and arguments (the note's text may change), in `.ox/sendto.json` (the device folder where there is one), never committed. `sendto.run` refuses a line not approved unless asked to approve it, and stops a run (and what it started) after its time limit. The notice says what it wrote (**Open**) or the last line of its errors, with **Output** for all it printed. | S |
| OX-114 | Agents through MCP: `send_to {path, program?}` (the program may be left out when the note has options for one). An approved command line runs at once; a new or changed one is shown in Ox naming the agent, for up to two minutes, and runs only on **Run**; with no Ox window open it is refused, saying to run it once from Ox. The reply gives the command line, the exit status, the output file and the end of the program's output and errors. | S |
| OX-133 | Programs for every note in Send to (added 2026-12-11, asked for directly): a program's table may say `every_note = true`, so it is offered for every Markdown note with no key in its frontmatter (and `title`, how the list names it); Quarto's render is one while the Quarto plugin is on, as **Render with Quarto**. Such a program is listed when allowed and installed, and left out by a note that names it (`quarto: false`); options under its name run as any program's. `sendto:run` lists the note's programs, then those for every note, each with its command line, and asks which, by a picker filtered as you type, whenever there is more than one or the only one is for every note; a plugin may run its own program its own way when it is picked (Quarto's render, with its notice). `send_to` and `ox send-to` run one by name; without a name, `send_to` takes only a program the note names. | S |

**Quarto** — added 2026-12-08 from proposal 13 ([QUARTO.md](QUARTO.md)), when it was implemented. Quarto's documents (`.qmd`) are notes, and Pandoc's and Quarto's additions to Markdown are Ox's, in `.md` notes too: the syntax is the core's (`pandoc.rs`, `export/quarto.rs`, `ui/src/editor/pandoc.ts`); the Quarto plugin runs the `quarto` program.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-122 | `.qmd` files are Markdown notes (with `.md`, `.markdown` and `.3dmd`: one list in the core and one in the UI): indexed, edited in live preview, renamed with their links rewritten, commented, exported and sent to programs. Links name one with its extension (`[[Talk.qmd]]`); a bare `[[Talk]]` finds `Talk.3dmd`, `Talk.qmd`, `Talk.html` or `Talk.ipynb`, in that order, when there is no `Talk.md`, is not shown as unresolved, and stays bare on rename. A `.qmd` shows by the name it is linked by; the rename box selects the name without its extension. `kind:qmd` in search. | S |
| OX-123 | Pandoc's and Quarto's syntax in every Markdown note, in live preview and HTML and PDF exports: fences with their language in braces (`{python}`, `{r, echo=FALSE}`) highlighted, run and drawn in that language, `#\|` option lines left out of what is drawn; attribute blocks (`{#id .class key=val}`) on headings (an id, cut from the heading's text in the outline and links), images (sizes) and fences, dimmed away from the cursor, leaving 3DMD depth tags alone; fenced divs (`:::`, nested), drawn with a thin bar naming their classes, `.callout-*` divs as callouts (the title from `title=` or the first heading). Markdown exports keep it all as written (GitHub-flavoured ones make callout divs alerts). | S |
| OX-124 | Cross-references: labels from figures (`![cap](img){#fig-x}`, figure divs, `#\| label:` with `fig-cap`), tables (`: Caption {#tbl-x}`), equations (`$$ … $$ {#eq-x}`) and sections (`{#sec-x}`), numbered by kind; `@fig-x`, `[@fig-x]` and `[-@fig-x]` with Quarto's prefixes are references, never citations: chips reading "Figure 1" (a section's heading), the caption on hover, a click to the label, `?@fig-x` for a missing one; typing `@fig-` completes the note's labels. HTML exports link them and number captions and equations. | S |
| OX-125 | Shortcodes, outside code: `{{< include _intro.qmd >}}` (relative to the note; `/` starts at the Quarto project, the nearest folder with `_quarto.yml`) is a link (backlinks, renames rewrite it), shown as an embed and copied into exports; `meta`, `kbd`, `video` and `pagebreak` are drawn; others are dimmed and kept; `{{{< x >}}}` is text. The plugin API gains `registerDivRenderer(class)` and `registerShortcode(name)`; HTML exports draw plugin shortcodes. | S |
| OX-126 | The Quarto plugin (on by default): `quarto:render` runs `quarto render NOTE` in the note's folder and `quarto:render-project` `quarto render` at its project's root (desktop app and browser), through Send to: `quarto` is allowed while the plugin is on and needs no options in the frontmatter, its command lines are approved per device like any other, `[plugins.quarto] command` and `timeout` set the program; the notice opens the file Quarto says it wrote. `quarto:preview` runs `quarto preview` in a terminal beside the note. `{{< var key >}}` shows a value from the project's `_variables.yml`; `::: {.panel-tabset}` shows a tab per heading. | S |
| OX-127 | A `.qmd` note runs as Quarto runs it with Jupyter, without `jupyter:`: when it has a cell in braces and names no other `engine:`, in an installed kernel for its first cell's language (`python3` first); a `.md` note still needs `jupyter:`. Its outputs go in `_Talk.ipynb`, which Quarto leaves alone. In any note or notebook, `#\| eval: false` cells are not run, and the run says how many were skipped. | S |

**Panels in tabs** — added 2026-12-11 from proposal 16 ([PROPOSALS.md](PROPOSALS.md#16-panels-in-tabs)), when it was implemented. A sidebar panel moved into a pane is a tab like a note's, drawn by the same `render()` as in its sidebar, with the path `ox:panel:<id>` (`panelTab`, `removePanelTab` and `noteTab` in `ui/src/layout.ts`; `movePanelToTab`, `movePanelToSplit` and `movePanelToSidebar` in `ui/src/sidebars.ts`). It is in one place at a time, and only its plugin, or the user moving it back, takes it away.

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-128 | Any sidebar panel moves into a pane as a tab: its sidebar tab dragged onto a pane's middle or tab bar adds it there, onto an edge splits the pane and puts it in the new one; `panel:move-to-tab` picks a panel in the sidebars and adds it to the active pane. While in a tab it is in no sidebar. It goes back where its tab is dropped on a sidebar, or by `panel:move-to-sidebar` (the active tab's panel, the one panel in a tab, or one picked) to the end of its home section's tabs, shown there. On a phone, by the commands; a panel in a tab shows in the one pane rather than a drawer. | S |
| OX-129 | A panel's tab does not close: it has no ×, and `tab:close`, a middle-click and `tab:close-others` leave it, with a notice naming the ways it goes. The pane holding one stays: `pane:close` says why instead, and `pane:close-others` closes only the panes without one. Turning its plugin off removes the tab (and the pane, when it empties and is not the last); turning the plugin on again puts the panel in its sidebar. | S |
| OX-130 | Panels about the note follow the note in context: the active tab, or, while a panel's tab is active, the note tab shown last (Outline, Backlinks, the local graph, Comments, Git, the Calendar's day, the file tree's reveal and the Agent chat's note). A heading or comment picked in such a panel brings that note forward first. A note opened from a panel's tab (a link, the file tree, the switcher) opens in another unpinned pane, else in a new tab beside the panel. The status bar shows no path for a panel's tab. | S |
| OX-131 | Panels in tabs are saved with the workspace and come back in their tabs, never in a sidebar as well; one whose plugin is off when the workspace loads is dropped, and comes back in its sidebar with the plugin. `sidebar:reset` leaves them where they are. | S |

**Lint** — added 2026-12-11 from proposal 17 in [PROPOSALS.md](PROPOSALS.md#17-a-markdown-linter-through-send-to), when it was implemented. A command-line Markdown linter that the person installs (markdownlint-cli2, rumdl or another) runs on a note through Send to, and what it finds is marked on the note, as the core's checks are (`ui/src/plugins/lint/`, `crates/ox-core/src/linter.rs`, the `lint` programs in `sendto.rs`).

| ID | Requirement | Pri |
| --- | --- | --- |
| OX-134 | The Lint plugin (on by default; desktop app and browser, `features().send_to`) makes its linter two Send to programs, `lint` and `lint-fix`, from `[plugins.lint]`: `preset` (`markdownlint-cli2`, `rumdl` or `other`), `command`, `args` and `fix_args` (one line each, split as a shell does; empty: the preset's), `timeout` (30 s). Both run on any Markdown note at the vault's root, given the note's vault path (`:path` for markdownlint-cli2, whose paths are globs; `./` before one starting with `-`). `lint` is offered in Send to's list as **Lint the note** when the command is installed; `lint-fix` runs by name only. This device approves them once for every note, for the command and its arguments; a note's own `lint:` options are approved for that note, `lint: false` leaves it out. Any program's table may say the same: `at_root`, `ask_once`, `hidden`. `[plugins.sendto.programs.lint]` tables win. | S |
| OX-135 | `lint:note` (and **Lint the note** in Send to) saves the note (with autosave on; with it off, a note not saved is refused, saying so), runs `lint`, and reads what it printed on both streams: markdownlint-cli2's lines (`path:line[:column] [severity] RULE/alias message`), rumdl's (`path:line:column: [RULE] message`), for another linter rumdl's shape or `path:line[:column] message`, or a pattern with named groups (`pattern`). The note's own problems are marks: warnings drawn with the core's checks, the rule as their source and **Rule** opening its page (markdownlint's, rumdl's); placed in the text the linter read, mapped through edits made while it ran, kept with their lines after and dropped when their first character is deleted. The status bar counts them (a click: the next). The notice gives the count, with **Next**, **Fix**, **Output**, and **Starting config** when the vault has no linter config; status 0 or 1 is a run, any other the linter's failure with its last line. `lint:next` and `lint:previous` move to a mark, wrapping round, and say its rule and message; `lint:clear` takes them off. `on_save` (off by default) lints an open note after each save, quietly, one run at a time per note (a note's save by `lint:note` itself does not count). | S |
| OX-136 | `lint:fix` saves the note and runs `lint-fix` (approved separately, the dialog saying it changes the file), shows the file as fixed at once (one undo takes the fixes back, and saves the note as it was), then lints the note again and says what is left. | S |
| OX-137 | `lint:write-config` writes `.markdownlint.jsonc` at the vault's root, which markdownlint-cli2 and rumdl read: every rule on except those that fire on ordinary notes (MD013, MD018, MD033, MD034, MD041, MD055, MD056 off; MD024 for siblings only; MD025 not counting a frontmatter `title`), a comment on each. Only where the root has no linter config (markdownlint-cli2's, markdownlint's or rumdl's files); never over one (`linter.config`, `linter.write_config`). | S |
| OX-138 | `lint:terminal` asks for the note's folder or the vault and runs the linter there in a terminal beside the note (`folder/**/*.md`, or `**/*.md`, for markdownlint-cli2; the folder, or `.`, for others), under the approval for every note (`sendto.plan_folder`; asked there when it is new). The Terminal plugin makes each `path:line[:column]` of a note in the vault, in any terminal's output, a link that opens the note at that line in another pane, so the terminal stays (with Ctrl, a tab beside it). | S |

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
| Math, diagrams | KaTeX, Mermaid | What Obsidian uses |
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
- **ipywidgets in notebooks:** OX-61–63, built 2026-12-01 (proposal 4). Widgets export as their text (OX-119).
- **Ox on Android:** OX-64–68, built 2026-12-01 (proposal 5); checked on an Android 16 emulator, not yet on the user's phone.
- **Syncthing plugin:** OX-69–73, built 2026-12-02 (proposal 6); checked against Syncthing 2.1.7 (two instances syncing a scratch vault, over HTTP and HTTPS), in WebKitGTK, on the Android 16 emulator against a stand-in, and with a stand-in for its API in the tests; not yet with Syncthing-Fork on the user's phone.
- **Git plugin:** OX-74–78, built 2026-12-02 (proposal 7); both backends tested against local repositories and libgit2's HTTPS against `git http-backend` with a token, fetched from GitHub over HTTPS, and checked in WebKitGTK and on the Android 16 emulator.
- **Banners:** OX-79–81, built 2026-12-03 (asked for directly); checked on a copy of a vault note with a banner in headless Chrome, at phone width, and in WebKitGTK (dragged there with GTK mouse events); not yet on the Android emulator.
- **Tables:** OX-82–84, built 2026-12-03 (asked for directly). Checked on copies of vault notes with wide tables (up to 16 columns) in headless Chrome; at phone width with CodeMirror on Chrome's EditContext, as on Android; in WebKitGTK with GTK clicks and keys, Shift+Tab included; and on the Android 16 emulator, with taps, key events, a long press for the menu and a sideways swipe. Not yet on the user's phone.
- **Pane zoom:** OX-85–86, built 2026-12-03 (asked for directly). Checked in headless Chrome (Alt+Z, the button, the palette, moving to other panes, a split, a reload) and in WebKitGTK with GTK keys and clicks; the phone shows no button.
- **Deadline calendar:** OX-87–88, built 2026-12-07 (asked for directly). Checked in headless Chrome at desktop and phone width, and the layer toggles in WebKitGTK with GTK clicks.
- **Git repositories and panel:** OX-92–95, built 2026-12-07 (proposal 11). Both backends tested with several repositories (the vault a repository, one inside it with its own remote, a folder of the vault's repository synced on its own, a conflict in the inner one), the list written into a copy of the settings; end-to-end through the `git` program in headless Chrome, at desktop and phone width; on the Android 16 emulator, the vault's repository in the Panels drawer, through Ox's own Git.
- **Who wrote what:** OX-96–99, built 2026-12-07 (proposal 9). Both backends tested with a note's history, a commit before and after, blame, `.mailmap` and co-authors, and the agents' trailer in a real commit; identity without Git from the Git plugin's settings; the agent's name over MCP's HTTP session, the bridge's header and with neither. End-to-end in headless Chrome through `ox mcp` and the `git` program; the gutter, a click on a line (GTK mouse events), Escape and the history's keys in WebKitGTK; on the Android 16 emulator, the gutter's marks through Ox's own Git and a tap on a line showing its commit.
- **Capture and review:** OX-100–103, built 2026-12-07 (proposal 8). The core tested with captures (text, a picture beside it, two at once, from the CLI and the capture window without opening the vault), each of the review's actions on a part and on a whole note, done items under the daily note's work log, old daily notes' tasks done and dropped in place, undo of both writes, and when a review falls due; agents' captures over MCP. End-to-end in headless Chrome: Alt+C, the status item and the due notice, a review splitting a capture three ways and acting on old daily tasks. In WebKitGTK: the capture box, the review's keys (Shift+S included) and the capture window's page. On the Android 16 emulator: text shared from another app, captured from the box it opens; the launcher's Capture and Review shortcuts; with the review done, the alarm set for the next one, set again after a reboot; the system's notification when it goes off, which opens the review when tapped. Not yet checked: sharing a picture, a photo from the camera, and the user's phone.
- **Comments:** OX-104–108, built 2026-12-07 (proposal 10). The core tested with golden cases shared with the UI's parser, add, reply, edit and resolve round trips (a kept highlight, CRLF, no newline at the end, notebook cells, HTML), what is refused, exports and the agents' tools; adding and resolving checked byte for byte on scratch copies of a real vault's notes (thousands of round trips). End-to-end in headless Chrome: adding, the panel's keys, next and previous, hovering, an agent's comment over MCP, the vault's list, an HTML note, and the panel at phone width. In WebKitGTK: the comment box (Shift+Enter, Enter), a click on a marker (GTK mouse events) opening the panel at its thread, and the panel's `r` and `x`. On the Android 16 emulator: a comment signed with the Git plugin's author, a tap on its marker opening the Panels drawer at its thread, a reply from the card and resolving, the note saved as it was. Not built: comments on notebook code cells (`metadata.ox.comments`) and on a paired note's code blocks, step 7 of the proposal; a comment there is refused with a message.
- **Table tab:** OX-109, built 2026-12-07 (asked for directly, after tables with depth tags turned out not to be edited in place). Checked in headless Chrome: the button on a table at depth 1, every row and tag in the tab, a cell typed into and the table lined up with its tags kept, a row's depth typed, `table:row-below` and undo in the tab, the note's table following, and `table:tab` from the table's text. Also in WebKitGTK (the button, a cell typed into, Shift+Tab, the Depth column, undo) and at phone size with touch (the button shown without hover, a tapped cell, **+ row**), and the same by touch in the Android app on the emulator, with the review's **c Cancel**. The review's `c` (cancelled) key was added to OX-101 the same day. A fix with it: a note's last tab closed within the autosave delay now saves what was typed (the document keeps the last view's text). Moving rows and columns in the tab, OX-132, built 2026-12-11 (asked for directly): unit tests for moving to any place (tags and alignment following, only the moved lines rewritten), the gap under the pointer and scrolling at the edges; end to end in headless Chrome, the keys, a row and a column dragged with the mouse, a drag dropped with Escape, a handle's menu (clicked and right-clicked), each move one undo step, and a row dragged by touch at phone size. Also in WebKitGTK, off screen with GDK key and pointer events (the keys, a row and a column dragged, a handle's menu, undo), and on the Android emulator with the fingers of `adb shell input` (a row and a column dragged, a handle tapped and held, a move from its menu, and three undos back to the note byte for byte as written). A fix with it: the phone-size check of panels in tabs waits for the chat's box to take the focus, which it does a frame late, before opening the palette.
- **Reminders:** OX-89–91, built 2026-12-07 (asked for directly). Checked in headless Chrome (notices, buttons, the list, `reminders:set`, a reminder coming on the minute, system notifications) and in WebKitGTK, off screen, on a private session bus: there notification permission is asked only from a click or a key, the app grants it, and the notification goes to `org.freedesktop.Notifications`. Not yet in the desktop app itself, nor on Android, where reminders come only inside Ox.
- **Send to:** OX-110–114, built 2026-12-08 (proposal 12). The core tested with the proposal's own example, every kind of value, variables, which programs may run, the settings page keeping a program's table, approvals, and runs through `sh` (output, a failure, a time limit, a missing program), through the RPC and an agent's MCP call asked in a stand-in editor. End-to-end in headless Chrome (the confirmation with Enter, an approved line run at once, changed options asked again and Escape, a note without options, an agent's line confirmed in the editor through `ox mcp`), and in WebKitGTK off screen with GDK keys. Not yet with a real Pandoc (not installed here), nor in the desktop app itself. Programs for every note and the picker, OX-133, built 2026-12-11 (asked for directly): core tests for an `every_note` program offered without a key, left out by `quarto: false` and when not installed, approved per note, and refused by name when it lacks `every_note`; unit tests for when to ask; end to end in headless Chrome, a note's own program and **Render with Quarto** listed with their command lines, each picked and run (Quarto's through its plugin, asked about first), and a note with `quarto: false` and nothing else told what to add.
- **Notebooks:** OX-115–121. Steps 1–3 of [NOTEBOOKS.md](NOTEBOOKS.md) built 2026-11-28 (checked with notebooks saved by Jupyter, VS Code and Colab, a stand-in kernel and, by hand, ipykernel with pandas, matplotlib and Plotly); step 5 (OX-119–121, and the `_` sidecar name in OX-118) built 2026-12-08 with proposal 13. Exports, label embeds and converting are tested in the core and end to end in headless Chrome (an HTML export with an image, a hidden cell and a Plotly chart drawn by the editor; a Markdown export with its image beside it; a notebook made a note and back). Widgets still export as their text.
- **Quarto:** OX-122–127, built 2026-12-08 (proposal 13). The core tested with `.qmd` links and renames, attributes, labels and numbering, includes, HTML and Markdown exports, the `quarto` program through Send to (a stand-in that prints `Output created:`), sidecar renaming and `.qmd` kernels; end to end in headless Chrome; in WebKitGTK off screen with GDK keys (drawing, a render asked about and run with Enter, a label embed, converting with `y`) and on the Android 16 emulator (drawing, no render commands, a label embed, an HTML export with outputs, converting). Not yet with a real Quarto (not installed here), nor on the user's phone. With it, exports on Android without an export folder set go to the phone's Download folder (they failed before: the app has no `HOME`).
- **Panels in tabs:** OX-128–131, built 2026-12-11 (proposal 16). Unit tests for panel tabs and the panes holding them (not closed, notes opened beside them, the note in context) and for moving panels in and out (dragged, by command, a plugin off and on, a reset, a restored workspace). End to end in headless Chrome: the Agent chat dragged onto a pane and back, every way of closing refused with its notice, a link from the chat, the outline by command beside its note, a plugin off and on, a reload, and phone size. In WebKitGTK off screen with GDK keys: both commands through the palette, Ctrl+W refused, a panel dragged onto a pane, the chat naming the note beside it. With it, a key the editor held while a note loaded no longer closes a dialog opened before the note showed, a dialog whose editor has since been replaced gives the focus back to the active pane, and a layout changed just before the page reloads or closes is saved as it goes (checked in Chrome on a reload; not checked on closing the desktop app's window). At phone size a notebook's buttons wrap, so the page is no wider than the screen.
- **Lint:** OX-134–138, built 2026-12-11 (proposal 17), after OX-133 gave Send to its programs for every note. Core tests for the presets, arguments split as a shell does, the linter at the root (literal paths for markdownlint-cli2, `./` for rumdl), approval once for every note and per note for a note's own options, folders for a terminal, a linter with no command, the RPC, and the starting config (JSON with a comment on each rule, never over another linter's config). Unit tests on the lines of markdownlint-cli2's and rumdl's documentation, a pattern of one's own, the notices, next and previous, marks mapped through edits, and terminal links. End to end in headless Chrome with a stand-in for markdownlint-cli2 (a script that prints its lines and fixes with `--fix`): the approval, the marks and the tinted line, the count, next, a mark kept with its line, a fix, its undo, Send to's **Lint the note**, clearing, lint on save, the starting config twice, and a folder's report in a terminal whose link opens the note at the line. The same in WebKitGTK, off screen with GDK key and pointer events (23 steps): the approval, the marks, next, the fix, its undo, and the terminal's link. Not run with a real markdownlint-cli2 or rumdl (neither installed here, and installing one was not allowed in this session), so step 1 of the proposal, trying them on real notes and settling the starting config on what they report, is still to do; the parsers follow markdownlint-cli2's documentation and formatter source, and rumdl's documentation.

**Acceptance tests (end-to-end):**

- [ ] Open an Obsidian vault with no `.ox/` folder; the index completes under 5 s and the switcher finds any note by name, alias or heading.
- [ ] Imported hotkeys work: daily previous/next, focus left/right, split, toggle sidebars, open command palette.
- [ ] `exmap` in the vimrc maps a Vim key sequence to `daily:today`.
- [ ] Today's daily note opens pinned in the left pane; opening notes from the switcher never replaces it.
- [ ] A daily template's `tasks` blocks show the same tasks as Obsidian's Tasks plugin on the same day.
- [ ] Completing a task from a query result updates its source line; a 🔁 task gets its next occurrence.
- [ ] The deadline timeline renders from a `query` block with an HTML view script.
- [ ] A note with 50 large HTML blocks scrolls smoothly and typing stays under 16 ms per keystroke.
- [ ] `![[report.html]]` embeds an agent-written HTML report; its scripts run only after opt-in and cannot read the vault.
- [ ] Typing `#to` offers `todo/later`, `todo/reading`, … from the registry; `#nonsense/x` gets a warning.
- [ ] In a Hydrox repo, a sample record with a missing required key shows an inline error naming the key; saving runs `hydrox fmt` and the bytes match Hydrox's canonical form.
- [ ] `[[SMP-01JD…]]` opens the record wherever it sits in the tree.
- [ ] Claude Code, via MCP, reads the active note and selection and writes a reply note that appears in Ox without a reload.
- [ ] Delete `.ox/index.sqlite` and rebuild; switcher, backlinks and task queries return the same results.

## Open decisions

- [ ] Fork ZenNotes or build from scratch using it as a reference (decide after the M0 spike).
- [ ] Tauri vs Electron, decided by WebKitGTK measurements on Fedora in M0.
- [ ] How `.html` files store metadata: the `<script type="application/yaml">` block proposed above, or sidecar `.yaml` files.
- [x] Replacement for Obsidian Sync across devices: Syncthing or Git, both to be supported (decided 2026-12-01, with proposal 5); Ox reads the folder either keeps, and plugins that make each easier to use from the Ox window are proposals 6 (Syncthing, built 2026-12-02 as OX-69–73) and 7 (Git, built 2026-12-02 as OX-74–78; several repositories in folders of the vault and the Git panel, 2026-12-07 as OX-92–95).
- [ ] Which code-block renderers to port first once the extension API exists.
- [ ] Whether Ox's own schemas live in `.ox/schemas/` only, or Ox adopts `.hydrox/schemas/` as the single location even in non-Hydrox vaults.

