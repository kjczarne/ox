// 3DMD in the editor: a note shown at a depth. In live preview and reading view, tag lines and
// content deeper than the depth are hidden (a thin marker says how many lines, and a click shows
// them), and inline tags and deeper runs leave their lines; the lines the selection touches show
// their source, dimmed where hidden, so hidden text is never edited unseen. In source view, and
// at "all", everything shows with the tags dimmed.

import { syntaxTree } from "@codemirror/language";
import { EditorState, RangeSetBuilder, StateEffect, StateField, type Extension } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import { blockShell } from "../../editor/blockshell";
import { previewOn, refreshBlocks, revealsSelection, tableText } from "../../editor/livepreview";
import { lineShows, scanDepth, shownText, type LineInfo } from "./scan";

/** Show the note at a depth (null: all of it). */
export const setDepth = StateEffect.define<number | null>();

export const depthField = StateField.define<number | null>({
  create: () => null,
  update(v, tr) {
    for (const e of tr.effects) if (e.is(setDepth)) v = e.value;
    return v;
  },
});

const ANY_TAG = /\{(?:d\d|depth=\d|sd\d|start[ \t]+depth=|e\}|end\})/;

/** Each line's depth; null for a note without depth tags. */
export const infoField = StateField.define<LineInfo[] | null>({
  create: (s) => scan(s),
  update: (v, tr) => (tr.docChanged ? scan(tr.state) : v),
});

function scan(s: EditorState): LineInfo[] | null {
  const text = s.doc.toString();
  if (!ANY_TAG.test(text)) return null;
  const infos = scanDepth(text.split("\n"));
  return infos.some((i) => i.kind === "tag" || i.depth !== null || i.segs.length) ? infos : null;
}

class HiddenRun extends WidgetType {
  constructor(
    readonly lines: number,
    readonly at: number,
  ) {
    super();
  }
  eq(o: HiddenRun) {
    return o.lines === this.lines && o.at === this.at;
  }
  toDOM(view: EditorView) {
    const el = document.createElement("div");
    el.className = "ox-3d-run";
    el.textContent = `⋯ ${this.lines} line${this.lines === 1 ? "" : "s"} deeper`;
    el.title = "Hidden at this depth: click to show them here, or show the note deeper (depth:deeper)";
    el.onmousedown = (e) => {
      e.preventDefault();
      view.dispatch({ selection: { anchor: this.at } });
      view.focus();
    };
    return blockShell(el, "ox-3d-run-shell");
  }
  ignoreEvent() {
    return false;
  }
}

/** The lines of the tables live preview draws at this depth: those show what the depth shows by
 * themselves (see `tables`), so no line of theirs is hidden here. Not a table whose text shows
 * (the selection is in it), nor one the depth hides whole, nor one live preview leaves as text
 * (in a quote or a list item). */
function drawnTableLines(s: EditorState, infos: LineInfo[], max: number, touched: Set<number>): Set<number> {
  const out = new Set<number>();
  const doc = s.doc;
  syntaxTree(s).iterate({
    enter: (n) => {
      if (["Document", "BulletList", "OrderedList", "ListItem", "Blockquote"].includes(n.name)) return true;
      if (n.name !== "Table") return false;
      const a = doc.lineAt(n.from);
      const b = doc.lineAt(n.to);
      if (a.from !== n.from) return false;
      const lines: string[] = [];
      for (let k = a.number; k <= b.number; k++) {
        if (touched.has(k)) return false;
        lines.push(doc.line(k).text);
      }
      if (shownText(infos.slice(a.number - 1, b.number), lines, max) === "") return false;
      for (let k = a.number; k <= b.number; k++) out.add(k);
      return false;
    },
  });
  return out;
}

const tagLine = Decoration.line({ class: "ox-3d-tag" });
const revealedLine = Decoration.line({ class: "ox-3d-revealed" });
const markerMark = Decoration.mark({ class: "ox-3d-marker" });
const hiddenMark = Decoration.mark({ class: "ox-3d-hidden-text" });
const gone = Decoration.replace({});

function build(s: EditorState): DecorationSet {
  const infos = s.field(infoField);
  if (!infos) return Decoration.none;
  const doc = s.doc;
  const max = s.field(depthField);
  const b = new RangeSetBuilder<Decoration>();
  if (max === null || previewOn(s) === null) {
    // Everything shows; the tags are dimmed.
    infos.forEach((info, i) => {
      const line = doc.line(i + 1);
      if (info.kind === "tag") b.add(line.from, line.from, tagLine);
      else for (const g of info.segs) if (g.marker) b.add(line.from + g.from, line.from + g.to, markerMark);
    });
    return b.finish();
  }
  const touched = new Set<number>();
  if (revealsSelection(s)) {
    for (const r of s.selection.ranges) {
      for (let n = doc.lineAt(r.from).number; n <= doc.lineAt(r.to).number; n++) touched.add(n);
    }
  }
  const drawn = drawnTableLines(s, infos, max, touched);
  let run: { from: number; to: number; lines: number } | null = null;
  const flush = () => {
    // Only tags hidden (a tag before a block that shows): nothing to point out.
    if (run) b.add(run.from, run.to, run.lines ? Decoration.replace({ block: true, widget: new HiddenRun(run.lines, run.from) }) : Decoration.replace({ block: true }));
    run = null;
  };
  for (let n = 1; n <= doc.lines; n++) {
    if (drawn.has(n)) {
      flush();
      continue;
    }
    const info = infos[n - 1];
    const line = doc.line(n);
    // A blank line after hidden lines goes with them, so the blocks shown keep one blank line.
    const shows = info.kind === "blank" ? (run ? "none" : "all") : lineShows(info, line.text, max);
    if (shows === "none" && !touched.has(n)) {
      const count = info.kind === "blank" || info.kind === "tag" ? 0 : 1;
      run = run ? { from: run.from, to: line.to, lines: run.lines + count } : { from: line.from, to: line.to, lines: count };
      continue;
    }
    flush();
    if (shows === "none") {
      b.add(line.from, line.from, revealedLine);
      continue;
    }
    for (const g of info.segs) {
      if (!g.marker && !(g.depth !== null && g.depth > max)) continue;
      if (g.to <= g.from) continue;
      b.add(line.from + g.from, line.from + g.to, touched.has(n) ? (g.marker ? markerMark : hiddenMark) : gone);
    }
  }
  flush();
  return b.finish();
}

const decorations = StateField.define<DecorationSet>({
  create: build,
  update(d, tr) {
    const again =
      tr.docChanged ||
      tr.selection ||
      tr.reconfigured ||
      tr.effects.some((e) => e.is(setDepth)) ||
      syntaxTree(tr.state) !== syntaxTree(tr.startState) ||
      revealsSelection(tr.state) !== revealsSelection(tr.startState);
    return again ? build(tr.state) : d;
  },
  provide: (f) => EditorView.decorations.from(f),
});

/** Rendered tables show what the depth shows: rows tagged deeper left out, the tags removed
 * (at "all" too). */
const tables = tableText.of((state, from, to) => {
  const infos = state.field(infoField, false);
  if (!infos || previewOn(state) === null) return null;
  const doc = state.doc;
  const a = doc.lineAt(from).number;
  const b = doc.lineAt(to).number;
  const lines: string[] = [];
  for (let n = a; n <= b; n++) lines.push(doc.line(n).text);
  return shownText(infos.slice(a - 1, b), lines, state.field(depthField, false) ?? Infinity);
});

/** A new depth redraws the rendered tables. */
const redraw = EditorState.transactionExtender.of((tr) => (tr.effects.some((e) => e.is(setDepth)) ? { effects: refreshBlocks.of(null) } : null));

/** The 3DMD layer of an editor, starting at `depth`. */
export function depthExtension(depth: number | null): Extension {
  return [depthField.init(() => depth), infoField, decorations, tables, redraw];
}
