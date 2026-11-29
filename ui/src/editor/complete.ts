// Completion after `[[`: note names and aliases from the core, then `#heading` and `#^block`
// inside the chosen note.

import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import type { EditorView } from "@codemirror/view";
import { api } from "../api";
import { headingsOf } from "./outline";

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
    // Headings or blocks of the target note (or this note for `[[#…`).
    const note = inner.slice(0, hash);
    const sub = inner.slice(hash + 1);
    const block = sub.startsWith("^");
    let target: string | null = here;
    if (note) target = (await api.resolve(note, here).catch(() => ({ path: null }))).path;
    if (!target || ctx.aborted) return null;
    let options: Completion[] = [];
    if (target === here && !block && ctx.view) {
      options = headingsOf(ctx.view.state).map((h) => ({ label: h.text, detail: "#".repeat(h.level), apply: insertLink(`${note}#${h.text}`) }));
    } else {
      const meta = await api.meta(target).catch(() => null);
      if (!meta || ctx.aborted) return null;
      options = block
        ? (meta.blocks ?? []).map((b) => ({ label: "^" + b.id, apply: insertLink(`${note}#^${b.id}`) }))
        : (meta.headings ?? []).map((h) => ({ label: h.text, detail: "#".repeat(h.level), apply: insertLink(`${note}#${h.text}`) }));
    }
    return { from: m.from + prefixLen + hash + 1, options, validFor: /^[^\]|#\n]*$/ };
  };
}
