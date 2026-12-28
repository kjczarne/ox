// A section's metadata (P26): a ```meta block of YAML right under a heading. Where one is, what
// its quiet line says, and where to put one. No DOM here, so it is tested on its own.

export const META_LANG = "meta";
const OPEN = /^ {0,3}(`{3,}|~{3,})\s*meta\s*$/;
const FENCE = /^\s*(`{3,}|~{3,})\s*$/;
const ATX = /^ {0,3}#{1,6}(?:\s|$)/;

export function isMetaFence(line: string): boolean {
  return OPEN.test(line);
}

/** The `meta` block a line (zero-based) is inside of or on a fence of, by its fences' lines. */
export function metaBlockAt(line: (n: number) => string, count: number, at: number): { open: number; close: number } | null {
  for (let n = at; n >= 0 && at - n < 200; n--) {
    const t = line(n);
    if (!OPEN.test(t)) {
      if (n < at && FENCE.test(t)) return null;
      continue;
    }
    let h = n - 1;
    while (h >= 0 && !line(h).trim()) h--;
    if (h < 0 || !(ATX.test(line(h)) || /^\s{0,3}(=+|-+)\s*$/.test(line(h)))) return null;
    const mark = OPEN.exec(t)![1];
    for (let e = n + 1; e < count && e - n < 400; e++) {
      const c = FENCE.exec(line(e));
      if (c && c[1][0] === mark[0] && c[1].length >= mark.length) return e >= at ? { open: n, close: e } : null;
    }
    return null;
  }
  return null;
}

/** What going to a section's metadata does: put the cursor at a line of the block there, or
 * write `insert` at the end of line `after`, with the cursor on the line `cursor` below it. */
export type MetaEdit = { goto: number } | { after: number; insert: string; cursor: number };

/** `heading` is the zero-based line the heading ends on (its underline's, for `===`). */
export function editMeta(line: (n: number) => string, count: number, heading: number): MetaEdit {
  let n = heading + 1;
  while (n < count && !line(n).trim()) n++;
  if (n < count && OPEN.test(line(n))) return { goto: Math.min(n + 1, count - 1) };
  const blank = heading + 1 >= count || !line(heading + 1).trim();
  return { after: heading, insert: `\n\n\`\`\`${META_LANG}\n\n\`\`\`${blank ? "" : "\n"}`, cursor: 3 };
}

const unquote = (s: string) => s.trim().replace(/^(["'])([\s\S]*)\1$/, "$2");

function splitList(s: string): string[] {
  const out: string[] = [];
  let cur = "";
  let quote = "";
  let depth = 0;
  for (const c of s) {
    if (quote) {
      if (c === quote) quote = "";
    } else if (c === '"' || c === "'") quote = c;
    else if (c === "[" || c === "{") depth++;
    else if (c === "]" || c === "}") depth--;
    else if (c === "," && depth === 0) {
      out.push(cur);
      cur = "";
      continue;
    }
    cur += c;
  }
  out.push(cur);
  return out.map(unquote).filter(Boolean);
}

/** The block's top-level keys, each with its values as text: enough of YAML to show them. */
export function metaKeys(source: string): { key: string; values: string[] }[] {
  const out: { key: string; values: string[] }[] = [];
  for (const raw of source.split("\n")) {
    const l = raw.replace(/\r$/, "").replace(/(^|\s)#.*$/, (m, sp) => (/["'].*#.*["']/.test(raw) ? m : sp));
    if (!l.trim()) continue;
    const item = /^\s*-\s+(.*)$/.exec(l);
    if (item) {
      out[out.length - 1]?.values.push(unquote(item[1]));
      continue;
    }
    const m = /^([^\s:#"'-][^:]*):(?:\s+(.*))?$/.exec(l);
    if (!m) {
      if (/^\s/.test(l) && out.length) out[out.length - 1].values.push(l.trim());
      continue;
    }
    const v = (m[2] ?? "").trim();
    const list = /^\[(?!\[)([\s\S]*)\]$/.exec(v);
    out.push({ key: m[1].trim(), values: list ? splitList(list[1]) : v ? [unquote(v)] : [] });
  }
  return out;
}

/** The quiet line: `14:00 – 15:00 · Jane Doe, Sam Lee`, each part as Markdown. Times, dates,
 * links and tags say what they are; other keys are named. */
export function metaSummary(source: string): string[] {
  const keys = metaKeys(source);
  const get = (k: string) => keys.find((x) => x.key.toLowerCase() === k.toLowerCase());
  const parts: string[] = [];
  const date = get("date")?.values[0];
  const endDate = get("endDate")?.values[0];
  if (date || endDate) parts.push(endDate && endDate !== date ? `${date ?? ""} – ${endDate}`.trim() : date!);
  const a = get("startTime")?.values[0];
  const b = get("endTime")?.values[0];
  if (a || b) parts.push(a && b ? `${a} – ${b}` : a || `– ${b}`);
  if (/^true$/i.test(get("allDay")?.values[0] ?? "")) parts.push("all day");
  for (const { key, values } of keys) {
    if (/^(date|enddate|starttime|endtime|allday)$/i.test(key) || !values.length) continue;
    if (/^tags?$/i.test(key)) parts.push(values.flatMap((v) => v.split(/[\s,]+/)).filter(Boolean).map((v) => `#${v.replace(/^#/, "")}`).join(" "));
    else if (values.every((v) => /^\[\[.*\]\]$/.test(v))) parts.push(values.join(", "));
    else parts.push(`${key}: ${values.join(", ")}`);
  }
  return parts;
}
