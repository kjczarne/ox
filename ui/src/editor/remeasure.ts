// CodeMirror (6.44) re-reckons every line's height when it first learns how tall a line of text is
// (its first measure, and again once fonts have loaded), and a line next to a decoration (the line
// under a banner, say) then keeps an estimate in place of the height it just measured. Nothing
// measures it again until something is redrawn, and on a short note nothing is, so its idea of
// where lines are stays a few pixels off the page: clicks, and Vim's j and k, land wrong. So
// after a measure that changed the editor's geometry, its lines are measured once more.

import { ViewPlugin, type EditorView, type ViewUpdate } from "@codemirror/view";

/** CodeMirror's flag for "read the lines' heights from the page"; not part of its public API. */
function measureContentAgain(view: EditorView) {
  const state = (view as unknown as { viewState?: { mustMeasureContent?: unknown } }).viewState;
  if (!state || !("mustMeasureContent" in state)) return;
  if (!state.mustMeasureContent) state.mustMeasureContent = true;
  view.requestMeasure();
}

export const remeasure = ViewPlugin.fromClass(
  class {
    update(u: ViewUpdate) {
      // An update from a measure (it carries no transactions) that changed the geometry: the next
      // round of the same measure reads the lines again, and stops once their heights hold.
      if (!u.transactions.length && u.geometryChanged) measureContentAgain(u.view);
    }
  },
);
