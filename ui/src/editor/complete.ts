// Completion after `[[`: note names and aliases from the core, then `#heading` and `#^block`
// inside the chosen note. And after `@fig-` (and Quarto's other prefixes): the note's labels.

import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { syntaxTree } from "@codemirror/language";
import type { EditorView } from "@codemirror/view";
import { api } from "../api";
import { headingsOf } from "./outline";
import { CROSSREF_PREFIXES, labelsOf, referenceText } from "./pandoc";

/** Supplies the path of the note an editor view shows. */
export type PathOf = (view: EditorView) => string | null;

function insertLink(text: string) {
  return (view: EditorView, _c: Completion, from: number, to: number) => {
    const hasClose = view.state.sliceDoc(to, to + 2) === "]]";
    view.dispatch({ changes: { from, to, insert: hasClose ? text : text + "]]" }, selection: { anchor: from + text.length + 2 } });
  };
}

export function wikilinkSource(pathOf: PathOf) {
  return async (ctx: CompletionContext): Promise<CompletionResult | null> => {
    const m = ctx.matchBefore(/!?\[\[[^[\]\n]*$/);
    if (!m) return null;
    const prefixLen = m.text.startsWith("!") ? 3 : 2;
    const inner = m.text.slice(prefixLen);
    if (inner.includes("|")) return null;
    const from = m.from + prefixLen;
    const here = pathOf(ctx.view!) ?? "";
    const hash = inner.indexOf("#");
    if (hash < 0) {
      const hits = await api.complete(inner, here).catch(() => []);
      if (ctx.aborted) return null;
      return {
        from,
        filter: false,
        options: hits.map((h, i) => {
          const path = h.path ?? "";
          const folder = path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "";
          const text = h.alias ? `${h.link}|${h.alias}` : h.link;
          return {
            label: h.alias ?? h.name,
            // A reference from the library (`[[@…`) says whose and what it is.
            detail: h.detail ?? (h.alias ? `→ ${h.name}` : folder),
            apply: insertLink(text),
            boost: -i,
          };
        }),
      };
    }
    // Headings or blocks of the target note (or this note for `[[#…`). These complete what
    // follows the `#`: the note name before it stays as typed.
    const note = inner.slice(0, hash);
    const sub = inner.slice(hash + 1);
    const block = sub.startsWith("^");
    let target: string | null = here;
    if (note) target = (await api.resolve(note, here).catch(() => ({ path: null }))).path;
    if (!target || ctx.aborted) return null;
    let options: Completion[] = [];
    if (target === here && !block && ctx.view) {
      options = headingsOf(ctx.view.state).map((h) => ({ label: h.text, detail: "#".repeat(h.level), apply: insertLink(h.text) }));
    } else {
      const meta = await api.meta(target).catch(() => null);
      if (!meta || ctx.aborted) return null;
      options = block
        ? (meta.blocks ?? []).map((b) => ({ label: "^" + b.id, apply: insertLink(`^${b.id}`) }))
        : (meta.headings ?? []).map((h) => ({ label: h.text, detail: "#".repeat(h.level), apply: insertLink(h.text) }));
    }
    return { from: m.from + prefixLen + hash + 1, options, validFor: /^[^\]|#\n]*$/ };
  };
}

/** `@fig-` → the note's figure labels; `@` + a prefix's first letters offers every label of the
 * kinds that start so (`@t` → tables). Not in code. */
export function crossrefSource(ctx: CompletionContext): CompletionResult | null {
  const m = ctx.matchBefore(/-?@[A-Za-z]+-?[\w:.-]*$/);
  if (!m) return null;
  if (m.from > 0 && /[\w@.\\]/.test(ctx.state.sliceDoc(m.from - 1, m.from))) return null;
  const at = m.from + m.text.indexOf("@") + 1;
  const typed = ctx.state.sliceDoc(at, ctx.pos);
  const prefix = typed.split("-")[0];
  if (!CROSSREF_PREFIXES.some((p) => p.startsWith(prefix))) return null;
  if (/Code|Math|Comment/.test(syntaxTree(ctx.state).resolveInner(ctx.pos, -1).name)) return null;
  const labels = labelsOf(ctx.state.doc.toString()).filter((l) => l.id.startsWith(typed.includes("-") ? `${prefix}-` : prefix));
  if (!labels.length) return null;
  return {
    from: at,
    options: labels.map((l) => ({
      label: l.id,
      detail: referenceText(l) + (l.caption && l.kind !== "sec" ? `: ${l.caption}` : ""),
      type: "crossref",
    })),
    validFor: /^[\w:.-]*$/,
  };
}
