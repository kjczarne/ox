# Notebooks

A Jupyter notebook (`.ipynb`) is a note in Ox, as a Markdown note is:

- its Markdown cells have links, tags, tasks and headings, which show in backlinks, the graph, task queries and the outline;
- its code cells show with the outputs saved in the file: printed text, tables, images and charts;
- you edit it in the editor, with Vim, completion and everything else, and Ox saves it back as a notebook that Jupyter, VS Code and Colab open as before;
- you run its code cells in a Jupyter kernel, and their outputs show under them and are saved in the notebook.

A Markdown note can run too, keeping its text plain: see [Notes that run](#notes-that-run).

## How a notebook looks

A notebook opens as one document. Markdown cells are text, code cells are code blocks in the notebook's language, and a dashed line with the cell's kind separates the cells (a code cell's line shows its run number, `Code [3]`). Under a code cell go its outputs:

| Output | Shows as |
| --- | --- |
| Printed text, logs | Text, with its colours. A progress bar shows its last state. Long text folds after 40 lines, with **Show all** |
| Errors | The traceback, with its colours |
| pandas DataFrames | A table, styled as Ox's tables |
| Plotly figures | The chart, which you can zoom and hover, drawn without a network |
| Images (matplotlib and others) | The image |
| Markdown, LaTeX, JSON | Rendered Markdown, a formula, formatted JSON |
| Other HTML | In a sandboxed frame, as HTML blocks are |
| ipywidgets | The widget: live while the kernel runs, from its saved state when it does not (see [Widgets](#widgets)) |

The first cell, when it is a raw cell holding YAML between `---` lines, is the notebook's frontmatter (the way Quarto reads notebooks): its `tags`, `aliases` and other properties work as in a Markdown note.

```text
---
tags: [report]
aliases: [Growth report]
---
```

## Editing

Edit the text as in any note. What you change goes back into its cell; cells you do not touch are written back exactly as they were, outputs and metadata included, so a change shows as a small diff in Git. Setting a property in a notebook without frontmatter adds that raw cell.

The cell commands, also in the **⋯** menu on each cell's dividing line:

| Command | Does |
| --- | --- |
| `notebook:split-cell` | Starts a new cell at the cursor's line |
| `notebook:merge-cell` | Joins the cell onto the cell above |
| `notebook:insert-code-below`, `notebook:insert-markdown-below` | Adds an empty cell below |
| `notebook:to-code`, `notebook:to-markdown`, `notebook:to-raw` | Changes the cell's kind; a code cell made Markdown loses its outputs |
| `notebook:next-cell`, `notebook:prev-cell` | Moves to the next or previous cell |

A code block you type inside a Markdown cell stays part of that Markdown cell, as in Jupyter; make a code cell with the commands above. Undo takes back cell changes too.

A new note named `….ipynb` becomes a notebook: its Python blocks become code cells and the text between them Markdown cells.

## Running cells

Cells run in a Jupyter kernel: a Python (or R, Julia…) installed on your computer with its packages. Ox does not set up Python for you; it finds the kernels you have installed, as Jupyter does. To make a Python environment (a venv, conda or uv environment) available, install `ipykernel` in it and register it once:

```sh
python -m pip install ipykernel
python -m ipykernel install --user --name reports --display-name "Python 3 (reports)"
```

The bar above a notebook shows its kernel and what it is doing (not running, starting, idle, busy, stopped). Click the kernel's name to choose another; the choice is saved in the notebook (`metadata.kernelspec`), as Jupyter saves it, so it is used next time, in Jupyter too.

| Run | How |
| --- | --- |
| The cell the cursor is in | Ctrl+Enter, or ▶ on the cell's line |
| The cell, then go to the next | Shift+Enter in a code cell (after the last cell, it adds a code cell) |
| Every cell | **Run all** in the bar, or `notebook:run-all` |
| The cells above, or this one and those below | `notebook:run-above`, `notebook:run-below` |

The first time you run a cell of a notebook with no kernel (or one not installed here), Ox asks which kernel to use. The notebook is saved before it runs: the kernel runs the code as saved.

While cells run, each one's line shows queued, running, and then how long it took (or *error*, or *not run* for cells skipped after an error, as in Jupyter). Outputs show as they come (printed text, progress bars, tables, charts), and are saved into the notebook when the cell finishes; run numbers (`Code [3]`) count up as in Jupyter.

- **■ Interrupt** (`notebook:interrupt`) stops the running cell, like Ctrl+C (Python raises `KeyboardInterrupt`).
- **↻ Restart** (`notebook:restart`) starts a fresh kernel: variables and imports are gone; `notebook:restart-run-all` then runs every cell.
- **Clear outputs** (`notebook:clear-outputs`) removes every cell's outputs and run numbers.

A kernel starts when you first run a cell and stops when the notebook's last tab closes (`notebook:shutdown-kernel` stops it sooner), or when Ox quits. It runs in the notebook's folder, so relative paths (`pd.read_csv("data.csv")`) find files next to it. Code cannot ask for input (`input()` fails), as in a notebook run without a browser.

## Widgets

[ipywidgets](https://ipywidgets.readthedocs.io) work as in JupyterLab: sliders, dropdowns, buttons, `interact`, Output widgets, boxes and tabs show under their cells, and talk to the kernel while it runs.

```python
import ipywidgets as widgets

@widgets.interact(x=(0, 10))
def square(x=4):
    print(x * x)
```

- **Which widgets.** ipywidgets 8's own widgets (install `ipywidgets` 8 in the kernel's environment), and widgets built on [anywidget](https://anywidget.dev), among them Plotly's `go.FigureWidget`. Widgets from other packages that need their own JavaScript (ipyleaflet, bqplot, ipydatagrid) show a message instead, as do widgets from ipywidgets 7.
- **Linked widgets stay in step:** a widget shown in two outputs, or in two panes, is one widget; `jslink` works.
- **Safety.** ipywidgets' own widgets run in Ox's page, with the HTML of HTML widgets and descriptions cleaned first: no scripts, event handlers, frames or forms, and links and images only to web addresses. An anywidget's code comes from the kernel, so it runs in a sandboxed frame of its own, which cannot reach your notes. In such a frame, Escape goes back to the note, and Ox's shortcuts (Ctrl+P and the like) still work.
- **Saved with the notebook.** Ox keeps the state of the widgets shown in outputs and writes it into the notebook (`metadata.widgets`, as JupyterLab writes it) when the notebook is saved, when a cell finishes, and when the kernel stops. With no kernel running (after Ox restarts, or in a notebook from elsewhere) widgets show as they were left, with what Output widgets printed; you can move them, but nothing runs until you run the cell again. An anywidget's code is not saved, so it shows a message until its cell runs again. For a note that runs, the state goes into its outputs notebook.

## Notes that run

A Markdown note with `jupyter:` in its frontmatter runs as a notebook, and stays an ordinary Markdown file that any editor, Obsidian and Git read as before. Its outputs go in a notebook beside it, kept by Ox: `Report.md` gets `_Report.ipynb`. The underscore is Quarto's mark for a file that is not a page of its own, so `quarto render` leaves it alone.

A [Quarto document](quarto.md) (`.qmd`) runs as Quarto would run it with Jupyter, without `jupyter:`: when it has a cell in braces (```` ```{python} ````) and names no other engine (`engine: knitr`), it runs in an installed kernel for its first cell's language (`python3` first, for Python). A `.md` note never runs without `jupyter:`, so code blocks in ordinary notes stay text.

````markdown
---
jupyter: reports
---
# Growth report

```python
import pandas as pd
df = pd.read_csv("growth.csv")
df
```
````

- **Cells** are the note's code blocks in the kernel's language: ` ```python `, ` ```py ` or Quarto's ` ```{python} `. Blocks in other languages (`bash`, `json`…) and everything else stay text. Each block gets the bar a notebook's code cell has (▶, its run number, how long it took), and its outputs under it; Ctrl+Enter, Shift+Enter, **Run all** and the other commands work as in a notebook.
- **The kernel** is the one `jupyter:` names (`jupyter: python3`, as in Quarto; Jupytext's `jupyter:` with a `kernelspec` works too). Choosing another in the bar writes it there.
- **Cell options**, Quarto's `#|` lines at the top of a block: `#| eval: false` is never run (Ox says so when you run it); `#| label: fig-growth` names the cell, for [embeds](#embedding-outputs) and cross-references; `#| echo: false`, `#| output: false` and `#| include: false` hide the code, the output or both in [exports](export.md).
- **Outputs** are in the notebook beside the note, never in the note. When you edit a block's code, its outputs stay and show *code changed*, dimmed, until the block runs again.
- **The outputs notebook** (the sidecar) is the whole note as a notebook: the frontmatter as a raw cell, the text as Markdown cells, the blocks with their outputs. Jupyter, VS Code and GitHub open it, and `quarto render Report.ipynb` makes a report from it without running anything. Ox brings it up to date with the note when cells run and when the note's last tab closes.

The sidecar is the note's, so Ox keeps it out of the way:

- In the file tree it is greyed out, under its note; clicking it opens the note. Its right-click menu shows the notebook itself (read-only) or makes it a notebook of its own.
- It is not in the switcher, search, backlinks, tags or task queries: its text is the note's. Search finds text in its outputs and shows the hit at the note's block, marked **output**.
- It moves when the note is renamed or moved, and goes to the trash with it.

Ox does not overwrite what it did not write: if `_Report.ipynb` is already a notebook of its own, Ox asks before moving it to the trash to make room; if the sidecar was edited outside Ox, Ox offers to keep that version as `Report (edited).ipynb` first.

Ox 1.4 and earlier named the sidecar `Report.ipynb`. Opening a vault renames each such sidecar to `_Report.ipynb`, when the notebook says it is that note's outputs and the new name is free. A `Report.ipynb` that is a notebook of its own keeps its name. Taking `jupyter:` out of the note asks whether to keep the sidecar as a notebook of its own or move it to the trash; `notebook:unpair` does the first at any time.

## Embedding outputs

A cell with a label (`#| label: fig-load` at the top of its code) can show its outputs in any note:

```markdown
![[Analysis.ipynb#^fig-load]]

{{< embed Analysis.ipynb#fig-load >}}
```

The first is Obsidian's block embed; the second is Quarto's `embed` shortcode, which with `echo=true` shows the code above the outputs. Both work on a notebook, and on a note that runs (`![[Report#^fig-load]]`), whose outputs come from its sidecar. The embed shows the outputs as they were last saved, and follows when the cell runs again. A cell without outputs yet says so.

## Exporting with outputs

[Exporting](export.md) a notebook, or a note that runs, puts each cell's saved outputs after its code:

- **HTML and PDF:** printed text and errors, images, tables and other HTML (without their scripts), Markdown and LaTeX, as Ox shows them. Plotly charts are drawn as in the notebook, as pictures; exported with `ox export`, outside the app, a chart is its saved picture if the notebook has one, and a line saying it is a chart if not.
- **Markdown:** text in code blocks, images in a folder beside the export (`Report_files/output-1.png`), HTML as it is.
- **Cell options** apply: `#| echo: false` leaves the code out and keeps the outputs, `#| output: false` the other way round, and `#| include: false` leaves both out. `#| eval: false` cells have no outputs. In HTML and PDF the `#|` lines themselves are not shown; in Markdown, the code is as written.

Embeds by label are exported too, as the outputs (and the code, with `echo=true`). Widgets export as their text.

## Converting

- **`notebook:to-note`** makes the open notebook a note that runs: `Analysis.ipynb` becomes `Analysis.md`, with the notebook's text and `jupyter:` naming its kernel, and `_Analysis.ipynb` beside it, with the outputs. Links to the notebook go to the note.
- **`notebook:to-notebook`** goes the other way: a note that runs becomes `Report.ipynb`, its text as cells and its outputs kept, and the sidecar goes to the trash.

Both ask first.

## Links and search

- `[[Growth report.ipynb]]` links to a notebook, and works in Obsidian too. `[[Growth report]]` also finds it when there is no `Growth report.md`.
- `[[Growth report.ipynb#Notes]]` links to a heading in a Markdown cell.
- Renaming a note rewrites links to it inside notebooks, and renaming a notebook rewrites links to it.
- [Search](search.md) finds text in cells, and in outputs: a hit in an output is marked **output** and opens the notebook at its cell. Long outputs (logs, big tables) can fill the results: `search-outputs: false` in a notebook's frontmatter leaves its outputs out, and the Notebooks plugin's **Search outputs** setting does so for every notebook.

## Settings

Settings → Plugins → Notebooks, or `[plugins.notebook]` in `.ox/config.toml`:

| Key | Default | Meaning |
| --- | --- | --- |
| `search_outputs` | `true` | Search the outputs of code cells (a notebook's `search-outputs` overrides it) |
| `output_lines` | `40` | Fold printed text longer than this |
| `kernel_dirs` | `""` | More folders to find kernels in, one per line: a Jupyter data folder (`~/miniconda3/envs/reports/share/jupyter`) or a folder of kernels |

Ox looks for kernels where Jupyter does: `$JUPYTER_PATH`, your user folder (`~/.local/share/jupyter` on Linux, `~/Library/Jupyter` on macOS, `%APPDATA%\jupyter` on Windows), then the system's.

## What is kept

Ox reads and writes nbformat 4, the format of every current Jupyter, VS Code and Colab notebook. Older notebooks are refused with a message: `jupyter nbconvert --to notebook` upgrades them. Saving keeps the file's layout (key order, indent, final newline), cell IDs, cell and notebook metadata, attachments and outputs.
