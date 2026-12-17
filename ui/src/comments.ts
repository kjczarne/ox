// Comments (proposal 10), as the editor reads them: a comment is a footnote labelled c1, c2…
//
//   Periods ranged from ==1.0–5.7 d==[^c1], with false-alarm probabilities below 0.005.
//
//   [^c1]: **Chris Czarnecki**, 2026-12-06 14:03: The table says 5.4 d at most.
//       - **Ana Nowak**, 2026-12-07 09:12: Fixed in the table; 5.7 is right.
//
// The anchor is the highlight just before the reference (Ox's), or the one it sits inside (one
// there before, `==text[^c1]==`, which resolving leaves). HTML notes use <mark> and
// <a class="comment-ref" href="#c1">, with the threads in a <section class="comments">.
//
// This reads; the core writes (`comments.edit`, crates/ox-core/src/comments.rs), and both read
// crates/ox-core/testdata/comments/cases.json in their tests. No DOM here.

import { isMarkdownPath } from "./notekind";

export interface Remark {
  author: string;
  /** `YYYY-MM-DD HH:MM`, as written. */
  time: string;
  text: string;
}

export interface Thread {
  id: string;
  /** The text it is on (its highlight), if any. */
  anchor: string | null;
  /** The highlight was there before the comment: resolving leaves it. */
  kept: boolean;
  /** The reference's line (from 0); null when the reference is gone. */
  line: number | null;
  /** Where the reference starts (an offset in the text). */
  at: number | null;
  /** The line the definition starts on. */
  def_line: number;
  comment: Remark;
  replies: Remark[];
  /** A thread on code (a notebook's code cell, a paired note's code block): the key of the cell
   * whose metadata keeps it. Absent for a footnote. */
  cell?: string | null;
}

/** A thread as the vault-wide list (`comments.all`) gives it. */
export interface ListedThread extends Thread {
  path: string;
}

export type CommentKind = "md" | "html";

/** A reference in the text, and the highlight it is on. */
export interface CommentRef {
  id: string;
  from: number;
  to: number;
  /** The highlight: from its opening mark to the end of its closing one. */
  mark: { from: number; to: number; textFrom: number; textTo: number; kept: boolean } | null;
}

/** A thread's definition: from its line's start to the end of its last line (without the
 * newline after it). */
export interface CommentDef {
  id: string;
  from: number;
  to: number;
  line: number;
}

export interface ParsedComments {
  refs: CommentRef[];
  defs: CommentDef[];
  threads: Thread[];
}

export function commentKind(path: string | null | undefined): CommentKind | null {
  if (!path) return null;
  const p = path.toLowerCase();
  if (isMarkdownPath(p) || p.endsWith(".ipynb")) return "md";
  if (p.endsWith(".html") || p.endsWith(".htm")) return "html";
  return null;
}

const DEF = /^\[\^(c\d+)\]:[ \t]?/;
const HEAD = /^\*\*([^*\n]+)\*\*,[ \t]*(\d{4}-\d\d-\d\d(?:[ T]\d\d:\d\d)?):[ \t]?/;
const REPLY = /^([ \t]+)[-*+][ \t]+/;
const FENCE = /^\s{0,3}(`{3,}|~{3,})/;

interface Line {
  from: number;
  /** The end of its text (before a \r\n or \n). */
  to: number;
  /** The start of the next line. */
  next: number;
  text: string;
}

function linesOf(text: string): Line[] {
  const out: Line[] = [];
  let at = 0;
  while (at < text.length) {
    const nl = text.indexOf("\n", at);
    const end = nl < 0 ? text.length : nl;
    const next = nl < 0 ? text.length : nl + 1;
    const to = end > at && text[end - 1] === "\r" ? end - 1 : end;
    out.push({ from: at, to, next, text: text.slice(at, to) });
    at = next;
  }
  return out;
}

const blank = (s: string) => s.trim() === "";
const indented = (s: string) => s.startsWith(" ") || s.startsWith("\t");

/** Where inline code runs in a line. */
function codeSpans(line: string): [number, number][] {
  const out: [number, number][] = [];
  let i = 0;
  while (i < line.length) {
    if (line[i] !== "`") {
      i++;
      continue;
    }
    let n = 0;
    while (line[i + n] === "`") n++;
    let j = i + n;
    let closed = -1;
    while (j < line.length) {
      if (line[j] === "`") {
        let m = 0;
        while (line[j + m] === "`") m++;
        if (m === n) {
          closed = j + m;
          break;
        }
        j += m;
      } else j++;
    }
    if (closed >= 0) {
      out.push([i, closed]);
      i = closed;
    } else i += n;
  }
  return out;
}

function head(s: string): { remark: Remark; len: number } {
  const m = HEAD.exec(s);
  if (!m) return { remark: { author: "", time: "", text: "" }, len: 0 };
  return { remark: { author: m[1].trim(), time: m[2].replace("T", " "), text: "" }, len: m[0].length };
}

const okInner = (s: string) => s !== "" && !/^\s/.test(s) && !/\s$/.test(s) && !s.includes("==");

/** The highlight a reference at `start..end` of a line is on (offsets within the line). */
function markOf(line: string, start: number, end: number): { open: number; close: number; kept: boolean; text: string } | null {
  if (line.slice(0, start).endsWith("==") && !line.slice(0, start - 2).endsWith("=")) {
    const close = start - 2;
    const open = close >= 2 ? line.lastIndexOf("==", close - 2) : -1;
    if (open >= 0) {
      const inner = line.slice(open + 2, close);
      if (okInner(inner)) return { open, close: start, kept: false, text: inner };
    }
  }
  if (line.startsWith("==", end)) {
    const open = start >= 2 ? line.lastIndexOf("==", start - 2) : -1;
    if (open >= 0) {
      const inner = line.slice(open + 2, start);
      if (okInner(inner)) return { open, close: end + 2, kept: true, text: inner };
    }
  }
  return null;
}

interface RawDef {
  id: string;
  from: number;
  to: number;
  line: number;
  remarks: Remark[];
}

function readDef(lines: Line[], i: number, id: string, label: number): { next: number; def: RawDef } {
  const first = lines[i].text.slice(label);
  const h = head(first);
  const remarks: Remark[] = [h.remark];
  const texts = [first.slice(h.len)];
  let j = i + 1;
  let last = i;
  while (j < lines.length) {
    const line = lines[j].text;
    if (blank(line)) {
      let k = j + 1;
      while (k < lines.length && blank(lines[k].text)) k++;
      if (k < lines.length && indented(lines[k].text)) {
        j = k;
        continue;
      }
      break;
    }
    if (!indented(line)) break;
    const r = REPLY.exec(line);
    if (r) {
      const rest = line.slice(r[0].length);
      const hr = head(rest);
      if (hr.remark.author) {
        remarks.push(hr.remark);
        texts.push(rest.slice(hr.len));
        last = j++;
        continue;
      }
    }
    texts[texts.length - 1] += "\n" + line.trim();
    last = j++;
  }
  remarks.forEach((r, k) => (r.text = texts[k].trim()));
  return { next: last + 1, def: { id, from: lines[i].from, to: lines[last].to, line: i, remarks } };
}

function parseMarkdown(text: string): { refs: CommentRef[]; defs: RawDef[] } {
  const lines = linesOf(text);
  const refs: CommentRef[] = [];
  const defs: RawDef[] = [];
  let i = 0;
  let fence: string | null = null;
  if (lines.length && lines[0].text.trimEnd() === "---") {
    i = 1;
    while (i < lines.length) {
      const l = lines[i++].text.trimEnd();
      if (l === "---" || l === "...") break;
    }
  }
  for (; i < lines.length; ) {
    const { text: line, from } = lines[i];
    if (fence) {
      const c = FENCE.exec(line);
      if (c && c[1][0] === fence[0] && c[1].length >= fence.length && line.trimStart().slice(c[1].length).trim() === "") fence = null;
      i++;
      continue;
    }
    const f = FENCE.exec(line);
    if (f) {
      fence = f[1];
      i++;
      continue;
    }
    const d = DEF.exec(line);
    if (d) {
      const r = readDef(lines, i, d[1], d[0].length);
      defs.push(r.def);
      i = r.next;
      continue;
    }
    const code = codeSpans(line);
    for (const m of line.matchAll(/\[\^(c\d+)\]/g)) {
      const s = m.index!;
      if (code.some(([a, b]) => s >= a && s < b)) continue;
      const e = s + m[0].length;
      const mk = markOf(line, s, e);
      refs.push({
        id: m[1],
        from: from + s,
        to: from + e,
        mark: mk
          ? {
              from: from + mk.open,
              to: from + mk.close,
              textFrom: from + mk.open + 2,
              textTo: from + mk.open + 2 + mk.text.length,
              kept: mk.kept,
            }
          : null,
      });
    }
    i++;
  }
  return { refs, defs };
}

const HTML_REF = /<a\s+class="comment-ref"\s+href="#(c\d+)"[^>]*>.*?<\/a>/g;
const HTML_DEF = /^\s*<div\s+class="comment"\s+id="(c\d+)"\s*>\s*$/;
const HTML_REMARK = /^\s*<p(?:\s+class="(reply)")?>\s*<strong>(.*?)<\/strong>,\s*(\d{4}-\d\d-\d\d(?: \d\d:\d\d)?):\s?(.*)<\/p>\s*$/;

export function unescapeHtml(s: string): string {
  return s
    .replace(/<br>/g, "\n")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, "&");
}

function parseHtml(text: string): { refs: CommentRef[]; defs: RawDef[] } {
  const lines = linesOf(text);
  const refs: CommentRef[] = [];
  const defs: RawDef[] = [];
  for (let i = 0; i < lines.length; i++) {
    const { text: line, from } = lines[i];
    const d = HTML_DEF.exec(line);
    if (d) {
      const remarks: Remark[] = [];
      let j = i + 1;
      while (j < lines.length && lines[j].text.trim() !== "</div>") {
        const m = HTML_REMARK.exec(lines[j].text);
        if (m) remarks.push({ author: unescapeHtml(m[2]), time: m[3], text: unescapeHtml(m[4]).trim() });
        j++;
      }
      const end = Math.min(j, lines.length - 1);
      if (remarks.length) defs.push({ id: d[1], from, to: lines[end].to, line: i, remarks });
      i = end;
      continue;
    }
    for (const m of line.matchAll(HTML_REF)) {
      const s = m.index!;
      const e = s + m[0].length;
      const before = line.slice(0, s);
      let mark: CommentRef["mark"] = null;
      if (before.endsWith("</mark>")) {
        const b = before.slice(0, -7);
        const o = b.lastIndexOf("<mark>");
        if (o >= 0) mark = { from: from + o, to: from + s, textFrom: from + o + 6, textTo: from + b.length, kept: false };
      } else if (line.startsWith("</mark>", e)) {
        const o = before.lastIndexOf("<mark>");
        if (o >= 0) mark = { from: from + o, to: from + e + 7, textFrom: from + o + 6, textTo: from + s, kept: true };
      }
      refs.push({ id: m[1], from: from + s, to: from + e, mark });
    }
  }
  return { refs, defs };
}

const lineAt = (text: string, pos: number) => {
  let n = 0;
  for (let i = text.indexOf("\n"); i >= 0 && i < pos; i = text.indexOf("\n", i + 1)) n++;
  return n;
};

const cache = new Map<string, ParsedComments>();

/** The comments in a text: references, definitions, and threads in the order their references
 * come (those whose reference is gone after them). Cached for the last few texts. */
export function parseComments(text: string, kind: CommentKind = "md"): ParsedComments {
  const key = kind + text;
  const hit = cache.get(key);
  if (hit) return hit;
  const quick = kind === "md" ? text.includes("[^c") : text.includes('class="comment');
  const { refs, defs } = quick ? (kind === "md" ? parseMarkdown(text) : parseHtml(text)) : { refs: [], defs: [] };
  const threads: Thread[] = [];
  const placed = new Set<string>();
  const thread = (d: RawDef, r: CommentRef | null): Thread => ({
    id: d.id,
    anchor: r?.mark ? (kind === "html" ? unescapeHtml(text.slice(r.mark.textFrom, r.mark.textTo).replace(/<[^>]*>/g, "")) : text.slice(r.mark.textFrom, r.mark.textTo)) : null,
    kept: !!r?.mark?.kept,
    line: r ? lineAt(text, r.from) : null,
    at: r ? r.from : null,
    def_line: d.line,
    comment: d.remarks[0] ?? { author: "", time: "", text: "" },
    replies: d.remarks.slice(1),
  });
  for (const r of refs) {
    if (placed.has(r.id)) continue;
    const d = defs.find((x) => x.id === r.id);
    if (!d) continue;
    placed.add(r.id);
    threads.push(thread(d, r));
  }
  for (const d of defs) {
    if (placed.has(d.id)) continue;
    placed.add(d.id);
    threads.push(thread(d, null));
  }
  const parsed: ParsedComments = { refs, defs: defs.map(({ id, from, to, line }) => ({ id, from, to, line })), threads };
  if (cache.size > 8) cache.delete(cache.keys().next().value!);
  cache.set(key, parsed);
  return parsed;
}

const byDoc = new WeakMap<object, Partial<Record<CommentKind, ParsedComments>>>();

/** The comments in an editor's document (a CodeMirror `Text`), read once per version of it. */
export function parseDoc(doc: { toString(): string }, kind: CommentKind = "md"): ParsedComments {
  let m = byDoc.get(doc);
  if (!m) byDoc.set(doc, (m = {}));
  return (m[kind] ??= parseComments(doc.toString(), kind));
}

/** Ordinary footnotes' definitions (`[^1]: text`), for their text on hover. */
export function footnoteDefs(text: string): Map<string, string> {
  const out = new Map<string, string>();
  if (!text.includes("[^")) return out;
  const lines = linesOf(text);
  for (let i = 0; i < lines.length; i++) {
    const m = /^\[\^([^\]\s]+)\]:[ \t]?(.*)$/.exec(lines[i].text);
    if (!m || /^c\d+$/.test(m[1])) continue;
    let t = m[2];
    while (i + 1 < lines.length && indented(lines[i + 1].text) && !blank(lines[i + 1].text)) t += "\n" + lines[++i].text.trim();
    out.set(m[1], t.trim());
  }
  return out;
}

/** The thread whose reference or definition is at `pos`, or the nearest reference on its line. */
export function threadAt(p: ParsedComments, text: string, pos: number): Thread | null {
  const inDef = p.defs.find((d) => pos >= d.from && pos <= d.to);
  if (inDef) return p.threads.find((t) => t.id === inDef.id) ?? null;
  const onRef = p.refs.find((r) => pos >= (r.mark?.from ?? r.from) && pos <= Math.max(r.to, r.mark?.to ?? 0));
  if (onRef) return p.threads.find((t) => t.id === onRef.id) ?? null;
  const ls = text.lastIndexOf("\n", pos - 1) + 1;
  const le = text.indexOf("\n", pos);
  const end = le < 0 ? text.length : le;
  const near = p.refs.filter((r) => r.from >= ls && r.from <= end).sort((a, b) => Math.abs(a.from - pos) - Math.abs(b.from - pos))[0];
  return near ? (p.threads.find((t) => t.id === near.id) ?? null) : null;
}

/** The reference after (dir 1) or before (dir -1) `pos`, going round. */
export function stepRef(p: ParsedComments, pos: number, dir: 1 | -1): CommentRef | null {
  const refs = p.refs.filter((r) => p.threads.some((t) => t.id === r.id));
  if (!refs.length) return null;
  if (dir > 0) return refs.find((r) => r.from > pos) ?? refs[0];
  return [...refs].reverse().find((r) => r.to < pos) ?? refs[refs.length - 1];
}

/** A thread in a line of text, for lists and hovers. */
export function threadSummary(t: Thread): string {
  const who = t.comment.author || "Someone";
  const more = t.replies.length ? ` (+${t.replies.length} repl${t.replies.length === 1 ? "y" : "ies"})` : "";
  return `${who}: ${t.comment.text.replace(/\s+/g, " ")}${more}`;
}

/** The latest time in a thread, for "newest first". */
export function latest(t: Thread): string {
  return [t.comment.time, ...t.replies.map((r) => r.time)].sort().pop() ?? "";
}
