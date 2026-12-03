// The Banners plugin's model, in the format of Obsidian's Banners plugin (noatpad/obsidian-banners):
// a note's frontmatter names an image (`banner`), where its crop sits (`banner_x`, `banner_y`, 0 to
// 1), an icon (`banner_icon`) and whether dragging may move it (`banner_lock`). The key names
// follow the plugin's field setting (`banner` by default). No DOM, so it is tested in node
// (test/unit/banners.test.ts).

export interface Banner {
  /** The image as written: `![[file.jpg]]`, `[[file.jpg]]`, a vault path or a URL. */
  src: string;
  /** Where the crop sits, 0 (left, top) to 1 (right, bottom). */
  x: number;
  y: number;
  icon: string;
  lock: boolean;
}

/** The frontmatter's lines: [first line after `---`, the closing `---` line), by line index. */
function frontmatterLines(lines: string[]): [number, number] | null {
  if (lines[0]?.replace(/\r$/, "") !== "---") return null;
  for (let i = 1; i < lines.length; i++) {
    const l = lines[i].replace(/\r$/, "");
    if (l === "---" || l === "...") return [1, i];
  }
  return null;
}

/** A top-level YAML scalar as text: quotes taken off, a trailing comment dropped. */
function scalar(raw: string): string {
  const t = raw.trim();
  if (t.startsWith('"')) {
    const m = /^"((?:[^"\\]|\\.)*)"/.exec(t);
    return m ? m[1].replace(/\\(["\\])/g, "$1") : t;
  }
  if (t.startsWith("'")) {
    const m = /^'((?:[^']|'')*)'/.exec(t);
    return m ? m[1].replace(/''/g, "'") : t;
  }
  return t.replace(/\s+#.*$/, "");
}

const position = (v: string | undefined) => {
  const n = v == null || v === "" ? NaN : Number(v);
  return Number.isFinite(n) ? Math.min(1, Math.max(0, n)) : 0.5;
};

/** The note's banner, from its frontmatter (null: none). `field` names the keys. */
export function readBanner(text: string, field = "banner"): Banner | null {
  const lines = text.slice(0, 20000).split("\n");
  const fm = frontmatterLines(lines);
  if (!fm) return null;
  const values = new Map<string, string>();
  for (let i = fm[0]; i < fm[1]; i++) {
    const m = /^([A-Za-z0-9_-]+)\s*:(.*)$/.exec(lines[i].replace(/\r$/, ""));
    if (m && (m[1] === field || m[1].startsWith(`${field}_`))) values.set(m[1], scalar(m[2]));
  }
  const src = values.get(field) ?? "";
  if (!src) return null;
  const lock = values.get(`${field}_lock`) ?? "";
  return {
    src,
    x: position(values.get(`${field}_x`)),
    y: position(values.get(`${field}_y`)),
    icon: values.get(`${field}_icon`) ?? "",
    lock: /^(true|yes|on)$/i.test(lock),
  };
}

/** Where a banner's image is: a vault link to resolve, a vault path, or a URL. */
export function bannerTarget(src: string): { kind: "link" | "path" | "url"; value: string } {
  const s = src.trim();
  const wiki = /^!?\[\[([^\]|#]+)(?:[#|][^\]]*)?\]\]$/.exec(s);
  if (wiki) return { kind: "link", value: wiki[1].trim() };
  const md = /^!?\[[^\]]*\]\(([^)\s]+)\)$/.exec(s);
  const target = md ? decodeURIComponent(md[1]) : s;
  if (/^(https?:|data:)/i.test(target)) return { kind: "url", value: target };
  return { kind: "path", value: target.replace(/^\/+/, "") };
}

/** CSS `object-position` for a crop at (x, y). */
export function objectPosition(x: number, y: number): string {
  const pct = (v: number) => `${Math.round(v * 100000) / 1000}%`;
  return `${pct(x)} ${pct(y)}`;
}

/** A crop position after dragging the image by `delta` pixels, where it overflows its frame by
 * `overflow` pixels (nothing to move when it does not). Dragging down shows more of the top. */
export function dragged(start: number, delta: number, overflow: number): number {
  if (overflow <= 0) return start;
  return Math.min(1, Math.max(0, start - delta / overflow));
}

/** How much an image of `nw`×`nh` overflows a `w`×`h` frame it covers, across and down. */
export function overflowOf(nw: number, nh: number, w: number, h: number): { x: number; y: number } {
  if (!nw || !nh || !w || !h) return { x: 0, y: 0 };
  const scale = Math.max(w / nw, h / nh);
  return { x: Math.max(0, nw * scale - w), y: Math.max(0, nh * scale - h) };
}

/** A position as Banners writes it: at most five decimals. */
export function formatPosition(v: number): string {
  return String(Math.round(v * 100000) / 100000);
}

/** The change that sets frontmatter key `key` to `value` (raw YAML) or removes it (null): the
 * key's own line, or a new line after `after`'s (else at the frontmatter's end). With no
 * frontmatter, one is made. Returns null when nothing changes. */
export function setKey(text: string, key: string, value: string | null, after?: string): { from: number; to: number; insert: string } | null {
  const lines = text.split("\n");
  const offsetOf = (i: number) => lines.slice(0, i).reduce((n, l) => n + l.length + 1, 0);
  const fm = frontmatterLines(lines);
  const eol = text.includes("\r\n") ? "\r" : "";
  if (!fm) {
    if (value === null) return null;
    return { from: 0, to: 0, insert: `---${eol}\n${key}: ${value}${eol}\n---${eol}\n` };
  }
  let at = -1;
  let afterAt = -1;
  for (let i = fm[0]; i < fm[1]; i++) {
    const m = /^([A-Za-z0-9_-]+)\s*:/.exec(lines[i]);
    if (m?.[1] === key) at = i;
    if (after && m?.[1] === after) afterAt = i;
  }
  if (at >= 0) {
    const from = offsetOf(at);
    if (value === null) return { from, to: from + lines[at].length + 1, insert: "" };
    const line = `${key}: ${value}${eol}`;
    return line === lines[at] ? null : { from, to: from + lines[at].length, insert: line };
  }
  if (value === null) return null;
  const before = afterAt >= 0 ? afterAt + 1 : fm[1];
  const from = offsetOf(before);
  return { from, to: from, insert: `${key}: ${value}${eol}\n` };
}

/** The keys a banner has, for removing it. */
export function bannerKeys(field = "banner"): string[] {
  return [field, `${field}_x`, `${field}_y`, `${field}_icon`, `${field}_lock`];
}
