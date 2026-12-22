// Task dependencies on a line of text (P20): where the cursor is in `⛔ a,b`, `[dependsOn:: a,b]`,
// `🆔 x` or `[id:: x]`, which ID is under it, and new IDs. DOM-free, so it is tested in node; the
// editor's completion, hover and commands (deps.ts) use it.

export type Field = "dep" | "id";

/** The cursor in a dependency field: the item it is in (from `from` to `to`), what is typed of it
 * before the cursor, and the other IDs listed. */
export interface Spot {
  kind: Field;
  format: "emoji" | "dataview";
  from: number;
  to: number;
  prefix: string;
  taken: string[];
}

const LIST = String.raw`((?:[\w-]+[ \t]*,[ \t]*)*[\w-]*)`;
const FIELDS: { kind: Field; format: Spot["format"]; re: RegExp }[] = [
  { kind: "dep", format: "emoji", re: new RegExp(String.raw`⛔\uFE0F?[ \t]*` + LIST, "gu") },
  { kind: "dep", format: "dataview", re: new RegExp(String.raw`[[(]dependsOn::[ \t]*` + LIST, "giu") },
  { kind: "id", format: "emoji", re: /🆔\uFE0F?[ \t]*([\w-]*)/gu },
  { kind: "id", format: "dataview", re: /[[(]id::[ \t]*([\w-]*)/giu },
];

/** Each field on the line: its kind, and where its list of IDs runs. */
function fields(text: string): { kind: Field; format: Spot["format"]; start: number; end: number; list: string }[] {
  const out = [];
  for (const f of FIELDS) {
    f.re.lastIndex = 0;
    for (const m of text.matchAll(f.re)) {
      const start = m.index! + m[0].length - m[1].length;
      out.push({ kind: f.kind, format: f.format, start, end: start + m[1].length, list: m[1] });
    }
  }
  return out;
}

/** Where the cursor (a column of `text`) is in a dependency field, or null when it is in none. */
export function spotAt(text: string, col: number): Spot | null {
  for (const f of fields(text)) {
    if (col < f.start || col > f.end) continue;
    // The emoji with nothing after it: only once a space is typed, so that ⛔ alone stays as typed.
    if (f.start === f.end && f.format === "emoji" && !/[ \t]$/.test(text.slice(0, f.start))) continue;
    const rel = col - f.start;
    // The list's items, and the one the cursor is in.
    const parts: { s: number; e: number; v: string }[] = [];
    let pos = 0;
    for (const seg of f.list.split(",")) {
      const lead = seg.length - seg.trimStart().length;
      parts.push({ s: pos + lead, e: pos + seg.length, v: seg.trim() });
      pos += seg.length + 1;
    }
    const at = parts.find((x) => rel >= x.s && rel <= x.e) ?? parts[parts.length - 1];
    const word = /^[\w-]*/.exec(f.list.slice(rel))![0];
    // Right after a comma with a space after it, the item starts at the cursor, not past it.
    const s = Math.min(at.s, rel);
    return {
      kind: f.kind,
      format: f.format,
      from: f.start + s,
      to: col + word.length,
      prefix: f.list.slice(s, rel),
      taken: f.kind === "dep" ? parts.filter((x) => x !== at && x.v).map((x) => x.v) : [],
    };
  }
  return null;
}

/** The ID under the cursor in a dependency field, with where it runs. */
export function idAt(text: string, col: number): { id: string; kind: Field; from: number; to: number } | null {
  for (const f of fields(text)) {
    if (col < f.start || col > f.end) continue;
    const re = /[\w-]+/g;
    for (const m of f.list.matchAll(re)) {
      const from = f.start + m.index!;
      const to = from + m[0].length;
      if (col >= from && col <= to) return { id: m[0], kind: f.kind, from, to };
    }
  }
  return null;
}

/** The task's own ID and the IDs it waits for, as its line says. */
export function lineIds(text: string): { id: string | null; deps: string[] } {
  let id: string | null = null;
  const deps: string[] = [];
  for (const f of fields(text)) {
    const items = f.list
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    if (f.kind === "id") id ??= items[0] ?? null;
    else for (const x of items) if (!deps.includes(x)) deps.push(x);
  }
  return { id, deps };
}

/** An ID of six letters and digits that no task has. */
export function newId(taken: (id: string) => boolean, rand: () => number = Math.random): string {
  const chars = "abcdefghijkmnpqrstuvwxyz23456789";
  for (;;) {
    let s = "";
    for (let i = 0; i < 6; i++) s += chars[Math.floor(rand() * chars.length)];
    if (!taken(s)) return s;
  }
}
