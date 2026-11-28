// Notebooks: Jupyter notebooks (.ipynb) open in the editor as Markdown with code cells, their
// outputs under each cell (editor/notebook.ts, render/outputs.ts). This plugin holds the cell
// and kernel commands, what the notebook's buttons and keys do, and the settings; the core runs
// the kernels (crates/ox-core/src/kernel.rs) and reads `search_outputs` itself.

import type { EditorView } from "@codemirror/view";
import { currentView } from "../../actions";
import { api, RpcError } from "../../api";
import { pickFrom } from "../../components/modals";
import { getDoc } from "../../docs";
import { cellsField, currentCell, insertCell, mergeUp, refreshOutputs, setKind, setNotebookActions, splitCell, stepCell, type RunWhat } from "../../editor/notebook";
import { TabEditor } from "../../editor/tabeditor";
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

const report = (e: unknown) => notify(`Kernel: ${(e as Error)?.message ?? e}`, "error");

/** Pick the notebook's kernel from those installed. `why` says why it is asked. */
async function chooseKernel(path: string, why?: string): Promise<boolean> {
  const { kernels } = await api.kernelList();
  if (!kernels.length) {
    notify("No Jupyter kernels are installed. Add one from the Python you use, for example: python -m ipykernel install --user --name reports", "warn", 0);
    return false;
  }
  const labels = kernels.map((k) => `${k.display_name} (${k.name})`);
  const pick = await pickFrom(why ?? "The kernel for this notebook", labels);
  if (!pick) return false;
  await api.kernelSelect(path, kernels[labels.indexOf(pick)].name);
  return true;
}

/** Run cells: the one at `cell` (default: the cursor's), all, or those above or below it. The
 * notebook is saved first: the kernel runs the code as saved. */
async function run(view: EditorView, what: RunWhat, cell?: number) {
  const path = TabEditor.of(view)?.path;
  const doc = path ? getDoc(path) : undefined;
  if (!path || !doc?.notebook) return;
  if (!(await doc.save())) return;
  const cells = view.state.field(cellsField);
  const at = cell ?? currentCell(view);
  const keys = cells
    .filter((c, i) => c.kind === "code" && (what === "all" || (what === "above" ? i < at : what === "below" ? i >= at : i === at)))
    .map((c) => c.key)
    .filter((k): k is string => !!k);
  if (what === "cell-next") {
    if (at === cells.length - 1) insertCell(view, at, "code", "below");
    else stepCell(view, 1);
  }
  if (!keys.length) {
    if (what === "cell" || what === "cell-next") notify("Put the cursor in a code cell to run it", "warn");
    return;
  }
  try {
    await api.kernelRun(path, keys);
  } catch (e) {
    if (e instanceof RpcError && (e.code === "no_kernel" || e.code === "kernel_missing")) {
      if (e.code === "kernel_missing") notify(e.message, "warn", 0);
      if (await chooseKernel(path, e.code === "kernel_missing" ? "Run with another kernel" : undefined)) await api.kernelRun(path, keys).catch(report);
    } else report(e);
  }
}

const pathOf = (v: EditorView) => TabEditor.of(v)?.path ?? null;

const actions = {
  run,
  interrupt(v: EditorView) {
    const p = pathOf(v);
    if (p) void api.kernelInterrupt(p).catch(report);
  },
  restart(v: EditorView) {
    const p = pathOf(v);
    if (p)
      void api
        .kernelRestart(p)
        .then((r) => r.ok || notify("The kernel is not running: run a cell to start it"))
        .catch(report);
  },
  clear(v: EditorView) {
    const p = pathOf(v);
    const nb = p ? getDoc(p)?.notebook : undefined;
    if (!p || !nb) return;
    nb.runs.clear();
    v.dispatch({ effects: refreshOutputs.of(null) });
    void api.kernelClear(p).catch(report);
  },
  chooseKernel(v: EditorView) {
    const p = pathOf(v);
    if (p) void chooseKernel(p).catch(report);
  },
};

/** A command that runs on the active notebook's editor. */
const onNotebook = (fn: (v: EditorView) => unknown) => inNotebook((v) => fn(v));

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
    {
      key: "kernel_dirs",
      type: "text",
      multiline: true,
      name: "More kernel folders",
      desc: "Ox finds Jupyter kernels where Jupyter does (python -m ipykernel install --user puts them there). Add other folders here, one per line: a Jupyter data folder or a folder of kernels.",
      default: "",
      placeholder: "~/miniconda3/envs/reports/share/jupyter",
    },
  ],
  activate(ctx) {
    setNotebookActions(actions);
    ctx.onDisable(() => setNotebookActions(null));
    ctx.registerCommand(
      { id: "notebook:run-cell", title: "Notebook: run the cell", run: onNotebook((v) => run(v, "cell")) },
      { id: "notebook:run-cell-next", title: "Notebook: run the cell and go to the next", run: onNotebook((v) => run(v, "cell-next")) },
      { id: "notebook:run-all", title: "Notebook: run all cells", run: onNotebook((v) => run(v, "all")) },
      { id: "notebook:run-above", title: "Notebook: run the cells above", run: onNotebook((v) => run(v, "above")) },
      { id: "notebook:run-below", title: "Notebook: run this cell and the cells below", run: onNotebook((v) => run(v, "below")) },
      { id: "notebook:interrupt", title: "Notebook: interrupt the kernel", run: onNotebook((v) => actions.interrupt(v)) },
      { id: "notebook:restart", title: "Notebook: restart the kernel", run: onNotebook((v) => actions.restart(v)) },
      {
        id: "notebook:restart-run-all",
        title: "Notebook: restart the kernel and run all cells",
        run: onNotebook(async (v) => {
          const p = pathOf(v);
          if (p) await api.kernelRestart(p).catch(report);
          await run(v, "all");
        }),
      },
      { id: "notebook:shutdown-kernel", title: "Notebook: shut the kernel down", run: onNotebook((v) => pathOf(v) && void api.kernelShutdown(pathOf(v)!).catch(report)) },
      { id: "notebook:clear-outputs", title: "Notebook: clear all outputs", run: onNotebook((v) => actions.clear(v)) },
      { id: "notebook:choose-kernel", title: "Notebook: choose the kernel", run: onNotebook((v) => actions.chooseKernel(v)) },
    );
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
