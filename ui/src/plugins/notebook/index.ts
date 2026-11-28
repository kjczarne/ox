// Notebooks: Jupyter notebooks (.ipynb) open in the editor as Markdown with code cells, their
// saved outputs under each cell (editor/notebook.ts, render/outputs.ts). This plugin holds the
// cell commands and the settings; the core reads `search_outputs` itself.

import type { EditorView } from "@codemirror/view";
import { currentView } from "../../actions";
import { currentCell, insertCell, mergeUp, setKind, splitCell, stepCell } from "../../editor/notebook";
import { notify } from "../../state";
import type { PluginSpec } from "../../plugins";
import type { CellKind } from "../../types";

/** Run `fn` on the active editor when it shows a notebook. */
function inNotebook(fn: (v: EditorView, cell: number) => unknown) {
  return () => {
    const v = currentView();
    const i = v ? currentCell(v) : -1;
    if (!v || i < 0) {
      notify("Open a notebook (.ipynb) first", "warn");
      return;
    }
    fn(v, i);
  };
}

const kind = (k: CellKind) => inNotebook((v, i) => setKind(v, i, k));

export const notebookPlugin: PluginSpec = {
  id: "notebook",
  name: "Notebooks",
  description: "Jupyter notebooks (.ipynb) as notes: Markdown cells with links, tags and tasks, code cells with their saved outputs (text, tables, images, Plotly charts), edited as one document.",
  defaultEnabled: true,
  settings: [
    {
      key: "search_outputs",
      type: "toggle",
      name: "Search outputs",
      desc: "Find text in the outputs of code cells as well as in the cells. A notebook can turn it off for itself with search-outputs: false in its frontmatter.",
      default: true,
    },
    { key: "output_lines", type: "number", name: "Fold long outputs after", desc: "Longer printed text shows this many lines, with a button for the rest.", default: 40, min: 5, max: 1000, unit: "lines" },
  ],
  activate(ctx) {
    ctx.registerCommand(
      {
        id: "notebook:split-cell",
        title: "Notebook: split the cell at the cursor",
        run: inNotebook((v) => splitCell(v) || notify("Put the cursor on the line the new cell should start with", "warn")),
      },
      {
        id: "notebook:merge-cell",
        title: "Notebook: merge the cell with the one above",
        run: inNotebook((v, i) => mergeUp(v, i) || notify("This is the first cell", "warn")),
      },
      { id: "notebook:insert-code-below", title: "Notebook: insert a code cell below", run: inNotebook((v, i) => insertCell(v, i, "code", "below")) },
      { id: "notebook:insert-markdown-below", title: "Notebook: insert a Markdown cell below", run: inNotebook((v, i) => insertCell(v, i, "markdown", "below")) },
      { id: "notebook:to-code", title: "Notebook: make the cell a code cell", run: kind("code") },
      { id: "notebook:to-markdown", title: "Notebook: make the cell a Markdown cell", run: kind("markdown") },
      { id: "notebook:to-raw", title: "Notebook: make the cell a raw cell", run: kind("raw") },
      { id: "notebook:next-cell", title: "Notebook: go to the next cell", run: inNotebook((v) => stepCell(v, 1)) },
      { id: "notebook:prev-cell", title: "Notebook: go to the previous cell", run: inNotebook((v) => stepCell(v, -1)) },
    );
  },
};
