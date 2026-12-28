// Events from the editor (P25): an inline event made into a note, a section made into an event,
// notes for a meeting, headings for the day's meetings, and their titles offered after `## `.

import type { CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { currentPath, currentView } from "../../actions";
import { api } from "../../api";
import { pickFrom } from "../../components/modals";
import { flushAll } from "../../docs";
import { currentHeading, headingsOf } from "../../editor/outline";
import { clock, parseSlot, slotText } from "../../render/dateinput";
import { host } from "../../render/host";
import { notify } from "../../state";
import type { CalendarEvent } from "../../types";
import { timeIn } from "./calendar-model";
import { addDays, todayIso } from "./dates";
import { askWhen } from "./eventdialogs";
import { eventRef, reportEventError, runEvent } from "./eventops";

/** The note open and the line the cursor is on, with what is typed saved. */
async function here(): Promise<{ path: string; line: number; raw: string; day: string | null } | null> {
  const view = currentView();
  const path = currentPath();
  if (!view || !path || !/\.md$/i.test(path)) {
    notify("Open a note first", "warn");
    return null;
  }
  const l = view.state.doc.lineAt(view.state.selection.main.head);
  await flushAll();
  const day = (await api.meta(path).catch(() => null))?.daily_date ?? null;
  return { path, line: l.number - 1, raw: l.text, day };
}

/** The event on the cursor's line, or whose section it is in: on the note's day, else today or
 * the next time it takes place, else the last. */
async function eventHere(at: { path: string; line: number; day: string | null }): Promise<CalendarEvent | null> {
  const view = currentView()!;
  const all = headingsOf(view.state);
  const heading = all[currentHeading(all, view.state.doc.lineAt(view.state.selection.main.head).to)]?.line;
  const today = todayIso();
  const mine = async (from: string, to: string) => {
    const list = (await api.eventsList({ from, to })).filter((e) => e.path === at.path && !e.task);
    return list.filter((e) => e.kind !== "note" && e.line === at.line).concat(list.filter((e) => e.kind === "section" && e.line === heading));
  };
  if (at.day) {
    const e = (await mine(at.day, at.day))[0];
    if (e) return e;
  }
  const own = /[[(]date::\s*(\d{4}-\d{2}-\d{2})/.exec(currentView()!.state.doc.line(at.line + 1).text)?.[1];
  const list = [...(await mine(addDays(today, -366), addDays(today, 366))), ...(own ? await mine(own, own) : [])];
  return list.find((e) => e.day >= today) ?? list[list.length - 1] ?? null;
}

/** Make the list item at the cursor an event note, with a link in its place. */
export async function eventToNote() {
  const at = await here();
  if (!at) return;
  const e = await eventHere(at).catch(() => null);
  if (e?.kind !== "inline") return notify("Put the cursor on an event first: a list item with a date and a [startTime:: …]", "warn");
  const ref = eventRef(e);
  const d = await runEvent(() => api.eventsToNote(ref), "Made an event note");
  if (d) host.open(d.path);
}

/** To the notes of a meeting: the one at the cursor, else one of the day's. */
export async function takeNotes() {
  const at = await here();
  if (!at) return;
  try {
    let e = await eventHere(at);
    if (!e) {
      const day = at.day ?? todayIso();
      const list = (await api.eventsList({ from: day })).filter((x) => !x.task && x.title);
      if (!list.length) return notify("No event at the cursor, and none that day", "warn");
      const names = list.map((x) => `${x.start ? `${x.start} ` : ""}${x.title}`);
      const name = await pickFrom("Take notes on", names);
      e = list[names.indexOf(name ?? "")] ?? null;
    }
    if (!e) return;
    const ref = eventRef(e);
    const d = await runEvent(() => api.eventsTakeNotes(ref), "Section made", e.title);
    if (d) host.open(d.path, { line: d.line });
  } catch (err) {
    reportEventError(err);
  }
}

/** Make the section at the cursor an event: ask when, and write it in its metadata. */
export async function eventFromHeading() {
  const view = currentView();
  const at = await here();
  if (!at || !view) return;
  const doc = view.state.doc;
  const all = headingsOf(view.state);
  const h = all[currentHeading(all, doc.lineAt(view.state.selection.main.head).to)];
  if (!h) return notify("The cursor is not under a heading", "warn");
  const raw = doc.line(h.line + 1).text;
  const base = { date: at.day ?? todayIso(), start: null, end: null };
  const found = timeIn(h.text);
  const slot = await askWhen(`When is “${h.text}”?`, base, found && parseSlot(found, base) ? found : "");
  if (!slot) return view.focus();
  const values: Record<string, unknown> = {
    ...(slot.date !== at.day ? { date: slot.date } : {}),
    ...(slot.start == null ? { allDay: true } : { startTime: clock(slot.start), endTime: slot.end == null ? null : clock(slot.end), allDay: null }),
  };
  try {
    await flushAll();
    await api.sectionSet(at.path, h.line, raw, values);
    notify(`Event: ${slotText(slot)}`);
  } catch (e) {
    reportEventError(e);
  }
  view.focus();
}

/** Headings in the daily note for its meetings that have none: the note open, else today's. */
export async function addSections() {
  const path = currentPath();
  await flushAll();
  const day = (path && (await api.meta(path).catch(() => null))?.daily_date) || todayIso();
  const d = await runEvent(() => api.eventsAddSections(day), "Headings made for the day's meetings");
  if (!d) return;
  if (!d.written) notify("Every meeting of the day has a heading, or there is none");
  if (d.path && d.path !== path) host.open(d.path, { line: d.line });
}

/** A title as a heading has it: without tags. */
const untagged = (s: string) =>
  s
    .replace(/(^|\s)#[^\s#[\](),;]+/g, "$1")
    .replace(/\s+/g, " ")
    .trim();

let cache: { path: string; at: number; list: Promise<CalendarEvent[]> } | null = null;

/** After `## ` in a daily note: that day's meetings with no section yet. */
export async function meetingCompletions(ctx: CompletionContext): Promise<CompletionResult | null> {
  const m = ctx.matchBefore(/^#{1,6} [^\n]*$/);
  const path = currentPath();
  if (!m || !path || ctx.state.doc.lineAt(ctx.pos).from !== m.from) return null;
  if (!cache || cache.path !== path || Date.now() - cache.at > 3000) cache = { path, at: Date.now(), list: api.eventsList({ path }).catch(() => []) };
  const list = (await cache.list).filter((e) => e.start && e.wants_notes && !e.notes && !e.task && e.kind !== "section");
  if (ctx.aborted || !list.length) return null;
  const from = m.from + m.text.indexOf(" ") + 1;
  return { from, options: list.map((e, i) => ({ label: untagged(e.title), detail: [e.start, e.end].filter(Boolean).join(" – "), type: "text", boost: -i })), validFor: /^[^\n]*$/ };
}
