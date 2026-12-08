// What the Quarto plugin works out, kept free of the DOM so it is tested in node: the file a
// render wrote, the tabs of a tabset, project variables, and the preview's command line.

import { frontmatterValue } from "../../editor/pandoc";

/** The file Quarto says it wrote (`Output created: Talk.html`): the last such line, as it
 * prints it (relative to where it ran). */
export function outputCreated(text: string): string | null {
  let found: string | null = null;
  for (const m of text.matchAll(/^Output created:\s*(.+?)\s*$/gm)) found = m[1];
  return found;
}

/** `folder` joined with Quarto's relative `out`; an absolute `out` as it is. */
export function joinPath(folder: string, out: string): string {
  if (/^([A-Za-z]:)?[\\/]/.test(out)) return out;
  const parts = folder ? folder.replace(/[\\/]+$/, "").split(/[\\/]/) : [];
  const lead = folder.startsWith("/") ? "/" : "";
  for (const seg of out.split(/[\\/]/)) {
    if (seg === "" || seg === ".") continue;
    if (seg === "..") parts.pop();
    else parts.push(seg);
  }
  return lead + parts.filter(Boolean).join("/");
}

/** A value from `_variables.yml` by its dotted key (`site.name`), as text. */
export function variableValue(yaml: string, key: string): string | null {
  return frontmatterValue(`---\n${yaml.replace(/\s+$/, "")}\n---\n`, key);
}

export interface Tab {
  title: string;
  body: string;
}

/** A tabset's tabs: one per heading of the highest level inside it, each with what follows it.
 * Text before the first heading is dropped, as Quarto does. */
export function tabsOf(source: string): Tab[] {
  const lines = source.split("\n");
  let fence: string | null = null;
  const headings: { i: number; level: number; title: string }[] = [];
  lines.forEach((l, i) => {
    const f = /^\s{0,3}(`{3,}|~{3,})/.exec(l);
    if (f) {
      if (!fence) fence = f[1];
      else if (f[1][0] === fence[0] && f[1].length >= fence.length && !l.trim().slice(f[1].length)) fence = null;
      return;
    }
    if (fence) return;
    const h = /^(#{1,6})\s+(.*?)\s*#*\s*$/.exec(l);
    if (h) headings.push({ i, level: h[1].length, title: h[2].replace(/\s*\{[^}]*\}\s*$/, "") });
  });
  if (!headings.length) return [];
  const top = Math.min(...headings.map((h) => h.level));
  const tops = headings.filter((h) => h.level === top);
  return tops.map((h, k) => ({
    title: h.title,
    body: lines
      .slice(h.i + 1, k + 1 < tops.length ? tops[k + 1].i : lines.length)
      .join("\n")
      .replace(/^\n+|\n+$/g, ""),
  }));
}

/** A word as a POSIX shell reads it. */
export function shQuote(s: string): string {
  return /^[\w@%+=:,./-]+$/.test(s) ? s : `'${s.replace(/'/g, `'\\''`)}'`;
}

/** What the terminal types for a preview: into the note's folder, then `quarto preview`. */
export function previewLine(command: string, notePath: string): string {
  const slash = notePath.lastIndexOf("/");
  const folder = slash >= 0 ? notePath.slice(0, slash) : "";
  const file = notePath.slice(slash + 1);
  const run = `${shQuote(command || "quarto")} preview ${shQuote(file.startsWith("-") ? `./${file}` : file)}`;
  return folder ? `cd ${shQuote(folder)} && ${run}` : run;
}
