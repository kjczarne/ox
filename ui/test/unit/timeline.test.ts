import assert from "node:assert/strict";
import { test } from "node:test";
import { parseDateInput } from "../../src/render/dateinput.ts";
import { addDays, badge, diffDays, filterLine, isoWeek, labelText, rangeLabel, weekday } from "../../src/plugins/timeline/dates.ts";

test("day arithmetic crosses months, years and daylight-saving changes", () => {
  assert.equal(addDays("2026-11-27", 5), "2026-12-02");
  assert.equal(addDays("2026-12-30", 3), "2027-01-02");
  assert.equal(addDays("2026-03-29", 1), "2026-03-30");
  assert.equal(addDays("2026-10-25", -1), "2026-10-24");
  assert.equal(diffDays("2026-11-27", "2027-01-01"), 35);
  assert.equal(weekday("2026-11-27"), 5);
  assert.equal(isoWeek("2026-11-27"), 48);
  assert.equal(isoWeek("2027-01-01"), 53);
  assert.equal(isoWeek("2026-01-01"), 1);
});

test("range labels", () => {
  assert.equal(rangeLabel("2026-11-24", "2026-11-30", true), "November 2026");
  assert.equal(rangeLabel("2026-11-24", "2026-12-18", true), "Nov – Dec 2026");
  assert.equal(rangeLabel("2026-12-20", "2027-01-10", true), "Dec 2026 – Jan 2027");
  assert.equal(rangeLabel("2026-11-13", "2027-03-18", false), "13 Nov 2026 – 18 Mar 2027");
});

test("badges say how late, how soon, or how a finished task went", () => {
  const r = (level: string, days_left: number, done_late: number | null = null, scheduled_only = false) => ({ level, days_left, done_late, scheduled_only });
  assert.equal(badge(r("over", -4)), "4d late");
  assert.equal(badge(r("today", 0)), "today");
  assert.equal(badge(r("week", 5)), "5d");
  assert.equal(badge(r("later", 3, null, true)), "⏳ 3d");
  assert.equal(badge(r("done", -2, 2)), "✓ 2d late");
  assert.equal(badge(r("done", 0, -1)), "✓ 1d early");
  assert.equal(badge(r("done", 0, 0)), "✓ on time");
});

test("labels drop tags, fields and link syntax", () => {
  assert.equal(labelText("Call [[People/Ann Lee|Ann]] about [[Projects/Grant]] #todo/later [project:: x]"), "Call Ann about Grant");
  assert.equal(labelText("Read [the paper](https://x.org) **now**"), "Read the paper now");
});

test("the view's filter box becomes a Tasks query line", () => {
  assert.equal(filterLine(""), "");
  assert.equal(filterLine("#work/grant"), "tags include #work/grant");
  assert.equal(filterLine("path includes Projects"), "path includes Projects");
  assert.equal(filterLine("not done"), "not done");
  assert.equal(filterLine("budget"), "description includes budget");
});

test("date input understands offsets both ways and weekdays", () => {
  const now = new Date(2026, 10, 27); // a Friday
  assert.equal(parseDateInput("-2d", "2026-12-01", now), "2026-11-29");
  assert.equal(parseDateInput("yesterday", null, now), "2026-11-26");
  assert.equal(parseDateInput("mon", null, now), "2026-11-30");
  assert.equal(parseDateInput("fri", null, now), "2026-12-04");
  assert.equal(parseDateInput("next tuesday", null, now), "2026-12-01");
});
