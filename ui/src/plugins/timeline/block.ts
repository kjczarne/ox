// The `timeline` code block: a deadline timeline centred on the note's date (or today), redrawn
// when the vault's tasks or the plugin's settings change.

import { EditorView } from "@codemirror/view";
import { api } from "../../api";
import { onIndexChange } from "../../bus";
import type { PluginContext } from "../../plugins";
import { errorBox } from "../../render/tasks";
import { Timeline } from "./timeline";

export function renderTimelineBlock(el: HTMLElement, source: string, path: string, plugin: PluginContext): () => void {
  el.classList.add("ox-timeline-block");
  const s = plugin.settings();
  const tl = new Timeline(el, {
    mode: "block",
    scale: "day",
    colW: 20,
    drag: s.drag,
    arrows: s.arrows,
    dimBlocked: s.dim_blocked,
    openMode: "current",
    // Back to the editor the block sits in.
    onEscape: () => {
      const cm = el.closest<HTMLElement>(".cm-editor");
      const view = cm ? EditorView.findFromDOM(cm) : null;
      view?.focus();
    },
  });
  let seq = 0;
  let disposed = false;
  let lastJson = "";
  const run = async () => {
    const my = ++seq;
    try {
      const r = await api.timeline(source, path || null);
      if (disposed || my !== seq) return;
      const { ms: _ms, ...rest } = r;
      const j = JSON.stringify(rest);
      if (j === lastJson && !tl.localEdits) return;
      lastJson = j;
      tl.set(r);
    } catch (e) {
      if (!disposed) tl.frame.replaceChildren(errorBox([(e as Error).message], "Timeline error"));
    }
  };
  void run();
  const offIndex = onIndexChange(run);
  const offSettings = plugin.onSettingsChange(() => {
    const s = plugin.settings();
    tl.opts.drag = s.drag;
    tl.opts.arrows = s.arrows;
    tl.opts.dimBlocked = s.dim_blocked;
    lastJson = "";
    void run();
  });
  return () => {
    disposed = true;
    offIndex();
    offSettings();
    tl.destroy();
  };
}
