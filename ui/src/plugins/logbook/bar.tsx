// The record bar (OX-161): above a record of a logbook, its kind, name and ID, its status, its
// problems and its files. Asked of the core when the editor opens and when notes change; notes
// that are no record have none.

import { StateEffect, StateField, type Extension } from "@codemirror/state";
import { EditorView, showPanel, ViewPlugin, type Panel, type ViewUpdate } from "@codemirror/view";
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { api } from "../../api";
import { onIndexChange } from "../../bus";
import { notePath } from "../../editor/livepreview";
import type { Bar } from "./model";
import { BarView } from "./views";

const setBar = StateEffect.define<{ bar: Bar | null; path: string }>();

const barField = StateField.define<{ bar: Bar | null; path: string }>({
  create: () => ({ bar: null, path: "" }),
  update(v, tr) {
    for (const e of tr.effects) if (e.is(setBar)) v = e.value;
    return v;
  },
  provide: (f) => showPanel.from(f, (v) => (v.bar ? barPanel : null)),
});

function barPanel(view: EditorView): Panel {
  const dom = document.createElement("div");
  dom.className = "lb-bar-panel";
  const [state, setState] = createSignal(view.state.field(barField));
  const dispose = render(() => (state().bar ? <BarView bar={state().bar!} path={state().path} /> : null), dom);
  return {
    dom,
    top: true,
    update(u: ViewUpdate) {
      const v = u.state.field(barField);
      if (v !== u.startState.field(barField)) setState(v);
    },
    destroy: dispose,
  };
}

/** The bar's value for the open note, read again when notes change. */
function fetcher(fallbackPath: string) {
  return ViewPlugin.fromClass(
    class {
      seq = 0;
      timer: number | undefined;
      path = "";
      off: () => void;
      constructor(readonly view: EditorView) {
        void this.load();
        this.off = onIndexChange(() => {
          clearTimeout(this.timer);
          this.timer = window.setTimeout(() => void this.load(), 250);
        });
      }
      current() {
        return this.view.state.facet(notePath) || fallbackPath;
      }
      update(u: ViewUpdate) {
        if (this.current() !== this.path) void this.load();
      }
      async load() {
        const path = this.current();
        this.path = path;
        const my = ++this.seq;
        // Never within the update (or the construction) that asked: a view takes no dispatch then.
        await Promise.resolve();
        let bar: Bar | null = null;
        if (/\.md$/i.test(path)) bar = await api.logbook("bar", { path }).catch(() => null);
        if (my !== this.seq) return;
        const old = this.view.state.field(barField, false);
        if (!old || (!old.bar && !bar) || (old.path === path && JSON.stringify(old.bar) === JSON.stringify(bar))) return;
        this.view.dispatch({ effects: setBar.of({ bar, path }) });
      }
      destroy() {
        this.seq++;
        clearTimeout(this.timer);
        this.off();
      }
    },
  );
}

/** The record bar, for an editor showing `path`. */
export function recordBar(path: string): Extension {
  return [barField, fetcher(path)];
}

/** The bar of the record an editor shows, if it is one (for the commands). */
export function barOf(view: EditorView | undefined): Bar | null {
  return view?.state.field(barField, false)?.bar ?? null;
}
