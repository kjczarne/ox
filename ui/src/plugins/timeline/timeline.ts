// Drawing a timeline and handling input on it: used by the `timeline` block and the Deadlines
// view. Rows are a grid of absolutely placed bars on a shared background (weekends, month lines,
// today), with an SVG layer for dependency arrows. Changes (drag, keys) are written through
// tasks.set_fields one at a time, drawn at once, and confirmed when the index reports back.

import { host, type OpenMode } from "../../render/host";
import { resolveDates } from "../../render/dateinput";
import { errorBox } from "../../render/tasks";
import { escapeHtml } from "../../render/inline";
import { colorOf, initials } from "../../people";
import { config } from "../../state";
import { api } from "../../api";
import { nextStatus, pushMode, setTaskFields } from "../../taskedit";
import type { TaskFields, TimelineResult, TimelineRow } from "../../types";
import { addDays, badge, dayDate, dayNum, dayOfMonth, diffDays, isoWeek, labelText, monthLong, monthShort, rangeLabel, shortDate, weekday } from "./dates";

export type Scale = "day" | "week" | "month";

export interface TimelineOptions {
  mode: "block" | "view";
  scale: Scale;
  /** Column width in the view (blocks fit their width). */
  colW: number;
  drag: boolean;
  arrows: boolean;
  dimBlocked: boolean;
  /** Where Ctrl/Cmd-click and `o` open a task's note. */
  openMode: OpenMode;
  /** Keys the host handles first ([, ], t, + and - in the view). */
  onKey?: (e: KeyboardEvent) => boolean;
  onEscape?: () => void;
}

const LANE_H = 24;

/** What the Team plugin adds with lanes by person: each task's forecast finish, by its key, and
 * each person's load week by week, drawn as a strip on their lane. */
export interface TeamOverlay {
  finishes: Record<string, { finish: string | null; at_risk: boolean }>;
  capacity: Record<string, { start: string; end: string; level: string; text: string }[]>;
}

function headH(o: TimelineOptions) {
  return o.mode === "view" && o.scale === "day" ? 42 : 36;
}
function rowH(o: TimelineOptions) {
  return o.mode === "view" ? 28 : 26;
}

export class Timeline {
  readonly frame: HTMLDivElement;
  private later: HTMLDivElement | null = null;
  private result: TimelineResult | null = null;
  private rows = new Map<string, TimelineRow>();
  private order: string[] = [];
  private sel: string | null = null;
  private colW = 20;
  private queue: Promise<unknown> = Promise.resolve();
  private justDragged = false;
  private dragging = false;
  private pending: TimelineResult | null = null;
  /** Set when a change was drawn before the index reported it: the next result must be drawn
   * even if it equals the last one received. */
  localEdits = false;
  private ro: ResizeObserver;
  private lastWidth = 0;
  private team: TeamOverlay | null = null;

  constructor(
    readonly root: HTMLElement,
    public opts: TimelineOptions,
  ) {
    this.frame = document.createElement("div");
    this.frame.className = `ox-tl-frame ox-tl-${opts.mode}`;
    this.frame.tabIndex = 0;
    this.frame.setAttribute("role", "grid");
    this.frame.setAttribute("aria-label", opts.mode === "view" ? "Deadlines" : "Deadline timeline");
    root.append(this.frame);
    if (opts.mode === "block") {
      this.later = document.createElement("div");
      this.later.className = "ox-tl-later";
      root.append(this.later);
      this.later.addEventListener("click", (e) => this.onClick(e));
      this.later.addEventListener("auxclick", (e) => this.onAuxClick(e));
      this.later.addEventListener("keydown", (e) => {
        const chip = (e.target as HTMLElement).closest<HTMLElement>(".ox-tl-chip");
        if (chip && e.key === "Enter") this.edit(chip.dataset.key!);
      });
    }
    this.frame.addEventListener("click", (e) => this.onClick(e));
    this.frame.addEventListener("auxclick", (e) => this.onAuxClick(e));
    this.frame.addEventListener("mousedown", (e) => e.button === 1 && e.preventDefault());
    this.frame.addEventListener("keydown", (e) => this.onKey(e));
    this.frame.addEventListener("pointerdown", (e) => this.onPointerDown(e));
    this.frame.addEventListener("focus", () => {
      if (!this.sel && this.order.length) this.select(this.order[0], false);
    });
    this.ro = new ResizeObserver(() => {
      const w = this.frame.clientWidth;
      if (this.opts.mode === "block" && w && w !== this.lastWidth) {
        this.lastWidth = w;
        this.render();
      }
    });
    this.ro.observe(this.frame);
  }

  destroy() {
    this.ro.disconnect();
  }

  setOptions(patch: Partial<TimelineOptions>) {
    Object.assign(this.opts, patch);
    this.render();
  }

  set(r: TimelineResult) {
    // Never redraw under a bar being dragged; apply the result when it is dropped.
    if (this.dragging) {
      this.pending = r;
      return;
    }
    this.result = r;
    this.localEdits = false;
    this.render();
  }

  /** The Team plugin's forecast marks and capacity strips (null: none). */
  setTeam(t: TeamOverlay | null) {
    if (JSON.stringify(t) === JSON.stringify(this.team)) return;
    this.team = t;
    this.render();
  }

  get selected(): TimelineRow | undefined {
    return this.sel ? this.rows.get(this.sel) : undefined;
  }

  /** Scroll so a date is near the left of the visible track (the view). */
  scrollToDate(iso: string) {
    const r = this.result;
    if (!r) return;
    const x = diffDays(r.from, iso) * this.colW;
    this.frame.scrollLeft = Math.max(0, x - 3 * this.colW - 40);
  }

  // -------------------------------------------------------------------------------------------
  // Drawing

  render() {
    const r = this.result;
    const o = this.opts;
    if (!r) return;
    this.rows.clear();
    this.order = [];
    if (r.errors.length) {
      this.frame.replaceChildren(errorBox(r.errors, "Timeline error"));
      if (this.later) this.later.replaceChildren();
      return;
    }
    const width = this.frame.clientWidth;
    if (o.mode === "block" && !width) return; // drawn once it has a size
    const days = diffDays(r.from, r.to) + 1;
    const labelW = o.mode === "view" ? 250 : Math.round(Math.min(260, Math.max(140, width * 0.32)));
    this.colW = o.mode === "view" ? o.colW : Math.max(14, Math.floor((width - labelW - 2) / days));
    const cw = this.colW;
    const track = days * cw;
    const HH = headH(o);
    const RH = rowH(o);
    const reference = r.reference;
    const x = (iso: string) => diffDays(r.from, iso);
    const parts: string[] = [];

    // Header ticks
    let ticks = "";
    for (let i = 0; i < days; i++) {
      const d = addDays(r.from, i);
      const isRef = d === reference;
      if (o.scale === "day") {
        const wl = "SMTWTFS"[weekday(d)];
        ticks += `<div class="tl-tick${isRef ? " now" : ""}" style="left:${i * cw}px;width:${cw}px"><b>${wl}</b>${dayOfMonth(d)}</div>`;
        if (o.mode === "view" && (i === 0 || dayOfMonth(d) === 1)) ticks += `<div class="tl-month" style="left:${i * cw + 3}px">${monthLong(d)} ${d.slice(0, 4)}</div>`;
      } else if (o.scale === "week" && weekday(d) === 1) {
        ticks += `<div class="tl-tick wide" style="left:${i * cw}px;width:${7 * cw}px"><b>${shortDate(d)}</b>W${isoWeek(d)}</div>`;
      } else if (o.scale === "month" && dayOfMonth(d) === 1) {
        ticks += `<div class="tl-tick wide" style="left:${i * cw}px;width:${30 * cw}px"><b>${monthShort(d)}</b>${d.slice(0, 4)}</div>`;
      }
    }
    parts.push(
      `<div class="tl-row tl-head" style="height:${HH}px"><div class="tl-label">${escapeHtml(rangeLabel(r.from, r.to, o.mode === "block"))}</div><div class="tl-track">${ticks}</div></div>`,
    );

    // Rows
    const ypos = new Map<string, number>();
    let y = HH;
    const showLanes = r.lanes.length > 1 || (r.lanes[0]?.name ?? "") !== "";
    for (const lane of r.lanes) {
      if (showLanes) {
        // A person's load, week by week, as a strip on their lane.
        let strip = "";
        for (const w of this.team?.capacity[lane.name] ?? []) {
          const a = Math.max(0, x(w.start));
          const b = Math.min(days - 1, x(w.end));
          if (b < a) continue;
          strip += `<div class="tl-cap lv-${escapeHtml(w.level)}" style="left:${a * cw}px;width:${(b - a + 1) * cw}px" title="${escapeHtml(`Week of ${dayDate(w.start)}: ${w.text}`)}"></div>`;
        }
        parts.push(`<div class="tl-row tl-lane" style="height:${LANE_H}px"><div class="tl-label">${escapeHtml(lane.name || "Other")}</div><div class="tl-track">${strip}</div></div>`);
        y += LANE_H;
      }
      for (const row of lane.rows) {
        if (!this.rows.has(row.key)) {
          this.rows.set(row.key, row);
          this.order.push(row.key);
          ypos.set(row.key, y + RH / 2);
        }
        parts.push(this.rowHtml(row, r, days, RH));
        y += RH;
      }
    }
    if (!this.order.length) {
      parts.push(
        `<div class="tl-row tl-empty" style="height:${RH + 6}px"><div class="tl-label">${o.mode === "view" ? "No tasks with dates in this range." : "No open tasks with due dates up to this date."}</div><div class="tl-track"></div></div>`,
      );
      y += RH + 6;
    }

    // Background: weekends, month starts, the reference day and today
    let bg = "";
    for (let i = 0; i < days; i++) {
      const d = addDays(r.from, i);
      const we = cw >= 6 && (weekday(d) === 0 || weekday(d) === 6);
      const mo = dayOfMonth(d) === 1 && i > 0;
      if (we || mo) bg += `<div class="tl-col${we ? " we" : ""}${mo ? " mo" : ""}" style="left:${i * cw}px;width:${cw}px"></div>`;
    }
    // A source's iterations, as bands behind the bars, when its tasks are shown.
    const shown = new Set([...this.rows.values()].map((row) => row.source).filter(Boolean));
    const bands = new Map<string, { title: string; start: string; end: string }>();
    for (const src of r.sources ?? []) if (shown.has(src.name)) for (const it of src.iterations ?? []) bands.set(`${it.start} ${it.title}`, it);
    [...bands.values()]
      .sort((p, q) => p.start.localeCompare(q.start))
      .forEach((it, i) => {
        const a = Math.max(0, x(it.start));
        const b = Math.min(days - 1, x(it.end));
        if (b < a) return;
        bg += `<div class="tl-iter${i % 2 ? " alt" : ""}" style="left:${a * cw}px;width:${(b - a + 1) * cw}px" title="${escapeHtml(`${it.title}: ${dayDate(it.start)} to ${dayDate(it.end)}`)}"><span>${escapeHtml(it.title)}</span></div>`;
      });
    const refX = x(reference);
    if (refX >= 0 && refX < days) bg += `<div class="tl-now" style="left:${refX * cw + cw / 2}px" title="${dayDate(reference)}"></div>`;
    const todayX = x(r.today);
    if (r.today !== reference && todayX >= 0 && todayX < days) bg += `<div class="tl-now today" style="left:${todayX * cw + cw / 2}px" title="Today"></div>`;

    // Dependency arrows
    let svg = "";
    if (o.arrows && r.options.show_dependencies && r.edges.length) {
      const paths: string[] = [];
      for (const e of r.edges) {
        const a = this.rows.get(e.from);
        const b = this.rows.get(e.to);
        const y1 = ypos.get(e.from);
        const y2 = ypos.get(e.to);
        if (!a || !b || y1 == null || y2 == null) continue;
        const x1 = labelW + Math.min(days, Math.max(0, x(a.to) + 1)) * cw - 2;
        const x2 = labelW + Math.min(days, Math.max(0, x(b.from))) * cw + 1;
        const h = x1 + 6;
        // Detours stay right of the labels.
        const back = Math.max(labelW + 2, x2 - 9);
        const d =
          x2 - 6 >= h ? `M${x1} ${y1} H${h} V${y2} H${x2 - 1}` : `M${x1} ${y1} H${h} V${y1 + (y2 > y1 ? RH / 2 : -RH / 2)} H${back} V${y2} H${x2 - 1}`;
        const title = `${labelText(b.description)} waits for ${labelText(a.description)}${e.conflict ? " (starts before it is due)" : ""}`;
        paths.push(
          `<g class="${[e.conflict ? "conflict" : "", e.critical ? "critical" : ""].filter(Boolean).join(" ")}"><title>${escapeHtml(title)}</title><path d="${d}"/><polygon points="${x2 - 6},${y2 - 3.5} ${x2},${y2} ${x2 - 6},${y2 + 3.5}"/></g>`,
        );
      }
      if (paths.length) svg = `<svg class="tl-deps" width="${labelW + track}" height="${y}" aria-hidden="true">${paths.join("")}</svg>`;
    }

    const cls = ["tl", o.drag ? "draggable" : "", o.dimBlocked ? "dim-blocked" : "", `scale-${o.scale}`].join(" ");
    this.frame.innerHTML = `<div class="${cls}" style="--label:${labelW}px;--track:${track}px;width:${labelW + track}px"><div class="tl-bg" style="top:${HH}px;height:${y - HH}px">${bg}</div>${parts.join("")}${svg}</div>`;
    if (this.sel && !this.rows.has(this.sel)) this.sel = null;
    if (this.sel) this.markSelected();

    if (this.later) {
      if (!r.later.length) this.later.replaceChildren();
      else {
        for (const t of r.later) this.rows.set(t.key, t);
        const chips = r.later
          .map((t) => `<span class="ox-tl-chip lv-${t.level}" role="button" tabindex="0" data-key="${escapeHtml(t.key)}" title="${escapeHtml(labelText(t.description))} · due ${dayDate(t.to)}">${escapeHtml(labelText(t.description))} <span class="when">${shortDate(t.to)}</span></span>`)
          .join("");
        const more = r.later_total > r.later.length ? `<span class="ox-tl-more">and ${r.later_total - r.later.length} more</span>` : "";
        this.later.innerHTML = `<span class="ox-tl-later-head">Further out:</span>${chips}${more}`;
      }
    }
  }

  private rowHtml(row: TimelineRow, r: TimelineResult, days: number, RH: number): string {
    const cw = this.colW;
    const x = (iso: string) => diffDays(r.from, iso);
    const done = row.level === "done";
    let marks = "";
    const a0 = x(row.from);
    const b0 = x(row.to);
    const title = (s: string) => `title="${escapeHtml(s)}"`;
    if (row.scheduled_only) {
      if (a0 >= 0 && a0 < days) marks += `<div class="tl-bar sched" data-key="${escapeHtml(row.key)}" style="left:${a0 * cw + cw / 2}px" ${title(`Scheduled ${dayDate(row.from)}`)}></div>`;
    } else if (b0 >= 0 && a0 < days || b0 < 0 && !done) {
      // Before the window: a stub at its left edge, as the daily-note script drew it.
      const a = Math.max(0, a0);
      const b = Math.min(days - 1, Math.max(0, b0));
      const point = a0 === b0 || b0 < 0;
      const cls = ["tl-bar", point ? "point" : "", a0 < 0 ? "clip-l" : "", b0 > days - 1 ? "clip-r" : "", done ? "done" : ""].filter(Boolean).join(" ");
      const span = a0 === b0 ? `Due ${dayDate(row.to)}` : `${row.from === row.start ? "Start" : "Scheduled"} ${dayDate(row.from)} → due ${dayDate(row.to)} (${b0 - a0 + 1} days)`;
      const style = point ? `left:${b * cw + cw / 2}px` : `left:${a * cw + 2}px;width:${Math.max(4, (b - a + 1) * cw - 4)}px`;
      marks += `<div class="${cls}" data-key="${escapeHtml(row.key)}" style="${style}" ${title(span)}></div>`;
    }
    // Days late so far
    if (!done && !row.scheduled_only && row.to < r.today) {
      const la = Math.max(0, x(row.to) + 1);
      const lb = Math.min(days - 1, x(r.today));
      if (lb >= la) marks += `<div class="tl-late" style="left:${la * cw}px;width:${(lb - la + 1) * cw}px"></div>`;
    }
    if (done && row.done) {
      const dx = x(row.done);
      if (dx >= 0 && dx < days) marks += `<div class="tl-mark check" style="left:${dx * cw + cw / 2}px" ${title(`Done ${dayDate(row.done)}`)}>✓</div>`;
    }
    // The forecast finish (lanes by person), with a dashed tail when it is after the due date.
    const fc = this.team?.finishes[row.key];
    if (fc?.finish && !done) {
      const fx = x(fc.finish);
      if (fc.finish > row.to && !row.scheduled_only) {
        const ta = Math.max(0, x(row.to) + 1);
        const tb = Math.min(days - 1, fx);
        if (tb >= ta) marks += `<div class="tl-tail" style="left:${ta * cw}px;width:${(tb - ta + 1) * cw}px"></div>`;
      }
      if (fx >= 0 && fx < days) marks += `<div class="tl-mark forecast${fc.at_risk ? " risk" : ""}" style="left:${fx * cw + cw / 2}px" ${title(`Forecast done ${dayDate(fc.finish)}${fc.at_risk ? ": after its due date" : ""}`)}>◆</div>`;
    }
    for (const occ of row.occurrences) {
      const ox = x(occ);
      if (ox >= 0 && ox < days) marks += `<div class="tl-mark ghost" style="left:${ox * cw + cw / 2}px" ${title(`Repeats: ${dayDate(occ)}`)}></div>`;
    }
    const blocked = row.blocked_by.length > 0;
    const who = row.assignees ?? [];
    const tip = [
      labelText(row.description),
      row.item?.reference ? `${row.path} · ${row.item.reference}` : row.path.replace(/\.md$/, ""),
      who.length ? `For ${who.join(", ")}` : "",
      row.estimate ? `Estimate ${row.estimate}` : "",
      blocked ? `Waiting for: ${row.blocked_by.map(labelText).join(", ")}` : "",
    ]
      .filter(Boolean)
      .join("\n");
    const people = config()?.people;
    const whoHtml = who.map((a) => `<span class="tl-who" style="--person:${escapeHtml(colorOf(a, people))}">${escapeHtml(initials(a))}</span>`).join("");
    const cls = ["tl-row", "tl-task", `lv-${row.level}`, blocked ? "blocked" : "", row.status_type === "IN_PROGRESS" ? "in-progress" : "", row.critical ? "critical" : ""].filter(Boolean).join(" ");
    return `<div class="${cls}" data-key="${escapeHtml(row.key)}" role="row" style="height:${RH}px"><div class="tl-label" ${title(tip)}>${blocked ? '<span class="tl-blocked" aria-label="blocked">⛔</span>' : ""}<span class="tl-text">${escapeHtml(labelText(row.description) || row.description)}</span>${whoHtml}${row.source ? '<span class="tl-source" aria-label="from a source">⧉</span>' : ""}${row.board_lane ? `<span class="tl-board-lane" title="On the board ${escapeHtml(row.path.replace(/\.md$/, ""))}, in ${escapeHtml(row.board_lane)}">${escapeHtml(row.board_lane)}</span>` : ""}<span class="tl-badge">${escapeHtml(badge(row))}</span></div><div class="tl-track">${marks}</div></div>`;
  }

  // -------------------------------------------------------------------------------------------
  // Selection and input

  private markSelected() {
    for (const el of this.frame.querySelectorAll(".tl-task.sel")) el.classList.remove("sel");
    if (!this.sel) return;
    for (const el of this.frame.querySelectorAll<HTMLElement>(".tl-task")) if (el.dataset.key === this.sel) el.classList.add("sel");
  }

  select(key: string | null, scroll = true) {
    this.sel = key;
    this.markSelected();
    if (scroll && key) {
      const el = [...this.frame.querySelectorAll<HTMLElement>(".tl-task")].find((e) => e.dataset.key === key);
      el?.querySelector<HTMLElement>(".tl-label")?.scrollIntoView({ block: "nearest" });
    }
  }

  private open(key: string, mode: OpenMode = this.opts.openMode) {
    const row = this.rows.get(key);
    if (row?.source) {
      // A task from a source: the item on the web.
      if (row.item?.url) window.open(row.item.url, "_blank", "noopener");
    } else if (row) host.open(row.path, { line: row.line, mode });
  }

  /** The middle button on a task or chip: its note in a new tab. */
  private onAuxClick(e: MouseEvent) {
    if (e.button !== 1) return;
    const el = (e.target as HTMLElement).closest<HTMLElement>(".tl-task, .ox-tl-chip");
    if (!el?.dataset.key) return;
    e.preventDefault();
    this.open(el.dataset.key, "tab");
  }

  private edit(key: string, focus?: "start" | "due") {
    const row = this.rows.get(key);
    if (!row) return;
    host.editTask({ ...row, priority: row.priority }, focus);
  }

  private onClick(e: MouseEvent) {
    if (this.justDragged) return;
    const el = (e.target as HTMLElement).closest<HTMLElement>(".tl-task, .ox-tl-chip");
    if (!el?.dataset.key) return;
    e.preventDefault();
    e.stopPropagation();
    const key = el.dataset.key;
    if (el.classList.contains("tl-task")) this.select(key, false);
    if (e.ctrlKey || e.metaKey) this.open(key);
    else this.edit(key);
  }

  private onKey(e: KeyboardEvent) {
    if (e.target !== this.frame || e.ctrlKey || e.metaKey || e.altKey) return;
    if (this.opts.onKey?.(e)) {
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    const i = this.sel ? this.order.indexOf(this.sel) : -1;
    const row = this.selected;
    let handled = true;
    switch (e.key) {
      case "j":
      case "ArrowDown":
        if (this.order.length) this.select(this.order[Math.min(this.order.length - 1, i + 1)]);
        break;
      case "k":
      case "ArrowUp":
        if (this.order.length) this.select(this.order[Math.max(0, i - 1)]);
        break;
      case "g":
        if (this.order.length) this.select(this.order[0]);
        break;
      case "G":
        if (this.order.length) this.select(this.order[this.order.length - 1]);
        break;
      case "l":
      case "ArrowRight":
        if (row) this.nudge(row, "end", 1);
        break;
      case "h":
      case "ArrowLeft":
        if (row) this.nudge(row, "end", -1);
        break;
      case "L":
        if (row) this.nudge(row, "start", 1);
        break;
      case "H":
        if (row) this.nudge(row, "start", -1);
        break;
      case "Enter":
      case "e":
        if (row) this.edit(row.key);
        break;
      case "x":
        if (row) this.toggle(row);
        break;
      case "a":
        if (row) host.command("task:assign", row);
        break;
      case "o":
        if (row) this.open(row.key);
        break;
      case "Escape":
        if (this.opts.onEscape) this.opts.onEscape();
        else handled = false;
        break;
      default:
        handled = false;
    }
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  }

  // -------------------------------------------------------------------------------------------
  // Changes

  /** The field a bar's start stands for. */
  private startField(row: TimelineRow): "start" | "scheduled" {
    const pref = this.result?.options.bar_from;
    if (pref === "scheduled") return "scheduled";
    if (pref === "start") return "start";
    if (row.start && row.start === row.from) return "start";
    if (row.scheduled && row.scheduled === row.from) return "scheduled";
    return "start";
  }

  /** Move a date by `n` days. The new date is worked out when the change runs, from the task as
   * the changes before it left it, so keys pressed faster than the writes all count. */
  private nudge(row: TimelineRow, which: "start" | "end", n: number) {
    if (row.level === "done") {
      host.notify("That task is finished; reopen it (x) to move it.", "info");
      return;
    }
    this.changeWith(row, (row) => {
      if (row.scheduled_only) return { fields: { scheduled: addDays(row.scheduled!, n) }, what: `Scheduled ${dayDate(addDays(row.scheduled!, n))}` };
      if (which === "end") {
        const due = addDays(row.to, n);
        return { fields: { due }, what: `Due ${dayDate(due)}` };
      }
      if (row.from === row.to && !row.start && !row.scheduled) {
        if (n > 0) return null;
        const start = addDays(row.to, -1);
        return { fields: { start }, what: `Start ${dayDate(start)}` };
      }
      const field = this.startField(row);
      const next = addDays(row[field] ?? row.from, n);
      if (next > row.to) {
        host.notify("The start can't move past the due date.", "info");
        return null;
      }
      return { fields: { [field]: next }, what: `${field === "start" ? "Start" : "Scheduled"} ${dayDate(next)}` };
    });
  }

  private toggle(row: TimelineRow) {
    const status = nextStatus(row.status);
    this.change(row, { status }, row.level === "done" ? "Reopened" : "Completed");
  }

  /** Write a change after earlier ones finish, so each uses the line as the last one left it.
   * `push: false` (Shift+drag) moves this task alone, whatever the setting. */
  change(row: TimelineRow, fields: TaskFields, what: string, opts: { push?: boolean } = {}) {
    this.changeWith(row, () => ({ fields, what }), opts);
  }

  /** The same, with the change worked out from the task as it is when its turn comes. */
  private changeWith(row: TimelineRow, make: (cur: TimelineRow) => { fields: TaskFields; what: string } | null, opts: { push?: boolean } = {}) {
    this.queue = this.queue.then(async () => {
      const cur = this.rows.get(row.key) ?? row;
      const made = make(cur);
      if (!made) return;
      const { fields, what } = made;
      const r = await setTaskFields(cur, fields, what, opts);
      if (!r || r.lines.length !== 1) return;
      // Draw the change now; the index catches up a moment later.
      Object.assign(cur, { raw: r.lines[0], line: r.line });
      for (const k of ["start", "scheduled", "due"] as const) if (k in fields) (cur as any)[k] = fields[k] ?? null;
      // A date counted from another (`due-2d`) follows it, unless it was set itself.
      if ("start" in fields && !("due" in fields)) cur.start_rule = null;
      if ("scheduled" in fields && !("due" in fields)) cur.scheduled_rule = null;
      const days = resolveDates({ due: cur.due, scheduled: cur.scheduled_rule ?? cur.scheduled, start: cur.start_rule ?? cur.start });
      cur.start = days.start;
      cur.scheduled = days.scheduled;
      if ("status" in fields) return;
      this.recompute(cur);
      this.localEdits = true;
      this.render();
    });
  }

  private recompute(row: TimelineRow) {
    const r = this.result!;
    if (row.scheduled_only) {
      row.from = row.to = row.scheduled ?? row.from;
    } else if (row.due) {
      const bf = r.options.bar_from;
      const starts = (bf === "start" ? [row.start] : bf === "scheduled" ? [row.scheduled] : [row.start, row.scheduled]).filter((s): s is string => !!s);
      const from = starts.length ? starts.reduce((a, b) => (a < b ? a : b)) : row.due;
      row.to = row.due;
      row.from = from < row.due ? from : row.due;
    }
    row.days_left = dayNum(row.to) - dayNum(r.reference);
    const n = row.days_left;
    const o = r.options;
    if (row.level !== "done") row.level = n < 0 ? "over" : n === 0 ? "today" : n <= o.soon_days ? "soon" : n <= o.week_days ? "week" : "later";
  }

  private onPointerDown(e: PointerEvent) {
    const bar = (e.target as HTMLElement).closest<HTMLElement>(".tl-bar");
    if (!bar || e.button !== 0 || !this.opts.drag || e.ctrlKey || e.metaKey) return;
    const row = this.rows.get(bar.dataset.key!);
    if (!row || row.level === "done") return;
    e.preventDefault();
    this.frame.focus({ preventScroll: true });
    this.select(row.key, false);
    const rect = bar.getBoundingClientRect();
    const point = bar.classList.contains("point") || bar.classList.contains("sched");
    let mode: "move" | "start" | "due" = "move";
    if (!point) {
      if (e.clientX - rect.left < 8 && !bar.classList.contains("clip-l")) mode = "start";
      else if (rect.right - e.clientX < 8 && !bar.classList.contains("clip-r")) mode = "due";
    }
    const cw = this.colW;
    const x0 = e.clientX;
    const left0 = parseFloat(bar.style.left);
    const w0 = parseFloat(bar.style.width) || 0;
    const span = diffDays(row.from, row.to);
    let dd = 0;
    // Shift: this task alone. Otherwise a move later pushes the tasks waiting for it, which the
    // tip counts and the bars show while dragging.
    let alone = e.shiftKey;
    const blocks = !row.source && (this.result?.edges ?? []).some((x) => x.from === row.key);
    let previewSeq = 0;
    let previewTimer: number | undefined;
    let pushed = "";
    const fieldsFor = (n: number): { fields: TaskFields; what: string } => {
      if (mode === "due") {
        const due = addDays(row.to, Math.max(n, -span));
        return { fields: { due }, what: `Due ${dayDate(due)}` };
      }
      if (mode === "start") {
        const field = this.startField(row);
        const v = addDays(row.from, Math.min(n, span));
        return { fields: { [field]: v }, what: `${field === "start" ? "Start" : "Scheduled"} ${dayDate(v)}` };
      }
      const f: TaskFields = {};
      for (const k of ["start", "scheduled", "due"] as const) if (row[k]) f[k] = addDays(row[k]!, n);
      return { fields: f, what: `Moved ${Math.abs(n)} day${Math.abs(n) === 1 ? "" : "s"} ${n > 0 ? "later" : "earlier"}` };
    };
    const markPushed = (keys: string[]) => {
      for (const b of this.frame.querySelectorAll(".tl-bar.pushed")) b.classList.remove("pushed");
      for (const k of keys) for (const b of this.frame.querySelectorAll(`.tl-bar[data-key="${CSS.escape(k)}"]`)) b.classList.add("pushed");
    };
    const preview = () => {
      clearTimeout(previewTimer);
      const my = ++previewSeq;
      const mode_ = pushMode();
      if (!blocks || alone || dd <= 0 || mode === "start" || mode_ === "off") {
        pushed = "";
        markPushed([]);
        return;
      }
      const n = dd;
      previewTimer = window.setTimeout(async () => {
        try {
          const r = await api.tasksLink(row.path, row.line, row.raw, { fields: fieldsFor(n).fields, push: mode_, dry_run: true });
          if (my !== previewSeq) return;
          pushed = r.moved.length ? ` · moves ${r.moved.length} waiting` : "";
          markPushed(r.moved.map((m) => m.key));
          tip.textContent = label() + pushed;
        } catch {
          /* The drop says what went wrong. */
        }
      }, 120);
    };
    bar.setPointerCapture(e.pointerId);
    bar.classList.add("dragging");
    this.dragging = true;
    const tip = document.createElement("div");
    tip.className = "tl-drag-tip";
    bar.parentElement!.append(tip);
    const label = () => {
      if (mode === "due") return `Due ${dayDate(addDays(row.to, dd))}`;
      if (mode === "start") return `${this.startField(row) === "start" ? "Start" : "Scheduled"} ${dayDate(addDays(row.from, Math.min(dd, span)))}`;
      return row.scheduled_only ? `Scheduled ${dayDate(addDays(row.from, dd))}` : `Due ${dayDate(addDays(row.to, dd))}`;
    };
    const move = (ev: PointerEvent) => {
      const was = dd;
      const wasAlone = alone;
      alone = ev.shiftKey;
      dd = Math.round((ev.clientX - x0) / cw);
      if (mode === "move") bar.style.left = `${left0 + dd * cw}px`;
      else if (mode === "due") bar.style.width = `${Math.max(cw - 4, w0 + Math.max(dd, -span) * cw)}px`;
      else {
        const s = Math.min(dd, span);
        bar.style.left = `${left0 + s * cw}px`;
        bar.style.width = `${w0 - s * cw}px`;
      }
      if (dd !== was || alone !== wasAlone) {
        pushed = "";
        preview();
      }
      tip.textContent = label() + (alone && blocks && dd > 0 ? " · alone" : pushed);
      tip.style.left = `${parseFloat(bar.style.left) + (mode === "start" ? 0 : (parseFloat(bar.style.width) || 0))}px`;
      tip.hidden = dd === 0;
    };
    const up = (ev: PointerEvent) => {
      alone = ev.shiftKey || alone;
      clearTimeout(previewTimer);
      previewSeq++;
      markPushed([]);
      bar.removeEventListener("pointermove", move);
      bar.removeEventListener("pointerup", up);
      bar.removeEventListener("pointercancel", up);
      bar.classList.remove("dragging");
      tip.remove();
      this.dragging = false;
      const pending = this.pending;
      this.pending = null;
      if (!dd) {
        if (pending) this.set(pending);
        return;
      }
      this.justDragged = true;
      setTimeout(() => (this.justDragged = false), 0);
      const { fields, what } = fieldsFor(dd);
      this.change(row, fields, what, alone ? { push: false } : {});
    };
    tip.hidden = true;
    bar.addEventListener("pointermove", move);
    bar.addEventListener("pointerup", up);
    bar.addEventListener("pointercancel", up);
  }
}
