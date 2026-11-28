---
aliases:
  - Ox proposals after M4
tags:
  - ox
  - proposals
created: 2026-11-27
updated: 2026-11-28
status: proposed
---

# Ox Proposals: Templates, Citations, 3DMD

Three features proposed after M4 and the first round of UI changes, kept here to pick up later. None is built yet. Each section says what exists today, what to build, the decisions still open, the effort, and the risks. Requirement IDs are not assigned yet; they would follow OX-46 in [the design document](DESIGN_DOC.md).

| # | Proposal | Effort | Open decisions |
| --- | --- | --- | --- |
| 1 | A stronger template engine (MiniJinja) | 1–2 days | How a template opts in; which Ox functions to offer |
| 2 | Citations and Zotero | about a week | Default citation style; Zotero live features or file only |
| 3 | 3DMD (depth-tagged Markdown) | 3–5 days | Depth per tab or per note; `.3dmd` files as notes |

A fourth, runnable notebooks (paired `.md` + `.ipynb` reports and `.ipynb` files as notes), is agreed and planned in its own file: [NOTEBOOKS.md](NOTEBOOKS.md).

## 1. A stronger template engine

### 1.1 Today

The core expands Obsidian-style placeholders with regular expressions (`crates/ox-core/src/template.rs`): `{{title}}`, `{{date}}` and `{{time}}` with Moment.js formats and date arithmetic (`{{date+1d:YYYY-MM-DD}}`), `{{yesterday}}`, `{{tomorrow}}`, `{{folder}}`, `{{path}}` and `{{filename}}`. The Templates plugin (`ui/src/plugins/templates/`) fills in the interactive ones, `{{prompt:Question|default}}`, `{{selection}}`, `{{clipboard}}` and `{{cursor}}`, and applies folder templates. Unknown placeholders are left as they are, which matters: a literature-note template for Obsidian's Citations plugin uses `{{authorString}}`, `{{year}}`, `{{DOI}}` and `{{zoteroSelectURI}}`, which that plugin fills, not core templates.

There are no conditions, loops, includes or lookups into the vault.

### 1.2 Proposal

Add [MiniJinja](https://github.com/mitsuhiko/minijinja) (Jinja2 syntax, Rust) to the core, as an opt-in engine for templates that need more than placeholders.

- **Syntax:** `{% if %}`, `{% for %}`, filters (`| upper`, `| default("…")`), `{% include "Header" %}` to reuse a template, macros. Templates still render to plain Markdown.
- **Sandbox:** MiniJinja can reach nothing outside what Ox passes in. Templates load only from the templates folder and `.ox/templates/`, through a custom loader.
- **In the core:** daily notes created by the core, the command line and agents render templates the same way the editor does.
- **Opting in:** a template turns the engine on with a frontmatter key, `ox-template: jinja`, which is removed from the output. Templates without it keep today's behaviour, so templates written for other plugins (the literature note template) are untouched. Rejected alternative: always running MiniJinja, because it turns unknown `{{placeholders}}` into errors or empty text.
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
## Work Log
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

  Decide whether the last one matters enough to keep JavaScript templates (for example, by running them in the sandboxed frame that `query` view scripts already use).

### 1.5 Risks

- Error messages: a mistake in a Jinja template should name the template and line in a notice, not produce a half-written note. Render fully before creating the file.
- Vault lookups in a template that runs on every new daily note must stay fast; the index makes them cheap, but `query()` over the whole vault should be measured.

## 2. Citations and Zotero

### 2.1 Today


- Zotero with Better BibTeX exports a BibLaTeX file (`.bib`) that Obsidian's Citations plugin reads.

Ox shows `[@key]` as plain text. Nothing links a citation to its literature note or to Zotero, and exports keep `[@key]` as written.

### 2.2 Proposal

Keep Zotero and Better BibTeX; keep Pandoc's citation syntax. Ox reads the library and makes citations first-class. No migration needed. A plain `.bib` file with PDFs in a folder would also work with the same design, should Zotero ever go.

**Library.** The core reads the Better BibTeX export, set in `.ox/config.toml` and taken from the Citations plugin's settings the first time:

```toml
[citations]
library = "~/Zotero/My Library.bib"   # BibLaTeX, BibTeX or CSL JSON
notes_folder = "Literature"
note_name = "@{{citekey}}"
note_template = "Templates/Literature"
style = "apa"                         # a CSL style name or a .csl file
```

Better BibTeX rewrites the file when the library changes; Ox watches it and re-reads it. Zotero need not be running. Parsing: [hayagriva](https://github.com/typst/hayagriva) (Typst's bibliography crate) reads BibLaTeX and renders CSL styles. Check that its BibLaTeX import covers the vault's export before committing to it; the `biblatex` crate is the fallback for parsing.

**In the editor:**

- Typing `[@` suggests references, matching author, title, year and key, and inserts `[@key]`. Multiple keys and locators follow Pandoc: `[@smith2020, p. 12; @doe2021]`.
- Live preview shows a citation as "(Smith 2020)" (in the chosen style's short form), with the full reference, the abstract and links (DOI, Zotero, the literature note) on hover.
- Clicking a citation opens `Literature/@key`; Ctrl+click opens the item in Zotero (`zotero://select/items/@key`).
- A citation whose key is not in the library is underlined as a problem, like a schema problem.

**Literature notes.** "Open literature note" (`citations:open-note`) opens `Literature/@key`, creating it from the literature note template with the same variables the Citations plugin fills (`{{citekey}}`, `{{title}}`, `{{authorString}}`, `{{year}}`, `{{DOI}}`, `{{abstract}}`, `{{zoteroSelectURI}}`, `{{URL}}`…), so existing notes and the template keep working.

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
