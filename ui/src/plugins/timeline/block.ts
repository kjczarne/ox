// The `timeline` code block: a deadline timeline centred on the note's date (or today), redrawn
// when the vault's tasks or the plugin's settings change. With `layout graph`, the tasks it finds
// and what they wait for, as a graph (P20); with `layout calendar`, a calendar of the note's day,
// or more (`span week`, P25).

import { EditorView } from "@codemirror/view";
import { api } from "../../api";
import { onIndexChange } from "../../bus";
import type { PluginContext } from "../../plugins";
import { errorBox } from "../../render/tasks";
import { pluginSettings } from "../../plugins";
import { DeadlineCalendar } from "./calendar";
import { type Span, SPANS, shiftSpan, spanLabel, spanRange } from "./calendar-model";
import { todayIso } from "./dates";
import { TaskGraphView } from "./graph";
import { Timeline } from "./timeline";
import { calendarSettings } from "./view";

/** What a block's source asks to be drawn as: its last `layout` line says. */
function layoutOf(source: string): string {
  const m = [...source.matchAll(/^\s*layout\s+(\w+)\s*$/gim)];
  return m.length ? m[m.length - 1][1].toLowerCase() : "timeline";
}

/** Its last `span` line, as the core reads them (which says so when one is not understood). */
function spanOf(source: string): Span {
  const m = [...source.matchAll(/^\s*span\s+(?:(?:([135])\s+days?)|(day|week|month|list)|7\s+days)\s*$/gim)];
  const l = m[m.length - 1];
  if (!l) return "day";
  return l[1] === "1" ? "day" : ((l[1] ?? l[2]?.toLowerCase() ?? "week") as Span);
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

function renderCalendarBlock(el: HTMLElement, source: string, path: string, plugin: PluginContext): () => void {
  let span = spanOf(source);
  /** The day the note is about, once the core has said. */
  let noteDay: string | null = null;
  let date: string | null = null;
  const weekStart = (): 0 | 1 => (pluginSettings("calendar").week_start === "sunday" ? 0 : 1);
  const at = () => date ?? noteDay ?? todayIso();
  const show = (d: string | null, s: Span = span) => {
    date = d;
    span = s;
    void run();
  };
  const bar = document.createElement("div");
  bar.className = "dc-blockbar";
  bar.innerHTML = `<button type="button" class="btn small" data-go="-1" title="Earlier ([)">‹</button><button type="button" class="btn small" data-go="0" title="Back to the note's day (t)">•</button><button type="button" class="btn small" data-go="1" title="Later (])">›</button><span class="dl-range"></span>`;
  bar.addEventListener("click", (e) => {
    const go = (e.target as HTMLElement).closest<HTMLElement>("[data-go]")?.dataset.go;
    if (go) show(+go ? shiftSpan(span, at(), +go) : null, +go ? span : spanOf(source));
  });
  el.append(bar);
  const cal = new DeadlineCalendar(el, {
    ...calendarSettings(plugin.settings()),
    openMode: "current",
    onShow: show,
    onSwipe: (dir) => show(shiftSpan(span, at(), dir)),
    refresh: async () => {
      void run();
      for (let p: Promise<void> | null = null; p !== latest; ) await (p = latest);
    },
    onKey: (e) => {
      const s = SPANS.find(([, , k]) => k === e.key)?.[0];
      if (s) show(cal.selected, s);
      else if (e.key === "[") show(shiftSpan(span, at(), -1));
      else if (e.key === "]") show(shiftSpan(span, at(), 1));
      else if (e.key === "t") show(null, spanOf(source));
      else if (e.key === "Escape") toEditor(el);
      else return false;
      return true;
    },
  });
  cal.frame.classList.toggle("dim-blocked", !!plugin.settings().dim_blocked);
  let seq = 0;
  let disposed = false;
  let lastJson = "";
  let latest: Promise<void> = Promise.resolve();
  const run = () => (latest = query());
  const query = async (): Promise<void> => {
    const my = ++seq;
    const shown = { span, date: at(), weekStart: weekStart() };
    try {
      const text = span === "month" ? source : `show scheduled\n${source}`;
      const r = await api.calendar(text, path || null, spanRange(span, shown.date, shown.weekStart));
      if (disposed || my !== seq) return;
      if (noteDay === null && r.note_date) {
        noteDay = r.note_date;
        // Asked for today before the note's day was known.
        if (at() !== shown.date) return void (await run());
      }
      const { ms: _ms, ...rest } = r;
      const j = JSON.stringify([shown, rest]);
      if (j === lastJson) return;
      lastJson = j;
      bar.querySelector(".dl-range")!.textContent = spanLabel(span, shown.date, shown.weekStart);
      cal.set(shown, r);
    } catch (e) {
      if (!disposed) cal.frame.replaceChildren(errorBox([(e as Error).message], "Calendar error"));
    }
  };
  void run();
  const offIndex = onIndexChange(run);
  const offSettings = plugin.onSettingsChange(() => {
    Object.assign(cal.opts, calendarSettings(plugin.settings()));
    cal.frame.classList.toggle("dim-blocked", !!plugin.settings().dim_blocked);
    lastJson = "";
    void run();
  });
  return () => {
    disposed = true;
    offIndex();
    offSettings();
    cal.destroy();
    bar.remove();
  };
}

export function renderTimelineBlock(el: HTMLElement, source: string, path: string, plugin: PluginContext): () => void {
  el.classList.add("ox-timeline-block");
  if (layoutOf(source) === "graph") return renderGraphBlock(el, source, path, plugin);
  if (layoutOf(source) === "calendar") return renderCalendarBlock(el, source, path, plugin);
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
