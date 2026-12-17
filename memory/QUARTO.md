---
aliases:
  - Ox and Quarto
tags:
  - ox
  - proposals
  - quarto
created: 2026-12-08
updated: 2026-12-17
status: implemented
---

# Ox and Quarto: `.qmd` Notes, Quarto Syntax in Markdown, Rendering and Running

Proposal 13. [Quarto](https://quarto.org) documents are Pandoc Markdown with executable code cells, cross-references, callouts and shortcodes, written in `.qmd` files and rendered by the `quarto` program. This proposal makes Ox a good editor of them:

- `.qmd` files are notes;
- Quarto's syntax is part of Ox's Markdown, in `.md` notes too;
- a Quarto plugin renders and previews them with the `quarto` program;
- their code cells run on Jupyter kernels, as paired notes do now.

Rendering stays Quarto's job.

Agreed and built on 2026-12-08, on branch `quarto`: OX-122–127 in [the design document](DESIGN_DOC.md), with [NOTEBOOKS.md](NOTEBOOKS.md)'s step 5 as OX-119–121.

## 1. Decisions

| Question | Decision |
| --- | --- |
| Links to `.qmd` notes | `[[Report.qmd]]` and a bare `[[Report]]` both resolve, as for `.html`, `.ipynb` and `.3dmd`. Link completion writes the extension. |
| Quarto syntax in `.md` notes | Yes. Ox's Markdown is the largest useful superset: whatever Quarto and Pandoc syntax does not conflict with existing syntax works in every Markdown note. Anything more sophisticated (HTML widgets, visualisations) is a file of its own, embedded, as it is today. |
| Where outputs of a `.qmd` go | `_Report.ipynb`, beside `Report.qmd`. Quarto skips files starting with `_` when it renders a project, and `quarto render _Report.ipynb` still makes the report from the saved outputs. |
| Paired `.md` notes | The same: `Report.md`'s outputs move from `Report.ipynb` to `_Report.ipynb`, so Ox's notebooks look the way people who know Quarto expect. Existing sidecars are renamed when their note is next opened. |
| How rendering is allowed | Through Send to's allow-list and approvals. Turning the Quarto plugin on allows `quarto`. The first render of a command line asks, as Send to does. |
| Obsidian | Full compatibility with Obsidian is not a constraint. Obsidian does not show Quarto's syntax or edit `.qmd` files, which is acceptable. AGENTS.md's principle is reworded accordingly: Markdown first, and a superset of it. |
| Scope | All of it: steps 1–4 below, including [NOTEBOOKS.md](NOTEBOOKS.md) step 5 (export with outputs, embeds by label, `#\|` options). |

**Design choices** (recommended in the plan and part of what was agreed):

- **Syntax goes in the core; the Quarto program goes in a plugin.**
  - **The core** (parse, index, export and the core editor) handles what changes a file's meaning: its kind, its links and headings, its citations and cross-references, and what export writes. The CLI, MCP, export and Android share the core.
  - **The Quarto plugin** handles what needs the `quarto` program or a Quarto project: render, preview, `_variables.yml`, tabsets.
  - **The plugin API cannot declare a note type,** so `.qmd` as a note can only come from the core.
- **The plugin system gains two hooks:**
  - `registerDivRenderer(class, …)` draws `::: {.class}` blocks;
  - `registerShortcode(name, …)` draws `{{< name … >}}`.

  These sit beside `registerRenderer(lang, …)`, which draws code fences.
- **Which notes run:**
  - **`.md` notes run only with `jupyter:` in their frontmatter,** as they do now. The many plain `python` fences in a vault must never become runnable.
  - **`.qmd` notes follow Quarto's rule:** `jupyter:`, else `engine: jupyter`, else the language of the first braced cell (```` ```{python} ````).
- **`quarto preview` opens in the default browser.** A preview in an Ox tab can come later, if the content security policy allows a frame on `localhost`.

## 2. Today

**In Ox:**

- **A `.qmd` file is `FileKind::Other`** (`crates/ox-core/src/index.rs`). It is not indexed, gets no live preview or highlighting, and Send to refuses it. `.3dmd` became a Markdown kind with a five-line change; about 40 call sites follow `FileKind`. The rest checks `.md` by name: about 12 places in the core that matter, about 15 in the UI that change behaviour, and about 25 that only strip `.md` for display.
- **Already shared with Quarto:**
  - **Citations:** Pandoc `[@key]` citations, with CSL styles (`cite.rs`, `library.rs`).
  - **Code cells:** `jupyter:` in the frontmatter, and ```` ```{python} ```` cells in paired notes (`notebook.rs`, `runs_in`).
  - **Cell options:** `#| label:`, used to match cells to their outputs.
  - **Rendering pieces:** KaTeX maths, footnotes and Mermaid. The HTML export writes callouts with Quarto's class names (`callout-note`…).
  - **`quarto render`,** through a Send to program table (`args = ["render"]`).
- **What nothing understands yet:**
  - fenced divs (`:::`) and attribute blocks (`{#id .class}`, which stays in heading text);
  - braced code fences: ```` ```{mermaid} ```` gets no renderer, and `{python}` no highlighting;
  - cross-references (`@fig-x`). In brackets, `[@fig-x]` is read as an unknown citation;
  - shortcodes (`{{< include >}}`);
  - the `#|` options other than `label`.
- **Bugs found while surveying,** affecting `.3dmd`, `.html` and `.ipynb`:
  - renaming a file misses bare `[[X]]` links to it (`links.rs`, `could_target`);
  - the editor marks such links as unresolved;
  - comments don't work in `.3dmd`.

**Markdown habits Ox must keep working** (Quarto's own syntax is rare in Obsidian vaults):

- Obsidian callouts;
- plain `mermaid` fences;
- `$$` maths;
- plain code fences (`python`), never braced;
- papers linked as `[[@citekey]]`;
- Pandoc's fenced divs (`::: {.cols}`) in slide decks.

## 3. Design

### 3.1 `.qmd` as a note (core)

- **One list of Markdown extensions,** in the core (`index.rs`: `MARKDOWN_EXTS`, `is_markdown_path`, `note_stem`) and in the UI (`ui/src/notekind.ts`). `FileKind::from_path`, the UI's `docKind` and `fileKindOf`, and every place that checked `.md` by name use it.
- **Links:**
  - `link_name` keeps stripping only `.md`, so a `.qmd` note's link name keeps its extension (`Report.qmd`);
  - the bare-link fallback tries `3dmd`, `qmd`, `html` and `ipynb`;
  - renaming rewrites bare links to all of them, and the editor no longer marks them unresolved.
- **The file tree** shows a `.qmd` by its stem, with a "qmd" badge.

### 3.2 Quarto and Pandoc syntax in every Markdown note (core)

| Syntax | Index and links | Editor (live preview) | Export |
| --- | --- | --- | --- |
| Braced fences, ```` ```{python echo=false} ```` | `fence_lang()` gives `python` | Highlighting and renderers use it: ```` ```{mermaid} ```` draws | Mermaid drawn as for ```` ```mermaid ```` |
| Attribute blocks, `## Results {#sec-results .unnumbered}` | Cut from the heading text; the `#id` is an anchor | Dimmed away from the cursor | Heading ids and classes in HTML |
| Fenced divs, `::: {.class #id}` … `:::` | Contents indexed as usual | A thin bar with the classes; plugins draw their own classes | `<div>` in HTML; kept as written in Markdown |
| Quarto callouts, `::: {.callout-note title="…" collapse="true"}` | — | Drawn as Ox's callouts | Through Ox's callout path, for every format |
| Cross-reference labels: `{#fig-x}` on images and divs, `{#tbl-x}`, `$$ … $$ {#eq-x}`, `{#sec-x}`, `#\| label:` with `#\| fig-cap:` | `ParsedNote.labels`: id, kind, caption, number in the note | — | Anchors |
| Cross-references, `@fig-x` and `[@fig-x]` | Not citations: Quarto's prefixes (`fig`, `tbl`, `sec`, `eq`, `lst`, `thm`, `lem`, `cor`, `prp`, `cnj`, `def`, `exm`, `exr`, `sol`, `rem`, `alg`) mark a cross-reference | A chip ("Figure 2"), the caption on hover, a click jumps; `@fig-` completes from the note's labels | "Figure 2", linked, in HTML; kept as written in Markdown |
| `{{< include part.qmd >}}` | A link, relative to the note (`/` is the project root); backlinks and renames cover it | An embed | The file copied in |
| `{{< embed nb.ipynb#label >}}` | A link | The cell's output, as `![[nb.ipynb#^label]]` | The output |
| `{{< video url >}}`, `{{< meta key >}}` | — | A video; the frontmatter value | Kept as written in Markdown |

**Attribute blocks:**
- only `{#…}`, `{.…}` and `key=value` forms count, and only at the end of headings, images, spans, fences and div openers;
- 3DMD's depth tags (`{d2}`) and braces in prose are left alone.

**Shortcodes** are recognised outside code, and not in Jinja templates.

### 3.3 The Quarto plugin (`ui/src/plugins/quarto/`)

- **`quarto:render`** runs `quarto render NOTE` through Send to's core.
  - The note's frontmatter options are not passed: Quarto reads `format:` itself.
  - The output comes from Quarto's `Output created: …` line, for the notice's **Open**.
  - It works on any Markdown note, since Quarto renders `.md` too.
- **`quarto:render-project`** runs `quarto render` at the `_quarto.yml` root.
- **`quarto:preview`** runs `quarto preview NOTE --no-browser` in the terminal plugin, and opens its address in the default browser.
- **`{{< var key >}}`** shows a value from `_variables.yml`, found by walking up to the `_quarto.yml` root.
- **`::: {.panel-tabset}`** shows its sections as tabs, one per heading inside.
- **Settings:** the `quarto` command's path.
- **Where it registers:** the commands only where Ox can run programs (not Android); the rest everywhere.

### 3.4 Running `.qmd`, and the rest of the notebooks plan

- **Sidecars become `_Report.ipynb`,** for every Markdown note. When a paired note's old `Report.ipynb` names it in `metadata.ox.paired`, and `_Report.ipynb` doesn't exist, the vault renames it.
- **Which notes run:** see Decisions.
- **[NOTEBOOKS.md](NOTEBOOKS.md) step 5:**
  - `#| eval: false` doesn't run; `echo`, `output` and `include` apply in export;
  - export with outputs;
  - embeds by label;
  - the converting commands.

  Figures labelled with `#| label: fig-x` feed the cross-references.

### 3.5 Not ported

These stay with `quarto render`:
- Quarto's layout engine (`layout-ncol`, figure panels);
- numbering across output formats, books and websites;
- OJS cells, the knitr engine, freeze, Quarto extensions and Lua filters.

## 4. Steps

| Step | What | Effort |
| --- | --- | --- |
| 1 | `.qmd` as a note (3.1), with the fixes for `.3dmd`, `.html` and `.ipynb` | 1.5 days |
| 2 | Quarto and Pandoc syntax (3.2), and the two plugin hooks | 2–3 days |
| 3 | The Quarto plugin (3.3) | 2 days |
| 4 | Running `.qmd` and NOTEBOOKS.md step 5 (3.4) | 1.5 days, plus 3–4 for step 5 |

**Each step:**
- **Tests:**
  - core unit tests;
  - DOM-free UI modules with unit tests (`notekind.ts`, `editor/pandoc.ts`, `plugins/quarto/model.ts`);
  - checks in `ui/test/e2e.mjs`.
- **Docs:** a guide page, `docs/src/quarto.md`, plus the pages each step touches.

**When all are built:** OX-115 onward in [the design document](DESIGN_DOC.md).

## 5. Risks

- **Quarto keeps adding syntax.** Recognise the stable set above, and show the rest as plain text.
- **Look-alike syntax:**
  - attribute blocks must not swallow depth tags or braces in prose;
  - cross-references must not swallow citations. The prefix list must match Quarto's.
- **The sidecar rename moves existing users' files.** The migration needs a test, and the release notes must say so.
- **Two sets of outputs:** what Quarto renders and what Ox saved can differ. The guide says which is which.
- **Checking against the real `quarto`:** it isn't installed on the development machine. Check render, preview, `_`-prefixed sidecars and the "Output created" line against a real Quarto before release. (Render, projects and the "Output created" line checked on 2026-12-17; see the status above.)

## 6. Progress

- **Step 0, the proposal (2026-12-08):**
  - this file;
  - row 13 in [PROPOSALS.md](PROPOSALS.md);
  - *Planned* rows in `docs/src/platforms.md`;
  - AGENTS.md's principle reworded;
  - NOTEBOOKS.md's sidecar decision updated.
- **Step 1, `.qmd` as a note: done (2026-12-08).**
  - **Core:** `MARKDOWN_EXTS`, `BARE_LINK_EXTS`, `is_markdown_path`, `strip_markdown_ext` and `note_stem` (`index.rs`).
  - **Uses of the core lists:**
    - the bare-link fallback;
    - `could_target` on rename;
    - comments' `Kind::of`;
    - `sidecar_path`;
    - templates' `filename`;
    - Bases' `file.basename`;
    - the Tasks plugin's `pathWithoutExtension`;
    - search's `kind:qmd`;
    - MCP's help texts.
  - **UI:** the DOM-free `ui/src/notekind.ts`, used by:
    - `docKind` and `fileKindOf`;
    - embeds;
    - comments, pairing and the merge dialog;
    - the plugins' gates (export, banners, table tab, reminders, inbox, Send to, depth);
    - the unresolved-link styling (`linkNameResolves`).
  - **Fixed on the way:**
    - renaming missed bare links to `.3dmd`, `.html` and `.ipynb` files;
    - the editor showed them as unresolved;
    - comments didn't work in `.3dmd`;
    - `[[folder/page]]` didn't find `folder/page.html`.
  - **Different from the plan:**
    - **Display names.** A `.qmd` shows by its link name, `Talk.qmd`, in the tree, tabs and switcher, not by its stem with a badge. That is the rule every other file already follows (`Survey.3dmd`, `report.html`): the name shown is the name you link by. The template title (`{{title}}`) is the stem, `Talk`.
    - **The rename box** now selects the name without its extension (other than `.md`), so typing a new name keeps `.qmd`.
    - **An e2e race fixed:** "imported Obsidian hotkey focuses the pane to the left" now waits for the new pane's editor to take the focus.
  - **Tests:**
    - core: 5 new;
    - UI unit: `notekind.test.ts`, 3;
    - e2e: "a .qmd file is a Markdown note".
- **Step 2, Quarto's syntax in every note: done (2026-12-08).**
  - **Core:**
    - `pandoc.rs`: fence languages, attribute blocks, div fences, label prefixes and numbering, shortcodes;
    - `parse.rs`: heading ids (cut from the heading text), `ParsedNote.labels`, `LinkKind::Include` for `include` and `embed` shortcodes, and `#id` inside attribute blocks no longer read as a tag;
    - `links.rs`: `resolve_include` and `project_root`; renames rewrite include paths, quoting a path that gains a space;
    - `cite.rs`: `[@fig-x]` is not a citation;
    - `export/quarto.rs`: the HTML pass (divs, callout divs, heading attributes, figures, table captions, numbered equations with `\tag`, linked cross-references, shortcodes) and GFM's callout divs as alerts; `{{< include >}}` copied in for every format;
    - `notebook::runs_in` uses `fence_lang`, and matches IRkernel's language "R".
  - **UI:**
    - `editor/pandoc.ts` (the core's rules, plus `labelsOf`, `frontmatterValue`, `includePath`, `projectRoot`);
    - Lezer nodes in `mdext.ts`: `DivFence` (a leaf per fence line, which ends a paragraph), `Shortcode`, `AttrBlock`, `CrossRef`;
    - `editor/pandocpreview.ts` and `livepreview.ts`: div pairing, callout divs, div bars, dimmed attributes, cross-reference chips that jump to their label, figure captions, shortcode widgets, `include` and `embed` as embeds, braced fences drawn without their `#|` lines;
    - `crossrefSource` completion; the outline strips heading attributes; the citations scanner skips cross-references;
    - plugin API: `registerDivRenderer` and `registerShortcode`; HTML export draws plugin shortcodes (the core leaves `.ox-shortcode` placeholders with the note's path).
  - **Different from the plan:**
    - **Div fences are leaf nodes, not a container.** Lezer's composite blocks need a prefix on every line, which divs don't have; live preview pairs the fences (`divsOf`). Contents parse as ordinary Markdown either way.
    - **Div renderers don't run in exports.** HTML exports show a drawn div's contents as they are (a tabset's tabs one after another, as Quarto shows it without scripts).
    - **CommonMark keeps callout divs as written**, for Pandoc and Quarto; GFM makes them alerts, since GitHub doesn't draw divs.
    - **`video` in the editor** is a link to the video, not a player: the editor's frames don't load other sites.
  - **Tests:**
    - core: parse (attributes, labels, includes), links (include renames), export (HTML, Markdown, includes), `runs_in`;
    - UI unit: `pandoc.test.ts`, 6, and a `runsIn` case;
    - e2e: "Quarto's syntax in a .md note".
- **Step 3, the Quarto plugin: done (2026-12-08).**
  - **Core (`sendto.rs`):** programs that need no options in the frontmatter (`optionless`). `quarto` is one, allowed while the plugin is on, with `args = ["render"]` and `[plugins.quarto] command` and `timeout`; a `[plugins.sendto.programs.quarto]` table still wins. `plan_project` runs it at the `_quarto.yml` root; `sendto.run` takes `project`.
  - **UI (`ui/src/plugins/quarto/`):** `quarto:render`, `quarto:render-project` (where `features().send_to`), `quarto:preview` (where `features().terminal`), the `var` shortcode and the `panel-tabset` div renderer; `model.ts` (the `Output created:` line, joining paths, `_variables.yml` values, tabs, the preview's command line) with unit tests.
  - **Different from the plan:**
    - **Preview lets Quarto open the browser.** `quarto preview NOTE` runs in a terminal beside the note (the Terminal plugin's `queueLaunch`, as a built-in plugin may use another's helper), and Quarto opens the browser itself, so Ox doesn't parse its address.
    - **`var` outside a project** reads `_variables.yml` in the note's folder.
    - **Rendering saves first** (pending edits, when autosave is on), since Quarto reads the file from disk.
  - **Tests:** core `quarto_renders_without_options_and_whole_projects` and the allowed list; UI unit `quarto.test.ts`, 4; e2e "Quarto plugin: var and tabsets draw; render and project render run quarto through Send to", against a stand-in `quarto` script.
- **Step 4, running `.qmd` and NOTEBOOKS.md step 5: done (2026-12-08).**
  - **Core:** `sidecar_path` gives `_Report.ipynb`; `Vault::migrate_sidecars` on open; `note_kernel` and `Vault::kernel_for` (a `.qmd`'s kernel by its first braced cell's language); `cell_options` and `cell_flag`; `eval: false` skipped in `kernel.run` and paired runs (`skipped` in the reply). NOTEBOOKS.md step 5 as recorded there: exports with outputs, embeds by label, `notebook.cell`, the converting commands.
  - **UI:** the notice for skipped cells; label embeds in live preview; Plotly outputs drawn into HTML exports; notebooks exportable; `notebook:to-note` and `notebook:to-notebook`.
  - **Different from the plan:**
    - **Unpairing keeps the name.** A sidecar made a notebook of its own stays `_Report.ipynb`; rename it as you like. The copy kept of a sidecar edited elsewhere is named after the note, `Report (edited).ipynb`.
    - **No kernel for the language** is an error naming the language, with how to install one, rather than the kernel picker.
    - **The e2e `.qmd` names its kernel** (`jupyter: oxtest`): which kernel a language finds depends on what is installed where the tests run, so the inference is tested in the core with a kernelspec of its own.
    - **Figures labelled in cells** (`#| label: fig-x` with `fig-cap`) feed the cross-references (step 2); their outputs are not yet drawn as numbered figures in exports.
  - **Tests:** core `old_sidecars_are_renamed_and_qmd_notes_run_without_jupyter`, `quarto_cells_run_in_their_language`, and NOTEBOOKS.md's step 5 tests; e2e "Quarto notebooks: a .qmd runs…" and "a notebook exports with its outputs, and converts…"; the paired-note e2e checks updated for `_Paired.ipynb`.
  - **Fixed on the way:** exports on Android with no export folder set failed (the app has no `HOME`): they now go to the phone's Download folder.
- **Checked on the platforms (2026-12-08):**
  - **Headless Chrome:** the e2e suite, twice, 148 passed each time.
  - **WebKitGTK,** off screen with GDK keys, against `ox serve`: a `.qmd` with a callout div, a cross-reference, `var` and a tabset drawn; `quarto:render` asked about and run with Enter (a stand-in `quarto`), the notice naming the file; a cell's output embedded by its label; a notebook made a note with `y` on the prompt.
  - **Android 16 emulator,** a debug build, by puppeteer over the WebView's devtools: the same drawing checks; no render or preview command, the converting commands there; a label embed; a notebook exported as HTML with its outputs (to Download); a notebook made a note, its outputs showing at once.
  - **Checked with a real Quarto** (1.11.9) on 2026-12-17, through Send to on a scratch vault: `quarto render Talk.qmd` (a cross-referenced table and section, a callout, a tabset, `kbd`), a website project with `_variables.yml` rendered whole, and the `Output created:` line as the plugin reads it. It found a bug: Send to put a note's `quarto:` options before its file (`quarto render --to typst Note.md`), and Quarto, which takes its input first, rendered nothing and exited 0. The file now goes first for Quarto (`file_first`), and the PDF was written.
  - **Not checked:** Quarto running code cells (no Jupyter installed), the preview, a real Jupyter kernel for a `.qmd` in Ox (the stand-in kernel ran it), the desktop app's own window (WebKitGTK was checked off screen), the user's phone.

