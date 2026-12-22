// The `timeline` code block: a deadline timeline centred on the note's date (or today), redrawn
// when the vault's tasks or the plugin's settings change. With `layout graph`, the tasks it finds
// and what they wait for, as a graph (P20).

import { EditorView } from "@codemirror/view";
import { api } from "../../api";
import { onIndexChange } from "../../bus";
import type { PluginContext } from "../../plugins";
import { errorBox } from "../../render/tasks";
import { TaskGraphView } from "./graph";
import { Timeline } from "./timeline";

/** Whether a block's source asks for the graph: its last `layout` line says so. */
export function wantsGraph(source: string): boolean {
  const m = [...source.matchAll(/^\s*layout\s+(\w+)\s*$/gim)];
  return m.length > 0 && m[m.length - 1][1].toLowerCase() === "graph";
}

/** Back to the editor the block sits in. */
function toEditor(el: HTMLElement) {
  const cm = el.closest<HTMLElement>(".cm-editor");
  const view = cm ? EditorView.findFromDOM(cm) : null;
  view?.focus();
}

function renderGraphBlock(el: HTMLElement, source: string, path: string, plugin: PluginContext): () => void {
  let focus: string | null = null;
  const g = new TaskGraphView(el, {
    openMode: "current",
    onFocus: (key) => {
      focus = key;
      lastJson = "";
      void run();
    },
    onKey: (e) => {
      if (e.key !== "Escape") return false;
      if (focus) {
        focus = null;
        lastJson = "";
        void run();
      } else toEditor(el);
      return true;
    },
  });
  g.frame.classList.toggle("dim-blocked", !!plugin.settings().dim_blocked);
  let seq = 0;
  let disposed = false;
  let lastJson = "";
  const run = async () => {
    const my = ++seq;
    try {
      const r = await api.tasksGraph({ source, path: path || null, focus });
      if (disposed || my !== seq) return;
      const { ms: _ms, ...rest } = r;
      const j = JSON.stringify(rest);
      if (j === lastJson) return;
      lastJson = j;
      g.set(r);
    } catch (e) {
      if (!disposed) g.frame.replaceChildren(errorBox([(e as Error).message], "Graph error"));
    }
  };
  void run();
  const offIndex = onIndexChange(run);
  const offSettings = plugin.onSettingsChange(() => {
    g.frame.classList.toggle("dim-blocked", !!plugin.settings().dim_blocked);
    lastJson = "";
    void run();
  });
  return () => {
    disposed = true;
    offIndex();
    offSettings();
    g.destroy();
  };
}

export function renderTimelineBlock(el: HTMLElement, source: string, path: string, plugin: PluginContext): () => void {
  el.classList.add("ox-timeline-block");
  if (wantsGraph(source)) return renderGraphBlock(el, source, path, plugin);
  const s = plugin.settings();
  const tl = new Timeline(el, {
    mode: "block",
    scale: "day",
    colW: 20,
    drag: s.drag,
    arrows: s.arrows,
    dimBlocked: s.dim_blocked,
    openMode: "current",
    onEscape: () => toEditor(el),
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
