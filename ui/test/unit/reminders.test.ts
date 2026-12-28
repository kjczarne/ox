import assert from "node:assert/strict";
import { test } from "node:test";
import { asRule, parseDateRule, parseRule, parseTime, parseWhen, remindLabel, resolveDates, resolveRemind, ruleParts } from "../../src/render/dateinput.ts";
import { bodyOf, dueNow, dueText, eventText, missedWindow, nextAt, pruneShown, reminderId, remindAt, titleOf, untilText, whenText } from "../../src/plugins/reminders/model.ts";
import type { Reminder } from "../../src/types.ts";

const at = (y: number, mo: number, d: number, h = 0, mi = 0) => new Date(y, mo - 1, d, h, mi).getTime();
const rem = (remind: string, extra: Partial<Reminder> = {}): Reminder => ({
  path: "Home/Chores.md",
  line: 3,
  raw: `- [ ] Pay rent [remind:: ${remind}]`,
  description: "Pay rent",
  status: " ",
  remind,
  due: null,
  scheduled: null,
  priority: "none",
  recurrence: null,
  ...extra,
});

test("reminders: times of day and the time a reminder is for", () => {
  assert.deepEqual(parseTime("9"), [9, 0]);
  assert.deepEqual(parseTime("09:05"), [9, 5]);
  assert.deepEqual(parseTime("9.30"), [9, 30]);
  assert.deepEqual(parseTime("9am"), [9, 0]);
  assert.deepEqual(parseTime("12am"), [0, 0]);
  assert.deepEqual(parseTime("12:15 PM"), [12, 15]);
  assert.deepEqual(parseTime("9:30pm"), [21, 30]);
  assert.equal(parseTime("24:00"), null);
  assert.equal(parseTime("13pm"), null);
  assert.equal(parseTime("noon"), null);
  assert.equal(remindAt("2026-12-09 14:30", "09:00"), at(2026, 12, 9, 14, 30));
  // A date alone: the time set for dates; a bad setting falls back to 09:00.
  assert.equal(remindAt("2026-12-09", "07:45"), at(2026, 12, 9, 7, 45));
  assert.equal(remindAt("2026-12-09", "soon"), at(2026, 12, 9, 9, 0));
  assert.equal(remindAt("{{date}}", "09:00"), null);
});

test("reminders: what is due now, what comes next, and each shows once", () => {
  const t = { defaultTime: "09:00", missedMs: missedWindow(7) };
  const now = at(2026, 12, 9, 10, 0);
  const list = [
    rem("2026-12-09 09:59"), // just came
    rem("2026-12-09", { description: "Date alone" }), // 09:00 today
    rem("2026-11-20", { description: "Too old" }), // past the missed window
    rem("2026-12-09 10:30", { description: "Later" }),
    rem("2026-12-10 08:00", { description: "Tomorrow" }),
  ];
  assert.deepEqual(
    dueNow(list, now, {}, t).map((r) => r.description),
    ["Pay rent", "Date alone"],
  );
  const shown = { [reminderId(list[0])]: now };
  assert.deepEqual(
    dueNow(list, now, shown, t).map((r) => r.description),
    ["Date alone"],
  );
  assert.equal(nextAt(list, now, shown, t), at(2026, 12, 9, 10, 30));
  assert.equal(nextAt(list, now, { [reminderId(list[3])]: 1 }, t), at(2026, 12, 10, 8, 0));
  assert.equal(nextAt([], now, {}, t), null);
  // With no missed window, only what came in the last ten minutes.
  const strict = { defaultTime: "09:00", missedMs: missedWindow(0) };
  assert.deepEqual(
    dueNow(list, now, {}, strict).map((r) => r.description),
    ["Pay rent"],
  );
  // A snoozed reminder (a new time) is a new reminder; the line does not matter.
  assert.notEqual(reminderId(rem("2026-12-09 10:15")), reminderId(list[0]));
  assert.equal(reminderId({ ...list[0], line: 40 }), reminderId(list[0]));
  // The record forgets what was shown long ago.
  assert.deepEqual(pruneShown({ a: now - 10 * 864e5, b: now - 864e5, c: "x" as unknown as number }, now, 7 * 864e5), { b: now - 864e5 });
});

test("reminders: what a reminder says", () => {
  assert.equal(dueText(null, "2026-12-09"), "");
  assert.equal(dueText("2026-12-09", "2026-12-09"), "Due today");
  assert.equal(dueText("2026-12-10", "2026-12-09"), "Due tomorrow");
  assert.equal(dueText("2026-12-14", "2026-12-09"), "Due in 5 days");
  assert.equal(dueText("2026-12-08", "2026-12-09"), "Was due yesterday");
  assert.equal(dueText("2026-12-01", "2026-12-09"), "Overdue by 8 days");
  assert.equal(titleOf({ description: "Call [[People/Ann|Ann]] about #work the [lease](https://x.y)" }), "Call Ann about the lease");
  assert.equal(bodyOf({ due: "2026-12-10", path: "Home/Chores.md" }, "2026-12-09"), "Due tomorrow · Chores");
  assert.equal(bodyOf({ due: null, path: "Inbox.md" }, "2026-12-09"), "Inbox");
  const now = at(2026, 12, 9, 10, 0);
  assert.equal(whenText(now + 20e3, now), "now");
  assert.equal(whenText(now + 5 * 60e3, now), "in 5 min");
  assert.equal(whenText(now - 8 * 60e3, now), "8 min ago");
  assert.equal(whenText(at(2026, 12, 9, 14, 30), now), "today at 14:30");
  assert.equal(whenText(at(2026, 12, 10, 9, 0), now), "tomorrow at 09:00");
  assert.equal(whenText(at(2026, 12, 8, 9, 0), now), "yesterday at 09:00");
  assert.equal(whenText(at(2026, 12, 16, 9, 0), now), "Wed 16 Dec at 09:00");
  assert.equal(whenText(at(2027, 1, 4, 9, 0), now), "Mon 4 Jan 2027 at 09:00");
  assert.equal(untilText(now + 15 * 60e3, now), "for 15 min");
  assert.equal(untilText(at(2026, 12, 10, 9, 0), now), "until tomorrow at 09:00");
});

test("reminders: times typed to set or snooze one", () => {
  const now = new Date(2026, 11, 9, 10, 20, 45); // Wed 9 Dec 2026, 10:20:45
  assert.equal(parseWhen("10m", now), "2026-12-09 10:30");
  assert.equal(parseWhen("+90 min", now), "2026-12-09 11:50");
  assert.equal(parseWhen("2h", now), "2026-12-09 12:20");
  assert.equal(parseWhen("1d", now), "2026-12-10 10:20");
  assert.equal(parseWhen("1w", now), "2026-12-16 10:20");
  assert.equal(parseWhen("14:30", now), "2026-12-09 14:30");
  // A time that has passed today is tomorrow's.
  assert.equal(parseWhen("9am", now), "2026-12-10 09:00");
  assert.equal(parseWhen("tomorrow", now), "2026-12-10");
  assert.equal(parseWhen("tomorrow 9am", now), "2026-12-10 09:00");
  assert.equal(parseWhen("Tomorrow at 18:15", now), "2026-12-10 18:15");
  assert.equal(parseWhen("fri 10:00", now), "2026-12-11 10:00");
  assert.equal(parseWhen("+3d at 9am", now), "2026-12-12 09:00");
  assert.equal(parseWhen("2026-12-24", now), "2026-12-24");
  assert.equal(parseWhen("2026-12-24 7:05", now), "2026-12-24 07:05");
  assert.equal(parseWhen("2026-12-24T07:05", now), "2026-12-24 07:05");
  assert.equal(parseWhen("", now), null);
  assert.equal(parseWhen("soon", now), null);
  assert.equal(parseWhen("tomorrow 25:00", now), null);
});

test("reminders: a time from the task's own date (due-2d), as typed and as written", () => {
  // Typed in several ways, written one way, as the core reads it.
  assert.equal(parseRule("due-2d"), "due-2d");
  assert.equal(parseRule("Due - 2 days"), "due-2d");
  assert.equal(parseRule("2 days before due"), "due-2d");
  assert.equal(parseRule("1w before scheduled at 5pm"), "scheduled-7d 17:00");
  assert.equal(parseRule("scheduled+1 week 17:30"), "scheduled+7d 17:30");
  assert.equal(parseRule("3d after start"), "start+3d");
  assert.equal(parseRule("start 9am"), "start 09:00");
  assert.equal(parseRule("due"), "due");
  assert.equal(parseRule("due-0d"), "due");
  for (const bad of ["due-2h", "due 2d", "done-1d", "due-1d 25:00", "tomorrow"]) assert.equal(parseRule(bad), null, bad);
  assert.deepEqual(ruleParts("due-2d 08:00"), { anchor: "due", days: -2, time: "08:00" });
  // parseWhen, behind reminders:set and the task editor, takes them too.
  const now = new Date(2026, 11, 7, 10, 0);
  assert.equal(parseWhen("2 days before due", now), "due-2d");
  assert.equal(parseWhen("tomorrow 9am", now), "2026-12-08 09:00");

  // When it comes, from the task's dates; never without the date it names.
  const dates = { due: "2026-12-20", scheduled: "2026-12-10", start: null };
  assert.equal(resolveRemind("due-2d", dates), "2026-12-18");
  assert.equal(resolveRemind("due-2d 08:00", dates), "2026-12-18 08:00");
  assert.equal(resolveRemind("scheduled+7d", dates), "2026-12-17");
  assert.equal(resolveRemind("due-30d", dates), "2026-11-20");
  assert.equal(resolveRemind("start", dates), null);
  assert.equal(resolveRemind("2026-12-09 09:00", dates), "2026-12-09 09:00");

  // A snooze keeps a rule relative to the same date.
  assert.equal(asRule("2026-12-19 15:30", "due-2d", dates), "due-1d 15:30");
  assert.equal(asRule("2026-12-20", "due-2d", dates), "due");
  assert.equal(asRule("2026-12-22 09:00", "due-2d", dates), "due+2d 09:00");
  assert.equal(asRule("2026-12-19 15:30", "start-1d", dates), "2026-12-19 15:30");

  // A task line shows when it comes, or the rule, marked, without the date.
  assert.deepEqual(remindLabel("due-2d", "2026-12-18"), { text: "2026-12-18", title: "reminder: due-2d", missing: false });
  assert.deepEqual(remindLabel("start-1d", null), { text: "start-1d", title: "reminder start-1d: the task has no start date", missing: true });
  assert.deepEqual(remindLabel("2026-12-09", "2026-12-09"), { text: "2026-12-09", title: "reminder", missing: false });
});

test("tasks: scheduled and start dates counted from another date", () => {
  assert.equal(parseDateRule("start", "2 days before due"), "due-2d");
  assert.equal(parseDateRule("scheduled", "start+1w"), "start+7d");
  assert.equal(parseDateRule("start", "start-1d"), null, "not from itself");
  assert.equal(parseDateRule("start", "due-1d 09:00"), null, "a date has no time");
  assert.equal(parseDateRule("due", "start+1d"), null, "a due date is a day");
  assert.equal(parseDateRule("start", "2026-12-01"), null);
  assert.deepEqual(resolveDates({ due: "2026-12-20", scheduled: "due-2d", start: "scheduled-7d" }), { due: "2026-12-20", scheduled: "2026-12-18", start: "2026-12-11" });
  assert.deepEqual(resolveDates({ due: "2026-12-20", scheduled: "start+1d", start: "due-7d" }), { due: "2026-12-20", scheduled: "2026-12-14", start: "2026-12-13" });
  assert.deepEqual(resolveDates({ scheduled: "start+1d", start: "scheduled-1d" }), { due: null, scheduled: null, start: null });
  assert.deepEqual(remindLabel("due-2d", null, "start date"), { text: "due-2d", title: "start date due-2d: the task has no due date", missing: true });
});

test("reminders: an event says when it takes place", () => {
  const e = { date: "2027-01-12", start: "14:00", end: "15:00" };
  assert.equal(eventText(e, "2027-01-12"), "14:00 – 15:00");
  assert.equal(eventText({ ...e, end: null }, "2027-01-11"), "Tomorrow, 14:00");
  assert.equal(eventText({ ...e, start: null, end: null }, "2027-01-12"), "All day");
  assert.equal(bodyOf(rem("start-15m", { event: e }), "2027-01-12"), "14:00 – 15:00 · Chores");
});
