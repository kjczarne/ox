// The calendar plugin: a month view in a sidebar panel. Days with a daily note show dots (one
// per so many words); clicking a day opens its daily note in the active pane's current tab,
// creating it from the daily template if needed.

import { createEffect, createMemo, createSignal, For, on, onCleanup, Show } from "solid-js";
import { api } from "../../api";
import { onIndexChange } from "../../bus";
import { focusActive, notePath, openPath, refreshFiles } from "../../actions";
import { confirmModal } from "../../components/modals";
import { activeLeaf, activeTab, panelOf } from "../../layout";
import type { PluginContext, PluginSpec } from "../../plugins";
import { showPanel } from "../../sidebars";
import { notify } from "../../state";
import { dayDate, isoWeek, monthLong, todayIso, weekday } from "../timeline/dates";
import { monthGrid, monthStart, shiftMonth } from "./grid";

interface DayNote {
  path: string;
  size: number;
}

const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

function Calendar(props: { ctx: PluginContext }) {
  const settings = () => props.ctx.settings();
  const [today, setToday] = createSignal(todayIso());
  const [month, setMonth] = createSignal(monthStart(todayIso()));
  const [notes, setNotes] = createSignal<Map<string, DayNote>>(new Map());
  const weekStart = () => (settings().week_start === "sunday" ? 0 : 1) as 0 | 1;
  const weeks = createMemo(() => monthGrid(month(), weekStart()));

  let seq = 0;
  const load = async () => {
    const ws = weeks();
    const my = ++seq;
    try {
      const r = await api.dailyList(ws[0][0], ws[ws.length - 1][6]);
      if (my !== seq) return;
      setNotes(new Map(r.notes.map((n) => [n.date, { path: n.path, size: n.size }])));
      if (r.today !== today()) setToday(r.today);
    } catch {
      /* not connected: keep what is shown */
    }
  };
  createEffect(on(weeks, () => void load()));
  onCleanup(onIndexChange(() => void load()));
  // Roll over to the new day while the app stays open.
  const tick = window.setInterval(() => {
    if (todayIso() !== today()) void load();
  }, 60_000);
  onCleanup(() => clearInterval(tick));

  const openDate = createMemo(() => {
    const p = notePath();
    for (const [d, n] of notes()) if (n.path === p) return d;
    return null;
  });

  const dots = (n: DayNote | undefined) => {
    if (!n) return 0;
    const per = settings().words_per_dot;
    if (!per) return 1;
    // About six bytes a word.
    return Math.max(1, Math.min(5, Math.ceil(n.size / 6 / per)));
  };

  const pick = async (date: string, e: MouseEvent) => {
    const existing = notes().get(date);
    const mode = e.button === 1 || e.ctrlKey || e.metaKey ? "tab" : "current";
    // In the active pane, pinned or not; from the calendar's own tab, where notes open from a panel.
    const leafId = panelOf(activeTab()?.path) ? undefined : activeLeaf()?.id;
    if (existing) {
      await openPath(existing.path, { leafId, mode });
      return;
    }
    if (settings().confirm_create && !(await confirmModal(`Create the daily note for ${dayDate(date)} ${date.slice(0, 4)}?`))) {
      focusActive();
      return;
    }
    try {
      const r = await api.dailyOpen(date);
      if (r.created) await refreshFiles();
      await openPath(r.path, { leafId, mode });
      void load();
    } catch (err) {
      notify(`Could not open the daily note: ${(err as Error).message}`, "error");
    }
  };

  const header = () => WEEKDAYS.map((_, i) => WEEKDAYS[(i + weekStart()) % 7]);
  return (
    <div class="calendar" classList={{ "with-weeks": !!settings().week_numbers }}>
      <div class="cal-head">
        <span class="cal-title">
          <strong>{monthLong(month())}</strong> {month().slice(0, 4)}
        </span>
        <span class="cal-nav">
          <button type="button" title="Previous month" onClick={() => setMonth((m) => shiftMonth(m, -1))}>
            ‹
          </button>
          <button type="button" class="cal-today" title="This month" onClick={() => setMonth(monthStart(today()))}>
            Today
          </button>
          <button type="button" title="Next month" onClick={() => setMonth((m) => shiftMonth(m, 1))}>
            ›
          </button>
        </span>
      </div>
      <div class="cal-grid" role="grid" aria-label={`${monthLong(month())} ${month().slice(0, 4)}`}>
        <Show when={settings().week_numbers}>
          <span class="cal-dow cal-wk">W</span>
        </Show>
        <For each={header()}>{(d) => <span class="cal-dow">{d}</span>}</For>
        <For each={weeks()}>
          {(week) => (
            <>
              <Show when={settings().week_numbers}>
                <span class="cal-wk">{isoWeek(week[0])}</span>
              </Show>
              <For each={week}>
                {(d) => (
                  <button
                    type="button"
                    class="cal-day"
                    data-date={d}
                    classList={{
                      other: d.slice(0, 7) !== month().slice(0, 7),
                      today: d === today(),
                      open: d === openDate(),
                      "has-note": notes().has(d),
                      weekend: weekday(d) === 0 || weekday(d) === 6,
                    }}
                    title={notes().has(d) ? notes().get(d)!.path : `${dayDate(d)}: no daily note yet`}
                    onClick={(e) => void pick(d, e)}
                    onAuxClick={(e) => e.button === 1 && void pick(d, e)}
                    onMouseDown={(e) => e.button === 1 && e.preventDefault()}
                  >
                    <span class="cal-num">{+d.slice(8)}</span>
                    <span class="cal-dots">
                      <For each={Array.from({ length: dots(notes().get(d)) })}>{() => <i />}</For>
                    </span>
                  </button>
                )}
              </For>
            </>
          )}
        </For>
      </div>
    </div>
  );
}

export const calendarPlugin: PluginSpec = {
  id: "calendar",
  name: "Calendar",
  description: "A month calendar in the sidebar. Click a day to open its daily note in the active tab; Ctrl+click opens a new tab.",
  defaultEnabled: true,
  settings: [
    {
      key: "week_start",
      type: "select",
      name: "Week starts on",
      default: "monday",
      options: [
        { value: "monday", label: "Monday" },
        { value: "sunday", label: "Sunday" },
      ],
    },
    { key: "week_numbers", type: "toggle", name: "Week numbers", desc: "Show ISO week numbers beside each week.", default: true },
    { key: "confirm_create", type: "toggle", name: "Ask before creating a note", desc: "When you click a day that has no daily note yet.", default: true },
    { key: "words_per_dot", type: "number", name: "Words per dot", desc: "A day's dots grow with its note, one per so many words (up to five). 0 shows one dot for any note.", default: 250, min: 0, max: 10000, unit: "words" },
  ],
  activate(ctx) {
    ctx.registerPanel({ id: "calendar", title: "Calendar", render: () => <Calendar ctx={ctx} />, home: { side: "left", section: "bottom" } });
    ctx.registerCommand({ id: "calendar:show", title: "Show calendar", run: () => showPanel("calendar") });
  },
};
