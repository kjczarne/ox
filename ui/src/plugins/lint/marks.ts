// The linter's problems on a note (the Lint plugin), as editor state: placed in the text as it
// was when the run started (the linter read the saved file), mapped through the edits made
// while it ran, and kept with the text as it is edited after. Only @codemirror/state, so it is
// tested in node.

import { ChangeSet, MapMode, StateEffect, StateField, type Text } from "@codemirror/state";
import type { Problem } from "./model";

export interface Mark {
  from: number;
  to: number;
  problem: Problem;
}

interface Run {
  /** The text when the run started. */
  doc: Text;
  /** The edits since. */
  changes: ChangeSet;
}

export interface LintMarks {
  marks: Mark[];
  runs: Map<number, Run>;
}

/** A run of the linter started on this note. */
export const runStarted = StateEffect.define<number>();
/** It finished: its problems in this note, or null when it failed (the marks stay). */
export const runFinished = StateEffect.define<{ run: number; problems: Problem[] | null }>();
export const clearMarks = StateEffect.define<null>();

/** Where a problem is in `doc`: from its column (or the line's first character that is not a
 * space) to the end of its line. Null for a line the text does not have. */
export function rangeOf(doc: Text, p: Problem): { from: number; to: number } | null {
  if (p.line < 1 || p.line > doc.lines) return null;
  const l = doc.line(p.line);
  const start = p.column != null ? Math.max(0, p.column - 1) : /^\s*/.exec(l.text)![0].length;
  const from = l.from + Math.min(start, l.length);
  return { from, to: Math.max(from, l.to) };
}

export const lintMarks = StateField.define<LintMarks>({
  create: () => ({ marks: [], runs: new Map() }),
  update(v, tr) {
    let { marks, runs } = v;
    if (tr.docChanged) {
      // A mark whose first character was deleted goes with it (likely what the problem was).
      const next: Mark[] = [];
      for (const m of marks) {
        const from = tr.changes.mapPos(m.from, 1, MapMode.TrackAfter);
        if (from == null) continue;
        next.push({ ...m, from, to: Math.max(from, tr.changes.mapPos(m.to, -1)) });
      }
      marks = next;
      if (runs.size) runs = new Map([...runs].map(([id, r]) => [id, { doc: r.doc, changes: r.changes.compose(tr.changes) }]));
    }
    for (const e of tr.effects) {
      if (e.is(runStarted)) {
        runs = new Map(runs).set(e.value, { doc: tr.newDoc, changes: ChangeSet.empty(tr.newDoc.length) });
      } else if (e.is(runFinished)) {
        const r = runs.get(e.value.run);
        if (!r) continue;
        runs = new Map(runs);
        runs.delete(e.value.run);
        if (!e.value.problems) continue;
        marks = [];
        for (const p of e.value.problems) {
          const at = rangeOf(r.doc, p);
          if (!at) continue;
          const from = r.changes.mapPos(at.from, 1, MapMode.TrackAfter);
          if (from == null) continue;
          marks.push({ from, to: Math.max(from, r.changes.mapPos(at.to, -1)), problem: p });
        }
        marks.sort((a, b) => a.from - b.from);
      } else if (e.is(clearMarks)) {
        marks = [];
      }
    }
    return marks === v.marks && runs === v.runs ? v : { marks, runs };
  },
});
