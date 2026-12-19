// Day arithmetic on ISO dates ("2026-11-27"), in UTC so daylight-saving changes never shift a
// day. Kept free of DOM code so it can be unit tested.

export function dayNum(iso: string): number {
  const [y, m, d] = iso.split("-").map(Number);
  return Math.round(Date.UTC(y, m - 1, d) / 864e5);
}

export function fromDayNum(n: number): string {
  const d = new Date(n * 864e5);
  return `${d.getUTCFullYear()}-${String(d.getUTCMonth() + 1).padStart(2, "0")}-${String(d.getUTCDate()).padStart(2, "0")}`;
}

export const addDays = (iso: string, n: number) => fromDayNum(dayNum(iso) + n);
export const diffDays = (a: string, b: string) => dayNum(b) - dayNum(a);

/** 0 = Sunday … 6 = Saturday. */
export const weekday = (iso: string) => new Date(dayNum(iso) * 864e5).getUTCDay();
export const dayOfMonth = (iso: string) => +iso.slice(8, 10);

export function todayIso(now = new Date()): string {
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTHS_LONG = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

export const monthShort = (iso: string) => MONTHS[+iso.slice(5, 7) - 1];
export const monthLong = (iso: string) => MONTHS_LONG[+iso.slice(5, 7) - 1];
/** "27 Nov" */
export const shortDate = (iso: string) => `${dayOfMonth(iso)} ${monthShort(iso)}`;
/** "Fri 27 Nov" */
export const dayDate = (iso: string) => `${DAYS[weekday(iso)]} ${shortDate(iso)}`;

/** ISO week number. */
export function isoWeek(iso: string): number {
  const n = dayNum(iso);
  const wd = weekday(iso) || 7;
  const thursday = n + 4 - wd;
  const year = new Date(thursday * 864e5).getUTCFullYear();
  const jan1 = Math.round(Date.UTC(year, 0, 1) / 864e5);
  return Math.floor((thursday - jan1) / 7) + 1;
}

/** A range as words: "November 2026", "Nov – Dec 2026", "24 Nov 2026 – 3 Jan 2027". */
export function rangeLabel(from: string, to: string, compact: boolean): string {
  const y1 = from.slice(0, 4);
  const y2 = to.slice(0, 4);
  if (compact) {
    if (from.slice(0, 7) === to.slice(0, 7)) return `${monthLong(from)} ${y1}`;
    return y1 === y2 ? `${monthShort(from)} – ${monthShort(to)} ${y2}` : `${monthShort(from)} ${y1} – ${monthShort(to)} ${y2}`;
  }
  return `${shortDate(from)}${y1 === y2 ? "" : ` ${y1}`} – ${shortDate(to)} ${y2}`;
}

/** The badge next to a task: "3d late", "today", "5d", or for finished tasks "✓ on time". */
export function badge(r: { level: string; days_left: number; done_late: number | null; scheduled_only: boolean }): string {
  if (r.level === "done") {
    if (r.done_late == null) return "✓";
    return r.done_late > 0 ? `✓ ${r.done_late}d late` : r.done_late < 0 ? `✓ ${-r.done_late}d early` : "✓ on time";
  }
  const n = r.days_left;
  const t = n < 0 ? `${-n}d late` : n === 0 ? "today" : `${n}d`;
  return r.scheduled_only ? `⏳ ${t}` : t;
}

/** Task text for a label: links become their text, tags and leftover inline fields go. */
export function labelText(desc: string): string {
  return desc
    .replace(/\[\[(?:[^\]|]*\|)?([^\]]+)\]\]/g, (_, t) => t.replace(/^.*\//, ""))
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/[[(][\w-]+::[^\])]*[\])]/g, "")
    .replace(/(^|\s)#[^\s#]+/g, "$1")
    .replace(/[*_`~=]{1,2}([^*_`~=]+)[*_`~=]{1,2}/g, "$1")
    .replace(/\s+/g, " ")
    .trim();
}

/** A filter typed in the Deadlines view as a Tasks query line: `#tag`, plain text, or a statement. */
export function filterLine(text: string): string {
  const t = text.trim();
  if (!t) return "";
  if (/^#[^\s#]+$/.test(t)) return `tags include ${t}`;
  if (/^(not |path |tags? |description |heading |priority |filename |folder |root |status|has |no |is |due |scheduled |starts? |done |happens |recurring|blocking|\(|filter by )/i.test(t)) return t;
  return `description includes ${t}`;
}

/** The filter line for whose tasks a view shows. */
export function whoLine(who: string | undefined): string {
  if (!who) return "";
  if (who === "me") return "assignee is me";
  if (who.startsWith("team:")) return `assignee in team ${who.slice(5)}`;
  if (who.startsWith("person:")) return `assignee is ${who.slice(7)}`;
  return "";
}

/** The source line for the sources a view shows: notes, and each source not switched off. */
export function sourceLine(on: boolean | undefined, off: string[] | undefined, all: string[]): string {
  if (!on) return "";
  const shown = all.filter((s) => !off?.includes(s));
  if (shown.length === all.length) return "source is any";
  if (!shown.length) return "";
  return ["(source is notes)", ...shown.map((s) => `(source is ${s})`)].join(" OR ");
}
