// 3DMD (depth-tagged Markdown, spec 1.0) in the editor: what depth each line of a note is at,
// by the same rules as the core's renderer (crates/ox-core/src/depth.rs). A block tag line
// (`{d2}`, `{depth=2}`) gives the block after it its depth, up to a blank line; a span
// (`{sd2}` … `{e}` on lines of their own) gives every block in it its depth, and a block tag
// inside overrides it; inline, the text before `{d3}` has depth 3, back to the previous tag or
// the start of its paragraph, list item, heading or table row (over the lines before, too), and
// `{sd3}`…`{e}` gives what is between depth 3. Fenced code, inline code and TeX math are not
// looked into. Pure, for unit tests.

/** A run of a line: text at a depth (null: always shown), or a tag. Offsets in the line. */
export interface Seg {
  from: number;
  to: number;
  depth: number | null;
  marker: boolean;
}

export interface LineInfo {
  /** tag: a block tag or span line; code: fenced code; text; blank. */
  kind: "tag" | "code" | "text" | "blank";
  /** The block's depth: its block tag's, else its span's; null when untagged. */
  depth: number | null;
  /** A text line's tags and runs, when it has tags or is inside an inline span. */
  segs: Seg[];
}

const BLOCK_TAG = /^\s*\{d(?:epth=)?(\d+)\}\s*$/;
const SPAN_START = /^\s*\{(?:start\s+depth=|sd)(\d+)\}\s*$/;
const SPAN_END = /^\s*\{(?:end|e)\}\s*$/;
const MARKER = /\{d(?:epth=)?(\d+)\}|\{(?:start[ \t]+depth=|sd)(\d+)\}|\{(?:end|e)\}/g;
const FENCE = /^(`{3,}|~{3,})/;
/** A line that starts an element of its own: a list item, heading or table row, maybe quoted. */
const ELEMENT = /^[ \t]*(?:>[ \t]?)*(?:(#{1,6}(?:[ \t]|$))|[-*+][ \t]|\p{Nd}{1,9}[.)][ \t]|\|)/u;
const NUL = "\u0000";

/** Which lines are fenced code, the fence lines included. */
function fencedLines(lines: readonly string[]): boolean[] {
  const code = lines.map(() => false);
  let fence: string | null = null;
  lines.forEach((line, i) => {
    const t = line.trim();
    if (fence) {
      code[i] = true;
      if (t.startsWith(fence) && [...t].every((c) => c === fence![0])) fence = null;
      return;
    }
    const f = FENCE.exec(t);
    if (f) {
      fence = f[1];
      code[i] = true;
    }
  });
  return code;
}

/** Whether a blank line starts at `i`: a newline, spaces or tabs, and another newline. */
function blankAt(s: string, i: number): boolean {
  if (s[i] !== "\n") return false;
  let k = i + 1;
  while (s[k] === " " || s[k] === "\t") k++;
  return s[k] === "\n";
}

/** Whitespace as Python's `\s` has it: the core follows the Python reference. */
function pySpace(c: string): boolean {
  return (/\s/.test(c) && c !== "﻿") || c === "\x85" || (c >= "\x1c" && c <= "\x1f");
}

/** Inline code, as the core finds it (code_spans in depth.rs): a run of backticks not after a
 * backslash, at least one character, and a run of exactly as many, within a paragraph. */
function codeSpans(s: string): [number, number][] {
  const out: [number, number][] = [];
  let p = 0;
  while (p < s.length) {
    if (s[p] === "`" && (p === 0 || (s[p - 1] !== "`" && s[p - 1] !== "\\"))) {
      let ticks = 0;
      while (s[p + ticks] === "`") ticks++;
      let q = p + ticks;
      let end = -1;
      while (q < s.length && !blankAt(s, q)) {
        q++;
        let run = 0;
        while (s[q + run] === "`") run++;
        if (s[q - 1] !== "`" && run === ticks) {
          end = q + ticks;
          break;
        }
      }
      if (end >= 0) {
        out.push([p, end]);
        p = end;
        continue;
      }
    }
    p++;
  }
  return out;
}

/** TeX math, as the core finds it (math_spans in depth.rs): `$$…$$`, or `$…$` with no space
 * inside either `$` and no digit after the closing one ("$5 and $10" is not math). */
function mathSpans(s: string): [number, number][] {
  const out: [number, number][] = [];
  let p = 0;
  while (p < s.length) {
    if (s[p] === "$" && (p === 0 || (s[p - 1] !== "$" && s[p - 1] !== "\\"))) {
      const e = mathAt(s, p);
      if (e !== null) {
        out.push([p, e]);
        p = e;
        continue;
      }
    }
    p++;
  }
  return out;
}

function mathAt(s: string, p: number): number | null {
  if (s[p + 1] === "$") {
    let q = p + 2;
    if (q >= s.length || s[q] === "$") return null;
    while (q < s.length && s[q] !== "$") {
      if (blankAt(s, q)) return null;
      q++;
    }
    return s[q + 1] === "$" ? q + 2 : null;
  }
  if (p + 1 >= s.length || pySpace(s[p + 1])) return null;
  let q = p + 1;
  for (;;) {
    if (q >= s.length || s[q] === "$") return null;
    if (s[q] === "\\") {
      if (q + 1 >= s.length || s[q + 1] === "\n") return null;
      q += 2;
    } else {
      if (blankAt(s, q)) return null;
      q++;
    }
    if (s[q] === "$" && !pySpace(s[q - 1]) && s[q - 1] !== "\\" && !/^\p{Nd}/u.test(s.slice(q + 1, q + 3))) return q + 1;
  }
}

/** The lines with inline code and maths blanked out, so that no tag is read in them. */
function maskVerbatim(lines: readonly string[], code: readonly boolean[]): string[] {
  if (!lines.some((l) => l.includes("`") || l.includes("$"))) return [...lines];
  // Fenced code blanked, its line breaks too, as the core takes it out of the text first.
  let scan = lines.map((l, i) => (code[i] ? NUL.repeat(l.length) : l) + (i < lines.length - 1 ? (code[i] && code[i + 1] ? NUL : "\n") : "")).join("");
  const blank = (s: string, ranges: [number, number][]) => {
    const c = s.split("");
    for (const [a, z] of ranges) for (let k = a; k < z; k++) if (c[k] !== "\n") c[k] = NUL;
    return c.join("");
  };
  const ranges = codeSpans(scan);
  scan = blank(scan, ranges);
  ranges.push(...mathSpans(scan));
  return blank(lines.join("\n"), ranges).split("\n");
}

/** Each line's depth and inline runs. */
export function scanDepth(lines: readonly string[]): LineInfo[] {
  const code = fencedLines(lines);
  const masked = maskVerbatim(lines, code);
  const out: LineInfo[] = [];
  let pending: number | null = null;
  let pendingUsed = false;
  let span: number | null = null;
  const stack: number[] = [];
  const top = () => (stack.length ? stack[stack.length - 1] : null);
  // Where the text a trailing tag takes starts: after the last tag, or where its paragraph,
  // list item, heading or table row starts. Null at a block's start.
  let reach: { line: number; from: number } | null = null;
  let afterHeading = false;
  const boundary = (info: LineInfo) => {
    out.push(info);
    reach = null;
    afterHeading = false;
  };
  // Line `j` from `from` on, taken by a trailing tag on a later line.
  const retag = (j: number, from: number, depth: number) => {
    const segs = out[j].segs;
    if (!segs.length) {
      if (from < lines[j].length) out[j].segs = [{ from, to: lines[j].length, depth, marker: false }];
      return;
    }
    const last = segs[segs.length - 1];
    if (!last.marker && last.from >= from) last.depth = depth;
  };
  lines.forEach((line, i) => {
    const m = masked[i];
    const t = m.trim();
    if (code[i]) {
      if (pending !== null) pendingUsed = true;
      return boundary({ kind: "code", depth: pending ?? span, segs: [] });
    }
    if (t === "") {
      if (pendingUsed) {
        pending = null;
        pendingUsed = false;
      }
      return boundary({ kind: "blank", depth: null, segs: [] });
    }
    const ss = SPAN_START.exec(t);
    if (ss) {
      span = Number(ss[1]);
      return boundary({ kind: "tag", depth: null, segs: [] });
    }
    // `{e}` on its own line closes the block span, or else the innermost inline span.
    if (SPAN_END.test(t) && span !== null) {
      span = null;
      return boundary({ kind: "tag", depth: null, segs: [] });
    }
    const bt = BLOCK_TAG.exec(t);
    if (bt) {
      pending = Number(bt[1]);
      pendingUsed = false;
      return boundary({ kind: "tag", depth: null, segs: [] });
    }
    if (pending !== null) pendingUsed = true;
    const el = ELEMENT.exec(m);
    let from: { line: number; from: number } = el || afterHeading || !reach ? { line: i, from: 0 } : reach;
    afterHeading = !!el?.[1];
    const info: LineInfo = { kind: "text", depth: pending ?? span, segs: [] };
    out.push(info);
    const segs: Seg[] = [];
    let last = 0;
    for (const k of m.matchAll(MARKER)) {
      const at = k.index!;
      if (k[1] !== undefined) {
        const d = Number(k[1]);
        for (let j = from.line; j < i; j++) retag(j, j === from.line ? from.from : 0, d);
        if (at > last) segs.push({ from: last, to: at, depth: d, marker: false });
      } else {
        if (at > last) segs.push({ from: last, to: at, depth: top(), marker: false });
        if (k[2] !== undefined) stack.push(Number(k[2]));
        else stack.pop();
      }
      segs.push({ from: at, to: at + k[0].length, depth: null, marker: true });
      last = at + k[0].length;
      from = { line: i, from: last };
    }
    reach = from;
    if (!segs.length && top() === null) return;
    if (last < line.length) segs.push({ from: last, to: line.length, depth: top(), marker: false });
    info.segs = segs;
  });
  return out;
}

/** The depths a note uses, in order. */
export function depthLevels(infos: readonly LineInfo[]): number[] {
  const s = new Set<number>();
  for (const i of infos) {
    if (i.depth !== null) s.add(i.depth);
    for (const g of i.segs) if (g.depth !== null) s.add(g.depth);
  }
  return [...s].sort((a, b) => a - b);
}

/** The depths to offer for a note whose tags use `levels`: those, and depth 1. Untagged text
 * shows at every depth (spec 3.6), so a note tagged only 2 and 3 still reads at depth 1, as its
 * untagged text alone. None for a note without tags. */
export function depthChoices(levels: readonly number[]): number[] {
  return levels.length ? [...new Set([1, ...levels])].sort((a, b) => a - b) : [];
}

/** A block's lines as they show at depth `max` (Infinity: all of it, tags removed): a line whose
 * text is all deeper is left out, and the tags and deeper text go from the others. "" when
 * nothing shows, or when the first line goes (a table without its header is not a table); null
 * when that is the text as written. Live preview draws tables from it. */
export function shownText(infos: readonly LineInfo[], lines: readonly string[], max: number): string | null {
  const words = (s: string) => /[^|\s]/.test(s);
  const out: string[] = [];
  let changed = false;
  for (let i = 0; i < lines.length; i++) {
    const info = infos[i];
    const line = lines[i];
    let kept = line;
    if (lineShows(info, line, max) === "none") kept = "";
    else if (info.segs.length) {
      const text = info.segs.filter((g) => !g.marker);
      kept = text.filter((g) => !(g.depth !== null && g.depth > max)).map((g) => line.slice(g.from, g.to)).join("");
      // A row left with only its pipes, when it had text, goes too.
      if (!words(kept) && words(text.map((g) => line.slice(g.from, g.to)).join(""))) kept = "";
    }
    if (kept === line) {
      out.push(line);
      continue;
    }
    changed = true;
    if (!kept) {
      if (i === 0) return "";
      continue;
    }
    out.push(kept);
  }
  return changed ? out.join("\n") : null;
}

/** Whether a line shows at depth `max`: "all", "none", or "part" (some runs hidden). */
export function lineShows(info: LineInfo, line: string, max: number): "all" | "none" | "part" {
  if (info.kind === "tag") return "none";
  if (info.depth !== null && info.depth > max) return "none";
  if (info.kind !== "text" || !info.segs.length) return "all";
  const text = info.segs.filter((g) => !g.marker && line.slice(g.from, g.to).trim());
  const hidden = text.filter((g) => g.depth !== null && g.depth > max);
  if (text.length && hidden.length === text.length) return "none";
  return "part";
}
