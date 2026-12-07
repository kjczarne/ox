// Who wrote each line of a note (`git:blame`): the core blames the note as its last commit has
// it; this matches those lines to the note as it is now, with unsaved edits, so that lines
// changed since are yours. DOM-free, for the unit tests.

import { diffLines } from "../../merge3";
import { nameOnly } from "../../people";
import { ago, type BlameData, type Commit, type Person } from "./model";

/** No one's: the empty line after a note's last line break. */
export const NOBODY = -2;
/** Yours: changed or added since the last commit. */
export const YOURS = -1;

/** For each line of `now`, the line of `head` it is, unchanged, or -1 (new or changed). */
export function matchLines(head: string[], now: string[]): number[] {
  const out: number[] = [];
  let a = 0;
  for (const h of diffLines(head, now)) {
    while (a < h.aStart) out.push(a++);
    for (let i = 0; i < h.lines.length; i++) out.push(-1);
    a = h.aEnd;
  }
  while (a < head.length) out.push(a++);
  return out;
}

/** Who wrote each line of the note now: an index into `data.commits`, `YOURS`, or `NOBODY`. */
export function blameNow(data: BlameData, now: string): number[] {
  const lines = now.split("\n");
  const out =
    data.text === null
      ? lines.map(() => YOURS)
      : matchLines(data.text.replace(/\r\n/g, "\n").split("\n"), lines).map((i) => (i < 0 ? YOURS : (data.lines[i] ?? NOBODY)));
  if (lines.length > 1 && lines[lines.length - 1] === "") out[out.length - 1] = NOBODY;
  return out;
}

/** The author of a line: a commit's, or yours. */
export function authorOf(data: BlameData, who: number): string {
  if (who === YOURS) return data.me.name || "You";
  return data.commits[who]?.author ?? "";
}

const day = (seconds: number) => {
  const t = new Date(seconds * 1000);
  return `${t.getFullYear()}-${String(t.getMonth() + 1).padStart(2, "0")}-${String(t.getDate()).padStart(2, "0")}`;
};

/** What hovering a line says. */
export function lineTitle(c: Commit | null, me: Person, nowMs = Date.now()): string {
  if (!c) return `${me.name || "You"}: not committed yet. Click to compare with the last commit.`;
  const when = ago(c.time, nowMs);
  const date = day(c.time);
  const parts = [`${c.author}, ${when === date ? date : `${date} (${when})`}`];
  if (c.coauthors?.length) parts.push(`with ${c.coauthors.map(nameOnly).join(", ")}`);
  parts.push(`${c.summary} (${c.id.slice(0, 7)})`);
  return `${parts.join(" · ")}. Click to see what the commit changed.`;
}

/** One line of a note's history. */
export function historyRow(c: Commit, nowMs = Date.now()): { label: string; detail: string; hint: string } {
  const with_ = c.coauthors?.length ? ` · with ${c.coauthors.map(nameOnly).join(", ")}` : "";
  return { label: c.summary || "(no message)", detail: `${c.author}${with_}`, hint: `${ago(c.time, nowMs)} · ${c.id.slice(0, 7)}` };
}
