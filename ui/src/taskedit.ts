// Changing task lines from rendered views (the task editor, the timeline): one write per change,
// a notice saying what changed, and Undo, which puts the original line back. Repeated changes
// to the same task (nudging a date several times) share one notice and undo back to the start.

import { api, RpcError } from "./api";
import { dismissNotice, notify, config } from "./state";
import type { TaskFields } from "./types";

export interface TaskRef {
  path: string;
  line: number;
  raw: string;
  description?: string;
  /** A task from a source (a GitHub project): edits go to the source by the item's ID. */
  source?: string;
  item?: { id: string } | null;
}

export interface FieldsResult {
  path: string;
  /** Where the line is now, and what it reads (two lines when a recurring task was completed). */
  line: number;
  lines: string[];
}

let last: { path: string; latest: string; line: number; original: string; notice: number } | null = null;

export function reportTaskError(e: unknown) {
  if (e instanceof RpcError && e.code === "conflict") notify("That task changed since it was drawn; try again.", "warn");
  else notify(`Task not updated: ${(e as Error)?.message ?? e}`, "error");
}

/** A short form of a task's description for notices. */
export function shortDescription(desc: string | undefined, max = 48): string {
  const s = (desc ?? "")
    .replace(/\[\[(?:[^\]|]*\|)?([^\]]+)\]\]/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/(^|\s)#[^\s#]+/g, "")
    .replace(/\s+/g, " ")
    .trim();
  return s.length > max ? `${s.slice(0, max - 1)}…` : s;
}

async function undo(path: string, line: number, lines: string[], original: string) {
  try {
    await api.tasksUpdate(path, line, lines[0], original);
    if (lines.length > 1) await api.tasksDeleteLine(path, line + 1, lines[1]);
    notify("Undone");
  } catch (e) {
    reportTaskError(e);
  }
}

/** Change a task from a source; Undo sends the edits that take it back. */
async function setSourceFields(t: TaskRef, fields: TaskFields, what: string): Promise<FieldsResult | null> {
  let r: Awaited<ReturnType<typeof api.sourceSetFields>>;
  try {
    r = await api.sourceSetFields(t.source!, t.item!.id, fields);
  } catch (e) {
    reportTaskError(e);
    return null;
  }
  if (r.written) {
    const undo = r.undo;
    last = null;
    notify(`${what} · ${shortDescription(t.description)}`, "info", 9000, {
      label: "Undo",
      run: () =>
        void api.sourceSetFields(t.source!, t.item!.id, undo).then(
          () => notify("Undone"),
          (e) => reportTaskError(e),
        ),
    });
  }
  return { path: t.path, line: 0, lines: [] };
}

/** Write field changes to a task line (or a task from a source). Returns the result, or null if
 * nothing was written. */
export async function setTaskFields(t: TaskRef, fields: TaskFields, what: string): Promise<FieldsResult | null> {
  if (t.source && t.item) return setSourceFields(t, fields, what);
  let r: Awaited<ReturnType<typeof api.tasksSetFields>>;
  try {
    r = await api.tasksSetFields(t.path, t.line, t.raw, fields);
  } catch (e) {
    reportTaskError(e);
    return null;
  }
  if (!r.written) return { path: t.path, line: r.line, lines: r.lines };
  const continues = last && last.path === t.path && last.latest === t.raw && r.lines.length === 1;
  const original = continues ? last!.original : t.raw;
  if (continues) dismissNotice(last!.notice);
  const lines = r.lines;
  const notice = notify(`${what} · ${shortDescription(t.description)}`, "info", 9000, {
    label: "Undo",
    run: () => {
      if (last?.notice === notice) last = null;
      void undo(t.path, r.line, lines, original);
    },
  });
  last = lines.length === 1 ? { path: t.path, latest: lines[0], line: r.line, original, notice } : null;
  return { path: t.path, line: r.line, lines };
}

/** The status a task moves to when completed or reopened, from the configured statuses. */
export function nextStatus(symbol: string): string {
  const s = config()?.tasks.statuses.find((x) => x.symbol === symbol);
  if (s?.next) return s.next;
  return symbol === " " ? "x" : " ";
}
