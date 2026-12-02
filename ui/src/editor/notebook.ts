// Notebooks in the editor. A notebook opens as its text view (Markdown with code cells as fenced
// blocks; see crates/ox-core/src/notebook.rs) and its cell map (editor/cells.ts). Dividers
// between cells show each cell's kind and a menu; under each code cell go its saved outputs.

import { EditorState, Prec, RangeSetBuilder, StateField, type Extension } from "@codemirror/state";
import { Decoration, EditorView, keymap, showPanel, WidgetType, type DecorationSet, type Panel } from "@codemirror/view";
import { renderOutputs } from "../render/outputs";
import { blockShell } from "./blockshell";
import type { WidgetSource } from "../render/widgethost";
import { config, features } from "../state";
import type { CellKind, CellSpan } from "../types";
import { Facet } from "@codemirror/state";
import { cellEnd, cellHistory, cellsField, codeChanged, currentCell, insertCell, KIND_NAMES, mergeUp, refreshOutputs, setCells, setKind, setupFacet, type CellOutputs, type CellRun, type NotebookModel } from "./cells";

/** A sidecar shown on its own: the note whose outputs it holds (it is read-only). */
const sidecarOf = Facet.define<string, string | null>({ combine: (v) => v[0] ?? null });

export type RunWhat = "cell" | "cell-next" | "all" | "above" | "below";

/** What the notebook's buttons and keys do. The Notebooks plugin fills this in: running needs
 * the open document (saved first) and the core's kernels. */
export interface NotebookActions {
  /** Run the cell at `cell` (default: the cursor's), or all, or those above or below it. */
  run(view: EditorView, what: RunWhat, cell?: number): void;
  interrupt(view: EditorView): void;
  restart(view: EditorView): void;
  clear(view: EditorView): void;
  chooseKernel(view: EditorView): void;
  /** Open a sidecar's note. */
  openNote(note: string): void;
  /** Make a sidecar a notebook of its own. */
  unpair(view: EditorView): void;
}

let actions: NotebookActions | null = null;
export function setNotebookActions(a: NotebookActions | null) {
  actions = a;
}

export * from "./cells";

// ---------------------------------------------------------------------------------------------
// Dividers and outputs

let openMenu: HTMLElement | null = null;
function closeMenu() {
  openMenu?.remove();
  openMenu = null;
}

function showMenu(view: EditorView, anchor: HTMLElement, index: number) {
  closeMenu();
  const cells = view.state.field(cellsField);
  const c = cells[index];
  if (!c) return;
  const menu = document.createElement("div");
  menu.className = "context-menu nb-menu";
  const item = (label: string, run: () => void, disabled = false) => {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    b.disabled = disabled;
    b.onclick = () => {
      closeMenu();
      run();
    };
    menu.append(b);
  };
  for (const k of ["code", "markdown", "raw"] as CellKind[]) item(c.kind === k ? `${KIND_NAMES[k]} ✓` : `Make it ${KIND_NAMES[k].toLowerCase()}`, () => setKind(view, index, k), c.kind === k);
  if (index > 0) item("Merge with the cell above", () => mergeUp(view, index));
  item("Insert a code cell above", () => insertCell(view, index, "code", "above"));
  item("Insert a Markdown cell above", () => insertCell(view, index, "markdown", "above"));
  const r = anchor.getBoundingClientRect();
  menu.style.left = `${Math.min(r.left, window.innerWidth - 240)}px`;
  menu.style.top = `${r.bottom + 4}px`;
  document.body.append(menu);
  openMenu = menu;
  setTimeout(() => {
    const away = (e: Event) => {
      if (!menu.contains(e.target as Node)) {
        closeMenu();
        document.removeEventListener("mousedown", away, true);
        document.removeEventListener("keydown", esc, true);
      }
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape") away(e);
    };
    document.addEventListener("mousedown", away, true);
    document.addEventListener("keydown", esc, true);
  });
}

/** A cell's last run, as shown on its divider. */
function runLabel(r: CellRun | undefined): string {
  if (!r) return "";
  const secs = r.ms != null ? (r.ms < 1000 ? `${r.ms} ms` : `${(r.ms / 1000).toFixed(1)} s`) : "";
  switch (r.state) {
    case "queued":
      return "queued";
    case "running":
      return "running";
    case "done":
      return secs;
    case "error":
      return secs ? `error · ${secs}` : "error";
    case "aborted":
      return "not run";
    default:
      return "";
  }
}

class DividerWidget extends WidgetType {
  constructor(
    readonly index: number,
    readonly kind: CellKind,
    readonly count: number | null,
    readonly run: CellRun | undefined,
    /** A paired note's block: no cell menu (its cells are its code blocks). */
    readonly paired = false,
    /** Its code changed since its outputs were made. */
    readonly changed = false,
    readonly readOnly = false,
  ) {
    super();
  }
  eq(o: DividerWidget) {
    return o.index === this.index && o.kind === this.kind && o.count === this.count && o.run?.state === this.run?.state && o.run?.ms === this.run?.ms && o.paired === this.paired && o.changed === this.changed && o.readOnly === this.readOnly;
  }
  toDOM(view: EditorView) {
    const el = document.createElement("div");
    el.className = `nb-divider nb-divider-${this.kind}${this.paired ? " nb-divider-paired" : ""}`;
    el.dataset.cell = String(this.index);
    if (this.kind === "code" && !this.readOnly && features().kernels) {
      const run = document.createElement("button");
      run.type = "button";
      run.className = "nb-run-btn";
      run.textContent = "▶";
      run.title = "Run this cell (Ctrl+Enter)";
      run.setAttribute("aria-label", `Run cell ${this.index + 1}`);
      run.onmousedown = (e) => e.preventDefault();
      run.onclick = (e) => {
        e.preventDefault();
        actions?.run(view, "cell", this.index);
      };
      el.append(run);
    }
    const label = document.createElement("span");
    label.className = "nb-kind";
    label.textContent = this.kind === "code" ? `${KIND_NAMES.code}${this.count != null ? ` [${this.count}]` : ""}` : KIND_NAMES[this.kind];
    el.append(label);
    if (this.run && this.kind === "code") {
      const st = document.createElement("span");
      st.className = `nb-run nb-run-${this.run.state}`;
      st.textContent = runLabel(this.run);
      el.append(st);
    }
    if (this.changed) {
      const ch = document.createElement("span");
      ch.className = "nb-changed";
      ch.textContent = "code changed";
      ch.title = "The outputs below are from the code as it was when it last ran";
      el.append(ch);
    }
    if (this.paired || this.readOnly) return blockShell(el, "nb-divider-shell");
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "nb-cell-menu";
    btn.textContent = "⋯";
    btn.title = "Cell: kind, merge, insert";
    btn.setAttribute("aria-label", `Cell ${this.index + 1} menu`);
    btn.onmousedown = (e) => e.preventDefault();
    btn.onclick = (e) => {
      e.preventDefault();
      showMenu(view, btn, this.index);
    };
    el.append(btn);
    return blockShell(el, "nb-divider-shell");
  }
  ignoreEvent() {
    return true;
  }
}

const cleanups = new WeakMap<HTMLElement, () => void>();

class OutputWidget extends WidgetType {
  constructor(
    readonly key: string,
    readonly out: CellOutputs,
    readonly stale = false,
  ) {
    super();
  }
  eq(o: OutputWidget) {
    return o.key === this.key && o.out === this.out && o.stale === this.stale;
  }
  toDOM(view: EditorView) {
    const el = document.createElement("div");
    el.className = `nb-outputs${this.stale ? " nb-stale" : ""}`;
    el.dataset.key = this.key;
    const lines = Number(config()?.plugins?.notebook?.output_lines) || 40;
    const widgets = view.state.facet(setupFacet)?.widgets;
    const shell = blockShell(el, "nb-outputs-shell");
    cleanups.set(shell, renderOutputs(el, this.out.outputs, { maxLines: lines, widgets }));
    return shell;
  }
  destroy(dom: HTMLElement) {
    cleanups.get(dom)?.();
  }
  ignoreEvent() {
    return true;
  }
}

function build(state: EditorState): DecorationSet {
  const model = state.facet(setupFacet)?.model;
  const cells = state.field(cellsField);
  const paired = !!model?.paired;
  const readOnly = !!state.facet(sidecarOf);
  const b = new RangeSetBuilder<Decoration>();
  cells.forEach((c, i) => {
    const out = c.kind === "code" && c.key ? model?.outputs.get(c.key) : undefined;
    const run = c.key ? model?.runs.get(c.key) : undefined;
    const changed = !!model && codeChanged(model, c);
    if (i > 0 || c.kind === "code") b.add(c.from, c.from, Decoration.widget({ widget: new DividerWidget(i, c.kind, out?.count ?? null, run, paired, changed, readOnly), block: true, side: -1 }));
    if (out?.outputs.length) {
      const end = paired && c.to != null ? c.to : cellEnd(state.doc, cells, i);
      b.add(end, end, Decoration.widget({ widget: new OutputWidget(c.key!, out, changed), block: true, side: 1 }));
    }
  });
  return b.finish();
}

const decorations = StateField.define<DecorationSet>({
  create: build,
  update(d, tr) {
    if (tr.docChanged || tr.effects.some((e) => e.is(setCells) || e.is(refreshOutputs))) return build(tr.state);
    return d;
  },
  provide: (f) => EditorView.decorations.from(f),
});

const STATE_NAMES: Record<string, string> = { off: "not running", starting: "starting…", idle: "idle", busy: "busy", dead: "stopped" };

/** The bar above a notebook: its kernel and what it is doing, and run all, interrupt, restart
 * and clear. */
function toolbar(view: EditorView): Panel {
  const dom = document.createElement("div");
  dom.className = "nb-toolbar";
  const note = view.state.facet(sidecarOf);
  if (note) {
    // A sidecar: read-only, its note is where the work is.
    dom.classList.add("nb-sidecar");
    const text = document.createElement("span");
    text.textContent = `The outputs of ${note.split("/").pop()}, kept by Ox. Edit and run the note.`;
    const open = document.createElement("button");
    open.type = "button";
    open.className = "btn small primary";
    open.textContent = `Open ${note.split("/").pop()}`;
    open.onclick = () => actions?.openNote(note);
    const own = document.createElement("button");
    own.type = "button";
    own.className = "btn small";
    own.textContent = "Make it a notebook of its own";
    own.title = "Unpair: this notebook stops following the note (notebook:unpair)";
    own.onclick = () => actions?.unpair(view);
    const spacer = document.createElement("span");
    spacer.className = "spacer";
    dom.append(text, spacer, open, own);
    return { dom, top: true };
  }
  if (!features().kernels) {
    // No Jupyter kernels here (Android): the saved outputs only.
    dom.classList.add("nb-no-kernels");
    const text = document.createElement("span");
    text.textContent = "Cells run on a computer with Jupyter. Here they show their saved outputs.";
    dom.append(text);
    return { dom, top: true };
  }
  const kernel = document.createElement("button");
  kernel.type = "button";
  kernel.className = "nb-kernel";
  kernel.title = "Choose the kernel (notebook:choose-kernel)";
  kernel.onclick = () => actions?.chooseKernel(view);
  const dot = document.createElement("span");
  const name = document.createElement("span");
  name.className = "nb-kernel-name";
  const state = document.createElement("span");
  state.className = "nb-kernel-state";
  kernel.append(dot, name, state);
  const button = (label: string, title: string, run: () => void) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "btn small";
    b.textContent = label;
    b.title = title;
    b.onmousedown = (e) => e.preventDefault();
    b.onclick = run;
    return b;
  };
  const runAll = button("▶ Run all", "Run every code cell (notebook:run-all)", () => actions?.run(view, "all"));
  const stop = button("■ Interrupt", "Stop the cell that runs (notebook:interrupt)", () => actions?.interrupt(view));
  const restart = button("↻ Restart", "Start the kernel again (notebook:restart)", () => actions?.restart(view));
  const clear = button("Clear outputs", "Clear every cell's outputs (notebook:clear-outputs)", () => actions?.clear(view));
  const spacer = document.createElement("span");
  spacer.className = "spacer";
  const outputs = document.createElement("span");
  outputs.className = "nb-sidecar-name";
  dom.append(kernel, outputs, spacer, runAll, stop, restart, clear);
  const render = () => {
    const m = view.state.facet(setupFacet)?.model;
    if (!m) return;
    const ks = m.kernelState;
    dot.className = `nb-kernel-dot nb-kernel-${ks.state}`;
    name.textContent = ks.name ?? m.kernel?.display_name ?? "Choose a kernel";
    state.textContent = m.kernel || ks.name ? STATE_NAMES[ks.state] ?? ks.state : "";
    stop.disabled = ks.state !== "busy";
    restart.disabled = ks.state === "off" || ks.state === "dead";
    outputs.textContent = m.paired ? `outputs in ${m.paired.split("/").pop()}` : "";
  };
  render();
  return {
    dom,
    top: true,
    update(u) {
      if (u.transactions.some((t) => t.effects.some((e) => e.is(refreshOutputs)))) render();
    },
  };
}

/** Ctrl+Enter runs the cell; Shift+Enter, in a code cell, runs it and moves to the next. */
const runKeys = Prec.highest(
  keymap.of([
    {
      key: "Mod-Enter",
      run: (v) => {
        if (!actions || !features().kernels || currentCell(v) < 0) return false;
        actions.run(v, "cell");
        return true;
      },
    },
    {
      key: "Shift-Enter",
      run: (v) => {
        const i = currentCell(v);
        if (!actions || !features().kernels || i < 0 || v.state.field(cellsField)[i].kind !== "code") return false;
        actions.run(v, "cell-next");
        return true;
      },
    },
  ]),
);

/** The editor side of a notebook: its cell map, dividers and outputs. `cells` is the map of the
 * text the view starts with. */
export function notebookExtension(model: NotebookModel, cells: CellSpan[], sidecarFor?: string | null, widgets?: WidgetSource): Extension {
  return [
    ...(sidecarFor ? [sidecarOf.of(sidecarFor), EditorState.readOnly.of(true)] : []),
    setupFacet.of({ model, cells, widgets }),
    cellsField,
    decorations,
    cellHistory,
    runKeys,
    showPanel.of(toolbar),
    EditorView.editorAttributes.of({ class: "ox-notebook" }),
  ];
}
