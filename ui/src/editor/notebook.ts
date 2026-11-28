// Notebooks in the editor. A notebook opens as its text view (Markdown with code cells as fenced
// blocks; see crates/ox-core/src/notebook.rs) and its cell map (editor/cells.ts). Dividers
// between cells show each cell's kind and a menu; under each code cell go its saved outputs.

import { RangeSetBuilder, StateField, type EditorState, type Extension } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import { renderOutputs } from "../render/outputs";
import { config } from "../state";
import type { CellKind, CellSpan } from "../types";
import { cellEnd, cellHistory, cellsField, insertCell, KIND_NAMES, mergeUp, refreshOutputs, setCells, setKind, setupFacet, type CellOutputs, type NotebookModel } from "./cells";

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

class DividerWidget extends WidgetType {
  constructor(
    readonly index: number,
    readonly kind: CellKind,
    readonly count: number | null,
  ) {
    super();
  }
  eq(o: DividerWidget) {
    return o.index === this.index && o.kind === this.kind && o.count === this.count;
  }
  toDOM(view: EditorView) {
    const el = document.createElement("div");
    el.className = `nb-divider nb-divider-${this.kind}`;
    el.dataset.cell = String(this.index);
    const label = document.createElement("span");
    label.className = "nb-kind";
    label.textContent = this.kind === "code" ? `${KIND_NAMES.code}${this.count != null ? ` [${this.count}]` : ""}` : KIND_NAMES[this.kind];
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
    el.append(label, btn);
    return el;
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
  ) {
    super();
  }
  eq(o: OutputWidget) {
    return o.key === this.key && o.out === this.out;
  }
  toDOM() {
    const el = document.createElement("div");
    el.className = "nb-outputs";
    el.dataset.key = this.key;
    const lines = Number(config()?.plugins?.notebook?.output_lines) || 40;
    cleanups.set(el, renderOutputs(el, this.out.outputs, { maxLines: lines }));
    return el;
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
  const b = new RangeSetBuilder<Decoration>();
  cells.forEach((c, i) => {
    const out = c.kind === "code" && c.key ? model?.outputs.get(c.key) : undefined;
    if (i > 0 || c.kind === "code") b.add(c.from, c.from, Decoration.widget({ widget: new DividerWidget(i, c.kind, out?.count ?? null), block: true, side: -1 }));
    if (out?.outputs.length) {
      const end = cellEnd(state.doc, cells, i);
      b.add(end, end, Decoration.widget({ widget: new OutputWidget(c.key!, out), block: true, side: 1 }));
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

/** The editor side of a notebook: its cell map, dividers and outputs. `cells` is the map of the
 * text the view starts with. */
export function notebookExtension(model: NotebookModel, cells: CellSpan[]): Extension {
  return [
    setupFacet.of({ model, cells }),
    cellsField,
    decorations,
    cellHistory,
    EditorView.editorAttributes.of({ class: "ox-notebook" }),
  ];
}
