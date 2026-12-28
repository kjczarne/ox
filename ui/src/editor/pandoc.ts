// Pandoc's and Quarto's Markdown syntax, as Ox reads it: the editor's copy of the core's
// `pandoc.rs` and of the labels `parse.rs` finds (P13, memory/proposals/P13-quarto.md). Code-fence
// languages in braces, attribute blocks, fenced divs, cross-reference labels and shortcodes.
// DOM-free, so the unit tests cover it.

/** The language of a fence's info string: `python` for `python`, `{python}`,
 * `{python echo=false}`, `{.python}` and `{r, echo=FALSE}`. */
export function fenceLang(info: string): string {
  let s = info.trim();
  if (s.startsWith("{")) s = s.slice(1).trimStart().replace(/^\.+/, "");
  const m = /[\s},{]/.exec(s);
  return m ? s.slice(0, m.index) : s;
}

/** Whether a fence's info is in braces (a Quarto cell): ```` ```{python} ````. */
export function fenceBraced(info: string): boolean {
  return info.trimStart().startsWith("{");
}

/** A Quarto cell option line: `#| echo: false`, `%%| label: x`, `//| …`. */
export function isCellOption(line: string): boolean {
  return /^\s*(#|%%|\/\/|--)\|/.test(line);
}

export interface Attrs {
  id: string | null;
  classes: string[];
  kv: [string, string][];
}

export function attrGet(a: Attrs, key: string): string | undefined {
  return a.kv.find(([k]) => k === key)?.[1];
}

const IDENT = /^[\p{L}\p{N}\-_:.]+$/u;

/** What is between `{` and `}`, as attributes (`#id`, `.class`, `key=value`, `key="two
 * words"`, `-` for `.unnumbered`); null unless every word is one, so `{d2}` (a 3DMD depth tag)
 * and braces in prose are not attributes. */
export function parseAttrs(inner: string): Attrs | null {
  const a: Attrs = { id: null, classes: [], kv: [] };
  let rest = inner.trim();
  if (!rest) return null;
  const word = (r: string) => {
    const n = r.search(/\s/);
    return n < 0 ? r : r.slice(0, n);
  };
  while (rest) {
    if (rest.startsWith("#")) {
      const id = word(rest.slice(1));
      if (!id || !IDENT.test(id) || a.id !== null) return null;
      a.id = id;
      rest = rest.slice(1 + id.length);
    } else if (rest.startsWith(".")) {
      const c = word(rest.slice(1));
      if (!c || !IDENT.test(c)) return null;
      a.classes.push(c);
      rest = rest.slice(1 + c.length);
    } else if (rest === "-" || rest.startsWith("- ")) {
      a.classes.push("unnumbered");
      rest = rest.slice(1);
    } else {
      const eq = rest.indexOf("=");
      if (eq <= 0) return null;
      const key = rest.slice(0, eq);
      if (!/^[\p{L}_]/u.test(key) || !IDENT.test(key)) return null;
      const v = rest.slice(eq + 1);
      let value = "";
      let len = 0;
      if (v[0] === '"' || v[0] === "'") {
        const q = v[0];
        let esc = false;
        let end = -1;
        for (let i = 1; i < v.length; i++) {
          const c = v[i];
          if (esc) {
            value += c;
            esc = false;
          } else if (c === "\\") esc = true;
          else if (c === q) {
            end = i + 1;
            break;
          } else value += c;
        }
        if (end < 0) return null;
        len = end;
      } else {
        value = word(v);
        len = value.length;
      }
      a.kv.push([key, value]);
      rest = v.slice(len);
    }
    if (rest && !/^\s/.test(rest)) return null;
    rest = rest.trimStart();
  }
  return a;
}

/** An attribute block at the end of `text`: where it starts (with the spaces before it). */
export function trailingAttrs(text: string): { at: number; attrs: Attrs } | null {
  const t = text.trimEnd();
  if (!t.endsWith("}")) return null;
  const open = t.lastIndexOf("{");
  if (open < 0) return null;
  const attrs = parseAttrs(t.slice(open + 1, -1));
  if (!attrs) return null;
  return { at: t.slice(0, open).trimEnd().length, attrs };
}

/** A heading's text without its attributes: `Results` for `Results {#sec-results}`. */
export function stripAttrs(text: string): string {
  const t = trailingAttrs(text);
  return t ? text.slice(0, t.at) : text;
}

export interface DivFence {
  colons: number;
  /** The opening fence's attributes (one word is a class); null for a closing fence. */
  attrs: Attrs | null;
}

/** A fenced div's fence: `::: {.callout-note}` or `::: warning` opens one, `:::` closes one. */
export function divFence(line: string): DivFence | null {
  const indent = line.length - line.replace(/^ +/, "").length;
  if (indent > 3) return null;
  const s = line.slice(indent);
  const colons = /^:*/.exec(s)![0].length;
  if (colons < 3) return null;
  let rest = s.slice(colons).trim();
  if (!rest) return { colons, attrs: null };
  rest = rest.replace(/:+$/, "").trimEnd();
  let attrs: Attrs | null;
  if (rest.startsWith("{")) {
    if (!rest.endsWith("}")) return null;
    const inner = rest.slice(1, -1);
    // `::: {}` is an empty attribute set, as in Pandoc: a plain div.
    attrs = inner.trim() ? parseAttrs(inner) : { id: null, classes: [], kv: [] };
  } else if (rest && IDENT.test(rest)) attrs = { id: null, classes: [rest], kv: [] };
  else return null;
  return attrs ? { colons, attrs } : null;
}

/** The callout type of a div: `note` for `{.callout-note}`. */
export function calloutKind(a: Attrs): string | null {
  for (const c of a.classes) if (c.startsWith("callout-") && c.length > 8) return c.slice(8);
  return null;
}

export const CROSSREF_PREFIXES = ["fig", "tbl", "sec", "eq", "lst", "thm", "lem", "cor", "prp", "cnj", "def", "exm", "exr", "sol", "rem", "alg"];

const KIND_WORD: Record<string, string> = {
  fig: "Figure",
  tbl: "Table",
  sec: "Section",
  eq: "Equation",
  lst: "Listing",
  thm: "Theorem",
  lem: "Lemma",
  cor: "Corollary",
  prp: "Proposition",
  cnj: "Conjecture",
  def: "Definition",
  exm: "Example",
  exr: "Exercise",
  sol: "Solution",
  rem: "Remark",
  alg: "Algorithm",
};

/** The kind of a cross-reference label (`fig` for `fig-growth`), or null. */
export function crossrefKind(id: string): string | null {
  const dash = id.indexOf("-");
  if (dash < 0 || dash === id.length - 1) return null;
  const p = id.slice(0, dash);
  return CROSSREF_PREFIXES.includes(p) ? p : null;
}

export function kindWord(kind: string): string {
  return KIND_WORD[kind] ?? "";
}

export interface Label {
  id: string;
  kind: string;
  /** Its number among the note's labels of its kind, from 1. */
  number: number;
  caption: string | null;
  /** Zero-based line. */
  line: number;
}

/** How a reference reads: `Figure 2`, or a section's heading. */
export function referenceText(l: Label): string {
  if (l.kind === "sec") return l.caption ?? `Section ${l.number}`;
  return `${kindWord(l.kind)} ${l.number}`;
}

const IMAGE_ATTRS = /!\[([^\]]*)\]\([^)]*\)\{([^}]*)\}/g;

/** The cross-reference labels of a note, numbered, as the core's `parse_markdown` finds them:
 * headings, images, divs, table captions, `$$` equations and `#| label:` in code cells. */
export function labelsOf(text: string): Label[] {
  const out: Label[] = [];
  const add = (id: string | null | undefined, caption: string | null, line: number): number => {
    const kind = id ? crossrefKind(id) : null;
    if (!id || !kind) return -1;
    out.push({ id, kind, number: 0, caption: caption || null, line });
    return out.length - 1;
  };
  const lines = text.split("\n");
  let fence: { c: string; n: number; line: number; braced: boolean; label?: string; caption?: string } | null = null;
  let math = false;
  let front = lines[0]?.trimEnd() === "---";
  const divs: ({ i: number; fixed: boolean } | null)[] = [];
  for (let n = 0; n < lines.length; n++) {
    const line = lines[n].replace(/\r$/, "");
    if (front) {
      if (n > 0 && /^(---|\.\.\.)\s*$/.test(line)) front = false;
      continue;
    }
    const t = line.trimStart();
    if (fence) {
      const run = /^(`+|~+)\s*$/.exec(t);
      if (run && run[1][0] === fence.c && run[1].length >= fence.n) {
        if (fence.label) add(fence.label, fence.caption ?? null, fence.line);
        fence = null;
      } else if (fence.braced) {
        const m = /^#\|\s*([\w-]+)\s*:\s*(.*)$/.exec(t);
        if (m) {
          const v = m[2].trim().replace(/^["']|["']$/g, "");
          if (m[1] === "label") fence.label = v;
          else if (["fig-cap", "tbl-cap", "lst-cap"].includes(m[1])) fence.caption = v;
        }
      }
      continue;
    }
    if (math) {
      const p = line.indexOf("$$");
      if (p >= 0) {
        math = false;
        const a = trailingAttrs(line.slice(p + 2).trimStart());
        if (a && a.at === 0) add(a.attrs.id, null, n);
      }
      continue;
    }
    if (line.length - t.length <= 3) {
      const f = /^(`{3,}|~{3,})(.*)$/.exec(t);
      if (f && !(f[1][0] === "`" && f[2].includes("`"))) {
        fence = { c: f[1][0], n: f[1].length, line: n, braced: fenceBraced(f[2]) };
        continue;
      }
    }
    const q = t.replace(/^(>\s?)+/, "");
    if (q.startsWith("$$")) {
      const rest = q.slice(2);
      const p = rest.indexOf("$$");
      if (p < 0) math = true;
      else {
        const a = trailingAttrs(rest.slice(p + 2).trimStart());
        if (a && a.at === 0) add(a.attrs.id, null, n);
      }
      continue;
    }
    const d = divFence(line);
    if (d) {
      if (d.attrs) {
        const cap = attrGet(d.attrs, "fig-cap") ?? attrGet(d.attrs, "tbl-cap") ?? null;
        const i = add(d.attrs.id, cap, n);
        divs.push(i >= 0 ? { i, fixed: cap !== null } : null);
      } else divs.pop();
      continue;
    }
    const h = /^ {0,3}(#{1,6})\s+(.*?)(\s+#+)?\s*$/.exec(line);
    if (h) {
      const a = trailingAttrs(h[2]);
      if (a) add(a.attrs.id, h[2].slice(0, a.at).trim(), n);
      continue;
    }
    for (const m of line.matchAll(IMAGE_ATTRS)) add(parseAttrs(m[2])?.id, m[1], n);
    const cap = /^(?:Table:|:)( .*)$/.exec(t);
    if (cap) {
      const a = trailingAttrs(cap[1]);
      if (a) add(a.attrs.id, cap[1].slice(0, a.at).trim(), n);
    }
    // The last paragraph of a figure's div is its caption.
    const top = divs[divs.length - 1];
    if (top && !top.fixed && t && !t.startsWith("![") && !t.startsWith("|") && !t.startsWith("<")) out[top.i].caption = t.trim();
  }
  const counts = new Map<string, number>();
  for (const l of out) {
    const k = (counts.get(l.kind) ?? 0) + 1;
    counts.set(l.kind, k);
    l.number = k;
  }
  return out;
}

export interface Shortcode {
  name: string;
  /** Arguments in order, unquoted; `key=value` ones are in `kv` instead. */
  args: string[];
  kv: [string, string][];
  /** Range of the whole shortcode in the text scanned. */
  from: number;
  to: number;
  /** Range of the first argument (inside its quotes). */
  argFrom: number;
  argTo: number;
}

const SHORTCODE = /\{\{<\s*([A-Za-z][\w-]*)((?:[^>]|>[^}])*?)\s*>\}\}/g;

/** The shortcodes in `text`; an escaped one, `{{{< … >}}}`, is left as text. */
export function shortcodes(text: string): Shortcode[] {
  const out: Shortcode[] = [];
  for (const m of text.matchAll(SHORTCODE)) {
    const from = m.index!;
    if (from > 0 && text[from - 1] === "{") continue;
    const s = m[2];
    const base = from + m[0].indexOf(s, 3 + m[1].length);
    const args: string[] = [];
    const kv: [string, string][] = [];
    let first: [number, number] | null = null;
    let i = 0;
    while (i < s.length) {
      if (/\s/.test(s[i])) {
        i++;
        continue;
      }
      const start = i;
      let w: string;
      let inner: [number, number];
      const quoted = s[i] === '"' || s[i] === "'";
      if (quoted) {
        const q = s[i];
        const end = s.indexOf(q, i + 1);
        const e = end < 0 ? s.length : end;
        w = s.slice(start + 1, e);
        inner = [start + 1, e];
        i = Math.min(e + 1, s.length);
      } else {
        while (i < s.length && !/\s/.test(s[i])) i++;
        w = s.slice(start, i);
        inner = [start, i];
      }
      const eq = w.indexOf("=");
      if (!quoted && eq > 0) kv.push([w.slice(0, eq), w.slice(eq + 1).replace(/^["']|["']$/g, "")]);
      else {
        first ??= inner;
        args.push(w);
      }
    }
    const [a, b] = first ? [base + first[0], base + first[1]] : [base, base];
    out.push({ name: m[1], args, kv, from, to: from + m[0].length, argFrom: a, argTo: b });
  }
  return out;
}

/** A shortcode's path, as the core's `links::resolve_include` reads it: relative to the note,
 * or with a leading `/` to the Quarto project (`root`, "" for the vault). */
export function includePath(target: string, notePath: string, root: string | null): string | null {
  const dir = target.startsWith("/") ? (root ?? "") : notePath.includes("/") ? notePath.slice(0, notePath.lastIndexOf("/")) : "";
  const parts = dir ? dir.split("/") : [];
  for (const seg of target.replace(/^\//, "").split("/")) {
    if (seg === "" || seg === ".") continue;
    if (seg === "..") {
      if (!parts.length) return null;
      parts.pop();
    } else parts.push(seg);
  }
  return parts.join("/");
}

/** The Quarto project a note is in: the nearest folder above it with `_quarto.yml`. */
export function projectRoot(notePath: string, exists: (path: string) => boolean): string | null {
  let dir = notePath.includes("/") ? notePath.slice(0, notePath.lastIndexOf("/")) : "";
  for (;;) {
    if (exists(dir ? `${dir}/_quarto.yml` : "_quarto.yml")) return dir;
    if (!dir) return null;
    dir = dir.includes("/") ? dir.slice(0, dir.lastIndexOf("/")) : "";
  }
}

function unquote(v: string): string {
  const t = v.trim();
  if (/^\[.*\]$/.test(t))
    return t
      .slice(1, -1)
      .split(",")
      .map((x) => unquote(x))
      .filter(Boolean)
      .join(", ");
  return t.replace(/^"(.*)"$/, "$1").replace(/^'(.*)'$/, "$1");
}

/** A frontmatter value by its dotted key (`author.name`), as text, for `{{< meta >}}`. Lists
 * are joined with commas; anything more involved is left out (null). */
export function frontmatterValue(text: string, key: string): string | null {
  const m = /^---\r?\n([\s\S]*?)\r?\n(?:---|\.\.\.)[ \t]*(?:\r?\n|$)/.exec(text);
  if (!m) return null;
  const lines = m[1].split(/\r?\n/);
  const indentOf = (l: string) => l.length - l.trimStart().length;
  let start = 0;
  let end = lines.length;
  const parts = key.split(".");
  for (let d = 0; d < parts.length; d++) {
    let level = -1;
    let found = -1;
    for (let i = start; i < end; i++) {
      const t = lines[i].trim();
      if (!t || t.startsWith("#")) continue;
      const ind = indentOf(lines[i]);
      if (level < 0) level = ind;
      if (ind < level) break;
      if (ind === level && t.startsWith(parts[d]) && /^\s*:/.test(t.slice(parts[d].length))) {
        found = i;
        break;
      }
    }
    if (found < 0) return null;
    const line = lines[found].trim();
    const rest = line.slice(line.indexOf(":") + 1).trim();
    let e = found + 1;
    while (e < end && (!lines[e].trim() || indentOf(lines[e]) > level || (lines[e].trim().startsWith("- ") && indentOf(lines[e]) === level))) e++;
    if (d === parts.length - 1) {
      if (rest) return unquote(rest);
      const items = lines
        .slice(found + 1, e)
        .map((l) => l.trim())
        .filter((t) => t.startsWith("- "))
        .map((t) => unquote(t.slice(2)));
      return items.length ? items.join(", ") : null;
    }
    start = found + 1;
    end = e;
  }
  return null;
}

/** A span, `[text]{.class key="value"}`, that starts at `at` in `text`: where its text and the
 * whole of it end. The text may hold other spans and links; brackets in code, maths and
 * wikilinks do not count. */
export function spanAt(text: string, at: number): { textEnd: number; end: number; attrs: Attrs } | null {
  if (text[at] !== "[" || text[at + 1] === "^" || /^\[\[[^\[\]\n]*\]\]/.test(text.slice(at, at + 500))) return null;
  let depth = 0;
  for (let i = at; i < text.length; i++) {
    const c = text[i];
    if (c === "\\") i++;
    else if (c === "\n" && /^\n[ \t]*\n/.test(text.slice(i, i + 40))) return null;
    else if (c === "`") {
      const run = /^`+/.exec(text.slice(i))![0];
      const rest = text.slice(i + run.length);
      const close = new RegExp(`(?<!\`)${run}(?!\`)`).exec(rest);
      i += run.length - 1 + (close ? close.index + run.length : 0);
    } else if (c === "$") {
      const m = /^(\$\$[^]+?\$\$|\$(?!\s)(?:\\.|[^$\\])*?(?<!\s)\$)/.exec(text.slice(i));
      if (m) i += m[0].length - 1;
    } else if (c === "[") {
      const wiki = /^\[\[[^\[\]\n]*\]\]/.exec(text.slice(i));
      if (wiki) i += wiki[0].length - 1;
      else depth++;
    } else if (c === "]" && --depth === 0) {
      if (text[i + 1] !== "{") return null;
      const line = text.slice(i + 2).split("\n", 1)[0];
      for (let j = line.indexOf("}"); j >= 0; j = line.indexOf("}", j + 1)) {
        const attrs = parseAttrs(line.slice(0, j));
        if (attrs) return { textEnd: i, end: i + 2 + j + 1, attrs };
      }
      return null;
    }
  }
  return null;
}

/** Where a definition's text starts on `line` (`:   text`, `~ text`), or -1. */
export function definitionAt(line: string): number {
  const m = /^ {0,3}[:~][ \t]+(?=\S)/.exec(line);
  return m ? m[0].length : -1;
}

/** Whether a definition may follow these lines (the ones right above it, the nearest last): a
 * term, a line of its own; or another definition. A table's caption (`: Caption`) may not. */
export function definitionFollows(above: string[]): boolean {
  let end = above.length;
  if (end && !above[end - 1].trim()) end--;
  let from = end;
  while (from > 0 && above[from - 1].trim() && !divFence(above[from - 1])) from--;
  const block = above.slice(from, end);
  if (!block.length) return false;
  if (block.some((l) => definitionAt(l) >= 0) || /^ {2}/.test(block[0])) return true;
  return block.length === 1 && !/^\s*(\||#{1,6}\s|[-*+]\s|\d+[.)]\s|>|```|~~~)/.test(block[0]);
}
