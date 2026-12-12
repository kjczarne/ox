// Pipe tables as rows of cells, and back as text with the columns lined up, as Obsidian's table
// editor and Advanced Tables write them. No DOM, so unit tests can import it.

export type Align = "left" | "center" | "right" | null;

export interface Table {
  /** Row 0 is the header. Each cell is its Markdown as written, trimmed, with `\|` kept. */
  rows: string[][];
  /** One per column. */
  align: Align[];
  /** One per row: a depth tag after the row's closing pipe (`{d2}`, with the spaces before it as
   * written), or "". Left out when no row has one. */
  tags?: string[];
}

/** A 3DMD depth tag after a row's closing pipe, `| a | b |{d2}`: it gives the row a depth
 * (docs/src/depth.md). It is not a cell, and lining the table up keeps it after the row. */
const ROW_TAG = /\|(\s*(?:\{(?:d\d+|depth=\d+)\}[ \t]*)+)$/;

/** The depth tag after a row's closing pipe, with the spaces before it, or "". */
export function rowTag(line: string): string {
  const m = ROW_TAG.exec(line);
  return m && line[m.index - 1] !== "\\" ? m[1] : "";
}

export interface CellSpan {
  /** Where the cell's text starts and ends in its line (trimmed). */
  from: number;
  to: number;
  /** Where the space between its pipes starts and ends. */
  start: number;
  end: number;
  text: string;
}

/** A row's cells as written, where they are in the line. A pipe escaped as `\|`, or inside
 * inline code or a wikilink, does not end a cell. */
export function rowSpans(line: string): CellSpan[] {
  // A depth tag after the closing pipe is the row's, not a cell.
  const tag = rowTag(line);
  if (tag) line = line.slice(0, line.length - tag.length);
  let i = 0;
  while (i < line.length && /\s/.test(line[i])) i++;
  if (line[i] === "|") i++;
  let end = line.length;
  while (end > i && /\s/.test(line[end - 1])) end--;
  if (end > i && line[end - 1] === "|" && line[end - 2] !== "\\") end--;
  const out: CellSpan[] = [];
  let start = i;
  let code = false;
  let link = 0;
  const push = (to: number) => {
    let a = start;
    let b = to;
    while (a < b && /\s/.test(line[a])) a++;
    while (b > a && /\s/.test(line[b - 1])) b--;
    // An empty cell's text would go after the space that follows its pipe.
    if (a === b) a = b = Math.min(start + 1, to);
    out.push({ from: a, to: b, start, end: to, text: line.slice(a, b) });
  };
  for (; i < end; i++) {
    const c = line[i];
    if (c === "\\" && line[i + 1] === "|") {
      i++;
      continue;
    }
    if (c === "`") code = !code;
    else if (line.startsWith("[[", i)) link++;
    else if (line.startsWith("]]", i) && link > 0) link--;
    else if (c === "|" && !code && link === 0) {
      push(i);
      start = i + 1;
    }
  }
  push(end);
  return out;
}

/** A row's cells as written. */
export function splitRow(line: string): string[] {
  return rowSpans(line).map((s) => s.text);
}

const SEPARATOR = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;

/** Whether a line is a table's second, `| --- | :-: |`. */
export function isSeparator(line: string): boolean {
  return SEPARATOR.test(line);
}

function alignOf(cell: string): Align {
  const l = cell.startsWith(":");
  const r = cell.endsWith(":");
  return l && r ? "center" : r ? "right" : l ? "left" : null;
}

/** A pipe table's rows and alignment, or null if the text is not one. Every row gets as many
 * cells as the widest row has. */
export function parseTable(src: string): Table | null {
  const lines = src.split("\n").filter((l) => l.trim());
  if (lines.length < 2 || !SEPARATOR.test(lines[1])) return null;
  const rows = [lines[0], ...lines.slice(2)].map(splitRow);
  const align = splitRow(lines[1]).map(alignOf);
  const tags = [lines[0], ...lines.slice(2)].map(rowTag);
  const n = Math.max(align.length, ...rows.map((r) => r.length));
  return {
    rows: rows.map((r) => [...r, ...Array<string>(n - r.length).fill("")]),
    align: [...align, ...Array<Align>(n - align.length).fill(null)],
    ...(tags.some(Boolean) ? { tags } : {}),
  };
}

const segmenter = typeof Intl !== "undefined" && "Segmenter" in Intl ? new Intl.Segmenter(undefined, { granularity: "grapheme" }) : null;

function wide(cp: number): boolean {
  return (
    (cp >= 0x1100 && cp <= 0x115f) ||
    (cp >= 0x2e80 && cp <= 0x303e) ||
    (cp >= 0x3041 && cp <= 0x33ff) ||
    (cp >= 0x3400 && cp <= 0x4dbf) ||
    (cp >= 0x4e00 && cp <= 0x9fff) ||
    (cp >= 0xa000 && cp <= 0xa4cf) ||
    (cp >= 0xac00 && cp <= 0xd7a3) ||
    (cp >= 0xf900 && cp <= 0xfaff) ||
    (cp >= 0xfe30 && cp <= 0xfe4f) ||
    (cp >= 0xff00 && cp <= 0xff60) ||
    (cp >= 0xffe0 && cp <= 0xffe6) ||
    (cp >= 0x20000 && cp <= 0x3fffd)
  );
}

/** How many columns of a monospaced font the text takes: East Asian wide characters and emoji
 * take two, combining marks and zero-width characters none. */
export function displayWidth(s: string): number {
  let w = 0;
  const parts = segmenter ? Array.from(segmenter.segment(s), (x) => x.segment) : Array.from(s);
  for (const g of parts) {
    if (/^[​-‏⁠﻿]+$/.test(g) || /^\p{M}+$/u.test(g)) continue;
    w += wide(g.codePointAt(0)!) || /\p{Emoji_Presentation}|️/u.test(g) ? 2 : 1;
  }
  return w;
}

function pad(cell: string, width: number, align: Align): string {
  const n = Math.max(0, width - displayWidth(cell));
  if (align === "right") return " ".repeat(n) + cell;
  if (align === "center") return " ".repeat(Math.floor(n / 2)) + cell + " ".repeat(Math.ceil(n / 2));
  return cell + " ".repeat(n);
}

function rule(width: number, align: Align): string {
  if (align === "left") return `:${"-".repeat(width - 1)}`;
  if (align === "right") return `${"-".repeat(width - 1)}:`;
  if (align === "center") return `:${"-".repeat(width - 2)}:`;
  return "-".repeat(width);
}

/** The table as text: pipes at both ends, a space either side of every cell, each column as
 * wide as its widest cell (at least three), cells placed by the column's alignment. */
export function formatTable(t: Table): string {
  const n = t.align.length;
  const widths = Array.from({ length: n }, (_, c) => Math.max(3, ...t.rows.map((r) => displayWidth(r[c] ?? ""))));
  const line = (cells: string[]) => `| ${cells.join(" | ")} |`;
  const rows = t.rows.map((r, i) => line(widths.map((w, c) => pad(r[c] ?? "", w, t.align[c]))) + (t.tags?.[i] ?? ""));
  return [rows[0], line(widths.map((w, c) => rule(w, t.align[c]))), ...rows.slice(1)].join("\n");
}

/** What a cell shows while it is edited: its Markdown, with escaped pipes as plain ones. */
export function cellText(raw: string): string {
  return raw.replace(/\\\|/g, "|");
}

/** The Markdown for what was typed into a cell: pipes escaped (a table cell cannot hold a bare
 * one, a wikilink's alias included), line breaks as `<br>`, and no space at the ends. */
export function cellSource(text: string): string {
  return text
    .replace(/\r?\n/g, "<br>")
    .replace(/\\?\|/g, "\\|")
    .trim();
}

/** Which cell a place in the table's text is in: row 0 is the header, and the separator line
 * counts as the header. A place just before a pipe is in the cell the pipe ends, just after it
 * in the next. */
export function cellAt(src: string, offset: number): { row: number; col: number } | null {
  const lines = src.split("\n");
  let at = 0;
  for (let i = 0; i < lines.length; i++) {
    const end = at + lines[i].length;
    if (offset <= end) {
      const spans = rowSpans(lines[i]);
      const off = offset - at;
      let col = spans.findIndex((s) => off <= s.end);
      if (col < 0) col = spans.length - 1;
      return { row: i <= 1 ? 0 : i - 1, col: Math.max(0, col) };
    }
    at = end + 1;
  }
  return null;
}

/** Where a cell's text starts in the table's text (its end with `end`). */
export function cellOffset(src: string, row: number, col: number, end = false): number {
  const lines = src.split("\n");
  const i = row === 0 ? 0 : row + 1;
  let at = 0;
  for (let k = 0; k < Math.min(i, lines.length - 1); k++) at += lines[k].length + 1;
  const line = lines[Math.min(i, lines.length - 1)];
  const spans = rowSpans(line);
  const s = spans[Math.min(col, spans.length - 1)];
  return at + (s ? (end ? s.to : s.from) : 0);
}

const copy = (t: Table): Table => ({ rows: t.rows.map((r) => [...r]), align: [...t.align], ...(t.tags ? { tags: [...t.tags] } : {}) });

export function setCell(t: Table, row: number, col: number, raw: string): Table {
  const out = copy(t);
  if (out.rows[row] && col < out.align.length) out.rows[row][col] = raw;
  return out;
}

/** An empty row before body row `at` (1 is the first under the header; past the end appends). */
export function insertRow(t: Table, at: number): Table {
  const out = copy(t);
  const i = Math.max(1, Math.min(at, out.rows.length));
  out.rows.splice(i, 0, Array<string>(out.align.length).fill(""));
  out.tags?.splice(i, 0, "");
  return out;
}

/** Remove a body row; the header stays. */
export function deleteRow(t: Table, row: number): Table {
  const out = copy(t);
  if (row >= 1 && row < out.rows.length) {
    out.rows.splice(row, 1);
    out.tags?.splice(row, 1);
  }
  return out;
}

/** An empty column before column `at` (past the end appends). */
export function insertColumn(t: Table, at: number): Table {
  const out = copy(t);
  const c = Math.max(0, Math.min(at, out.align.length));
  for (const r of out.rows) r.splice(c, 0, "");
  out.align.splice(c, 0, null);
  return out;
}

/** Remove a column; the last one stays. */
export function deleteColumn(t: Table, col: number): Table {
  const out = copy(t);
  if (out.align.length <= 1 || col < 0 || col >= out.align.length) return out;
  for (const r of out.rows) r.splice(col, 1);
  out.align.splice(col, 1);
  return out;
}

/** Swap a body row with the one `delta` away (the header does not move). */
export function moveRow(t: Table, row: number, delta: number): Table {
  const out = copy(t);
  const to = row + delta;
  if (row < 1 || to < 1 || row >= out.rows.length || to >= out.rows.length) return out;
  [out.rows[row], out.rows[to]] = [out.rows[to], out.rows[row]];
  if (out.tags) [out.tags[row], out.tags[to]] = [out.tags[to], out.tags[row]];
  return out;
}

/** Give a row a depth tag (`{d2}`), or take its tag away (""). A tag already written keeps the
 * spaces before it. */
export function setRowTag(t: Table, row: number, tag: string): Table {
  const out = copy(t);
  if (row < 0 || row >= out.rows.length) return out;
  const tags = out.tags ?? Array<string>(out.rows.length).fill("");
  const space = /^\s*/.exec(tags[row])![0];
  tags[row] = tag ? space + tag : "";
  if (tags.some(Boolean)) out.tags = tags;
  else delete out.tags;
  return out;
}

/** Swap a column, and its alignment, with the one `delta` away. */
export function moveColumn(t: Table, col: number, delta: number): Table {
  const out = copy(t);
  const to = col + delta;
  if (col < 0 || to < 0 || col >= out.align.length || to >= out.align.length) return out;
  for (const r of out.rows) [r[col], r[to]] = [r[to], r[col]];
  [out.align[col], out.align[to]] = [out.align[to], out.align[col]];
  return out;
}

/** Move a body row, with its depth tag, so that it ends up at row `to`; the rows between close
 * up. The header does not move, and nothing goes above it. */
export function moveRowTo(t: Table, from: number, to: number): Table {
  const out = copy(t);
  if (from < 1 || to < 1 || from >= out.rows.length || to >= out.rows.length || from === to) return out;
  out.rows.splice(to, 0, ...out.rows.splice(from, 1));
  if (out.tags) out.tags.splice(to, 0, ...out.tags.splice(from, 1));
  return out;
}

/** Move a column, with its alignment, so that it ends up at column `to`. */
export function moveColumnTo(t: Table, from: number, to: number): Table {
  const out = copy(t);
  const n = out.align.length;
  if (from < 0 || to < 0 || from >= n || to >= n || from === to) return out;
  for (const r of out.rows) r.splice(to, 0, ...r.splice(from, 1));
  out.align.splice(to, 0, ...out.align.splice(from, 1));
  return out;
}

export function setAlign(t: Table, col: number, align: Align): Table {
  const out = copy(t);
  if (col >= 0 && col < out.align.length) out.align[col] = align;
  return out;
}

/** A new table: a header and one row, `cols` columns wide. */
export function emptyTable(cols = 2): Table {
  return { rows: [Array<string>(cols).fill(""), Array<string>(cols).fill("")], align: Array<Align>(cols).fill(null) };
}

/** The smallest change by whole lines that turns `a` into `b`: offsets in `a` and the text to
 * put there, or null if they are the same. Lines that stay the same are not touched. */
export function lineDiff(a: string, b: string): { from: number; to: number; insert: string } | null {
  if (a === b) return null;
  const al = a.split("\n");
  const bl = b.split("\n");
  let p = 0;
  while (p < al.length && p < bl.length && al[p] === bl[p]) p++;
  let s = 0;
  while (s < al.length - p && s < bl.length - p && al[al.length - 1 - s] === bl[bl.length - 1 - s]) s++;
  const offset = (i: number) => al.slice(0, i).reduce((n, l) => n + l.length + 1, 0);
  const aMid = al.slice(p, al.length - s);
  const bMid = bl.slice(p, bl.length - s);
  if (aMid.length && bMid.length) {
    const from = offset(p);
    return { from, to: from + aMid.join("\n").length, insert: bMid.join("\n") };
  }
  if (bMid.length) {
    // Only new lines: before line p, or after the last.
    if (p < al.length) {
      const at = offset(p);
      return { from: at, to: at, insert: `${bMid.join("\n")}\n` };
    }
    return { from: a.length, to: a.length, insert: `\n${bMid.join("\n")}` };
  }
  // Only lines removed, with one line break.
  const from = offset(p);
  const to = from + aMid.join("\n").length;
  return al.length - s < al.length ? { from, to: to + 1, insert: "" } : { from: from - 1, to, insert: "" };
}

export type TableOp =
  | "row-above"
  | "row-below"
  | "delete-row"
  | "column-left"
  | "column-right"
  | "delete-column"
  | "move-row-up"
  | "move-row-down"
  | "move-column-left"
  | "move-column-right"
  | "align-left"
  | "align-center"
  | "align-right"
  | "align-none"
  | "format";

/** Apply a command to the table at a cell: the new table, and the cell to carry on in. A row
 * cannot go above the header, nor the header be deleted or moved; the last column stays. */
export function applyOp(t: Table, op: TableOp, row: number, col: number): { table: Table; row: number; col: number } {
  const rows = t.rows.length;
  switch (op) {
    case "row-above":
      return { table: insertRow(t, Math.max(1, row)), row: Math.max(1, row), col };
    case "row-below":
      return { table: insertRow(t, row + 1), row: row + 1, col };
    case "delete-row":
      if (row < 1) return { table: t, row, col };
      return { table: deleteRow(t, row), row: Math.min(row, rows - 2), col };
    case "column-left":
      return { table: insertColumn(t, col), row, col };
    case "column-right":
      return { table: insertColumn(t, col + 1), row, col: col + 1 };
    case "delete-column":
      if (t.align.length <= 1) return { table: t, row, col };
      return { table: deleteColumn(t, col), row, col: Math.min(col, t.align.length - 2) };
    case "move-row-up":
      return row > 1 ? { table: moveRow(t, row, -1), row: row - 1, col } : { table: t, row, col };
    case "move-row-down":
      return row >= 1 && row < rows - 1 ? { table: moveRow(t, row, 1), row: row + 1, col } : { table: t, row, col };
    case "move-column-left":
      return col > 0 ? { table: moveColumn(t, col, -1), row, col: col - 1 } : { table: t, row, col };
    case "move-column-right":
      return col < t.align.length - 1 ? { table: moveColumn(t, col, 1), row, col: col + 1 } : { table: t, row, col };
    case "align-left":
    case "align-center":
    case "align-right":
      return { table: setAlign(t, col, op.slice(6) as Align), row, col };
    case "align-none":
      return { table: setAlign(t, col, null), row, col };
    case "format":
      return { table: t, row, col };
  }
}
