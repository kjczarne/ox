// Full-line styling for fenced and indented code blocks (the highlighter only styles tokens).

import { syntaxTree } from "@codemirror/language";
import type { Range } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";

const line = Decoration.line({ class: "cm-codeblock" });
const first = Decoration.line({ class: "cm-codeblock cm-codeblock-first" });
const last = Decoration.line({ class: "cm-codeblock cm-codeblock-last" });
const only = Decoration.line({ class: "cm-codeblock cm-codeblock-first cm-codeblock-last" });

function build(view: EditorView): DecorationSet {
  const out: Range<Decoration>[] = [];
  const doc = view.state.doc;
  for (const { from, to } of view.visibleRanges) {
    syntaxTree(view.state).iterate({
      from,
      to,
      enter(node) {
        if (node.name !== "FencedCode" && node.name !== "CodeBlock") return;
        const a = doc.lineAt(node.from).number;
        const b = doc.lineAt(node.to).number;
        for (let n = Math.max(a, doc.lineAt(from).number); n <= Math.min(b, doc.lineAt(to).number); n++) {
          out.push((a === b ? only : n === a ? first : n === b ? last : line).range(doc.line(n).from));
        }
        return false;
      },
    });
  }
  return Decoration.set(out, true);
}

export const codeBlocks = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = build(view);
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.viewportChanged || syntaxTree(u.startState) !== syntaxTree(u.state)) this.decorations = build(u.view);
    }
  },
  { decorations: (v) => v.decorations },
);
