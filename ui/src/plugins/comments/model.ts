// The Comments plugin's logic, without the DOM (test/unit/comments.test.ts): whose remarks are
// yours, times in short, the vault's threads filtered, and where a notebook's comment goes.

import type { Text } from "@codemirror/state";
import { latest, type ListedThread, type ParsedComments, type Remark, type Thread } from "../../comments";
import { cellAt, cellEnd, type Cell } from "../../editor/cells";
import { nameOnly } from "../../people";

const norm = (s: string) => nameOnly(s).replace(/\s+/g, " ").trim().toLowerCase();

/** Whether a remark is yours: written under your name (case and spacing aside). */
export function isMine(r: Remark, me: string | null | undefined): boolean {
  return !!me && !!r.author && norm(r.author) === norm(me);
}

/** The remark of yours that editing changes: your last reply in the thread, else its comment
 * if you wrote it; null when none is yours. */
export function editable(t: Thread, me: string | null | undefined): { reply?: number; remark: Remark } | null {
  for (let i = t.replies.length - 1; i >= 0; i--) if (isMine(t.replies[i], me)) return { reply: i, remark: t.replies[i] };
  return isMine(t.comment, me) ? { remark: t.comment } : null;
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** A remark's time in short: "14:03" today, "yesterday 14:03", "7 Dec 14:03" this year,
 * "7 Dec 2025" before. */
export function when(time: string, now = new Date()): string {
  const m = /^(\d{4})-(\d\d)-(\d\d)(?:[ T](\d\d:\d\d))?$/.exec(time);
  if (!m) return time;
  const [, y, mo, d, hm] = m;
  const day = Date.UTC(+y, +mo - 1, +d);
  const today = Date.UTC(now.getFullYear(), now.getMonth(), now.getDate());
  const days = Math.round((today - day) / 86400000);
  const clock = hm ? ` ${hm}` : "";
  if (days === 0) return hm ?? "today";
  if (days === 1) return `yesterday${clock}`;
  if (+y === now.getFullYear()) return `${+d} ${MONTHS[+mo - 1]}${clock}`;
  return `${+d} ${MONTHS[+mo - 1]} ${y}`;
}

/** The vault's threads with every word of `q` in their words, anchor, authors or note's path;
 * the newest first. */
export function filterThreads(list: ListedThread[], q: string): ListedThread[] {
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  const hay = (t: ListedThread) => [t.path, t.anchor ?? "", ...[t.comment, ...t.replies].flatMap((r) => [r.author, r.text])].join("\n").toLowerCase();
  return list
    .filter((t) => !words.length || words.every((w) => hay(t).includes(w)))
    .sort((a, b) => latest(b).localeCompare(latest(a)) || a.path.localeCompare(b.path) || (a.line ?? 0) - (b.line ?? 0));
}

/** The reference (or its highlight) at `pos`: what hovering over it shows. */
export function threadOn(p: ParsedComments, pos: number): Thread | null {
  const r = p.refs.find((x) => pos >= (x.mark?.from ?? x.from) && pos <= Math.max(x.to, x.mark?.to ?? 0));
  return r ? (p.threads.find((t) => t.id === r.id) ?? null) : null;
}

/** Where a comment on `from..to` puts its thread in a notebook: at the end of its Markdown cell
 * (the note's end for the last cell). Code and raw cells take none. */
export function notebookPlace(doc: Text, cells: readonly Cell[], from: number, to: number): { defs_at?: number } | { refuse: string } {
  if (!cells.length) return {};
  const i = cellAt(cells, from);
  if (cellAt(cells, Math.max(from, to - 1)) !== i) return { refuse: "A comment stays in one cell: select text in one cell" };
  if (cells[i].kind !== "markdown") return { refuse: "Comments go on Markdown cells: a code cell has no room for a footnote" };
  return i === cells.length - 1 ? {} : { defs_at: cellEnd(doc, cells, i) };
}

/** How many threads, in words. */
export function countText(n: number): string {
  return n === 0 ? "No comments" : n === 1 ? "1 comment" : `${n} comments`;
}
