// Changing what the calendar shows (P25): tasks go through `setTaskFields`, events through the
// `events.*` methods, each with a notice and one Undo for everything it wrote.

import { flushAll } from "../../docs";
import { refreshFiles } from "../../actions";
import { api, RpcError } from "../../api";
import { host, type OpenMode } from "../../render/host";
import { notify } from "../../state";
import { setTaskFields, shortDescription } from "../../taskedit";
import type { CalendarEvent, EventCreate, EventDone, EventFields, EventRef, EventScope } from "../../types";
import type { CalItem, Change } from "./calendar-model";
import { askScope } from "./eventdialogs";

export const eventRef = (e: CalendarEvent): EventRef => ({ path: e.path, line: e.line, raw: e.raw, kind: e.kind, day: e.day });

export function reportEventError(e: unknown) {
  if (e instanceof RpcError && e.code === "conflict") notify("That event changed since it was drawn; try again.", "warn");
  else notify(`Event not changed: ${(e as Error)?.message ?? e}`, "error");
}

async function undo(d: EventDone) {
  try {
    if (d.renamed) await api.rename(d.renamed[1], d.renamed[0]);
    if (d.undo.length) await api.tasksUpdateMany(d.undo);
    for (const p of [d.created, ...(d.also_created ?? [])]) if (p) await api.trash(p);
    if (d.trashed) await api.rename(d.trashed, d.path);
    if (d.renamed || d.created || d.trashed) await refreshFiles();
    notify("Undone");
  } catch (e) {
    reportEventError(e);
  }
}

/** Make a change to events, and say so with Undo. Null when it failed. Notes open here are saved
 * first, so that the change starts from what is on the screen. */
export async function runEvent(f: () => Promise<EventDone>, what: string, title?: string): Promise<EventDone | null> {
  let d: EventDone;
  try {
    await flushAll();
    d = await f();
  } catch (e) {
    reportEventError(e);
    return null;
  }
  if (d.renamed || d.created || d.trashed) await refreshFiles();
  if (d.written && (d.undo.length || d.renamed || d.created || d.trashed)) {
    const done = d;
    notify([what, shortDescription(title)].filter(Boolean).join(" · "), "info", 9000, { label: "Undo", run: () => void undo(done) });
  }
  return d;
}

/** Which days a change to a repeating event is for; null: the change was called off. */
async function scopeFor(e: CalendarEvent, set: EventFields | "delete"): Promise<EventScope | null> {
  if (!e.repeat) return "all";
  const keys = set === "delete" ? [] : Object.keys(set);
  const rule = keys.includes("repeat") || keys.includes("until");
  const scopes: EventScope[] = rule ? ["later", "all"] : keys.includes("title") ? ["later", "this", "all"] : ["this", "later", "all"];
  // From the first day on, later ones are all of them.
  return askScope(e, e.day > e.first ? scopes : scopes.filter((s) => s !== "later"), set === "delete");
}

export async function changeEvent(e: CalendarEvent, set: EventFields, what: string): Promise<EventDone | null> {
  const scope = await scopeFor(e, set);
  if (!scope) return null;
  return runEvent(() => api.eventsUpdate(eventRef(e), { scope, set }), what, e.title);
}

export async function deleteEvent(e: CalendarEvent): Promise<EventDone | null> {
  const scope = await scopeFor(e, "delete");
  if (!scope) return null;
  return runEvent(() => api.eventsUpdate(eventRef(e), { scope, delete: true }), "Deleted", e.title);
}

/** Write what a drag, a key or a typed time changes. Returns whether something was written. */
export async function applyChange(i: CalItem, c: Change, opts: { push?: boolean } = {}): Promise<boolean> {
  if ("fields" in c) return !!(await setTaskFields(i.row!, c.fields, c.what, opts));
  return !!(await changeEvent(i.event!, c.set, c.what))?.written;
}

export const createEvent = (c: EventCreate) => runEvent(() => api.eventsCreate(c), c.what === "task" ? "Task made" : c.what === "section" ? "Section made" : c.what === "note" ? "Event note made" : "Event made", c.title);

/** An event note for a meeting of a calendar elsewhere, opened; the one it has, if there is one. */
export async function noteFrom(e: CalendarEvent, mode?: OpenMode) {
  const d = await runEvent(() => api.eventsFromCalendar(eventRef(e)), "Event note made", e.title);
  if (d) host.open(d.path, { line: d.line, mode });
}
