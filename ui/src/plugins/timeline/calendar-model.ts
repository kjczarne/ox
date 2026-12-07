// The Deadlines view's calendar: which tasks go on which day of a month. No DOM, so unit tests
// can import it.

import type { TimelineResult, TimelineRow } from "../../types";
import { monthGrid } from "../calendar/grid";

/** How a task is on a day: due then, scheduled then (with no due date), finished then, or a next
 * date of a recurring task. */
export type CalKind = "due" | "scheduled" | "done" | "repeat";

export interface CalItem {
  key: string;
  kind: CalKind;
  row: TimelineRow;
}

export interface CalDay {
  date: string;
  /** In the month shown (not a day of the weeks around it). */
  inMonth: boolean;
  items: CalItem[];
}

const KIND_ORDER: Record<CalKind, number> = { due: 0, scheduled: 1, repeat: 2, done: 3 };
const PRIORITY = ["highest", "high", "medium", "none", "low", "lowest"];

/** The first and last day a month's grid shows, for asking the core for its tasks. */
export function calendarRange(first: string, weekStart: 0 | 1): { from: string; to: string } {
  const weeks = monthGrid(first, weekStart);
  return { from: weeks[0][0], to: weeks[weeks.length - 1][6] };
}

/**
 * The weeks of the month starting `first`, each day with its tasks. A task is on the day it is
 * due (a calendar shows deadlines, not the bars leading up to them); a task with only a scheduled
 * date is on that date; a finished task is on the day it was done, else its due date; a
 * recurring task also shows on its next dates. A task in several lanes is placed once. On a day,
 * what is due comes first, then by priority.
 */
export function calendarMonth(first: string, weekStart: 0 | 1, r: TimelineResult | null): CalDay[][] {
  const weeks = monthGrid(first, weekStart);
  const byDate = new Map<string, CalItem[]>();
  const put = (date: string | null, kind: CalKind, row: TimelineRow) => {
    if (!date) return;
    const list = byDate.get(date) ?? [];
    list.push({ key: row.key, kind, row });
    byDate.set(date, list);
  };
  const seen = new Set<string>();
  for (const lane of r?.lanes ?? []) {
    for (const row of lane.rows) {
      if (seen.has(row.key)) continue;
      seen.add(row.key);
      if (row.level === "done") put(row.done ?? row.due ?? row.to, "done", row);
      else if (row.scheduled_only) put(row.scheduled ?? row.to, "scheduled", row);
      else put(row.to, "due", row);
      for (const d of row.occurrences) put(d, "repeat", row);
    }
  }
  const month = first.slice(0, 7);
  return weeks.map((w) =>
    w.map((date) => ({
      date,
      inMonth: date.slice(0, 7) === month,
      items: (byDate.get(date) ?? []).sort(
        (a, b) =>
          KIND_ORDER[a.kind] - KIND_ORDER[b.kind] ||
          PRIORITY.indexOf(a.row.priority) - PRIORITY.indexOf(b.row.priority) ||
          a.row.description.localeCompare(b.row.description),
      ),
    })),
  );
}

/** How many tasks a month shows (each counted once, however many days it is on). */
export function calendarCount(weeks: CalDay[][]): number {
  const keys = new Set<string>();
  for (const w of weeks) for (const d of w) if (d.inMonth) for (const i of d.items) keys.add(i.key);
  return keys.size;
}
