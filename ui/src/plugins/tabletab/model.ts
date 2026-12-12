// The Table tab plugin's logic without the DOM: a note's tables found in its text, found again
// after the note changed, and what the Depth column takes. Unit-tested in node.

import { isSeparator, splitRow } from "../../editor/tablemodel";

/** A pipe table in a note's text. */
export interface TableSpot {
  /** Where its first line starts and its last line ends (before the line break). */
  from: number;
  to: number;
  /** Its first line, counted from 0. */
  line: number;
  /** Its first line as written: to know it again. */
  header: string;
}

const FENCE = /^ {0,3}(`{3,}|~{3,})/;

/** Whether a line has a pipe that is not escaped. */
function hasPipe(line: string): boolean {
  for (let i = 0; i < line.length; i++) {
    if (line[i] === "\\") i++;
    else if (line[i] === "|") return true;
  }
  return false;
}

/** A note's pipe tables, in order, as live preview draws them: a line with a pipe at the left
 * margin, then a delimiter row with as many cells (`| --- | :-: |`), then the rows that follow,
 * up to a blank line or a line without a pipe. Not in the frontmatter, fenced code or display
 * maths, and not in a quote or a list (those are not drawn as tables Ox edits). */
export function findTables(text: string): TableSpot[] {
  const lines = text.split("\n");
  const starts: number[] = [];
  let at = 0;
  for (const l of lines) {
    starts.push(at);
    at += l.length + 1;
  }
  const out: TableSpot[] = [];
  let i = 0;
  if (lines[0] === "---") {
    let j = 1;
    while (j < lines.length && lines[j] !== "---" && lines[j] !== "...") j++;
    if (j < lines.length) i = j + 1;
  }
  let fence: string | null = null;
  let math = false;
  for (; i < lines.length; i++) {
    const l = lines[i];
    if (fence) {
      const m = FENCE.exec(l);
      if (m && m[1][0] === fence[0] && m[1].length >= fence.length && !l.slice(m[0].length).trim()) fence = null;
      continue;
    }
    const f = FENCE.exec(l);
    if (f) {
      fence = f[1];
      continue;
    }
    if (math) {
      if (/\$\$\s*$/.test(l)) math = false;
      continue;
    }
    if (/^\s*\$\$/.test(l) && !/^\s*\$\$[\s\S]*\S[\s\S]*\$\$\s*$/.test(l)) {
      math = true;
      continue;
    }
    if (/^\s/.test(l) || !hasPipe(l) || i + 1 >= lines.length) continue;
    const sep = lines[i + 1];
    if (!isSeparator(sep) || !hasPipe(sep) || /^\s/.test(sep) || splitRow(sep).length !== splitRow(l).length) continue;
    let j = i + 1;
    while (j + 1 < lines.length && lines[j + 1].trim() && hasPipe(lines[j + 1]) && !FENCE.test(lines[j + 1])) j++;
    out.push({ from: starts[i], to: starts[j] + lines[j].length, line: i, header: l });
    i = j;
  }
  return out;
}

/** Which of a note's tables is the one a tab showed: the one at `at` (a place in it), else the
 * one with its header nearest its old place, else the one at its old place. -1 if none. */
export function findAgain(spots: readonly TableSpot[], want: { at?: number | null; index: number; header?: string }): number {
  if (want.at != null) {
    const i = spots.findIndex((s) => s.from <= want.at! && want.at! <= s.to);
    if (i >= 0) return i;
  }
  if (want.header) {
    let best = -1;
    spots.forEach((s, i) => {
      if (s.header === want.header && (best < 0 || Math.abs(i - want.index) < Math.abs(best - want.index))) best = i;
    });
    if (best >= 0) return best;
  }
  return want.index >= 0 && want.index < spots.length ? want.index : -1;
}

/** The table a line of the note is in. -1 if none. */
export function tableAtLine(spots: readonly TableSpot[], text: string, line: number): number {
  return spots.findIndex((s) => {
    const last = s.line + text.slice(s.from, s.to).split("\n").length - 1;
    return s.line <= line && line <= last;
  });
}

const DEPTH = /\{(?:d\d+|depth=\d+|sd\d+|start[ \t]+depth=\d+)\}/;

/** Whether a note uses depth tags (3DMD): then its tables get a Depth column. */
export function usesDepth(text: string): boolean {
  return DEPTH.test(text);
}

/** What was typed into the Depth column as a row's tag: `2`, `d2` or `{d2}` give `{d2}`,
 * `{depth=2}` stays, nothing takes the tag away. null if it is not a depth. */
export function rowTagInput(typed: string): string | null {
  const s = typed.trim();
  if (!s) return "";
  const m = /^(?:\{d([1-9]\d*)\}|d?([1-9]\d*))$/.exec(s);
  if (m) return `{d${m[1] ?? m[2]}}`;
  if (/^\{depth=[1-9]\d*\}$/.test(s)) return s;
  return null;
}

/** The depth a row tag gives, for the Depth column: `{d2}` and `{depth=2}` show as 2. */
export function rowTagShown(tag: string): string {
  const m = /\{(?:d|depth=)(\d+)\}/.exec(tag);
  return m ? m[1] : tag.trim();
}

const TAG = /\{(?:d\d+|depth=\d+|sd\d+|start[ \t]+depth=\d+|e|end)\}/g;

/** A cell's HTML with its depth tags marked, to be drawn dimmed. Only the text between tags is
 * touched, never a tag's attributes. */
export function markTags(html: string): string {
  return html
    .split(/(<[^>]*>)/)
    .map((part, i) => (i % 2 ? part : part.replace(TAG, '<span class="ox-depth-tag">$&</span>')))
    .join("");
}

/** Where a row or column dragged by its handle would be dropped: the gap before the first item
 * whose middle is past the pointer, or after the last. `mids` are the items' middles along the
 * drag, in order, and `first` the first item's index (1 for rows: the header stays). */
export function dropGap(mids: readonly number[], at: number, first = 0): number {
  const i = mids.findIndex((m) => at < m);
  return first + (i < 0 ? mids.length : i);
}

/** The place an item dragged from `from` takes when dropped in the gap before item `gap`: null
 * when that is where it already is. */
export function dropTo(from: number, gap: number): number | null {
  const to = gap > from ? gap - 1 : gap;
  return to === from ? null : to;
}

/** How far to scroll, per frame, a list a pointer is dragging along: faster the nearer the
 * pointer is to an end (or past it), 0 away from the ends. */
export function edgeScroll(at: number, start: number, end: number, edge = 32, max = 16): number {
  if (at < start + edge) return -Math.ceil((max * Math.min(edge, start + edge - at)) / edge);
  if (at > end - edge) return Math.ceil((max * Math.min(edge, at - (end - edge))) / edge);
  return 0;
}

/** The tab's title: "Table · Note", with its number when the note has more than one. */
export function tabTitle(note: string, index: number, count: number): string {
  return count > 1 ? `Table ${index + 1} · ${note}` : `Table · ${note}`;
}
