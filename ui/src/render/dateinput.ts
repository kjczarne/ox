// Date input for rescheduling tasks: "tomorrow", "+3d", "-1d", "2w", "fri", "2026-12-01", "today";
// and times for reminders: "10m", "14:30", "tomorrow 9am".

export function todayPlus(n: number, base?: string | null, now = new Date()): string {
  const d = base ? new Date(`${base}T00:00:00`) : new Date(now);
  if (!base) d.setHours(0, 0, 0, 0);
  d.setDate(d.getDate() + n);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** A date from user input, relative to `base` (the current value) for "+N" forms. */
export function parseDateInput(s: string, base: string | null, now = new Date()): string | null {
  const t = s.trim().toLowerCase();
  if (!t) return null;
  if (/^\d{4}-\d{2}-\d{2}$/.test(t)) return t;
  if (t === "today") return todayPlus(0, null, now);
  if (t === "tomorrow") return todayPlus(1, null, now);
  if (t === "yesterday") return todayPlus(-1, null, now);
  const m = /^([+-])?(\d+)\s*([dwmy])?$/.exec(t);
  if (m) {
    const n = +m[2] * (m[1] === "-" ? -1 : 1);
    const unit = m[3] ?? "d";
    const days = unit === "w" ? 7 * n : unit === "m" ? 30 * n : unit === "y" ? 365 * n : n;
    return todayPlus(days, base, now);
  }
  // A weekday name: its next occurrence after today.
  const days = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
  const w = t.length >= 2 ? days.findIndex((d) => d.startsWith(t.replace(/^next\s+/, ""))) : -1;
  if (w >= 0) {
    const ahead = (w - now.getDay() + 7) % 7 || 7;
    return todayPlus(ahead, null, now);
  }
  return null;
}

const pad = (n: number) => String(n).padStart(2, "0");

/** A day in local time as YYYY-MM-DD. */
export function isoDay(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** A time of day: "9", "9:05", "09:05", "9.05", "9am", "9:30 pm", "21:30". */
export function parseTime(s: string): [number, number] | null {
  const m = /^(\d{1,2})(?:[:.](\d{2}))?\s*(am|pm)?$/i.exec(s.trim());
  if (!m) return null;
  let h = +m[1];
  const min = m[2] ? +m[2] : 0;
  const ap = m[3]?.toLowerCase();
  if (ap) {
    if (h < 1 || h > 12) return null;
    h = (h % 12) + (ap === "pm" ? 12 : 0);
  }
  return h > 23 || min > 59 ? null : [h, min];
}

/**
 * A time typed to set or snooze a reminder, as a `[remind:: …]` value; null if it is not one.
 * - Some time from now: "10m", "+10 min", "2h", "1d", "1w" (to the minute; `m` is minutes).
 * - A time: "14:30", "9am" (today, or tomorrow once it has passed).
 * - A day, with a time or without: "tomorrow", "fri 10:00", "+3d at 9am", "2026-12-10 9:00".
 *   A day alone stays a date alone, which reminds at the time set for dates.
 * - A time from the task's own date, which follows that date when it moves: "due-2d",
 *   "2 days before due", "scheduled 17:00", "1w before start at 9am" (see `parseRule`).
 */
export function parseWhen(input: string, now: Date): string | null {
  const s = input
    .trim()
    .toLowerCase()
    .replace(/^(\d{4}-\d{2}-\d{2})t/, "$1 ")
    .replace(/\s+/g, " ");
  if (!s) return null;
  const rule = parseRule(s);
  if (rule) return rule;
  const rel = /^\+?(\d+) ?(m|mins?|minutes?|h|hrs?|hours?|d|days?|w|weeks?)$/.exec(s);
  if (rel) {
    const n = +rel[1];
    const unit = rel[2][0];
    const d = new Date(now);
    d.setSeconds(0, 0);
    if (unit === "m") d.setMinutes(d.getMinutes() + n);
    else if (unit === "h") d.setHours(d.getHours() + n);
    else d.setDate(d.getDate() + n * (unit === "w" ? 7 : 1));
    return `${isoDay(d)} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }
  const timed = /^(.*?) ?(?:at )?(\d{1,2}(?:[:.]\d{2})? ?(?:am|pm)|\d{1,2}:\d{2})$/.exec(s);
  const time = timed ? parseTime(timed[2]) : null;
  if (timed && !time) return null;
  const dayPart = timed ? timed[1].trim() : s;
  if (!dayPart && time) {
    const d = new Date(now);
    d.setHours(time[0], time[1], 0, 0);
    if (d.getTime() <= now.getTime()) d.setDate(d.getDate() + 1);
    return `${isoDay(d)} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }
  const day = parseDateInput(dayPart, null, now);
  if (!day) return null;
  return time ? `${day} ${pad(time[0])}:${pad(time[1])}` : day;
}

// ---------------------------------------------------------------------------------------------
// Reminders relative to the task's date: `[remind:: due-2d]`, as the core reads them.

export type Anchor = "due" | "scheduled" | "start";
export interface Rule {
  anchor: Anchor;
  /** Days from the date: before is negative. */
  days: number;
  /** HH:MM, or null for the time set for a date alone. */
  time: string | null;
}
export type TaskDates = { due?: string | null; scheduled?: string | null; start?: string | null };

const UNIT = "(d|days?|w|weeks?)";
const RULE_FORM = new RegExp(`^(due|scheduled|start)(?: ?([+-]) ?(\\d{1,4}) ?${UNIT})?(?: (?:at )?(.+))?$`);
const RULE_WORDS = new RegExp(`^(\\d{1,4}) ?${UNIT} (before|after) (due|scheduled|start)(?: (?:at )?(.+))?$`);

/** The parts of a reminder relative to the task's date: "due-2d", "due - 2 days", "2 days
 * before due", "scheduled+1w 17:00", "1 week before start at 9am", "due"; null if not one. */
export function ruleParts(input: string): Rule | null {
  const s = input.trim().toLowerCase().replace(/\s+/g, " ");
  let anchor: string, sign: string | undefined, n: string | undefined, unit: string | undefined, time: string | undefined;
  const a = RULE_FORM.exec(s);
  const b = a ? null : RULE_WORDS.exec(s);
  if (a) [, anchor, sign, n, unit, time] = a;
  else if (b) {
    [, n, unit, sign, anchor, time] = b;
    sign = sign === "before" ? "-" : "+";
  } else return null;
  const t = time != null ? parseTime(time) : null;
  if (time != null && !t) return null;
  const count = n ? +n * (unit!.startsWith("w") ? 7 : 1) : 0;
  return { anchor: anchor as Anchor, days: sign === "-" ? -count : count, time: t ? `${pad(t[0])}:${pad(t[1])}` : null };
}

/** A rule as Ox writes it in `[remind:: …]`: `due-2d`, `scheduled+7d 17:00`, `start`. */
export function ruleText(r: Rule): string {
  const offset = r.days === 0 ? "" : r.days < 0 ? `${r.days}d` : `+${r.days}d`;
  return `${r.anchor}${offset}${r.time ? ` ${r.time}` : ""}`;
}

/** A reminder relative to the task's date, written as Ox writes it; null if it is not one. */
export function parseRule(input: string): string | null {
  const r = ruleParts(input);
  return r ? ruleText(r) : null;
}

/** A scheduled or start date counted from another of the task's dates ("due-2d", "2 days before
 * due"), as Ox writes it; null for one with a time, one naming the field itself, or a due date. */
export function parseDateRule(field: Anchor, input: string): string | null {
  const r = ruleParts(input);
  return r && !r.time && field !== "due" && r.anchor !== field ? ruleText(r) : null;
}

/** The days a task's dates stand for, with the rules among them worked out: one from another,
 * and null where the date named is missing (or two are counted from each other). */
export function resolveDates(d: TaskDates): Record<Anchor, string | null> {
  const out: Record<Anchor, string | null> = { due: d.due ?? null, scheduled: null, start: null };
  const fields = ["scheduled", "start"] as const;
  for (const k of fields) if (d[k] && !parseDateRule(k, d[k]!)) out[k] = d[k]!;
  for (let i = 0; i < 2; i++) for (const k of fields) if (d[k] && parseDateRule(k, d[k]!)) out[k] = resolveRemind(d[k]!, out);
  return out;
}

function shiftDay(day: string, n: number): string {
  const d = new Date(`${day}T12:00:00`);
  d.setDate(d.getDate() + n);
  return isoDay(d);
}

function daysBetween(a: string, b: string): number {
  return Math.round((Date.parse(`${b}T12:00:00Z`) - Date.parse(`${a}T12:00:00Z`)) / 864e5);
}

/** When a `[remind:: …]` value comes: a date or a date and time as it is; a rule from the
 * task's date (null if the task has no such date). */
export function resolveRemind(remind: string, dates: TaskDates): string | null {
  const r = ruleParts(remind);
  if (!r) return remind;
  const day = dates[r.anchor];
  if (!day) return null;
  const at = shiftDay(day, r.days);
  return r.time ? `${at} ${r.time}` : at;
}

/** A new time for a reminder that was a rule (a snooze), kept relative to the same date of the
 * task, so it goes on following it: 2 days before due, snoozed to 15:30 the day before due, is
 * `due-1d 15:30`. Without that date, the time itself. */
export function asRule(at: string, rule: string, dates: TaskDates): string {
  const r = ruleParts(rule);
  const m = /^(\d{4}-\d{2}-\d{2})(?: (\d{2}:\d{2}))?$/.exec(at);
  const day = r ? dates[r.anchor] : null;
  if (!r || !m || !day) return at;
  return ruleText({ anchor: r.anchor, days: daysBetween(day, m[1]), time: m[2] ?? null });
}

/** What a task line shows for its reminder (or, by `name`, a date written as a rule): when it comes, or the rule when the task lacks the
 * date it names. */
export function remindLabel(remind: string, at: string | null | undefined, name = "reminder"): { text: string; title: string; missing: boolean } {
  const r = ruleParts(remind);
  if (!r) return { text: remind, title: name, missing: false };
  if (!at) return { text: remind, title: `${name} ${remind}: the task has no ${r.anchor} date`, missing: true };
  return { text: at, title: `${name}: ${remind}`, missing: false };
}

// ---------------------------------------------------------------------------------------------
// Times of day in the calendar (P25): "fri 11-13:15", "tomorrow 9am+1:30", "+2d".

/** Minutes from midnight as HH:MM (24:00 is 00:00). */
export const clock = (min: number) => `${pad(Math.floor((min % 1440) / 60))}:${pad(min % 60)}`;

/** HH:MM as minutes from midnight. */
export function minutes(s: string | null | undefined): number | null {
  const t = s ? parseTime(s) : null;
  return t && t[0] * 60 + t[1];
}

export interface Slot {
  date: string;
  /** Minutes from midnight; null: no time (all day). */
  start: number | null;
  /** After `start` (past 1440: the next day); null: none written. */
  end: number | null;
}

const T = "\\d{1,2}(?:[:.]\\d{2})?\\s*(?:am|pm)?";
const LENGTH = /^(?:(\d{1,2}):(\d{2})|(\d+)\s*(?:h|hrs?|hours?)\s*(?:(\d{1,2})\s*(?:m|mins?|minutes?)?)?|(\d+)\s*(?:m|mins?|minutes?)|(\d+(?:\.\d+)?)\s*(?:h|hrs?|hours?)?)$/;

/** A length: "1:30", "2h", "1h30", "90m", "1.5h", "2" (hours). */
export function parseLength(s: string): number | null {
  const m = LENGTH.exec(s.trim().toLowerCase());
  if (!m) return null;
  const n = m[1] != null ? +m[1] * 60 + +m[2] : m[3] != null ? +m[3] * 60 + +(m[4] ?? 0) : m[5] != null ? +m[5] : Math.round(+m[6] * 60);
  return n > 0 && n <= 1440 ? n : null;
}

/**
 * A day and a time typed for something that is at `base`: "11-13:15", "fri 11", "tomorrow
 * 9am+1:30", "+2d" (the time stays), "all day", "fri all day". Null if it is not one.
 * A new start without an end keeps the length.
 */
export function parseSlot(input: string, base: Slot, now = new Date()): Slot | null {
  const s = input.trim().toLowerCase().replace(/[–—]/g, "-").replace(/\s+/g, " ").replace(/^(\d{4}-\d{2}-\d{2})t/, "$1 ");
  if (!s) return null;
  const day = (t: string) => (t ? parseDateInput(t, base.date, now) : base.date);
  const whole = /^(.*?)(?:^| )all[- ]?day$/.exec(s);
  if (whole) {
    const date = day(whole[1].trim());
    return date ? { date, start: null, end: null } : null;
  }
  const m = new RegExp(`^(.*?)(?:^| )(?:at )?(${T})(?: ?(?:-|to) ?(${T})| ?\\+ ?([\\d.:]+ ?[a-z]* ?\\d*m?))?$`).exec(s);
  // "3d", "2w" and a date by itself have no time in them.
  if (m) {
    const date = day(m[1].replace(/,$/, "").trim());
    let start = minutes(m[2]);
    if (!date || start == null) return null;
    if (m[3]) {
      let end = minutes(m[3]);
      if (end == null) return null;
      // "1-2pm" is in the afternoon; "11-1pm" begins before noon.
      if (/pm/.test(m[3]) && !/[ap]m/.test(m[2]) && start < 720 && start + 720 < end) start += 720;
      if (end === start) return null;
      if (end < start) end += 1440;
      return { date, start, end };
    }
    if (m[4]) {
      const n = parseLength(m[4]);
      return n ? { date, start, end: start + n } : null;
    }
    const length = base.start != null && base.end != null ? base.end - base.start : null;
    return { date, start, end: length == null ? null : start + length };
  }
  const date = day(s);
  return date ? { ...base, date } : null;
}

/** A slot as it is typed: "2027-01-12 11:00-13:15". */
export function slotText(s: Slot): string {
  if (s.start == null) return s.date;
  return `${s.date} ${clock(s.start)}${s.end == null ? "" : `-${clock(s.end)}`}`;
}

/** The time a task's text begins with (Day Planner's form), and the text after it, as the core
 * reads them. */
export function leadingTime(text: string): { time: string; rest: string } {
  const one = "\\d{1,2}:\\d{2}(?:\\s*[ap]m)?|\\d{1,2}\\s*[ap]m";
  const m = new RegExp(`^\\s*(${one})(?:\\s*[-–—]\\s*(${one}))?(?:\\s+|$)`, "i").exec(text);
  const start = minutes(m?.[1]);
  const end = minutes(m?.[2]);
  if (!m || start == null || (m[2] && end == null)) return { time: "", rest: text };
  return { time: timeText(start, end), rest: text.slice(m[0].length) };
}

/** `09:00 - 10:30`, as a task's line begins with it. */
export const timeText = (start: number, end: number | null) => (end == null ? clock(start) : `${clock(start)} - ${clock(end)}`);
