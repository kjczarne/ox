// GFM tables to HTML (cells rendered as inline Markdown).

import { type Align, cellText, parseTable } from "../editor/tablemodel";
import { escapeHtml, inlineHtml } from "./inline";

/** A cell's Markdown, as written in the table, to HTML. */
export function cellHtml(raw: string): string {
  return inlineHtml(cellText(raw));
}

/** A cell's element: its place in the table in data attributes, and its content in a `.ox-cell`
 * that keeps a long cell from widening its column past a readable width. */
export function cellElementHtml(tag: "th" | "td", raw: string, row: number, col: number, align: Align): string {
  const style = align ? ` style="text-align:${align}"` : "";
  return `<${tag}${style} data-row="${row}" data-col="${col}"><div class="ox-cell">${cellHtml(raw)}</div></${tag}>`;
}

export function tableHtml(src: string): string {
  const t = parseTable(src);
  if (!t) return `<pre>${escapeHtml(src)}</pre>`;
  const row = (cells: string[], r: number) => cells.map((c, i) => cellElementHtml(r === 0 ? "th" : "td", c, r, i, t.align[i])).join("");
  const body = t.rows
    .slice(1)
    .map((cells, i) => `<tr>${row(cells, i + 1)}</tr>`)
    .join("");
  return `<table class="ox-table"><thead><tr>${row(t.rows[0], 0)}</tr></thead><tbody>${body}</tbody></table>`;
}
