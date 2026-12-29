// The Deadlines view's calendar (P25): days as columns of hours, a month, or a list, with the
// tasks and events of each day (calendar-model.ts says which, and what a change to one means).
//
// A day (and in the hours, a time) is selected with the arrow keys or hjkl; Enter goes into its
// items, where Enter edits one, o opens its note and x completes it. A click edits an item,
// Ctrl+click opens its note, and a middle click opens it in a new tab, as on the timeline. Boxes
// are dragged by their middle to move them and by their ends to resize them; a drag over empty
// hours or days makes an item there. A finger picks a box up by holding it.

import { api } from "../../api";
import { clock } from "../../render/dateinput";
import { host, type OpenMode } from "../../render/host";
import { escapeHtml } from "../../render/inline";
import { nextStatus, pushMode, setTaskFields } from "../../taskedit";
import type { TimelineResult } from "../../types";
import { monthStart } from "../calendar/grid";
import {
  type Box,
  boxesOn,
  calendarItems,
  calendarMonth,
  type CalItem,
  type CalKind,
  canMove,
  canResize,
  type Change,
  change,
  daysOf,
  type Drop,
  type Grab,
  hasHours,
  lengthText,
  MIN_BOX,
  nudge,
  onDay,
  plannedMinutes,
  slotOf,
  snap,
  sortItems,
  type Span,
  spanRange,
  strip,
  timeLabel,
  toSlot,
  underToday,
} from "./calendar-model";
import { addDays, dayDate, dayOfMonth, diffDays, labelText, todayIso, weekday } from "./dates";
import { askNewItem, askWhen, editEvent, showCalendarEvent } from "./eventdialogs";
import { applyChange, changeEvent, createEvent, deleteEvent, eventRef, noteFrom, runEvent } from "./eventops";

const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const KIND_MARK: Record<CalKind, string> = { event: "", due: "", scheduled: "⏳ ", repeat: "↻ ", done: "✓ " };
const KIND_WORD: Record<CalKind, string> = { event: "Event", due: "Due", scheduled: "Scheduled", repeat: "Repeats", done: "Done" };
/** Why an event of a calendar elsewhere does not move. */
const readOnly = (i: CalItem) => (i.event?.calendar ? `It is from the calendar ${i.event.calendar.name}, which Ox only reads: change it there` : null);
/** The height of an hour. */
const HOUR = 48;
/** A line of the strip, and of a month's day. */
const LINE = 22;
/** How long a finger holds a box to pick it up. */
const HOLD = 400;
/** On a screen or in a pane narrower than these, a month shows dots, with the selected day's
 * items below. */
const PHONE = 640;
const NARROW = 340;

export interface CalendarOptions {
  /** Where Ctrl/Cmd-click and `o` open a task's note. */
  openMode: OpenMode;
  drag: boolean;
  /** Minutes a drag or a key steps by. */
  step: number;
  /** How long something without an end is. */
  length: number;
  /** The hours of the working day: the grid opens at its start. */
  workStart: number;
  workEnd: number;
  /** The note for repeating events, if the settings name one. */
  repeatingNote: string;
  /** Keys the view handles first ([, ], t, /, c and the spans). */
  onKey?: (e: KeyboardEvent) => boolean;
  /** Show the days around `date`, perhaps in another span: the selection left those shown, or a
   * day was picked to look into. */
  onShow?: (date: string, span?: Span) => void;
  /** Ask for the items again; done once they are drawn. */
  refresh: () => Promise<void>;
  /** A finger's swipe: to the next days (1) or the earlier ones (-1). */
  onSwipe?: (dir: number) => void;
}

export interface Shown {
  span: Span;
  /** The date the span is at. */
  date: string;
  weekStart: 0 | 1;
}

export class DeadlineCalendar {
  readonly frame: HTMLDivElement;
  private shown: Shown = { span: "month", date: todayIso(), weekStart: 1 };
  private result: TimelineResult | null = null;
  private all: CalItem[] = [];
  private under: CalItem[] = [];
  private byId = new Map<string, CalItem>();
  private days: string[] = [];
  private sel = todayIso();
  /** The time selected in the hours. */
  private minute: number;
  private open_ = { late: false, soon: false };
  private dragging = false;
  private pending = false;
  private justDragged = false;
  /** The item to have the focus once drawn again: where a change put it. */
  private want: { item: CalItem; date: string } | null = null;
  /** What was changed last, by the IDs it has had, and where it is now. */
  private last: { ids: Set<string>; item: CalItem; date: string } | null = null;
  /** A box a finger tapped, which shows its handles. */
  private touched: string | null = null;
  private viaTouch = false;
  /** Changes by keys, one after the other, each on what the last one made. */
  private queue: Promise<void> = Promise.resolve();
  private queued = 0;
  private scrolledTo = "";
  private tick: number;
  private resize: ResizeObserver;
  private width = 0;
  private height = 0;

  constructor(
    readonly root: HTMLElement,
    public opts: CalendarOptions,
  ) {
    this.minute = opts.workStart;
    this.frame = document.createElement("div");
    this.frame.className = "ox-dcal";
    this.frame.tabIndex = 0;
    this.frame.setAttribute("role", "grid");
    this.frame.setAttribute("aria-label", "Calendar");
    root.append(this.frame);
    this.frame.addEventListener("click", (e) => this.onClick(e));
    this.frame.addEventListener("auxclick", (e) => this.onAuxClick(e));
    this.frame.addEventListener("mousedown", (e) => e.button === 1 && e.preventDefault());
    this.frame.addEventListener("keydown", (e) => this.onKey(e));
    this.frame.addEventListener("pointerdown", (e) => this.onPointerDown(e));
    this.frame.addEventListener("contextmenu", (e) => this.viaTouch && e.preventDefault());
    this.tick = window.setInterval(() => this.drawNow(), 30_000);
    this.resize = new ResizeObserver(() => {
      const w = this.frame.clientWidth;
      const h = this.frame.clientHeight;
      if (!w || !this.result || (Math.abs(w - this.width) < 2 && Math.abs(h - this.height) < 2)) return;
      this.width = w;
      this.height = h;
      this.render();
    });
    this.resize.observe(this.frame);
  }

  /** Draw a span with the core's result for its days. */
  set(shown: Shown, r: TimelineResult) {
    this.shown = shown;
    this.result = r;
    const o = { length: this.opts.length, planned: shown.span !== "month" };
    this.all = calendarItems(r, o);
    this.under = shown.span === "month" ? [] : underToday(r, o);
    const { from, to } = spanRange(shown.span, shown.date, shown.weekStart);
    this.days = daysOf(from, to);
    this.byId = new Map([...this.under, ...this.all].map((i) => [i.id, i]));
    const inMonth = (d: string) => shown.span !== "month" || d.slice(0, 7) === shown.date.slice(0, 7);
    if (this.sel < from || this.sel > to || !inMonth(this.sel)) {
      const today = todayIso();
      this.sel = today >= from && today <= to && inMonth(today) ? today : shown.date < from || shown.date > to ? from : shown.date;
    }
    this.render();
  }

  get items(): CalItem[] {
    return this.all;
  }
  /** The days a count is of: the span's, or the month's own. */
  get counted(): string[] {
    return this.shown.span === "month" ? this.days.filter((d) => d.slice(0, 7) === this.shown.date.slice(0, 7)) : this.days;
  }
  get selected(): string {
    return this.sel;
  }
  private get narrow(): boolean {
    return !!this.frame.clientWidth && (window.innerWidth <= PHONE || this.frame.clientWidth < NARROW);
  }

  // -------------------------------------------------------------------------------------------
  // Drawing

  private render() {
    if (this.dragging) {
      this.pending = true;
      return;
    }
    if (!this.result) return;
    const active = this.frame.contains(document.activeElement) && document.activeElement !== this.frame ? (document.activeElement as HTMLElement) : null;
    const had = active?.dataset.id;
    const hadFold = active?.dataset.fold;
    const { span } = this.shown;
    const scroll = this.frame.scrollTop;
    this.frame.className = ["ox-dcal", `span-${span}`, hasHours(span) ? "hours" : "", this.opts.drag ? "draggable" : "", this.narrow ? "narrow" : "", this.frame.classList.contains("dim-blocked") ? "dim-blocked" : ""].filter(Boolean).join(" ");
    this.frame.innerHTML = this.errors() + (span === "month" ? this.monthHtml() : span === "list" ? this.listHtml() : this.hoursHtml());
    this.width = this.frame.clientWidth;
    this.height = this.frame.clientHeight;
    if (hasHours(span)) {
      this.drawNow();
      this.drawCursor();
      // Opened at the start of the working day, and left where it is while the days change.
      if (this.scrolledTo !== "hours" && this.frame.clientHeight) {
        this.scrolledTo = "hours";
        this.frame.scrollTop = (this.opts.workStart / 60) * HOUR - 8;
      } else this.frame.scrollTop = scroll;
    } else {
      if (this.scrolledTo === "hours") this.frame.scrollTop = 0;
      else this.frame.scrollTop = scroll;
      this.scrolledTo = "";
    }
    const w = this.want;
    if (w && this.queued <= 1) {
      this.want = null;
      const i = this.find(w);
      // Unless the focus went to another item meanwhile.
      if (i && !(had && this.last && !this.last.ids.has(had) && had !== i.id)) {
        this.sel = w.date;
        this.markSelected();
        // Nor to a dialog or a note, which keep it.
        const at = document.activeElement;
        if (!at || at.contains(this.frame) || this.frame.contains(at)) this.element(i.id)?.focus();
        return;
      }
    }
    if (had) this.element(had)?.focus();
    else if (hadFold) this.frame.querySelector<HTMLElement>(`[data-fold="${hadFold}"]`)?.focus();
    // What had the focus went: the days get it, not the page.
    if ((had || hadFold) && document.activeElement === document.body) this.frame.focus({ preventScroll: true });
  }

  private errors(): string {
    const list = this.result?.errors ?? [];
    return list.length ? `<div class="dc-errors" role="alert">${list.map(escapeHtml).join("<br>")}</div>` : "";
  }

  private element(id: string): HTMLElement | null {
    return this.frame.querySelector<HTMLElement>(`[data-id="${CSS.escape(id)}"]`);
  }

  /** The item a change made of another: the same one on its new day. */
  private find(w: { item: CalItem; date: string }): CalItem | undefined {
    const same = this.all.filter((i) => i.kind === w.item.kind && i.title === w.item.title && onDay(i, w.date));
    const path = (i: CalItem) => (i.row ?? i.event)!.path;
    return same.find((i) => path(i) === path(w.item)) ?? same[0];
  }

  private item(i: CalItem, o: { time?: boolean; cls?: string; style?: string; text?: string } = {}): string {
    const r = i.row;
    const e = i.event;
    const blocked = !!r && r.blocked_by.length > 0;
    const time = timeLabel(i);
    const notes = !!e?.notes?.written;
    const path = (r ?? e)!.path;
    const under = i.under ? (i.under === "late" ? ` (${-r!.days_left}d late)` : ` (in ${r!.days_left} day${r!.days_left === 1 ? "" : "s"})`) : "";
    const tip = [
      `${i.kind === "event" && e!.task ? "Time for a task" : KIND_WORD[i.kind]}: ${i.title}${under}`,
      time && `${time}${i.assumed ? " (no end given)" : ""}`,
      e?.repeat ? `Repeats ${e.repeat}` : "",
      r?.due && i.kind === "scheduled" ? `Due ${dayDate(r.due)}` : "",
      e?.location ?? "",
      e?.calendar ? `Calendar: ${e.calendar.name}` : path.replace(/\.md$/, ""),
      notes ? "Has notes" : "",
      blocked ? `Waiting for: ${r!.blocked_by.map(labelText).join(", ")}` : "",
      e?.warning ?? "",
    ]
      .filter(Boolean)
      .join("\n");
    const cls = ["dc-item", `k-${i.kind}`, r ? `lv-${r.level}` : "", blocked ? "blocked" : "", e?.task ? "sitting" : "", e?.calendar ? "from-cal" : "", e?.task?.done ? "past" : "", canMove(i) ? "can-move" : "", i.id === this.touched ? "touched" : "", o.cls ?? ""].filter(Boolean).join(" ");
    const color = e?.color && CSS.supports("color", e.color) ? `--c:${e.color};` : "";
    const mark = `${blocked ? "⛔ " : ""}${i.kind === "scheduled" && i.start != null ? "" : KIND_MARK[i.kind]}${e?.repeat ? "↻ " : ""}`;
    const label = `${mark}${o.time && i.start != null ? `<span class="dc-time">${clock(i.start)}</span> ` : ""}${escapeHtml(i.title)}${notes ? ' <span class="dc-notes" aria-label="has notes">✎</span>' : ""}${under ? `<span class="dc-time">${escapeHtml(under)}</span>` : ""}`;
    return `<button type="button" class="${cls}" data-key="${escapeHtml(i.key)}" data-id="${escapeHtml(i.id)}" style="${escapeHtml(color + (o.style ?? ""))}" title="${escapeHtml(tip)}">${o.text ?? label}</button>`;
  }

  private monthHtml(): string {
    const today = todayIso();
    const weeks = calendarMonth(monthStart(this.shown.date), this.shown.weekStart, this.all);
    const narrow = this.narrow;
    const room = narrow ? 0 : Math.max(92, (this.frame.clientHeight - 26) / weeks.length);
    // The day's number takes a line; "+3 more" takes one of the others.
    const fits = Math.max(3, Math.floor((room - 30) / LINE));
    const head = weeks[0].map((d) => `<div class="dc-head" role="columnheader">${WEEKDAYS[weekday(d.date)]}</div>`).join("");
    const day = (d: (typeof weeks)[0][0]) => {
      const n = d.items.length;
      const label = `${dayDate(d.date)}${n ? `, ${n} item${n === 1 ? "" : "s"}` : ""}`;
      const list = n > fits ? d.items.slice(0, fits - 1) : d.items;
      const items = narrow
        ? `<div class="dc-dots">${d.items.slice(0, 4).map((i) => `<i class="k-${i.kind} ${i.row ? `lv-${i.row.level}` : ""}"></i>`).join("")}</div>`
        : `<div class="dc-items">${list.map((i) => this.item(i, { time: true, cls: i.date < d.date ? "cont" : "" })).join("")}${n > fits ? `<button type="button" class="dc-more" data-more="${d.date}" title="Show ${dayDate(d.date)}">+${n - fits + 1} more</button>` : ""}</div>`;
      return `<div class="${this.dayClass("dc-day", d.date, d.inMonth ? "" : "out")}" role="gridcell" data-date="${d.date}" aria-label="${escapeHtml(label)}" aria-selected="${d.date === this.sel}"><div class="dc-num${d.date === today ? " now" : ""}">${dayOfMonth(d.date)}</div>${items}</div>`;
    };
    return `<div class="dc-row dc-heads" role="row">${head}</div>${weeks.map((w) => `<div class="dc-row" role="row">${w.map(day).join("")}</div>`).join("")}${narrow ? `<div class="dc-below">${this.belowHtml()}</div>` : ""}`;
  }

  /** On a narrow screen, the selected day's items under the month. */
  private belowHtml(): string {
    const items = sortItems(this.all.filter((i) => onDay(i, this.sel)));
    return `<button type="button" class="dc-below-head" data-more="${this.sel}">${dayDate(this.sel)}</button>${items.map((i) => this.item(i, { time: true })).join("") || `<div class="dc-none">Nothing on this day</div>`}`;
  }

  private dayClass(base: string, date: string, more = ""): string {
    return [base, more, date === todayIso() ? "today" : "", [0, 6].includes(weekday(date)) ? "weekend" : "", date === this.sel ? "sel" : ""].filter(Boolean).join(" ");
  }

  /** What is late and coming up, folded to a line each: only under today. */
  private folds(): { key: "late" | "soon"; items: CalItem[]; label: string }[] {
    const of = (k: "late" | "soon") => this.under.filter((i) => i.under === k);
    const late = of("late");
    const soon = of("soon");
    return [
      { key: "late" as const, items: late, label: `${late.length} late` },
      { key: "soon" as const, items: soon, label: `${soon.length} due soon` },
    ].filter((f) => f.items.length);
  }

  private foldHtml(f: ReturnType<DeadlineCalendar["folds"]>[0], style = ""): string {
    const open = this.open_[f.key];
    return `<button type="button" class="dc-fold ${f.key}" data-fold="${f.key}" aria-expanded="${open}" style="${style}">${open ? "▾" : "▸"} ${f.label}</button>`;
  }

  private headHtml(date: string): string {
    const n = plannedMinutes(this.all, date);
    const planned = n ? `<span class="dc-planned" title="Planned: ${lengthText(n)}">${lengthText(n)}</span>` : "";
    return `<button type="button" class="${this.dayClass("dc-dayhead", date)}" data-more="${date}" title="Show this day alone">${WEEKDAYS[weekday(date)]} <b>${dayOfMonth(date)}</b></button>${planned}`;
  }

  private hoursHtml(): string {
    const days = this.days;
    const today = days.indexOf(todayIso());
    const lines: string[] = [];
    let used = 0;
    const cell = (from: number, to: number, lane: number) => `grid-column:${from + 1}/${to + 2};grid-row:${lane + 1};`;
    if (today >= 0) {
      for (const f of this.folds()) {
        lines.push(this.foldHtml(f, cell(today, today, used++)));
        if (this.open_[f.key]) for (const i of f.items) lines.push(this.item(i, { style: cell(today, today, used++), cls: "under" }));
      }
    }
    const bars = strip(this.all, days, today >= 0 ? { [days[today]]: used } : {});
    for (const b of bars) lines.push(this.item(b.item, { style: cell(b.from, b.to, b.lane), cls: `bar${b.before ? " cont" : ""}${b.after ? " goes-on" : ""}` }));
    const rows = Math.max(1, used, ...bars.map((b) => b.lane + 1));
    const hours = Array.from({ length: 24 }, (_, h) => `<div class="dc-hour" style="top:${h * HOUR}px">${h ? clock(h * 60) : ""}</div>`).join("");
    const work = `<div class="dc-off" style="top:0;height:${(this.opts.workStart / 60) * HOUR}px"></div><div class="dc-off" style="top:${(this.opts.workEnd / 60) * HOUR}px;bottom:0"></div>`;
    const cols = days
      .map((d) => `<div class="${this.dayClass("dc-col", d)}" role="gridcell" data-date="${d}" aria-label="${escapeHtml(dayDate(d))}">${work}${boxesOn(this.all, d).map((b) => this.boxHtml(b)).join("")}</div>`)
      .join("");
    return `<div class="dc-top" style="--days:${days.length}">
      <div class="dc-corner"></div><div class="dc-dayheads">${days.map((d) => `<div class="dc-headcell">${this.headHtml(d)}</div>`).join("")}</div>
      <div class="dc-corner dc-allday">all day</div><div class="dc-strip" style="grid-template-rows:repeat(${rows},${LINE}px)">${days.map((d, i) => `<div class="${this.dayClass("dc-stripday", d)}" data-date="${d}" style="grid-column:${i + 1};grid-row:1/-1"></div>`).join("")}${lines.join("")}</div>
    </div>
    <div class="dc-grid" style="--days:${days.length};height:${24 * HOUR}px"><div class="dc-gutter">${hours}</div><div class="dc-cols" style="background-size:100% ${HOUR}px">${cols}</div></div>`;
  }

  private boxHtml(b: Box): string {
    const height = (Math.max(b.to - b.from, MIN_BOX) / 60) * HOUR;
    const style = `top:${(b.from / 60) * HOUR}px;height:${height - 2}px;left:${(b.col / b.cols) * 100}%;width:calc(${(b.wide / b.cols) * 100}% - 3px);`;
    const i = b.item;
    const small = height < 34;
    const cont = b.from === 0 && i.start! >= 0 && i.start! !== b.from ? "cont" : "";
    return this.item(i, {
      style,
      cls: `box${small ? " small" : ""}${i.assumed ? " assumed" : ""} ${cont}`,
      ...(small ? { time: true } : { text: `<span class="dc-box-title">${i.event?.repeat ? "↻ " : i.kind === "done" ? "✓ " : i.row?.blocked_by.length ? "⛔ " : ""}${escapeHtml(i.title)}${i.event?.notes?.written ? " ✎" : ""}</span><span class="dc-time">${timeLabel(i)}</span>` }),
    });
  }

  private listHtml(): string {
    return `<div class="dc-list">${this.days
      .map((d) => {
        const items = sortItems(this.all.filter((i) => onDay(i, d)));
        const folds = d === todayIso() ? this.folds().map((f) => this.foldHtml(f) + (this.open_[f.key] ? f.items.map((i) => this.item(i, { cls: "under" })).join("") : "")) : [];
        const row = (i: CalItem) => this.item(i, { text: `<span class="dc-time">${i.start == null ? (i.event ? "all day" : KIND_WORD[i.kind].toLowerCase()) : timeLabel(i)}</span><span class="dc-list-title">${i.start == null || i.kind !== "scheduled" ? KIND_MARK[i.kind] : ""}${i.row?.blocked_by.length ? "⛔ " : ""}${i.event?.repeat ? "↻ " : ""}${escapeHtml(i.title)}${i.event?.notes?.written ? " ✎" : ""}</span>` });
        return `<div class="${this.dayClass("dc-listday", d)}" role="gridcell" data-date="${d}" aria-label="${escapeHtml(dayDate(d))}"><div class="dc-listhead">${this.headHtml(d)}</div><div class="dc-listitems">${folds.join("")}${items.map(row).join("")}</div></div>`;
      })
      .join("")}</div>`;
  }

  /** The line at the time it is, moved every half minute. */
  private drawNow() {
    if (!hasHours(this.shown.span)) return;
    for (const n of this.frame.querySelectorAll(".dc-now")) n.remove();
    const col = this.frame.querySelector(`.dc-col[data-date="${todayIso()}"]`);
    if (!col) return;
    const now = new Date();
    const line = document.createElement("div");
    line.className = "dc-now";
    line.style.top = `${((now.getHours() * 60 + now.getMinutes()) / 60) * HOUR}px`;
    col.append(line);
  }

  private drawCursor(scroll = false) {
    for (const n of this.frame.querySelectorAll(".dc-cursor")) n.remove();
    const col = this.frame.querySelector(`.dc-col[data-date="${this.sel}"]`);
    if (!col) return;
    const c = document.createElement("div");
    c.className = "dc-cursor";
    c.style.top = `${(this.minute / 60) * HOUR}px`;
    c.style.height = `${(this.opts.step / 60) * HOUR}px`;
    c.dataset.at = clock(this.minute);
    col.append(c);
    if (scroll) this.showMinute(this.minute);
  }

  /** Scroll the hours so that a time shows under the heads. */
  private showMinute(minute: number) {
    const top = this.frame.querySelector<HTMLElement>(".dc-top")?.offsetHeight ?? 0;
    const y = (minute / 60) * HOUR;
    const view = this.frame.clientHeight - top;
    if (y < this.frame.scrollTop) this.frame.scrollTop = Math.max(0, y - 8);
    else if (y + HOUR / 2 > this.frame.scrollTop + view) this.frame.scrollTop = y + HOUR / 2 - view + 8;
  }

  // -------------------------------------------------------------------------------------------
  // Selecting

  private markSelected(scroll = false) {
    for (const el of this.frame.querySelectorAll<HTMLElement>("[data-date], .dc-dayhead")) {
      const on = (el.dataset.date ?? el.dataset.more) === this.sel;
      el.classList.toggle("sel", on);
      if (el.getAttribute("role") === "gridcell") el.setAttribute("aria-selected", String(on));
      if (on && scroll && !hasHours(this.shown.span) && el.dataset.date) el.scrollIntoView({ block: "nearest" });
    }
    if (hasHours(this.shown.span)) this.drawCursor(scroll);
    const below = this.frame.querySelector(".dc-below");
    if (below) below.innerHTML = this.belowHtml();
  }

  /** Select a day, moving to the days around it if it is not shown. */
  select(date: string) {
    const { span } = this.shown;
    const from = this.days[0];
    const to = this.days[this.days.length - 1];
    const out = span === "month" ? date.slice(0, 7) !== this.shown.date.slice(0, 7) : date < from || date > to;
    this.sel = date;
    if (out && this.opts.onShow) {
      // Moved on by no more than it takes.
      this.opts.onShow(span === "3" && date > to ? addDays(date, -2) : span === "list" && date < from ? date : date);
      return;
    }
    this.markSelected(true);
  }

  /** Select today; the view shows it. */
  today() {
    this.sel = todayIso();
    const now = new Date();
    if (hasHours(this.shown.span)) {
      this.minute = snap(now.getHours() * 60 + now.getMinutes() - this.opts.step / 2, this.opts.step);
      this.minute = Math.max(0, Math.min(1440 - this.opts.step, this.minute));
    }
    if (this.days.includes(this.sel)) this.markSelected(true);
  }

  /** Every item on the selected day, in the order drawn. */
  private on(date: string): HTMLElement[] {
    const span = this.shown.span;
    if (this.narrow && span === "month") return [...this.frame.querySelectorAll<HTMLElement>(".dc-below .dc-item")];
    if (!hasHours(span)) return [...this.frame.querySelectorAll<HTMLElement>(`[data-date="${date}"] .dc-item, [data-date="${date}"] .dc-fold, [data-date="${date}"] .dc-more`)];
    const n = this.days.indexOf(date);
    const inStrip = [...this.frame.querySelectorAll<HTMLElement>(".dc-strip > button")].filter((b) => {
      const [a, z] = [parseInt(b.style.gridColumnStart), parseInt(b.style.gridColumnEnd)];
      return a <= n + 1 && n + 1 < z;
    });
    inStrip.sort((a, b) => parseInt(a.style.gridRowStart) - parseInt(b.style.gridRowStart));
    return [...inStrip, ...this.frame.querySelectorAll<HTMLElement>(`.dc-col[data-date="${date}"] .dc-item`)];
  }

  /** Into the selected day's items: in the hours, the one at the selected time or the next. */
  private enter(): boolean {
    const list = this.on(this.sel);
    if (!list.length) return false;
    const at = hasHours(this.shown.span)
      ? list.find((el) => {
          const i = this.byId.get(el.dataset.id ?? "");
          return i?.start != null && i.end! - 1440 * diffDays(i.date, this.sel) > this.minute;
        })
      : undefined;
    (at ?? list[0]).focus();
    return true;
  }

  // -------------------------------------------------------------------------------------------
  // Acting on an item

  private note(i: CalItem): { path: string; line: number } {
    return (i.row ?? i.event)!;
  }

  private open(i: CalItem, mode: OpenMode = this.opts.openMode) {
    const n = this.note(i);
    // An event of a day opens at its notes for that day, if it has some.
    const at = i.event?.notes?.written ? i.event.notes : n;
    // One of a calendar elsewhere has no other note.
    if (i.event?.calendar && at === n) return void this.edit(i);
    host.open(at.path, { line: at.line, mode });
  }

  private async edit(i: CalItem) {
    if (i.row) return host.editTask({ ...i.row });
    const e = i.event!;
    if (e.calendar) {
      const a = await showCalendarEvent(e);
      if (a === "notes") return this.takeNotes(i);
      if (a === "note") await noteFrom(e, this.opts.openMode);
      return;
    }
    const a = await editEvent(e);
    if (!a) return;
    if (a.do === "open") return host.open(e.path, { line: e.line, mode: this.opts.openMode });
    if (a.do === "notes") return this.takeNotes(i);
    if (a.do === "delete") {
      await deleteEvent(e);
      return this.opts.refresh();
    }
    this.want = { item: { ...i, title: labelText(a.set.title ?? i.title) }, date: a.set.date ?? i.date };
    if ((await changeEvent(e, a.set, a.what))?.written) await this.opts.refresh();
    else this.want = null;
  }

  private async takeNotes(i: CalItem) {
    if (!i.event) return host.open(i.row!.path, { line: i.row!.line, mode: this.opts.openMode });
    const d = await runEvent(() => api.eventsTakeNotes(eventRef(i.event!)), "Section made", i.title);
    if (d) host.open(d.path, { line: d.line, mode: this.opts.openMode });
  }

  private async complete(i: CalItem) {
    const row = i.row;
    if (!row) return host.notify("An event has nothing to complete", "warn");
    await setTaskFields(row, { status: nextStatus(row.status) }, row.level === "done" ? "Reopened" : "Completed");
  }

  /** Do something to an item after the changes under way, on the item as they leave it. */
  private after(i: CalItem, f: (i: CalItem) => unknown) {
    void this.queue.then(() => f(this.now(i)));
  }

  /** Write a change and draw it, after those before it. */
  private apply(i: CalItem, c: Change | null, opts: { push?: boolean } = {}): Promise<void> {
    return (this.queue = this.queue.then(() => this.write(i, c, opts)).catch(() => {}));
  }

  private async write(i: CalItem, c: Change | null, opts: { push?: boolean } = {}) {
    if (!c) return;
    // Drawn as a move of the item, which it keeps in sight.
    const values = "fields" in c ? c.fields : c.set;
    const date = ("fields" in c ? (i.kind === "due" && !c.fields.time ? c.fields.due : c.fields.scheduled) : c.set.date) ?? i.date;
    // Planned from its deadline, it is the box in the hours that is looked at next.
    this.want = { item: i.kind === "due" && "time" in values ? { ...i, kind: "scheduled" } : i, date };
    this.last = { ...this.want, ids: new Set([...(this.last?.ids.has(i.id) ? this.last.ids : []), i.id]) };
    this.sel = date;
    if (!(await applyChange(i, c, opts))) {
      this.want = null;
      // Put back what the drag moved.
      return this.render();
    }
    const from = this.days[0];
    const to = this.days[this.days.length - 1];
    if (date < from || date > to) this.opts.onShow?.(date);
    else await this.opts.refresh();
  }

  /** An item as it is now: where the last change left it, if that was a change to it. */
  private now(i: CalItem): CalItem {
    return (this.last?.ids.has(i.id) ? this.find(this.last) : undefined) ?? this.byId.get(i.id) ?? i;
  }

  /** A change by a key: after those before it, on the item they left. */
  private byKey(item: CalItem, f: (i: CalItem) => Change | null) {
    if (this.queued > 8) return;
    this.queued++;
    this.queue = this.queue
      .then(async () => {
        const i = this.now(item);
        const c = f(i);
        if (c) await this.write(i, c);
        else if (!canMove(i)) host.notify(readOnly(i) ?? (i.kind === "repeat" ? "This is a later date of a task that repeats: move the task itself" : "It is finished"), "warn");
      })
      .catch(() => {})
      .finally(() => {
        this.queued--;
      });
  }

  private async retime(i: CalItem) {
    if (!canMove(i)) return host.notify(readOnly(i) ?? "It cannot be moved", "warn");
    const s = await askWhen(`When: ${i.title}`, slotOf(i));
    if (s) await this.apply(i, toSlot(i, s));
  }

  /** The box for a new item, at the selected time or the one given. */
  async create(at?: { date: string; start: number | null; end: number | null; endDate?: string }) {
    const length = this.opts.length;
    const slot = at ?? (hasHours(this.shown.span) ? { date: this.sel, start: this.minute, end: Math.min(1440, this.minute + length) } : { date: this.sel, start: this.opts.workStart, end: this.opts.workStart + length });
    const c = await askNewItem(slot, { repeatingNote: this.opts.repeatingNote });
    if (!c) return this.clearGhost();
    this.clearGhost();
    const d = await createEvent(c);
    if (!d) return;
    this.sel = c.date;
    this.last = null;
    if (c.start) this.minute = Math.min(1440 - this.opts.step, snap(+c.start.slice(0, 2) * 60 + +c.start.slice(3), this.opts.step));
    this.want = { item: { id: "", key: "", kind: c.what === "task" ? "scheduled" : "event", title: labelText(c.title), date: c.date, endDate: c.date, start: null, end: null, assumed: false, event: { path: d.path } as CalItem["event"] }, date: c.date };
    const out = c.date < this.days[0] || c.date > this.days[this.days.length - 1];
    if (out) this.opts.onShow?.(c.date);
    else await this.opts.refresh();
  }

  // -------------------------------------------------------------------------------------------
  // Mouse and keys

  private onClick(e: MouseEvent) {
    if (this.justDragged) {
      e.preventDefault();
      return;
    }
    const t = e.target as HTMLElement;
    const fold = t.closest<HTMLElement>("[data-fold]")?.dataset.fold as "late" | "soon" | undefined;
    if (fold) {
      this.open_[fold] = !this.open_[fold];
      return this.render();
    }
    const more = t.closest<HTMLElement>("[data-more]")?.dataset.more;
    if (more) {
      this.sel = more;
      if (this.shown.span !== "day") this.opts.onShow?.(more, "day");
      this.frame.focus({ preventScroll: true });
      return;
    }
    const el = t.closest<HTMLElement>(".dc-item");
    const i = this.byId.get(el?.dataset.id ?? "");
    if (el && i) {
      e.preventDefault();
      const day = el.closest<HTMLElement>("[data-date]")?.dataset.date;
      if (day && day !== this.sel) {
        this.sel = day;
        this.markSelected();
      }
      if (e.ctrlKey || e.metaKey) this.open(i);
      else if (this.viaTouch && this.opts.drag && canResize(i) && i.start != null && this.touched !== i.id) this.touch(i.id);
      // By the keyboard, on what the changes before leave; a click is on what it hit.
      else if (e.detail === 0) this.after(i, (x) => this.edit(x));
      else void this.edit(i);
      return;
    }
    this.touch(null);
    const day = t.closest<HTMLElement>("[data-date]")?.dataset.date;
    if (day) {
      const col = t.closest<HTMLElement>(".dc-col");
      if (col) this.minute = this.minuteAt(col, e.clientY, true);
      this.select(day);
      this.frame.focus({ preventScroll: true });
    }
  }

  /** A box tapped by a finger shows its handles; a second tap edits it. */
  private touch(id: string | null) {
    if (this.touched) this.element(this.touched)?.classList.remove("touched");
    this.touched = id;
    if (id) this.element(id)?.classList.add("touched");
  }

  /** The middle button on an item: its note in a new tab. */
  private onAuxClick(e: MouseEvent) {
    if (e.button !== 1) return;
    const i = this.byId.get((e.target as HTMLElement).closest<HTMLElement>(".dc-item")?.dataset.id ?? "");
    if (!i) return;
    e.preventDefault();
    this.open(i, "tab");
  }

  private onKey(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const target = e.target as HTMLElement;
    const inside = target.closest<HTMLElement>(".dc-item, .dc-fold, .dc-more");
    const i = this.byId.get(inside?.dataset.id ?? "");
    const step = this.opts.step;
    let handled = true;
    if (inside) {
      const list = this.on(this.sel).includes(inside) ? this.on(this.sel) : [...this.frame.querySelectorAll<HTMLElement>(".dc-item, .dc-fold, .dc-more")];
      const n = list.indexOf(inside);
      const act: Record<string, () => void> = i
        ? {
            o: () => this.after(i, (x) => this.open(x)),
            x: () => this.after(i, (x) => this.complete(x)),
            r: () => this.after(i, (x) => this.retime(x)),
            N: () => this.after(i, (x) => this.takeNotes(x)),
            H: () => this.byKey(i, (x) => nudge(x, { days: -1 })),
            L: () => this.byKey(i, (x) => nudge(x, { days: 1 })),
            J: () => this.byKey(i, (x) => nudge(x, { later: step })),
            K: () => this.byKey(i, (x) => nudge(x, { later: -step })),
            "<": () => this.byKey(i, (x) => nudge(x, { longer: -step })),
            ">": () => this.byKey(i, (x) => nudge(x, { longer: step })),
          }
        : {};
      const move: Record<string, () => void> = {
        j: () => list[Math.min(list.length - 1, n + 1)]?.focus(),
        k: () => list[Math.max(0, n - 1)]?.focus(),
        Escape: () => this.frame.focus({ preventScroll: true }),
      };
      move.ArrowDown = move.j;
      move.ArrowUp = move.k;
      const f = act[e.key] ?? move[e.key];
      if (f) f();
      // Enter and Space are the button's own click.
      else if (e.key === "Enter" || e.key === " " || e.key === "Tab" || !this.opts.onKey?.(e)) handled = false;
    } else if (target === this.frame) {
      if (this.opts.onKey?.(e)) {
        e.preventDefault();
        e.stopPropagation();
        return;
      }
      const hours = hasHours(this.shown.span);
      const by = (n: number) => this.select(addDays(this.sel, n));
      const time = (n: number) => {
        this.minute = Math.max(0, Math.min(1440 - step, snap(this.minute, step) + n * step));
        this.drawCursor(true);
      };
      const down = hours ? () => time(1) : () => by(this.shown.span === "list" ? 1 : 7);
      const up = hours ? () => time(-1) : () => by(this.shown.span === "list" ? -1 : -7);
      const act: Record<string, () => void> = {
        h: () => by(-1),
        ArrowLeft: () => by(-1),
        l: () => by(1),
        ArrowRight: () => by(1),
        k: up,
        ArrowUp: up,
        j: down,
        ArrowDown: down,
        n: () => void this.create(),
      };
      if (act[e.key]) act[e.key]();
      else if (e.key === "Enter") handled = this.enter();
      else handled = false;
    } else handled = false;
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  }

  // -------------------------------------------------------------------------------------------
  // Dragging

  private minuteAt(col: HTMLElement, y: number, floor = false): number {
    const step = this.opts.step;
    const m = ((y - col.getBoundingClientRect().top) / HOUR) * 60;
    return Math.max(0, Math.min(1440, floor ? Math.floor(m / step) * step : m));
  }

  /** The day, and in the hours the minute (null over the strip), under a point; null outside
   * the calendar. */
  private at(x: number, y: number): Drop | null {
    if (hasHours(this.shown.span)) {
      const cols = [...this.frame.querySelectorAll<HTMLElement>(".dc-col")];
      const col = cols.find((c) => {
        const r = c.getBoundingClientRect();
        return x >= r.left && x < r.right;
      });
      if (!col) return null;
      const top = this.frame.querySelector(".dc-top")!.getBoundingClientRect().bottom;
      return { date: col.dataset.date!, minute: y < top ? null : this.minuteAt(col, y) };
    }
    const day = document
      .elementsFromPoint(x, y)
      .map((el) => (el as HTMLElement).closest<HTMLElement>("[data-date]"))
      .find((el) => el && this.frame.contains(el));
    return day ? { date: day.dataset.date! } : null;
  }

  private onPointerDown(e: PointerEvent) {
    this.viaTouch = e.pointerType === "touch";
    if (e.button !== 0 || e.ctrlKey || e.metaKey || this.dragging) return;
    const t = e.target as HTMLElement;
    if (t.closest("[data-fold], [data-more]")) return;
    const el = t.closest<HTMLElement>(".dc-item");
    const i = this.byId.get(el?.dataset.id ?? "");
    const can = this.opts.drag && (i ? canMove(i) : !!t.closest("[data-date]")) && this.shown.span !== "list";
    if (this.viaTouch) return this.onTouch(e, can ? () => (i ? this.drag(e, el!, i) : this.drawNew(e)) : null, !!i && this.touched === i.id);
    if (!can) return;
    if (i) this.drag(e, el!, i);
    else this.drawNew(e);
  }

  /** A finger scrolls, unless it holds still first, which picks up what is under it; and a swipe
   * goes to the next days. `now`: on a handle, there is nothing to wait for. */
  private onTouch(e: PointerEvent, pick: (() => void) | null, now: boolean) {
    const { clientX: x0, clientY: y0 } = e;
    const block = (ev: TouchEvent) => ev.preventDefault();
    let held: number | undefined;
    const end = () => {
      clearTimeout(held);
      document.removeEventListener("pointermove", move);
      document.removeEventListener("pointerup", up);
      document.removeEventListener("pointercancel", stop);
    };
    const stop = () => {
      end();
      document.removeEventListener("touchmove", block);
    };
    const move = (ev: PointerEvent) => {
      if (Math.hypot(ev.clientX - x0, ev.clientY - y0) > 10) clearTimeout(held);
    };
    const up = (ev: PointerEvent) => {
      stop();
      const dx = ev.clientX - x0;
      if (Math.abs(dx) > 60 && Math.abs(dx) > 2 * Math.abs(ev.clientY - y0)) {
        this.skipClick();
        this.opts.onSwipe?.(dx < 0 ? 1 : -1);
      }
    };
    const grab = () => {
      end();
      // From here the finger drags: the page must not scroll with it.
      document.addEventListener("touchmove", block, { passive: false });
      const off = () => {
        document.removeEventListener("touchmove", block);
        document.removeEventListener("pointerup", off);
        document.removeEventListener("pointercancel", off);
      };
      document.addEventListener("pointerup", off);
      document.addEventListener("pointercancel", off);
      navigator.vibrate?.(10);
      pick!();
    };
    if (pick && now) return grab();
    if (pick) held = window.setTimeout(grab, HOLD);
    document.addEventListener("pointermove", move);
    document.addEventListener("pointerup", up);
    document.addEventListener("pointercancel", stop);
  }

  private skipClick() {
    this.justDragged = true;
    setTimeout(() => (this.justDragged = false), 0);
  }

  /** Which part of an item the pointer is on: an end, or its middle. */
  private grabOf(e: PointerEvent, el: HTMLElement, i: CalItem): Grab {
    if (!canResize(i) || !hasHours(this.shown.span)) return "move";
    const r = el.getBoundingClientRect();
    const room = this.viaTouch ? 14 : 6;
    if (i.start != null) {
      const [a, z] = [e.clientY - r.top, r.bottom - e.clientY];
      // A short box keeps a middle to move it by.
      const edge = Math.min(room, r.height / 4);
      if (z < edge) return "end";
      if (a < edge && !el.classList.contains("cont")) return "start";
      return "move";
    }
    if (r.right - e.clientX < 8 && !el.classList.contains("goes-on")) return "end";
    if (e.clientX - r.left < 8 && !el.classList.contains("cont")) return "start";
    return "move";
  }

  /** Follow the pointer until it is let go: `move` for each place, scrolling at the edges. */
  private follow(e: PointerEvent, h: { move: (ev: PointerEvent) => void; drop: (ev: PointerEvent) => void; end: () => void }) {
    let last = e;
    let raf = 0;
    /** When the pointer came to an edge: only one held there scrolls, not one passing over. */
    let since = 0;
    this.dragging = true;
    const scroll = () => {
      const r = this.frame.getBoundingClientRect();
      const top = hasHours(this.shown.span) ? this.frame.querySelector(".dc-top")!.getBoundingClientRect().bottom : r.top;
      const y = last.clientY;
      // Over the strip nothing scrolls: that is a place to drop.
      const by = y > r.bottom - 28 ? 10 : y >= top && y < top + 28 ? -10 : 0;
      if (!by) since = 0;
      else if (!since) since = Date.now();
      else if (Date.now() - since > 300) {
        const was = this.frame.scrollTop;
        this.frame.scrollTop += by;
        if (this.frame.scrollTop !== was) h.move(last);
      }
      raf = requestAnimationFrame(scroll);
    };
    raf = requestAnimationFrame(scroll);
    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== e.pointerId) return;
      last = ev;
      h.move(ev);
    };
    const stop = () => {
      cancelAnimationFrame(raf);
      document.removeEventListener("pointermove", move);
      document.removeEventListener("pointerup", up);
      document.removeEventListener("pointercancel", cancel);
      document.removeEventListener("keydown", key, true);
      this.dragging = false;
      h.end();
      if (this.pending) {
        this.pending = false;
        this.render();
      }
    };
    const up = (ev: PointerEvent) => {
      if (ev.pointerId !== e.pointerId) return;
      stop();
      h.drop(ev);
    };
    const cancel = () => stop();
    const key = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      ev.preventDefault();
      ev.stopPropagation();
      // The button is still down: its release is not a click.
      document.addEventListener("pointerup", () => this.skipClick(), { once: true });
      stop();
    };
    document.addEventListener("pointermove", move);
    document.addEventListener("pointerup", up);
    document.addEventListener("pointercancel", cancel);
    document.addEventListener("keydown", key, true);
  }

  private tip(): HTMLElement {
    const tip = document.createElement("div");
    tip.className = "tl-drag-tip dc-tip";
    tip.hidden = true;
    document.body.append(tip);
    return tip;
  }

  private place(tip: HTMLElement, ev: PointerEvent, text: string) {
    tip.hidden = !text;
    tip.textContent = text;
    tip.style.left = `${Math.min(window.innerWidth - tip.offsetWidth - 8, ev.clientX + 12)}px`;
    tip.style.top = `${Math.max(4, ev.clientY - 30)}px`;
  }

  private drag(e: PointerEvent, el: HTMLElement, i: CalItem) {
    if (e.pointerType !== "touch") e.preventDefault();
    const hours = hasHours(this.shown.span);
    const grab = this.grabOf(e, el, i);
    const from = this.at(e.clientX, e.clientY);
    if (!from) return;
    const step = this.opts.step;
    // Where in the box it is held, so that the box does not jump to the pointer.
    const held = i.start != null && typeof from.minute === "number" ? from.minute - (i.start - 1440 * diffDays(i.date, from.date)) : 0;
    let now: Change | null = null;
    let began = false;
    let alone = e.shiftKey;
    let pushed = "";
    let seq = 0;
    let timer: number | undefined;
    let asked = "";
    const tip = this.tip();
    const target = (ev: PointerEvent): Change | null => {
      const p = this.at(ev.clientX, ev.clientY);
      if (!p) return null;
      if (grab !== "move") {
        if (i.start == null) return change(i, grab, { date: p.date });
        const n = 1440 * diffDays(i.date, p.date);
        // Above the hours is their beginning.
        const minute = snap(typeof p.minute === "number" ? p.minute : 0, step);
        return grab === "end" ? change(i, "end", { date: p.date, minute }) : change(i, "start", { date: i.date, minute: Math.max(0, minute + Math.min(0, n)) });
      }
      // What is under today moves from the day it is dropped on; the rest by as many days.
      const date = i.under ? p.date : addDays(i.date, diffDays(from.date, p.date));
      if (!hours) return change(i, "move", { date });
      if (p.minute === null) return change(i, "move", { date, minute: i.start == null ? undefined : null });
      const minute = snap(p.minute! - held, step);
      // Held by a part after midnight, it is still the first day's start that moves.
      return change(i, "move", { date: addDays(date, Math.floor(minute / 1440)), minute: ((minute % 1440) + 1440) % 1440 });
    };
    const pushes = !!i.row && !i.row.source && (this.result?.edges ?? []).some((x) => x.from === i.key);
    const preview = (c: Change | null) => {
      const mode = pushMode();
      const k = JSON.stringify([c, alone]);
      if (k === asked) return;
      asked = k;
      clearTimeout(timer);
      pushed = "";
      const my = ++seq;
      if (!pushes || alone || mode === "off" || !c || !("fields" in c) || !("due" in c.fields || "scheduled" in c.fields)) return;
      const fields = c.fields;
      timer = window.setTimeout(() => {
        api
          .tasksLink(i.row!.path, i.row!.line, i.row!.raw, { fields, push: mode, dry_run: true })
          .then((r) => {
            if (my !== seq || !r.moved.length) return;
            pushed = ` · moves ${r.moved.length} waiting`;
            if (now) tip.textContent = now.what + pushed;
          })
          .catch(() => {});
      }, 120);
    };
    this.follow(e, {
      move: (ev) => {
        if (!began && Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < 4) return;
        began = true;
        el.classList.add("dragging");
        this.frame.classList.add("dragging");
        alone = ev.shiftKey;
        now = target(ev);
        this.ghost(i, now, grab);
        preview(now);
        this.place(tip, ev, now ? now.what + (alone && pushes ? " · alone" : pushed) : "");
      },
      drop: () => {
        if (!began) return;
        this.skipClick();
        if (now) void this.apply(i, now, alone ? { push: false } : {});
      },
      end: () => {
        clearTimeout(timer);
        seq++;
        tip.remove();
        el.classList.remove("dragging");
        this.frame.classList.remove("dragging");
        this.clearGhost();
      },
    });
  }

  /** Where an item would go, drawn as it is dragged. */
  private ghost(i: CalItem, c: Change | null, grab: Grab) {
    this.clearGhost();
    if (!c) return;
    const v = "fields" in c ? c.fields : c.set;
    const time = "fields" in c ? c.fields.time : c.set.all_day ? null : c.set.start;
    const date = ("fields" in c ? (time !== undefined ? c.fields.scheduled : (c.fields.due ?? c.fields.scheduled)) : c.set.date) ?? i.date;
    const mins = (s: string) => +s.slice(0, 2) * 60 + +s.slice(3, 5);
    let start = i.start;
    let end = i.end;
    if (time === null) start = end = null;
    else {
      const [s, z] = (time ?? "").split(" - ");
      const until = "set" in c ? c.set.end : z;
      if (s) {
        const long = start == null ? this.opts.length : end! - start;
        start = mins(s);
        if (grab !== "start") end = start + long;
      }
      if (until && start != null) {
        end = mins(until);
        if (end <= start) end += 1440;
      }
    }
    const last = ("end_date" in v && v.end_date) || (grab === "move" ? addDays(date, diffDays(i.date, i.endDate)) : "end_date" in v ? date : i.endDate);
    this.drawGhost(date, start == null ? last : date, start, end);
  }

  private clearGhost() {
    for (const g of this.frame.querySelectorAll(".dc-ghost")) g.remove();
    for (const g of this.frame.querySelectorAll(".dc-drop")) g.classList.remove("dc-drop");
  }

  private drawGhost(date: string, last: string, start: number | null, end: number | null) {
    this.clearGhost();
    if (start != null && hasHours(this.shown.span)) {
      for (const [d, a, z] of [
        [date, start, Math.min(1440, end!)],
        [addDays(date, 1), 0, end! - 1440],
      ] as [string, number, number][]) {
        const col = this.frame.querySelector(`.dc-col[data-date="${d}"]`);
        if (!col || z <= a) continue;
        const g = document.createElement("div");
        g.className = "dc-ghost";
        g.style.top = `${(a / 60) * HOUR}px`;
        g.style.height = `${((z - a) / 60) * HOUR}px`;
        g.textContent = `${clock(start)} – ${clock(end!)}`;
        col.append(g);
      }
      return;
    }
    for (const el of this.frame.querySelectorAll<HTMLElement>(".dc-day, .dc-stripday")) el.classList.toggle("dc-drop", el.dataset.date! >= date && el.dataset.date! <= last);
  }

  /** A drag over empty hours, or days, makes an item there. */
  private drawNew(e: PointerEvent) {
    const from = this.at(e.clientX, e.clientY);
    if (!from) return;
    if (e.pointerType !== "touch") e.preventDefault();
    const step = this.opts.step;
    const a = typeof from.minute === "number" ? Math.floor(from.minute / step) * step : null;
    let made: { date: string; start: number | null; end: number | null; endDate?: string } | null = null;
    let began = false;
    const tip = this.tip();
    if (e.pointerType === "touch" && a != null) {
      // Held by a finger: there is a box to see at once.
      began = true;
      made = { date: from.date, start: a, end: Math.min(1440, a + this.opts.length) };
      this.drawGhost(from.date, from.date, made.start, made.end);
    }
    this.follow(e, {
      move: (ev) => {
        if (!began && Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < 6) return;
        began = true;
        const p = this.at(ev.clientX, ev.clientY);
        if (!p) return;
        if (a == null) {
          const [d, z] = p.date < from.date ? [p.date, from.date] : [from.date, p.date];
          made = { date: d, start: null, end: null, endDate: z };
          this.drawGhost(d, z, null, null);
          this.place(tip, ev, d === z ? dayDate(d) : `${dayDate(d)} – ${dayDate(z)}`);
          return;
        }
        const b = typeof p.minute === "number" ? p.minute : 0;
        const start = b < a ? Math.floor(b / step) * step : a;
        const end = b < a ? a + step : Math.max(a + step, Math.ceil(b / step) * step);
        made = { date: from.date, start, end };
        this.drawGhost(from.date, from.date, start, end);
        this.place(tip, ev, `${dayDate(from.date)}, ${clock(start)} – ${clock(end)}`);
      },
      drop: () => {
        if (!began || !made) return;
        this.skipClick();
        this.sel = made.date;
        this.drawGhost(made.date, made.endDate ?? made.date, made.start, made.end);
        // In a month a drag over one day alone is no more than a click.
        if (a == null && !hasHours(this.shown.span) && made.endDate === made.date) {
          this.clearGhost();
          return this.markSelected();
        }
        void this.create(made);
      },
      end: () => {
        tip.remove();
        this.clearGhost();
      },
    });
  }

  destroy() {
    clearInterval(this.tick);
    this.resize.disconnect();
    this.frame.remove();
  }
}
