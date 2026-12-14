// Sealed notes and locked keys in the editor (OX-142): a sealed note is read-only, with a banner
// saying why; a locked frontmatter key cannot be edited. What is protected comes with the note's
// checks (`lint.note`, from a guard in the core); the core refuses such saves whatever the editor
// does.

import { EditorState, RangeSetBuilder, StateEffect, StateField, type Extension } from "@codemirror/state";
import { Decoration, EditorView, type DecorationSet } from "@codemirror/view";
import { createSignal } from "solid-js";
import { remoteChange } from "../docs";
import type { LintResult } from "../types";
import { lockedRanges, touchesLocked } from "./lockedkeys";

export interface Protection {
  sealed?: string;
  locked: string[];
  hint?: string;
}

const NONE: Protection = { locked: [] };
const setProtection = StateEffect.define<Protection>();

const field = StateField.define<Protection>({
  create: () => NONE,
  update: (v, tr) => tr.effects.reduce((p, e) => (e.is(setProtection) ? e.value : p), v),
});

/** Why each open note is sealed, for its banner. */
const [sealed, setSealed] = createSignal<Record<string, string>>({});
export function sealedReason(path: string | null | undefined): string | undefined {
  return path ? sealed()[path] : undefined;
}

const same = (a: Protection, b: Protection) => a.sealed === b.sealed && a.hint === b.hint && a.locked.join("\n") === b.locked.join("\n");

/** Apply a check's result to a view showing `path`. */
export function applyProtection(view: EditorView, path: string, r: LintResult) {
  const p: Protection = { sealed: r.sealed, locked: r.locked ?? [], hint: r.locked_hint };
  if ((sealed()[path] ?? undefined) !== p.sealed) {
    setSealed((s) => {
      const next = { ...s };
      if (p.sealed) next[path] = p.sealed;
      else delete next[path];
      return next;
    });
  }
  if (!same(view.state.field(field, false) ?? NONE, p)) queueMicrotask(() => view.dispatch({ effects: setProtection.of(p) }));
}

const lockedMark = Decoration.line({ class: "cm-ox-locked" });

const lockedLines = EditorView.decorations.compute(["doc", field], (state) => {
  const p = state.field(field);
  const b = new RangeSetBuilder<Decoration>();
  if (!p.locked.length) return Decoration.none as DecorationSet;
  for (const [from, to] of lockedRanges(state.doc.toString(), p.locked)) {
    for (let pos = from; pos <= to; ) {
      const line = state.doc.lineAt(pos);
      b.add(line.from, line.from, lockedMark);
      pos = line.to + 1;
    }
  }
  return b.finish();
});

export const protection: Extension = [
  field,
  EditorState.readOnly.compute([field], (s) => !!s.field(field).sealed),
  // A sealed note takes no edits but the file's own (a reload); a locked key none at all.
  EditorState.changeFilter.of((tr) => {
    if (!tr.docChanged || tr.annotation(remoteChange)) return true;
    const p = tr.startState.field(field, false);
    if (!p) return true;
    if (p.sealed) return false;
    if (!p.locked.length) return true;
    const ranges = lockedRanges(tr.startState.doc.toString(), p.locked);
    let ok = true;
    tr.changes.iterChangedRanges((from, to) => {
      if (touchesLocked(ranges, from, to)) ok = false;
    });
    return ok;
  }),
  lockedLines,
  EditorView.domEventHandlers({
    mouseover(e, view) {
      const p = view.state.field(field);
      const line = (e.target as HTMLElement).closest?.(".cm-ox-locked") as HTMLElement | null;
      if (line && p.hint && line.title !== p.hint) line.title = p.hint;
      return false;
    },
  }),
];
