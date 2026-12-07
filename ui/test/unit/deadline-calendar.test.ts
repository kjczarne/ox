import assert from "node:assert/strict";
import { test } from "node:test";
import { calendarCount, calendarMonth, calendarRange } from "../../src/plugins/timeline/calendar-model.ts";
import type { TimelineResult, TimelineRow } from "../../src/types.ts";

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
  const weeks = calendarMonth("2026-12-01", 1, r);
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
  assert.equal(calendarCount(weeks), 6);
  // No result yet: an empty month.
  assert.equal(calendarCount(calendarMonth("2026-12-01", 0, null)), 0);
});
