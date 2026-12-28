# Quarto documents

[Quarto](https://quarto.org) makes reports, slides and websites from Markdown files with the extension `.qmd`: Pandoc's Markdown, with code cells that run, cross-references, callouts and shortcodes. Ox opens these files as notes.

## `.qmd` files are notes

A `.qmd` file is a Markdown note, as far as Ox is concerned:

- it opens in live preview, with Vim, completion and everything else the editor does for Markdown;
- its links, tags, headings, tasks and frontmatter are indexed, so backlinks, search, the graph, queries and the deadline timeline include it;
- renaming or moving it updates the links to it;
- comments, [export](export.md), [Send to](send-to.md) and the agents' [MCP tools](mcp.md) work on it.

To make one, type the name with its extension in **New note** (`Talk.qmd`).

Links to it are written with the extension, as for HTML notes and notebooks: `[[Talk.qmd]]`. A bare `[[Talk]]` finds `Talk.qmd` too when there is no `Talk.md`; a `Talk.md` wins. Renaming `Talk.qmd` keeps a bare link bare: `[[Talk]]` becomes `[[Keynote]]`.

`Talk.qmd` shows as "Talk.qmd" in the file tree, its tab and the switcher: the name you link it by. In the rename box only `Talk` is selected, so typing a new name keeps the extension.

Search finds `.qmd` notes with the other Markdown notes; `kind:qmd` finds only them.

Obsidian does not open `.qmd` files as notes (its community plugin "qmd as md" does). It lists them, and follows links written with the extension.

## Rendering and previewing

The **Quarto** plugin runs [Quarto](https://quarto.org/docs/get-started/), which you install yourself. It is on to start with; its commands are in the desktop app and the browser, not on Android.

| Command | Does |
| --- | --- |
| **Render the note with Quarto** (`quarto:render`) | `quarto render Talk.qmd` in the note's folder, after the note is saved |
| **Render the note's Quarto project** (`quarto:render-project`) | `quarto render` in the folder holding `_quarto.yml`, the nearest one above the note |
| **Preview the note with Quarto in a terminal** (`quarto:preview`) | `quarto preview Talk.qmd` in a terminal beside the note: Quarto opens your browser and renders again each time the note is saved. Needs the Terminal plugin. |

Rendering goes through [Send to](send-to.md): the first time this device renders a note (or a project), Ox shows the command line and asks, and again if it changes. Quarto reads the formats and their options from the note's frontmatter (`format: revealjs`). Options under a `quarto:` key are passed on the command line, as Send to passes any program's: `quarto: {to: typst}` runs `quarto render Talk.qmd --to typst`, the file first, as Quarto needs it. A notice says how it went, with **Open** for the file Quarto wrote and **Output** for what it printed. Renders work on `.md` notes too. **Send note to a program…** offers **Render with Quarto** for every note, beside the programs the note names; `quarto: false` in a note leaves it out.

If the app says Quarto is not installed but your terminal finds it, give its full path in Settings → Plugin options → Quarto (`command` under `[plugins.quarto]`).

The plugin also draws two things Quarto has and Ox's syntax does not:

- **`{{< var site.name >}}`**: a value from `_variables.yml` in the Quarto project (the note's folder, outside a project). A name the file does not have shows as `?var:site.name`.
- **Tabsets**: a `::: {.panel-tabset}` div shows a tab for each of its headings of the highest level, with what follows each heading. Click a tab to show it; put the cursor in the div (or use `</>`) to edit it. HTML exports show the tabs one after another, as Quarto's own pages do without scripts.

## Running cells

A `.qmd` note with cells in braces runs in Ox as a [notebook](notebooks.md#notes-that-run), the way Quarto runs it with Jupyter: in the kernel `jupyter:` names, else in an installed kernel for its first cell's language (`python3` first, for Python). A note that names another engine (`engine: knitr`) does not run in Ox. The outputs go in `_Talk.ipynb` beside the note, which `quarto render` leaves alone.

- Ctrl+Enter runs the cell at the cursor; **Run all** and the other notebook commands work too.
- `#| eval: false` cells are not run; `#| echo`, `output` and `include` apply when the note is [exported](notebooks.md#exporting-with-outputs).
- A labelled cell's outputs can be shown in another note with `{{< embed Talk.qmd#fig-plot >}}` or `![[Talk.qmd#^fig-plot]]` ([Embedding outputs](notebooks.md#embedding-outputs)).
- `quarto render` runs the cells again itself: Ox's saved outputs are what you see in Ox and its exports, Quarto's are in what Quarto writes.

## Quarto's syntax, in every note

Ox reads Pandoc's and Quarto's additions to Markdown in `.md` notes as well as `.qmd` ones. Obsidian shows them as plain text.

### Code cells

A fence with its language in braces is a Quarto cell: ```` ```{python} ````, ```` ```{r, echo=FALSE} ````, ```` ```{mermaid} ````. It is highlighted in that language, and a language Ox draws, such as Mermaid, is drawn. Cell options at the top of a cell (`#| label: fig-plot`, `%%| fig-cap: Flow`) are left out of what is drawn and of HTML exports.

### Attributes

`{#id .class key=value}` after a heading, an image or a span gives it an id, classes and attributes:

```markdown
# Results {#sec-results}

![Growth by year](growth.png){#fig-growth width=50%}
```

Live preview dims them away from the cursor. A heading's attributes are not part of its name, so `[[Report#Results]]` finds `# Results {#sec-results}`, and the outline shows "Results". In HTML exports the id becomes the heading's anchor.

[Depth tags](depth.md) such as `{d2}` are not attributes: only `#id`, `.class` and `key=value` words count.

### Spans

`[text]{.class}` gives a part of a line a class, an id or attributes. Live preview shows the text alone; `.underline`, `.smallcaps` and `.mark` are drawn as Quarto draws them, and `.cloze` is a [flashcard](flashcards.md)'s. HTML exports keep the class.

Subscripts and superscripts are written as HTML: `H<sub>2</sub>O`, `x<sup>2</sup>`.

### Definition lists

```markdown
Term
:   Its definition.

    A second paragraph of it.
```

The term is a line of its own, and the definition starts with a colon (or `~`) and a space, right under it or after one blank line. Live preview and exports show the term in bold with the definitions indented below it.

### Fenced divs and callouts

`:::` fences make a block with attributes, which may hold any Markdown, other divs included:

```markdown
::: {.callout-tip title="Before you start"}
Read the **setup** first.
:::

::: {.columns #main}
Text in a div.
:::
```

A `.callout-note`, `-tip`, `-important`, `-warning` or `-caution` div looks like an Obsidian callout in the editor, with its `title` (or its type) on the first line. Other divs show their classes on a faint bar, and a div with no attributes (`::: {}`) shows "div". HTML exports make them `<div>`s and callouts coloured boxes; GitHub-flavoured exports turn callouts into GitHub alerts.

### Cross-references

A label is an id with one of Quarto's prefixes: `fig-` for figures, `tbl-` for tables, `sec-` for sections, `eq-` for equations, and `lst`, `thm`, `lem`, `cor`, `prp`, `cnj`, `def`, `exm`, `exr`, `sol`, `rem` and `alg`. Labels are numbered within the note, in order, per kind.

| Label | Written |
| --- | --- |
| A figure | `![Growth by year](growth.png){#fig-growth}`, or a div, `::: {#fig-panel}` … `:::`, whose last paragraph is the caption |
| A table | a caption line after it, `: Totals {#tbl-totals}` |
| A section | `# Results {#sec-results}` |
| An equation | `$$ E = mc^2 $$ {#eq-energy}`, or `{#eq-energy}` after a block's closing `$$` |
| A code cell's figure | `#\| label: fig-plot` with `#\| fig-cap: …` |

`@fig-growth` refers to one. Live preview shows it as "Figure 1" (a section's reference shows its heading), with the caption on hover; click it to go to the label. `[@fig-growth]` reads the same, and `[-@fig-growth]` shows only the number. A reference to a label the note does not have shows as `?@fig-growth`. Typing `@fig-` offers the note's figures, and likewise for the other prefixes.

References are not [citations](citations.md): `[@fig-growth]` is never looked up in the library. HTML exports write "Figure 1" as a link to the figure, give figures and tables their numbered captions, and number equations.

### Shortcodes

| Shortcode | Does |
| --- | --- |
| `{{< include _intro.qmd >}}` | Copies the file in, on a line of its own. The path is relative to the note; a leading `/` starts at the Quarto project (the folder with `_quarto.yml`), else at the vault. It counts as a link: backlinks show it, and renaming or moving the file rewrites the path. Exports copy the file's text in. |
| `{{< embed nb.ipynb#fig-a >}}` | The outputs of the cell labelled `fig-a` in a notebook, or in a note that runs, as `![[nb.ipynb#^fig-a]]` shows them; `echo=true` shows the code too ([Embedding outputs](notebooks.md#embedding-outputs)). Exports put the outputs in. |
| `{{< meta author >}}` | The note's frontmatter value (`author.name` reaches into a map) |
| `{{< kbd Ctrl-K >}}` | A key |
| `{{< video https://… >}}` | A link to the video; in HTML exports, the video itself |
| `{{< pagebreak >}}` | A page break in PDF exports |

A shortcode Ox does not know is shown dimmed, and kept in exports for Quarto. Plugins can draw more (`registerShortcode`): the Quarto plugin draws `var`. Write `{{{< include x >}}}` to show a shortcode as text.

Markdown exports keep all of this as written, for Pandoc or Quarto to read, except `include` and `embed`, which are copied in, and the code cells of a note that runs, which get their outputs.
