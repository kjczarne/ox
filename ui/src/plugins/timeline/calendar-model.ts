// The Deadlines view's calendar without the DOM (P25): which days a span shows, what goes on
// each day, where boxes go in the hours, and what a drag or a key changes. Unit tests import it.

import { clock, minutes, type Slot, timeText } from "../../render/dateinput";
import type { CalendarEvent, EventFields, TaskFields, TimelineResult, TimelineRow } from "../../types";
import { monthGrid, monthStart, shiftMonth } from "../calendar/grid";
import { addDays, dayDate, diffDays, labelText, monthLong, rangeLabel, weekday } from "./dates";

// ---------------------------------------------------------------------------------------------
// Spans

export type Span = "day" | "3" | "5" | "week" | "month" | "list";
export const SPANS: [Span, string, string][] = [
  ["day", "Day", "1"],
  ["3", "3 days", "3"],
  ["5", "5 days", "5"],
  ["week", "Week", "w"],
  ["month", "Month", "m"],
  ["list", "List", "a"],
];
export const isSpan = (s: unknown): s is Span => SPANS.some(([k]) => k === s);
/** Drawn as columns of hours. */
export const hasHours = (s: Span) => s !== "month" && s !== "list";
export const LIST_DAYS = 14;

/** The first and last day a month's grid shows, for asking the core for its tasks. */
export function calendarRange(first: string, weekStart: 0 | 1): { from: string; to: string } {
  const weeks = monthGrid(first, weekStart);
  return { from: weeks[0][0], to: weeks[weeks.length - 1][6] };
}

/** The days a span shows from `date`: that day on, or the working week, week or month it is in.
 * On a Saturday or Sunday the working week is the next one. */
export function spanRange(span: Span, date: string, weekStart: 0 | 1): { from: string; to: string } {
  const n = weekday(date);
  switch (span) {
    case "day":
      return { from: date, to: date };
    case "3":
      return { from: date, to: addDays(date, 2) };
    case "5": {
      const from = addDays(date, n === 0 ? 1 : n === 6 ? 2 : 1 - n);
      return { from, to: addDays(from, 4) };
    }
    case "week": {
      const from = addDays(date, -((n - weekStart + 7) % 7));
      return { from, to: addDays(from, 6) };
    }
    case "month":
      return calendarRange(monthStart(date), weekStart);
    case "list":
      return { from: date, to: addDays(date, LIST_DAYS - 1) };
  }
}

/** The date a span is at after moving to the next (or an earlier) one. */
export function shiftSpan(span: Span, date: string, dir: number): string {
  if (span === "month") return shiftMonth(monthStart(date), dir);
  return addDays(date, dir * (span === "day" ? 1 : span === "3" ? 3 : span === "list" ? LIST_DAYS : 7));
}

export function spanLabel(span: Span, date: string, weekStart: 0 | 1): string {
  if (span === "month") return `${monthLong(date)} ${date.slice(0, 4)}`;
  const { from, to } = spanRange(span, date, weekStart);
  return from === to ? `${dayDate(from)} ${from.slice(0, 4)}` : rangeLabel(from, to, false);
}

export function daysOf(from: string, to: string): string[] {
  return Array.from({ length: Math.max(0, diffDays(from, to)) + 1 }, (_, i) => addDays(from, i));
}

// ---------------------------------------------------------------------------------------------
// Items

/** What an item is: an event, or how a task is on a day: due then, scheduled then, finished
 * then, or a next date of a recurring task. */
export type CalKind = "event" | "due" | "scheduled" | "done" | "repeat";

export interface CalItem {
  /** Unique in the calendar: a task can be on several days. */
  id: string;
  /** The task's or the event's. */
  key: string;
  kind: CalKind;
  row?: TimelineRow;
  event?: CalendarEvent;
  title: string;
  /** Its first and last day. */
  date: string;
  endDate: string;
  /** Minutes from midnight of `date`; null: all day. The end can be past midnight. */
  start: number | null;
  end: number | null;
  /** Nothing says when it ends: the default length. */
  assumed: boolean;
  /** Shown under today for being late or due soon. */
  under?: "late" | "soon";
}

export interface CalDay {
  date: string;
  /** In the month shown (not a day of the weeks around it). */
  inMonth: boolean;
  items: CalItem[];
}

const KIND_ORDER: Record<CalKind, number> = { event: 0, due: 1, scheduled: 2, repeat: 3, done: 4 };
const PRIORITY = ["highest", "high", "medium", "none", "low", "lowest"];

function taskItem(row: TimelineRow, kind: CalKind, date: string, time: TimelineRow["time"] | null, length: number): CalItem {
  const start = time ? minutes(time.start) : null;
  let end: number | null = null;
  const written = minutes(time?.end);
  if (start != null) {
    if (written != null) end = written > start ? written : written + 1440;
    else end = Math.min(1440, start + Math.round((row.hours ?? 0) * 60 || length));
  }
  const text = time?.title ?? row.time?.title ?? row.description;
  return { id: `${row.key}@${kind}@${date}`, key: row.key, kind, row, title: labelText(text) || text, date, endDate: date, start, end, assumed: written == null };
}

function eventItem(e: CalendarEvent, length: number): CalItem {
  const start = e.all_day ? null : minutes(e.start);
  const written = minutes(e.end);
  let end: number | null = null;
  if (start != null) {
    end = written == null ? start + length : written + 1440 * Math.max(0, diffDays(e.date, e.end_date));
    if (end <= start) end += 1440;
  }
  return { id: e.key, key: e.key, kind: "event", event: e, title: labelText(e.title) || e.title, date: e.date, endDate: e.end_date, start, end, assumed: written == null };
}

/**
 * What a calendar shows, each on its days. A task is on the day it is due (a calendar shows
 * deadlines, not the bars leading up to them), and in the hours it is planned for; a task with
 * only a scheduled date is on that date; a finished task is on the day it was done, else its due
 * date; a recurring task also shows on its next dates. With `planned`, a task with a due date is
 * on its scheduled date too. A task in several lanes is placed once.
 */
export function calendarItems(r: TimelineResult | null, o: { length: number; planned?: boolean }): CalItem[] {
  const out: CalItem[] = [];
  const seen = new Set<string>();
  for (const row of (r?.lanes ?? []).flatMap((l) => l.rows)) {
    if (seen.has(row.key)) continue;
    seen.add(row.key);
    const time = row.time;
    if (row.level === "done") {
      if (time) out.push(taskItem(row, "done", time.date, time, o.length));
      else out.push(taskItem(row, "done", row.done ?? row.due ?? row.to, null, o.length));
    } else {
      if (time) out.push(taskItem(row, "scheduled", time.date, time, o.length));
      else if (row.scheduled && (row.scheduled_only || (o.planned && row.scheduled !== row.due))) out.push(taskItem(row, "scheduled", row.scheduled, null, o.length));
      if (row.due && row.due !== time?.date) out.push(taskItem(row, "due", row.due, null, o.length));
      else if (!row.due && !row.scheduled && !time) out.push(taskItem(row, "due", row.to, null, o.length));
    }
    for (const d of row.occurrences) out.push(taskItem(row, "repeat", d, null, o.length));
  }
  for (const e of r?.events ?? []) out.push(eventItem(e, o.length));
  return out;
}

/** The open tasks that are late or due soon, for today: on the date each is late by. */
export function underToday(r: TimelineResult | null, o: { length: number }): CalItem[] {
  const of = (rows: TimelineRow[] | undefined, under: "late" | "soon") =>
    (rows ?? []).map((row) => ({ ...taskItem(row, row.due ? "due" : "scheduled", row.due ?? row.scheduled ?? row.to, null, o.length), id: `${row.key}@${under}`, under }));
  return [...of(r?.late, "late"), ...of(r?.soon, "soon")];
}

/** Whether an item is on a day (a timed one that ends at midnight is not on the next). */
export function onDay(i: CalItem, date: string): boolean {
  if (i.start == null) return i.date <= date && date <= i.endDate;
  const n = diffDays(i.date, date);
  return n === 0 || (n > 0 && i.end! > n * 1440);
}

/** By time, what has none first: events, then what is due, then by priority. */
export function sortItems(items: CalItem[]): CalItem[] {
  return [...items].sort(
    (a, b) =>
      (a.start ?? -1) - (b.start ?? -1) ||
      KIND_ORDER[a.kind] - KIND_ORDER[b.kind] ||
      PRIORITY.indexOf(a.row?.priority ?? "none") - PRIORITY.indexOf(b.row?.priority ?? "none") ||
      a.title.localeCompare(b.title),
  );
}

/** The weeks of the month `first` begins, each day with its items. */
export function calendarMonth(first: string, weekStart: 0 | 1, items: CalItem[]): CalDay[][] {
  const month = first.slice(0, 7);
  return monthGrid(first, weekStart).map((w) => w.map((date) => ({ date, inMonth: date.slice(0, 7) === month, items: sortItems(items.filter((i) => onDay(i, date))) })));
}

/** How many tasks and events some days show (each counted once, however many days it is on). */
export function calendarCount(items: CalItem[], days: string[]): { tasks: number; events: number } {
  const tasks = new Set<string>();
  const events = new Set<string>();
  for (const i of items) if (days.some((d) => onDay(i, d))) (i.event ? events : tasks).add(i.event ? i.id : i.key);
  return { tasks: tasks.size, events: events.size };
}

/** The minutes planned on a day: what overlaps counts once. */
export function plannedMinutes(items: CalItem[], date: string): number {
  const spans = boxesOn(items, date)
    .map((b) => [b.from, b.to])
    .sort((a, b) => a[0] - b[0]);
  let total = 0;
  let at = 0;
  for (const [a, b] of spans) {
    total += Math.max(0, b - Math.max(a, at));
    at = Math.max(at, b);
  }
  return total;
}

/** "45m", "2h", "5h 30m". */
export function lengthText(min: number): string {
  const h = Math.floor(min / 60);
  const m = Math.round(min % 60);
  return [h ? `${h}h` : "", m || !h ? `${m}m` : ""].filter(Boolean).join(" ");
}

/** "14:00 – 15:00", or "14:00" when no end is written. */
export function timeLabel(i: CalItem): string {
  if (i.start == null) return "";
  return i.assumed ? clock(i.start) : `${clock(i.start)} – ${clock(i.end!)}`;
}

// ---------------------------------------------------------------------------------------------
// Where boxes go

export interface Box {
  item: CalItem;
  /** Minutes of this day it covers. */
  from: number;
  to: number;
  /** Which of how many columns side by side, and how many of them it takes. */
  col: number;
  cols: number;
  wide: number;
}

/** The shortest a box is drawn, in minutes, so that its title can be read. */
export const MIN_BOX = 20;

/** The boxes of a day's hours. Those that overlap share the width; one with room beside it
 * takes it. */
export function boxesOn(items: CalItem[], date: string): Box[] {
  const boxes: Box[] = [];
  for (const item of items) {
    if (item.start == null || !onDay(item, date)) continue;
    const n = diffDays(item.date, date) * 1440;
    boxes.push({ item, from: Math.max(0, item.start - n), to: Math.min(1440, item.end! - n), col: 0, cols: 1, wide: 1 });
  }
  boxes.sort((a, b) => a.from - b.from || b.to - a.to || a.item.title.localeCompare(b.item.title));
  const bottom = (b: Box) => Math.max(b.to, b.from + MIN_BOX);
  let group: Box[] = [];
  let end = -1;
  const close = () => {
    const cols = Math.max(0, ...group.map((b) => b.col + 1));
    for (const b of group) {
      b.cols = cols;
      while (b.col + b.wide < cols && !group.some((o) => o.col === b.col + b.wide && o.from < bottom(b) && b.from < bottom(o))) b.wide++;
    }
    group = [];
    end = -1;
  };
  for (const b of boxes) {
    if (group.length && b.from >= end) close();
    while (group.some((o) => o.col === b.col && b.from < bottom(o))) b.col++;
    group.push(b);
    end = Math.max(end, bottom(b));
  }
  close();
  return boxes;
}

export interface Bar {
  item: CalItem;
  /** The first and last of the days shown that it covers, and its line in the strip. */
  from: number;
  to: number;
  lane: number;
  /** It goes on before or after the days shown. */
  before: boolean;
  after: boolean;
}

/** The strip over the hours: what has no time, each on a line free on its days. `reserved` is
 * how many lines are taken on a day already (what is late, under today). */
export function strip(items: CalItem[], days: string[], reserved: Record<string, number> = {}): Bar[] {
  const taken: Set<number>[] = days.map((d) => new Set(Array.from({ length: reserved[d] ?? 0 }, (_, i) => i)));
  const last = days[days.length - 1];
  const all = sortItems(items.filter((i) => i.start == null && i.date <= last && i.endDate >= days[0]));
  // Long ones first, so that they are not broken up by the short ones.
  all.sort((a, b) => diffDays(b.date, b.endDate) - diffDays(a.date, a.endDate));
  return all.map((item) => {
    const from = Math.max(0, diffDays(days[0], item.date));
    const to = Math.min(days.length - 1, diffDays(days[0], item.endDate));
    let lane = 0;
    while (taken.slice(from, to + 1).some((t) => t.has(lane))) lane++;
    for (let d = from; d <= to; d++) taken[d].add(lane);
    return { item, from, to, lane, before: item.date < days[0], after: item.endDate > last };
  });
}

// ---------------------------------------------------------------------------------------------
// Changing

export type Grab = "move" | "start" | "end";

/** Where something is dropped: a day, and the minute its grabbed edge (its start, for a move) is
 * at; null: no time; undefined: the time it has. */
export interface Drop {
  date: string;
  minute?: number | null;
}

export type Change = { what: string } & ({ fields: TaskFields } | { set: EventFields });

/** Whether an item can be dragged, and by its edges. */
export function canMove(i: CalItem): boolean {
  return i.kind === "event" ? !i.event!.calendar && !i.event!.task?.done : i.kind !== "done" && i.kind !== "repeat";
}
export function canResize(i: CalItem): boolean {
  if (!canMove(i)) return false;
  return i.start != null ? !i.row?.source : i.kind === "event";
}

const same = (a: object) => Object.keys(a).length === 0;

/** What dropping an item somewhere changes; null when nothing does. */
export function change(i: CalItem, grab: Grab, to: Drop): Change | null {
  if (!canMove(i)) return null;
  return i.event ? changeEvent(i, grab, to) : changeTask(i, i.row!, grab, to);
}

function at(date: string, start: number | null, end: number | null): string {
  return `${dayDate(date)}${start == null ? "" : `, ${clock(start)}${end == null ? "" : ` – ${clock(end)}`}`}`;
}

/** A start (and end) moved to `minute`, or one edge put there; no shorter than five minutes. */
function moved(i: CalItem, grab: Grab, minute: number): { start: number; end: number | null } {
  const start = i.start!;
  const end = i.end!;
  if (grab === "start") return { start: Math.max(0, Math.min(minute, end - 5)), end };
  if (grab === "end") return { start, end: Math.max(minute, start + 5) };
  const s = Math.max(0, Math.min(1435, minute));
  return { start: s, end: i.assumed ? null : s + (end - start) };
}

function changeEvent(i: CalItem, grab: Grab, to: Drop): Change | null {
  const set: EventFields = {};
  const days = diffDays(i.date, i.endDate);
  if (grab !== "move" && i.start == null) {
    // The ends of an event over several days.
    const date = grab === "start" ? (to.date < i.endDate ? to.date : i.endDate) : i.date;
    const last = grab === "end" ? (to.date > i.date ? to.date : i.date) : i.endDate;
    if (date !== i.date) set.date = date;
    if (last !== i.endDate || (date !== i.date && last !== date)) set.end_date = last === date ? null : last;
    return same(set) ? null : { set, what: date === last ? at(date, null, null) : `${dayDate(date)} – ${dayDate(last)}` };
  }
  if (grab !== "move") {
    if (to.minute == null) return null;
    const m = moved(i, grab, to.minute + (grab === "end" ? 1440 * Math.max(0, diffDays(i.date, to.date)) : 0));
    if (m.start !== i.start) set.start = clock(m.start);
    if (grab === "end" && (m.end !== i.end || i.assumed)) {
      set.end = clock(m.end!);
      // The end's own day goes: one after midnight is the next day's without it.
      if (days) set.end_date = m.end! - m.start > 1440 ? to.date : null;
    }
    return same(set) ? null : { set, what: at(i.date, m.start, m.end) };
  }
  if (to.date !== i.date) set.date = to.date;
  let { start, end } = { start: i.start, end: i.assumed ? null : i.end };
  if (to.minute === null && i.start != null) {
    set.all_day = true;
    start = end = null;
    if (days) set.end_date = null;
  } else if (typeof to.minute === "number") {
    if (i.start == null) {
      set.start = clock(to.minute);
      set.all_day = false;
      if (days) set.end_date = null;
      start = to.minute;
    } else {
      const m = moved(i, "move", to.minute);
      if (m.start !== i.start) {
        set.start = clock(m.start);
        if (m.end != null) {
          set.end = clock(m.end);
          if (days) set.end_date = m.end > 1440 ? addDays(to.date, Math.floor((m.end - 1) / 1440)) : null;
        }
      }
      ({ start, end } = m);
    }
  }
  return same(set) ? null : { set, what: at(to.date, start, end) };
}

function changeTask(i: CalItem, row: TimelineRow, grab: Grab, to: Drop): Change | null {
  const fields: TaskFields = {};
  // GitHub has no field for a time.
  const minute = row.source ? undefined : to.minute;
  if (grab !== "move") {
    if (i.start == null || minute == null) return null;
    const m = moved(i, grab, minute + (grab === "end" ? 1440 * Math.max(0, diffDays(i.date, to.date)) : 0));
    // A line holds one day's times: an end after midnight, but less than a day later.
    const end = Math.min(m.end!, m.start + 1435);
    if (m.start === i.start && end === i.end && !i.assumed) return null;
    return { fields: { time: timeText(m.start, end) }, what: at(i.date, m.start, end) };
  }
  if (typeof minute === "number") {
    // In the hours: when to work on it. A deadline stays where it is.
    const m = i.start == null ? { start: minute, end: null } : moved(i, "move", minute);
    const planned = i.start == null ? row.scheduled : i.date;
    if (to.date !== planned || (i.kind === "due" && !row.scheduled)) fields.scheduled = to.date;
    if (i.start == null || m.start !== i.start) fields.time = timeText(m.start, m.end);
    return same(fields) ? null : { fields, what: `Planned ${at(to.date, m.start, m.end)}` };
  }
  if (i.start != null) {
    if (minute === null) {
      fields.time = null;
      if (row.scheduled !== to.date) fields.scheduled = to.date;
    } else if (to.date !== i.date) fields.scheduled = to.date;
    return same(fields) ? null : { fields, what: `Scheduled ${minute === null ? dayDate(to.date) : at(to.date, i.start, i.assumed ? null : i.end)}` };
  }
  if (to.date === i.date) return null;
  if (i.kind === "scheduled") return { fields: { scheduled: to.date }, what: `Scheduled ${dayDate(to.date)}` };
  fields.due = to.date;
  // Due before it is to be worked on: all of it moves. Dates counted from the due date do anyway.
  const n = diffDays(i.date, to.date);
  const own = [row.start_rule ? null : row.start, row.scheduled_rule ? null : row.scheduled];
  if (own.some((d) => d && d > to.date)) {
    if (own[0]) fields.start = addDays(own[0], n);
    if (own[1]) fields.scheduled = addDays(own[1], n);
  }
  return { fields, what: `Due ${dayDate(to.date)}` };
}

/** The same change by keys: days, steps of time later, or steps longer. */
export function nudge(i: CalItem, by: { days?: number; later?: number; longer?: number }): Change | null {
  if (by.days) return change(i, "move", { date: addDays(i.under ? i.date : i.date, by.days) });
  if (i.start == null) return null;
  if (by.later) return change(i, "move", { date: i.date, minute: Math.max(0, Math.min(1440 - Math.abs(by.later), i.start + by.later)) });
  if (by.longer) return canResize(i) ? change(i, "end", { date: i.date, minute: Math.max(i.start + Math.abs(by.longer), i.end! + by.longer) }) : null;
  return null;
}

/** When an item is, for typing another time, and what a typed time changes. */
export function slotOf(i: CalItem): Slot {
  return { date: i.date, start: i.start, end: i.assumed ? null : i.end };
}
export function toSlot(i: CalItem, s: Slot): Change | null {
  const before = slotOf(i);
  if (s.start == null) return change(i, "move", { date: s.date, minute: i.start == null ? undefined : null });
  if (i.row?.source) return change(i, "move", { date: s.date });
  if (s.end === before.end && s.start === before.start) return change(i, "move", { date: s.date });
  const time = { start: clock(s.start), end: s.end == null ? null : clock(s.end) };
  const what = at(s.date, s.start, s.end);
  if (i.event) {
    const set: EventFields = { ...time };
    if (s.date !== i.date) set.date = s.date;
    if (i.start == null) set.all_day = false;
    if (i.date !== i.endDate) set.end_date = null;
    return { set, what };
  }
  const fields: TaskFields = { time: timeText(s.start, s.end) };
  if (s.date !== (i.start == null ? i.row!.scheduled : i.date)) fields.scheduled = s.date;
  return { fields, what: `Planned ${what}` };
}

/** A minute on the grid's steps. */
export const snap = (minute: number, step: number) => Math.round(minute / step) * step;

/** The time a heading's text has in it ("14:00 Project meeting", "Sync 9-10:30"), as typed. */
export function timeIn(text: string): string | null {
  const one = "\\d{1,2}(?::\\d{2}|\\s*[ap]m)";
  const m = new RegExp(`(?:^|\\s|\\()((?:${one}|\\d{1,2}(?=\\s*[-–—]\\s*\\d))(?:\\s*[-–—]\\s*(?:${one}|\\d{1,2}))?)(?=$|[\\s,;:)])`, "i").exec(text);
  return m ? m[1] : null;
}
