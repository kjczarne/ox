// Values in database views, as text and in order. No DOM, so unit tests can import it.

/** A value as text, for sorting and the filter box. */
export function cellText(v: unknown): string {
  if (v == null) return "";
  if (typeof v === "string") return v;
  if (typeof v === "number" || typeof v === "boolean") return String(v);
  if (Array.isArray(v)) return v.map(cellText).join(", ");
  const o = v as Record<string, unknown>;
  if ("$link" in o) return String(o.display ?? o.$link);
  if ("$missing" in o) return String(o.$missing);
  if ("$date" in o) return String(o.$date);
  if ("$url" in o) return String(o.$url);
  if ("$image" in o) return String(o.$image);
  if ("$html" in o) return String(o.$html);
  if ("$icon" in o) return String(o.$icon);
  return JSON.stringify(o);
}

/** Order for a column: empty last, numbers by value, the rest as text with numbers in it. */
export function compareCells(a: unknown, b: unknown): number {
  const ea = a == null || a === "" || (Array.isArray(a) && !a.length);
  const eb = b == null || b === "" || (Array.isArray(b) && !b.length);
  if (ea || eb) return ea === eb ? 0 : ea ? 1 : -1;
  if (typeof a === "number" && typeof b === "number") return a - b;
  return cellText(a).localeCompare(cellText(b), undefined, { numeric: true, sensitivity: "base" });
}

export interface SortKey {
  property: string;
  direction: string;
}

/** Whether two names are the same property: `year` and `note.year` are. */
export function sameProp(a: string, b: string): boolean {
  const canon = (s: string) => {
    const t = s.trim();
    return t.startsWith("file.") || t.startsWith("formula.") ? t : `note.${t.replace(/^note\./, "")}`;
  };
  return canon(a) === canon(b);
}

/**
 * The sort after a click on column `key`: a click sorts by the column (again: the other way,
 * a third time: not by it); with Shift, the column is added to the sort, or changed, or taken
 * out of it, leaving the others.
 */
export function nextSort(cur: SortKey[], key: string, add: boolean): SortKey[] {
  const i = cur.findIndex((s) => sameProp(s.property, key));
  const desc = i >= 0 && String(cur[i].direction).toUpperCase() === "DESC";
  if (add) {
    if (i < 0) return [...cur, { property: key, direction: "ASC" }];
    if (!desc) return cur.map((s, j) => (j === i ? { property: s.property, direction: "DESC" } : s));
    return cur.filter((_, j) => j !== i);
  }
  if (i === 0) return desc ? cur.slice(1) : [{ property: cur[0].property, direction: "DESC" }, ...cur.slice(1)];
  return [{ property: key, direction: "ASC" }];
}

const linkName = (p: string) => p.slice(p.lastIndexOf("/") + 1).replace(/\.md$/i, "");

/** A value as the text its cell editor starts with. */
export function editText(v: unknown, kind: string): string {
  if (v == null) return "";
  if (typeof v === "string") return kind === "date" ? v.slice(0, 10) : v;
  if (typeof v === "number" || typeof v === "boolean") return String(v);
  if (Array.isArray(v)) return v.map((x) => editText(x, "text")).join(", ");
  const o = v as Record<string, any>;
  if ("$date" in o) {
    const d = String(o.$date);
    return kind === "datetime" ? d.replace(" ", "T").slice(0, 16) : d.slice(0, 10);
  }
  if ("$link" in o) {
    const name = linkName(o.$link);
    return o.display && o.display !== name ? `[[${name}|${o.display}]]` : `[[${name}]]`;
  }
  if ("$missing" in o) return `[[${o.$missing}]]`;
  if ("$url" in o) return String(o.$url);
  if ("$image" in o) return String(o.$image);
  return JSON.stringify(o);
}

/** Text from a cell editor as the value to store (null for empty). */
export function parseEdit(text: string, kind: string): unknown {
  const t = text.trim();
  if (!t) return null;
  switch (kind) {
    case "number": {
      const n = Number(t);
      return Number.isFinite(n) ? n : t;
    }
    case "datetime":
      return t.length === 16 ? `${t}:00` : t;
    case "list": {
      // Commas inside [[links]] do not split.
      const out: string[] = [];
      let cur = "";
      let depth = 0;
      for (const ch of t) {
        if (ch === "[") depth++;
        if (ch === "]") depth = Math.max(0, depth - 1);
        if (ch === "," && depth === 0) {
          if (cur.trim()) out.push(cur.trim());
          cur = "";
        } else cur += ch;
      }
      if (cur.trim()) out.push(cur.trim());
      return out;
    }
    default:
      return t;
  }
}

/** The view's frozen columns, by index: `frozenColumns` lists them by property name, as `order`
 * does (Ox's own key; Obsidian's Bases have none). */
export function frozenColumns(option: unknown, columns: { key: string }[]): Set<number> {
  const names = Array.isArray(option) ? option.filter((k): k is string => typeof k === "string") : [];
  return new Set(columns.map((c, i) => (names.some((n) => sameProp(n, c.key)) ? i : -1)).filter((i) => i >= 0));
}

/** `frozenColumns` with column `i` frozen or not: the names of the frozen columns, in the view's
 * order (null when none is left, to take the key out). */
export function withFrozen(columns: { key: string }[], frozen: ReadonlySet<number>, i: number, on: boolean): string[] | null {
  const names = columns.filter((_, j) => (j === i ? on : frozen.has(j))).map((c) => c.key);
  return names.length ? names : null;
}

/** How a table with frozen columns is drawn: the frozen ones first, in the view's order, then the
 * rest; where each frozen column sticks as the table scrolls sideways (its left edge: the widths
 * of the frozen columns before it); and the last frozen one, which draws the edge. */
export function frozenLayout(widths: number[], frozen: ReadonlySet<number>): { order: number[]; left: Map<number, number>; edge: number | null } {
  const all = widths.map((_, i) => i);
  const first = all.filter((i) => frozen.has(i));
  const left = new Map<number, number>();
  let x = 0;
  for (const i of first) {
    left.set(i, x);
    x += widths[i];
  }
  return { order: [...first, ...all.filter((i) => !frozen.has(i))], left, edge: first.length ? first[first.length - 1] : null };
}
