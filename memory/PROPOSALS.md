---
aliases:
  - Ox proposals after M4
tags:
  - ox
  - proposals
created: 2026-11-27
updated: 2026-12-17
status: proposed
---

# Ox Proposals: Templates, Citations, 3DMD, ipywidgets, Android, Syncthing, Git, Capture, Authorship, Comments, Git Repositories, Send To, Quarto, Team Tasks, Logbook, Panels in Tabs, Markdown Lint, Agent Harnesses

Features proposed after M4 and the first round of UI changes, kept here to pick up later. Proposals 1 to 7 are built (4 was shelved from the notebooks plan; 4 and 5 were built on 2026-12-01, 6 and 7 on 2026-12-02); proposals 6 and 7 were added on 2026-12-01. Proposals 8 to 10 were added on 2026-12-06, and their main decisions taken the same day; a few are still open, and 9 is built before 10. Proposal 11 was added, agreed and built on 2026-12-07, and proposals 9, 8 and 10 were built the same day (10 without comments on notebook code cells, which followed on 2026-12-17). Proposals 12 and 13 were added, agreed and built on 2026-12-08. Proposal 14, team tasks, was proposed on 2026-12-08 with four of its decisions taken that day; on 2026-12-17 it was deferred as low priority, and on 2026-12-18 the rest of its decisions were taken (the recommendations) and it was built (OX-176 to OX-186). Proposal 15 was proposed on 2026-12-09 as building Hydrox with Ox as its editor, and revised on 2026-12-11 and 2026-12-14. On 2026-12-14 the border between the two was dropped, Hydrox's ideas to be built into Ox as the Logbook (one command line, the rules in a crate of their own, strictness from the folder, an audit trail of signed commits and trusted timestamps on Git alone), and with every decision taken it was agreed; phases A and B were built on 2026-12-15, and phase C was deferred on 2026-12-17. Proposal 16, moving a sidebar panel into a tab, was proposed, agreed and built on 2026-12-11. Proposal 17, a Markdown linter run through Send to, was proposed, agreed and built on 2026-12-11 (OX-134 to OX-138); its first step, trying the linters on real notes, followed on 2026-12-17. Proposal 18, the Agent panel's stalls, history and model menu, and harnesses such as Hermes and Claude Code over ACP, was proposed, agreed and built on 2026-12-15 (OX-166 to OX-172). Proposal 19, Microsoft Planner as a second source of tasks, was proposed on 2026-12-21 with four of its decisions taken that day. Each section says what exists today, what to build, the decisions still open, the effort, and the risks. A proposal gets requirement IDs in [the design document](DESIGN_DOC.md) when it is built.

| # | Proposal | Effort | Open decisions |
| --- | --- | --- | --- |
| 1 | A stronger template engine (MiniJinja) | built 2026-11-28; agents' tool built 2026-12-17 | — (now OX-52–55 and OX-175 in the design doc) |
| 2 | Citations and Zotero | built 2026-11-28 | — (now OX-56–60 in the design doc) |
| 3 | 3DMD (depth-tagged Markdown) | built 2026-11-28 | — (now OX-47–51 in the design doc) |
| 4 | ipywidgets in notebooks | built 2026-12-01 | — (now OX-61–63 in the design doc) |
| 5 | Ox on Android | built 2026-12-01 | — (now OX-64–68 in the design doc) |
| 6 | A Syncthing plugin | built 2026-12-02 | — (now OX-69–73 in the design doc) |
| 7 | A Git plugin | built 2026-12-02 | — (now OX-74–78 in the design doc) |
| 8 | Quick capture and a review cycle | built 2026-12-07 | — (now OX-100–103 in the design doc) |
| 9 | Authorship and collaboration | built 2026-12-07 | — (now OX-96–99 in the design doc) |
| 10 | Comments | built 2026-12-07; comments on code (step 7) built 2026-12-17 | — (now OX-104–108 and OX-173–174 in the design doc) |
| 11 | Git: chosen folders, several repositories, and a panel | built 2026-12-07 | — (now OX-92–95 in the design doc) |
| 12 | Send a note to a program (Pandoc options in the frontmatter) | built 2026-12-08 | — (now OX-110–114 in the design doc) |
| 13 | Quarto: `.qmd` notes, Quarto syntax in Markdown, rendering and running; its own plan, [QUARTO.md](QUARTO.md) | 7–11 days; built 2026-12-08 | OX-122–127 (and the notebooks plan's step 5, OX-119–121) |
| 14 | Team tasks: GitHub Projects and issue searches as task sources, edited both ways; assignees, estimates and people; capacity, a forecast and a Team tab; its own plan, [TEAM_TASKS.md](TEAM_TASKS.md) | about 17 days; deferred 2026-12-17 (low priority); agreed 2026-12-18 and built the same day, as OX-176–186 | — (all taken: the recommendations, accepted on 2026-12-18) |
| 15 | The Logbook: Hydrox's ledger built into Ox. Folders of entities and sealed entries with strict schemas, kept with the editor or `ox` alone; the rules in Rust in a crate of their own (`ox-logbook`, with `ox-gate` for hooks and CI); one shared index; general features any vault can use (links by ID, links in the frontmatter, checks on save, sealed notes and locked keys) and a light plugin (commands, an entity's log, the results matrix); strictness from the folder; then a logbook shared through Git; accounts and signatures on Git alone documented for later; its own plan, [LOGBOOK.md](LOGBOOK.md) | about 23 days (phase A), about 7 more (phase B); phase C a proposal of its own, deferred 2026-12-17; agreed 2026-12-14; built 2026-12-15 (phases A and B), as OX-139–165 | — (all taken on 2026-12-11 and 2026-12-14; the ingest log: signed commits and trusted timestamps, no central service) |
| 16 | Panels in tabs: any sidebar panel (the Agent chat, the outline, the calendar…) moved into a pane as a tab that does not close, and back | about 1.5 days; built 2026-12-11 | — (now OX-128–131 in the design doc) |
| 17 | A Markdown linter: a command-line linter (markdownlint-cli2, rumdl) run through Send to, its problems marked on the note, or a folder's in a terminal | about 2.75 days | Implemented 2026-12-11: OX-134 to OX-138; step 1, the linters on real notes, done 2026-12-17 |
| 18 | The Agent panel: turns that end with a reason instead of stalling, conversations kept in `.ox/chats/`, a small model menu below the box, and harnesses (Hermes, Claude Code, OpenCode, any ACP agent) behind the same panel over the Agent Client Protocol; its own plan, [AGENT_HARNESSES.md](AGENT_HARNESSES.md) | about 10.75 days | Implemented 2026-12-15: OX-166 to OX-172 |
| 19 | Microsoft Planner as a second source of tasks beside GitHub, in one Team tab, timeline and query language: basic plans over Microsoft Graph, signed in with an app registration of the user's own, progress as status, estimates kept on Ox's side, and the source queue made common to both; its own plan, [PLANNER.md](PLANNER.md) | about 9.5 days | Four taken on 2026-12-21 (basic plans, the user's own app registration, estimates on Ox's side, status from progress); the rest have recommendations |

Runnable notebooks (`.ipynb` files as notes, Jupyter kernels, and Markdown notes paired with an `.ipynb` of outputs) have their own plan, [NOTEBOOKS.md](NOTEBOOKS.md). Its steps 1–3 are built; its step 4, ipywidgets, was shelved on 2026-11-28 and is proposal 4 here; its step 5 was built on 2026-12-08 as part of proposal 13, finishing the plan (OX-115–121).

## 1. A stronger template engine

**Status: implemented** on 2026-11-28, and added to [the design document](DESIGN_DOC.md) as OX-52–55; the agents' tool followed on 2026-12-17 as OX-175.

- **Decisions,** taken from the recommendations below:
  - The opt-in is the frontmatter key `ox-template: jinja`.
  - `tasks()` and `query()` read the index as it is, but the editor saves open notes before it renders a template (unless autosave is off), so they see pending edits.
  - Templater's JavaScript is not run. A pick from a list and a table of contents become `choose()` and a loop over `this.headings` (the guide shows both; both were tried in a scratch vault). A template that reshapes frontmatter objects in JavaScript has no equivalent, and no sandboxed JavaScript templates were added.
- **Different from the plan:**
  - MiniJinja is version 3.1. Its fuel (a cap on instructions) stops a runaway loop, and its whitespace options are set through `SyntaxConfig`.
  - Whitespace: a line holding only a block tag leaves no line (`trim_blocks` and `lstrip_blocks`), and the file's last newline stays. A missing value prints as nothing rather than "None".
  - The opt-in line becomes a Jinja comment rather than being cut, so the line numbers in error messages match the file.
  - Prompts are asked in rounds rather than in exactly two passes: an answer can lead the template to a question it had not reached, and the editor asks that in the next round (at most ten rounds).
  - The clipboard is a question of its own: the editor reads it only when the template uses it.
  - `choose()` takes `question=` as well as the list and a default. `note()` returns an object whose fields are read only when used; a field it does not know is looked up in the frontmatter (`note("Alpha").status`); printed, it is a link. Tasks and query rows gain `link` and `note`.
  - A `date` filter formats dates written as text (`{{ t.due | date("D MMM") }}`), and `today` and `now` are always the real date and time, while `date()` is the note's date.
  - The Kanban board's "new note from card" now shows the template's error instead of saying it was not found.
- **Measured:** on a copy of a real vault of a few thousand notes (release build), a whole-vault `query()` takes 173 ms, the same as the query block; `tasks()` and `files()` add nothing measurable. A daily note from a Jinja template with all three is ready in 0.2 s, against 0.05 s for the plain template.
- **Agents** (2026-12-17, OX-175): `list_templates`, and `new_note_from_template`, which renders a template as the editor does. A template's questions cannot be asked in rounds through MCP, so the first call makes nothing and returns them, each with its key, default and options; the agent calls again with `answers`, or `defaults: true`. The note is made through the save path's create, never over a note that exists.

### 1.1 Today

The core expands Obsidian-style placeholders with regular expressions (`crates/ox-core/src/template.rs`): `{{title}}`, `{{date}}` and `{{time}}` with Moment.js formats and date arithmetic (`{{date+1d:YYYY-MM-DD}}`), `{{yesterday}}`, `{{tomorrow}}`, `{{folder}}`, `{{path}}` and `{{filename}}`. The Templates plugin (`ui/src/plugins/templates/`) fills in the interactive ones, `{{prompt:Question|default}}`, `{{selection}}`, `{{clipboard}}` and `{{cursor}}`, and applies folder templates. Unknown placeholders are left as they are, which matters: a literature-note template for Obsidian's Citations plugin uses `{{authorString}}`, `{{year}}`, `{{DOI}}` and `{{zoteroSelectURI}}`, which that plugin fills, not core templates.

There are no conditions, loops, includes or lookups into the vault.

### 1.2 Proposal

Add [MiniJinja](https://github.com/mitsuhiko/minijinja) (Jinja2 syntax, Rust) to the core, as an opt-in engine for templates that need more than placeholders.

- **Syntax:** `{% if %}`, `{% for %}`, filters (`| upper`, `| default("…")`), `{% include "Header" %}` to reuse a template, macros. Templates still render to plain Markdown.
- **Sandbox:** MiniJinja can reach nothing outside what Ox passes in. Templates load only from the templates folder and `.ox/templates/`, through a custom loader.
- **In the core:** daily notes created by the core, the command line and agents render templates the same way the editor does.
- **Opting in:** a template turns the engine on with a frontmatter key, `ox-template: jinja`, which is removed from the output. Templates without it keep today's behaviour, so templates written for other plugins (the Citations plugin's literature notes) are untouched. Rejected alternative: always running MiniJinja, because it turns unknown `{{placeholders}}` into errors or empty text.
- **Compatibility inside Jinja templates:** Obsidian placeholders that are not valid Jinja (`{{date:YYYY}}`, `{{date+1d}}`) are translated before rendering (`{{ date("YYYY") }}`, `{{ date(offset="+1d") }}`), so a template can be upgraded by adding the key and nothing else.

Ox functions and values to offer (first cut):

| Name | Gives |
| --- | --- |
| `title`, `path`, `folder`, `filename` | As today |
| `date(format, offset)`, `time(format)`, `today`, `now` | Dates with Moment.js formats and offsets such as `"+1w"` |
| `prompt("Question", default)` | An answer from the user (see below) |
| `choose(["Europe", "Asia"], default)` | One of a list, picked by the user in the palette (Templater's `tp.system.suggester`) |
| `this.headings`, `this.text` | The note the template is inserted into (for a table of contents) |
| `selection`, `clipboard` | As today |
| `tasks("not done\ndue today")` | Tasks from a Tasks query, as a list of objects (description, due, path…) |
| `query("LIST FROM #project")` | Rows from the Dataview-like query language |
| `note("Projects/Alpha").frontmatter.status` | Another note's frontmatter, headings or text |
| `files(folder="Literature", tag="paper")` | Notes in a folder or with a tag |
| `cursor()` | Where the cursor goes |

**Prompts** need the editor: the core renders in two passes. The first collects the `prompt()` calls (rendering with placeholder answers), the editor asks them, and the second pass renders with the answers. Daily notes made by the core take the defaults, as now.

Example:

```jinja
---
ox-template: jinja
tags: [daily]
date: {{ date("YYYY-MM-DD") }}
---
# {{ title }}

{% set due = tasks("not done\ndue before tomorrow") %}
{% if due %}
## Due today
{% for t in due %}- [[{{ t.path }}|{{ t.description }}]]
{% endfor %}
{% endif %}
## Notes
{{ cursor() }}
```

### 1.3 Steps

1. `minijinja` in `ox-core`; `template::render` picks the engine by the frontmatter key.
2. The pre-translation of Obsidian placeholders, with tests on every placeholder `template.rs` knows.
3. The functions above, backed by `rpc::dispatch` (`tasks.query`, `query.run`, `note.read`) so they match what blocks show.
4. Two-pass prompts: `template.render` returns the questions when there are any; `ui/src/plugins/templates/` asks them and calls again.
5. Guide: a "Templates with logic" section in `docs/src/daily.md`.

### 1.4 Decisions

- The opt-in: the frontmatter key (recommended), a file extension such as `.jinja.md`, or a plugin setting naming template folders.
- Whether `tasks()` and `query()` read the index as it is when the template runs (simple), or wait for pending saves.
- Templater (`<%* … %>` JavaScript): not run by Ox, which would mean a JavaScript engine and code with access to the vault. What Templater templates commonly do:
  - **Pick from a list:** `choose()` covers it.
  - **List the note's headings as links:** a loop over `this.headings` covers it.
  - **Reshape nested frontmatter objects in JavaScript:** no equivalent.

  Decide whether the last one matters enough to keep JavaScript templates (for example, by running them in the sandboxed frame that `query` view scripts already use).

### 1.5 Risks

- Error messages: a mistake in a Jinja template should name the template and line in a notice, not produce a half-written note. Render fully before creating the file.
- Vault lookups in a template that runs on every new daily note must stay fast; the index makes them cheap, but `query()` over the whole vault should be measured.

## 2. Citations and Zotero

**Status: implemented** on 2026-11-28, and added to [the design document](DESIGN_DOC.md) as OX-56–60.

- **Decisions** (2026-11-28):
  - **Library:** Zotero's own database, read from a copy (never the live file), with keys from Better BibTeX's database, then Zotero's Citation Key field. A `.bib` or CSL JSON file is read instead when one is set and exists. Reason: the Citations plugin's export file need not exist, and Better BibTeX did not answer in Zotero 10.0.8, so an export-only design could show nothing. Better BibTeX's database has keys for nearly every item.
  - **Default style:** APA.
  - **Zotero-running features** (local API, the Better BibTeX picker): not now: they need Zotero's local API switched on and Better BibTeX loaded.
  - **Bare `@key`:** not a citation; only bracketed citations count, as recommended.
  - **`[[@key]]` links are citations too.** Notes often cite by linking to the literature note, `[[@key]]` or `[[@key|alias]]`, rather than with Pandoc's `[@key]`. A link whose key is in the library shows as a citation, completes from the library, creates its literature note from the template when followed, and exports as a citation; it stays a link for backlinks and renames. `[@key]` works as proposed.
- **Different from the plan:**
  - The core reads Zotero's database (see the decision above) instead of a Better BibTeX export; the export file is still read when it exists. A library of about a thousand references is read in about 50 ms.
  - Keys: Better BibTeX's database first, then Zotero's Citation Key field, then a key made by Better BibTeX's default formula for items with neither. A work in both the personal and a group library is cited from the personal one.
  - hayagriva renders both kinds of library (CSL JSON items, and BibLaTeX entries). It has no per-item prefix or suffix, so Ox renders such citations item by item and joins them with the style's delimiter. Its HTML output does not escape text, so Ox writes the HTML itself. One fix for hayagriva 0.10: it writes "(2023,)" for a date with only a year.
  - There is no separate "Cited in" list: a citation is a link to the literature note, so citing notes are among its linked mentions, with the citation highlighted.
  - Ctrl+click on a citation opens a new tab, as everywhere in Ox; Zotero is a button on the hover card and `citations:open-in-zotero`, not Ctrl+click.
  - Markdown exports write CSL JSON (which Pandoc and Quarto read) beside the export rather than a `.bib` file, since a Zotero library has no `.bib` to copy.
  - The plugin API gained `registerCompletionSource` (CodeMirror allows one completion list per editor) and `registerLinkHandler` (to make a literature note when a link to one is followed).

### 2.1 Today

The usual Obsidian set-up for citations, which Ox must work with:

- Zotero with Better BibTeX exports a BibLaTeX file (`.bib`) that Obsidian's Citations plugin reads.
- Literature notes, one per reference and named `@citekey`, are made from a template with `{{authorString}}`, `{{year}}`, `{{DOI}}`, `{{zoteroSelectURI}}` and similar.
- Citations are written in Pandoc's syntax, `[@citekey]`; the Citations plugin's alternative form is `@citekey`.
- The Zotero Integration plugin adds formatted citation and bibliography styles and annotation import.

Ox shows `[@key]` as plain text. Nothing links a citation to its literature note or to Zotero, and exports keep `[@key]` as written.

### 2.2 Proposal

Keep Zotero and Better BibTeX; keep Pandoc's citation syntax. Ox reads the library and makes citations first-class. No migration needed. A plain `.bib` file with PDFs in a folder would also work with the same design, should Zotero ever go.

**Library.** The core reads the Better BibTeX export, set in `.ox/config.toml` and taken from the Citations plugin's settings the first time:

```toml
[citations]
library = "~/Zotero/My Library.bib"   # BibLaTeX, BibTeX or CSL JSON
notes_folder = "References"
note_name = "@{{citekey}}"
note_template = "Templates/Literature Note"
style = "apa"                         # a CSL style name or a .csl file
```

Better BibTeX rewrites the file when the library changes; Ox watches it and re-reads it. Zotero need not be running. Parsing: [hayagriva](https://github.com/typst/hayagriva) (Typst's bibliography crate) reads BibLaTeX and renders CSL styles. Check that its BibLaTeX import covers a real Better BibTeX export before committing to it; the `biblatex` crate is the fallback for parsing.

**In the editor:**

- Typing `[@` suggests references, matching author, title, year and key, and inserts `[@key]`. Multiple keys and locators follow Pandoc: `[@smith2020, p. 12; @doe2021]`.
- Live preview shows a citation as "(Smith 2020)" (in the chosen style's short form), with the full reference, the abstract and links (DOI, Zotero, the literature note) on hover.
- Clicking a citation opens its literature note, `@key` in the notes folder; Ctrl+click opens the item in Zotero (`zotero://select/items/@key`).
- A citation whose key is not in the library is underlined as a problem, like a schema problem.

**Literature notes.** "Open literature note" (`citations:open-note`) opens the literature note, creating it from the literature-note template with the same variables the Citations plugin fills (`{{citekey}}`, `{{title}}`, `{{authorString}}`, `{{year}}`, `{{DOI}}`, `{{abstract}}`, `{{zoteroSelectURI}}`, `{{URL}}`…), so existing notes and the template keep working.

**Connections.** The index records which notes cite which keys:

- a "Cited in" list in the Backlinks panel of a literature note;
- citations as edges in the local graph;
- `query` support, e.g. `LIST FROM [[@smith2020]]` for notes citing it.

**Export.** HTML and PDF exports turn citations into formatted in-text citations and add a bibliography at the end (or at a `[bibliography]` marker), in the configured CSL style. Markdown exports keep `[@key]` and can write a matching `.bib` file next to the export, so Pandoc or Quarto can take over.

**Agents.** Two MCP tools, also available to the agent chat: `find_reference` (search the library) and `get_reference` (one item's metadata, abstract and literature note), so an agent can cite by key instead of inventing references.

**Later, with Zotero running** (optional; needs verifying against current Zotero and Better BibTeX):

- Zotero 7's local API (`http://localhost:23119/api/`, read-only, switched on in Zotero's settings) for collections, notes and PDF annotations, to import highlights into a literature note.
- Better BibTeX's picker (`http://localhost:23119/better-bibtex/cayw?format=pandoc`) to choose citations in Zotero's own search window.

### 2.3 Steps

1. Core: read the library with hayagriva, watch the file, index citations in notes (a `[@` scanner in `parse.rs`, skipping code as other scanners do).
2. Editor: completion, the live-preview widget and hover card, click to open, the unknown-key problem.
3. Literature notes from the template; the "Cited in" list; citation edges in the graph.
4. Export: formatted citations and the bibliography in `export.rs`; `.bib` beside Markdown exports.
5. MCP tools; the guide page.

Steps 1–3 take about 3–4 days, steps 4–5 about 2 days, and the Zotero local API features about 2 days more.

### 2.4 Decisions

- The default citation style (APA, Nature, IEEE, Chicago author-date, or a `.csl` file).
- Whether to build the Zotero-running features at all, or stay with the exported file.
- Whether `@key` without brackets (the Citations plugin's alternative form) should also count as a citation. It is Pandoc syntax too, but it can clash with e-mail addresses and mentions; recommended only inside brackets.

### 2.5 Risks

- BibLaTeX from Better BibTeX can use fields and LaTeX markup that a parser renders imperfectly; test on the real export.
- A large library (thousands of items) must not slow startup: parse in the background and index keys for completion.

## 3. 3DMD support

**Status: implemented** on 2026-11-28, and added to [the design document](DESIGN_DOC.md) as OX-47–51.

- **Decisions,** taken from the recommendations below:
  - depth is per tab only;
  - `.3dmd` files are notes;
  - coherence is left to the author, plus the repair command.
- **Different from the plan:**
  - The editor hides deeper content behind "⋯ N lines deeper" markers, rather than dimming it as the Obsidian plugin does.
  - `depth:set` has Alt+D as its default key, as the user had it in Obsidian.
  - Two places where the reference implementation departs from the spec follow the spec: a tag inside a span, and inline tags inside a tagged block. These should be fixed in the reference too.
  - The golden tests use 22 inputs (both examples, the spec's examples, the tests' inputs and edge cases) rendered by the reference at depths 1–6.

### 3.1 Today

[3DMD](https://github.com/kjczarne/3dmd) (spec v0.1, `docs/SPEC.md`) adds a depth axis to Markdown:

- **Block tags:** `{d2}` or `{depth=2}` on a line of their own tag the next block.
- **Span markers:** `{sd2}` … `{e}` (or `{start depth=2}` … `{end}`) tag a run of blocks, or a stretch of text when written inline.
- **Inline tags:** a trailing `{d3}` tags the text before it.
- **Rendering at depth N:** keeps untagged content and everything at depth N or less, and drops the tags.
- **Code:** fenced code is exempt.

The repository has a Python parser and renderer (`src/threedmd/`), a CLI, a Pandoc Lua filter, tests, two examples and an Obsidian plugin (`obsidian-plugin/src/main.ts`, about 700 lines). The Obsidian plugin is a CodeMirror 6 view plugin: line and mark decorations hide content deeper than the chosen depth.

Ox shows the tags as text. Plugins cannot add editor behaviour yet: a plugin context can register code-block renderers, commands, views and sidebar panels (`ui/src/plugins.ts`), not CodeMirror extensions.

### 3.2 Proposal

A 3DMD plugin, plus a depth-aware renderer in the core so exports and agents can use depth too.

**Viewing in the editor.**

- Add `registerEditorExtension(ext)` to `PluginContext`, applied to every editor through a CodeMirror compartment in `ui/src/editor/setup.ts` and removed when the plugin is switched off. It is useful beyond 3DMD.
- Port the Obsidian plugin's view plugin. Ox uses CodeMirror 6 too, so the decoration logic carries over almost as is.
- A depth control per tab: "All, 1, 2, 3, …", listing the depths present in the note, in the tab bar or status bar. Commands step the depth (`depth:deeper`, `depth:shallower`, `depth:all`) for the keyboard. The tab's depth is saved with the workspace.
- In live preview, tags are dimmed and content deeper than the depth is hidden. The cursor's lines show their source, as Ox does for other markup, so hidden text never gets edited by accident. Source view shows everything.

**Core renderer.** Port the reference renderer to Rust (`crates/ox-core/src/depth.rs`, perhaps 300 lines). Tests use the spec's examples, with expected output produced by the Python CLI (`threedmd render --depth N`) as golden files.

**What the core renderer unlocks:**

- **Export at a depth:** a Depth option in the export dialog and `ox export --depth 2`, applied before the other conversions. "Write once, render at any depth" then yields a PDF progress update or a one-page summary from the full note.
- **Agents read at a depth:** `read_note` gains a `depth` argument, so agents (Claude Code and the Ollama chat) can read the summary layer first and save context.
- **Coherence repair (spec section 5):** a command renders the note at depth N, asks the agent chat to smooth the transitions, and opens the result in a new note for review. The source note is never changed.
- **Search:** snippets strip the tags.

**`.3dmd` files.** Treat `.3dmd` as Markdown (`FileKind::from_path`), so such files open, index and link like notes.

### 3.3 Steps

1. `registerEditorExtension` in the plugin context, with a test that switching a plugin off removes its extension.
2. The 3DMD plugin: port the view plugin, add the depth control and commands, handle hidden text near the cursor.
3. `depth.rs` with golden tests; the export option; `read_note`'s `depth`; search snippets.
4. `.3dmd` as Markdown; the coherence-repair command; the guide page.

Steps 1–2 take about 2 days, steps 3–4 about 2 days, plus half a day for tests against the Python suite.

### 3.4 Decisions

- Depth per tab only (recommended to start), or also a per-note default (a frontmatter key such as `depth: 2`) and a vault-wide default.
- Whether `.3dmd` files count as notes (recommended: yes, as the spec treats both extensions the same).
- Whether Ox should check coherence (for example, warn about a link in a shallow block to content only present at a deeper level), or leave coherence to the author and the repair command, as the spec does.

### 3.5 Risks

- Hiding text interacts with Ox's own live preview: folding, embeds and HTML-block widgets, and showing source near the cursor. Hidden ranges must use the same decoration rules so the editor never hides the line being edited.
- The spec is at v0.1; keep the Rust renderer's tests tied to the reference implementation's outputs so the two stay in step as the spec changes.

## 4. ipywidgets in notebooks

Shelved on 2026-11-28 from step 4 of [the notebooks plan](NOTEBOOKS.md), after steps 1–3 (notebooks as notes, kernels, paired notes) were built.

**Status: implemented** on 2026-12-01, and added to [the design document](DESIGN_DOC.md) as OX-61–63. Exports of notebook outputs (step 5 of [the notebooks plan](NOTEBOOKS.md), OX-119) came on 2026-12-08; widgets in them are their text.

- **The spike** (2026-12-01):
  - **Size.** ipywidgets 8's base, manager and controls build to a chunk of 670 KB minified (197 KB gzipped) and 43 KB of CSS, loaded the first time a notebook shows a widget. Ox's main bundle does not grow.
  - **Plotly's FigureWidget is an anywidget now** (Plotly 6 and later, with the `anywidget` package). The kernel sends its JavaScript in the widget's state (`_esm`): 5 MB for each FigureWidget, mostly plotly.js. Other newer packages work the same way.
  - **ipywidgets 8.1.9** speaks widget protocol 2.1, which echoes every update back to the page (`echo_update`), and answers `request_states` on its control comm, so a page that opens later gets every widget's state in one message.
- **Decisions** (2026-12-01), taken from the recommendations below:
  - **Where widget code runs:** in Ox's page, with the bundled ipywidgets 8 controls and Output only. The content of HTML widgets and of descriptions that allow HTML is sanitised.
  - **Other widget packages:** anywidget-based widgets (Plotly's FigureWidget among them) run in a sandboxed frame per view, so code from the kernel never runs in Ox's page. Classic packages that need JavaScript from npm or a CDN (ipyleaflet, bqplot) show as unsupported.
  - **Saving widget state:** automatically, kept small. The core keeps the state from the messages it relays and writes it whenever it writes the notebook and when the kernel stops. It saves only widgets shown in outputs (and what they refer to), not every widget the kernel made. anywidget code (`_esm`) is left out, so those widgets show a note when no kernel runs.
- **Built:**
  - **Core.** `widgets.rs` keeps a kernel's widget state from the comm messages relayed both ways (state, binary buffers by path), captures Output widgets' outputs, and makes the saved state (`metadata.widgets`). In `kernel.rs`, `Cmd::Comm` and the `kernel.comm` RPC send the page's messages; comm messages from the kernel go out as `kernel` events with `kind: "comm"`, and the page hears when the kernel is idle after each of its messages (`comm_idle`). `testkernel.rs` is a stand-in kernel that speaks widgets (`ox test-kernel --widgets`), for the core tests and the e2e tests.
  - **UI.** `render/widgethost.ts` (main bundle) routes comm events to one manager per open notebook and draws widget outputs; `render/widgets/` (its own chunk) holds the manager on `@jupyter-widgets/base-manager`, the controls with sanitised HTML views (`sanitize.ts`), an Output view drawn with Ox's output renderer, KaTeX for maths in labels, and anywidget views in frames (`anywidget.ts`).
- **Different from the plan, or settled while building:**
  - **Not `@jupyter-widgets/html-manager`.** It brings JupyterLab's output area and rendermime (and ipywidgets 7's packages); Ox's manager subclasses `base-manager` directly and draws Output widgets with its own output renderer. The chunk is 682 KB (201 KB gzipped).
  - **The core captures Output widgets' outputs,** not the page: it sees every message first, so `with out:` output never reaches the cell, and it sends the captured outputs to the page and back to the kernel (as JupyterLab's page does, so `out.outputs` has them), echoes excluded.
  - **Messages from the page go one after another.** `ox serve` runs each call on its own thread, so a comm's open could reach the kernel after its first message; the page waits for each `kernel.comm` call before the next.
  - **A notebook asks whether its kernel runs when it opens,** so after a page reload the bar is right and widgets come from the running kernel (`request_states`), not from the saved state.
  - **anywidget frames replay.** anywidget runs a widget's `initialize` when the model is made; a frame starts later (Plotly's code is 5 MB), so the model keeps its first state and its changes, and a new frame replays them after `initialize`, before `render`. Without this, `fig.data[0].y = …` run straight after showing the figure was lost.
  - **Keys from frames.** Inside an anywidget's frame, Escape returns to the note and chords the widget does not handle go to Ox (otherwise a click in the frame left Ox's shortcuts dead).
  - **Outputs that did not change keep their views** when the notebook is read again (after a cell finishes, say), so live widgets are not drawn again under the cursor.
  - **No `comm_info_request`.** The manager asks the kernel for its widgets through ipywidgets' control comm; nothing needed `comm_info`.
  - **Saving on demand.** The state is written with the notebook; saving a notebook with no text changes writes nothing, so the latest slider positions reach the file when a cell finishes, the notebook is saved after an edit, or the kernel stops.
  - **Checked** with ipywidgets 8.1.9, Plotly 7.2 and anywidget 0.11 against a real ipykernel (sliders, `jslink`, `interact`, Output widgets, buttons, HTML and HTMLMath, a FigureWidget updated from Python, reload while the kernel runs, the dark theme) in headless Chrome, and with the stand-in kernel in WebKitGTK.

### 4.1 Today

- **What a widget shows as.** A cell whose output is a widget (`application/vnd.jupyter.widget-view+json`) shows the note "An interactive widget: it shows when the notebook runs." (`ui/src/render/outputs.ts`). Sliders, dropdowns and `interact` do nothing.
- **Plotly works without widgets.** Plotly figures shown the usual way (`fig.show()`, a figure as a cell's last line) draw through Plotly's own MIME type. Only `go.FigureWidget`, which is an ipywidget, is affected.
- **Comm messages are ignored.** The kernel session (`crates/ox-core/src/kernel.rs`) reads every broadcast from the kernel but drops `comm_open`, `comm_msg` and `comm_close`. Nothing goes from the editor back to the kernel except run, interrupt, restart and shutdown.
- **Something to build on.**
  - Each notebook has one session task holding the shell, iopub and control channels, with a command queue from the RPC side (`Cmd`).
  - Outputs travel to the editor as `kernel` events.
  - Notebooks are written through `Vault::update_notebook`, which keeps unknown metadata, so `metadata.widgets` would survive as it is.

### 4.2 Proposal

- **The channel.** The core relays Jupyter's comm messages both ways.
  - The kernel's `comm_open`, `comm_msg` and `comm_close` go out as `kernel` events with `kind: "comm"`.
  - A `kernel.comm` RPC sends the editor's messages back on the shell channel, and answers `comm_info_request`.
  - Binary buffers travel base64-encoded.
- **The widget manager.** `@jupyter-widgets/html-manager` with `@jupyter-widgets/controls`, one manager per open notebook, loaded in its own chunk the first time a notebook shows a widget.
  - It registers the `jupyter.widget` comm target.
  - It renders each widget-view output into its output area.
- **Where widget code runs.** Settle this first, in a spike of about a day.
  - **In Ox's page**, as in JupyterLab, with only the bundled packages: the standard controls, Output, and Plotly's `FigureWidget`. Views in different outputs stay in step easily. A widget from any other package shows as unsupported, and the HTML and HTMLMath widgets' content is sanitised.
  - **In a sandboxed frame per output**, with messages relayed through the editor. Widget code is kept away from Ox, but linked widgets in different outputs need the relay to keep them in step.
- **Saved state.**
  - On save, the manager's state is written to `metadata.widgets` (`application/vnd.jupyter.widget-state+json`) as JupyterLab writes it. For a paired note, it goes in the sidecar.
  - With no kernel running, widgets render from that saved state. They can be looked at but are not live, as nbconvert shows them.
- **Export.** HTML export embeds the saved widget state and the html-manager. PDF snapshots the rendered widgets through the frame snapshots export already uses.

### 4.3 Steps

1. **Spike:** page or frames, measured with sliders linked across two outputs, plus a check of the bundle size. About a day.
2. **The comm relay** in `kernel.rs`, the `kernel.comm` RPC, and core tests with the stand-in kernel (canned `comm_open` and `comm_msg`). 1–2 days.
3. **The manager** in the UI: the comm target, rendering views in output areas, and cleaning up when an output area or notebook closes. 2 days.
4. **Saved state:** writing it on save, rendering from it with no kernel, and export. 1–2 days.
5. **Guide and e2e:** a slider driving a printed value in the stand-in kernel, plus a check by hand against real ipykernel with ipywidgets 8.

### 4.4 Decisions

- **Page or frames**, from the spike's numbers. The recommendation is the page, with the bundled packages only.
- **Other widget packages** (ipyleaflet, bqplot, ipydatagrid). JupyterLab loads them from a CDN; Ox could do so too, only in frames, or not at all (recommended to start).
- **Saving widget state** on every save (as JupyterLab's "Save widget state automatically" does), or only on request. State can be large, such as the data behind a FigureWidget.

### 4.5 Risks

- **Security.** In the page, widget code and HTML widgets run with Ox's access to the vault and the API token. Hence the allowlist and the sanitising.
- **Versions.** ipywidgets 7 and 8 speak different protocol versions, and the bundled manager must match the kernels the user has.
- **Size.** The html-manager and the controls add roughly 1–2 MB, so they must load in their own chunk.
- **Linked views** must stay in step across outputs and across views of the same notebook in split panes.

## 5. Ox on Android

Proposed on 2026-11-28: an APK of Ox for the user's phone, built from the same code.

**Status: implemented** on 2026-12-01, and added to [the design document](DESIGN_DOC.md) as OX-64–68. Checked on an Android 16 emulator; not yet on the user's phone. The platforms' feature parity table is in the guide (`docs/src/platforms.md`), and the guide page is `docs/src/android.md`.

- **Decisions** (2026-12-01):
  - **What it is for:** full editing in one pane, as recommended, with the desktop-only parts left out.
  - **Reaching the vault:** All files access, as recommended.
  - **Getting the vault onto the phone:** Syncthing or Git, both to be supported, through Syncthing and Git plugins in Ox (there is no official sync plugin yet). The app opens a folder in shared storage that either keeps up to date; the plugins themselves are proposals 6 (Syncthing) and 7 (Git).
  - **Toolchain and checks:** the Android SDK, NDK, a JDK 21 and the Rust Android target installed in the home folder, and the app checked in a headless Android emulator before it goes on the phone.
  - **Settings per device** in the app's private storage, and **installed by hand**, as recommended.
- **Built:**
  - **The shell** (`desktop/`) is a library (`ox_app`) with a mobile entry point; `main.rs` is the desktop's thin entry. Before a vault is open, its `rpc` command answers `app.status`, `app.dirs`, `app.open` and `app.request_storage`; the chosen vault is remembered in the app's config folder (on the desktop too, when no vault is given on the command line).
  - **The Android project** is `desktop/gen/android`, generated by `cargo tauri android init` and kept in git: minSdk 30, `MANAGE_EXTERNAL_STORAGE`, Ox's launcher icons, `StoragePlugin.kt` (All files access, called from Rust) and a `MainActivity` that keeps Ox between Android's bars and above the keyboard. Release builds are signed from `keystore.properties` when it exists. `make android` and `make android-key`.
  - **The core**: the `desktop` feature (`portable-pty`, `jupyter-zmq-client`, `open`; a terminal stub, `drive` that refuses), `features` in `vault.info`, `Vault::rescan` and `vault.rescan`, and the device layer (`set_device_dir`, `config::DEVICE_SECTIONS`, the device's layout).
  - **The UI**: the vault chooser, `screen.ts` (phone width, touch), the phone layout and bottom bar, features hiding the terminal plugin, notebook running and PDF, and rescans on Android.
- **Different from the plan, or settled while building:**
  - **The phone layout came with the first APK**, not after it: the plain layout was unusable at phone width, and the layout is CSS over the same panes (`.app.phone`), so it serves narrow desktop windows too.
  - **Tabs stay a strip along the top**, not a list: it scrolls sideways and was enough on the emulator.
  - **No focusing of the editor on touch screens**, found on the emulator: opening a note brought up the keyboard every time.
  - **Edge to edge.** Android 15 and later draw apps under the system bars whatever the activity asks, so `MainActivity` pads the page by the bars, the cutout and the keyboard, and sets the bars' icon colours.
  - **The core still knows kernels on Android**, finding none: only connecting to one is gated, so notebooks, the widget state and the RPC table are the same everywhere.
  - **PDF export and Zotero are not gated** but reported as missing: they look for Chrome and Zotero, which a phone does not have.
  - **The emulator** needs `-gpu guest` on this machine (host rendering crashes it), and is driven over DevTools (`adb forward` to the WebView) for checks.
  - **Not done:** opening links and files in other apps from Android (an opener for Android's intents), and checking the agent chat against Ollama on another computer.

### 5.1 Today

- **The desktop app** is a Tauri 2 shell (`desktop/`, about 100 lines in `src/main.rs`). It has one command, `rpc`, which calls `rpc::dispatch` on the core running in the same process, so the UI talks to the core exactly as it does through `ox serve`. Tauri 2 also builds Android apps. The shell is a binary, though, and Android needs it as a library.
- **The UI** (SolidJS and CodeMirror) is made for a keyboard and a wide screen: split panes, two sidebars, Vim, a hotkey for every command. Android's WebView is Chromium, like the headless Chrome of the end-to-end tests.
- **Parts of the core that assume a desktop:**
  - the terminal (`portable-pty`, Claude Code);
  - Jupyter kernels (Python and Jupyter on the machine);
  - PDF export (Chrome or Chromium);
  - opening files and links in other apps (the `open` crate);
  - Zotero's database;
  - the MCP server and `ox mcp`;
  - agent chat, which expects Ollama on the same machine.

  The rest (notes, links, tasks, queries, search, templates, Bases, Kanban, citations from a file, 3DMD, export to Markdown and HTML) is plain Rust over files.
- **Obsidian** keeps its mobile layout per device.
- **The build machine** has no Android SDK or NDK and no Rust Android targets. Java 25 is installed, but Android's Gradle plugin may need Java 17 or 21. All of these install into the home folder without `sudo`.

### 5.2 Proposal

**The app.** Build an APK from the same `desktop/` crate with Tauri 2's Android target:

- the shell as a library, with a mobile entry point;
- the Android project that `tauri android init` generates (`desktop/gen/android`);
- signed with a key of the user's own, installed over USB (`adb install`) or by copying the APK.

**A core without the desktop parts.** A `desktop` Cargo feature (on by default) gates the terminal, kernels, PDF export, Zotero's database, the MCP server and opening other apps. The Android build leaves it off.

- The core says which features it has, and the UI hides the commands, panels and plugins that need missing ones.
- Notebooks still open, with their saved outputs; they just do not run.
- Agent chat stays possible when its Ollama address points to another machine.

**Reaching the vault.** The vault is a real folder in shared storage (`/storage/emulated/0/…`), read with ordinary file access. This needs the "All files access" permission (`MANAGE_EXTERNAL_STORAGE`), which a sideloaded app may have. The first run asks for the permission, then for the vault's folder.

- Rejected for now: Android's Storage Access Framework. It hands out `content://` URIs, not paths, so every file access in the core (`std::fs`, the watcher, SQLite's index) would need a layer of its own. The Play Store would require it.

**Changes made by other apps** (the sync app, Obsidian) may not reach the file watcher in shared storage. Ox rescans when the app comes back to the foreground, which is cheap with the index's modification times, and on a slow timer while it is open. Saves still carry the hash of what they were based on, so nothing is overwritten silently.

**Settings per device.** `.ox/config.toml` and `.ox/workspace.json` travel with the vault, but a phone wants other values (Vim off, one pane, a larger font) and its own layout. Settings and the layout for one device live in the app's private storage, outside the vault, over the vault's settings. Obsidian likewise keeps `workspace-mobile.json` apart.

**A phone layout**, below about 700 px wide:

- one pane, with tabs as a list;
- the file tree, outline, backlinks, tags and calendar as drawers from the edges;
- a bottom bar for the switcher, search, today's note and the command palette;
- live preview by default, with source view a tap away;
- Vim off.

The same layout serves a narrow desktop window, so it can be tested in headless Chrome at phone size with touch emulated.

### 5.3 Steps

1. **Toolchain** in the home folder: the Android command-line tools, platform and NDK, a JDK 17 or 21, and `rustup target add aarch64-linux-android`. A `make android` target builds the APK. About half a day.
2. **The first APK:**
   - the shell as a library, with the Android project;
   - the core's `desktop` feature;
   - All files access, and a vault picked by its path;
   - reading and editing notes in the current layout.

   Checked on the phone. 1–2 days.
3. **Rescans** on resume and on a timer; device settings and layout outside the vault. About a day.
4. **The phone layout.** 3–5 days.
5. **Tests and the guide:** end-to-end checks at phone size (headless Chrome, touch emulation), a check on the phone, and a guide page on installing and syncing. About a day.

### 5.4 Decisions

- **What the phone version is for:** reading and quick capture (today's note, tasks, the switcher and search), or full editing as on the desktop. Recommended: both in one pane, with the desktop-only parts off; widen later.
- **How the app reaches the vault:** All files access (recommended for an app installed by hand), or the Storage Access Framework (needed for the Play Store, and a much larger change).
- **How the vault gets onto the phone:**
  - beside Obsidian on the phone, with Ox reading the folder that Obsidian Sync keeps up to date, if that folder is in shared storage;
  - Syncthing;
  - git.

  This needs to know whether Obsidian runs on the phone and where its vault is. It is also the design document's open decision on syncing.
- **Which settings are per device**, and where they live. Recommended: the editor (Vim, font size, line numbers) and the layout, in the app's private storage.
- **Distribution:** installed by hand only (recommended), or F-Droid or the Play Store later.

### 5.5 Risks

- **Typing on a touch keyboard.** Composition (Gboard's suggestions) and selection handles in CodeMirror next to live preview's widgets, which change the text around the cursor, need testing on the phone.
- **Two writers.** With Obsidian and Ox both open on a phone (or Sync writing while Ox edits), changes from outside Ox may arrive late. Ox's merge of changes from disk and its save hashes guard against lost edits, but the rescan must run before a save.
- **Speed.** Indexing a few thousand notes and building the full-text index take a fraction of a second on the desktop and will be several times slower on a phone. Both already run in the background.
- **Being stopped.** Android stops apps in the background without warning. Autosave must flush when the app is paused, and the index must be rebuilt (or loaded from `.ox/index.sqlite`) on return.
- **Dependencies** (`jupyter-zmq-client`, `portable-pty`, Chrome-based export) must either compile for Android or be gated by the `desktop` feature from the start, so the Android build does not break as the desktop grows.

## 6. A Syncthing plugin

Proposed on 2026-12-01, from proposal 5's decision on how the vault gets onto the phone ("Syncthing plugin + Git plugin should be supported. No official sync plugin yet"), and split from the Git plugin (proposal 7) the same day. A simple plugin that makes Syncthing easier to use from the Ox window; Syncthing itself keeps doing the syncing.

**Status: implemented** on 2026-12-02, and added to [the design document](DESIGN_DOC.md) as OX-69–73. Checked against Syncthing 2.1.7 (two instances syncing a scratch vault, over HTTP and over HTTPS with Syncthing's own certificate; with the sending side's watcher off, a note Ox saved reached the other side in about 2.5 seconds, and without the scan not within 10), in WebKitGTK, and on the Android 16 emulator (HTTPS to a stand-in on the phone's own address, the key kept in the app, a scan after a save, the status in the Files drawer, a conflict resolved by touch). Not yet with Syncthing-Fork on the user's phone. The guide page is `docs/src/syncthing.md`.

- **Decisions** (2026-12-02), taken from the recommendations below when the user asked for the plugin to be built:
  - **Scan after each save:** yes. Ox asks Syncthing to scan each note it writes, moves or deletes, a moment after the last write, rather than waiting for Syncthing's own watcher. A switch in the options turns it off.
  - **Conflict copies:** hidden from the file tree (and search, the switcher and queries), with a count in the status item.
- **Built:**
  - **The core** (`syncthing.rs`): the connection (the plugin's address and key, else Syncthing's `config.xml` on a computer), the REST calls, the vault's folder by path or ID, `syncthing.status`, `syncthing.scan`, `syncthing.conflicts` and `syncthing.open`, the scan queue fed by the vault's events, and conflict names. The vault knows its conflict copies whether indexed or not, and leaves them out of the index while the plugin is on.
  - **Settings per device everywhere** (`config::DEVICE_KEYS`): the address and API key go to the device folder on Android and to `~/.config/ox/device.toml` on a computer, never into `.ox/config.toml`.
  - **The UI**: the plugin (`ui/src/plugins/syncthing/`, its model tested in node), status items with a level, the status at the foot of the Files drawer on a phone, the compare dialog made general (`openCompareDialog`), with one column at phone width.
- **Different from the plan, or settled while building:**
  - **Nothing to set on a computer.** Syncthing's own `config.xml` gives its address and API key, so the plugin works as soon as it is switched on. Android keeps Syncthing-Fork's settings private, so the key is pasted there.
  - **A settings file for the computer.** The proposal put the key in proposal 5's device folder, which only the Android app has. Where there is none, device keys go to `~/.config/ox/device.toml`; in `.ox/config.toml` they are ignored, with a warning.
  - **HTTPS.** Syncthing on Android serves its API over HTTPS with its own certificate, so the core's HTTP client gained TLS (rustls with ring, which now compiles for Android too). The certificate is accepted only on the device's own address. Syncthing answers plain HTTP on that port with a redirect, which a POST does not follow, so a scan retries over HTTPS.
  - **Conflict copies are hidden only while the plugin is on**; switched off, they are ordinary files again, as before. Rescans find them on Android.
  - **No device names on conflict copies.** With real Syncthing, the short ID in a copy's name is the device whose change won, not the one whose text the copy holds, so the list shows only when the conflict was found.
  - **The status item's click** opens the conflicts when there are some and the plugin's options when something is wrong; otherwise Syncthing's web page, as proposed.
  - **On a phone** there is no status bar: plugins' status items show at the foot of the Files drawer, and a mark on Files says when one asks for attention.
  - **Polling, not Syncthing's event stream:** the status is asked for every 8 seconds (2 while syncing), not while the window is hidden.
  - **Not done:** Syncthing on a Unix socket; opening the Syncthing app from Android (Ox has no opener for other apps there yet).

### 6.1 Today

- **Ox does not sync.** It reads a folder and notices changes other programs make to it: the watcher on the desktop, rescans on Android (proposal 5). Whatever copies the folder between devices runs outside Ox.
- **Syncthing** runs as its own program on each device (Syncthing-Fork on Android) and serves a REST API on `127.0.0.1:8384`, guarded by an API key from its settings. Folder status (`/rest/db/status`), scans (`/rest/db/scan`), and events (`/rest/events`) are all there.
- **Pieces to build on:** the plugin API (commands, status bar items, settings), the compare view used for changes from disk, and the core's HTTP client (`ureq`, used for Ollama). Ox already hides dot folders such as `.stfolder` and `.stversions`.

### 6.2 Proposal

- **Settings:** Syncthing's address (default `http://127.0.0.1:8384`) and API key; the vault's Syncthing folder, found by matching its path.
- **A status bar item** for the vault's folder: up to date, syncing (with how much is left), paused, no devices connected, or the error. Clicking it opens Syncthing's own web page.
- **Changes leave at once:** after Ox saves a note, it asks Syncthing to scan that file, rather than waiting for Syncthing's next scan.
- **Conflicts:** Syncthing keeps both versions when two devices changed a file (`Note.sync-conflict-20261201-120000-ABCDEFG.md`). The plugin lists them (`syncthing:conflicts`), opens each beside its note in the compare view, and moves the copy to the trash once one version is kept or the two are merged. They stay out of search and the switcher.
- **Commands:** `syncthing:scan` (scan the vault now), `syncthing:conflicts`, `syncthing:open` (Syncthing's web page).
- The calls go through the core, so the same plugin works on the desktop and on Android.

### 6.3 Steps

1. Settings, the status item and scans after saves, with a stand-in for Syncthing's API in the tests. 1 day.
2. Conflict copies: listing, the compare view, cleaning up; a guide section and the parity table. 1 day.

### 6.4 Decisions

- **Scan after each save,** or leave it to Syncthing's own watcher (which on Android may not see Ox's changes). Recommended: scan after saves.
- **Conflict copies in the file tree:** hidden with a count in the status item (recommended), or shown, greyed, beside their notes.

### 6.5 Risks

- **The API key** is a secret: it belongs in the device's own settings (proposal 5's device folder), not in the vault, which Syncthing copies everywhere.
- **Syncthing not running**, or a different port on Android: the status item must say so plainly rather than show errors.

## 7. A Git plugin

Proposed on 2026-12-01, from the same decision as proposal 6. A simple plugin that makes Git easier to use from the Ox window, as Obsidian Git does in Obsidian; the repository and its remote are set up outside Ox.

**Status: implemented** on 2026-12-02, and added to [the design document](DESIGN_DOC.md) as OX-74–78. The guide page is `docs/src/git.md`.

- **Decisions** (2026-12-02), taken from the recommendations below when the user asked for the plugin to be built:
  - **Automatic sync:** off by default, with settings: every N minutes, when Ox opens, when it goes to the background.
  - **Git on the phone:** a library in the core (libgit2, through `git2`).
  - **Authentication on the phone:** a personal access token over HTTPS, kept on the device.
- **Built:**
  - **The core** (`git/`): one set of operations with two backends, the `git` program (`cli.rs`) and libgit2 (`libgit.rs`), chosen by the `backend` setting ("auto": the program where there is one). `git.status`, `git.sync`, `git.commit`, `git.pull`, `git.push`, `git.show`, `git.resolve`, `git.abort` and `git.message`; one operation at a time, and a rescan after any that changes files.
  - **libgit2's HTTPS** (`http.rs`): Git's smart HTTP protocol over ureq (rustls), with Basic credentials from the plugin's settings, so libgit2 is built without OpenSSL or libssh2. The token, user name and author are device keys.
  - **The UI** (`ui/src/plugins/git/`, its model tested in node): the status item, seven commands, the changed files and conflicts in the compare view (now shared with the Syncthing plugin: `noteForCompare`, `saveCompared`), and automatic sync.
  - **Tests:** both backends through the same round trip (changes, commit, push, fast-forward, a conflict resolved, a pull given up, a commit left empty by its resolution) against local repositories; sync, conflicts and a vault in a folder of a repository through the RPC; libgit2's HTTPS against `git http-backend` behind a token; four end-to-end checks through the `git` program.
  - **Checked** against GitHub (libgit2 fetching a public repository over HTTPS), in WebKitGTK (a conflict's status and compare view), and on the Android 16 emulator: sync over HTTP with a token to `git http-backend` on the host, a conflict resolved by touch, pushed.
- **Different from the plan, or settled while building:**
  - **Clicking the status item** shows the changed files, as proposed, but the conflicts when there are some and the options when something is wrong.
  - **Pull refuses uncommitted changes** rather than stashing them (`git:sync` commits first): the two backends behave the same, and a stash that will not apply is not left behind.
  - **Conflicts are compared side against side, not against the files' versions:** the file with Git's markers is split into yours and the remote's, so what merged cleanly is in both and only the clashes differ. In a rebase (a pull) the first side of a marker is the remote's.
  - **The machine's own files** (`.ox/index.sqlite*`, `.ox/workspace.json`) are never staged, `.gitignore` or not, and only the vault's files are staged when it is a folder of a bigger repository.
  - **A rebase libgit2 stopped is carried on by libgit2 only:** it keeps the state in an older form (`rebase-merge` without a todo list) that today's `git` does not read. One device uses one backend, so this does not arise in use.
  - **On Android**, libgit2's check that a repository belongs to the current user is off: shared storage reports an owner of its own for every file. libgit2 runs nothing from a repository's settings, which is what the check guards. Found on the emulator, as was a repository copied without its empty `objects/pack` folder, where libgit2 could not fetch; Ox now makes the folder.
  - **Automatic sync runs in the editor**, not in the core: on a timer while Ox is open, when it opens, and when its window is hidden or closed (best effort on closing: the window may be gone before the sync ends).
  - **Not done:** cloning from Ox (the repository is put on the phone once with a Git app, or copied); SSH remotes with libgit2; a repository with no commits yet is not checked out to its remote's branch.

### 7.1 Today

- **On the desktop** the `git` program is there; Ox has no Git code. **On Android** there is no `git` program (unless Termux is installed), and apps such as MGit keep their own clone.
- **Pieces to build on:** the plugin API, the compare view and merging of changes from disk, `Vault::rescan` (after a pull changes many files), and the core's process handling (`term.rs`, `kernel.rs`).

### 7.2 Proposal

- **A status bar item:** the branch, how many files changed, and how far ahead or behind the remote it is. Clicking it shows the changed files.
- **Commands:**
  - `git:sync`: commit every change with a message from a template (`vault backup: {{date}} {{time}}`), pull with rebase, push;
  - `git:commit` (asks for the message), `git:pull`, `git:push`;
  - `git:changes`: the changed files, each opening its diff in the compare view.
- **Automatic sync** on a timer (every N minutes) and when Ox opens and closes, off unless switched on.
- **Conflicts** from a pull open in the compare view; until they are resolved, the plugin will not commit.
- **How it runs Git:** on the desktop, the `git` program in the vault's folder, so the user's own credentials and settings (SSH keys, credential helpers) apply. On Android, a Git library in the core, with HTTPS and a personal access token, behind the same commands.

### 7.3 Steps

1. The desktop, through `git`: status item, commands, the changes list and diffs, with a local bare repository in the tests. 2 days.
2. Automatic sync and conflicts. 1 day.
3. Android, through a Git library in the core (in builds without the `desktop` feature), with a token in the device's settings. 2–3 days.
4. Guide section and the parity table.

### 7.4 Decisions

- **Automatic sync:** off by default with a setting (recommended, as Obsidian Git), or on.
- **Git on the phone:** a library in the core (recommended; nothing else to install), or Termux's `git`, or leave the phone to a Git app and build the plugin for the desktop only.
- **Authentication on the phone:** a personal access token over HTTPS (recommended), or SSH keys.

### 7.5 Risks

- **Git and Syncthing on the same folder** fight each other; each plugin should notice the other and say so.
- **Git libraries on Android** differ in what they can do: gitoxide's push support is young, and libgit2 brings OpenSSL for HTTPS.
- **Conflicts on a phone** are harder to resolve on a small screen; the compare view must work in the phone layout.

## 8. Quick capture and a review cycle

Proposed on 2026-12-06, from the user's note: "When I take notes in different sources, e.g. on paper, I periodically go over all of the notes collected and sort the content out into different destination locations. Some are tasks that are actionable and have to be scheduled, some are tasks that were already completed. Some are thoughts and ideas that need to be fit into my second brain framework so I can act on these in the future." Obsidian, and Ox with it, has no quick way to capture something without opening a note, and nothing that says when it is time to go through what was captured.

**Status: implemented** (2026-12-07), as OX-100–103 in the [design document](DESIGN_DOC.md); the guide page is `docs/src/inbox.md`. Its main decisions were taken on 2026-12-06 (8.4). The four left open were taken as recommended on 2026-12-07, when the user asked for proposals 11, 9, 8 and 10 to be built in that order; the user may overrule them.

**Built**, with what turned out differently from the plan:

- **The plugin:** *Inbox and review* (`inbox`), on by default, its settings in `[plugins.inbox]` (folder, more folders, the age of daily notes' tasks, the work log heading, review day and time, the system notification), checked when saved.
- **Capture:** `capture:quick` got Alt+C as its default hotkey. `ox capture` and `ox-desktop --capture` write the files directly instead of opening the vault (indexing a large vault would make a shortcut slow); a running Ox sees the new note through its watcher. Files are written through a hard link from a temporary file, so a capture never replaces a file. A picture is captured with the same name as its note, in the attachment folder. `[x]` at the start of a line becomes a done task too.
- **The review:** a tab (`ox:review`) with the item in a read-only text box, so a part can be selected with the keyboard or the mouse; `e` makes it editable. Added `o` (open the item's note beside the review) and Shift+S (back one). Places: the last eight used, then notes found by searching each of the item's four longest words (the inbox and daily notes left out), then the switcher with headings (`note#heading`). `t` takes dates as the task editor does, with `due` before a due date. When every line of an item is a list item, each becomes a task; otherwise the first line is the task and the rest go beneath it.
- **Due:** weekly on the day at the time, with one rule added: a review done up to three days before the review day counts for it, so a Saturday review is not asked for again on Monday. The notice comes once per due time and only with something waiting; the status item shows nothing when nothing waits.
- **Android:** `CapturePlugin.kt` takes shares (text and one picture, up to 25 MB) and the launcher's Capture and Review shortcuts; the UI asks for them when it starts and when it comes back to the front, and opens the capture box with what came, so words can be added. `ReviewAlarm.kt` sets an alarm (not an exact one, which needs a special permission; on the emulator Android gave an alarm three hours ahead a window of an hour, which a weekly review allows) and shows the notification, set again after a restart or an update; Android asks once for leave to notify. Checked on the Android 16 emulator: text shared from another app, both shortcuts, the alarm set once a review is done and again after a reboot, and the notification, which opens the review; not yet a shared picture, the camera, or the user's phone.

### 8.1 Today

- **In Ox:**
  - Daily notes and templates, tasks with scheduled and due dates (Tasks and Dataview formats), Tasks queries, Kanban boards, and full-text search.
  - Two ways in from outside: the MCP server, whose `write_note` can append to a note, and the Android app.
  - **Missing:**
    - Capturing without opening a note.
    - An inbox, and a way to go through it.
    - Reminders: Ox's notices show only inside its window, while it is open.
- **Without an inbox,** captures land in the daily note or in a few notes kept for ideas, tasks are left behind in daily notes, and nothing says when it is time for a review.

### 8.2 Proposal

**Capture** is quick, from anywhere, into one inbox:

- **The inbox** is a folder, `Inbox/` by default. Each capture is a note of its own, named by when it was taken (`2026-12-06 14.03.md`), with `captured:` and `source:` in its frontmatter. Notes are what Obsidian sees, and one file per capture never clashes when two devices sync.
- **`capture:quick`** opens a small box over whatever is open. Type, press Enter, and it is in the inbox. The tabs are left as they were. A leading `[ ]` makes the capture a task.
- **From outside Ox:**
  - **The command line:** `ox capture "text"`, or `ox capture --file photo.jpg`, or from stdin.
  - **The desktop app:** a small capture window (`ox-desktop --capture`) that a GNOME keyboard shortcut can open. GNOME on Wayland does not let an app take a shortcut for the whole system, so GNOME's own custom shortcuts are the way in.
  - **Agents:** an MCP `capture` tool.
- **On Android:**
  - Ox is a share target: text, links and images from other apps go into the inbox.
  - A launcher shortcut opens the capture box.
  - A photo of a paper note is captured as an image, with room for words.

**The review** goes through the inbox one item at a time, from the keyboard (`review:inbox`, a view of its own). Each item takes one key:

| Key | What happens to the item |
| --- | --- |
| `t` | **Task**: asks for a scheduled or due date and the note it belongs in (a project in `Projects/Tasks`, say), and writes `- [ ] … ⏳ 2026-12-08` there, as the Tasks plugin writes it. |
| `x` | **Done already**: written as `- [x] … ✅ date` under **Work Log** in the daily note of the day it was captured, so the log and the Tasks queries see it. |
| `m` | **Move into a note**: under a heading of an existing note. Suggested: notes found by searching the item's words, and the last places used. |
| `n` | **New note** from the item, in a chosen folder, with a template. |
| `s` | **Skip**: leave it for the next review. |
| `d` | **Delete**: to the trash. |
| `u` | **Undo** the last item. |

- An item can be split first: one paper page often holds a task, a done task and an idea.
- **What the review covers:**
  - the inbox;
  - folders added in the settings (a web clipper's folder, say);
  - open tasks left in daily notes older than a week. Each goes where a task should go, or is marked done or dropped.
- **Every move goes through the save path:**
  - each item is two edits, taken out of the inbox and written where it goes;
  - only those lines change;
  - an item whose source changed since the review began is skipped, with a notice.

**The reminder** makes it a cycle:

- **A setting** says how often: weekly on a chosen day by default.
- **A status bar item** shows how many items are waiting, and that a review is due. Click it to start the review.
- **The last review's date** is kept in the vault (`.ox/review.toml`), so every device knows it.
- **When a review is due:**
  - on the desktop, a notification while Ox is open;
  - on Android, a notification from the system, whether Ox is open or not.

### 8.3 Steps

1. The inbox, `capture:quick`, `ox capture` and the MCP tool. 1.5 days.
2. The review view: the keys above, splitting, undo, search suggestions. 2.5 days.
3. More sources: folders, and tasks left in daily notes. 1 day.
4. The reminder: the setting, the status item, the last review's date, notifications (and Android's scheduled one). 1.5 days.
5. Android: the share target and the launcher shortcut. The desktop app's capture window. 1.5 days.
6. A guide page and the parity table. 0.5 day.

About 8 days in all.

### 8.4 Decisions

Taken on 2026-12-06:

| Question | Answer |
| --- | --- |
| The inbox | A folder, `Inbox/`, with a note per capture, not one `Inbox.md` or a heading in the daily note. On some platforms, sharing into Ox as a note of its own is much easier than appending to the daily note. |
| Tasks left in daily notes | In the review: the open tasks in daily notes older than a week. |
| Done tasks | Under **Work Log** in the daily note of the day they were captured. |

Taken as recommended on 2026-12-07 (the user may overrule them):

| Question | Answer |
| --- | --- |
| How often | Weekly, on a chosen day (a setting; "never" turns the reminder off). |
| A record of each review | None in the weekly note; only the last review's date, in `.ox/review.toml`. |
| Suggestions for where an item goes | Full-text search on the item's words, and the last places used; an agent may come later. |
| Paper notes | Photos captured as they are, typed up in the review; a vision model may come later. |

### 8.5 Risks

- **A tool that nags is ignored.** One reminder when a review is due, and the count in the status bar, not a notice on every start.
- **A review that takes too long is put off.** Every action has to be one key and quick. Skipping must cost nothing.
- **Notifications on Android** have to survive restarts and the battery saver. Check this on the phone, not only on the emulator.
- **Two ways in, one inbox.** The share target and the capture window are new code on each platform (Kotlin on Android, a second window in Tauri), and each has to reach the same core call.
- **It must stay a review, not a task manager.** Tasks go where tasks already live, in the Tasks format, and the queries the user already has find them.

## 9. Authorship and collaboration

Proposed on 2026-12-06, from the user's note: "Accounts and collaboration – this does not have to be done with a full authentication system being solved. One can rely on authorship tags which should seamlessly integrate with Git." Knowing who wrote what is also what comments need (proposal 10), and agents now write into notes too.

**Status: implemented** (2026-12-07), as OX-96–99 in the [design document](DESIGN_DOC.md); the guide page is `docs/src/authorship.md`. Its main decisions were taken on 2026-12-06 (9.4): authorship comes from Git only, and this is built before proposal 10. The three left open were taken as recommended on 2026-12-07, when the user asked for proposals 11, 9, 8 and 10 to be built in that order; the user may overrule them.

**Built**, with what turned out differently from the plan:

- **Identity** (`people.me`): the note's repository's Git settings, else the machine's `~/.gitconfig` read without a repository (so the vault need not be in Git), else the Git plugin's author settings. `.mailmap` is read at the vault's root and at each repository's top. Colours: `[people."Name"] color`, else one of eight hues picked from the name, stepped for each theme and checked for colour blindness with the dataviz validator; four of the light ones are under 3:1 against white, so the gutter puts the author's initials beside the colour and the name on hover.
- **History:** a picker of the note's commits (changes not committed yet at the top), each opening in the compare view, which gained a read-only mode (older on the left; one column on a phone) and Escape. **Go back to this version** writes the old text as a change. Renames are not followed.
- **Blame:** the core blames the last commit's version and sends its text; the editor matches it to the note now with the Myers line diff from `merge3.ts`, so unsaved edits are yours at once. The `git` program's porcelain has no trailers, so the co-authors are read with one more `git log --no-walk`. Added `git:line-history`, the keyboard's way to what a click on the gutter does.
- **Agents:** the agent's name comes from MCP's `initialize` (`clientInfo`): `ox mcp` passes it on in an `X-Ox-Agent` header, and a client of its own gets an `Mcp-Session-Id`. The agent chat records under its model's name. The trailer's address is made up, `<slug>@agents.invalid`, which `.mailmap` can map. The record (`.ox/agents.json`, a machine file, never committed) keeps the newest 1000 changes for 90 days; `agents:changes` lists it, with or without Git, and the Git panel marks the changed notes with the agent.
- **Live editing:** not built (decided).

### 9.1 Today

- **In Ox:**
  - **Who is writing:** Ox does not know.
  - **History:** the Git plugin (proposal 7) commits, pulls and pushes, but Ox shows no history of a note.
  - **The Git identity:** commits carry the repository's or the machine's identity. On Android it comes from the plugin's **Author name** and **Author email**, kept on the device.
  - **Agents:** an agent writing through MCP (`write_note`) is not told apart from the person using Ox.
- **`authors:` is often taken:** literature notes use it for a paper's authors, and web clippings use `author:`.
- **Git's conventions to follow:**
  - `user.name` and `user.email` for who you are;
  - `.mailmap` for one person under several names;
  - `git log` and `git blame` for who wrote what;
  - `Co-authored-by:` trailers for work done together.

### 9.2 Proposal

No accounts and no logins. Who you are is your Git identity, and Git keeps the record. Ox shows it and adds the little Git cannot see.

- **Identity:**
  - **Your name and email** are Git's: the repository's or the machine's `git config` on a computer, and the Git plugin's author settings on Android. Where the vault is not in Git, see Decisions.
  - **People:** the vault's `.mailmap` joins one person's names. Optional colours per person, in `.ox/config.toml`, are for their comments and their lines.
- **History of a note** (`git:history`), from Git, through both of the Git plugin's backends:
  - its commits, newest first: who, when, the message;
  - each commit's changes in the compare view.
- **Who wrote each line** (`git:blame`), a toggle:
  - a narrow gutter, coloured by person, with the commit on hover;
  - lines not committed yet show as yours, on this device.
- **Nothing is written into notes.** Authorship comes from Git only: no `contributors:` list in the frontmatter (decided on 2026-12-06), and Ox never touches `authors:`.
- **Agents as authors:**
  - **Recorded:** a change an agent makes through MCP is noted with the agent's name, the note and the time, in the vault's `.ox/` folder.
  - **The next commit:**
    - names the agent in a `Co-authored-by:` trailer;
    - can list the notes the agent changed in its message.
- **Working together** is asynchronous, through a shared Git remote (or Syncthing, without history):
  - **Access:** the Git host decides who may read and write.
  - **Conflicts:** resolved in the compare view, as now.

### 9.3 Steps

1. Identity: from Git, or set in Ox; `.mailmap`; colours. 0.5 day.
2. A note's history and its diffs, from both backends. 1 day.
3. The blame gutter, both backends. 1 day.
4. Agents: the record of their changes, the trailer, the commit message. 1 day.
5. A guide page and the parity table. 0.5 day.

About 4 days in all.

### 9.4 Decisions

Taken on 2026-12-06:

| Question | Answer |
| --- | --- |
| Contributors in the note | None. Authorship comes from Git only: a note's history and who wrote each line. A `contributors:` list in the frontmatter would be much harder to keep tidy. |
| Order | Before proposal 10: who wrote what has to be settled before comments can be built. |

Taken as recommended on 2026-12-07 (the user may overrule them):

| Question | Answer |
| --- | --- |
| Identity where the vault is not in Git | Git's own settings still name you: the repository's or the machine's `git config` on a computer, then the Git plugin's author settings (on Android). So comments can be signed without the vault in Git. |
| Agents | Named in a `Co-authored-by:` trailer of the next commit, with the notes each changed listed in its message. |
| Live editing together | Not in this proposal: it needs a server and changes how saves work. |

### 9.5 Risks

- **A vault not in Git** has no history of who wrote each line. Until it is, Ox can show only what it records itself: agents' changes.
- **Commits by device, not by person.** If one person commits for a whole vault (the Git plugin's automatic sync), Git credits them with everyone's work on that device. Each person needs their own device and identity, or the attribution is only as good as that.
- **Email addresses are personal.** Ox writes names into notes, never emails; emails stay in Git.

## 10. Comments

Proposed on 2026-12-06, from the user's note: "We would need a way to include comments in the notes. A smart way of doing that would be to simply rely on footnotes and an aggregate sidebar viewer for comments so you can easily respond. Highlights are already supported with custom colors in Obsidian Markdown, so this would be simply leveraging the same language. A similar system must be used for HTML notes and for Notebooks." It builds on proposal 9 for who wrote each comment.

**Status: implemented** (2026-12-07), as OX-104–108 in the [design document](DESIGN_DOC.md), and step 7's comments on code on 2026-12-17, as OX-173–174; the guide page is `docs/src/comments.md`. Its main decisions were taken on 2026-12-06 (10.4). The five left open were taken as recommended on 2026-12-07, when the user asked for proposals 11, 9, 8 and 10 to be built in that order; the user may overrule them.

**Built**, with what turned out differently from the plan:

- **The core** (`comments.rs`) works on the text it is given, the editor's with its unsaved edits, and returns changes in editor offsets; the editor applies them as one transaction, so undo takes a comment back. A highlight that was there before gets the reference inside it (`==words[^c1]==`), which is how resolving knows to leave it: the risk in 10.5, settled without recording anything in the comment. A selection over several lines, or one holding `==`, gets the reference alone. Refused: frontmatter, code blocks, inline code, a comment's own definition, inside an HTML tag, and a note whose code fence is never closed (where Obsidian and Ox would disagree on what is code). Checked byte for byte on scratch copies of a real vault's notes: adding and then resolving a comment at thousands of places gave each note back unchanged.
- **The editor and the panel:** as planned, plus `comment:edit` (the panel's `e` as a command), Resolve on `x` in the panel, a click on a marker opening the panel at its thread (a phone has no hover), and *as written* on the folded definitions. The definitions fold only while the plugin is on. No default hotkey: Ctrl+Alt+M, the comment key in Google Docs and Word, is the vault's Obsidian hotkey for workspaces.
- **The vault's list** reads the notes on disk (newest remark first), not the index, so it needs no new index table; it follows saves and changes on disk.
- **Notebooks:** a Markdown cell's comments go at the end of that cell.
- **Code** (step 7, built 2026-12-17): a code cell's threads are kept in `metadata.ox.comments`, as planned, each with its id, the line within the cell's code (from 0), the words it is on, and its remarks. Settled while building:
  - **Labels are shared** with the note's footnotes (`c1`, `c2`…), so one label names one thread whether it is on text or code, and a new footnote skips the labels code holds.
  - **A paired note's code blocks** keep theirs in the outputs notebook's matching cell (the note's blocks matched to the cells as outputs are). The first comment on a block makes the outputs notebook, or brings it up to date with the note, and the notebook is sealed again after each change.
  - **Lines follow the code:** when a cell's source changes, each thread moves with its line (`line_map`, the one that keeps outputs), and stays where a deleted line was.
  - **Not undoable with `u`:** a comment on code is written by the core to the notebook (the note saved first), not as a change in the editor; resolving says that Git keeps the history.
  - **Strict when writing:** a cell whose `metadata.ox.comments` Ox cannot read is refused rather than overwritten.
  - **Drawn** as marks in the author's colour with initials, like footnote comments, with the hover card and the panel; the panel and `comment:next` take them in the note's order with the footnote threads.
- **Agents:** `comments`, `add_comment` (the passage quoted exactly, `nth` for which occurrence), `reply_comment` and `resolve_comment`, the last refused unless `[plugins.comments] agents_resolve` is on.
- **Exports:** comments left out by default, with an option in the export box and the plugin's settings, and `ox export --comments`.

### 10.1 Today

- **In Ox:**
  - **Highlights:** `==highlights==` are drawn in live preview.
  - **Hidden comments:** `%%comments%%` are hidden there.
  - **Footnotes:**
    - are read only by exports (the core's Markdown renderer);
    - in the editor, `[^1]` and its definition are plain text;
    - there is no footnote panel.
  - **Agents:** they can read and write notes, but cannot leave a remark beside the text.
- **In Obsidian:**
  - footnotes are numbered (`[^1]`) or inline (`^[…]`);
  - `==highlights==` have one colour, unless a plugin such as Highlightr writes `<mark style=…>`;
  - `%%` hides Kanban settings and remarks to self;
  - the Linter plugin can renumber footnotes, when its re-indexing is on.
- **Jupyter** has no comment format of its own. Cell metadata is the place it leaves for tools, and Ox already keeps its own keys there (`metadata.ox`).

### 10.2 Proposal

**A comment is a footnote**, so it reads in Obsidian and in any Markdown tool:

```markdown
Periods ranged from ==1.0–5.7 d==[^c1], with false-alarm probabilities below 0.005.

[^c1]: **Chris Czarnecki**, 2026-12-06 14:03: The table says 5.4 d at most.
    - **Ana Nowak**, 2026-12-07 09:12: Fixed in the table; 5.7 is right.
```

- **Telling comments from footnotes:**
  - comment footnotes are labelled `c1`, `c2`, and so on;
  - ordinary footnotes keep their numbers;
  - Obsidian numbers footnotes, so a `c` label does not clash with them.
- **The anchor** is the highlighted text before the reference: `==…==`, the highlight Obsidian already has. A comment with no selection is a reference alone. A comment's highlight is coloured by its author (proposal 9) when Ox draws it; nothing about colour is written into the file.
- **Replies** are indented list items in the footnote, each with its author and time.
- **In live preview:**
  - **References:** a comment reference is a small marker; hovering shows the thread.
  - **Definitions:** comment definitions at the foot of the note are folded away and shown in the panel instead.
  - **Ordinary footnotes** are drawn too, as superscripts with their text on hover, which Ox lacks today.
- **The Comments panel** (a sidebar panel; a drawer on a phone):
  - the active note's threads, in the order they come in the note, each with its anchor;
  - click one to go to it, `r` to reply, `e` to edit your own, and `Enter` in a reply box to send;
  - **Resolve** removes the thread: the reference, the definition and the highlight around the anchor (Git keeps the history);
  - a filter for **all comments in the vault**, open threads newest first, from the index.
- **Commands:**
  - `comment:add`, on the selection or the cursor;
  - `comment:reply` and `comment:resolve`;
  - `comment:next` and `comment:prev`;
  - `comment:panel` and `comment:all`.
- **Agents:**
  - MCP tools list a note's comments, add one on a quoted passage, and reply;
  - an agent can review a note and leave its remarks as comments, under its own name;
  - resolving is left to people by default; a setting lets agents resolve too.
- **Exports** leave comments out by default: the references, the definitions, and the highlights they added. An option keeps them, as footnotes.
- **HTML notes** follow Pandoc's footnote markup, with a class that says they are comments:
  - **The markup:** `<mark>…</mark><a class="comment-ref" href="#c1">`, and the threads in a `<section class="comments">` at the end.
  - **Adding:** in source view, the way HTML notes are edited.
  - **Showing:** the panel lists the threads, and the rendered note shows the marks.
- **Notebooks:**
  - **Markdown cells** take comments as Markdown notes do.
  - **Code cells** keep theirs in the cell's metadata (`metadata.ox.comments`: the thread, its author, time and the line it is on), as code has no room for footnotes.
  - **Paired notes:** the same goes for code blocks in a paired note, whose comments go in the sidecar's cells.

### 10.3 Steps

1. The core: comment threads read from and written to footnotes (add, reply, edit, resolve), with round-trip tests on copies of real notes. 2 days.
2. The editor: comment markers, folded definitions, coloured anchors, and ordinary footnotes drawn. 1.5 days.
3. The Comments panel and the commands, and the vault-wide list from the index. 2 days.
4. Exports without comments, and the option. 0.5 day.
5. MCP tools for agents. 1 day.
6. HTML notes. 1.5 days.
7. Notebooks: code cells' comments in metadata, Markdown cells as notes, paired notes. 2 days.
8. A guide page and the parity table. 0.5 day.

About 11 days in all; steps 1 to 5 make it useful for Markdown notes, in about 7.

### 10.4 Decisions

Taken on 2026-12-06:

| Question | Answer |
| --- | --- |
| Resolving | Removes the thread: the reference, the definition and the highlight around the anchor. Git keeps the history. |
| Agents | May add comments and reply, but not resolve, by default; a setting lets them resolve. |
| Order | After proposal 9: who wrote what has to be settled before comments can be built. |

Taken as recommended on 2026-12-07 (the user may overrule them):

| Question | Answer |
| --- | --- |
| How comments are told apart | A `c` label (`[^c1]`), not a mark in the definition. |
| Author and time | Written in the comment as `**Name**, date time:`, readable in Obsidian. |
| Colour | By author when Ox draws the note; nothing about colour in the file. |
| Code cells | Comments in the cell's metadata, not a comment line in the code (built 2026-12-17). |
| Exports | Without comments by default; an option keeps them, as footnotes. |

### 10.5 Risks

- **Removing a highlight on resolving.** If the commented text was highlighted before the comment, resolving would take the user's own highlight with it. Ox can leave an existing highlight alone when the comment is added (adding only the reference), but it cannot tell later which highlight it made, unless it records that in the comment.
- **Edits in other apps.**
  - **Highlights:** Obsidian keeps the `==` and the reference as text, but someone editing there can break a highlight pair or move a reference away from its text. Comments must still be listed, with the anchor shown as missing.
  - **Replies:** Obsidian's reading view must show the indented replies under the footnote. Check this before settling the format.
- **Long threads** make long footnotes at the foot of the note; they are folded in Ox, but not in Obsidian.
- **Jupyter and metadata.** Tools that strip metadata (nbstripout, some exports) drop code cells' comments, and JupyterLab does not show them.
- **Comments wait for proposal 9**, and for its answer on who signs a comment where the vault is not in Git (9.4).

## 11. Git: chosen folders, several repositories, and a panel

Proposed on 2026-12-07, from the user's note: "I would like the Git plugin to have the ability to select a particular subdirectory for sync and enable multiple repos within one vault. The `.ox` config directory at the root of the vault would be taking effect. Also, the Git plugin deserves its own sidebar panel for control." It extends proposal 7.

**Status: implemented** on 2026-12-07, and added to [the design document](DESIGN_DOC.md) as OX-92–95. Agreed the same day (11.4): every recommendation taken, except that the panel starts in the right sidebar, beside the outline. The guide is `docs/src/git.md` (Several repositories, The Git panel).

- **Built:**
  - **The core:** the list and its settings (`git/repos.rs`); state, scope and paths per repository in `git/mod.rs`; `log` in both backends; `repo` on every `git.*` method, and `git.repos`, `git.repos.set` and `git.log`; the watcher ignoring `.git` at any depth; the Syncthing check per repository.
  - **The editor:** `ui/src/plugins/git/` split into `ops.tsx` (state and operations), `panel.tsx` (the panel), `options.tsx` (a repository's options) and `index.tsx` (commands, status item, timers); the model's summary, `repoFor`, letters and times tested in node.
  - **Tests:** both backends with the vault a repository, one inside it with its own remote, a folder of the vault's repository synced on its own, a conflict in the inner one and the history of each; the list written into a settings file and read back; a token for each repository over HTTPS (libgit2 against `git http-backend`); five end-to-end checks (the panel, a second repository added from the list, the commands per repository, the phone's drawer, the chosen tab in sight).
  - **Checked** in WebKitGTK off screen with GDK key events: the status item opening the panel, `j`/`k` across repositories, Enter comparing, typing in a commit box and Ctrl+Enter, Escape, `h`/`l`, Sync all.
- **Different from the plan, or settled while building:**
  - **The root is kept** when the first folder is added to a vault whose root is a repository, so adding a folder never stops the root syncing; and taking the last repository off leaves `repos = []`, so the root does not come back on its own.
  - **A repository's own options** are a dialog (the panel's ⋯ menu, `git:repo-options`); with no list, the plugin's settings page. A token field left empty keeps the token; `-` clears it.
  - **Commands act on the panel's repository** when the focus is in the panel, before the active note's.
  - **A folder of the outer repository** is also left alone when it is a folder (an embedded repository Git would commit as a pointer), whatever Git calls it.
  - **The sidebar's chosen tab scrolls into sight:** with Agent on, the right sidebar's tabs did not fit, and the Git tab was past the edge.
  - **Not done:** the Android emulator check (two repositories with two tokens), put off until proposals 11, 9, 8 and 10 were built (2026-12-07) and not run since; the core's side is tested above.

### 11.1 Today

- **In Ox** (proposal 7, OX-74–78):
  - **One repository:** the one that holds the vault's folder, found from the vault's root (`git rev-parse` in `git/cli.rs`, `Repository::discover` in `git/libgit.rs`). The vault may be a folder of a bigger repository; Ox then commits only the vault's files (the `prefix`). A repository in a folder *of the vault* is not seen.
  - **A repository inside the vault's own** would be committed as an embedded repository. `git status` lists it as one untracked folder, and `git add -A` makes it a gitlink, which clones elsewhere as an empty folder.
  - **Settings:** flat keys in `[plugins.git]` of the vault's `.ox/config.toml`. The token, user name and author are one set per device. The settings writer takes dotted keys of letters, digits, `_` and `-` only, so it cannot name a folder such as `My Notes`.
  - **State:** one lock, one last report and one waiting push for the vault.
  - **Interface:** a status item, seven commands, and pickers for the changed files and conflicts. No panel.
  - **The watcher** drops events from `.git` at the vault's root only. A `.git` in a folder reaches it on every fetch, and is dropped later as hidden.
  - **Machine files** (`.ox/index.sqlite*`, `.ox/workspace.json`) are left out at the vault's root only.
- **A folder shared with a team** is the typical case: its own repository, with the team's remote, while the rest of the vault syncs another way.
- **Obsidian Git** keeps one repository per vault; its "custom base path" setting points it at a folder of the vault. Its Source Control view in the sidebar lists the changes and has a box for the commit message and buttons to commit, pull and push.

### 11.2 Proposal

**Repositories are folders of the vault.** The plugin keeps a list of folders to sync, each with its repository:

- **A folder at the top of its own repository** (its `.git` is in it), such as `Team/Shared`: the team's repository, inside the vault.
- **A folder inside a bigger repository:** Ox commits only that folder's files, as it does today for a vault inside a bigger repository. This is how part of a repository is synced.
- **The vault's root** (`""`): the one repository of today.

Each repository is opened at its folder, so the backends work as they do now, with paths relative to where they start. The core puts the folder in front of every path, so the editor sees vault paths everywhere. A path belongs to the repository with the longest folder that holds it, so comparing and resolving a file need no repository named.

**Settings at the vault's root.** The list lives in the root's `.ox/config.toml`, and only that file is read:

```toml
[plugins.git]
enabled = true
commit_message = "vault backup: {{date}} {{time}}"   # every repository's, unless it sets its own
auto_sync = 0

[[plugins.git.repos]]
folder = "Team/Shared"
name = "Team"                                     # optional: else the folder's name
commit_message = "{{hostname}}: {{numFiles}} notes"
auto_sync = 15
sync_on_start = true
```

- **With no list,** as now, the vault's root is the one repository, so nothing changes until a folder is added. With a list, exactly its folders are synced; the root only if it is listed.
- **Each repository** may set its own commit message, automatic sync (every N minutes, when Ox opens, when it goes to the background) and backend. What it does not set comes from `[plugins.git]`.
- **Written by the core:** adding, changing and removing a repository goes through a core method that edits `[[plugins.git.repos]]` with `toml_edit` and leaves the rest of the file as it is.
- **A `.ox` folder inside a repository's folder** (someone opened that repository as a vault of its own) is not read: the vault root's `.ox` takes effect.
  - Its machine files (`.ox/index.sqlite*`, `.ox/workspace.json`) are never committed, at any depth.
  - Its `config.toml` is the repository's own file, and is committed like any other.
- **On each device:** the HTTPS user name, token and author may be set per repository, falling back to the plugin's. They stay in the device's settings (`device.toml` on Android), keyed by folder, never in the vault. A GitHub fine-grained token belongs to one owner, so a team's repository and a personal one need two.

**Repositories inside repositories.** How the repositories are laid out is the user's to decide, and Ox does not guard against unusual setups: whoever nests repositories is expected to know Git well enough to do it safely. Ox does only two cheap things:

- An outer repository never stages another repository's folder: neither a listed folder nor any folder with its own `.git`. Neither appears among its changes.
- A submodule is synced as a repository of its own. Ox does not move the outer repository's pointer to it.

**The core:**

- **`git.status`** answers for every repository at once (asked in parallel), each with its folder and name.
- **The other `git.*` methods** take a `repo` (its folder), needed only when there are several and no path says which.
- **New methods:**
  - `git.repos`: the list, and the folders with a `.git` that are not in it yet;
  - `git.repos.set`: add, change or remove a repository;
  - `git.log`: a repository's last commits, for the panel. Proposal 9's history of a note builds on it.
- **One operation at a time in each repository;** different repositories may run at once. After an operation that changed files, the vault reads that folder again.
- **The watcher** drops events from a `.git` folder at any depth.

**The Git panel** (`registerPanel`; `git:panel` shows and focuses it). It starts in the right sidebar's upper section, as a tab beside the outline, backlinks, graph and tags; on a phone it is in the right drawer, as every panel there.

- **At its top:** **Sync all**, and **Add a repository** (a folder picker, with the folders that have a `.git` first).
- **A section for each repository,** folded or open (no heading when there is only one):
  - **Its heading:** its name, the branch, `↑2 ↓1`, and buttons for **Sync**, **Pull** and **Push**, with a menu to give up the pull, open the repository's options, or take it off the list.
  - **A commit box:** the message, with the template's as its placeholder. Ctrl+Enter commits.
  - **Conflicts first, then the changed files,** each with its kind (M, A, D, R, ?):
    - Enter or a click compares a file with the last commit, as `git:changes` does now;
    - middle-click or Ctrl+click opens it in a new tab;
    - its menu goes back to the committed version, or restores a deleted file.
  - **Its last ten commits:** message, author, when. Clicking one shows what it changed, once proposal 9's history is built.
  - **At its foot:**
    - the last operation, and how it went;
    - a problem and what to do about it (no repository yet, no remote, a sign-in refused);
    - the warning when Syncthing syncs its `.git`.
- **Keyboard:** `j`/`k` and the arrows move through the rows, Enter opens, as in the file tree. Every button is a command as well.

**Commands and the status item:**

- `git:sync` syncs every repository, one after another. One's failure does not stop the rest, and the notice sums them up.
- `git:commit`, `git:pull`, `git:push`, `git:changes`, `git:conflicts` and `git:abort` act on the active note's repository. Where the note is in none, they ask which; with one repository they never ask.
- New commands: `git:panel`, `git:sync-repo` (the active note's repository), `git:add-repo` and `git:remove-repo`.
- **The status item** sums up. With one repository it reads as now. With several it reads `Git: 2 repos · 3 changed · ↑1`, with the worst state first (a conflict anywhere shows), and each repository on hover. A click shows the panel.
- **Automatic sync:** a timer for each repository that has one. When Ox opens or goes to the background, every repository that asks for it syncs, in turn.

**On Android** libgit2 handles several repositories as it handles one, each with its token from the device's settings. Cloning is still not in Ox: each repository is put on the phone once with a Git app, or copied.

### 11.3 Steps

1. **The list and its settings** in the core: `[[plugins.git.repos]]`, defaults from `[plugins.git]`, `git.repos` with the folders that have a `.git`, `git.repos.set` keeping the file's layout, and device keys per repository. Tests on a settings file with comments and an odd layout. 1 day.
2. **Several repositories in the core:**
   - state per repository, and paths in the vault's terms;
   - the outer repository leaving inner ones alone, and machine files at any depth;
   - the watcher, `repo` in the RPC, and `git.log`;
   - tests with both backends: two repositories side by side, the vault's root holding another repository, a folder inside a bigger repository, and a conflict in each.

   1.5 days.
3. **The editor:** the model for several repositories (the summary, which repository holds a path), the commands on the active note's repository, `git:sync` across all, and automatic sync per repository. Unit tests. 1 day.
4. **The Git panel:** the sections, the commit box, changes and conflicts, the last commits, adding and removing repositories, the keys, and the phone's drawer. End-to-end checks with two repositories. 1.5 days.
5. **Checks and documents:** WebKitGTK; the Android emulator with two repositories and two tokens; the guide (`docs/src/git.md`), the parity table, the commands and the README. 1 day.

About 6 days in all. After steps 1 to 3, several repositories work through the commands, without the panel.

### 11.4 Decisions

Taken on 2026-12-07:

| Question | Answer |
| --- | --- |
| What a folder can be | Both: the top of its own repository, or a folder inside a bigger repository, whose other files Ox leaves alone. The vault itself can be a repository too. How the repositories are laid out is the user's to work out; Ox does not try to make unusual setups safe. |
| How repositories are found | Opt-in: only folders added to `[[plugins.git.repos]]` are synced. The panel offers the folders that have a `.git`. |
| With no list | The vault's root, as now. |
| Settings per repository | Commit message, automatic sync and backend in the vault; user name, token and author on the device; each falling back to the plugin's. |
| A repository inside another | The outer never commits the inner's folder. Submodules are synced as repositories of their own, and their pointer in the outer is left to the user. |
| What `git:sync` syncs | Every repository. `git:sync-repo` syncs the active note's. |
| Clicking the status item | Shows the panel. |
| Where the panel starts | The right sidebar's upper section, in the same group as the outline (not the left sidebar, as recommended). |
| Last commits in the panel | Shown now, ten per repository. |

### 11.5 Risks

- **The same folder synced twice.** A folder that both Git and Obsidian Sync (or Syncthing) sync gets every change twice: one device's commit reaches the other as uncommitted changes, which then meet the same commit when it pulls. Leave the folder out of the other sync (Obsidian Sync's excluded folders, `.stignore`).
  - The panel warns where Ox can tell: Syncthing's plugin is on, or Obsidian's Sync plugin is on in `.obsidian/core-plugins.json`.
  - Ox cannot see Obsidian Sync's excluded folders, so the guide says to check them.
- **A folder inside a bigger repository:** a pull updates the whole repository, so uncommitted changes outside the folder stop it (Git will not rebase over them). Ox names the files.
- **Nested repositories** are left to the user (11.4). Ox skips the folders of listed repositories and of any folder with its own `.git`, but makes no other checks.
- **Moving a note between repositories** is a deletion in one and a new file in the other: its history does not follow it.
- **Many repositories** mean a `git status` each every 10 seconds. The core asks them in parallel, and the poll slows down while nothing changes.
- **Commits by device, not by person** (proposal 9's risk) matter more in a team's repository: everything this device commits there carries this device's identity.

## 12. Send a note to a program

Proposed on 2026-12-08, from the user's note: "frontmatter can contain structured dictionaries which contain options for specific applications to run via the `ox` CLI adapter. For example something like `ox send-to pandoc` would run Pandoc with all the options specified in the yaml frontmatter under `pandoc:`."

**Status: implemented** on 2026-12-08, and added to [the design document](DESIGN_DOC.md) as OX-110–114. Agreed the same day (12.4). The guide is `docs/src/send-to.md`.

- **Built:**
  - **The core** (`crates/ox-core/src/sendto.rs`): options to arguments, variables, the plugin's settings and the programs allowed, the note's programs and the keys refused, approvals in `.ox/sendto.json` (a machine file Git never stages), and runs with a time limit that stop the program's whole process group. `sendto.programs` and `sendto.run` in the RPC; `send_to` in MCP, asking the editor through `sendto.approve`; `features().send_to`.
  - **The command line:** `ox send-to PROGRAM NOTE [--dry-run] [-- EXTRA…]`.
  - **The editor:** the Send to plugin (`ui/src/plugins/sendto/`: `sendto:run`, the confirmation in `approve.tsx`, which the bridge also uses for agents, and the notices in `model.ts`, tested in node).
  - **Tests:** 13 in the core (the example above, every kind of value, variables, quoting, which programs may run, the settings page keeping a program's table, plans, listings, approvals, runs through `sh` with output, failure, a time limit and a missing program, the RPC, an agent refused without a window and asked through one); 3 in the editor's unit tests; 3 end-to-end checks (a new line confirmed with Enter and run in the note's folder, an approved one run at once, changed options asked about again and Escape running nothing, a note without options, an agent's line confirmed in the editor through `ox mcp`).
  - **Checked** in WebKitGTK off screen with GDK keys: Enter on the confirmation runs the program; an approved line runs at once; Escape on a changed one runs nothing.
- **Different from the plan, or settled while building:**
  - **`allowed` starts as `"pandoc"`.** The one program registered for you; clear it to allow nothing until you list it.
  - **A program's name** may not hold a folder or start with `-` or `.`, even with *Allow all*: a frontmatter key never names a path to run.
  - **The command line prints what it runs** (`cd FOLDER && …`) before running it, and `--dry-run` prints only that.
  - **Checked with a real Pandoc** on 2026-12-17 (Pandoc 3.7), on a scratch vault through `ox send-to`: the guide's reveal.js example with `-V` options and the `${this.stem}` and `${today}` variables, and a draft with `--citeproc` and a `.bib` file into Word, the citation and the reference list formatted. Until then every run was through `sh` standing in for a program.

```yaml
pandoc:
  to: revealjs
  standalone: true
  V:
    theme: white
    progress: true
  output: "${this.stem}.html"
  css: presentation-theme.css
  template: presentation-template.html
```

### 12.1 Today

- **In Ox:** no program is run with options from a note. `ox export` and the Export plugin write Markdown, HTML and PDF themselves (PDF through headless Chrome). There is no `${…}` syntax, and nothing guards which programs a vault may run: kernels and the terminal are started by the user.
- **In Obsidian:**
  - **Pandoc commands are kept in the note's body,** in a code block to copy into a terminal, and such notes use Pandoc's own syntax (fenced divs, attributes), so Pandoc must read them as written.
  - **Plugins** (Pandoc, Enhancing Export) keep options per format, not per note.
- **On the build machine** Pandoc, Quarto, Marp and Typst were not installed.

### 12.2 Design

**A program's options are a mapping under its name** in the frontmatter. `ox send-to pandoc NOTE` (the command line), `sendto:run` (the app) and `send_to` (agents) run the program in the note's folder with the mapping as its command-line options and the note's file name last, as one would by hand next to the note.

- **Keys** are the program's options: one letter is `-K`, longer `--key`; a key that starts with `-` is used as written. They keep the order they are written in (the core reads the YAML again rather than the index's JSON, whose objects are sorted).
- **Values:** `true` is the option alone; `false` and `null` leave it out; a string or number follows the option as its own argument; a list repeats the option for each item; a mapping repeats it with `key=value` for each entry (`-V theme=white -V progress=true`), `null` giving `key` alone. Deeper nesting is an error. The program's own value may be `true`, `null` or `{}`: no options.
- **Variables** in values: `${this.stem}`, `${this.name}`, `${this.ext}`, `${this.path}`, `${this.folder}`, `${vault}`, `${today}`, and `${this.<key>}` for any plain frontmatter value (`${this.title}`). `$${` is a literal `${`; an unknown variable is an error naming it. A value starting with `~/` starts in the home folder.
- **The output file** is the value of `output` or `o`, from the note's folder: the app offers to open it.

**Which programs may run: the Send to plugin** (`[plugins.sendto]`):

```toml
[plugins.sendto]
allow_all = false        # any program named by a key (with a mapping), when it is on PATH
allowed = "pandoc"       # one per line

[plugins.sendto.programs.quarto]
command = "/opt/quarto/bin/quarto"   # default: the name
args = ["render"]                    # before the options
timeout = 600                        # seconds, in the app and for agents (default 300)
```

A program with a table of its own is allowed too. The core refuses any other program, on the command line, in the app and for agents alike, and refuses everything while the plugin is off.

**Approvals.** A command line built from a note is code the note chooses (Pandoc's `filter` and `lua-filter` run programs), and shared folders bring notes written by others. The app asks before running a command line it has not run before on this device, or one whose options changed: the confirmation shows the whole line and the folder. Approvals are kept in `.ox/sendto.json` (the device's folder where there is one), never committed. The command line needs none: the person typed it.

**Agents** get `send_to {path, program?}`. An approved command line runs; a new or changed one is put to the user in Ox, naming the agent, and refused if no Ox window is open.

**Not on Android:** there are no programs to run (`features().send_to`).

### 12.3 Steps

1. The core: options to arguments, variables, the plugin's settings and the list of programs, approvals, and running with a time limit (`crates/ox-core/src/sendto.rs`). Unit tests. 1 day.
2. `sendto.programs` and `sendto.run` in the RPC; `send_to` in MCP and the editor's confirmation; `ox send-to` with `--dry-run`. 0.5 day.
3. The app's plugin (`ui/src/plugins/sendto/`), its settings and help, unit and end-to-end tests. 0.5 day.
4. Checks with a real Pandoc on a copy of the team's deck and in WebKitGTK; the guide (`docs/src/send-to.md`), the parity table, the README. 0.5 day.

### 12.4 Decisions

Taken on 2026-12-08:

| Question | Answer |
| --- | --- |
| Which programs may run | A plugin of its own, Send to: with *Allow all* off, only the programs listed in its settings (or given a table of their own); with it on, any. |
| What the program reads | The note's file as it is (Pandoc reads its frontmatter and its own syntax). |
| Where | The command line, the app (desktop and browser) and agents (MCP). |
| Asking first | The app asks when a command line is new on this device or its options changed; agents' new lines are asked in Ox. |

### 12.5 Risks

- **Options run code.** Approval covers new and changed options, not a filter file whose contents change later.
- **The desktop app's `PATH`** may not be the shell's (`~/.local/bin`): `command` takes a full path, and the error says so.
- **Output in the vault** shows in the file tree and is synced; `output` can point elsewhere (`~/exports/${this.stem}.html`).
- **Option style:** values follow as separate arguments (`--to revealjs`), which Pandoc, Quarto and Marp accept. A program that needs `--key=value` can take it as a key written in full (`"--key=value": true`).

## 16. Panels in tabs

Proposed on 2026-12-11, from the user's request: the Agent plugin has only a side panel; it would help to move a panel out of the sidebar as if it were a tab, and a panel moved into a tab should not close (to be rid of it, the plugin is turned off).

**Status: implemented** on 2026-12-11, and added to [the design document](DESIGN_DOC.md) as OX-128–131. Agreed the same day (16.4): every panel can go into a tab, and a pane holding a panel tab does not close. Built as planned, with the differences in 16.6.

### 16.1 Today

- **In Ox:**
  - **Panels** live only in the sidebars (`ui/src/sidebars.ts`): each sidebar holds one or two sections of panel tabs, and a panel is dragged between sections and between the sidebars. The built-in panels are Files, Search, Outline, Backlinks, Graph and Tags; plugins add the Agent chat, the Calendar, Comments and Git (`registerPanel`). A plugin's panel hides while its plugin is off and keeps its place for when it comes back.
  - **Tabs** live in panes (`ui/src/layout.ts`). Besides files, a tab can hold a plugin view, opened as the path `ox:<view-id>` (the terminal, the review, a table tab, the deadlines). Every tab closes (×, middle-click, `tab:close`, `:q`), and a closed tab can be reopened.
  - **Following the active note:** Outline, Backlinks, Graph and Comments read the active tab. The Agent reads "the last note you were in" (`activeNoteEditor` in `bridge.ts`), so it already works beside a note in another pane.
  - So the Agent chat can only be as wide as a sidebar, and it shares the right sidebar with the panels about the note.
- **In Obsidian:** a sidebar view (the outline, backlinks, a local graph, a plugin's view) is dragged out of the sidebar into the main area, where it is a tab like a note's, and dragged back. There it closes like any tab; reopening it is a command. Views about a note follow the last note that was active, not the view itself.

### 16.2 Proposal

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

### 16.3 Steps

1. **Panel tabs in the layout and the sidebars:** the `ox:panel:` path; closing the tab or its pane refused; notes never opened over a panel tab; moving a panel into a tab and back; turning a plugin off; restoring a workspace. Unit tests in `ui/test/unit/layout.test.ts` and `sidebars.test.ts`. 0.5 day.
2. **The editor:** a panel drawn in a pane, its tab without ×, dragging between the sidebars and the panes, the two commands with help text, the panels about the note following the last note, showing a panel in its tab. 0.5 day.
3. **Checks and documents:** end-to-end checks (dragging the Agent out and back, Ctrl+W and `pane:close`, turning the plugin off and on, a link from the chat, a workspace reload, phone size); a check in WebKitGTK; the guide (`panes.md`, `agent-chat.md`, `commands.md`), the parity table, the README. 0.5 day.

### 16.4 Decisions

Taken on 2026-12-11:

| Question | Answer |
| --- | --- |
| Which panels can go into a tab | All of them. A built-in panel has no plugin to turn off, so it leaves a tab only by going back to a sidebar. |
| How a panel tab goes away | Back to a sidebar by dragging or `panel:move-to-sidebar`, and removed when its plugin is turned off. |
| Closing the pane that holds it | The pane does not close while it holds a panel tab; a notice says why. (Recommended was moving the panel tab into the neighbouring pane.) |
| Where a note opened from a panel tab goes | Another pane if there is one, else a new tab beside the panel. |
| A plugin turned off and on again | Its panel comes back in its sidebar. |
| `sidebar:reset` | Resets the sidebars only; panels in tabs stay. |

### 16.5 Risks

- **Panels drawn for a sidebar's width** get a whole pane: lists and the chat stretch. The Agent's messages keep a readable width; the graph already sizes itself to its box.
- **A panel that reads the active tab** shows nothing while its own tab is active. The built-in ones and the plugins' are changed to follow the last note; a plugin written later must do the same, so the plugin API should offer "the note in context" rather than leave plugins to read the active tab.
- **A panel is drawn afresh when it moves**, as when a sidebar switches tabs: state kept inside the panel's components is lost. The Agent keeps its conversation outside the panel already; the others keep little.
- **A tab that cannot close** must never strand the user: its pane stays, so it can always be moved back to a sidebar by command (the phone too), and loading a workspace without it puts the panel back in its sidebar.

### 16.6 As built

- **"The note in context"** is one function, `noteTab()` in `ui/src/layout.ts`, with `notePath()` and `noteEditor()` in `ui/src/actions.ts` for panels to read: the active tab, or, while a panel's tab is active, the note tab shown last. Besides Outline, Backlinks, Graph and Comments, the Calendar (the day it marks), Git (the note's repository), the file tree (revealing the note) and the Agent read it. A heading picked in the outline, or a comment in the Comments panel, brings that note forward first, so the jump is seen.
- **A note opened from a panel's tab** goes to the pane notes go to from a pinned pane; the pane holding a panel is passed over while another unpinned pane exists.
- **The status bar** shows no path while a panel's tab is active.
- **The Agent chat** in a tab keeps its messages and its box at the readable width, centred; its box takes the focus when the tab is shown.
- **A workspace that names the same panel twice** (written by hand, say) keeps the first tab only.
- **`movePanelToSplit`** puts a panel into an empty pane rather than splitting it, as files dropped there do.
- **Found while testing:** a key the editor held while its note loaded (an Escape pressed just after Ox starts) was pressed again once the note showed, and closed a palette opened in between. The window's keymap now lets such a replayed key through, as it did when the key was first pressed. And a dialog closed after its editor made way for a fresh one (as a note that finished loading does) puts the focus in the active pane, not nowhere.
- **Also found while testing:** the layout is saved after a pause of 1.5 seconds, so a change made just before Ox closed or reloaded (a panel moved, then the window closed) was lost. A save still waiting is now made when the page goes away or is hidden.
- **And:** at phone size a notebook's buttons made the page wider than the screen, which zoomed the whole page out and put the foot of a drawer behind the bottom bar. They now wrap onto a second line. The phone's drawers still share the sidebars' shown-or-hidden setting, so a layout saved at phone size brings the desktop's sidebars back hidden; that is left as it was.

## 17. A Markdown linter, through Send to

Proposed on 2026-12-11, from the user's request: a Markdown linter to run quickly. Ox can run programs, so a plugin could run an off-the-shelf command-line linter, through the Send to plugin.

**Status: implemented** on 2026-12-11, as OX-134 to OX-138 in the [design doc](DESIGN_DOC.md); agreed the same day with every recommendation in 17.4. First, also asked for that day, Send to was made to offer every program a note can go to, in a picker (OX-133): the "programs that a plugin adds" of 17.2 are programs for every note (`every_note`), and the linter is one of them. What turned out differently from the plan is in 17.6.

### 17.1 Today

- **In Ox:**
  - **Checks on notes** (`ui/src/editor/notecheck.ts`, OX-32–34): the core checks a note's frontmatter (YAML, dates, tags, its schema), and the editor draws each problem as a CodeMirror diagnostic, underlined, with a count in the status bar. Nothing checks the Markdown itself: heading levels, list markers, blank lines around blocks, a table row with a cell missing.
  - **Send to** (proposal 12, OX-110–114) runs an allowed program on a note, in the note's folder, through the core (`crates/ox-core/src/sendto.rs`), with a time limit, keeping the last 64 KiB of what it prints. Its options come from the note's frontmatter, under the program's name. A command line new to this device is shown before it runs, and approved for that note (`.ox/sendto.json`).
  - **The Quarto plugin** (proposal 13) is the precedent for a plugin built on Send to. While it is on, the core allows `quarto` with no frontmatter key; the plugin runs it, reads its output for the file it wrote, and shows a notice. Its preview runs in a terminal tab instead (`queueLaunch` in the Terminal plugin).
  - **The terminal** (Terminal plugin) shows a program's output as it prints it, but a `file:line` in it is plain text.
  - **Not on Android:** no programs run there (`features().send_to` and `features().terminal` are off).
- **Linters:**
  - **markdownlint-cli2** (Node) is the command line for markdownlint, whose rules (`MD001`, `MD022`…) VS Code's markdownlint extension and many CI setups use. It reads `.markdownlint.jsonc` (or `.yaml`) and `.markdownlint-cli2.jsonc` from the folders above a file, skips YAML frontmatter, fixes what it can with `--fix`, and prints one problem a line: the file, line, column, rule and message. A `.cjs` or `.mjs` config file, and a custom rule, is JavaScript it runs.
  - **rumdl** (Rust) is one fast program with markdownlint's rules under the same IDs: `rumdl check`, with `--fix`.
  - **Vale** checks prose (style guides, word lists) rather than Markdown; it fits the same shape.
  - Neither markdownlint-cli2 nor rumdl has been run on notes for this proposal: what it says about their rules and output is what their documentation says, and step 1 checks it.
- **In Obsidian:** there is no core lint. The community *Linter* plugin formats notes rather than reporting problems: on save or by command, it applies its own rules (YAML keys and timestamps, heading styles, spacing), set in its settings (`.obsidian/plugins/obsidian-linter/data.json`). markdownlint runs outside Obsidian, in another editor or a Git hook.
- **Where off-the-shelf rules clash with notes:** Obsidian's and Ox's syntax is not CommonMark, and several of markdownlint's default rules should fire on ordinary notes:
  - **MD018:** a line of tags at the top, `#garden #ideas`, reads as a heading without its space.
  - **MD025:** a `title:` in the frontmatter counts as the note's title, so its `# Heading` is a second one.
  - **MD013:** lines longer than 80 characters; in most notes a paragraph is one line.
  - **MD033** (HTML in the text), **MD041** (the first line a heading), **MD024** (a heading repeated, as in a log).
  - **MD055, MD056:** a 3DMD depth tag after a row's closing pipe (`| dates | 2 |{d2}`) is read as one more cell, and so is the alias of a `[[Note|alias]]` in a table when its pipe is not escaped.

### 17.2 Proposal

A **Lint** plugin (`lint`), on the plugin API, that runs a command-line linter on notes and shows what it finds: on the note itself, as diagnostics, or in a terminal for a folder or the whole vault. It runs the program through Send to, so Send to's allow-list, time limit and approvals hold.

- **The linter** is set in the plugin's options (`[plugins.lint]` in `.ox/config.toml`):
  - **Preset:** markdownlint-cli2 (to start with), rumdl, or *Other*.
  - **Command** and **arguments,** filled in by the preset and editable. The note's path goes last.
  - **Fix arguments** (`--fix`); the **output format** (markdownlint-cli2's lines, rumdl's, or a pattern with named groups `path`, `line`, `column`, `rule` and `message` for another program); and a **time limit** (30 s).
- **Linting the note** (`lint:note`):
  - It saves the note (when autosave is on), runs the linter on it from the vault's root (so the vault's config files are found), and turns each problem into a diagnostic on its line, drawn as the core's checks are: the message, and the rule (`MD022 blanks-around-headings`) linking to its documentation.
  - The status bar counts them. The diagnostics follow the text as it is edited, and the next run replaces them.
  - A notice says there are no problems, or how many; **Output** shows what the program printed.
  - `lint:next` and `lint:previous` go to the next or previous problem in the note; `lint:clear` takes them away.
  - **Lint on save** (an option, off to start with) runs it again after each save of a Markdown note, one run at a time.
- **Fixing** (`lint:fix`): saves the note and runs the linter's fix arguments on it. The note reloads from disk, as after any change from outside Ox, and one undo takes the fix back. Then it lints again, to show what is left.
- **In a terminal** (`lint:terminal`): runs the linter on the note's folder or the whole vault (Ox asks which) in a terminal tab beside the note, as Quarto's preview does, for a report on many notes. Each `path:line:column` the linter prints there becomes a link that opens the note at that line: a link provider in the Terminal plugin, which helps any program's output.
- **A starting config** (`lint:write-config`): writes `.markdownlint.jsonc` at the vault's root if there is none, with the rules that clash with notes (17.1) turned off and a comment on each saying why. It is never written over. rumdl reads the same file.
- **Running the program:** the core gains programs that a plugin adds, generalizing the Quarto case. While the Lint plugin is on, its command is allowed as `lint`, with its arguments and no frontmatter key. Its approval is kept for the command and its arguments, not for each note: this device asks once, showing the command line, and again only when the command or its arguments change (they live in `.ox/config.toml`, which a synced vault shares). `lint:terminal` asks the same way.
- **Not on Android:** no programs run there, so the commands are not offered.

### 17.3 Steps

1. **Try the linters on notes:** markdownlint-cli2 and rumdl on copies of notes with Obsidian's and Ox's syntax (tags, wikilinks, embeds, callouts, depth tags, fenced divs, tasks, maths). Settle the starting config and the output parsers on what they actually print, and time a run on one note and on a few thousand. 0.25 day.
2. **The core:** programs a plugin adds to Send to, the Lint plugin's among them, approved for the command rather than for each note. Unit tests. 0.5 day.
3. **The plugin:** `lint:note` and its diagnostics, the status count, next and previous, `lint:fix`, lint on save, the starting config. The parsers in a DOM-free `plugins/lint/model.ts`, with unit tests on recorded output. 1 day.
4. **The terminal:** `lint:terminal`, and links from `path:line:column` in the Terminal plugin. 0.5 day.
5. **Checks and documents:** end-to-end checks with a stand-in linter (a script that prints recorded output, as `ox test-kernel` stands in for Jupyter); a check in WebKitGTK; a guide page (`lint.md`), `commands.md`, help texts, the parity table and the README. 0.5 day.

About 2.75 days. Steps 1–3 alone give the quick check on the note, in about 1.75 days.

### 17.4 Decisions

Agreed by the user on 2026-12-11: every recommendation below.

| Question | Decision |
| --- | --- |
| Which linter to start with | markdownlint-cli2: the rules and config files most editors and CI already use, each rule documented. rumdl as a preset, for speed (one program, no Node). |
| Where the problems show | On the note as diagnostics (the quick check), and in a terminal for a folder or the vault, as asked. Not the terminal alone: there, a note's problems are a list to read rather than marks where they are. |
| When it runs | By command (a key bound in `.ox/keymap.toml`), with lint on save as an option, off to start with. |
| Asking first | Once per device for the linter's command and arguments, and again when they change; not for each note. The linter's own config can run code (a `.cjs` config, custom rules), and Ox does not look inside it, as Send to does not look inside a Lua filter. |
| A starting config | Written only on request (`lint:write-config`), never over one that exists. |
| Fixing | In the note's file, after saving it, through the reload Ox does for changes from outside (one undo). |
| Agents | Not now. An MCP tool giving a note's problems could follow, with `send_to`'s approvals. |
| Android | No for now: the phone runs no programs. markdownlint is also a JavaScript library that could run inside Ox on every platform, as you type, with the same config files; that would be a proposal of its own. |

### 17.5 Risks

- **Rules made for READMEs, not notes:** without the starting config, a first run reports many problems that are only Obsidian's syntax. Step 1 settles which rules to turn off, and the notice points to `lint:write-config` when there is no config.
- **The desktop app's `PATH`** may not hold the linter (npm's global folder, `~/.local/bin`): the command takes a full path, and the error says so, as Send to's does.
- **Config that runs code:** a `.markdownlint-cli2.cjs` and custom rules are JavaScript the linter runs, and a shared or synced vault brings them with it. The approval covers the command line only.
- **Line numbers** are the saved file's: problems found while the note is being edited are mapped through the edits made since that save, and a run whose file no longer matches the note (changed elsewhere meanwhile) is dropped.
- **Speed:** markdownlint-cli2 starts Node for each run, a fraction of a second: fine by command, a cost on every save. rumdl starts in milliseconds.

### 17.6 As built

- **Two programs, not one.** The linter is `lint`, and `lint-fix` with its fix arguments, so the fix's command line is shown and approved on its own, the first time, before it changes a file. `lint-fix` is not offered in Send to's list (`hidden`).
- **Table keys any program can use.** Running at the vault's root with the note's vault path (`at_root`), approval once for every note (`ask_once`, for the command and its arguments; a note's own options are still approved for that note) and being run by name only (`hidden`) are keys of `[plugins.sendto.programs.<name>]`, not special cases of the linter. markdownlint-cli2 takes its paths as globs, so its preset gives the note as `:path` and a folder as `folder/**/*.md` (`globs`, set by the preset only).
- **The terminal shares the approval.** `sendto.plan_folder` builds the command line for a folder or the vault, approved with the same key as a note's run; `lint:terminal` asks there when it is new.
- **The starting config is written by the core** (`linter.rs`), as the vault's file API refuses hidden files. Besides the rules 17.1 lists, it turns off MD034 (Obsidian links bare URLs), and changes MD024 to siblings only and MD025 to not count a frontmatter `title`, rather than turning them off.
- **Step 1 waited** until the linters were installed: the parsers were first written from markdownlint-cli2's documentation and formatter source and rumdl's documentation, and the end-to-end checks use a stand-in that prints markdownlint-cli2's lines.
- **Step 1, done on 2026-12-17** with markdownlint-cli2 0.24.2 (markdownlint 0.42.2) and rumdl 0.4.2, on invented notes holding Obsidian's, Ox's and Quarto's syntax (tags, wikilinks and embeds, callouts, tasks in both formats, maths, `%%comments%%`, comments with replies, depth tags in text and after table rows, fenced divs, a Quarto code cell, shortcodes, HTML, bare URLs, a daily note). What they reported, and what was settled:
  - **The rules the starting config turned off are right:** run with no config, each of them fires in both linters, and with the config neither reports them. rumdl reads `.markdownlint.jsonc`, and markdownlint-cli2 skips the rules only rumdl has.
  - **Five more turned off.** `MD028` (two callouts one after the other), `MD032` (a list straight after a line of text, and a comment's replies, which Ox writes with no blank line before them), `MD060` (the depth tag after a table row again; its fix moved the tag into a cell), rumdl's `MD057` (a Markdown link to a note by its name alone, which Obsidian finds in any folder) and rumdl's `MD071` (text straight after the frontmatter; its fix adds a line to nearly every note).
  - **rumdl runs with `--flavor quarto`.** Its standard flavour (and its Obsidian flavour) reports a Quarto code cell, ` ```{python} `, as a block with no language (`MD040`), and its fix makes it ` ```text {python} `, which no longer runs. Quarto's flavour reads the cell and changed nothing else on these notes. Changing the preset's arguments means rumdl is asked about once more.
  - **The parsers read what they print:** markdownlint-cli2 0.24 prints the severity (`error`) before the rule, and rumdl marks a fixable problem `[*]` and a fixed one `[fixed]`, as the parsers already allowed; their real lines are now unit tests.
  - **Through Ox,** with the new starting config written by `linter.write_config`: each linter's run reports only what it should (a heading repeated under one heading; rumdl's `MD059` on a link whose text is "link"), and each one's fix leaves the note byte for byte as it was.
  - **Time:** one note takes 0.2 s with markdownlint-cli2 (mostly Node starting) and 0.01 s with rumdl; 4,000 notes take 2.3 s and 0.08 s (0.12 s with its cache).
  - **A config written before** keeps its old rules, as Ox never writes over one; the guide says to add the new ones by hand or write it again.
- **Agents** can run `lint` through `send_to` by name, under the same approval; there is no tool of its own.
