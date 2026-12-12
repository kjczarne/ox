// The Table tab: one table of a note in a tab of its own, a grid of its cells as written, depth
// tags and all, edited cell by cell. The tab joins the note's open document with an editor of
// its own that is never shown, so what is typed here is saved as typing in the note is (on the
// autosave delay, with the hash it was based on), undone here with Ctrl+Z, and followed by the
// note's editors, as this tab follows them.

import { history, redo, undo } from "@codemirror/commands";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { batch, createEffect, createMemo, createSignal, Index, on, onCleanup, onMount, Show } from "solid-js";
import { Dynamic, render } from "solid-js/web";
import { openPath, stem } from "../../actions";
import { acquireDoc, releaseDoc, remoteChange, type Doc } from "../../docs";
import { caretAt, caretIn, offsetAtPoint } from "../../editor/tablegrid";
import * as M from "../../editor/tablemodel";
import type { ViewContext } from "../../plugins";
import { popupMenu, type MenuItem } from "../../render/menu";
import { cellHtml } from "../../render/table";
import { wireLinks } from "../../render/tasks";
import { notify } from "../../state";
import { dropGap, dropTo, edgeScroll, findAgain, findTables, markTags, rowTagInput, rowTagShown, tabTitle, usesDepth } from "./model";

/** What the table commands reach: the table tab that is the active tab, if any. */
interface Controller {
  active(): boolean;
  command(op: M.TableOp | "edit"): void;
}
const controllers = new Set<Controller>();

/** Run a table command in the active table tab; false if no table tab is active. */
export function tableTabCommand(op: M.TableOp | "edit"): boolean {
  for (const c of controllers) {
    if (!c.active()) continue;
    c.command(op);
    return true;
  }
  return false;
}

export function mountTableTab(el: HTMLElement, vctx: ViewContext): () => void {
  return render(() => <TableTab vctx={vctx} />, el);
}

type Caret = "start" | "end" | number;
type Where = Caret | { x: number; y: number };
type Axis = "row" | "col";

/** Commands on a column that the Depth column, the tag after each row, does not take. */
const COLUMN_ONLY = new Set<M.TableOp>(["delete-column", "move-column-left", "move-column-right", "align-left", "align-center", "align-right", "align-none"]);

/** With Shift, the keys that move between cells move the current row or column instead. */
const MOVE_KEYS: Record<string, M.TableOp> = {
  ArrowUp: "move-row-up",
  K: "move-row-up",
  ArrowDown: "move-row-down",
  J: "move-row-down",
  ArrowLeft: "move-column-left",
  H: "move-column-left",
  ArrowRight: "move-column-right",
  L: "move-column-right",
};

function TableTab(props: { vctx: ViewContext }) {
  const path = String(props.vctx.state.path ?? "");
  const note = stem(path);
  const owner = {};
  const [text, setText] = createSignal<string | null>(null);
  const [failed, setFailed] = createSignal<string | null>(null);
  const [docSig, setDocSig] = createSignal<Doc | null>(null);
  /** A place in the table, moved with every change to the note, to know it again. */
  const [anchor, setAnchor] = createSignal<number | null>(null);
  const [cur, setCur] = createSignal({ row: 1, col: 0 });
  const [editing, setEditing] = createSignal(false);
  let view: EditorView | null = null;
  let doc: Doc | null = null;
  let disposed = false;
  let root!: HTMLDivElement;
  let grid!: HTMLTableElement;
  let scroller!: HTMLDivElement;
  /** Where the caret goes in a cell that starts being edited. */
  let caret: Where = "end";

  onMount(async () => {
    try {
      doc = await acquireDoc(path, owner);
    } catch (e) {
      setFailed(`${note} could not be opened: ${(e as Error)?.message ?? e}`);
      return;
    }
    if (disposed) return releaseDoc(doc, owner);
    const d = doc;
    view = new EditorView({
      state: EditorState.create({ doc: d.editorText(), extensions: [history()] }),
      dispatchTransactions: (trs, v) => {
        v.update(trs);
        let a = anchor();
        for (const tr of trs) {
          if (!tr.docChanged) continue;
          if (a != null) a = tr.changes.mapPos(a, 1);
          if (!tr.annotation(remoteChange)) d.localChange(v, tr);
        }
        if (trs.some((t) => t.docChanged)) {
          setAnchor(a);
          setText(v.state.doc.toString());
        }
      },
    });
    d.views.add(view);
    setDocSig(d);
    const t = view.state.doc.toString();
    const spots = findTables(t);
    const i = findAgain(spots, { index: Number(props.vctx.state.index ?? 0), header: String(props.vctx.state.header ?? "") });
    setAnchor(i >= 0 ? spots[i].from : null);
    setText(t);
    controllers.add(controller);
    if (props.vctx.isActive()) focusGrid();
  });

  onCleanup(() => {
    disposed = true;
    controllers.delete(controller);
    if (doc && view) {
      doc.removeView(view);
      releaseDoc(doc, owner);
    }
    view?.destroy();
  });

  const spots = createMemo(() => findTables(text() ?? ""));
  const index = createMemo(() => findAgain(spots(), { at: anchor(), index: Number(props.vctx.state.index ?? 0), header: String(props.vctx.state.header ?? "") }));
  const spot = createMemo(() => spots()[index()] ?? null);
  const table = createMemo(() => {
    const s = spot();
    const t = text();
    return s && t != null ? M.parseTable(t.slice(s.from, s.to)) : null;
  });
  /** Rows tagged with a depth, or a note that uses depth tags: a Depth column after the cells. */
  const depthColumn = createMemo(() => !!table()?.tags || usesDepth(text() ?? ""));
  const cols = () => (table()?.align.length ?? 0) + (depthColumn() ? 1 : 0);

  // The table found again elsewhere (a table added above it, say): hold on to it there, and
  // remember it with the tab.
  createEffect(
    on(spot, (s) => {
      if (!s) return;
      const a = anchor();
      if (a == null || a < s.from || a > s.to) setAnchor(s.from);
      const i = index();
      if (props.vctx.state.index !== i || props.vctx.state.header !== s.header) {
        props.vctx.setState({ index: i, header: s.header, title: tabTitle(note, i, spots().length) });
      }
    }),
  );
  // Rows or columns gone: the current cell stays inside the table.
  createEffect(() => {
    const t = table();
    if (!t) return;
    const c = cur();
    const row = Math.min(c.row, t.rows.length - 1);
    const col = Math.min(c.col, cols() - 1);
    if (row !== c.row || col !== c.col) setCur({ row, col });
  });

  const focusGrid = () => queueMicrotask(() => (editing() ? cellBox(cur().row, cur().col) : root)?.focus({ preventScroll: true }));

  const cellBox = (row: number, col: number) => grid?.querySelector<HTMLElement>(`[data-row="${row}"][data-col="${col}"] > .ox-cell`) ?? null;
  const isDepth = (col: number) => depthColumn() && col === (table()?.align.length ?? 0);

  /** Write the table into the note, lined up; only the lines that change are rewritten. */
  const write = (t: M.Table) => {
    const s = spot();
    if (!s || !view) return;
    const src = view.state.doc.sliceString(s.from, s.to);
    const d = M.lineDiff(src, M.formatTable(t));
    if (d) view.dispatch({ changes: { from: s.from + d.from, to: s.from + d.to, insert: d.insert }, userEvent: "input.table" });
  };

  const go = (row: number, col: number, edit = false, at: Where = "end") => {
    const t = table();
    if (!t) return;
    if (editing()) commitDepth();
    const r = Math.max(0, Math.min(row, t.rows.length - 1));
    const c = Math.max(0, Math.min(col, cols() - 1));
    // The Depth column's header is its name: the header row takes no tag.
    if (r === 0 && isDepth(c)) edit = false;
    caret = at;
    batch(() => {
      setCur({ row: r, col: c });
      setEditing(edit);
    });
    cellBox(r, c)?.parentElement?.scrollIntoView({ block: "nearest", inline: "nearest" });
    if (!edit) root.focus({ preventScroll: true });
  };

  /** The next or previous cell in reading order; Tab past the last adds a row. */
  const step = (delta: 1 | -1, edit: boolean, at: Caret = "end") => {
    const t = table();
    if (!t) return;
    const n = cols();
    const i = cur().row * n + cur().col + delta;
    if (i < 0) return;
    if (i >= t.rows.length * n) {
      if (!edit) return;
      write(M.insertRow(t, t.rows.length));
      return go(t.rows.length, 0, true, "start");
    }
    go(Math.floor(i / n), i % n, edit, at);
  };

  /** A table command at the current cell. */
  const op = (o: M.TableOp, row = cur().row, col = cur().col) => {
    // A depth being typed goes in first, to its own row.
    if (editing()) commitDepth();
    const t = table();
    if (!t) return;
    if (isDepth(col) && COLUMN_ONLY.has(o)) return notify("The Depth column is the tag after each row, not a column of the table: it stays last", "info", 3000);
    const c = Math.min(col, t.align.length - 1);
    const r = M.applyOp(t, o, row, c);
    write(r.table);
    go(r.row, isDepth(col) && o !== "column-right" && o !== "column-left" ? col : r.col, editing());
  };

  /** A typed depth goes in when the cell is left: `2` is written `{d2}`. */
  const commitDepth = () => {
    const c = cur();
    const t = table();
    if (!t || !isDepth(c.col)) return;
    if (c.row === 0) return;
    const box = cellBox(c.row, c.col);
    const typed = box?.textContent ?? "";
    const tag = rowTagInput(typed);
    if (tag == null) {
      notify(`Not a depth: ${typed.trim()}. Type a number (2), or nothing for every depth`, "warn");
      if (box) box.textContent = rowTagShown(t.tags?.[c.row] ?? "");
      return;
    }
    if (tag !== (t.tags?.[c.row] ?? "").trim()) write(M.setRowTag(t, c.row, tag));
  };

  const stopEditing = () => {
    commitDepth();
    setEditing(false);
    root.focus({ preventScroll: true });
  };

  const undoHere = (again = false) => {
    if (!view) return;
    // A depth typed and not yet in goes; what was done before it is undone.
    const c = cur();
    if (editing() && isDepth(c.col)) {
      const box = cellBox(c.row, c.col);
      if (box) box.textContent = rowTagShown(table()?.tags?.[c.row] ?? "");
    }
    if (!(again ? redo(view) : undo(view))) notify(again ? "Nothing to redo" : "Nothing to undo in this tab", "info", 2000);
  };

  const openNote = (mode: "split-right" | "tab" = "split-right") => {
    const s = spot();
    void openPath(path, { mode, target: s ? { line: s.line } : undefined });
  };

  const showMenu = (row: number, col: number, at: { x: number; y: number }) => {
    const t = table();
    if (!t) return;
    const run = (o: M.TableOp) => () => op(o, row, col);
    const body = row >= 1;
    const c = Math.min(col, t.align.length - 1);
    const items: MenuItem[] = [
      { label: "Insert row above", run: run("row-above"), disabled: !body },
      { label: "Insert row below", run: run("row-below") },
      { label: "Delete row", run: run("delete-row"), disabled: !body },
      { label: "Move row up", run: run("move-row-up"), disabled: row < 2 },
      { label: "Move row down", run: run("move-row-down"), disabled: !body || row >= t.rows.length - 1 },
      { label: "Insert column left", run: run("column-left") },
      { label: "Insert column right", run: run("column-right") },
      { label: "Delete column", run: run("delete-column"), disabled: t.align.length <= 1 || isDepth(col) },
      { label: "Move column left", run: run("move-column-left"), disabled: c === 0 || isDepth(col) },
      { label: "Move column right", run: run("move-column-right"), disabled: c >= t.align.length - 1 || isDepth(col) },
      { label: "Align column left", run: run("align-left"), disabled: isDepth(col) },
      { label: "Align column center", run: run("align-center"), disabled: isDepth(col) },
      { label: "Align column right", run: run("align-right"), disabled: isDepth(col) },
      { label: "Open the note at the table", run: () => openNote() },
    ];
    popupMenu(items, at, "ox-table-menu");
  };

  // Dragging a row or a column by its handle: the handle left of a body row, or above a column.

  /** The row or column held by its handle. `gap` is where it would be dropped, once the pointer
   * has moved: until then, letting go is a click, for its menu. */
  let hold: { axis: Axis; from: number; pointer: number; x: number; y: number; el: HTMLElement; gap: number | null } | null = null;
  const [dragged, setDragged] = createSignal<{ axis: Axis; from: number } | null>(null);
  /** The line drawn where it would be dropped, in the scrolled grid's coordinates. */
  const [dropLine, setDropLine] = createSignal<{ left: number; top: number; width: number; height: number } | null>(null);
  let pointerAt = { x: 0, y: 0 };
  let frame = 0;

  /** The body rows, or the table's columns (by their header cells), in order. */
  const lanes = (axis: Axis): HTMLElement[] =>
    axis === "row" ? [...(grid.tBodies[0]?.rows ?? [])] : [...grid.querySelectorAll<HTMLElement>('th[data-row="0"]:not(.ox-tabletab-depth)')];

  const gapAt = (axis: Axis, x: number, y: number) => {
    const mids = lanes(axis).map((el) => {
      const r = el.getBoundingClientRect();
      return axis === "row" ? (r.top + r.bottom) / 2 : (r.left + r.right) / 2;
    });
    return dropGap(mids, axis === "row" ? y : x, axis === "row" ? 1 : 0);
  };

  /** Draw the line at the gap: across the table between two rows, or down it between columns. */
  const showDrop = (axis: Axis, from: number, gap: number) => {
    const head = cellBox(0, 0)?.parentElement;
    const els = lanes(axis);
    if (dropTo(from, gap) == null || !head || !els.length) return setDropLine(null);
    const corner = head.getBoundingClientRect();
    const box = scroller.getBoundingClientRect();
    const dx = scroller.scrollLeft - box.left;
    const dy = scroller.scrollTop - box.top;
    const i = gap - (axis === "row" ? 1 : 0);
    const r = els[Math.min(i, els.length - 1)].getBoundingClientRect();
    if (axis === "row") {
      const right = head.parentElement!.lastElementChild!.getBoundingClientRect().right;
      const y = i < els.length ? r.top : r.bottom;
      return setDropLine({ left: corner.left + dx, top: y - 1 + dy, width: right - corner.left, height: 2 });
    }
    const last = grid.tBodies[0]?.rows[grid.tBodies[0].rows.length - 1] ?? head.parentElement!;
    const x = i < els.length ? r.left : r.right;
    setDropLine({ left: x - 1 + dx, top: corner.top + dy, width: 2, height: last.getBoundingClientRect().bottom - corner.top });
  };

  /** Follow the pointer: the gap under it, and the grid scrolled while it is near an edge. */
  const track = () => {
    const h = hold;
    if (!h || h.gap == null) return;
    h.gap = gapAt(h.axis, pointerAt.x, pointerAt.y);
    showDrop(h.axis, h.from, h.gap);
    const box = scroller.getBoundingClientRect();
    const v = h.axis === "row" ? edgeScroll(pointerAt.y, box.top, box.bottom) : edgeScroll(pointerAt.x, box.left, box.right);
    if (v && !frame) {
      frame = requestAnimationFrame(() => {
        frame = 0;
        if (!hold) return;
        const was = h.axis === "row" ? scroller.scrollTop : scroller.scrollLeft;
        if (h.axis === "row") scroller.scrollTop += v;
        else scroller.scrollLeft += v;
        if ((h.axis === "row" ? scroller.scrollTop : scroller.scrollLeft) !== was) track();
      });
    }
  };

  const endDrag = () => {
    const h = hold;
    hold = null;
    if (frame) cancelAnimationFrame(frame);
    frame = 0;
    try {
      if (h?.el.hasPointerCapture(h.pointer)) h.el.releasePointerCapture(h.pointer);
    } catch {
      // The handle is gone.
    }
    batch(() => {
      setDragged(null);
      setDropLine(null);
    });
  };

  /** The handle an event is on: whose row or column it is. */
  const handleOf = (e: Event) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>(".ox-tabletab-handle");
    if (!el || !grid.contains(el)) return null;
    const axis: Axis = el.dataset.handleRow != null ? "row" : "col";
    return { el, axis, i: Number(axis === "row" ? el.dataset.handleRow : el.dataset.handleCol) };
  };

  const onPointerDown = (e: PointerEvent) => {
    const at = handleOf(e);
    if (!at || !e.isPrimary || e.button !== 0 || !table()) return;
    e.preventDefault();
    if (hold) endDrag();
    const { el, axis, i: from } = at;
    try {
      el.setPointerCapture(e.pointerId);
    } catch {
      // Followed through the grid, then.
    }
    hold = { axis, from, pointer: e.pointerId, x: e.clientX, y: e.clientY, el, gap: null };
  };

  const onPointerMove = (e: PointerEvent) => {
    const h = hold;
    if (!h || e.pointerId !== h.pointer) return;
    pointerAt = { x: e.clientX, y: e.clientY };
    if (h.gap == null) {
      if (Math.hypot(e.clientX - h.x, e.clientY - h.y) < 5) return;
      h.gap = h.from;
      setDragged({ axis: h.axis, from: h.from });
    }
    track();
  };

  const onPointerUp = (e: PointerEvent) => {
    const h = hold;
    if (!h || e.pointerId !== h.pointer) return;
    endDrag();
    if (h.gap == null) return handleMenu(h.axis, h.from, h.el);
    const to = dropTo(h.from, h.gap);
    if (to != null) moveTo(h.axis, h.from, to);
  };

  /** Move a row or column to its new place, in one change to undo; it is then the current one. */
  const moveTo = (axis: Axis, from: number, to: number) => {
    if (editing()) commitDepth();
    const t = table();
    if (!t) return;
    write(axis === "row" ? M.moveRowTo(t, from, to) : M.moveColumnTo(t, from, to));
    const c = cur();
    go(axis === "row" ? to : c.row, axis === "row" ? c.col : to);
  };

  /** A handle clicked (or tapped): the menu for its row or column. */
  const handleMenu = (axis: Axis, i: number, el: HTMLElement) => {
    if (!table()) return;
    if (editing()) commitDepth();
    const c = cur();
    const at = axis === "row" ? { row: i, col: c.col } : { row: c.row, col: i };
    batch(() => {
      setEditing(false);
      setCur(at);
    });
    root.focus({ preventScroll: true });
    const r = el.getBoundingClientRect();
    showMenu(at.row, at.col, { x: r.left, y: r.bottom });
  };

  const controller: Controller = {
    active: () => props.vctx.isActive() && !!table(),
    command: (o) => {
      if (o === "edit") return go(cur().row, cur().col, true);
      if (o === "format") return write(table()!);
      op(o);
    },
  };

  /** Keys in the grid, a cell being edited or not. */
  const onKey = (e: KeyboardEvent) => {
    const t = table();
    if (!t || e.isComposing) return;
    const mod = e.ctrlKey || e.metaKey;
    const handled = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    const c = cur();
    if (e.key === "Escape" && dragged()) {
      handled();
      return endDrag();
    }
    if (mod && !e.altKey && (e.key === "z" || e.key === "Z" || e.key === "y")) {
      handled();
      return undoHere(e.key === "y" || e.shiftKey);
    }
    if (editing()) {
      const box = cellBox(c.row, c.col);
      switch (e.key) {
        case "Tab":
          if (mod || e.altKey) return;
          handled();
          return step(e.shiftKey ? -1 : 1, true);
        case "Enter":
          if (mod || e.altKey) return;
          handled();
          if (e.shiftKey) return isDepth(c.col) ? undefined : void document.execCommand("insertText", false, "<br>");
          if (c.row === t.rows.length - 1) {
            commitDepth();
            write(M.insertRow(table()!, t.rows.length));
            return go(t.rows.length, c.col, true);
          }
          return go(c.row + 1, c.col, true);
        case "Escape":
          handled();
          return stopEditing();
        case "ArrowUp":
        case "ArrowDown":
          if (mod || e.shiftKey || e.altKey) return;
          handled();
          return go(c.row + (e.key === "ArrowUp" ? -1 : 1), c.col, true);
        case "ArrowLeft":
        case "ArrowRight": {
          if (mod || e.shiftKey || e.altKey || !box) return;
          const at = caretIn(box);
          const left = e.key === "ArrowLeft";
          if (!at.collapsed || !(left ? at.start : at.end)) return;
          handled();
          return step(left ? -1 : 1, true, left ? "end" : "start");
        }
      }
      return;
    }
    if (e.altKey || (mod && e.key !== "r")) return;
    const move = e.shiftKey ? MOVE_KEYS[e.key.length === 1 ? e.key.toUpperCase() : e.key] : undefined;
    if (move) {
      handled();
      return op(move);
    }
    switch (e.key) {
      case "ArrowUp":
      case "k":
        handled();
        return go(c.row - 1, c.col);
      case "ArrowDown":
      case "j":
        handled();
        return go(c.row + 1, c.col);
      case "ArrowLeft":
      case "h":
        handled();
        return go(c.row, c.col - 1);
      case "ArrowRight":
      case "l":
        handled();
        return go(c.row, c.col + 1);
      case "Tab":
        handled();
        return step(e.shiftKey ? -1 : 1, false);
      case "g":
        handled();
        return go(0, c.col);
      case "G":
        handled();
        return go(t.rows.length - 1, c.col);
      case "Enter":
      case "F2":
      case "i":
      case "a":
        handled();
        return go(c.row, c.col, true, e.key === "i" ? "start" : "end");
      case "u":
        handled();
        return undoHere();
      case "r":
        if (!mod) return;
        handled();
        return undoHere(true);
      case "o":
        handled();
        return openNote();
      case "m":
      case "ContextMenu": {
        handled();
        const b = cellBox(c.row, c.col)?.parentElement?.getBoundingClientRect();
        return showMenu(c.row, c.col, b ? { x: b.left + 8, y: b.bottom } : { x: 40, y: 40 });
      }
    }
    if (e.key === "F10" && e.shiftKey) {
      handled();
      const b = cellBox(c.row, c.col)?.parentElement?.getBoundingClientRect();
      showMenu(c.row, c.col, b ? { x: b.left + 8, y: b.bottom } : { x: 40, y: 40 });
    }
  };

  /** What is typed in a cell goes into the note as it is typed (the Depth column: when left). */
  const onInput = (e: Event) => {
    const t = table();
    const c = cur();
    if (!t || !editing() || (e as InputEvent).isComposing || isDepth(c.col)) return;
    const box = cellBox(c.row, c.col);
    if (!box || e.target !== box) return;
    const raw = M.cellSource(box.textContent ?? "");
    if (raw !== t.rows[c.row][c.col]) write(M.setCell(t, c.row, c.col, raw));
  };

  const cellOf = (e: Event) => {
    const td = (e.target as HTMLElement).closest<HTMLElement>("th[data-row], td[data-row]");
    return td && grid.contains(td) ? { row: +td.dataset.row!, col: +td.dataset.col! } : null;
  };

  const onMouseDown = (e: MouseEvent) => {
    if ((e.target as HTMLElement).closest(".ox-tabletab-handle, .ox-tabletab-corner")) return void e.preventDefault();
    const at = cellOf(e);
    if (!at) return;
    const c = cur();
    if (editing() && c.row === at.row && c.col === at.col) return; // moving the caret
    if (e.button === 2) return void e.preventDefault();
    if (e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    if ((e.target as HTMLElement).closest("a, input, button, [data-open-path]")) return; // links follow
    e.preventDefault();
    go(at.row, at.col, true, { x: e.clientX, y: e.clientY });
  };

  const onContextMenu = (e: MouseEvent) => {
    // A handle's menu, as a click on it gives (a finger held on it, on a phone).
    const handle = handleOf(e);
    if (handle) {
      e.preventDefault();
      if (dragged()) return;
      if (hold) endDrag();
      return handleMenu(handle.axis, handle.i, handle.el);
    }
    const at = cellOf(e);
    if (!at || (e.target as HTMLElement).closest("a")) return;
    e.preventDefault();
    if (editing()) commitDepth();
    batch(() => {
      setEditing(false);
      setCur(at);
    });
    showMenu(at.row, at.col, { x: e.clientX, y: e.clientY });
  };

  /** The cell being edited lost the focus: to another of its cells it carries on, to the menu or
   * the palette it waits; anywhere else (the grid itself included) editing stops. */
  const onFocusOut = () => {
    if (!editing()) return;
    setTimeout(() => {
      const now = document.activeElement;
      if (!editing() || (now && now !== root && root.contains(now)) || now?.closest(".modal, .context-menu") || !document.hasFocus()) return;
      commitDepth();
      setEditing(false);
    }, 0);
  };

  /** One cell: its result, or its Markdown while it is edited. */
  function Cell(p: { row: number; col: number; raw: () => string; depth: boolean; head: boolean; align: () => M.Align }) {
    let box!: HTMLDivElement;
    const isCur = () => cur().row === p.row && cur().col === p.col;
    const isEdit = () => isCur() && editing();
    const isDragged = () => {
      const d = dragged();
      return !!d && (d.axis === "row" ? d.from === p.row : !p.depth && d.from === p.col);
    };
    /** The text the cell had when last shown: a depth typed is not in the note until the cell
     * is left, so a change to it meanwhile came from elsewhere. */
    let was: string | null = null;
    createEffect(() => {
      const raw = p.raw();
      const changed = was !== null && was !== raw;
      was = raw;
      if (isEdit()) {
        const fresh = !box.isContentEditable;
        if (fresh) {
          box.textContent = p.depth ? rowTagShown(raw) : M.cellText(raw);
          try {
            box.contentEditable = "plaintext-only";
          } catch {
            box.contentEditable = "true";
          }
          box.focus({ preventScroll: true });
          const at = typeof caret === "object" ? offsetAtPoint(box, caret.x, caret.y) : null;
          caretAt(box, at ?? (typeof caret === "object" ? "end" : caret));
        } else if (p.depth ? changed : M.cellSource(box.textContent ?? "") !== raw) {
          // Changed from elsewhere (undo, the note's editor): show it.
          box.textContent = p.depth ? rowTagShown(raw) : M.cellText(raw);
          caretAt(box, "end");
        }
      } else {
        box.removeAttribute("contenteditable");
        if (p.depth && p.head) box.textContent = "Depth";
        else if (p.depth) box.textContent = rowTagShown(raw);
        else box.innerHTML = markTags(cellHtml(raw));
      }
    });
    const Tag = p.head ? "th" : "td";
    return (
      <Dynamic
        component={Tag}
        data-row={p.row}
        data-col={p.col}
        style={!p.depth && p.align() ? { "text-align": p.align()! } : undefined}
        title={p.depth ? (p.head ? "A depth tag after the row (3DMD): the row shows from that depth on" : "The row's depth: a number, or nothing for every depth") : undefined}
        classList={{ "ox-cell-active": isCur(), "ox-cell-editing": isEdit(), "ox-tabletab-depth": p.depth, "ox-tabletab-dragged": isDragged() }}
      >
        <div ref={box} class="ox-cell" classList={{ "ox-cell-edit": isEdit() }} />
      </Dynamic>
    );
  }

  const rows = () => table()?.rows ?? [];

  return (
    <div
      class="ox-tabletab"
      classList={{ "ox-tabletab-dragging": !!dragged() }}
      ref={root}
      tabindex="0"
      data-autofocus
      onKeyDown={onKey}
      onInput={onInput}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={endDrag}
    >
      <div class="ox-tabletab-bar">
        <a
          class="ox-tabletab-note"
          href="#"
          title="Open the note at the table (o; middle-click: in a new tab)"
          onClick={(e) => {
            e.preventDefault();
            openNote(e.ctrlKey || e.metaKey ? "tab" : "split-right");
          }}
          onAuxClick={(e) => {
            if (e.button !== 1) return;
            e.preventDefault();
            openNote("tab");
          }}
        >
          {spots().length > 1 && index() >= 0 ? `Table ${index() + 1} of ${spots().length} in ${note}` : `A table in ${note}`}
        </a>
        <span class="ox-tabletab-tools">
          <button type="button" title="Insert a row below (table:row-below)" disabled={!table()} onMouseDown={(e) => e.preventDefault()} onClick={() => op("row-below")}>
            + row
          </button>
          <button type="button" title="Insert a column to the right (table:column-right)" disabled={!table()} onMouseDown={(e) => e.preventDefault()} onClick={() => op("column-right")}>
            + column
          </button>
          <button type="button" title="Delete the row (table:delete-row)" disabled={!table() || cur().row < 1} onMouseDown={(e) => e.preventDefault()} onClick={() => op("delete-row")}>
            − row
          </button>
          <button
            type="button"
            title="Delete the column (table:delete-column)"
            disabled={!table() || (table()?.align.length ?? 0) <= 1 || isDepth(cur().col)}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => op("delete-column")}
          >
            − column
          </button>
          <button type="button" title="Undo (Ctrl+Z, or u)" onMouseDown={(e) => e.preventDefault()} onClick={() => undoHere()}>
            undo
          </button>
          <button type="button" title="Redo (Ctrl+Shift+Z, or Ctrl+R)" onMouseDown={(e) => e.preventDefault()} onClick={() => undoHere(true)}>
            redo
          </button>
        </span>
      </div>
      <Show when={failed()}>
        <div class="ox-tabletab-note-line">{failed()}</div>
      </Show>
      <Show when={docSig()?.conflict()}>
        <div class="ox-tabletab-note-line warn">The note changed on disk where it was being edited: open it to compare the two versions.</div>
      </Show>
      <Show when={docSig()?.deleted()}>
        <div class="ox-tabletab-note-line warn">The note was deleted.</div>
      </Show>
      <Show when={text() != null && !table()}>
        <div class="ox-tabletab-note-line">
          The table is no longer in {note}.{" "}
          <a href="#" onClick={(e) => (e.preventDefault(), openNote())}>
            Open the note
          </a>
        </div>
      </Show>
      <div class="ox-tabletab-scroll" ref={scroller}>
        <table
          class="ox-table ox-tabletab-grid"
          ref={(el) => {
            grid = el;
            wireLinks(el, () => path);
          }}
          onMouseDown={onMouseDown}
          onContextMenu={onContextMenu}
          onFocusOut={onFocusOut}
        >
          <Show when={table()}>
            <thead>
              <tr class="ox-tabletab-handles">
                <th class="ox-tabletab-corner" />
                <Index each={rows()[0]}>
                  {(_, c) => (
                    <th
                      class="ox-tabletab-handle"
                      classList={{ "ox-tabletab-handle-current": cur().col === c }}
                      data-handle-col={c}
                      title="Drag to move the column (or Shift+← →, H L); click for its menu"
                    >
                      <span class="ox-tabletab-grip" />
                    </th>
                  )}
                </Index>
                <Show when={depthColumn()}>
                  <th class="ox-tabletab-corner" />
                </Show>
              </tr>
              <tr>
                <th class="ox-tabletab-corner" />
                <Index each={rows()[0]}>{(raw, c) => <Cell row={0} col={c} raw={raw} depth={false} head align={() => table()?.align[c] ?? null} />}</Index>
                <Show when={depthColumn()}>
                  <Cell row={0} col={table()!.align.length} raw={() => table()?.tags?.[0] ?? ""} depth head align={() => null} />
                </Show>
              </tr>
            </thead>
            <tbody>
              <Index each={rows().slice(1)}>
                {(row, i) => (
                  <tr>
                    <td
                      class="ox-tabletab-handle"
                      classList={{ "ox-tabletab-handle-current": cur().row === i + 1 }}
                      data-handle-row={i + 1}
                      title="Drag to move the row (or Shift+↑ ↓, K J); click for its menu"
                    >
                      <span class="ox-tabletab-grip" />
                    </td>
                    <Index each={row()}>{(raw, c) => <Cell row={i + 1} col={c} raw={raw} depth={false} head={false} align={() => table()?.align[c] ?? null} />}</Index>
                    <Show when={depthColumn()}>
                      <Cell row={i + 1} col={table()!.align.length} raw={() => table()?.tags?.[i + 1] ?? ""} depth head={false} align={() => null} />
                    </Show>
                  </tr>
                )}
              </Index>
            </tbody>
          </Show>
        </table>
        <Show when={dropLine()}>
          {(l) => <div class="ox-tabletab-drop" style={{ left: `${l().left}px`, top: `${l().top}px`, width: `${l().width}px`, height: `${l().height}px` }} />}
        </Show>
      </div>
      <div class="ox-tabletab-hint">
        Enter or a click edits a cell · Tab, Enter and the arrows move · Shift+arrows, or a handle dragged, move the row or column · right-click (or m) for rows and columns · o opens the note
        <Show when={depthColumn()}> · Depth: the row shows from that depth on (3DMD); empty for every depth</Show>
      </div>
    </div>
  );
}
