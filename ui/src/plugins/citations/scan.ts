// Citations in a note's text, as the core reads them (crates/ox-core/src/cite.rs): Pandoc's
// bracketed citations (`[@smith2020]`, `[see @smith2020, p. 12; -@doe2021]`), and wikilinks to
// literature notes (`[[@smith2020]]`, `[[@smith2020|alias]]`), which count as citations when
// the key is in the library. Frontmatter, code, maths and comments are skipped. No DOM, so unit
// tests can import it. Offsets are UTF-16, as CodeMirror's are.

import { crossrefKind } from "../../editor/pandoc";

export interface CiteKey {
  key: string;
  /** Where `@key` is (for a link, the link's target). */
  from: number;
  to: number;
}

export interface CiteGroup {
  kind: "pandoc" | "link";
  from: number;
  to: number;
  keys: CiteKey[];
  /** What the core renders: the bracket's text (`[see @a, p. 3]`); for a link, `[@key]`. */
  text: string;
  /** A link's text after `|`. */
  alias?: string;
  /** A link's target (`@smith2020`), for following it. */
  target?: string;
}

const KEY_CHAR = /[\p{L}\p{N}_]/u;
const KEY_PUNCT = ":.#$%&-+?<>~/";

/** A key at `s[i]` (after the `@`): its end, and the key. */
function keyAt(s: string, i: number): { end: number; key: string } | null {
  if (s[i] === "{") {
    const close = s.indexOf("}", i + 1);
    if (close < 0) return null;
    const key = s.slice(i + 1, close).trim();
    return key ? { end: close + 1, key } : null;
  }
  const chars = Array.from(s.slice(i));
  if (!chars.length || !KEY_CHAR.test(chars[0])) return null;
  let len = chars[0].length;
  let at = chars[0].length;
  for (let k = 1; k < chars.length; k++) {
    const c = chars[k];
    if (KEY_CHAR.test(c)) len = at + c.length;
    else if (KEY_PUNCT.includes(c)) {
      // Punctuation counts only inside a key: `@smith:2020`, not a sentence's full stop.
      if (!(k + 1 < chars.length && KEY_CHAR.test(chars[k + 1]))) break;
      len = at + c.length;
    } else break;
    at += c.length;
  }
  return { end: i + len, key: s.slice(i, i + len) };
}

/** The `@key` of one `;`-separated part of a citation (absolute offsets). */
function partKey(text: string, start: number, end: number): CiteKey | null {
  let search = start;
  for (;;) {
    const p = text.indexOf("@", search);
    if (p < 0 || p >= end) return null;
    const before = text.slice(start, p);
    const suppress = before.endsWith("-");
    const pre = suppress ? before.slice(0, -1) : before;
    const startsWord = before === "" || /\s$/.test(before) || (suppress && (pre === "" || /\s$/.test(pre)));
    if (startsWord) {
      const k = keyAt(text.slice(0, end), p + 1);
      if (k) return { key: k.key, from: p, to: k.end };
    }
    search = p + 1;
  }
}

/** The citation whose `[` is at `text[at]`, if that bracket holds one. */
export function groupAt(text: string, at: number): CiteGroup | null {
  if (text[at] !== "[" || text[at + 1] === "[") return null;
  if (at > 0 && "![\\".includes(text[at - 1])) return null;
  let close = -1;
  for (let j = at + 1; j < text.length; j++) {
    const c = text[j];
    if (c === "\\") {
      j++;
      continue;
    }
    if (c === "\n" || c === "[") return null;
    if (c === "]") {
      close = j;
      break;
    }
  }
  if (close < 0) return null;
  // `[@key](url)` and `[@key][ref]` are links; `[@key]: …` defines one.
  const next = text[close + 1];
  if (next === "(" || next === "[") return null;
  const lineStart = text.lastIndexOf("\n", at - 1) + 1;
  if (next === ":" && text.slice(lineStart, at).trim() === "") return null;
  const inner = text.slice(at + 1, close);
  if (!inner.includes("@")) return null;
  const keys: CiteKey[] = [];
  let partStart = at + 1;
  for (const part of inner.split(";")) {
    const k = partKey(text, partStart, partStart + part.length);
    if (!k) return null;
    partStart += part.length + 1;
    // `[@fig-growth]` is a cross-reference (editor/pandoc.ts), not a citation.
    if (!crossrefKind(k.key)) keys.push(k);
  }
  if (!keys.length) return null;
  return { kind: "pandoc", from: at, to: close + 1, keys, text: text.slice(at, close + 1) };
}

/** The key a literature note's name stands for, by the name pattern (`@{{citekey}}`). */
export function keyOfName(name: string, pattern = "@{{citekey}}"): string | null {
  const base = name.slice(name.lastIndexOf("/") + 1).replace(/\.md$/i, "");
  const at = pattern.indexOf("{{citekey}}");
  if (at < 0) return null;
  const pre = pattern.slice(0, at);
  const post = pattern.slice(at + "{{citekey}}".length);
  if (!base.startsWith(pre) || !base.endsWith(post) || base.length <= pre.length + post.length) return null;
  return base.slice(pre.length, base.length - post.length);
}

/** A wikilink `[[…]]` at `text[at]` to a literature note, as a citation group. */
function linkAt(text: string, at: number, end: number, pattern: string): { group: CiteGroup | null; to: number } | null {
  if (!text.startsWith("[[", at) || (at > 0 && text[at - 1] === "!")) return null;
  const close = text.indexOf("]]", at + 2);
  if (close < 0 || close > end) return null;
  const inner = text.slice(at + 2, close);
  if (inner.includes("[") || inner.includes("]")) return { group: null, to: at + 2 };
  const pipe = inner.search(/\\?\|/);
  const target = (pipe >= 0 ? inner.slice(0, pipe) : inner).trim();
  const alias = pipe >= 0 ? inner.slice(pipe + (inner[pipe] === "\\" ? 2 : 1)).trim() : undefined;
  const key = target.includes("#") ? null : keyOfName(target, pattern);
  const to = close + 2;
  if (!key) return { group: null, to };
  const tStart = at + 2 + inner.indexOf(target);
  return {
    group: { kind: "link", from: at, to, keys: [{ key, from: tStart, to: tStart + target.length }], text: `[@${key}]`, alias: alias || undefined, target },
    to,
  };
}

/** Every citation in a note's text, in order. */
export function scanCitations(text: string, pattern = "@{{citekey}}"): CiteGroup[] {
  const out: CiteGroup[] = [];
  let fence: { c: string; n: number } | null = null;
  let inMath = false;
  let inComment = false;
  let inFrontmatter = false;
  let pos = 0;
  let first = true;
  while (pos <= text.length) {
    const nl = text.indexOf("\n", pos);
    const lineEnd = nl < 0 ? text.length : nl;
    const start = pos;
    pos = lineEnd + 1;
    const body = text.slice(start, lineEnd).replace(/\r$/, "");
    if (first) {
      first = false;
      if (body.trimEnd() === "---") {
        inFrontmatter = true;
        if (nl < 0) break;
        continue;
      }
    }
    if (inFrontmatter) {
      if (body.trimEnd() === "---" || body.trimEnd() === "...") inFrontmatter = false;
    } else {
      const t = body.trimStart();
      if (fence) {
        const run = t.length - t.replace(new RegExp(`^\\${fence.c}+`), "").length;
        if (run >= fence.n && t.slice(run).trim() === "") fence = null;
      } else if (inMath) {
        if (body.includes("$$")) inMath = false;
      } else {
        let skip = false;
        if (!inComment && body.length - t.length <= 3) {
          const m = /^(`{3,}|~{3,})/.exec(t);
          if (m) {
            fence = { c: m[1][0], n: m[1].length };
            skip = true;
          } else if (t.startsWith("$$")) {
            if (!t.slice(2).includes("$$")) inMath = true;
            skip = true;
          }
        }
        if (!skip) inComment = scanLine(text, start, start + body.length, inComment, pattern, out);
      }
    }
    if (nl < 0) break;
  }
  return out;
}

function scanLine(text: string, from: number, to: number, inComment: boolean, pattern: string, out: CiteGroup[]): boolean {
  let i = from;
  while (i < to) {
    if (inComment) {
      const p = text.indexOf("%%", i);
      if (p < 0 || p >= to) return true;
      inComment = false;
      i = p + 2;
      continue;
    }
    const c = text[i];
    if (c === "\\") i += 2;
    else if (c === "`") {
      let n = 0;
      while (text[i + n] === "`") n++;
      const fence = "`".repeat(n);
      let j = i + n;
      let end = i + n;
      for (;;) {
        const at = text.indexOf(fence, j);
        if (at < 0 || at >= to) break;
        let run = 0;
        while (text[at + run] === "`") run++;
        if (run === n) {
          end = at + n;
          break;
        }
        j = at + run;
      }
      i = end;
    } else if (c === "$") {
      const open = text[i + 1] === "$" ? 2 : 1;
      const close = text.indexOf("$".repeat(open), i + open);
      if (close > i + open && close < to && !/\s/.test(text[i + open])) i = close + open;
      else i += open;
    } else if (c === "%" && text[i + 1] === "%") {
      i += 2;
      inComment = true;
    } else if (c === "[" && text[i + 1] === "[") {
      const l = linkAt(text, i, to, pattern);
      if (l?.group) out.push(l.group);
      i = l ? l.to : i + 2;
    } else if (c === "[") {
      const g = groupAt(text.slice(0, to), i);
      if (g) {
        out.push(g);
        i = g.to;
      } else i++;
    } else i++;
  }
  return inComment;
}

/** The citation at a position (in its range, ends included). */
export function groupAtPos(groups: CiteGroup[], pos: number): CiteGroup | null {
  return groups.find((g) => pos >= g.from && pos <= g.to) ?? null;
}
