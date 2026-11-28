// Template placeholders the editor fills in, the questions a Jinja template asks, and folder
// template rules. No DOM, so unit tests can import it.

import type { RenderedTemplate, TemplateInputs } from "../../api";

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

export interface Asking {
  selection?: string;
  ask: (question: string, def: string) => Promise<string | null>;
  /** One of `options`; `def` is what a template takes on its own. */
  choose: (question: string, options: string[], def: string) => Promise<string | null>;
  clipboard?: () => Promise<string>;
}

/** Rounds a template may take to ask everything (each asks only what the answers so far lead to). */
const ROUNDS = 10;

/**
 * Render a template and answer what it asks. A plain template's placeholders are filled in
 * here; a Jinja template is rendered again with the answers until it asks nothing new (an
 * answer can lead it to another question). Returns null when a question is cancelled.
 */
export async function answerTemplate(render: (inputs: TemplateInputs) => Promise<RenderedTemplate>, opts: Asking): Promise<Filled | null> {
  const inputs: TemplateInputs = { answers: {}, selection: opts.selection ?? "" };
  for (let round = 0; round < ROUNDS; round++) {
    const r = await render(inputs);
    if (r.engine !== "jinja") return fillInteractive(r.text ?? "", opts);
    const questions = r.questions ?? [];
    if (!questions.length) return { text: r.text ?? "", cursor: r.cursor ?? null };
    for (const q of questions) {
      if (q.kind === "clipboard") {
        try {
          inputs.clipboard = await (opts.clipboard ?? (() => navigator.clipboard.readText()))();
        } catch {
          inputs.clipboard = "";
        }
        continue;
      }
      const a = q.kind === "choose" ? await opts.choose(q.question, q.options ?? [], q.default) : await opts.ask(q.question, q.default);
      if (a == null) return null;
      inputs.answers[q.key] = a;
    }
  }
  throw new Error(`the template asked new questions ${ROUNDS} times over`);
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
