---
aliases:
  - 3DMD support
tags:
  - ox
  - proposals
  - 3dmd
created: 2026-11-27
updated: 2026-12-22
status: implemented
---

# P3. 3DMD support

**Status: implemented** on 2026-11-28, and added to [the design document](../DESIGN_DOC.md) as OX-47–51.

- **Decisions,** taken from the recommendations below:
  - depth is per tab only;
  - `.3dmd` files are notes;
  - coherence is left to the author, plus the repair command.
- **Different from the plan:**
  - The editor hides deeper content behind "⋯ N lines deeper" markers, rather than dimming it as the Obsidian plugin does.
  - `depth:set` has Alt+D as its default key, as the user had it in Obsidian.
  - Two places where the reference implementation departs from the spec follow the spec: a tag inside a span, and inline tags inside a tagged block. These should be fixed in the reference too.
  - The golden tests use 22 inputs (both examples, the spec's examples, the tests' inputs and edge cases) rendered by the reference at depths 1–6.

## 3.1 Today

[3DMD](https://github.com/kjczarne/3dmd) (spec v0.1, `docs/SPEC.md`) adds a depth axis to Markdown:

- **Block tags:** `{d2}` or `{depth=2}` on a line of their own tag the next block.
- **Span markers:** `{sd2}` … `{e}` (or `{start depth=2}` … `{end}`) tag a run of blocks, or a stretch of text when written inline.
- **Inline tags:** a trailing `{d3}` tags the text before it.
- **Rendering at depth N:** keeps untagged content and everything at depth N or less, and drops the tags.
- **Code:** fenced code is exempt.

The repository has a Python parser and renderer (`src/threedmd/`), a CLI, a Pandoc Lua filter, tests, two examples and an Obsidian plugin (`obsidian-plugin/src/main.ts`, about 700 lines). The Obsidian plugin is a CodeMirror 6 view plugin: line and mark decorations hide content deeper than the chosen depth.

Ox shows the tags as text. Plugins cannot add editor behaviour yet: a plugin context can register code-block renderers, commands, views and sidebar panels (`ui/src/plugins.ts`), not CodeMirror extensions.

## 3.2 Proposal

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

## 3.3 Steps

1. `registerEditorExtension` in the plugin context, with a test that switching a plugin off removes its extension.
2. The 3DMD plugin: port the view plugin, add the depth control and commands, handle hidden text near the cursor.
3. `depth.rs` with golden tests; the export option; `read_note`'s `depth`; search snippets.
4. `.3dmd` as Markdown; the coherence-repair command; the guide page.

Steps 1–2 take about 2 days, steps 3–4 about 2 days, plus half a day for tests against the Python suite.

## 3.4 Decisions

- Depth per tab only (recommended to start), or also a per-note default (a frontmatter key such as `depth: 2`) and a vault-wide default.
- Whether `.3dmd` files count as notes (recommended: yes, as the spec treats both extensions the same).
- Whether Ox should check coherence (for example, warn about a link in a shallow block to content only present at a deeper level), or leave coherence to the author and the repair command, as the spec does.

## 3.5 Risks

- Hiding text interacts with Ox's own live preview: folding, embeds and HTML-block widgets, and showing source near the cursor. Hidden ranges must use the same decoration rules so the editor never hides the line being edited.
- The spec is at v0.1; keep the Rust renderer's tests tied to the reference implementation's outputs so the two stay in step as the spec changes.
