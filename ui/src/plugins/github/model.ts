// The GitHub plugin's logic, without the DOM: the status item's text, a project's items as
// board columns, filters, the queue's rows, tickets (`gh_ticket`), and the mapping of a
// project's fields that the add-project dialog edits.

import type { TaskOut } from "../../types";

/** A project or search, as `github.status` lists them. */
export interface GhSource {
  name: string;
  kind: "project" | "search";
  title: string;
  items: number | null;
  pulled: string | null;
  statuses: string[];
  /** A project's iterations, when an iteration field is mapped. */
  iterations?: { id: string; title: string; start: string; end: string }[];
  url: string | null;
}

/** An edit waiting to be pushed. */
export interface GhPending {
  id: number;
  source: string;
  item: string;
  title: string;
  field: string;
  before: unknown;
  after: unknown;
  error?: string;
  force?: boolean;
}

/** An edit not pushed because GitHub's value had changed. */
export interface GhConflict {
  id: number;
  source: string;
  item: string;
  title: string;
  field: string;
  theirs: unknown;
  mine: unknown;
}

export interface GhStatus {
  sources: GhSource[];
  pending: GhPending[];
  conflicts: GhConflict[];
  /** When the last pull that worked was (RFC 3339). */
  pulled: string | null;
  error: string | null;
  offline: boolean;
  /** Where the token comes from: "settings", "gh", or "" (not asked yet). */
  token: string;
  interval: number;
}

export interface OptionMap {
  field: string;
  [option: string]: string;
}

/** `[[plugins.github.projects]]`: a project and its mapping. */
export interface ProjectConfig {
  owner: string;
  number: number;
  status: string;
  todo: string[];
  in_progress: string[];
  done: string[];
  cancelled: string[];
  priority: OptionMap | null;
  estimate: OptionMap | null;
  start: string;
  due: string;
  scheduled: string;
  iteration: string;
  repository: string;
}

export interface ProjectField {
  id: string;
  name: string;
  /** SINGLE_SELECT, DATE, NUMBER, TEXT, ITERATION, TITLE, ASSIGNEES… */
  kind: string;
  options: [string, string][];
  iterations: { id: string; title: string; start: string; end: string }[];
}

export interface ProjectMeta {
  id: string;
  title: string;
  url: string;
  fields: ProjectField[];
}

const message = (e: unknown) => String((e as Error)?.message ?? e);

/** How long ago a time was, shortly: "just now", "4 min ago", "2 h ago", "3 d ago". */
export function ago(iso: string | null, now = Date.now()): string {
  if (!iso) return "never";
  const s = Math.max(0, Math.round((now - Date.parse(iso)) / 1000));
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  return `${Math.round(s / 86400)} d ago`;
}

/** The status item: GitHub, with what waits and what went wrong. */
export function describe(s: GhStatus | null, failed: string | null, now = Date.now()): { text: string; title: string; level: "ok" | "busy" | "warn" | "error" } {
  if (failed) return { text: "GitHub !", title: `GitHub: ${failed}`, level: "error" };
  if (!s) return { text: "GitHub", title: "GitHub: not asked yet", level: "busy" };
  if (!s.sources.length) return { text: "GitHub", title: "GitHub: no projects or searches yet (github:add-project)", level: "ok" };
  const parts = [`Last pull: ${ago(s.pulled, now)}`];
  const waiting = s.pending.length;
  if (waiting) parts.push(`${waiting} edit${waiting === 1 ? "" : "s"} waiting to be pushed`);
  if (s.conflicts.length) parts.push(`${s.conflicts.length} conflict${s.conflicts.length === 1 ? "" : "s"}: GitHub's value had changed`);
  if (s.error) parts.push(s.error);
  const title = `GitHub: ${parts.join("\n")}`;
  if (s.offline) return { text: `GitHub offline${waiting ? ` ⇡${waiting}` : ""}`, title, level: "warn" };
  if (s.conflicts.length) return { text: `GitHub ⚠${s.conflicts.length}`, title, level: "warn" };
  if (s.error) return { text: "GitHub !", title, level: "error" };
  if (waiting) return { text: `GitHub ⇡${waiting}`, title, level: "busy" };
  return { text: "GitHub", title, level: "ok" };
}

/** When the next pull is due: `interval` minutes after the last (never within a minute); null
 * when pulls only happen on github:sync. */
export function nextPullIn(lastMs: number | null, intervalMin: number, now = Date.now()): number | null {
  if (!intervalMin || intervalMin <= 0) return null;
  if (lastMs == null) return 0;
  return Math.max(60_000, intervalMin * 60_000) - (now - lastMs);
}

/** A value of a field, for the queue and conflicts. */
export function showValue(field: string, v: unknown): string {
  if (v == null || v === "") return "nothing";
  if (Array.isArray(v)) return v.length ? v.join(", ") : "nobody";
  if (field === "status") return String(v).toLowerCase().replace("_", " ");
  return String(v);
}

/** A field's name for people: `due`, `status`, `Area` for `field:Area`. */
export function fieldLabel(field: string): string {
  if (field === "status_name") return "status";
  if (field === "title") return "title";
  return field.replace(/^field:/, "");
}

/** A row of the queue: "Fix the login: due 2026-12-18 → 2026-12-19". */
export function pendingRow(p: GhPending): { label: string; detail: string } {
  return {
    label: `${p.title || p.item}: ${fieldLabel(p.field)} ${showValue(p.field, p.before)} → ${showValue(p.field, p.after)}`,
    detail: p.error ? `Not pushed: ${p.error}` : p.force ? "Pushed whatever GitHub has" : "Waiting",
  };
}

export function conflictRow(c: GhConflict): { label: string; detail: string } {
  return {
    label: `${c.title || c.item}: ${fieldLabel(c.field)}`,
    detail: `GitHub has ${showValue(c.field, c.theirs)}; yours was ${showValue(c.field, c.mine)}`,
  };
}

// ---------------------------------------------------------------------------------------------
// The board

export interface Column {
  /** The Status option, or "" for items without one. */
  name: string;
  cards: TaskOut[];
}

/** A project's items in a column per Status option, in the project's order; items without a
 * status first, in "No status", when there are any. */
export function boardColumns(tasks: TaskOut[], statuses: string[]): Column[] {
  const cols: Column[] = statuses.map((name) => ({ name, cards: [] }));
  const none: Column = { name: "", cards: [] };
  for (const t of tasks) {
    const c = cols.find((x) => x.name.toLowerCase() === (t.status_name ?? "").toLowerCase());
    (c ?? none).cards.push(t);
  }
  return none.cards.length ? [none, ...cols] : cols;
}

export interface BoardFilter {
  /** A person's name (as the roster gives it), "" for everyone, "-" for nobody's. */
  who: string;
  /** An iteration's title, "" for any, "-" for none. */
  iteration: string;
  text: string;
}

export function cardMatches(t: TaskOut, f: BoardFilter): boolean {
  const who = t.assignees ?? [];
  if (f.who === "-" && who.length) return false;
  if (f.who && f.who !== "-" && !who.some((w) => w.toLowerCase() === f.who.toLowerCase())) return false;
  const it = t.item?.iteration?.title ?? "";
  if (f.iteration === "-" && it) return false;
  if (f.iteration && f.iteration !== "-" && it !== f.iteration) return false;
  const q = f.text.trim().toLowerCase();
  if (q) {
    const hay = [t.description, t.item?.reference ?? "", ...(t.tags ?? []), ...who].join(" ").toLowerCase();
    if (!q.split(/\s+/).every((w) => hay.includes(w))) return false;
  }
  return true;
}

/** The iterations the items are in, in order of their start. */
export function iterationsOf(tasks: TaskOut[]): string[] {
  const seen = new Map<string, string>();
  for (const t of tasks) {
    const i = t.item?.iteration;
    if (i && !seen.has(i.title)) seen.set(i.title, i.start);
  }
  return [...seen.entries()].sort((a, b) => a[1].localeCompare(b[1])).map(([t]) => t);
}

/** Where a key moves the selection on the board: h/l between columns, j/k within one. */
export function moveSelection(cols: number[], at: { col: number; row: number }, key: string): { col: number; row: number } {
  const clampRow = (c: number, r: number) => Math.max(0, Math.min(r, (cols[c] ?? 1) - 1));
  const step = (dir: number) => {
    let c = at.col;
    for (;;) {
      c += dir;
      if (c < 0 || c >= cols.length) return at;
      if (cols[c] > 0) return { col: c, row: clampRow(c, at.row) };
    }
  };
  switch (key) {
    case "h":
    case "ArrowLeft":
      return step(-1);
    case "l":
    case "ArrowRight":
      return step(1);
    case "j":
    case "ArrowDown":
      return { col: at.col, row: clampRow(at.col, at.row + 1) };
    case "k":
    case "ArrowUp":
      return { col: at.col, row: clampRow(at.col, at.row - 1) };
    default:
      return at;
  }
}

// ---------------------------------------------------------------------------------------------
// Tickets

/** A `gh_ticket` on a line (`[gh_ticket:: …]`), or null. */
export function lineTicket(line: string): string | null {
  const m = /[[(]gh_ticket::\s*([^\])]+?)\s*[\])]/i.exec(line);
  return m ? m[1] : null;
}

/** An issue or pull request a line mentions: a GitHub URL or `owner/repo#N`. */
export function mentionedIssue(line: string): string | null {
  const url = /https?:\/\/[^\s/]+\/[\w.-]+\/[\w.-]+\/(?:issues|pull)\/\d+/.exec(line);
  if (url) return url[0];
  const ref = /(?:^|[\s(])([\w.-]+\/[\w.-]+#\d+)\b/.exec(line);
  return ref ? ref[1] : null;
}

/** The note's ticket, and where the strip goes: after the frontmatter, and after a heading
 * right below it. */
export function stripPlace(text: string): { ticket: string; at: number } | null {
  const fm = /^---\r?\n([\s\S]*?)\r?\n---[ \t]*(?:\r?\n|$)/.exec(text);
  if (!fm) return null;
  const m = /^gh_ticket:[ \t]*(.*)$/m.exec(fm[1]);
  let ticket = m?.[1].trim().replace(/^["']|["']$/g, "") ?? "";
  if (!ticket && m) {
    // A list: the first entry.
    const rest = fm[1].slice(m.index + m[0].length);
    ticket = /^\s*-\s*(.+)$/m.exec(rest)?.[1].trim().replace(/^["']|["']$/g, "") ?? "";
  }
  if (!ticket) return null;
  let at = fm[0].length;
  const after = text.slice(at);
  const h = /^(?:[ \t]*\r?\n)*#[ \t][^\n]*(?:\n|$)/.exec(after);
  if (h) at += h[0].length;
  return { ticket, at: Math.min(at, text.length) };
}

/** The web address of a ticket that names an issue: `owner/repo#N` on github.com, or a URL. */
export function ticketUrl(ticket: string): string | null {
  const t = ticket.trim();
  if (/^https?:\/\//.test(t)) return t;
  const m = /^([\w.-]+)\/([\w.-]+)#(\d+)$/.exec(t);
  return m ? `https://github.com/${m[1]}/${m[2]}/issues/${m[3]}` : null;
}

/** What to write as an item's `gh_ticket`: its reference, else (a draft) its ID. */
export function ticketFor(t: Pick<TaskOut, "item">): string | null {
  return t.item?.reference ?? t.item?.id ?? null;
}

// ---------------------------------------------------------------------------------------------
// The mapping

export const LEVELS = ["highest", "high", "medium", "low", "lowest"];

/** A project's fields of one kind, by name. */
export function fieldsOf(meta: ProjectMeta, ...kinds: string[]): ProjectField[] {
  return meta.fields.filter((f) => kinds.includes(f.kind));
}

/** The options of the Status field, each with the type the mapping gives it. */
export function statusTypes(p: ProjectConfig, meta: ProjectMeta): { name: string; type: "todo" | "in_progress" | "done" | "cancelled" }[] {
  const f = meta.fields.find((x) => x.name.toLowerCase() === p.status.toLowerCase());
  const has = (l: string[], o: string) => l.some((x) => x.toLowerCase() === o.toLowerCase());
  return (f?.options ?? []).map(([name]) => ({
    name,
    type: has(p.done, name) ? "done" : has(p.cancelled, name) ? "cancelled" : has(p.in_progress, name) ? "in_progress" : "todo",
  }));
}

/** The mapping with one Status option given a type. */
export function withStatusType(p: ProjectConfig, option: string, type: "todo" | "in_progress" | "done" | "cancelled"): ProjectConfig {
  const drop = (l: string[]) => l.filter((x) => x.toLowerCase() !== option.toLowerCase());
  const next = { ...p, todo: drop(p.todo), in_progress: drop(p.in_progress), done: drop(p.done), cancelled: drop(p.cancelled) };
  if (type !== "todo") next[type] = [...next[type], option];
  return next;
}

/** What is wrong with a mapping, before it is saved. */
export function mappingProblems(p: ProjectConfig, meta: ProjectMeta): string[] {
  const out: string[] = [];
  const status = meta.fields.find((x) => x.name.toLowerCase() === p.status.toLowerCase());
  if (!status || status.kind !== "SINGLE_SELECT") out.push("Pick the project's field of statuses (a single-select field).");
  else if (!p.done.length) out.push("Say which status means done.");
  if (p.repository && !/^[\w.-]+\/[\w.-]+$/.test(p.repository)) out.push(`${p.repository} is not owner/repository.`);
  return out;
}

export function errorText(e: unknown): string {
  return message(e);
}
