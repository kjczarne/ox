// The cell map of a notebook in the editor: where each cell of the text view starts, kept in a
// state field and moved through every edit, and the edits that change cells (split, merge, kind,
// insert), which change the text and the map together. No DOM here, so it is unit tested
// (test/unit/notebook.test.ts); editor/notebook.ts draws the dividers and outputs.

import { invertedEffects } from "@codemirror/commands";
import { Facet, StateEffect, StateField, type EditorState, type Text, type Transaction, type TransactionSpec } from "@codemirror/state";
import type { CellKind, CellSpan, NbOutput, NotebookPayload } from "../types";

/** What the cell edits need from an editor (an EditorView has it all). */
export interface CellTarget {
  state: EditorState;
  dispatch(spec: TransactionSpec): void;
  focus?(): void;
}

/** A cell in the editor: its kind, its key, and the offset of its first line. */
export interface Cell {
  kind: CellKind;
  from: number;
  key: string | null;
}

export interface KernelState {
  state: string;
  name: string | null;
  message: string | null;
}

export interface CellRun {
  /** queued, running, done, error or aborted */
  state: string;
  /** How long it ran. */
  ms?: number;
}

export interface CellOutputs {
  count: number | null;
  outputs: NbOutput[];
}

/** What a notebook's views share: the language, and the outputs of the cells by key. */
export class NotebookModel {
  language = "python";
  kernel: NotebookPayload["kernel"] = null;
  outputs = new Map<string, CellOutputs>();
  /** The cell map of the saved text, for views opened later and for saves without a view. */
  spans: CellSpan[] = [];
  /** The notebook's kernel: off, starting, idle, busy, dead; its name; why it stopped. */
  kernelState: KernelState = { state: "off", name: null, message: null };
  /** Cells queued, running or run in this session, by key. */
  runs = new Map<string, CellRun>();

  constructor(p: NotebookPayload) {
    this.update(p);
  }

  update(p: NotebookPayload) {
    this.language = p.language || "python";
    this.kernel = p.kernel;
    this.spans = p.cells.map(({ kind, start, key }) => ({ kind, start, key }));
    this.outputs = new Map();
    for (const c of p.cells) {
      if (c.kind === "code" && c.key) this.outputs.set(c.key, { count: c.execution_count ?? null, outputs: c.outputs ?? [] });
    }
  }

  /** A `kernel` event from the core: the kernel's state, or a cell's progress and outputs. */
  applyKernel(d: { kind: string; state: string; kernel?: string; message?: string | null; key?: string; ms?: number; execution_count?: number | null; outputs?: NbOutput[] }) {
    if (d.kind === "status") {
      this.kernelState = { state: d.state, name: d.kernel ?? this.kernelState.name, message: d.message ?? null };
      if (d.state === "dead" || d.state === "off") {
        for (const [k, r] of this.runs) if (r.state === "queued" || r.state === "running") this.runs.set(k, { state: "aborted" });
      }
    } else if (d.kind === "cell" && d.key) {
      this.runs.set(d.key, { state: d.state, ms: d.ms });
      if (d.outputs) {
        const count = d.execution_count ?? this.outputs.get(d.key)?.count ?? null;
        this.outputs.set(d.key, { count, outputs: d.outputs });
      }
    }
  }
}

interface Setup {
  model: NotebookModel;
  cells: CellSpan[];
}

export const setupFacet = Facet.define<Setup, Setup | null>({ combine: (v) => v[0] ?? null });

/** Replace the cell map (positions in the transaction's new document). */
export const setCells = StateEffect.define<Cell[]>({
  map: (cells, mapping) => cells.map((c, i) => ({ ...c, from: i === 0 ? 0 : mapping.mapPos(c.from, -1) })),
});

/** The model's outputs changed: draw them again. */
export const refreshOutputs = StateEffect.define<null>();

export function cellsFromSpans(doc: Text, spans: CellSpan[]): Cell[] {
  const cells = spans.map((s) => ({ kind: s.kind, key: s.key, from: doc.line(Math.max(1, Math.min(s.start + 1, doc.lines))).from }));
  cells.sort((a, b) => a.from - b.from);
  const out: Cell[] = [];
  for (const c of cells) {
    if (out.length && out[out.length - 1].from === c.from) out.pop();
    out.push(c);
  }
  if (out.length) out[0].from = 0;
  return out;
}

export function spansFromCells(doc: Text, cells: readonly Cell[]): CellSpan[] {
  return cells.map((c) => ({ kind: c.kind, key: c.key, start: doc.lineAt(Math.min(c.from, doc.length)).number - 1 }));
}

/** Move the cell map through an edit. A cell whose first line was joined onto the line above
 * merges into the cell above; when two cells land on one line, the one with more of its text
 * left stays (so deleting a whole cell leaves the next one). */
export function mapCells(cells: readonly Cell[], tr: Transaction): Cell[] {
  const doc = tr.newDoc;
  const oldLen = tr.startState.doc.length;
  const ranges = cells.map((c, i) => [c.from, i + 1 < cells.length ? cells[i + 1].from : oldLen] as const);
  const deleted = cells.map(() => 0);
  tr.changes.iterChangedRanges((fromA, toA) => {
    ranges.forEach(([a, b], i) => {
      const o = Math.min(b, toA) - Math.max(a, fromA);
      if (o > 0) deleted[i] += o;
    });
  });
  const out: (Cell & { left: number })[] = [];
  cells.forEach((c, i) => {
    const pos = i === 0 ? 0 : tr.changes.mapPos(c.from, -1);
    if (doc.lineAt(pos).from !== pos) return;
    const left = ranges[i][1] - ranges[i][0] - deleted[i];
    const last = out[out.length - 1];
    if (last && last.from === pos) {
      if (left > last.left) out[out.length - 1] = { ...c, from: pos, left };
      return;
    }
    out.push({ ...c, from: pos, left });
  });
  return out.map(({ left: _left, ...c }) => c);
}

export const cellsField = StateField.define<Cell[]>({
  create(state) {
    const s = state.facet(setupFacet);
    return s ? cellsFromSpans(state.doc, s.cells) : [];
  },
  update(cells, tr) {
    for (const e of tr.effects) if (e.is(setCells)) return e.value;
    return tr.docChanged && cells.length ? mapCells(cells, tr) : cells;
  },
});

/** Undo and redo put the cell map back with the text. */
export const cellHistory = invertedEffects.of((tr) => (tr.effects.some((e) => e.is(setCells)) ? [setCells.of(tr.startState.field(cellsField))] : []));

/** The index of the cell holding `pos`. */
export function cellAt(cells: readonly Cell[], pos: number): number {
  let i = 0;
  while (i + 1 < cells.length && cells[i + 1].from <= pos) i++;
  return i;
}

/** Where a cell's text ends: the end of its last line, before the blank line that separates it
 * from the next cell. */
export function cellEnd(doc: Text, cells: readonly Cell[], i: number): number {
  const next = cells[i + 1]?.from;
  if (next == null) return doc.length;
  const before = doc.lineAt(next - 1);
  if (before.length === 0 && before.from > cells[i].from) return doc.lineAt(before.from - 1).to;
  return before.to;
}

export const KIND_NAMES: Record<CellKind, string> = { code: "Code", markdown: "Markdown", raw: "Raw" };

// ---------------------------------------------------------------------------------------------
// Changing cells

export function fenceOf(line: string): { fence: string; info: string } | null {
  const m = /^\s*(`{3,}|~{3,})(.*)$/.exec(line);
  return m ? { fence: m[1], info: m[2].trim() } : null;
}

/** A fence longer than any backtick run at the start of a line in `text`. */
function fenceFor(text: string): string {
  let n = 2;
  for (const l of text.split("\n")) n = Math.max(n, /^\s*(`*)/.exec(l)![1].length);
  return "`".repeat(n + 1);
}

export function language(state: EditorState): string {
  return state.facet(setupFacet)?.model.language ?? "python";
}

/** Dispatch text changes and the cell map that goes with them. `next` gets the change set to
 * place cells in the new text. */
function change(view: CellTarget, changes: { from: number; to?: number; insert?: string }[], next: (map: (pos: number, assoc?: number) => number) => Cell[], cursor?: (map: (pos: number, assoc?: number) => number) => number) {
  const set = view.state.changes(changes);
  const map = (pos: number, assoc = -1) => set.mapPos(pos, assoc);
  const cells = next(map).sort((a, b) => a.from - b.from);
  if (cells.length) cells[0].from = 0;
  view.dispatch({
    changes: set,
    effects: setCells.of(cells),
    selection: cursor ? { anchor: cursor(map) } : undefined,
    scrollIntoView: true,
    userEvent: "input.notebook",
  });
  view.focus?.();
  return true;
}

/** Split the cell at the cursor: a new cell of the same kind starts at the cursor's line. */
export function splitCell(view: CellTarget): boolean {
  const s = view.state;
  const cells = s.field(cellsField);
  if (!cells.length) return false;
  const i = cellAt(cells, s.selection.main.head);
  const c = cells[i];
  const line = s.doc.lineAt(s.selection.main.head);
  if (line.from === c.from) return false;
  const opener = c.kind !== "markdown" ? fenceOf(s.doc.lineAt(c.from).text) : null;
  if (opener && line.from > c.from && line.to < cellEnd(s.doc, cells, i)) {
    // Inside a code block: close it before the line, open a new one at it.
    const insert = `${opener.fence}\n\n${opener.fence}${opener.info}\n`;
    const at = line.from;
    return change(
      view,
      [{ from: at, insert }],
      (map) => [...cells.map((x, j) => ({ ...x, from: j <= i ? x.from : map(x.from) })), { kind: c.kind, key: null, from: at + opener.fence.length + 2 }],
      () => at + insert.length,
    );
  }
  const at = line.from;
  return change(
    view,
    [{ from: at, insert: "\n" }],
    (map) => [...cells.map((x, j) => ({ ...x, from: j <= i ? x.from : map(x.from) })), { kind: c.kind, key: null, from: at + 1 }],
    () => at + 1,
  );
}

/** Merge cell `i` into the cell above it. Between two code cells the fences go, so the code
 * runs on; otherwise the blank line between them goes. */
export function mergeUp(view: CellTarget, i: number): boolean {
  const s = view.state;
  const cells = s.field(cellsField);
  if (i <= 0 || i >= cells.length) return false;
  const prev = cells[i - 1];
  const c = cells[i];
  const doc = s.doc;
  const changes: { from: number; to: number }[] = [];
  const sep = doc.lineAt(c.from - 1);
  const firstLine = doc.lineAt(c.from);
  const prevEnd = cellEnd(doc, cells, i - 1);
  const closer = doc.lineAt(prevEnd);
  if (prev.kind === "code" && c.kind === "code" && fenceOf(closer.text) && fenceOf(firstLine.text)) {
    changes.push({ from: closer.from, to: Math.min(firstLine.to + 1, doc.length) });
  } else if (sep.length === 0 && sep.from > prev.from) {
    changes.push({ from: sep.from, to: c.from });
  }
  return change(view, changes, (map) => cells.filter((_, j) => j !== i).map((x) => ({ ...x, from: map(x.from) })));
}

/** Make cell `i` a cell of `kind`, adding or removing its fences. */
export function setKind(view: CellTarget, i: number, kind: CellKind): boolean {
  const s = view.state;
  const cells = s.field(cellsField);
  const c = cells[i];
  if (!c || c.kind === kind) return false;
  const doc = s.doc;
  const end = cellEnd(doc, cells, i);
  const first = doc.lineAt(c.from);
  const last = doc.lineAt(end);
  const fenced = c.kind !== "markdown" && !!fenceOf(first.text) && last.number > first.number && !!fenceOf(last.text);
  const info = kind === "code" ? language(s) : "raw";
  const changes: { from: number; to?: number; insert?: string }[] = [];
  if (kind === "markdown") {
    if (fenced) changes.push({ from: first.from, to: first.to + 1 }, { from: last.from - 1, to: last.to });
  } else if (fenced) {
    const f = fenceOf(first.text)!;
    changes.push({ from: first.from, to: first.to, insert: `${f.fence}${info}` });
  } else {
    const fence = fenceFor(doc.sliceString(c.from, end));
    changes.push({ from: c.from, insert: `${fence}${info}\n` }, { from: end, insert: `\n${fence}` });
  }
  return change(view, changes, (map) => cells.map((x, j) => ({ ...x, kind: j === i ? kind : x.kind, from: j === i ? x.from : map(x.from) })));
}

/** Insert an empty cell of `kind` above or below cell `i` (or as the first cell). */
export function insertCell(view: CellTarget, i: number, kind: CellKind, where: "above" | "below"): boolean {
  const s = view.state;
  const cells = s.field(cellsField);
  const fence = kind === "markdown" ? "" : `\`\`\`${kind === "code" ? language(s) : "raw"}\n\n\`\`\``;
  // Where the cursor goes inside the new cell: the empty line of a code block, or its start.
  const inner = kind === "markdown" ? 0 : fence.indexOf("\n") + 1;
  if (!cells.length) {
    const text = s.doc.toString();
    const insert = text ? `${fence}\n\n` : fence;
    return change(
      view,
      [{ from: 0, insert }],
      (map) => [{ kind, key: null, from: 0 }, ...(text ? [{ kind: "markdown" as CellKind, key: null, from: map(0, 1) }] : [])],
      () => inner,
    );
  }
  if (where === "above") {
    const at = cells[i].from;
    const insert = `${fence}\n\n`;
    return change(
      view,
      [{ from: at, insert }],
      (map) => [...cells.map((x, j) => ({ ...x, from: j < i ? x.from : j === i ? at + insert.length : map(x.from) })), { kind, key: null, from: at }],
      () => at + inner,
    );
  }
  const at = cellEnd(s.doc, cells, i);
  const insert = `\n\n${fence}`;
  return change(
    view,
    [{ from: at, insert }],
    (map) => [...cells.map((x, j) => ({ ...x, from: j <= i ? x.from : map(x.from, 1) })), { kind, key: null, from: at + 2 }],
    () => at + 2 + inner,
  );
}

/** The index of the cell the cursor is in, or -1 outside a notebook. */
export function currentCell(view: CellTarget): number {
  const cells = view.state.field(cellsField, false);
  return cells?.length ? cellAt(cells, view.state.selection.main.head) : -1;
}

/** Move the cursor to the next or previous cell. */
export function stepCell(view: CellTarget, dir: 1 | -1): boolean {
  const cells = view.state.field(cellsField, false);
  if (!cells?.length) return false;
  const i = Math.max(0, Math.min(cells.length - 1, cellAt(cells, view.state.selection.main.head) + dir));
  const line = view.state.doc.lineAt(cells[i].from);
  const pos = cells[i].kind !== "markdown" && fenceOf(line.text) && line.number < view.state.doc.lines ? view.state.doc.line(line.number + 1).from : line.from;
  view.dispatch({ selection: { anchor: pos }, scrollIntoView: true });
  return true;
}

