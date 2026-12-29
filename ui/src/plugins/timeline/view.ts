// The Deadlines view (`ox:timeline`): the timeline in a tab of its own, for looking further
// ahead. Zoom by days, weeks or months, move through time, group into lanes, and add finished
// tasks, recurrences and scheduled-only tasks; or see tasks and events in a calendar of days,
// weeks or a month (P25), or the tasks and what they wait for as a graph (P20). Its settings are saved with the tab.

import { createEffect, createRoot, on } from "solid-js";
import { api } from "../../api";
import { config } from "../../state";
import { onIndexChange } from "../../bus";
import { escapeHtml } from "../../render/inline";
import type { PeopleList } from "../../types";
import { type PluginContext, pluginEnabled, pluginSettings, type ViewContext } from "../../plugins";
import { hoursText, loadLevel } from "../team/model";
import { errorBox } from "../../render/tasks";
import { openView } from "../../actions";
import { minutes } from "../../render/dateinput";
import { type CalendarOptions, DeadlineCalendar } from "./calendar";
import { calendarCount, isSpan, shiftSpan, type Span, SPANS, spanLabel, spanRange } from "./calendar-model";
import { calendarStatus } from "./calendars";
import { addDays, filterLine, labelText, rangeLabel, sourceLine, todayIso, whoLine } from "./dates";
import { TaskGraphView } from "./graph";
import { Timeline, type Scale, type TeamOverlay } from "./timeline";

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
  ["person", "Person", "group by assignee"],
  ["column", "Board list", "group by heading"],
  ["none", "None", ""],
];
/** The layers: the state's key, the label, what it shows, and its count in the core's result. */
const LAYERS: [string, string, string, "done" | "recurrences" | "scheduled" | "dependencies" | "critical" | "events" | "late"][] = [
  ["events", "Events", "Meetings and other events, from list items, notes and sections", "events"],
  ["late", "Late and soon", "Under today: open tasks past their date, and those due soon", "late"],
  ["done", "Finished", "Finished tasks, with a ✓ on the day they were done", "done"],
  ["rec", "Recurrences", "Next dates of recurring tasks", "recurrences"],
  ["sched", "Scheduled only", "Tasks with a scheduled date and no due date", "scheduled"],
  ["deps", "Dependencies", "Arrows from each task to the tasks waiting for it", "dependencies"],
  ["crit", "Critical path", "The chain of tasks that decides when the last one can finish (p)", "critical"],
];

type Layout = "timeline" | "calendar" | "graph";

interface State {
  layout: Layout;
  zoom: Scale;
  from: string | null;
  /** The calendar's span, and the date it is at; null: today. */
  span: Span;
  date: string | null;
  events?: boolean;
  late?: boolean;
  lanes: string;
  done: boolean;
  rec: boolean;
  sched: boolean;
  deps: boolean;
  /** The critical path, outlined. */
  crit?: boolean;
  /** The graph's task in focus (Alt+click, f): it and its neighbours, as deep as the settings say. */
  focus?: string | null;
  filter: string;
  /** Whose tasks: "" everyone's, "me", "team:<name>" or "person:<name>". */
  who?: string;
  /** Tasks from sources (GitHub projects), and the sources switched off. */
  src?: boolean;
  srcOff?: string[];
  /** Calendars from elsewhere switched off, by ID. */
  calOff?: string[];
}

/** The query a view state stands for (exported for tests). */
export function viewSource(s: State, sources: string[] = []): string {
  const lines = [filterLine(s.filter), whoLine(s.who), sourceLine(s.src, s.srcOff, sources), LANES.find((l) => l[0] === s.lanes)?.[2] ?? ""];
  if (s.done) lines.push("show done");
  if (s.rec) lines.push("show recurrences");
  const calendar = s.layout === "calendar";
  // In the hours and the list, what is planned for a day is always there.
  if (s.sched || (calendar && s.span !== "month")) lines.push("show scheduled");
  if (calendar && s.events === false) lines.push("hide events");
  if (calendar && s.late === false) lines.push("hide late");
  if (calendar) for (const id of s.calOff ?? []) lines.push(`hide calendar ${id}`);
  lines.push(s.deps ? "show dependencies" : "hide dependencies");
  if (s.crit) lines.push("show critical path");
  return lines.filter(Boolean).join("\n");
}

/** The calendar's options from the plugin's settings. */
export function calendarSettings(s: Record<string, any>): Pick<CalendarOptions, "drag" | "step" | "length" | "workStart" | "workEnd" | "repeatingNote"> {
  const start = minutes(s.work_start) ?? 480;
  const end = minutes(s.work_end) ?? 1080;
  return {
    drag: !!s.drag,
    step: Math.max(5, Math.min(60, Math.round(s.step) || 15)),
    length: Math.max(5, Math.round(s.event_minutes) || 30),
    workStart: start,
    workEnd: end > start ? end : 1440,
    repeatingNote: String(s.repeating_note ?? ""),
  };
}

/** The Deadlines tabs open, for commands that change what one shows. */
const open = new Set<{ isActive: () => boolean; show: (span?: Span) => void }>();
let wanted: { span?: Span; at: number } | null = null;

/** Open the Deadlines view in its calendar, in a span if one is given. */
export async function showCalendar(span?: Span) {
  wanted = { span, at: Date.now() };
  await openView("timeline");
  for (const v of open)
    if (wanted && v.isActive()) {
      wanted = null;
      v.show(span);
    }
}

export function mountDeadlinesView(el: HTMLElement, vctx: ViewContext, plugin: PluginContext): () => void {
  const saved = vctx.state as Partial<State> & { month?: unknown };
  const defaults = plugin.settings();
  const st: State = {
    layout: saved.layout === "calendar" || saved.layout === "graph" ? saved.layout : "timeline",
    // On a phone a day at a time.
    span: isSpan(saved.span) ? saved.span : window.innerWidth < 640 ? "day" : "month",
    date: typeof saved.date === "string" ? saved.date : typeof saved.month === "string" ? saved.month : null,
    events: saved.events ?? true,
    late: saved.late ?? true,
    zoom: saved.zoom && saved.zoom in SCALES ? saved.zoom : ((defaults.default_zoom as Scale) ?? "week"),
    from: typeof saved.from === "string" ? saved.from : null,
    lanes: typeof saved.lanes === "string" ? saved.lanes : "tag",
    done: saved.done ?? true,
    rec: saved.rec ?? true,
    sched: saved.sched ?? false,
    deps: saved.deps ?? true,
    crit: saved.crit ?? false,
    focus: typeof saved.focus === "string" ? saved.focus : null,
    filter: typeof saved.filter === "string" ? saved.filter : "",
    who: typeof saved.who === "string" ? saved.who : "",
    src: saved.src ?? true,
    calOff: Array.isArray(saved.calOff) ? saved.calOff.filter((x): x is string => typeof x === "string") : [],
    srcOff: Array.isArray(saved.srcOff) ? saved.srcOff.filter((x): x is string => typeof x === "string") : [],
  };
  /** The sources the last result listed. */
  let sources: { name: string; title: string; tasks: number }[] = [];
  let people: PeopleList | null = null;

  el.classList.add("ox-deadlines");
  el.innerHTML = `
    <div class="dl-toolbar">
      <span class="seg dl-layout" role="group" aria-label="Layout"><button type="button" data-layout="timeline" title="Tasks as bars in lanes (c)">Timeline</button><button type="button" data-layout="calendar" title="Days, weeks or a month, with tasks and events (c)">Calendar</button><button type="button" data-layout="graph" title="The tasks and what they wait for, as a graph (g)">Graph</button></span>
      <span class="seg dl-zoom" role="group" aria-label="Zoom">${(Object.keys(SCALES) as Scale[]).map((z) => `<button type="button" data-zoom="${z}">${SCALES[z].label}</button>`).join("")}</span>
      <span class="seg dl-span" role="group" aria-label="Days shown">${SPANS.map(([v, l, k]) => `<button type="button" data-span="${v}" title="${l} (${k})">${l}</button>`).join("")}</span>
      <span class="seg dl-time" role="group" aria-label="Move through time">
        <button type="button" class="dl-prev" title="Earlier ([)">‹</button><button type="button" class="dl-today" title="Today (t)">Today</button><button type="button" class="dl-next" title="Later (])">›</button>
      </span>
      <span class="dl-range"></span>
      <button type="button" class="btn small dl-new" title="A new event or task at the selected time (n)">+ New</button>
      <label class="dl-field dl-lanes-field">Lanes <select class="dl-lanes">${LANES.map(([v, l]) => `<option value="${v}">${l}</option>`).join("")}</select></label>
      <label class="dl-field dl-who-field">Whose <select class="dl-who"><option value="">Everyone's</option><option value="me">Mine</option></select></label>
      <span class="dl-sources" hidden><label class="dl-field dl-layer" data-tip="Tasks from sources, such as GitHub projects"><input type="checkbox" data-src-all> Sources</label><span class="dl-source-list"></span></span>
      <span class="dl-calendars" role="group" aria-label="Calendars from elsewhere" hidden></span>
      ${LAYERS.map(([k, l, t]) => `<label class="dl-field dl-layer" data-layers="${k}" data-tip="${t}"><input type="checkbox" data-layer="${k}"> ${l} <span class="dl-n" data-layer-count="${k}"></span></label>`).join("")}
      <span class="dl-focus" hidden>Around <b class="dl-focus-name"></b><button type="button" class="btn small dl-unfocus" title="Every task again (Esc)">Show all</button></span>
      <input type="search" class="dl-filter" placeholder="Filter: text, #tag or a Tasks line (/)" spellcheck="false" aria-label="Filter">
      <span class="dl-count"></span>
    </div>
    <div class="dl-body"></div>
    <div class="dl-keys dl-keys-cal"><span><kbd>h</kbd><kbd>j</kbd><kbd>k</kbd><kbd>l</kbd> day, time</span><span><kbd>Enter</kbd> its items, edit</span><span><kbd>n</kbd> new</span><span><kbd>r</kbd> when</span><span><kbd>H</kbd><kbd>L</kbd> day ∓1</span><span><kbd>J</kbd><kbd>K</kbd> later, earlier</span><span><kbd>&lt;</kbd><kbd>&gt;</kbd> shorter, longer</span><span><kbd>N</kbd> notes</span><span><kbd>x</kbd> complete</span><span><kbd>o</kbd> open</span><span><kbd>Esc</kbd> back to the days</span><span><kbd>[</kbd><kbd>]</kbd> move</span><span><kbd>t</kbd> today</span><span><kbd>1</kbd><kbd>3</kbd><kbd>5</kbd><kbd>w</kbd><kbd>m</kbd><kbd>a</kbd> days shown</span><span><kbd>c</kbd> timeline</span><span><kbd>g</kbd> graph</span><span class="dl-legend"><i class="lg over"></i>late <i class="lg today"></i>today <i class="lg soon"></i>soon <i class="lg week"></i>this week <i class="lg later"></i>later</span></div>
    <div class="dl-keys dl-keys-tl"><span><kbd>j</kbd><kbd>k</kbd> select</span><span><kbd>h</kbd><kbd>l</kbd> due ∓1 day</span><span><kbd>H</kbd><kbd>L</kbd> start ∓1</span><span><kbd>Enter</kbd> edit</span><span><kbd>x</kbd> complete</span><span><kbd>a</kbd> assign</span><span><kbd>o</kbd> open</span><span><kbd>[</kbd><kbd>]</kbd> earlier, later</span><span><kbd>t</kbd> today</span><span><kbd>+</kbd><kbd>-</kbd> zoom</span><span><kbd>c</kbd> calendar</span><span><kbd>g</kbd> graph</span><span class="dl-legend"><i class="lg over"></i>late <i class="lg today"></i>today <i class="lg soon"></i>soon <i class="lg week"></i>this week <i class="lg later"></i>later</span></div>
    <div class="dl-keys dl-keys-graph"><span><kbd>h</kbd><kbd>l</kbd> along the arrows</span><span><kbd>j</kbd><kbd>k</kbd> up and down a column</span><span><kbd>Enter</kbd> edit</span><span><kbd>x</kbd> complete</span><span><kbd>a</kbd> assign</span><span><kbd>o</kbd> open</span><span><kbd>f</kbd> or Alt+click: around it</span><span><kbd>Esc</kbd> all</span><span><kbd>p</kbd> critical path</span><span><kbd>+</kbd><kbd>-</kbd><kbd>0</kbd> zoom</span><span><kbd>g</kbd> timeline</span><span class="dl-legend"><i class="lg over"></i>late <i class="lg today"></i>today <i class="lg soon"></i>soon <i class="lg week"></i>this week <i class="lg later"></i>later</span></div>`;
  const $ = <T extends HTMLElement>(sel: string) => el.querySelector<T>(sel)!;
  const body = $<HTMLDivElement>(".dl-body");
  const filter = $<HTMLInputElement>(".dl-filter");
  const lanesSel = $<HTMLSelectElement>(".dl-lanes");
  const whoSel = $<HTMLSelectElement>(".dl-who");
  /** The person filter's options: everyone, me, each team, each person. */
  const fillWho = () => {
    const teams = people?.teams ?? [];
    const names = (people?.people ?? []).map((p) => p.name);
    const opts = [`<option value="">Everyone's</option>`, `<option value="me">Mine</option>`];
    if (teams.length) opts.push(`<optgroup label="Teams">${teams.map((t) => `<option value="team:${escapeHtml(t)}">${escapeHtml(t)}</option>`).join("")}</optgroup>`);
    if (names.length) opts.push(`<optgroup label="People">${names.map((n) => `<option value="person:${escapeHtml(n)}">${escapeHtml(n)}</option>`).join("")}</optgroup>`);
    if (st.who && ![...teams.map((t) => `team:${t}`), ...names.map((n) => `person:${n}`), "me"].includes(st.who)) opts.push(`<option value="${escapeHtml(st.who)}">${escapeHtml(st.who.replace(/^\w+:/, ""))}</option>`);
    whoSel.innerHTML = opts.join("");
    whoSel.value = st.who ?? "";
  };
  const loadPeople = () =>
    void api
      .peopleList()
      .then((l) => {
        people = l;
        fillWho();
      })
      .catch(() => {});
  /** A box for each source, once the core has said which there are. */
  const showSources = () => {
    const box = $<HTMLElement>(".dl-sources");
    box.hidden = !sources.length;
    $<HTMLInputElement>("[data-src-all]").checked = !!st.src;
    $<HTMLElement>(".dl-source-list").innerHTML =
      sources.length > 1 && st.src
        ? sources
            .map((s) => `<label class="dl-field dl-layer" title="${escapeHtml(s.name)}: ${s.tasks} tasks"><input type="checkbox" data-src="${escapeHtml(s.name)}"${st.srcOff?.includes(s.name) ? "" : " checked"}> ${escapeHtml(s.title)}</label>`)
            .join("")
        : "";
  };

  /** The calendars from elsewhere, each with a box, and a mark on one that could not be fetched. */
  let calendars: { id: string; name: string; color: string }[] = [];
  const showCalendars = () => {
    const box = $<HTMLElement>(".dl-calendars");
    const failed = new Map(calendarStatus().map((c) => [c.id, c.error]));
    // One never fetched is not in the answer, but why is worth saying.
    const all = [...calendars, ...calendarStatus().filter((c) => c.on && c.error && !calendars.some((x) => x.id === c.id))];
    box.hidden = !all.length;
    const html = all
      .map((c) => {
        const error = failed.get(c.id);
        const color = c.color && CSS.supports("color", c.color) ? c.color : "var(--accent)";
        const tip = `${c.name}: a calendar from elsewhere, only read${error ? `\nNot fetched: ${error}` : ""}`;
        return `<label class="dl-field dl-layer" title="${escapeHtml(tip)}"><input type="checkbox" data-cal="${escapeHtml(c.id)}"${st.calOff?.includes(c.id) ? "" : " checked"}> <i class="dl-cal-dot" style="background:${escapeHtml(color)}"></i>${escapeHtml(c.name)}${error ? ' <span class="dl-cal-error" aria-label="not fetched">⚠</span>' : ""}</label>`;
      })
      .join("");
    // Drawn again only when it differs, so that a box keeps the focus.
    if (html === box.dataset.drawn) return;
    const had = (document.activeElement as HTMLElement | null)?.dataset?.cal;
    box.dataset.drawn = html;
    box.innerHTML = html;
    if (had) box.querySelector<HTMLElement>(`[data-cal="${CSS.escape(had)}"]`)?.focus();
  };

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
      else if (e.key === "c") setLayout("calendar");
      else if (e.key === "g") setLayout("graph");
      else if (e.key === "p") update({ crit: !st.crit });
      else if (e.key === "+" || e.key === "=") zoom(-1);
      else if (e.key === "-") zoom(1);
      else if (e.key === "/") {
        filter.focus();
        filter.select();
      } else return false;
      return true;
    },
  });
  const weekStart = (): 0 | 1 => (pluginSettings("calendar").week_start === "sunday" ? 0 : 1);
  const date = () => st.date ?? todayIso();
  const setSpan = (span: Span) => update({ span, date: cal.selected === todayIso() ? null : cal.selected });
  const cal = new DeadlineCalendar(body, {
    openMode: "tab",
    onKey: (e) => {
      const span = SPANS.find(([, , k]) => k === e.key)?.[0];
      if (span) setSpan(span);
      else if (e.key === "[") shift(-1);
      else if (e.key === "]") shift(1);
      else if (e.key === "t") today();
      else if (e.key === "c") setLayout("timeline");
      else if (e.key === "g") setLayout("graph");
      else if (e.key === "/") {
        filter.focus();
        filter.select();
      } else return false;
      return true;
    },
    ...calendarSettings(s),
    onShow: (date, span) => update(span ? { date, span } : { date }),
    onSwipe: (dir) => shift(dir),
    refresh: () => refresh(),
  });
  cal.frame.classList.toggle("dim-blocked", !!s.dim_blocked);
  const graph = new TaskGraphView(body, {
    openMode: "tab",
    empty: "No task here waits for another, or holds one up. A task waits for another when its line names the other's ID: ⛔ id or [dependsOn:: id], with 🆔 id or [id:: id] on the other.",
    onFocus: (key) => update({ focus: key }),
    onKey: (e) => {
      if (e.key === "Escape" && st.focus) update({ focus: null });
      else if (e.key === "g") setLayout("timeline");
      else if (e.key === "c") setLayout("calendar");
      else if (e.key === "p") update({ crit: !st.crit });
      else if (e.key === "/") {
        filter.focus();
        filter.select();
      } else return false;
      return true;
    },
  });
  graph.frame.classList.toggle("dim-blocked", !!s.dim_blocked);
  /** The frame of the layout shown. */
  const frame = () => (st.layout === "calendar" ? cal.frame : st.layout === "graph" ? graph.frame : tl.frame);
  const showLayout = () => {
    el.classList.toggle("dl-calendar", st.layout === "calendar");
    el.classList.toggle("dl-graph", st.layout === "graph");
    tl.frame.hidden = st.layout !== "timeline";
    cal.frame.hidden = st.layout !== "calendar";
    graph.frame.hidden = st.layout !== "graph";
    for (const f of [tl.frame, cal.frame, graph.frame]) delete f.dataset.autofocus;
    frame().dataset.autofocus = "";
  };

  const range = () => {
    if (st.layout === "calendar") return spanRange(st.span, date(), weekStart());
    const sc = SCALES[st.zoom];
    const from = st.from ?? addDays(todayIso(), -sc.back);
    return { from, to: addDays(from, sc.days - 1) };
  };

  let seq = 0;
  let disposed = false;
  let lastJson = "";
  /** The graph: every task the filter finds that waits or is waited for, with whole chains. */
  const runGraph = async (my: number) => {
    const box = $<HTMLElement>(".dl-focus");
    try {
      const r = await api.tasksGraph({ source: viewSource({ ...st, lanes: "none" }, sources.map((x) => x.name)), path: null, focus: st.focus ?? null });
      if (disposed || my !== seq) return;
      const { ms: _ms, ...rest } = r;
      const j = `graph ${JSON.stringify(rest)}`;
      if (j === lastJson) return;
      lastJson = j;
      graph.set(r);
      const focused = st.focus ? r.nodes.find((n) => n.key === st.focus) : undefined;
      box.hidden = !focused;
      if (focused) $(".dl-focus-name").textContent = labelText(focused.description) || focused.description;
      const n = r.nodes.filter((x) => !x.outside).length;
      $(".dl-count").textContent = r.errors.length ? "" : `${n} task${n === 1 ? "" : "s"}`;
    } catch (e) {
      if (!disposed) graph.frame.replaceChildren(errorBox([(e as Error).message], "Graph error"));
    }
  };

  let latest: Promise<void> = Promise.resolve();
  const run = () => (latest = query());
  /** Ask again, and wait until what the last question found is drawn. */
  const refresh = async () => {
    void run();
    for (let p: Promise<void> | null = null; p !== latest; ) await (p = latest);
  };
  const query = async (): Promise<void> => {
    const my = ++seq;
    if (st.layout === "graph") return runGraph(my);
    $<HTMLElement>(".dl-focus").hidden = true;
    const calendar = st.layout === "calendar";
    const rg = range();
    const shown = { span: st.span, date: date(), weekStart: weekStart() };
    $(".dl-range").textContent = calendar ? spanLabel(shown.span, shown.date, shown.weekStart) : rangeLabel(rg.from, rg.to, false);
    try {
      // A calendar has no lanes: each task once.
      const source = viewSource(calendar ? { ...st, lanes: "none" } : st, sources.map((x) => x.name));
      const r = calendar ? await api.calendar(source, null, rg) : await api.timeline(source, null, rg);
      if (disposed || my !== seq) return;
      const listed = r.sources ?? [];
      if (JSON.stringify(listed.map((x) => x.name)) !== JSON.stringify(sources.map((x) => x.name))) {
        sources = listed;
        showSources();
        // The query named the sources it knew of: ask again with these.
        if (st.src && st.srcOff?.length) return void run();
      }
      sources = listed;
      calendars = r.calendars ?? [];
      showCalendars();
      const { ms: _ms, ...rest } = r;
      const j = `${st.layout} ${calendar ? JSON.stringify(shown) : ""} ${JSON.stringify(rest)}`;
      if (j === lastJson && !tl.localEdits) {
        // The same timeline, but forecasts can change without it (an estimate), and an earlier
        // run's overlay was dropped for this one.
        if (!calendar) void overlay(my, rg);
        return;
      }
      lastJson = j;
      let n = r.total;
      let events = 0;
      if (calendar) {
        cal.set(shown, r);
        ({ tasks: n, events } = calendarCount(cal.items, cal.counted));
      } else {
        tl.set(r);
        void overlay(my, rg);
      }
      $(".dl-count").textContent = r.errors.length ? "" : `${n} task${n === 1 ? "" : "s"}${events ? `, ${events} event${events === 1 ? "" : "s"}` : ""}`;
      showLayers(r.layers);
    } catch (e) {
      if (!disposed) (calendar ? cal.frame : tl.frame).replaceChildren(errorBox([(e as Error).message], "Timeline error"));
    }
  };

  /** With lanes by person and the Team plugin on: forecast marks and each lane's load. */
  const overlay = async (my: number, rg: { from: string; to: string }) => {
    if (st.lanes !== "person" || !pluginEnabled("team")) return tl.setTeam(null);
    try {
      const weeks = Math.ceil((Date.parse(rg.to) - Date.parse(rg.from)) / (7 * 86400000)) + 2;
      const [f, l] = await Promise.all([api.teamForecasts(), api.teamLoad({ from: rg.from, weeks })]);
      if (disposed || my !== seq) return;
      const capacity: TeamOverlay["capacity"] = {};
      for (const row of l.rows)
        capacity[row.name] = row.cells.map((c, i) => ({
          start: l.columns[i].start,
          end: l.columns[i].end,
          level: loadLevel(c),
          text: `${hoursText(c.load)}h of ${hoursText(c.capacity)}h`,
        }));
      tl.setTeam({ finishes: f.finishes, capacity });
    } catch {
      tl.setTeam(null);
    }
  };

  /** Each layer's count beside its box; a layer with nothing in the range is dimmed and says so. */
  const showLayers = (counts: Partial<Record<(typeof LAYERS)[number][3], number>> | undefined) => {
    for (const [k, , tip, key] of LAYERS) {
      const n = counts?.[key] ?? 0;
      const label = el.querySelector<HTMLElement>(`[data-layer-count="${k}"]`)!;
      label.textContent = counts ? String(n) : "";
      const field = label.closest<HTMLElement>(".dl-layer")!;
      field.classList.toggle("empty", !!counts && n === 0);
      field.title = counts && n === 0 ? `${tip}: none in this range` : `${tip}: ${n} in this range`;
    }
  };
  const syncControls = () => {
    for (const b of el.querySelectorAll<HTMLButtonElement>("[data-layout]")) b.setAttribute("aria-pressed", String(b.dataset.layout === st.layout));
    for (const b of el.querySelectorAll<HTMLButtonElement>("[data-span]")) b.setAttribute("aria-pressed", String(b.dataset.span === st.span));
    el.classList.toggle("dl-hours", st.layout === "calendar" && st.span !== "month");
    for (const b of el.querySelectorAll<HTMLButtonElement>("[data-zoom]")) b.setAttribute("aria-pressed", String(b.dataset.zoom === st.zoom));
    for (const c of el.querySelectorAll<HTMLInputElement>("[data-layer]")) c.checked = !!st[c.dataset.layer as "done"];
    lanesSel.value = st.lanes;
    whoSel.value = st.who ?? "";
    showSources();
    showCalendars();
    if (document.activeElement !== filter) filter.value = st.filter;
  };
  // A filter typed in the last moment, not applied yet: any other change takes it along, as
  // drawing the controls again would put the box back to the filter in use.
  let filterTimer: number | undefined;
  let filterPending = false;
  const update = (patch: Partial<State>) => {
    if (filterPending) {
      filterPending = false;
      clearTimeout(filterTimer);
      if (!("filter" in patch)) patch = { ...patch, filter: filter.value };
    }
    Object.assign(st, patch);
    vctx.setState({ ...st });
    syncControls();
    void run();
  };
  const shift = (dir: number) => {
    if (st.layout === "calendar") return update({ date: shiftSpan(st.span, date(), dir) });
    const rg = range();
    update({ from: addDays(rg.from, dir * SCALES[st.zoom].step) });
  };
  const today = () => {
    if (st.layout === "calendar") {
      cal.today();
      return update({ date: null });
    }
    update({ from: null });
  };
  const setLayout = (layout: Layout) => {
    if (layout === st.layout) return;
    st.layout = layout;
    showLayout();
    frame().focus();
    update({});
  };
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
    const lay = t.closest<HTMLElement>("[data-layout]");
    const span = t.closest<HTMLElement>("[data-span]")?.dataset.span;
    if (lay) setLayout(lay.dataset.layout as Layout);
    else if (span) {
      setSpan(span as Span);
      cal.frame.focus();
    } else if (t.closest(".dl-new")) void cal.create();
    else if (z) {
      const order: Scale[] = ["day", "week", "month"];
      zoom(order.indexOf(z.dataset.zoom as Scale) - order.indexOf(st.zoom));
    } else if (t.closest(".dl-prev")) shift(-1);
    else if (t.closest(".dl-next")) shift(1);
    else if (t.closest(".dl-today")) today();
    else if (t.closest(".dl-unfocus")) {
      update({ focus: null });
      graph.frame.focus();
    }
  });
  el.addEventListener("change", (e) => {
    const t = e.target as HTMLInputElement;
    if (t.dataset.layer) update({ [t.dataset.layer]: t.checked } as Partial<State>);
    else if (t === (lanesSel as unknown)) update({ lanes: lanesSel.value });
    else if (t === (whoSel as unknown)) update({ who: whoSel.value });
    else if (t.dataset.srcAll != null) update({ src: t.checked });
    else if (t.dataset.cal) {
      const off = new Set(st.calOff ?? []);
      if (t.checked) off.delete(t.dataset.cal);
      else off.add(t.dataset.cal);
      update({ calOff: [...off] });
    } else if (t.dataset.src) {
      const off = new Set(st.srcOff ?? []);
      if (t.checked) off.delete(t.dataset.src);
      else off.add(t.dataset.src);
      update({ srcOff: [...off] });
    }
  });
  filter.addEventListener("input", () => {
    clearTimeout(filterTimer);
    filterPending = true;
    filterTimer = window.setTimeout(() => update({ filter: filter.value }), 250);
  });
  filter.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter" || e.key === "Escape") {
      e.preventDefault();
      clearTimeout(filterTimer);
      if (e.key === "Escape" && filter.value) filter.value = "";
      update({ filter: filter.value });
      frame().focus();
    }
  });

  const show = (span?: Span) => {
    const patch: Partial<State> = span ? { span, date: null } : {};
    if (span) cal.today();
    st.layout = "calendar";
    showLayout();
    frame().focus();
    update(patch);
  };
  const instance = { isActive: () => vctx.isActive(), show };
  open.add(instance);
  // Opened for the calendar, by its command.
  if (wanted && Date.now() - wanted.at < 5000) {
    st.layout = "calendar";
    if (wanted.span) Object.assign(st, { span: wanted.span, date: null });
    vctx.setState({ ...st });
    wanted = null;
  }
  showLayout();
  syncControls();
  loadPeople();
  void run();
  const offIndex = onIndexChange(run);
  const offSettings = plugin.onSettingsChange(() => {
    const s = plugin.settings();
    Object.assign(tl.opts, { drag: s.drag, arrows: s.arrows, dimBlocked: s.dim_blocked });
    Object.assign(cal.opts, calendarSettings(s));
    cal.frame.classList.toggle("dim-blocked", !!s.dim_blocked);
    graph.frame.classList.toggle("dim-blocked", !!s.dim_blocked);
    lastJson = "";
    void run();
  });
  // The roster is in the settings: read it again when they change.
  const offPeople = createRoot((dispose) => {
    createEffect(on(() => config()?.people, loadPeople, { defer: true }));
    createEffect(on(calendarStatus, showCalendars, { defer: true }));
    return dispose;
  });
  return () => {
    open.delete(instance);
    offPeople();
    disposed = true;
    clearTimeout(filterTimer);
    offIndex();
    offSettings();
    tl.destroy();
    cal.destroy();
    graph.destroy();
  };
}
