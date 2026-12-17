// The cell map of a notebook in the editor: where each cell of the text view starts, kept in a
// state field and moved through every edit, and the edits that change cells (split, merge, kind,
// insert), which change the text and the map together. No DOM here, so it is unit tested
// (test/unit/notebook.test.ts); editor/notebook.ts draws the dividers and outputs.

import { invertedEffects } from "@codemirror/commands";
import { Facet, StateEffect, StateField, type EditorState, type Text, type Transaction, type TransactionSpec } from "@codemirror/state";
import type { WidgetState } from "../render/widgethost";
import type { CellKind, CellSpan, CellThread, NbOutput, NotebookPayload } from "../types";
import { fenceLang } from "./pandoc";

/** What the cell edits need from an editor (an EditorView has it all). */
export interface CellTarget {
  state: EditorState;
  dispatch(spec: TransactionSpec): void;
  focus?(): void;
}

/** A cell in the editor: its kind, its key, and the offset of its first line. A paired note's
 * code block also has the end of its closing fence and its code. */
export interface Cell {
  kind: CellKind;
  from: number;
  key: string | null;
  to?: number;
  source?: string;
}

/** A short hash of text (FNV-1a, 32 bits), the same as the core's `notebook::fnv`. */
export function fnv(s: string): string {
  let h = 0x811c9dc5;
  for (const b of new TextEncoder().encode(s)) {
    h ^= b;
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(16).padStart(8, "0");
}

/** Whether a fence's info (` ```python`, ` ```{python}`, ` ```py title="x"`) names the
 * language, as the core decides (`notebook::runs_in`). */
export function runsIn(info: string, language: string): boolean {
  // `{r, echo=FALSE}` is R's cell (editor/pandoc.ts); IRkernel calls its language "R".
  const word = fenceLang(info).toLowerCase();
  const lang = language.toLowerCase();
  return word === lang || (lang === "python" && ["py", "python3", "ipython"].includes(word));
}

/** A paired note's code blocks: fences in the kernel's language, outside the frontmatter and
 * other blocks (as the core's `md_cells` finds them). `from` is the opening fence line's start,
 * `to` the closing fence line's end. */
export function codeBlocks(text: string, language: string): { from: number; to: number; source: string }[] {
  const lines = text.split("\n");
  const starts: number[] = [];
  let off = 0;
  for (const l of lines) {
    starts.push(off);
    off += l.length + 1;
  }
  let i = 0;
  if (lines[0]?.trimEnd() === "---") {
    const close = lines.findIndex((l, k) => k > 0 && (l.trimEnd() === "---" || l.trimEnd() === "..."));
    if (close > 0) i = close + 1;
  }
  const fenceOf = (l: string) => /^\s*(`{3,}|~{3,})(.*)$/.exec(l);
  const closes = (l: string, fence: string) => {
    const t = l.trim();
    return t.length >= fence.length && [...t].every((c) => c === fence[0]);
  };
  const out: { from: number; to: number; source: string }[] = [];
  let other: string | null = null;
  for (; i < lines.length; i++) {
    if (other) {
      if (closes(lines[i], other)) other = null;
      continue;
    }
    const f = fenceOf(lines[i]);
    if (!f || ![...f[1]].every((c) => c === f[1][0])) continue;
    if (!runsIn(f[2], language)) {
      other = f[1];
      continue;
    }
    let j = i + 1;
    while (j < lines.length && !closes(lines[j], f[1])) j++;
    const last = Math.min(j, lines.length - 1);
    out.push({ from: starts[i], to: starts[last] + lines[last].length, source: lines.slice(i + 1, Math.min(j, lines.length)).join("\n") });
    i = j;
  }
  return out;
}

/** A paired note's cells: its code blocks, each keeping the key of the block that was there
 * (`prev` moved through `map`), or from `spans` (lines from the core) when the view starts. */
export function deriveCells(doc: Text, language: string, prev: readonly Cell[], map?: (pos: number) => number, spans?: CellSpan[]): Cell[] {
  const keys = new Map<number, string | null>();
  for (const c of prev) keys.set(map ? map(c.from) : c.from, c.key);
  if (spans) for (const s of spans) if (s.start < doc.lines) keys.set(doc.line(s.start + 1).from, s.key);
  return codeBlocks(doc.toString(), language).map((b) => ({ kind: "code" as CellKind, from: b.from, to: b.to, source: b.source, key: keys.get(b.from) ?? null }));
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
  /** A paired note: its sidecar's path (null for a notebook), and whether the sidecar is there
   * and the note's. */
  paired: string | null = null;
  sidecar: "none" | "ours" | "other" = "none";
  /** A paired note's code that made each cell's outputs (hashes), to tell when it changed. */
  ran = new Map<string, string>();
  /** The widget state saved in the notebook. */
  widgets: WidgetState | null = null;
  /** Comments on the code cells, by key; `commentsVersion` counts their changes. */
  comments = new Map<string, CellThread[]>();
  commentsVersion = 0;

  constructor(p: NotebookPayload) {
    this.update(p);
  }

  update(p: NotebookPayload) {
    this.language = p.language || "python";
    this.kernel = p.kernel;
    this.spans = p.cells.map(({ kind, start, key }) => ({ kind, start, key }));
    // Outputs that did not change keep their object, so their views (live widgets among them)
    // are not drawn again.
    const before = this.outputs;
    const same = (a: CellOutputs | undefined, count: number | null, outputs: NbOutput[]) => !!a && a.count === count && JSON.stringify(a.outputs) === JSON.stringify(outputs);
    this.outputs = new Map();
    this.ran = new Map();
    this.paired = p.paired ?? null;
    this.sidecar = p.sidecar ?? "none";
    this.widgets = p.widgets ?? null;
    for (const c of p.cells) {
      if (c.kind === "code" && c.key) {
        const count = c.execution_count ?? null;
        const outputs = c.outputs ?? [];
        const old = before.get(c.key);
        this.outputs.set(c.key, same(old, count, outputs) ? old! : { count, outputs });
      }
      if (c.key && c.ran) this.ran.set(c.key, c.ran);
    }
    this.setComments(Object.fromEntries(p.cells.filter((c) => c.key && c.comments?.length).map((c) => [c.key!, c.comments!])));
  }

  /** The code cells' comments, by key (from the file, or after a save moved them with their
   * lines). */
  setComments(byKey: Record<string, CellThread[]> | undefined) {
    const next = new Map(Object.entries(byKey ?? {}));
    const key = (m: Map<string, CellThread[]>) => JSON.stringify([...m].sort(([a], [b]) => a.localeCompare(b)));
    if (key(next) === key(this.comments)) return;
    this.comments = next;
    this.commentsVersion++;
  }

  /** A `kernel` event from the core: the kernel's state, or a cell's progress and outputs. */
  applyKernel(d: { kind: string; state: string; kernel?: string; message?: string | null; key?: string; ms?: number; execution_count?: number | null; outputs?: NbOutput[]; ran?: string }) {
    if (d.kind === "status") {
      this.kernelState = { state: d.state, name: d.kernel ?? this.kernelState.name, message: d.message ?? null };
      if (d.state === "dead" || d.state === "off") {
        for (const [k, r] of this.runs) if (r.state === "queued" || r.state === "running") this.runs.set(k, { state: "aborted" });
      }
    } else if (d.kind === "cell" && d.key) {
      this.runs.set(d.key, { state: d.state, ms: d.ms });
      if (d.ran) this.ran.set(d.key, d.ran);
      if (d.outputs) {
        const count = d.execution_count ?? this.outputs.get(d.key)?.count ?? null;
        this.outputs.set(d.key, { count, outputs: d.outputs });
      }
    }
  }
}

interface Setup {
  model: NotebookModel;
  /** The notebook's widgets (live, or from the saved state). */
  widgets?: import("../render/widgethost").WidgetSource;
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

/** A paired note's blocks at the lines the core gives (blocks start anywhere: unlike a
 * notebook's first cell, the first block is not at the top). */
export function cellsAtLines(doc: Text, spans: CellSpan[]): Cell[] {
  return spans.filter((s) => s.start < doc.lines).map((s) => ({ kind: s.kind, key: s.key, from: doc.line(s.start + 1).from }));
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
    if (!s) return [];
    // A paired note's cells are its code blocks, found in its text.
    if (s.model.paired) return deriveCells(state.doc, s.model.language, [], undefined, s.cells);
    return cellsFromSpans(state.doc, s.cells);
  },
  update(cells, tr) {
    const s = tr.state.facet(setupFacet);
    for (const e of tr.effects) {
      if (!e.is(setCells)) continue;
      return s?.model.paired ? deriveCells(tr.state.doc, s.model.language, e.value) : e.value;
    }
    if (!tr.docChanged) return cells;
    if (s?.model.paired) return deriveCells(tr.state.doc, s.model.language, cells, (p) => tr.changes.mapPos(p, -1));
    return cells.length ? mapCells(cells, tr) : cells;
  },
});

/** Whether a paired note's block has changed since the code that made its outputs ran. */
export function codeChanged(model: NotebookModel, c: Cell): boolean {
  if (!model.paired || !c.key || c.source == null) return false;
  const ran = model.ran.get(c.key);
  return ran != null && ran !== fnv(c.source);
}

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
  // A paired note: a new code block after this one (or after the cursor's line).
  if (s.facet(setupFacet)?.model.paired) {
    if (kind !== "code") return false;
    const c = cells[i];
    const at = c && where === "below" && c.to != null ? c.to : s.doc.lineAt(s.selection.main.head).to;
    const insert = `\n\n\`\`\`${language(s)}\n\n\`\`\``;
    view.dispatch({ changes: { from: at, insert }, selection: { anchor: at + insert.length - 4 }, scrollIntoView: true, userEvent: "input.notebook" });
    view.focus?.();
    return true;
  }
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

