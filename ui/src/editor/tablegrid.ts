// Editing a rendered table's cells in place, in live preview. A click on a cell (or
// `table:edit` in the table's text) turns that cell into a small text field showing its
// Markdown. What is typed goes into the note as it is typed, and the table's text is lined up
// again underneath, rewriting only the lines that change. Tab, Enter and the arrow keys move
// between cells; Escape goes back to the note.

import { syntaxTree } from "@codemirror/language";
import { type EditorState, StateEffect, StateField } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { getCM, Vim } from "@replit/codemirror-vim";
import { type MenuItem, popupMenu } from "../render/menu";
import { cellHtml, tableHtml } from "../render/table";
import { wireLinks } from "../render/tasks";
import * as M from "./tablemodel";

/** The table whose cells are being edited, by where it starts. It stays rendered while the
 * selection is in it. */
export const setTableEditing = StateEffect.define<number | null>();
export const tableEditing = StateField.define<number | null>({
  create: () => null,
  update(v, tr) {
    for (const e of tr.effects) if (e.is(setTableEditing)) return e.value;
    return v == null || !tr.docChanged ? v : tr.changes.mapPos(v, -1);
  },
});

/** The grid being edited in each editor. */
const editing = new WeakMap<EditorView, TableGrid>();

/** Opens the table starting at `from` in note `path` in a tab of its own: set by the Table tab plugin while it
 * is on, when rendered tables get a button for it. */
let tabOpener: ((view: EditorView, from: number, path: string) => void) | null = null;
export function setTableTabOpener(f: ((view: EditorView, from: number, path: string) => void) | null) {
  tabOpener = f;
}
export function tableTabOpener() {
  return tabOpener;
}

/** The table commands for a table tab, when one is the active tab: true when it took the
 * command. Set by the Table tab plugin. */
let tabCommand: ((op: M.TableOp | "edit") => boolean) | null = null;
export function setTableTabCommand(f: ((op: M.TableOp | "edit") => boolean) | null) {
  tabCommand = f;
}
export function tableTabCommand(op: M.TableOp | "edit"): boolean {
  return tabCommand?.(op) ?? false;
}

type Caret = "start" | "end";

/** A table in the note's text: its first and last lines, if it starts a line (as rendered
 * tables do). */
export function tableAt(state: EditorState, pos: number): { from: number; to: number } | null {
  const tree = syntaxTree(state);
  for (const side of [1, -1] as const) {
    for (let n: ReturnType<typeof tree.resolveInner> | null = tree.resolveInner(pos, side); n; n = n.parent) {
      if (n.name !== "Table") continue;
      const a = state.doc.lineAt(n.from);
      if (a.from !== n.from) return null;
      return { from: a.from, to: state.doc.lineAt(n.to).to };
    }
  }
  return null;
}

export function caretAt(el: HTMLElement, where: Caret | number) {
  const sel = window.getSelection();
  if (!sel) return;
  const r = document.createRange();
  const text = el.firstChild;
  if (text && text.nodeType === Node.TEXT_NODE && typeof where === "number") r.setStart(text, Math.min(where, text.textContent!.length));
  else {
    r.selectNodeContents(el);
    r.collapse(where === "start");
  }
  r.collapse(true);
  sel.removeAllRanges();
  sel.addRange(r);
}

/** Where the caret is in a one-line field: its offset, and whether it is at either end. */
export function caretIn(el: HTMLElement): { collapsed: boolean; offset: number; start: boolean; end: boolean } {
  const sel = window.getSelection();
  const len = (el.textContent ?? "").length;
  if (!sel || !sel.rangeCount || !el.contains(sel.anchorNode)) return { collapsed: true, offset: len, start: len === 0, end: true };
  const r = sel.getRangeAt(0);
  const before = document.createRange();
  before.selectNodeContents(el);
  before.setEnd(r.startContainer, r.startOffset);
  const offset = before.toString().length;
  return { collapsed: r.collapsed, offset, start: offset === 0, end: offset + r.toString().length >= len };
}

/** The caret's place in the text under a point, if the point is over the field. */
export function offsetAtPoint(el: HTMLElement, x: number, y: number): number | null {
  const doc = document as any;
  let node: Node | null = null;
  let offset = 0;
  if (doc.caretPositionFromPoint) {
    const p = doc.caretPositionFromPoint(x, y);
    if (p) ({ offsetNode: node, offset } = p);
  } else if (doc.caretRangeFromPoint) {
    const r: Range | null = doc.caretRangeFromPoint(x, y);
    if (r) ({ startContainer: node, startOffset: offset } = r);
  }
  return node && el.contains(node) && node.nodeType === Node.TEXT_NODE ? offset : null;
}

export class TableGrid {
  private table: M.Table | null;
  private active: { row: number; col: number; el: HTMLElement } | null = null;
  /** Where editing carries on after a change this grid makes to the rows or columns. */
  private next: { row: number; col: number; caret: Caret | number } | null = null;
  /** Editing started in the table's text, so Escape goes back there. */
  fromSource = false;
  private scroller: HTMLElement | null = null;

  constructor(
    readonly root: HTMLElement,
    readonly view: EditorView,
    private src: string,
    path: string,
    readonly editable: boolean,
  ) {
    this.table = M.parseTable(src);
    (root as any).__grid = this;
    this.draw();
    wireLinks(root, () => path);
    if (!editable) return;
    root.classList.add("ox-table-editable");
    root.addEventListener("mousedown", this.onMouseDown);
    root.addEventListener("contextmenu", this.onContextMenu);
    root.addEventListener("keydown", this.onKey);
    root.addEventListener("input", this.onInput);
    root.addEventListener("compositionend", this.onInput);
    root.addEventListener("focusout", this.onFocusOut);
  }

  /** The grid drawn for the table starting at `from`, if it is on screen. */
  static at(view: EditorView, from: number): TableGrid | null {
    for (const el of view.contentDOM.querySelectorAll<HTMLElement>(".cm-ox-table")) {
      const g = (el as any).__grid as TableGrid | undefined;
      if (g && g.view === view && g.from() === from) return g; // not a table in an embed
    }
    return null;
  }

  /** The grid whose cell has the focus in this editor. */
  static editing(view: EditorView): TableGrid | null {
    const g = editing.get(view);
    return g?.active ? g : null;
  }

  private from(): number | null {
    const wrap = this.root.closest(".cm-ox-block");
    if (!wrap || !this.view.contentDOM.contains(wrap)) return null;
    try {
      return this.view.posAtDOM(wrap);
    } catch {
      return null;
    }
  }

  private draw() {
    const left = this.scroller?.scrollLeft ?? 0;
    const wrap = document.createElement("div");
    wrap.className = "ox-table-wrap";
    wrap.innerHTML = tableHtml(this.src);
    this.root.replaceChildren(wrap);
    this.scroller = wrap;
    wrap.scrollLeft = left;
  }

  private cellEl(row: number, col: number): HTMLElement | null {
    return this.root.querySelector<HTMLElement>(`[data-row="${row}"][data-col="${col}"] > .ox-cell`);
  }

  /** The note's text for the table changed (typed here, undone, or changed on disk). */
  update(src: string) {
    if (src === this.src) return;
    const old = this.table;
    const t = M.parseTable(src);
    this.src = src;
    this.table = t;
    const a = this.active;
    const sameShape = old && t && old.rows.length === t.rows.length && old.align.every((x, i) => x === t.align[i]) && old.align.length === t.align.length;
    if (sameShape && !this.next) {
      for (let r = 0; r < t.rows.length; r++) {
        for (let c = 0; c < t.align.length; c++) {
          if (a && a.row === r && a.col === c) continue;
          if (old.rows[r][c] !== t.rows[r][c]) {
            const el = this.cellEl(r, c);
            if (el) el.innerHTML = cellHtml(t.rows[r][c]);
          }
        }
      }
      if (a && M.cellSource(a.el.textContent ?? "") !== t.rows[a.row][a.col]) {
        a.el.textContent = M.cellText(t.rows[a.row][a.col]);
        caretAt(a.el, "end");
      }
      return;
    }
    // Rows or columns changed: draw it again, and carry on editing where the change says.
    const target = this.next ?? (a ? { row: a.row, col: a.col, caret: caretIn(a.el).offset } : null);
    this.next = null;
    this.active = null;
    this.draw();
    // This runs inside the editor's update: carry on editing once it is over.
    if (target && t) queueMicrotask(() => editing.get(this.view) === this && this.edit(target.row, target.col, { caret: target.caret }));
  }

  /** Edit a cell: it shows its Markdown, with the caret at a point, an end, or a place in it. */
  edit(row: number, col: number, opts: { caret?: Caret | number; point?: { x: number; y: number } } = {}) {
    const t = this.table;
    if (!this.editable || !t) return;
    row = Math.max(0, Math.min(row, t.rows.length - 1));
    col = Math.max(0, Math.min(col, t.align.length - 1));
    const el = this.cellEl(row, col);
    if (!el) return;
    if (this.active && this.active.el !== el) this.close();
    const other = editing.get(this.view);
    if (other && other !== this) other.stop();
    editing.set(this.view, this);
    const from = this.from();
    if (from != null && this.view.state.field(tableEditing, false) !== from) this.view.dispatch({ effects: setTableEditing.of(from) });
    if (this.active?.el !== el) {
      el.textContent = M.cellText(t.rows[row][col]);
      try {
        el.contentEditable = "plaintext-only";
      } catch {
        el.contentEditable = "true";
      }
      el.classList.add("ox-cell-edit");
      el.parentElement!.classList.add("ox-cell-active");
      this.active = { row, col, el };
    }
    el.focus({ preventScroll: true });
    const at = opts.point ? offsetAtPoint(el, opts.point.x, opts.point.y) : null;
    caretAt(el, at ?? opts.caret ?? "end");
    el.parentElement!.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  /** The cell being edited shows its result again. */
  private close() {
    const a = this.active;
    if (!a) return;
    this.active = null;
    a.el.removeAttribute("contenteditable");
    a.el.classList.remove("ox-cell-edit");
    a.el.parentElement?.classList.remove("ox-cell-active");
    if (this.table?.rows[a.row]) a.el.innerHTML = cellHtml(this.table.rows[a.row][a.col]);
  }

  /** Stop editing; the note's editor carries on where it was (or where `cursor` says). */
  stop(cursor?: number) {
    this.close();
    if (editing.get(this.view) === this) editing.delete(this.view);
    this.fromSource = false;
    const spec: Parameters<EditorView["dispatch"]>[0] = { effects: setTableEditing.of(null) };
    if (cursor != null) Object.assign(spec, { selection: { anchor: cursor }, scrollIntoView: true });
    if (this.view.state.field(tableEditing, false) != null || cursor != null) this.view.dispatch(spec);
  }

  /** Go back to the note: above or below the table, or (Escape) where editing came from. */
  private leave(where: "above" | "below" | "escape") {
    const a = this.active;
    const from = this.from();
    if (from == null || !a) return this.stop();
    const doc = this.view.state.doc;
    const to = from + this.src.length;
    let pos: number;
    if (where === "escape" && this.fromSource) pos = from + M.cellOffset(this.src, a.row, a.col, true);
    else if (where === "above") pos = from > 0 ? from - 1 : from;
    else pos = to < doc.length ? to + 1 : to;
    this.stop(pos);
    this.view.focus();
    if (where === "escape") {
      const cm = getCM(this.view) as any;
      if (cm?.state?.vim?.insertMode) Vim.exitInsertMode(cm);
    }
  }

  /** Give the focus back to the cell being edited (after the palette, say). */
  refocus(): boolean {
    const a = this.active;
    if (!a || !a.el.isConnected) return false;
    a.el.focus({ preventScroll: true });
    return true;
  }

  /** Write a changed table into the note, lined up, then edit `next` if rows or columns moved. */
  private write(t: M.Table, next?: { row: number; col: number; caret: Caret | number }) {
    const from = this.from();
    if (from == null) return;
    if (this.view.state.doc.sliceString(from, from + this.src.length) !== this.src) return;
    const d = M.lineDiff(this.src, M.formatTable(t));
    if (!d) {
      if (next) this.edit(next.row, next.col, { caret: next.caret });
      return;
    }
    this.next = next ?? null;
    const was = this.active && { row: this.active.row, col: this.active.col, caret: caretIn(this.active.el).offset };
    this.view.dispatch({ changes: { from: from + d.from, to: from + d.to, insert: d.insert } });
    if (!this.root.isConnected || this.next) {
      // The editor drew the table anew rather than updating this one: carry on in the new one.
      const n = this.next ?? was;
      this.next = null;
      const g = TableGrid.at(this.view, from);
      if (n && g && g !== this) g.edit(n.row, n.col, { caret: n.caret });
    }
  }

  /** Apply a table command at the cell being edited (or the one given). */
  op(op: M.TableOp, row?: number, col?: number) {
    const t = this.table;
    if (!t) return;
    const r = M.applyOp(t, op, row ?? this.active?.row ?? 0, col ?? this.active?.col ?? 0);
    this.write(r.table, this.active ? { row: r.row, col: r.col, caret: "end" } : undefined);
  }

  private step(delta: 1 | -1, caret: Caret = "end") {
    const a = this.active;
    const t = this.table;
    if (!a || !t) return;
    const cols = t.align.length;
    const i = a.row * cols + a.col + delta;
    if (i < 0) return;
    if (i >= t.rows.length * cols) return this.write(M.insertRow(t, t.rows.length), { row: t.rows.length, col: 0, caret: "start" });
    this.edit(Math.floor(i / cols), i % cols, { caret });
  }

  private onKey = (e: KeyboardEvent) => {
    const a = this.active;
    const t = this.table;
    if (!a || !t || e.target !== a.el || e.isComposing) return;
    const mod = e.ctrlKey || e.metaKey || e.altKey;
    const handled = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    switch (e.key) {
      case "Tab":
        if (mod) return;
        handled();
        return this.step(e.shiftKey ? -1 : 1);
      case "Enter":
        if (mod) return;
        handled();
        if (e.shiftKey) return void document.execCommand("insertText", false, "<br>");
        if (a.row === t.rows.length - 1) return this.write(M.insertRow(t, t.rows.length), { row: t.rows.length, col: a.col, caret: "end" });
        return this.edit(a.row + 1, a.col);
      case "Escape":
        handled();
        return this.leave("escape");
      case "ArrowUp":
      case "ArrowDown": {
        if (mod || e.shiftKey) return;
        handled();
        const up = e.key === "ArrowUp";
        if (up ? a.row === 0 : a.row === t.rows.length - 1) return this.leave(up ? "above" : "below");
        return this.edit(a.row + (up ? -1 : 1), a.col);
      }
      case "ArrowLeft":
      case "ArrowRight": {
        if (mod || e.shiftKey) return;
        const c = caretIn(a.el);
        const left = e.key === "ArrowLeft";
        if (!c.collapsed || !(left ? c.start : c.end)) return;
        const i = a.row * t.align.length + a.col + (left ? -1 : 1);
        if (i < 0 || i >= t.rows.length * t.align.length) return;
        handled();
        return this.step(left ? -1 : 1, left ? "end" : "start");
      }
    }
  };

  private onInput = (e: Event) => {
    const a = this.active;
    if (!a || e.target !== a.el || (e as InputEvent).isComposing || !this.table) return;
    const raw = M.cellSource(a.el.textContent ?? "");
    if (raw !== this.table.rows[a.row][a.col]) this.write(M.setCell(this.table, a.row, a.col, raw));
  };

  private onFocusOut = (e: FocusEvent) => {
    const a = this.active;
    if (!a || e.target !== a.el) return;
    setTimeout(() => {
      if (!this.active) return;
      const now = document.activeElement;
      // Still here, on another of its cells, or in the palette or a menu (a table command may
      // follow). Or the window went to the background and will come back here.
      if (now === this.active.el || (now && this.root.contains(now))) return;
      if (now?.closest(".modal, .context-menu") || !document.hasFocus()) return;
      this.stop();
    }, 0);
  };

  private cellOf(e: Event): { row: number; col: number } | null {
    const cell = (e.target as HTMLElement).closest<HTMLElement>("th[data-row], td[data-row]");
    if (!cell || !this.root.contains(cell)) return null;
    return { row: +cell.dataset.row!, col: +cell.dataset.col! };
  }

  private onMouseDown = (e: MouseEvent) => {
    const at = this.cellOf(e);
    if (!at) return;
    const a = this.active;
    if (a && a.row === at.row && a.col === at.col) return; // moving the caret in the field
    // The right button keeps the focus where it is, for the menu.
    if (e.button === 2) return void e.preventDefault();
    if (e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    if ((e.target as HTMLElement).closest("a, input, button")) return; // links and tags follow
    e.preventDefault();
    this.fromSource = false;
    this.edit(at.row, at.col, { point: { x: e.clientX, y: e.clientY } });
  };

  private onContextMenu = (e: MouseEvent) => {
    const at = this.cellOf(e);
    if (!at || (e.target as HTMLElement).closest("a")) return;
    e.preventDefault();
    popupMenu(this.menu(at.row, at.col), { x: e.clientX, y: e.clientY }, "ox-table-menu");
  };

  private menu(row: number, col: number): MenuItem[] {
    const t = this.table!;
    const run = (op: M.TableOp) => () => this.op(op, row, col);
    const body = row >= 1;
    return [
      { label: "Insert row above", run: run("row-above"), disabled: !body },
      { label: "Insert row below", run: run("row-below") },
      { label: "Delete row", run: run("delete-row"), disabled: !body },
      { label: "Move row up", run: run("move-row-up"), disabled: row < 2 },
      { label: "Move row down", run: run("move-row-down"), disabled: !body || row >= t.rows.length - 1 },
      { label: "Insert column left", run: run("column-left") },
      { label: "Insert column right", run: run("column-right") },
      { label: "Delete column", run: run("delete-column"), disabled: t.align.length <= 1 },
      { label: "Move column left", run: run("move-column-left"), disabled: col === 0 },
      { label: "Move column right", run: run("move-column-right"), disabled: col >= t.align.length - 1 },
      { label: "Align column left", run: run("align-left") },
      { label: "Align column center", run: run("align-center") },
      { label: "Align column right", run: run("align-right") },
      { label: "Edit source", run: () => this.editSource(row, col) },
    ];
  }

  /** Put the cursor in the table's text, at a cell. */
  private editSource(row: number, col: number) {
    const from = this.from();
    if (from == null) return;
    const pos = from + M.cellOffset(this.src, row, col);
    this.close();
    editing.delete(this.view);
    this.view.focus();
    this.view.dispatch({ selection: { anchor: pos }, effects: setTableEditing.of(null), scrollIntoView: true });
  }

  /** The widget is gone (scrolled away, or the note changed around it). */
  dispose() {
    if (editing.get(this.view) !== this) return;
    editing.delete(this.view);
    this.active = null;
    // Not during the update that removed the widget.
    setTimeout(() => {
      if (!editing.get(this.view) && this.view.state.field(tableEditing, false) != null) this.view.dispatch({ effects: setTableEditing.of(null) });
    }, 0);
  }
}

/** Run a table command where the cursor is: in the cell being edited, or in the table's text.
 * False if the cursor is in no table. */
export function tableCommand(view: EditorView, op: M.TableOp): boolean {
  const g = TableGrid.editing(view);
  if (g) {
    g.op(op);
    return true;
  }
  const { state } = view;
  const head = state.selection.main.head;
  const r = tableAt(state, head);
  if (!r) return false;
  const src = state.doc.sliceString(r.from, r.to);
  const t = M.parseTable(src);
  const cell = M.cellAt(src, head - r.from);
  if (!t || !cell) return false;
  const res = M.applyOp(t, op, cell.row, cell.col);
  const text = M.formatTable(res.table);
  const d = M.lineDiff(src, text);
  // The cursor stays at its place in a cell that kept its text, else goes to the cell's start.
  const start = M.cellOffset(src, cell.row, cell.col);
  const kept = res.table.rows[res.row]?.[res.col] === t.rows[cell.row]?.[cell.col];
  const inCell = kept ? Math.max(0, Math.min(head - r.from - start, (t.rows[cell.row][cell.col] ?? "").length)) : 0;
  const anchor = r.from + M.cellOffset(text, res.row, res.col) + inCell;
  view.dispatch({
    changes: d ? { from: r.from + d.from, to: r.from + d.to, insert: d.insert } : undefined,
    selection: { anchor },
    scrollIntoView: true,
  });
  return true;
}

/** Edit the cell under the cursor in the rendered table (live preview only). */
export function editTableAtCursor(view: EditorView): boolean {
  if (TableGrid.editing(view)?.refocus()) return true;
  const head = view.state.selection.main.head;
  const r = tableAt(view.state, head);
  if (!r) return false;
  const src = view.state.doc.sliceString(r.from, r.to);
  const cell = M.cellAt(src, head - r.from) ?? { row: 0, col: 0 };
  view.dispatch({ effects: setTableEditing.of(r.from) });
  const g = TableGrid.at(view, r.from);
  if (!g) {
    view.dispatch({ effects: setTableEditing.of(null) });
    return false;
  }
  g.edit(cell.row, cell.col, { caret: "end" });
  g.fromSource = true;
  return true;
}

/** Insert an empty table (a header and a row, two columns) at the cursor's line, with a blank
 * line either side, and edit its first cell. */
export function insertTable(view: EditorView, rendered: boolean) {
  const { state } = view;
  const line = state.doc.lineAt(state.selection.main.head);
  const text = M.formatTable(M.emptyTable(2));
  const blank = !line.text.trim();
  const at = blank ? line.from : line.to;
  const before = blank ? (line.number > 1 && state.doc.line(line.number - 1).text.trim() ? "\n" : "") : "\n\n";
  const after = line.number < state.doc.lines && state.doc.line(line.number + 1).text.trim() ? "\n" : "";
  const insert = before + text + after;
  const from = at + before.length;
  view.dispatch({
    changes: { from: at, to: blank ? line.to : at, insert },
    selection: { anchor: from + 2 },
    scrollIntoView: true,
  });
  if (rendered) {
    view.dispatch({ effects: setTableEditing.of(from) });
    const g = TableGrid.at(view, from);
    if (g) return g.edit(0, 0);
    view.dispatch({ effects: setTableEditing.of(null) });
  }
  view.focus();
}

/** Give the focus back to a cell being edited in this editor; false if there is none. */
export function refocusTable(view: EditorView): boolean {
  return TableGrid.editing(view)?.refocus() ?? false;
}
