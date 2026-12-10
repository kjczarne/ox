---
aliases:
  - Ox notebooks
tags:
  - ox
  - proposals
  - notebooks
created: 2026-11-28
updated: 2026-12-08
status: implemented
---

# Ox Notebooks: Runnable Reports and Jupyter Notebooks

Reports with Python in them, run inside Ox, with their outputs kept. Two forms share one model:

- **A paired note:** `Report.md` stays plain Markdown with ordinary code blocks, and its outputs live in `_Report.ipynb` beside it.
- **A standalone notebook:** an `.ipynb` file (made in Jupyter, VS Code or Ox) is a note in its own right, with wikilinks, tags, tasks and search.

The design below was agreed on 2026-11-28. Steps 1 (notebooks without running), 2 (kernels) and 3 (paired notes) are built; step 4 (ipywidgets) was built on 2026-12-01 as proposal 4 in [PROPOSALS.md](PROPOSALS.md); step 5 (export, embeds, options, converting) was built on 2026-12-08 as part of [proposal 13, Quarto](QUARTO.md). See [Progress](#7-progress). The plan is implemented: OX-115–121 in [the design document](DESIGN_DOC.md), with the widgets as OX-61–63.

## 1. Decisions

| Question | Decision |
| --- | --- |
| Which notes run | Opt-in per note, with `jupyter: <kernel>` in the frontmatter (as in Quarto). Plain notes never run: no run buttons, and Ctrl+Enter does nothing there. |
| Where outputs go | `_Report.ipynb`, next to `Report.md` (changed on 2026-12-08 by [proposal 13](QUARTO.md), so that Quarto's project renders skip it; it was `Report.ipynb`). |
| The sidecar in Ox | Listed in the file tree, greyed out, under its note. Read-only in Ox. |
| Standalone `.ipynb` | A first-class note, editable in Ox. |
| Editing a notebook | One document with cell dividers, in the normal editor (not one editor per cell). May be revisited. |
| Python environments | The user's job. Ox lists the installed Jupyter kernels, the user picks one, and the choice is saved in the note. No venv management. |
| Search in outputs | On by default. `search-outputs: false` in a note's frontmatter turns it off for that note, and `[plugins.notebook] search_outputs` sets the vault default. |
| Libraries to support first | Plotly, ipywidgets, pandas and NumPy. |

## 2. Today

- **A precedent:** Ox already makes a non-Markdown format a full note. `FileKind::Html` in `index.rs` indexes HTML notes, and `[[report]]` resolves to `report.html` when there is no `report.md`. Notebooks would be a third `FileKind`.
- **Pieces to reuse:**
  - the sandboxed frames that HTML blocks render in (scripts allowed, no same origin);
  - the renderer registry and live preview's block widgets;
  - the frame snapshots that export uses for plugin blocks (`plugins/export/snapshot.ts`);
  - process handling in `term.rs`;
  - the agent's ask-before-writing approvals;
  - `yamlw::set_property` for frontmatter edits.
- **Notes in Obsidian:**
  - Python code blocks are mostly snippets, which must not become runnable;
  - Obsidian's Execute Code plugin keeps no outputs and starts a fresh process per block.

## 3. Design

### 3.1 The notebook model (core)

A new `notebook.rs` reads and writes nbformat 4.

- **Lossless writing.**
  - Jupyter's own layout: one-space indent, sorted keys, `source` as a list of lines, a final newline. So Jupyter does not reformat a file Ox saved, and diffs stay small.
  - Cell `id`s (nbformat 4.5), metadata, attachments and outputs are kept, and so is every field Ox does not know (carried as `serde_json::Value`).
  - Check whether the `nbformat` crate preserves unknown fields; if not, use our own serde types.
- **The text view.** A notebook is edited and indexed as Markdown text:
  - Markdown cells as they are;
  - code cells as fenced blocks in the kernel's language, with `#|` cell options inside;
  - the first raw cell, when it holds YAML, as the frontmatter (Quarto's convention);
  - other raw cells as `raw` fences.

  Image data and other outputs are not part of the text.
- **The cell map.** Alongside the text: each cell's kind, `id` and line range.
  - Cell boundaries live in the map, not in the text: no marker lines.
  - The editor keeps the map up to date as you type, and sends it with the text on save.
  - New cells get new ids; outputs stay with their cell.
- **Line edits.** Many existing features edit lines of text:
  - toggling and editing tasks (`tasks.rs`);
  - updating links on rename;
  - search and replace;
  - setting a property.

  `notebook::edit_lines` gives them a notebook's text view and writes the result back through the cell map, so they work on notebooks unchanged.
- **The index.** `FileKind::Notebook`:
  - Links, embeds, tags, headings, block IDs and tasks come from Markdown cells only.
  - Search covers Markdown and code, and outputs unless switched off (3.7).
  - The title is the first `#` heading, else the file name.
- **Links.**
  - `[[Analysis]]` resolves to `Analysis.ipynb` when there is no `Analysis.md`. Completion inserts `[[Analysis.ipynb]]`, which also works in Obsidian.
  - `[[Analysis.ipynb#Results]]` names a heading in a Markdown cell.
  - `![[Analysis.ipynb#^fig-load]]` embeds the output of the cell labelled `fig-load` (`#| label: fig-load`) in any note. This is Quarto's `embed`, spelled as a block reference.

### 3.2 Paired notes and sidecars

- **Opting in.** `jupyter: reports`, naming a kernel.
  - Only blocks in the kernel's language run; `bash` blocks in a Python report stay text.
  - Quarto's long form and Jupytext's `jupyter:` mapping are read too.
- **Writing the sidecar.**
  - Ox writes it after each run (debounced), from the note's text: the Markdown between code blocks becomes Markdown cells.
  - Outputs are matched to blocks by label, then by source text, then by position.
  - An output whose code has changed is kept, shown dimmed and marked "code changed".
- **Metadata.**
  - `metadata.ox.paired: "Report.md"` and `metadata.ox.source_hash`;
  - Jupytext's `formats: ipynb,md`;
  - `kernelspec`.

  An `.ipynb` is a sidecar only when `ox.paired` names a note that exists and still has `jupyter:`.
- **In Ox.**
  - The sidecar is greyed out in the file tree, under its note, and clicking it opens the note.
  - Opened directly, it shows read-only, with a banner and a button to open the note.
  - It is left out of the switcher, graph, backlinks and tags, because its Markdown cells repeat the note.
  - Search hits in its outputs are reported as the note.
  - It moves with its note on rename and move, and goes to the trash with it.
- **Edge cases.**
  - **Unpair** makes the sidecar a standalone notebook.
  - Removing `jupyter:` from the note asks whether to keep the sidecar as a notebook or delete it.
  - A standalone `Report.ipynb` that is already there is never overwritten: Ox asks first.
- **Edited elsewhere.** A sidecar changed outside Ox (its `source_hash` no longer matches) is not overwritten silently. Ox warns, and offers to keep the other version as a standalone copy.
- **Converting.** Commands turn a notebook into a note plus sidecar, and the reverse.

### 3.3 Kernels

- **Finding kernels.**
  - Ox looks for kernelspecs where Jupyter does: `$JUPYTER_PATH`, `$JUPYTER_DATA_DIR`, `~/.local/share/jupyter`, `/usr/local/share/jupyter`, `/usr/share/jupyter`, and `~/Library/Jupyter` on macOS.
  - `[plugins.notebook] kernel_dirs` adds more.
  - The user registers environments themselves, such as `python -m ipykernel install --user --name reports`.
- **Choosing.**
  - A kernel picker (command and status bar).
  - The choice is saved in the note (`jupyter: reports`) or in a notebook's `metadata.kernelspec`.
  - A kernel that is not installed shows as missing, with the picker.
- **The protocol.** The `jupyter-protocol` and `jupyter-zmq-client` crates (nteract's successors to `runtimelib`), over the pure-Rust `zeromq`. That means no C library for the desktop sysroot build. A spike on day 1 checks their state and license.
- **Lifecycle.**
  - A kernel starts on the first run, never when a note opens.
  - There is one per notebook, working in the notebook's folder.
  - It stops when the notebook's last tab closes, or after an idle timeout.
  - Interrupt follows the kernelspec's `interrupt_mode`. Restart, and restart and run all, are commands.
  - A kernel that dies shows a notice.
  - Connection files and process IDs go in `.ox/kernels/`, so kernels left over from a crash are stopped on the next start.
- **Running.**
  - Cells queue and run in order, and the queue shows.
  - Outputs stream to the UI as events, as the agent's answers do.
- **Commands.**
  - run cell (Ctrl+Enter);
  - run and move to the next cell (Shift+Enter, only inside a runnable cell);
  - run all, run above, run below;
  - interrupt, restart, restart and run all;
  - clear outputs, choose kernel.
- **Safety.** Code runs only when the user asks. When the agent or an MCP client wants to run a cell, it asks first, as for a write.

### 3.4 Outputs in the editor

- **Where.**
  - Output areas sit under each code cell in live preview and reading view.
  - Source mode shows the plain text only.
  - Standalone notebooks also show cell dividers, with a menu: split here, merge with the next, make raw.
- **The cell's bar:** ▶ run, the run number `[3]`, queued or running, the time taken, "code changed", and clear.
- **Which representation shows:** a widget view, then Plotly JSON, then HTML, then SVG, then PNG or JPEG, then Markdown, then LaTeX, then plain text.
- **By library.**
  - **pandas:** a DataFrame's HTML (`<table class="dataframe">`) is reduced to table elements and shown inline, styled like Ox's tables. A `Styler` and other HTML goes in a sandboxed frame.
  - **NumPy and other text:** long outputs fold after a set number of lines, with "show all".
  - **Plotly:** `application/vnd.plotly.v1+json` is drawn by a bundled plotly.js in a sandboxed frame, following the light or dark theme. It loads only when a notebook needs it, and works offline.
  - **Printed text and errors:** stdout and stderr in order, with ANSI colours. `\r` progress bars update in place. Errors show their traceback.

### 3.5 ipywidgets

Built on 2026-12-01 as proposal 4 in [PROPOSALS.md](PROPOSALS.md#4-ipywidgets-in-notebooks), which records what was built and how it differs from what follows.


- **The channel.** Widgets need Jupyter's comm messages: the core relays them between the kernel and the UI.
- **The widget manager.** `@jupyter-widgets/html-manager`, one per notebook, so that linked widgets in different outputs stay in step.
  - It would run in Ox's page, as JupyterLab's does.
  - Only bundled widget packages load: the standard controls, Output, and Plotly's `FigureWidget`. Widgets from other packages show as unsupported, because their code would run with Ox's access.
  - The HTML widgets' content is sanitised.
  - The alternative, a sandboxed frame per output, keeps code out of Ox's page but makes keeping several views in step harder. Decide this in a spike.
- **Saved state.** Widget state is saved in the notebook (`metadata.widgets`, `application/vnd.jupyter.widget-state+json`). Widgets then show without a running kernel, and in HTML export, as nbconvert does.

### 3.6 Export

- **HTML:** outputs, with Plotly charts live (plotly.js embedded once) and widgets from their saved state.
- **PDF:** static outputs. Plotly charts and widgets are snapshotted through the frame snapshots export already uses, so the environment needs no `kaleido`.
- **GFM and CommonMark:** text outputs as code blocks; images as files beside the export.
- **Cell options:** `#| echo: false`, `#| output: false` and `#| include: false` hide a cell's code, its output, or both.
- **Notebooks:** exporting to `.ipynb` is the sidecar. `quarto render Report.ipynb` makes a report from the saved outputs without running anything again.

### 3.7 Search

- **What's indexed:** text outputs (plain text, printed text, Markdown, errors, and the text of HTML), unless `search-outputs: false` or the vault default turns it off.
- **Size:** each output is capped (for example 20 KB) to keep the index small.
- **Results:** hits in outputs carry an "output" label.

## 4. Steps

1. **Notebooks without running.**
   - `notebook.rs`: read and write, the text view and cell map, `edit_lines`.
   - Indexing and links, and edits through the existing features.
   - Opening and editing `.ipynb` in Ox, with dividers and saved outputs drawn (pandas tables, Plotly, images, text).
   - Tests on notebooks saved by Jupyter, VS Code and Colab.
   - About a week. A notebook made elsewhere becomes useful in the vault at this point.
2. **Kernels.**
   - Day 1 is the spike on the crates.
   - Then discovery and the picker, running, the queue, interrupt and restart, streamed outputs and the status bar.
   - A small fake kernel (a Rust test binary on `zeromq`) for tests that need no Python, plus a test with ipykernel that runs only where it is installed.
   - About a week.
3. **Paired notes.**
   - Opting in, writing and reading the sidecar, matching outputs and "code changed".
   - The greyed-out read-only sidecar, moving with its note, Unpair, and the edge cases in 3.2.
   - 3–4 days.
4. **ipywidgets.** Shelved on 2026-11-28 as proposal 4 in [PROPOSALS.md](PROPOSALS.md#4-ipywidgets-in-notebooks); built 2026-12-01 (OX-61–63). Exporting widgets (from their saved state) goes with step 5.
5. **Export, embeds and options.** Export with outputs, embedding outputs by label, `#|` options, and the converting commands. 3–4 days. Built 2026-12-08 with proposal 13.

## 5. Small details to settle while building

- Whether `![[Analysis.ipynb#^label]]` shows the output only (proposed) or the code too.
- plotly.js in exported HTML: embedded (proposed: works offline, adds about 3.5 MB) or from a CDN.
- The idle timeout before a kernel stops, and whether it is a setting.
- How long a text output is before it folds.

## 6. Risks

- **Round-tripping.** Notebooks from different tools (Jupyter, VS Code, Colab, nbconvert) vary in their metadata and in how they write `source`. Build a corpus of real files early and require byte-identical round trips.
- **Kernel processes.** Kernels must not outlive Ox, including after a crash. Hence the connection files in `.ox/kernels/`.
- **ipywidgets.**
  - Security: widget code in Ox's page.
  - Several views staying in step.
  - Saved state must match what the kernel had.
- **Size and speed.**
  - Notebooks with megabytes of images must stay out of the text view and the index.
  - plotly.js must load in its own chunk, not in Ox's main bundle.
- **The desktop build.** Confirm that the protocol crates bring no system libraries.

## 7. Progress

**Step 1, notebooks without running: done** (2026-11-28, branch `notebooks`).

- **Core:** `crates/ox-core/src/notebook.rs`, with fixtures in `crates/ox-core/testdata/notebooks/` (one laid out as Jupyter writes, one as Colab does). Both round-trip byte for byte, through the text view and without it.
- **UI:**
  - `ui/src/editor/cells.ts`: the cell map and the cell edits; no DOM, unit tested.
  - `ui/src/editor/notebook.ts`: dividers and outputs.
  - `ui/src/render/outputs.ts`, `outputdata.ts` and `ansi.ts`: drawing outputs.
  - The Notebooks plugin (`ui/src/plugins/notebook/`): commands and settings.
- **Docs:** the guide page is `docs/src/notebooks.md`.
- **Checked** in headless Chrome by the e2e tests, and in WebKitGTK (the desktop app) by hand.

What turned out differently from the design:

- **No `edit_lines`.**
  - `Vault::read` returns a notebook's text view, and `Vault::write` turns a text view back into the notebook (`write_cells` takes the editor's cell map when there is one).
  - Without a map, the current map is carried over by a line diff.
  - So task edits, search and replace, property edits and the rest work on notebooks unchanged. Rename and backlinks read files directly; they go through `notebook::note_text`.
- **The file's own key order.** The JSON is kept as an order-preserving value (`notebook::J`) rather than `serde_json::Value`, whose map would sort the keys of files that are not sorted (Colab's).
- **Typing a fence does not make a code cell.** A code block typed inside a Markdown cell stays Markdown. Splitting such blocks out would change existing notebooks whose Markdown cells hold code examples. New cells come from the commands and the divider's menu instead.
- **Making a code cell Markdown removes its fence**, keeping the code as text, as Jupyter does.
- **New notebooks from Markdown.** A new `.ipynb` created with Markdown content (`Notebook::from_markdown`) gets a code cell for each Python block. Step 5's convert command can use this.
- **Plotly runs in Ox's page**, not in a frame. A figure is data, not code, and plotly.js (4.2.0, pinned) loads in its own chunk the first time a chart shows.
- **pandas tables** are rebuilt from table elements only (`colspan` and `rowspan` kept, everything else dropped). Any other HTML goes in a sandboxed frame.
- **Search settings.** The full-text index (which only ranks results) holds outputs unless the notebook's frontmatter says not to. The vault-wide `search_outputs` setting applies when results are matched, so changing it needs no reindex.
- **ipywidgets** show a short note until step 4.

**Step 2, kernels: done** (2026-11-28, branch `notebooks`).

- **Core:** `crates/ox-core/src/kernel.rs`, using `jupyter-zmq-client` 3.0.1 and `jupyter-protocol` 2.0.4 (BSD-3-Clause; ZeroMQ in Rust, `ring` for the message signatures, no system libraries).
- **RPC:** `kernel.list`, `kernel.select`, `kernel.run`, `kernel.status`, `kernel.interrupt`, `kernel.restart`, `kernel.shutdown` and `kernel.clear`. Progress goes out as `kernel` events.
- **UI:**
  - the toolbar above a notebook (`showPanel`);
  - ▶ and the run state on each code cell's divider;
  - Ctrl+Enter and Shift+Enter;
  - the run commands in the Notebooks plugin;
  - live outputs in `NotebookModel.applyKernel`.
- **Tests:**
  - a stand-in kernel: the core tests start their own test binary as the kernel (`fake_kernel_process`), and the e2e tests start a hidden `ox test-kernel` command. Both use jupyter-zmq-client's test kernel.
  - `real_kernel`, an ignored test, runs ipykernel with pandas, matplotlib and plotly. It covers carriage returns, stderr, `clear_output` and errors, plus an interrupt. It passed against ipykernel in a scratch venv; Plotly also needs Python's `nbformat` package.
- **Checked by hand** in headless Chrome against a real kernel: Run all, the table, the matplotlib figure and the Plotly chart.

What turned out differently from the design, or was settled while building:

- **Where outputs are written.** The core writes a cell's outputs into the notebook when the cell finishes (`Vault::update_notebook`); the editor reloads it like any change on disk. While a cell runs, its outputs reach the editor through events, sent at most every 120 ms.
- **Saved before running.** Running saves the notebook first, and the kernel runs the code as saved. So cells are named by their keys, and a new cell has a key before it runs.
- **Run keys.** Ctrl+Enter and Shift+Enter are keys of the notebook editor, not global hotkeys, so they shadow nothing elsewhere. The commands exist to bind other keys.
- **Text as Jupyter shows it.** Printed text is settled as JupyterLab settles it: a carriage return starts the line again. Consecutive prints to one stream are one output.
- **Kernel processes.**
  - Each kernel runs in its own process group. An interrupt sends SIGINT to the group, as Jupyter does, or an `interrupt_request` for kernels that ask for messages.
  - On Linux, a kernel gets a parent-death signal, so it stops however Ox ends.
  - `ox serve` stops its kernels on Ctrl+C and on SIGTERM.
  - `.ox/kernels/kernel-<ox pid>-<n>.{json,pid}` let a kernel whose Ox is gone be stopped when the vault next opens. Only a process whose command line names its connection file is stopped.
- **Not done yet:**
  - an idle timeout (kernels stop with the notebook's last tab);
  - input (`input()` fails, `allow_stdin` is off);
  - the agent or MCP running cells;
  - closing the desktop app also relies on the parent-death signal on Linux; it has no shutdown hook of its own yet.

**Step 3, paired notes: done** (2026-11-28, branch `notebooks`).

- **Core:**
  - In `notebook.rs`: `md_cells` (the note as cells, which `from_markdown` now uses), `match_texts`, `Notebook::sync_from_md`, `paired_payload`, `paired_search_text`, the digest (`seal`, `tampered`), `set_ran` and `unpair`.
  - In the vault: `paired_payload`, `sync_sidecar`, `put_notebook`, `Error::Ask`, and renames and trash that take the sidecar along.
  - RPC: `kernel.run` with `blocks`, `on_existing` and `on_changed`; `kernel.select` on a note; `notebook.sync`; `notebook.unpair`. `vault.files` gives each sidecar a `paired_with`.
- **UI:**
  - a paired note's cells are worked out from its text (`codeBlocks` and `deriveCells` in `cells.ts`), with keys that follow the blocks through edits;
  - "code changed", from the `fnv` of the block against the sidecar's `ox.ran`;
  - the sidecar greyed in the file tree, with its own menu, and read-only with a banner when opened;
  - prompts for an existing notebook in the sidecar's place, for a sidecar edited elsewhere, and for `jupyter:` being removed.
- **Tests:**
  - core: matching, sync, payload and search, plus the whole flow with the stand-in kernel (sidecar created, hidden, matched after an edit, renamed, the edited-elsewhere copy, a notebook in the way, unpairing, trash);
  - UI unit: the scanner and the hash match the core's;
  - e2e: running a paired note, "code changed", and taking `jupyter:` out;
  - checked by hand against a real kernel (pandas and Plotly) in headless Chrome.

What turned out differently from the design, or was settled while building:

- **No Jupytext `formats` key.** The sidecar does not get Jupytext's `formats: ipynb,md`. With Jupytext installed, Jupyter would then pair the files itself and rewrite the note with a header of its own. `metadata.ox.paired` is what marks a sidecar.
- **"Code changed" uses a hash.** It comes from a hash of the code that produced a cell's outputs (`ox.ran` in the cell's metadata) compared with the block's code. So the sidecar can be brought up to date with the note without losing track of which outputs are out of date.
- **"Edited elsewhere" uses a digest of the cells.** `metadata.ox.digest` is the digest of the cells' JSON, not a hash of the whole file.
- **When the sidecar is synced.** Ox brings it up to date when cells run and when the note's last tab closes, not on every save, so typing in the note does not rewrite it.
- **Sidecars are indexed without links, tags or tasks**, even when their note is gone. Unpairing makes a sidecar a full notebook again.
- **Running a paired note goes by block position.** The core matches blocks to the sidecar's cells and sends back the keys.
- **Cell-structure commands don't apply to a note.** Split, merge and changing a cell's kind do nothing in a note, whose cells are its code blocks. Inserting a code cell adds a Python block.
- **The converting commands** (notebook to note plus sidecar, and back) are still to come, in step 5.

**Step 4, ipywidgets: done** (2026-12-01, branch `notebooks`), as proposal 4 in [PROPOSALS.md](PROPOSALS.md#4-ipywidgets-in-notebooks), where the details are. Widgets in exports come with step 5.

**Step 5, export, embeds, options and converting: done** (2026-12-08, branch `quarto`), with [proposal 13](QUARTO.md). OX-119–121.

- **Core:**
  - `export/outputs.rs`: a cell's outputs as one raw HTML block or as Markdown, and `save_images`, which writes a Markdown export's images beside it;
  - in `export.rs`, `Conv::code_cell` (outputs after each cell of a note that runs, options applied) and `Conv::cell_embed` (embeds by label, in `![[…#^label]]` and `{{< embed >}}`);
  - in the vault, `outputs_notebook`, `code_outputs`, `notebook_to_note` and `note_to_notebook`; in `notebook.rs`, `labelled_cell`, `code_outputs`, `matched_outputs` and `with_jupyter`;
  - RPC: `notebook.cell`, `notebook.to_note`, `notebook.to_notebook`.
- **UI:** label embeds in live preview (`EmbedWidget` asks `notebook.cell` and draws with `renderOutputs`); the export snapshot draws Plotly outputs; notebooks can be exported; `notebook:to-note` and `notebook:to-notebook`.
- **Tests:** core `outputs_and_cell_options_in_exports`, `notebooks_and_notes_convert_with_their_outputs`, `a_converted_notebook_names_its_kernel`; e2e "Quarto notebooks: a .qmd runs…" and "a notebook exports with its outputs, and converts…".

What turned out differently from the design, or was settled while building:

- **Embeds show the outputs only** (section 5's question), as Quarto's `embed` does; `{{< embed … echo=true >}}` adds the code.
- **Plotly in exports is a picture, not a live chart.** The editor draws the chart off screen and the export keeps the drawing, as it does for other drawn blocks, so no plotly.js (3.5 MB) goes into the file. An export made outside the app (`ox export`) uses the notebook's saved picture of the chart if it has one, else a line saying it is a chart.
- **HTML outputs keep no scripts**, in HTML or Markdown exports, so what needs them (Altair, Bokeh) shows only what it draws without them. Widgets export as their text.
- **Outputs are matched to blocks as the editor matches them** (label, text, place), from the note and its sidecar on disk, so a block edited since it ran keeps its outputs in the export.
- **Options apply only to notes that run** (notebooks and notes with a kernel). In other notes a braced cell's `#|` lines are hidden in HTML exports and nothing else changes.
- **Converting is a move with new content** (`Vault::move_file`): the file arrives under its new name already converted, so links to it follow through the rename machinery (`[[Analysis.ipynb]]` becomes `[[Analysis]]`) and nothing ever reads notebook JSON in a `.md` file. Links inside the converted file itself are left as written. The converted note is `.md` (the paired-note format), with `jupyter:` naming the notebook's kernel.
- **Fixed on the way:** an open note that becomes a notebook (or stops being one, or a notebook that becomes a note that runs) through a change on disk now gets its notebook model and views rebuilt (`Doc.applyDisk`). Before, a note given `jupyter:` on another device showed no cells until it was reopened. The Android emulator's slower timing showed it after a conversion.

