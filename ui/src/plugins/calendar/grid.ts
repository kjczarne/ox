// Month grids for the calendar. No DOM, so unit tests can import it.

import { addDays, weekday } from "../timeline/dates";

export const monthStart = (iso: string) => `${iso.slice(0, 7)}-01`;
export function shiftMonth(first: string, n: number): string {
  let y = +first.slice(0, 4);
  let m = +first.slice(5, 7) - 1 + n;
  y += Math.floor(m / 12);
  m = ((m % 12) + 12) % 12;
  return `${y}-${String(m + 1).padStart(2, "0")}-01`;
}

/** The weeks shown for a month: whole weeks from the first to the last day of the month. */
export function monthGrid(first: string, weekStart: 0 | 1): string[][] {
  const back = (weekday(first) - weekStart + 7) % 7;
  let d = addDays(first, -back);
  const next = shiftMonth(first, 1);
  const weeks: string[][] = [];
  while (d < next || weeks.length === 0) {
    const w: string[] = [];
    for (let i = 0; i < 7; i++) {
      w.push(d);
      d = addDays(d, 1);
    }
    weeks.push(w);
  }
  return weeks;
}
