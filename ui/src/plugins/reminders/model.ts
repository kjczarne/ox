// The Reminders plugin without the DOM: when a task's `[remind:: …]` comes, what the reminder
// says, and the times typed to set or snooze one. Unit tests import it.

import { isoDay, parseTime } from "../../render/dateinput";
import type { Reminder } from "../../types";
import { dayDate, diffDays, labelText } from "../timeline/dates";

const pad = (n: number) => String(n).padStart(2, "0");
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

export { asRule, isoDay, parseTime, parseWhen, resolveRemind, ruleParts } from "../../render/dateinput";

function hhmm(d: Date): string {
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** When a reminder is for, in local time (ms); a date alone means `defaultTime` that day. */
export function remindAt(remind: string, defaultTime: string): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})(?: (\d{2}):(\d{2}))?$/.exec(remind.trim());
  if (!m) return null;
  const [h, min] = m[4] != null ? [+m[4], +m[5]] : (parseTime(defaultTime) ?? [9, 0]);
  return new Date(+m[1], +m[2] - 1, +m[3], h, min, 0, 0).getTime();
}

/** What makes a reminder the same one: its note, its task and its time. Not the line, which
 * moves as lines are added above it. */
export function reminderId(r: Pick<Reminder, "path" | "description" | "remind">): string {
  return `${r.path}\n${r.description}\n${r.remind}`;
}

export interface Timing {
  /** HH:MM for a reminder with a date alone. */
  defaultTime: string;
  /** How long after its time a reminder still shows, when Ox was closed or asleep then (ms). */
  missedMs: number;
}

/** The time a reminder Ox missed still shows within: the setting in days, and never less than
 * ten minutes (a timer in a background tab can run a minute late). */
export function missedWindow(days: number): number {
  return Math.max(days * 864e5, 10 * 60e3);
}

/** The reminders to show at `now`: their time has come, at most `missedMs` ago, and they have
 * not been shown on this device. */
export function dueNow(list: Reminder[], now: number, shown: Record<string, number>, t: Timing): Reminder[] {
  return list.filter((r) => {
    const at = remindAt(r.remind, t.defaultTime);
    return at != null && at <= now && now - at <= t.missedMs && !(reminderId(r) in shown);
  });
}

/** When the next reminder not shown yet comes, after `now`; null if none does. */
export function nextAt(list: Reminder[], now: number, shown: Record<string, number>, t: Timing): number | null {
  let next: number | null = null;
  for (const r of list) {
    const at = remindAt(r.remind, t.defaultTime);
    if (at != null && at > now && !(reminderId(r) in shown) && (next == null || at < next)) next = at;
  }
  return next;
}

/** The record of reminders shown, without those shown more than `keepMs` ago (they are past
 * the missed window, so they cannot show again). */
export function pruneShown(shown: Record<string, number>, now: number, keepMs: number): Record<string, number> {
  const out: Record<string, number> = {};
  for (const [k, at] of Object.entries(shown)) if (typeof at === "number" && now - at <= keepMs) out[k] = at;
  return out;
}

/** What a reminder says of the task's due date. */
export function dueText(due: string | null, today: string): string {
  if (!due) return "";
  const n = diffDays(today, due);
  if (n === 0) return "Due today";
  if (n === 1) return "Due tomorrow";
  if (n > 1) return `Due in ${n} days`;
  if (n === -1) return "Was due yesterday";
  return `Overdue by ${-n} days`;
}

/** A reminder's title: the task's text without links, tags or fields. */
export function titleOf(r: Pick<Reminder, "description" | "event">): string {
  return labelText(r.description) || r.description || (r.event ? "Event" : "Task");
}

/** When an event is: "14:00 – 15:00", "Tomorrow, 14:00", "Fri 15 Jan, all day". */
export function eventText(e: NonNullable<Reminder["event"]>, today: string): string {
  const n = diffDays(today, e.date);
  const day = n === 0 ? "" : n === 1 ? "Tomorrow" : n === -1 ? "Yesterday" : dayDate(e.date);
  const time = e.start ? `${e.start}${e.end ? ` – ${e.end}` : ""}` : n === 0 ? "All day" : "all day";
  return [day, time].filter(Boolean).join(", ");
}

/** A reminder's second line: when the task is due, or the event takes place, and its note. */
export function bodyOf(r: Pick<Reminder, "due" | "path" | "event">, today: string): string {
  const note = r.path.replace(/^.*\//, "").replace(/\.md$/, "");
  return [r.event ? eventText(r.event, today) : dueText(r.due, today), note].filter(Boolean).join(" · ");
}

/** When a reminder is, said relative to `now`: "in 5 min", "today at 14:30", "tomorrow at
 * 09:00", "8 min ago", "Wed 9 Dec at 09:00". */
export function whenText(at: number, now: number): string {
  const mins = Math.round((at - now) / 60e3);
  if (mins === 0) return "now";
  if (mins > 0 && mins < 60) return `in ${mins} min`;
  if (mins < 0 && mins > -60) return `${-mins} min ago`;
  const d = new Date(at);
  const days = diffDays(isoDay(new Date(now)), isoDay(d));
  const time = hhmm(d);
  if (days === 0) return `today at ${time}`;
  if (days === 1) return `tomorrow at ${time}`;
  if (days === -1) return `yesterday at ${time}`;
  const year = d.getFullYear() === new Date(now).getFullYear() ? "" : ` ${d.getFullYear()}`;
  return `${DAYS[d.getDay()]} ${d.getDate()} ${MONTHS[d.getMonth()]}${year} at ${time}`;
}

/** How long a reminder is put off: "for 15 min", "until today at 14:30". */
export function untilText(at: number, now: number): string {
  const w = whenText(at, now);
  return w.startsWith("in ") ? `for ${w.slice(3)}` : `until ${w}`;
}
