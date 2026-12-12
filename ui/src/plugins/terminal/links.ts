// Links in a terminal (the Terminal plugin): `path:line[:column]`, as linters and compilers
// print them, for files in the vault. Kept free of the DOM so it is tested in node.

/** A path as a program prints it, as a vault path: `./` and markdownlint-cli2's `:` taken off. */
export function vaultPath(p: string): string {
  let s = p.replace(/\\/g, "/");
  if (s.startsWith(":")) s = s.slice(1);
  while (s.startsWith("./")) s = s.slice(2);
  return s;
}

export interface FileLink {
  /** Where it is in the line (UTF-16 offsets, end exclusive). */
  start: number;
  end: number;
  path: string;
  line: number;
  column: number | null;
}

const NOTE_EXT = "md|qmd|markdown|txt|html|htm|ipynb";
// At the start of a line, a path may hold spaces (`Notes/A note.md:3:1 …`); elsewhere not.
const AT_START = new RegExp(`^(\\s*)((?:\\.?\\.?/)?[^\\s:][^:]*?\\.(?:${NOTE_EXT})):(\\d+)(?::(\\d+))?`, "i");
const INSIDE = new RegExp(`(^|[\\s'"(\\[])((?:\\.?\\.?/)?[^\\s:'"()\\[\\]]+\\.(?:${NOTE_EXT})):(\\d+)(?::(\\d+))?`, "gi");

/** `path:line[:column]` in a line of terminal output, for files `exists` knows (vault paths). */
export function fileLinks(text: string, exists: (vaultPath: string) => boolean): FileLink[] {
  const out: FileLink[] = [];
  const add = (lead: number, path: string, line: string, col: string | undefined, whole: number) => {
    const p = vaultPath(path);
    if (!exists(p) || out.some((l) => l.start === lead)) return;
    out.push({ start: lead, end: lead + whole, path: p, line: Number(line), column: col ? Number(col) : null });
  };
  const m = AT_START.exec(text);
  if (m) add(m[1].length, m[2], m[3], m[4], m[0].length - m[1].length);
  for (const x of text.matchAll(INSIDE)) {
    const lead = (x.index ?? 0) + x[1].length;
    if (out.some((l) => lead >= l.start && lead < l.end)) continue;
    add(lead, x[2], x[3], x[4], x[0].length - x[1].length);
  }
  return out.sort((a, b) => a.start - b.start);
}
