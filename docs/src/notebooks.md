# Notebooks

A Jupyter notebook (`.ipynb`) is a note in Ox, as a Markdown note is:

- its Markdown cells have links, tags, tasks and headings, which show in backlinks, the graph, task queries and the outline;
- its code cells show with the outputs saved in the file: printed text, tables, images and charts;
- you edit it in the editor, with Vim, completion and everything else, and Ox saves it back as a notebook that Jupyter, VS Code and Colab open as before;
- you run its code cells in a Jupyter kernel, and their outputs show under them and are saved in the notebook.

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
| ipywidgets | A note that the widget shows when the notebook runs |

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
