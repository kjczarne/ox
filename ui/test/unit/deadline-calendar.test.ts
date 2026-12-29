import assert from "node:assert/strict";
import { test } from "node:test";
import { boxesOn, calendarCount, calendarItems, calendarMonth, calendarRange, type CalItem, canMove, canResize, change, daysOf, lengthText, nudge, plannedMinutes, shiftSpan, spanLabel, spanRange, strip, timeIn, toSlot, underToday } from "../../src/plugins/timeline/calendar-model.ts";
import { calendarWords, COLORS, eventChoice, isAddress, nextColor } from "../../src/plugins/timeline/calendars-model.ts";
import { leadingTime, parseSlot, slotText } from "../../src/render/dateinput.ts";
import type { CalendarEvent, CalendarInfo, TimelineResult, TimelineRow } from "../../src/types.ts";

const row = (key: string, extra: Partial<TimelineRow>): TimelineRow => ({
  key,
  path: "Tasks.md",
  line: 0,
  raw: `- [ ] ${key}`,
  description: key,
  status: " ",
  status_type: "TODO",
  heading: null,
  priority: "none",
  tags: [],
  start: null,
  scheduled: null,
  due: null,
  done: null,
  recurrence: null,
  from: "",
  to: "",
  scheduled_only: false,
  days_left: 0,
  level: "later",
  done_late: null,
  occurrences: [],
  id: null,
  depends_on: [],
  blocked_by: [],
  ...extra,
});

const result = (lanes: TimelineRow[][]): TimelineResult =>
  ({ lanes: lanes.map((rows, i) => ({ name: `Lane ${i}`, rows })), later: [], edges: [], total: 0, errors: [] }) as unknown as TimelineResult;

const L = { length: 30 };

test("deadline calendar: the weeks a month shows", () => {
  // December 2026 starts on a Tuesday and ends on a Thursday.
  assert.deepEqual(calendarRange("2026-12-01", 1), { from: "2026-11-30", to: "2027-01-03" });
  assert.deepEqual(calendarRange("2026-12-01", 0), { from: "2026-11-29", to: "2027-01-02" });
});

test("deadline calendar: each task on its day, once, what is due first", () => {
  const a = row("Alpha", { due: "2026-12-10", to: "2026-12-10", priority: "high" });
  const r = result([
    [
      row("Bravo", { due: "2026-12-10", to: "2026-12-10" }),
      a,
      row("Charlie", { scheduled: "2026-12-04", to: "2026-12-04", scheduled_only: true }),
      row("Delta", { due: "2026-12-05", to: "2026-12-05", done: "2026-12-02", level: "done", status: "x" }),
      row("Echo", { due: "2026-12-07", to: "2026-12-07", recurrence: "every week", occurrences: ["2026-12-14", "2026-12-21"] }),
      row("Golf", { due: "2026-12-14", to: "2026-12-14", priority: "low" }),
      row("Foxtrot", { due: "2027-01-02", to: "2027-01-02" }),
    ],
    // A task in two lanes (by tag, say) is placed once.
    [a],
  ]);
  const weeks = calendarMonth("2026-12-01", 1, calendarItems(r, L));
  const days = new Map(weeks.flat().map((d) => [d.date, d]));
  const on = (date: string) => days.get(date)!.items.map((i) => `${i.kind}:${i.key}`);
  assert.equal(weeks.length, 5);
  assert.deepEqual(on("2026-12-10"), ["due:Alpha", "due:Bravo"]);
  assert.deepEqual(on("2026-12-04"), ["scheduled:Charlie"]);
  // A finished task is on the day it was done.
  assert.deepEqual(on("2026-12-02"), ["done:Delta"]);
  assert.deepEqual(on("2026-12-05"), []);
  assert.deepEqual(on("2026-12-07"), ["due:Echo"]);
  assert.deepEqual(on("2026-12-14"), ["due:Golf", "repeat:Echo"]);
  assert.deepEqual(on("2026-12-21"), ["repeat:Echo"]);
  // Days of the weeks around the month are shown, and not counted.
  assert.equal(days.get("2027-01-02")!.inMonth, false);
  assert.deepEqual(on("2027-01-02"), ["due:Foxtrot"]);
  assert.equal(days.get("2026-11-30")!.inMonth, false);
  assert.deepEqual(calendarCount(calendarItems(r, L), daysOf("2026-12-01", "2026-12-31")), { tasks: 6, events: 0 });
  // No result yet: an empty month.
  assert.equal(calendarMonth("2026-12-01", 0, calendarItems(null, L)).flat().flatMap((d) => d.items).length, 0);
});

// The calendar with events and hours (P25). 12 January 2027 is a Tuesday.

const DAY = "2027-01-12";
const event = (title: string, extra: Partial<CalendarEvent>): CalendarEvent => ({
  key: `Notes.md:1@${DAY}`,
  path: "Notes.md",
  line: 1,
  raw: `- ${title}`,
  kind: "inline",
  title,
  day: extra.date ?? DAY,
  date: DAY,
  end_date: extra.date ?? DAY,
  start: null,
  end: null,
  all_day: false,
  repeat: null,
  first: DAY,
  until: null,
  remind: null,
  color: null,
  wants_notes: true,
  tags: [],
  notes: null,
  task: null,
  warning: null,
  ...extra,
});
const items = (rows: TimelineRow[], events: CalendarEvent[] = [], planned = true) => calendarItems({ ...result([rows]), events } as TimelineResult, { length: 30, planned });
const one = (r: TimelineRow, kind = "due") => items([r]).find((i) => i.kind === kind)!;
const ev = (extra: Partial<CalendarEvent>) => items([], [event("Sync", extra)])[0];
const time = (start: string, end: string | null = null, date = DAY) => ({ date, start, end, title: "Write" });

test("calendar: the days of each span, and the next ones", () => {
  assert.deepEqual(spanRange("day", DAY, 1), { from: DAY, to: DAY });
  assert.deepEqual(spanRange("3", DAY, 1), { from: DAY, to: "2027-01-14" });
  assert.deepEqual(spanRange("5", "2027-01-14", 1), { from: "2027-01-11", to: "2027-01-15" });
  // From a weekend, the working week to come.
  assert.equal(spanRange("5", "2027-01-16", 1).from, "2027-01-18");
  assert.equal(spanRange("5", "2027-01-17", 0).from, "2027-01-18");
  assert.deepEqual(spanRange("week", DAY, 1), { from: "2027-01-11", to: "2027-01-17" });
  assert.deepEqual(spanRange("week", DAY, 0), { from: "2027-01-10", to: "2027-01-16" });
  assert.equal(shiftSpan("5", DAY, 1), "2027-01-19");
  assert.equal(shiftSpan("3", DAY, -1), "2027-01-09");
  assert.equal(shiftSpan("month", "2027-01-31", 1), "2027-02-01");
  assert.equal(spanLabel("month", DAY, 1), "January 2027");
  assert.equal(spanLabel("day", DAY, 1), "Tue 12 Jan 2027");
});

test("calendar: a planned task is in its hours and on its due date", () => {
  const r = row("Write", { scheduled: DAY, due: "2027-01-15", to: "2027-01-15", time: time("09:00"), hours: 1.5 });
  const [a, b] = items([r]);
  assert.deepEqual([a.kind, a.date, a.start, a.end, a.assumed], ["scheduled", DAY, 540, 630, true]);
  assert.deepEqual([b.kind, b.date, b.start], ["due", "2027-01-15", null]);
  // Due the same day: once. Without a time, on the scheduled day only when asked.
  assert.equal(items([{ ...r, due: DAY }]).length, 1);
  assert.deepEqual(items([{ ...r, time: undefined }], [], false).map((i) => i.kind), ["due"]);
  assert.deepEqual(items([{ ...r, time: undefined }]).map((i) => i.kind), ["scheduled", "due"]);
});

test("calendar: events past midnight and over several days", () => {
  const late = ev({ start: "22:00", end: "01:00", end_date: "2027-01-13" });
  assert.deepEqual([late.start, late.end], [1320, 1500]);
  assert.deepEqual(boxesOn([late], DAY).map((b) => [b.from, b.to]), [[1320, 1440]]);
  assert.deepEqual(boxesOn([late], "2027-01-13").map((b) => [b.from, b.to]), [[0, 60]]);
  // One that ends at midnight is not on the next day.
  const midnight = ev({ start: "22:00", end: "00:00", end_date: "2027-01-13" });
  assert.equal(boxesOn([midnight], "2027-01-13").length, 0);
  const trip = ev({ all_day: true, end_date: "2027-01-14" });
  const days = daysOf("2027-01-13", "2027-01-15");
  assert.deepEqual(strip([trip], days).map((b) => [b.from, b.to, b.lane, b.before, b.after]), [[0, 1, 0, true, false]]);
  // Lines taken already (what is late) are left free.
  assert.equal(strip([trip], days, { "2027-01-14": 2 })[0].lane, 2);
});

test("calendar: boxes that overlap share the width", () => {
  const at = (title: string, start: string, end: string) => event(title, { key: title, start, end });
  const boxes = boxesOn(items([], [at("a", "09:00", "11:00"), at("b", "09:30", "10:00"), at("c", "10:00", "10:30"), at("d", "09:45", "10:15"), at("e", "11:00", "12:00")]), DAY);
  const by = Object.fromEntries(boxes.map((b) => [b.item.title, [b.col, b.cols, b.wide]]));
  assert.deepEqual(by, { a: [0, 3, 1], b: [1, 3, 1], d: [2, 3, 1], c: [1, 3, 1], e: [0, 1, 1] });
  // What overlaps is planned once.
  assert.equal(plannedMinutes(items([], [at("a", "09:00", "11:00"), at("b", "10:00", "11:30")]), DAY), 150);
  assert.equal(lengthText(150), "2h 30m");
});

test("calendar: what dragging a task changes", () => {
  const due = one(row("Report", { due: DAY, to: DAY }));
  assert.deepEqual(change(due, "move", { date: "2027-01-14" }), { fields: { due: "2027-01-14" }, what: "Due Thu 14 Jan" });
  assert.equal(change(due, "move", { date: DAY }), null);
  // Into the hours: planned, and due when it was.
  assert.deepEqual(change(due, "move", { date: "2027-01-11", minute: 540 }), { fields: { scheduled: "2027-01-11", time: "09:00" }, what: "Planned Mon 11 Jan, 09:00" });
  // Due before it is scheduled: all of it moves.
  const both = one(row("Report", { due: DAY, to: DAY, scheduled: "2027-01-11", start: "2027-01-04" }));
  assert.deepEqual((change(both, "move", { date: "2027-01-10" }) as any).fields, { due: "2027-01-10", scheduled: "2027-01-09", start: "2027-01-02" });
  assert.deepEqual((change(both, "move", { date: "2027-01-11" }) as any).fields, { due: "2027-01-11" });
  // One counted from the due date follows by itself.
  const ruled = one(row("Report", { due: DAY, to: DAY, scheduled: "2027-01-11", scheduled_rule: "due-1d" }));
  assert.deepEqual((change(ruled, "move", { date: "2027-01-05" }) as any).fields, { due: "2027-01-05" });

  const box = one(row("Write", { scheduled: DAY, to: DAY, scheduled_only: true, time: time("09:00", "10:30") }), "scheduled");
  const f = (c: unknown) => (c as { fields: object } | null)?.fields;
  assert.deepEqual(f(change(box, "move", { date: "2027-01-13", minute: 600 })), { scheduled: "2027-01-13", time: "10:00 - 11:30" });
  assert.deepEqual(f(change(box, "move", { date: "2027-01-13" })), { scheduled: "2027-01-13" });
  assert.deepEqual(f(change(box, "end", { date: DAY, minute: 660 })), { time: "09:00 - 11:00" });
  assert.deepEqual(f(change(box, "start", { date: DAY, minute: 570 })), { time: "09:30 - 10:30" });
  assert.deepEqual(f(change(box, "end", { date: DAY, minute: 500 })), { time: "09:00 - 09:05" });
  assert.deepEqual(f(change(box, "move", { date: DAY, minute: null })), { time: null });
  assert.deepEqual(f(nudge(box, { later: 15 })), { time: "09:15 - 10:45" });
  assert.deepEqual(f(nudge(box, { longer: -15 })), { time: "09:00 - 10:15" });
  assert.deepEqual(f(nudge(box, { days: -1 })), { scheduled: "2027-01-11" });
  // Planned in a daily note, with no date of its own: it gets one when the day changes.
  const planner = one(row("Write", { time: time("09:00") }), "scheduled");
  assert.deepEqual(f(change(planner, "move", { date: DAY, minute: 600 })), { time: "10:00" });
  assert.deepEqual(f(change(planner, "move", { date: DAY, minute: null })), { time: null, scheduled: DAY });

  // Finished ones and later dates of a recurring one stay; GitHub's have no time.
  assert.equal(change(one(row("Done", { level: "done", done: DAY }), "done"), "move", { date: "2027-01-14" }), null);
  const gh = one(row("Issue", { due: DAY, to: DAY, source: "github" }));
  assert.deepEqual(f(change(gh, "move", { date: "2027-01-14", minute: 600 })), { due: "2027-01-14" });
  // What is late is under today, and moves from its own date.
  const late = underToday({ ...result([]), late: [row("Old", { due: "2027-01-04", to: "2027-01-04" })] } as TimelineResult, L)[0];
  assert.equal(late.under, "late");
  assert.deepEqual(f(change(late, "move", { date: DAY })), { due: DAY });
});

test("calendar: what dragging an event changes", () => {
  const set = (c: unknown) => (c as { set: object } | null)?.set;
  const sync = ev({ start: "14:00", end: "15:00" });
  assert.deepEqual(set(change(sync, "move", { date: "2027-01-13", minute: 600 })), { date: "2027-01-13", start: "10:00", end: "11:00" });
  assert.deepEqual(set(change(sync, "end", { date: DAY, minute: 945 })), { end: "15:45" });
  assert.deepEqual(set(change(sync, "start", { date: DAY, minute: 810 })), { start: "13:30" });
  assert.deepEqual(set(change(sync, "move", { date: DAY, minute: null })), { all_day: true });
  assert.equal(change(sync, "move", { date: DAY, minute: 840 }), null);
  // No end written: none is, until it is resized.
  const open = ev({ start: "14:00" });
  assert.deepEqual(set(change(open, "move", { date: DAY, minute: 600 })), { start: "10:00" });
  assert.deepEqual(set(change(open, "end", { date: DAY, minute: 870 })), { end: "14:30" });
  const trip = ev({ all_day: true, end_date: "2027-01-14" });
  assert.deepEqual(set(change(trip, "end", { date: "2027-01-16" })), { end_date: "2027-01-16" });
  assert.deepEqual(set(change(trip, "start", { date: "2027-01-13" })), { date: "2027-01-13", end_date: "2027-01-14" });
  assert.deepEqual(set(change(trip, "end", { date: "2027-01-10" })), { end_date: null });
  assert.deepEqual(set(change(trip, "move", { date: "2027-01-19" })), { date: "2027-01-19" });
  assert.deepEqual(set(change(trip, "move", { date: DAY, minute: 540 })), { start: "09:00", all_day: false, end_date: null });
  // Past midnight.
  const late = ev({ start: "22:00", end: "01:00", end_date: "2027-01-13" });
  assert.deepEqual(set(change(late, "end", { date: "2027-01-13", minute: 120 })), { end: "02:00", end_date: null });
});

test("calendar: times typed", () => {
  const now = new Date(2027, 0, 12, 8, 0);
  const base = { date: DAY, start: 840, end: 900 };
  const at = (s: string, b: typeof base | { date: string; start: null; end: null } = base) => {
    const r = parseSlot(s, b, now);
    return r && slotText(r);
  };
  assert.equal(at("fri 11-13:15"), "2027-01-15 11:00-13:15");
  assert.equal(at("tomorrow 9am+1:30"), "2027-01-13 09:00-10:30");
  assert.equal(at("+2d"), "2027-01-14 14:00-15:00");
  assert.equal(at("14-15"), "2027-01-12 14:00-15:00");
  assert.equal(at("16:30"), "2027-01-12 16:30-17:30");
  assert.equal(at("1-2pm"), "2027-01-12 13:00-14:00");
  assert.equal(at("11-1pm"), "2027-01-12 11:00-13:00");
  assert.equal(at("22:00 to 1:00"), "2027-01-12 22:00-01:00");
  assert.equal(at("9 + 45m"), "2027-01-12 09:00-09:45");
  assert.equal(at("2027-02-03"), "2027-02-03 14:00-15:00");
  assert.equal(at("2027-02-03 9:00 - 10:30"), "2027-02-03 09:00-10:30");
  assert.equal(at("fri all day"), "2027-01-15");
  assert.equal(at("9", { date: DAY, start: null, end: null }), "2027-01-12 09:00");
  for (const bad of ["", "soon", "25:00", "9-9", "fri 9 or so"]) assert.equal(at(bad), null, bad);
  assert.deepEqual(leadingTime("9:00-10:30 Write"), { time: "09:00 - 10:30", rest: "Write" });
  assert.deepEqual(leadingTime("9 lives"), { time: "", rest: "9 lives" });
  // What typing one changes.
  const box = one(row("Write", { scheduled: DAY, to: DAY, scheduled_only: true, time: time("09:00") }), "scheduled") as CalItem;
  assert.deepEqual((toSlot(box, parseSlot("fri 11-13:15", { date: DAY, start: 540, end: null }, now)!) as any).fields, { scheduled: "2027-01-15", time: "11:00 - 13:15" });
  assert.deepEqual((toSlot(box, parseSlot("+1d", { date: DAY, start: 540, end: null }, now)!) as any).fields, { scheduled: "2027-01-13" });
});

test("calendar: the time a heading has in it", () => {
  assert.equal(timeIn("14:00 Project meeting"), "14:00");
  assert.equal(timeIn("Sync 9-10:30"), "9-10:30");
  assert.equal(timeIn("Sync (2pm – 3pm)"), "2pm – 3pm");
  assert.equal(timeIn("Plans for 2027"), null);
  assert.equal(timeIn("Room 12"), null);
  assert.equal(timeIn("Review of 2027-01-12"), null);
});

const theirs = { id: "work", name: "Work", uid: "u", of_day: null, url: null, description: null };

test("calendar: an event of a calendar elsewhere stays where it is", () => {
  const i = ev({ kind: "calendar", path: "calendar:work", start: "14:00", end: "15:00", calendar: theirs });
  assert.equal(canMove(i), false);
  assert.equal(canResize(i), false);
  assert.equal(change(i, "move", { date: "2027-01-13" }), null);
  assert.equal(nudge(i, { days: 1 }), null);
  assert.deepEqual(calendarCount([i], [DAY]), { tasks: 0, events: 1 });
});

test("calendars from elsewhere: colours, addresses, and how they are told of", () => {
  assert.equal(nextColor([]), COLORS[0][0]);
  assert.equal(nextColor([COLORS[0][0].toUpperCase(), COLORS[2][0]]), COLORS[1][0]);
  assert.equal(nextColor(COLORS.map(([c]) => c)), COLORS[0][0]);
  for (const a of ["https://example.org/a.ics", " webcal://example.org/x "]) assert.ok(isAddress(a), a);
  for (const a of ["example.org/a.ics", "file:///etc/passwd", "https://", ""]) assert.ok(!isAddress(a), a);
  const c: CalendarInfo = { id: "work", name: "Work", color: "", meetings: false, on: true, events: 1, fetched: null, error: null, unknown_zones: [] };
  assert.equal(calendarWords(c), "Work: 1 event");
  assert.equal(calendarWords({ ...c, error: "its server did not answer in time" }), "Work: its server did not answer in time");
  assert.equal(calendarWords({ ...c, on: false }), "Work is off");
  const e = event("Sync", { start: "14:00", calendar: theirs });
  const names = [e, e].map(eventChoice);
  assert.ok(names[0].includes("14:00 · Sync · Work") && names[1] === `${names[0]} (2)`, names.join("\n"));
});
