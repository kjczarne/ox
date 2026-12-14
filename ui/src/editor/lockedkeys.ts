// Locked frontmatter keys (OX-142): where each one is in a note's text, so the editor can keep
// them read-only. DOM-free, for the unit tests.

/** The frontmatter's lines: [first line after `---`, the closing line), as offsets. */
function frontmatter(text: string): { lines: { from: number; to: number; text: string }[] } | null {
  const lines: { from: number; to: number; text: string }[] = [];
  let at = 0;
  for (const raw of text.split("\n")) {
    const t = raw.replace(/\r$/, "");
    lines.push({ from: at, to: at + t.length, text: t });
    at += raw.length + 1;
  }
  if (!lines.length || lines[0].text.trim() !== "---") return null;
  const close = lines.findIndex((l, i) => i > 0 && (l.text.trim() === "---" || l.text.trim() === "..."));
  if (close < 0) return null;
  return { lines: lines.slice(1, close) };
}

/** The top-level key a frontmatter line starts, if it starts one. */
export function topKey(line: string): string | null {
  if (/^[\s#-]/.test(line)) return null;
  const m = /^("[^"]*"|'[^']*'|[^:]+?)\s*:(\s|$)/.exec(line);
  return m ? m[1].replace(/^["']|["']$/g, "") : null;
}

/** Each locked key's text in `text`: from the start of its line to the end of its last line
 * (a list or a mapping under it included), as [from, to] offsets. */
export function lockedRanges(text: string, keys: string[]): [number, number][] {
  if (!keys.length) return [];
  const fm = frontmatter(text);
  if (!fm) return [];
  const out: [number, number][] = [];
  let open: [number, number] | null = null;
  for (const l of fm.lines) {
    const key = topKey(l.text);
    if (key !== null) {
      if (open) out.push(open);
      open = keys.includes(key) ? [l.from, l.to] : null;
    } else if (open && l.text.trim() !== "") {
      open[1] = l.to;
    }
  }
  if (open) out.push(open);
  return out;
}

/** Whether a change of [from, to) touches a locked range. An insertion at the very end of a
 * locked line (a new line after it) does not. */
export function touchesLocked(ranges: [number, number][], from: number, to: number): boolean {
  return ranges.some(([a, b]) => (from === to ? from > a && from < b : from < b && to > a));
}
