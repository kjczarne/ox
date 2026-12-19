// Team tasks (proposal 14), DOM-free: names in `[assignee:: …]`, estimates in hours, the
// choices of the person picker, and (for the Team tab) the load grid, the queue and triage.

import type { Member, TaskOut } from "../../types";

/** Split a list of names (`Jane, [[Joe Bloggs]]`), keeping links whole (as the core does). */
export function splitNames(s: string): string[] {
  const out: string[] = [];
  let cur = "";
  let depth = 0;
  for (const c of s) {
    if (c === "[") depth++;
    else if (c === "]") depth--;
    else if ((c === "," || c === ";") && depth <= 0) {
      if (cur.trim()) out.push(cur.trim());
      cur = "";
      continue;
    }
    cur += c;
  }
  if (cur.trim()) out.push(cur.trim());
  return out;
}

/** A name as written in a field: `[[People/Jane Doe|J]]` and `@janedoe` are `Jane Doe` and
 * `janedoe`. */
export function bareName(s: string): string {
  let t = s.trim();
  const m = /^\[\[([^\]]*)\]\]$/.exec(t);
  if (m) t = m[1].split("|")[0].split("#")[0].split("/").pop() ?? "";
  if (t.startsWith("@")) t = t.slice(1);
  return t.replace(/\s+/g, " ").trim();
}

/** Hours from an estimate: `90m`, `4h`, `1.5d`, `1d 2h`, or a bare number of hours (as the
 * core reads them). null: not hours. */
export function parseHours(s: string, dayHours = 8): number | null {
  const t = s.trim().toLowerCase();
  if (!t) return null;
  if (/^\d+(\.\d+)?$/.test(t)) return Number(t);
  const re = /\s*(\d+(?:\.\d+)?)\s*(m|mins?|minutes?|h|hrs?|hours?|d|days?)(?![a-z])/y;
  let total = 0;
  let at = 0;
  while (at < t.length) {
    re.lastIndex = at;
    const m = re.exec(t);
    if (!m) return t.slice(at).trim() ? null : total;
    const n = Number(m[1]);
    const u = m[2][0];
    total += u === "m" ? n / 60 : u === "d" ? n * dayHours : n;
    at = re.lastIndex;
  }
  return total;
}

/** Hours as a short label: `30m`, `4h`, `1.5h`. */
export function formatHours(h: number): string {
  if (h > 0 && h < 1) return `${Math.round(h * 60)}m`;
  const r = Math.round(h * 10) / 10;
  return `${r}h`;
}

export interface Choice {
  /** The name to write; "" for nobody. */
  name: string;
  label: string;
  detail: string;
  hint: string;
}

/** The person picker's rows for a query: me first, then the roster (by free hours when they are
 * known, most first), then the name as typed when nobody is called that, and nobody last. */
export function personChoices(people: Member[], me: string, query: string, free?: Map<string, number>, current: string[] = []): Choice[] {
  const q = query.trim().toLowerCase();
  const hit = (m: Member) => !q || [m.name, ...m.aliases, m.github, m.email, m.team].some((x) => x && x.toLowerCase().includes(q));
  const row = (m: Member): Choice => {
    const f = free?.get(m.name);
    const parts = [current.includes(m.name) ? "assigned" : "", f == null ? "" : `${formatHours(Math.max(0, f))} free`].filter(Boolean);
    return { name: m.name, label: m.me ? `${m.name} (me)` : m.name, detail: m.team, hint: parts.join(" · ") };
  };
  const list = people.filter(hit);
  list.sort((a, b) => {
    if (a.name === me) return -1;
    if (b.name === me) return 1;
    if (free) return (free.get(b.name) ?? -Infinity) - (free.get(a.name) ?? -Infinity) || a.name.localeCompare(b.name);
    return a.name.localeCompare(b.name);
  });
  const out = list.map(row);
  if (me && !people.some((m) => m.name === me) && (!q || me.toLowerCase().includes(q) || "me".startsWith(q))) {
    out.unshift({ name: me, label: `${me} (me)`, detail: "", hint: "" });
  }
  const typed = bareName(query);
  if (typed && !out.some((c) => c.name.toLowerCase() === typed.toLowerCase()) && typed.toLowerCase() !== "me") {
    out.push({ name: typed, label: typed, detail: "not in the roster", hint: "" });
  }
  if (!q || "nobody".startsWith(q)) out.push({ name: "", label: "Nobody", detail: "take the assignee off", hint: "" });
  return out;
}

/** The fields of a task's line, without the ones shown as chips, for its description. */
export function withoutFields(description: string, fields: { key: string; value: string }[] | undefined): string {
  let d = description;
  for (const f of fields ?? []) {
    const re = new RegExp(`\\s*[\\[(]${f.key.replace(/[.*+?^${}()|[\]\\-]/g, "\\$&")}::\\s*(?:\\[\\[[^\\]]*\\]\\]|[^\\])\\[])*?\\s*[\\])]`, "i");
    d = d.replace(re, "");
  }
  return d.trim();
}

// ---------------------------------------------------------------------------------------------
// The Team tab: the load grid, the queue and triage (core team/plan.rs)

export interface PlanColumn {
  title: string;
  start: string;
  end: string;
}

export interface PlanCell {
  capacity: number;
  load: number;
  /** Tasks counted with the default estimate. */
  unestimated: number;
  tasks: string[];
}

export interface PlanRow {
  name: string;
  team: string;
  me: boolean;
  cells: PlanCell[];
  backlog: number;
  backlog_tasks: string[];
}

/** A task in the plan: its key (`path:line`, `source:id`) and the hours it counts. */
export type PlanTask = TaskOut & { key: string; plan_hours: number; estimated: boolean };

export interface TeamLoad {
  by: "weeks" | "iterations";
  today: string;
  columns: PlanColumn[];
  rows: PlanRow[];
  unassigned: PlanRow;
  tasks: Record<string, PlanTask>;
  teams: string[];
  me: string;
}

export interface ForecastItem {
  key: string;
  task: TaskOut;
  hours: number;
  estimated: boolean;
  finish: string | null;
  at_risk: boolean;
  waits_for: string[];
}

export interface ForecastResult {
  person: string;
  week_hours: number;
  today: string;
  tasks: ForecastItem[];
}

/** How full a cell is: free, full from 85%, over past 100%; "none" with nothing either way. */
export function loadLevel(c: Pick<PlanCell, "capacity" | "load">): "none" | "free" | "full" | "over" {
  if (c.capacity <= 0) return c.load > 0 ? "over" : "none";
  const r = c.load / c.capacity;
  return r > 1 + 1e-9 ? "over" : r >= 0.85 ? "full" : "free";
}

/** The bar's width, 0 to 100 (a cell over capacity is a full bar). */
export function loadPercent(c: Pick<PlanCell, "capacity" | "load">): number {
  if (c.capacity <= 0) return c.load > 0 ? 100 : 0;
  return Math.max(0, Math.min(100, Math.round((c.load / c.capacity) * 100)));
}

/** A number of hours, shortly: `12`, `2.5`. */
export function hoursText(h: number): string {
  return Number.isInteger(Math.round(h * 10) / 10) ? String(Math.round(h)) : (Math.round(h * 10) / 10).toFixed(1);
}

/** The rows under the heading of their team, in order ("" for those without one). */
export function byTeam(rows: PlanRow[]): { team: string; rows: PlanRow[] }[] {
  const out: { team: string; rows: PlanRow[] }[] = [];
  for (const r of rows) {
    const g = out.find((x) => x.team.toLowerCase() === r.team.toLowerCase());
    if (g) g.rows.push(r);
    else out.push({ team: r.team, rows: [r] });
  }
  return out;
}

export type Missing = "assignee" | "priority" | "estimate" | "due";

/** What a task lacks for planning. */
export function missing(t: Pick<TaskOut, "assignees" | "priority" | "estimate" | "due">): Missing[] {
  const out: Missing[] = [];
  if (!(t.assignees ?? []).length) out.push("assignee");
  if (!t.priority || t.priority === "none") out.push("priority");
  if (!t.estimate) out.push("estimate");
  if (!t.due) out.push("due");
  return out;
}

/** Triage: the tasks in scope that lack something, those lacking most first. */
export function triage(tasks: PlanTask[]): { task: PlanTask; missing: Missing[] }[] {
  return tasks
    .map((task) => ({ task, missing: missing(task) }))
    .filter((x) => x.missing.length)
    .sort((a, b) => b.missing.length - a.missing.length || (a.task.due ?? "9999").localeCompare(b.task.due ?? "9999") || a.task.key.localeCompare(b.task.key));
}

export const PRIORITIES = ["lowest", "low", "none", "medium", "high", "highest"];

/** The priority one step up (`+`) or down (`-`). */
export function stepPriority(p: string | undefined, dir: 1 | -1): string {
  const i = Math.max(0, PRIORITIES.indexOf(p && PRIORITIES.includes(p) ? p : "none"));
  return PRIORITIES[Math.max(0, Math.min(PRIORITIES.length - 1, i + dir))];
}

/** A date moved by some days (YYYY-MM-DD). */
export function addDays(iso: string, n: number): string {
  const d = new Date(`${iso}T12:00:00Z`);
  d.setUTCDate(d.getUTCDate() + n);
  return d.toISOString().slice(0, 10);
}

/** The tasks of a cell, from the plan's tasks. */
export function cellTasks(load: TeamLoad, cell: PlanCell): PlanTask[] {
  return cell.tasks.map((k) => load.tasks[k]).filter(Boolean);
}

/** A forecast row's marks: due, done by, and whether it is late. */
export function forecastLine(f: ForecastItem): { due: string; finish: string; risk: boolean } {
  return { due: f.task.due ?? "", finish: f.finish ?? "not in sight", risk: f.at_risk };
}
