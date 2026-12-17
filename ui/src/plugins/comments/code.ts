// Comments on code (proposal 10, step 7): a notebook's code cells and a paired note's code
// blocks keep their threads in the cell's metadata (crates/ox-core/src/comments/cells.rs), not
// in the text. This draws them: the words a thread is on, marked in its author's colour, and a
// marker with their initials at the end of the line (a click shows the thread in the panel, a
// hover shows it beside the code). The places follow edits until the notebook is read again.

import { RangeSetBuilder, StateField, type EditorState, type Extension } from "@codemirror/state";
import { Decoration, EditorView, hoverTooltip, WidgetType, type DecorationSet } from "@codemirror/view";
import { createSignal } from "solid-js";
import { runCommand } from "../../commands";
import { threadSummary } from "../../comments";
import { cellsField, setCells, setupFacet } from "../../editor/cells";
import { colorOf, initials } from "../../people";
import { config } from "../../state";
import { card } from "./hover";
import { placeCodeThreads, type PlacedThread } from "./model";

class CodeCommentWidget extends WidgetType {
  constructor(
    readonly id: string,
    readonly who: string,
    readonly color: string,
    readonly summary: string,
  ) {
    super();
  }
  eq(o: CodeCommentWidget) {
    return o.id === this.id && o.who === this.who && o.color === this.color && o.summary === this.summary;
  }
  toDOM() {
    const s = document.createElement("span");
    s.className = "cm-comment-ref cm-code-comment-ref";
    s.dataset.comment = this.id;
    s.style.setProperty("--who", this.color);
    s.textContent = this.who ? initials(this.who) : "💬";
    s.setAttribute("aria-label", this.summary);
    s.onmousedown = (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      void runCommand("comment:panel", this.id);
    };
    return s;
  }
  ignoreEvent() {
    return false;
  }
}

interface Placed {
  /** The model's comments version they were placed from. */
  version: number;
  threads: PlacedThread[];
  deco: DecorationSet;
}

function decorate(threads: PlacedThread[]): DecorationSet {
  const b = new RangeSetBuilder<Decoration>();
  const items: { from: number; to: number; d: Decoration }[] = [];
  for (const p of threads) {
    const color = colorOf(p.thread.comment.author || "?", config()?.people);
    if (p.to > p.from) items.push({ from: p.from, to: p.to, d: Decoration.mark({ class: "cm-comment-anchor cm-code-comment", attributes: { style: `--who: ${color}`, "data-comment": p.thread.id } }) });
    items.push({ from: p.to, to: p.to, d: Decoration.widget({ widget: new CodeCommentWidget(p.thread.id, p.thread.comment.author, color, threadSummary(p.thread)), side: 1 }) });
  }
  items.sort((a, b) => a.from - b.from || a.to - b.to);
  for (const i of items) b.add(i.from, i.to, i.d);
  return b.finish();
}

/** Counts the times threads on code were read again from a notebook: the panel lists them. */
const [codeTick, setCodeTick] = createSignal(0);
export { codeTick };

function place(state: EditorState): Placed {
  const model = state.facet(setupFacet)?.model;
  if (!model) return { version: -1, threads: [], deco: Decoration.none };
  const threads = placeCodeThreads(state.doc, state.field(cellsField, false) ?? [], model.comments);
  // After the editor's update, not inside it.
  queueMicrotask(() => setCodeTick((n) => n + 1));
  return { version: model.commentsVersion, threads, deco: decorate(threads) };
}

export const codeComments = StateField.define<Placed>({
  create: place,
  update(v, tr) {
    const model = tr.state.facet(setupFacet)?.model;
    // Read again from the notebook (it changed on disk, or a save moved them); else moved with
    // the edit.
    if ((model?.commentsVersion ?? -1) !== v.version || tr.effects.some((e) => e.is(setCells))) return place(tr.state);
    if (!tr.docChanged) return v;
    const threads = v.threads.map((p) => {
      const from = tr.changes.mapPos(p.from, 1);
      const to = Math.max(from, tr.changes.mapPos(p.to, -1));
      return { ...p, from, to, thread: { ...p.thread, at: from, line: tr.state.doc.lineAt(from).number - 1 } };
    });
    return { version: v.version, threads, deco: v.deco.map(tr.changes) };
  },
  provide: (f) => EditorView.decorations.from(f, (v) => v.deco),
});

/** The threads on code in an editor, where they are now. */
export function codeThreads(state: EditorState): PlacedThread[] {
  return state.field(codeComments, false)?.threads ?? [];
}

/** A notebook's (or paired note's) threads on code, drawn, with the thread on hover. */
export function codeCommentsExtension(): Extension {
  return [
    codeComments,
    hoverTooltip(
      (view, pos) => {
        const p = codeThreads(view.state).find((t) => pos >= t.from && pos <= t.to);
        if (!p) return null;
        return { pos: p.from, end: p.to, above: true, create: () => ({ dom: card(p.thread) }) };
      },
      { hoverTime: 300 },
    ),
  ];
}
