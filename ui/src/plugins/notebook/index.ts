// Notebooks: Jupyter notebooks (.ipynb) open in the editor as Markdown with code cells, their
// outputs under each cell (editor/notebook.ts, render/outputs.ts). This plugin holds the cell
// and kernel commands, what the notebook's buttons and keys do, and the settings; the core runs
// the kernels (crates/ox-core/src/kernel.rs) and reads `search_outputs` itself.

import type { EditorView } from "@codemirror/view";
import { currentPath, currentView, openPath } from "../../actions";
import { api, RpcError } from "../../api";
import { confirmModal, pickFrom } from "../../components/modals";
import { host } from "../../render/host";
import { flushAll, getDoc, setUnpairedHook } from "../../docs";
import { cellsAtLines, cellsField, currentCell, insertCell, mergeUp, refreshOutputs, setCells, setKind, setNotebookActions, splitCell, stepCell, type RunWhat } from "../../editor/notebook";
import { TabEditor } from "../../editor/tabeditor";
import { isMarkdownPath, noteStem } from "../../notekind";
import { notify } from "../../state";
import type { PluginSpec } from "../../plugins";
import type { CellKind } from "../../types";

/** Run `fn` on the active editor when it shows a notebook (or a paired note). */
function inNotebook(fn: (v: EditorView, cell: number) => unknown) {
  return () => {
    const v = currentView();
    const path = v ? TabEditor.of(v)?.path : null;
    const nb = path ? getDoc(path)?.notebook : null;
    if (!v || !nb) {
      notify("Open a notebook (.ipynb, or a note with jupyter: in its frontmatter) first", "warn");
      return;
    }
    fn(v, currentCell(v));
  };
}

/** Commands that change a notebook's cells: a paired note's cells are its code blocks. */
function cellEdit(fn: (v: EditorView, cell: number) => unknown) {
  return inNotebook((v, i) => {
    if (getDoc(TabEditor.of(v)?.path ?? "")?.notebook?.paired) {
      notify("In a note, the cells are its ```python blocks: edit the text to change them", "warn");
      return;
    }
    if (i >= 0) fn(v, i);
  });
}

const kind = (k: CellKind) => cellEdit((v, i) => setKind(v, i, k));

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
  const chosen = cells.map((c, i) => ({ c, i })).filter(({ c, i }) => c.kind === "code" && (what === "all" || (what === "above" ? i < at : what === "below" ? i >= at : i === at)));
  const keys = chosen.map(({ c }) => c.key).filter((k): k is string => !!k);
  // A paired note's cells are its code blocks: they go by place (the core matches them to the
  // sidecar's cells).
  const blocks = chosen.map(({ i }) => i);
  const paired = !!doc.notebook.paired;
  if (what === "cell-next") {
    if (at === cells.length - 1) insertCell(view, at, "code", "below");
    else stepCell(view, 1);
  }
  if (!(paired ? blocks.length : keys.length)) {
    if (what === "cell" || what === "cell-next") notify("Put the cursor in a code cell to run it", "warn");
    return;
  }
  let opts: Parameters<typeof api.kernelRun>[2] = paired ? { blocks } : {};
  // Ask what needs asking (the kernel; a notebook in the sidecar's place), then run.
  for (let attempt = 0; attempt < 4; attempt++) {
    try {
      const r = await api.kernelRun(path, keys, opts);
      if (r.skipped) notify(r.skipped === 1 ? "A cell with #| eval: false was not run" : `${r.skipped} cells with #| eval: false were not run`, "info", 6000);
      if (paired && r.notebook) {
        // The sidecar's cells now stand for the note's blocks.
        doc.notebook.update(r.notebook);
        view.dispatch({ effects: [setCells.of(cellsAtLines(view.state.doc, r.notebook.cells)), refreshOutputs.of(null)] });
      }
      return;
    } catch (e) {
      if (!(e instanceof RpcError)) return report(e);
      if (e.code === "no_kernel" || e.code === "kernel_missing") {
        if (e.code === "kernel_missing") notify(e.message, "warn", 0);
        if (!(await chooseKernel(path, e.code === "kernel_missing" ? "Run with another kernel" : undefined))) return;
        if (paired) await doc.reload().catch(() => {});
      } else if (e.code === "sidecar_exists") {
        const ok = await confirmModal(`${e.message} Move it to the trash and keep this note's outputs there instead?`, "Replace it");
        if (!ok) return;
        opts = { ...opts, on_existing: "replace" };
      } else if (e.code === "sidecar_changed") {
        const ok = await confirmModal(`${e.message} Keep that version as a separate notebook (“… (edited).ipynb”) and go on?`, "Keep a copy and go on");
        if (!ok) return;
        opts = { ...opts, on_changed: "copy" };
      } else return report(e);
    }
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
  openNote(note: string) {
    host.open(note, { mode: "current" });
  },
  unpair(v: EditorView) {
    const p = pathOf(v);
    if (p) void unpair(p);
  },
};

/** Make a sidecar a notebook of its own (or, from a paired note, its sidecar). */
async function unpair(path: string) {
  const side = path.endsWith(".ipynb") ? path : getDoc(path)?.notebook?.paired;
  if (!side) return notify("This note has no outputs notebook", "warn");
  try {
    await api.notebookUnpair(side);
    notify(`${side.split("/").pop()} is a notebook of its own now`);
  } catch (e) {
    report(e);
  }
}

/** A notebook made a note with its outputs beside it, or a note that runs made a notebook. */
async function convert(to: "note" | "notebook") {
  const path = currentPath();
  const name = path?.split("/").pop() ?? "";
  if (to === "note" && !path?.toLowerCase().endsWith(".ipynb")) return notify("Open a notebook (.ipynb) first", "warn");
  if (to === "notebook" && (!path || !isMarkdownPath(path))) return notify("Open a note that runs (with jupyter: in its frontmatter) first", "warn");
  const stem = noteStem(name.replace(/\.ipynb$/i, ""));
  const ok = await confirmModal(
    to === "note"
      ? `Make ${name} a note? ${stem}.md gets its text, and _${stem}.ipynb beside it keeps its outputs. Links to the notebook go to the note.`
      : `Make ${name} a notebook? ${stem}.ipynb gets its text and its outputs, and the outputs notebook beside it goes to the trash.`,
    "Convert",
  );
  if (!ok) return;
  await flushAll();
  try {
    const r = await (to === "note" ? api.notebookToNote(path!) : api.notebookToNotebook(path!));
    await openPath(r.path, { mode: "current" });
    notify(`${name} is ${r.path.split("/").pop()} now`);
  } catch (e) {
    notify(`${name} was not converted: ${(e as Error)?.message ?? e}`, "error", 12000);
  }
}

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
    // `jupyter:` left a note that had outputs beside it: keep them as a notebook, or not.
    setUnpairedHook((note, side) => {
      void (async () => {
        const keep = await confirmModal(`${note.split("/").pop()} no longer runs as a notebook. Keep ${side.split("/").pop()} as a notebook of its own? (No moves it to the trash.)`, "Keep it");
        await (keep ? api.notebookUnpair(side) : api.trash(side)).catch(report);
      })();
    });
    ctx.onDisable(() => {
      setNotebookActions(null);
      setUnpairedHook(null);
    });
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
      {
        id: "notebook:unpair",
        title: "Notebook: make the outputs a notebook of its own",
        run: () => {
          const v = currentView();
          const p = v ? pathOf(v) : null;
          if (!p) return notify("Open a paired note or its outputs notebook first", "warn");
          void unpair(p);
        },
      },
      { id: "notebook:to-note", title: "Notebook: make the notebook a note, its outputs beside it", run: () => convert("note") },
      { id: "notebook:to-notebook", title: "Notebook: make the note a notebook of its own", run: () => convert("notebook") },
    );
    ctx.registerCommand(
      {
        id: "notebook:split-cell",
        title: "Notebook: split the cell at the cursor",
        run: cellEdit((v) => splitCell(v) || notify("Put the cursor on the line the new cell should start with", "warn")),
      },
      {
        id: "notebook:merge-cell",
        title: "Notebook: merge the cell with the one above",
        run: cellEdit((v, i) => mergeUp(v, i) || notify("This is the first cell", "warn")),
      },
      { id: "notebook:insert-code-below", title: "Notebook: insert a code cell below", run: inNotebook((v, i) => insertCell(v, i, "code", "below")) },
      { id: "notebook:insert-markdown-below", title: "Notebook: insert a Markdown cell below", run: cellEdit((v, i) => insertCell(v, i, "markdown", "below")) },
      { id: "notebook:to-code", title: "Notebook: make the cell a code cell", run: kind("code") },
      { id: "notebook:to-markdown", title: "Notebook: make the cell a Markdown cell", run: kind("markdown") },
      { id: "notebook:to-raw", title: "Notebook: make the cell a raw cell", run: kind("raw") },
      { id: "notebook:next-cell", title: "Notebook: go to the next cell", run: inNotebook((v) => stepCell(v, 1)) },
      { id: "notebook:prev-cell", title: "Notebook: go to the previous cell", run: inNotebook((v) => stepCell(v, -1)) },
    );
  },
};
