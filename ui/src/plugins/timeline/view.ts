// The Deadlines view (`ox:timeline`): the timeline in a tab of its own, for looking further
// ahead. Zoom by days, weeks or months, move through time, group into lanes, and add finished
// tasks, recurrences and scheduled-only tasks. Its settings are saved with the tab.

import { api } from "../../api";
import { onIndexChange } from "../../bus";
import type { PluginContext, ViewContext } from "../../plugins";
import { errorBox } from "../../render/tasks";
import { addDays, filterLine, rangeLabel, todayIso } from "./dates";
import { Timeline, type Scale } from "./timeline";

const SCALES: Record<Scale, { colW: number; days: number; back: number; step: number; label: string }> = {
  day: { colW: 28, days: 42, back: 7, step: 7, label: "Days" },
  week: { colW: 12, days: 126, back: 14, step: 28, label: "Weeks" },
  month: { colW: 4, days: 400, back: 45, step: 91, label: "Months" },
};
const LANES: [string, string, string][] = [
  ["tag", "Tag", "group by tags"],
  ["note", "Note", "group by filename"],
  ["folder", "Folder", "group by folder"],
  ["priority", "Priority", "group by priority"],
  ["column", "Board list", "group by heading"],
  ["none", "None", ""],
];
const LAYERS: [string, string, string][] = [
  ["done", "Finished", "Finished tasks, with a ✓ on the day they were done"],
  ["rec", "Recurrences", "Next dates of recurring tasks"],
  ["sched", "Scheduled only", "Tasks with a scheduled date and no due date"],
  ["deps", "Dependencies", "Arrows from each task to the tasks waiting for it"],
];

interface State {
  zoom: Scale;
  from: string | null;
  lanes: string;
  done: boolean;
  rec: boolean;
  sched: boolean;
  deps: boolean;
  filter: string;
}

/** The query a view state stands for (exported for tests). */
export function viewSource(s: State): string {
  const lines = [filterLine(s.filter), LANES.find((l) => l[0] === s.lanes)?.[2] ?? ""];
  if (s.done) lines.push("show done");
  if (s.rec) lines.push("show recurrences");
  if (s.sched) lines.push("show scheduled");
  lines.push(s.deps ? "show dependencies" : "hide dependencies");
  return lines.filter(Boolean).join("\n");
}

export function mountDeadlinesView(el: HTMLElement, vctx: ViewContext, plugin: PluginContext): () => void {
  const saved = vctx.state as Partial<State>;
  const defaults = plugin.settings();
  const st: State = {
    zoom: saved.zoom && saved.zoom in SCALES ? saved.zoom : ((defaults.default_zoom as Scale) ?? "week"),
    from: typeof saved.from === "string" ? saved.from : null,
    lanes: typeof saved.lanes === "string" ? saved.lanes : "tag",
    done: saved.done ?? true,
    rec: saved.rec ?? true,
    sched: saved.sched ?? false,
    deps: saved.deps ?? true,
    filter: typeof saved.filter === "string" ? saved.filter : "",
  };

  el.classList.add("ox-deadlines");
  el.innerHTML = `
    <div class="dl-toolbar">
      <span class="seg dl-zoom" role="group" aria-label="Zoom">${(Object.keys(SCALES) as Scale[]).map((z) => `<button type="button" data-zoom="${z}">${SCALES[z].label}</button>`).join("")}</span>
      <span class="seg" role="group" aria-label="Move through time">
        <button type="button" class="dl-prev" title="Earlier ([)">‹</button><button type="button" class="dl-today" title="Today (t)">Today</button><button type="button" class="dl-next" title="Later (])">›</button>
      </span>
      <span class="dl-range"></span>
      <label class="dl-field">Lanes <select class="dl-lanes">${LANES.map(([v, l]) => `<option value="${v}">${l}</option>`).join("")}</select></label>
      ${LAYERS.map(([k, l, t]) => `<label class="dl-field" title="${t}"><input type="checkbox" data-layer="${k}"> ${l}</label>`).join("")}
      <input type="search" class="dl-filter" placeholder="Filter: text, #tag or a Tasks line (/)" spellcheck="false" aria-label="Filter">
      <span class="dl-count"></span>
    </div>
    <div class="dl-body"></div>
    <div class="dl-keys"><span><kbd>j</kbd><kbd>k</kbd> select</span><span><kbd>h</kbd><kbd>l</kbd> due ∓1 day</span><span><kbd>H</kbd><kbd>L</kbd> start ∓1</span><span><kbd>Enter</kbd> edit</span><span><kbd>x</kbd> complete</span><span><kbd>o</kbd> open</span><span><kbd>[</kbd><kbd>]</kbd> earlier, later</span><span><kbd>t</kbd> today</span><span><kbd>+</kbd><kbd>-</kbd> zoom</span><span class="dl-legend"><i class="lg over"></i>late <i class="lg today"></i>today <i class="lg soon"></i>soon <i class="lg week"></i>this week <i class="lg later"></i>later</span></div>`;
  const $ = <T extends HTMLElement>(sel: string) => el.querySelector<T>(sel)!;
  const body = $<HTMLDivElement>(".dl-body");
  const filter = $<HTMLInputElement>(".dl-filter");
  const lanesSel = $<HTMLSelectElement>(".dl-lanes");

  const s = plugin.settings();
  const tl = new Timeline(body, {
    mode: "view",
    scale: st.zoom,
    colW: SCALES[st.zoom].colW,
    drag: s.drag,
    arrows: s.arrows,
    dimBlocked: s.dim_blocked,
    openMode: "tab",
    onKey: (e) => {
      if (e.key === "[") shift(-1);
      else if (e.key === "]") shift(1);
      else if (e.key === "t") today();
      else if (e.key === "+" || e.key === "=") zoom(-1);
      else if (e.key === "-") zoom(1);
      else if (e.key === "/") {
        filter.focus();
        filter.select();
      } else return false;
      return true;
    },
  });
  tl.frame.dataset.autofocus = "";

  const range = () => {
    const sc = SCALES[st.zoom];
    const from = st.from ?? addDays(todayIso(), -sc.back);
    return { from, to: addDays(from, sc.days - 1) };
  };

  let seq = 0;
  let disposed = false;
  let lastJson = "";
  const run = async () => {
    const my = ++seq;
    const rg = range();
    $(".dl-range").textContent = rangeLabel(rg.from, rg.to, false);
    try {
      const r = await api.timeline(viewSource(st), null, rg);
      if (disposed || my !== seq) return;
      const { ms: _ms, ...rest } = r;
      const j = JSON.stringify(rest);
      if (j === lastJson && !tl.localEdits) return;
      lastJson = j;
      tl.set(r);
      $(".dl-count").textContent = r.errors.length ? "" : `${r.total} task${r.total === 1 ? "" : "s"}`;
    } catch (e) {
      if (!disposed) tl.frame.replaceChildren(errorBox([(e as Error).message], "Timeline error"));
    }
  };

  const syncControls = () => {
    for (const b of el.querySelectorAll<HTMLButtonElement>("[data-zoom]")) b.setAttribute("aria-pressed", String(b.dataset.zoom === st.zoom));
    for (const c of el.querySelectorAll<HTMLInputElement>("[data-layer]")) c.checked = !!st[c.dataset.layer as "done"];
    lanesSel.value = st.lanes;
    if (document.activeElement !== filter) filter.value = st.filter;
  };
  const update = (patch: Partial<State>) => {
    Object.assign(st, patch);
    vctx.setState({ ...st });
    syncControls();
    void run();
  };
  const shift = (dir: number) => {
    const rg = range();
    update({ from: addDays(rg.from, dir * SCALES[st.zoom].step) });
  };
  const today = () => update({ from: null });
  const zoom = (dir: number) => {
    const order: Scale[] = ["day", "week", "month"];
    const z = order[Math.max(0, Math.min(2, order.indexOf(st.zoom) + dir))];
    if (z === st.zoom) return;
    tl.opts.scale = z;
    tl.opts.colW = SCALES[z].colW;
    tl.frame.scrollLeft = 0;
    update({ zoom: z, from: null });
  };

  el.addEventListener("click", (e) => {
    const t = e.target as HTMLElement;
    const z = t.closest<HTMLElement>("[data-zoom]");
    if (z) {
      const order: Scale[] = ["day", "week", "month"];
      zoom(order.indexOf(z.dataset.zoom as Scale) - order.indexOf(st.zoom));
    } else if (t.closest(".dl-prev")) shift(-1);
    else if (t.closest(".dl-next")) shift(1);
    else if (t.closest(".dl-today")) today();
  });
  el.addEventListener("change", (e) => {
    const t = e.target as HTMLInputElement;
    if (t.dataset.layer) update({ [t.dataset.layer]: t.checked } as Partial<State>);
    else if (t === (lanesSel as unknown)) update({ lanes: lanesSel.value });
  });
  let filterTimer: number | undefined;
  filter.addEventListener("input", () => {
    clearTimeout(filterTimer);
    filterTimer = window.setTimeout(() => update({ filter: filter.value }), 250);
  });
  filter.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter" || e.key === "Escape") {
      e.preventDefault();
      clearTimeout(filterTimer);
      if (e.key === "Escape" && filter.value) filter.value = "";
      update({ filter: filter.value });
      tl.frame.focus();
    }
  });

  syncControls();
  void run();
  const offIndex = onIndexChange(run);
  const offSettings = plugin.onSettingsChange(() => {
    const s = plugin.settings();
    Object.assign(tl.opts, { drag: s.drag, arrows: s.arrows, dimBlocked: s.dim_blocked });
    lastJson = "";
    void run();
  });
  return () => {
    disposed = true;
    clearTimeout(filterTimer);
    offIndex();
    offSettings();
    tl.destroy();
  };
}
