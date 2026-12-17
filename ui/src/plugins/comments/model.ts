// The Comments plugin's logic, without the DOM (test/unit/comments.test.ts): whose remarks are
// yours, times in short, the vault's threads filtered, where a notebook's comment goes, and
// where threads on code (kept in the cells' metadata) sit in the text.

import type { Text } from "@codemirror/state";
import { latest, type ListedThread, type ParsedComments, type Remark, type Thread } from "../../comments";
import { cellAt, cellEnd, type Cell } from "../../editor/cells";
import { nameOnly } from "../../people";
import type { CellThread } from "../../types";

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

/** Where a code cell's text ends: its closing fence (a paired note's block knows it). */
function codeEnd(doc: Text, cells: readonly Cell[], i: number): number {
  return cells[i].to ?? cellEnd(doc, cells, i);
}

/** A new comment on code: the cell it goes on (a notebook's by its key, which a cell gets when
 * it is saved; a paired note's code block by its place, from 0), the line of the code the
 * selection starts on (from 0), and the words selected. */
export interface CodePlace {
  key: string | null;
  block?: number;
  line: number;
  anchor: string;
}

/** Where a comment on `from..to` goes when it is on code; null when it is not (text takes a
 * footnote), a refusal when it is partly code or on a fence. `paired`: a note's code blocks,
 * the only cells it has. */
export function codePlace(doc: Text, cells: readonly Cell[], from: number, to: number, paired: boolean): CodePlace | { refuse: string } | null {
  if (!cells.length) return null;
  const i = cellAt(cells, from);
  const c = cells[i];
  if (c.kind !== "code" || from < c.from) return null;
  const end = codeEnd(doc, cells, i);
  if (from > end) return null;
  const last = Math.max(from, to - (to > from ? 1 : 0));
  if (cellAt(cells, last) !== i || last > end) return { refuse: paired ? "A comment on code stays in one code block" : "A comment stays in one cell: select text in one cell" };
  const fence = doc.lineAt(c.from).number;
  const closing = doc.lineAt(end).number;
  const a = doc.lineAt(from).number;
  if (a <= fence || doc.lineAt(last).number >= closing) return { refuse: "Comment on the code, not its fence" };
  return { key: c.key, ...(paired ? { block: i } : {}), line: a - fence - 1, anchor: doc.sliceString(from, to).trim() };
}

/** A thread on code, where it is in the text: on its words when they are still on its line,
 * else on the whole line. */
export interface PlacedThread {
  thread: Thread;
  from: number;
  to: number;
}

/** The code cells' threads (by cell key) placed in the text: the code starts the line after
 * the cell's opening fence; a line past the code's end is its last line. */
export function placeCodeThreads(doc: Text, cells: readonly Cell[], byKey: ReadonlyMap<string, CellThread[]>): PlacedThread[] {
  const out: PlacedThread[] = [];
  cells.forEach((c, i) => {
    const ts = c.kind === "code" && c.key ? byKey.get(c.key) : undefined;
    if (!ts?.length) return;
    const fence = doc.lineAt(c.from).number;
    const closing = doc.lineAt(codeEnd(doc, cells, i)).number;
    for (const t of ts) {
      const n = Math.min(fence + 1 + t.line, Math.max(fence + 1, closing - 1));
      if (n > doc.lines) continue;
      const line = doc.line(n);
      const words = (t.anchor ?? "").split("\n")[0];
      const k = words ? line.text.indexOf(words) : -1;
      const from = k >= 0 ? line.from + k : line.from;
      const to = k >= 0 ? from + words.length : line.to;
      out.push({
        thread: { id: t.id, anchor: t.anchor ?? null, kept: false, line: n - 1, at: from, def_line: n - 1, comment: t.comment, replies: t.replies ?? [], cell: c.key },
        from,
        to,
      });
    }
  });
  return out;
}

/** A note's threads in its order: its footnotes' and its code's, by where they are. */
export function mergeThreads(footnotes: Thread[], code: Thread[]): Thread[] {
  if (!code.length) return footnotes;
  const where = (t: Thread) => (t.at == null ? Infinity : t.at);
  return [...footnotes, ...code].sort((a, b) => where(a) - where(b));
}

/** The thread's place after (dir 1) or before (dir -1) `pos`, going round; places in any order. */
export function stepPlace<T extends { from: number; to: number }>(places: T[], pos: number, dir: 1 | -1): T | null {
  if (!places.length) return null;
  const sorted = [...places].sort((a, b) => a.from - b.from);
  if (dir > 0) return sorted.find((r) => r.from > pos) ?? sorted[0];
  return [...sorted].reverse().find((r) => r.to < pos) ?? sorted[sorted.length - 1];
}
