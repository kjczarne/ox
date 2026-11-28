// Template placeholders the editor fills in, and folder template rules. No DOM, so unit tests
// can import it.

const CURSOR = "\u0000ox-cursor\u0000";

export interface Filled {
  text: string;
  /** Where `{{cursor}}` was, as an offset into `text`. */
  cursor: number | null;
}

/** Fill in the interactive placeholders. Returns null when a prompt is cancelled. */
export async function fillInteractive(
  text: string,
  opts: { selection?: string; ask: (question: string, def: string) => Promise<string | null>; clipboard?: () => Promise<string> },
): Promise<Filled | null> {
  const ask = opts.ask;
  const answers = new Map<string, string>();
  for (const m of text.matchAll(/\{\{\s*prompt\s*:([^}|]*)(?:\|([^}]*))?\}\}/gi)) {
    const q = m[1].trim();
    if (answers.has(q)) continue;
    const a = await ask(q, (m[2] ?? "").trim());
    if (a == null) return null;
    answers.set(q, a);
  }
  let clip = "";
  if (/\{\{\s*clipboard\s*\}\}/i.test(text)) {
    try {
      clip = await (opts.clipboard ?? (() => navigator.clipboard.readText()))();
    } catch {
      clip = "";
    }
  }
  let first = true;
  const out = text.replace(/\{\{\s*(cursor|selection|clipboard|prompt)\s*(?::([^}|]*)(?:\|([^}]*))?)?\}\}/gi, (_, name: string, q?: string) => {
    switch (name.toLowerCase()) {
      case "cursor":
        if (!first) return "";
        first = false;
        return CURSOR;
      case "selection":
        return opts.selection ?? "";
      case "clipboard":
        return clip;
      default:
        return answers.get((q ?? "").trim()) ?? "";
    }
  });
  const at = out.indexOf(CURSOR);
  return { text: at < 0 ? out : out.slice(0, at) + out.slice(at + CURSOR.length), cursor: at < 0 ? null : at };
}

/** Folder rules, one per line: `Projects = Templates/Project Template` (also `->` or `→`). */
export function parseFolderRules(src: string): { folder: string; template: string }[] {
  const out: { folder: string; template: string }[] = [];
  for (const raw of src.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const m = /^(.*?)\s*(?:=|->|→)\s*(.+)$/.exec(line);
    if (!m) continue;
    const folder = m[1].trim().replace(/^\/+|\/+$/g, "");
    let template = m[2].trim().replace(/^\/+/, "");
    if (!/\.md$/i.test(template)) template += ".md";
    out.push({ folder, template });
  }
  return out;
}

/** The rule for a new note: the one with the longest folder that contains it. */
export function ruleFor(path: string, rules: { folder: string; template: string }[]): string | null {
  const dir = path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "";
  let best: { folder: string; template: string } | null = null;
  for (const r of rules) {
    const inside = r.folder === "" || dir === r.folder || dir.startsWith(r.folder + "/");
    if (inside && (!best || r.folder.length > best.folder.length)) best = r;
  }
  return best?.template ?? null;
}
