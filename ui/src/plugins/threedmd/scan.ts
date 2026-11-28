// 3DMD (depth-tagged Markdown, spec v0.1) in the editor: what depth each line of a note is at,
// by the same rules as the core's renderer (crates/ox-core/src/depth.rs). A block tag line
// (`{d2}`, `{depth=2}`) gives the block after it its depth, up to a blank line; a span
// (`{sd2}` … `{e}` on lines of their own) gives every block in it its depth, and a block tag
// inside overrides it; inline, the text before `{d3}` has depth 3 and `{sd3}`…`{e}` gives what
// is between depth 3. Fenced code is not looked into. Pure, for unit tests.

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

/** Each line's depth and inline runs. */
export function scanDepth(lines: readonly string[]): LineInfo[] {
  const out: LineInfo[] = [];
  let pending: number | null = null;
  let pendingUsed = false;
  let span: number | null = null;
  let fence: string | null = null;
  const stack: number[] = [];
  for (const line of lines) {
    const t = line.trim();
    if (fence) {
      out.push({ kind: "code", depth: pending ?? span, segs: [] });
      if (t.startsWith(fence) && [...t].every((c) => c === fence![0])) fence = null;
      continue;
    }
    const f = FENCE.exec(t);
    if (f) {
      fence = f[1];
      if (pending !== null) pendingUsed = true;
      out.push({ kind: "code", depth: pending ?? span, segs: [] });
      continue;
    }
    if (t === "") {
      if (pendingUsed) {
        pending = null;
        pendingUsed = false;
      }
      out.push({ kind: "blank", depth: null, segs: [] });
      continue;
    }
    const ss = SPAN_START.exec(t);
    if (ss) {
      span = Number(ss[1]);
      out.push({ kind: "tag", depth: null, segs: [] });
      continue;
    }
    // `{e}` on its own line closes the block span, or else the innermost inline span.
    if (SPAN_END.test(t) && span !== null) {
      span = null;
      out.push({ kind: "tag", depth: null, segs: [] });
      continue;
    }
    const bt = BLOCK_TAG.exec(t);
    if (bt) {
      pending = Number(bt[1]);
      pendingUsed = false;
      out.push({ kind: "tag", depth: null, segs: [] });
      continue;
    }
    if (pending !== null) pendingUsed = true;
    out.push({ kind: "text", depth: pending ?? span, segs: inline(line, stack) });
  }
  return out;
}

/** A line's inline tags and the runs between them; `stack` holds the inline spans open. */
function inline(line: string, stack: number[]): Seg[] {
  const segs: Seg[] = [];
  const top = () => (stack.length ? stack[stack.length - 1] : null);
  let last = 0;
  for (const m of line.matchAll(MARKER)) {
    const at = m.index!;
    if (m[1] !== undefined) {
      if (at > last) segs.push({ from: last, to: at, depth: Number(m[1]), marker: false });
    } else {
      if (at > last) segs.push({ from: last, to: at, depth: top(), marker: false });
      if (m[2] !== undefined) stack.push(Number(m[2]));
      else stack.pop();
    }
    segs.push({ from: at, to: at + m[0].length, depth: null, marker: true });
    last = at + m[0].length;
  }
  if (!segs.length && top() === null) return [];
  if (last < line.length) segs.push({ from: last, to: line.length, depth: top(), marker: false });
  return segs;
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
