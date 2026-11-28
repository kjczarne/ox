# Notebooks

A Jupyter notebook (`.ipynb`) is a note in Ox, as a Markdown note is:

- its Markdown cells have links, tags, tasks and headings, which show in backlinks, the graph, task queries and the outline;
- its code cells show with the outputs saved in the file: printed text, tables, images and charts;
- you edit it in the editor, with Vim, completion and everything else, and Ox saves it back as a notebook that Jupyter, VS Code and Colab open as before.

Running cells is not in Ox yet: outputs are the ones the notebook was saved with.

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

## What is kept

Ox reads and writes nbformat 4, the format of every current Jupyter, VS Code and Colab notebook. Older notebooks are refused with a message: `jupyter nbconvert --to notebook` upgrades them. Saving keeps the file's layout (key order, indent, final newline), cell IDs, cell and notebook metadata, attachments and outputs.
