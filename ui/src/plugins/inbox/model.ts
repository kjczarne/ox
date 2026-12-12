// The inbox and the review, without the DOM: the items the core lists, the words searched for
// where an item may go, the last places used, the dates a task is given, and the status item.
// review.tsx and index.tsx draw them; the unit tests check them.

import { isMarkdownPath } from "../../notekind";
import { parseDateInput } from "../../render/dateinput";

/** One thing to review (`review.items`). */
export interface ReviewItem {
  /** `note`: a note in the inbox or a source folder; `task`: an open task in an old daily note. */
  kind: "note" | "task";
  path: string;
  /** `inbox`, the source folder, or `daily`. */
  from: string;
  hash: string;
  /** A note's text after its frontmatter; a task's line. */
  text: string;
  line?: number;
  /** When it was captured (`YYYY-MM-DDTHH:MM`), or the daily note's date. */
  date?: string;
  source?: string;
}

/** One file as an action changed it, for undo. */
export interface Step {
  path: string;
  before: string | null;
  after: string | null;
  trashed?: string;
}

export interface Acted {
  steps: Step[];
  target?: string;
  /** What is left of a note when only a part was acted on. */
  left?: { hash: string; text: string };
}

export interface ReviewStatus {
  inbox: number;
  sources: number;
  tasks: number;
  waiting: number;
  last: string | null;
  next: string | null;
  due: boolean;
  folder: string;
}

export type Action = "task" | "done" | "cancel" | "move" | "new" | "delete";

/** A note, and a heading in it ("" for its end). */
export interface Place {
  path: string;
  heading: string;
}

/** The review's keys, in the order the bar shows them. */
export const KEYS: { key: string; label: string; what: string }[] = [
  { key: "t", label: "Task", what: "a task in a note, with a date" },
  { key: "x", label: "Done", what: "done already: into the Work Log of its day" },
  { key: "c", label: "Cancel", what: "cancelled, [-]: a task where it is; a capture into the Work Log of its day" },
  { key: "m", label: "Move", what: "under a heading of a note" },
  { key: "n", label: "New note", what: "a note of its own" },
  { key: "s", label: "Skip", what: "leave it for the next review" },
  { key: "d", label: "Delete", what: "to the trash (a task: cancelled, as c)" },
  { key: "e", label: "Edit", what: "change the text first" },
  { key: "u", label: "Undo", what: "the last action" },
];

/** A note's frontmatter (with its closing line) and the text after it. */
/** The extension a captured file is saved under: its name's, else its type's, else `bin`
 * (`jpeg` as `jpg`). */
export function fileExt(name: string, type = ""): string {
  return (/\.([a-z0-9]{1,8})$/i.exec(name)?.[1] ?? type.split("/")[1] ?? "bin").toLowerCase().replace("jpeg", "jpg");
}

export function splitFrontmatter(text: string): [string, string] {
  const m = /^---\r?\n/.exec(text);
  if (!m) return ["", text];
  let at = m[0].length;
  for (;;) {
    const nl = text.indexOf("\n", at);
    const line = text.slice(at, nl < 0 ? text.length : nl).replace(/\r$/, "");
    const end = nl < 0 ? text.length : nl + 1;
    if (line === "---" || line === "...") return [text.slice(0, end), text.slice(end)];
    if (nl < 0) return ["", text];
    at = end;
  }
}

/** Which time `part` occurs in `text` (counting from 0) at the selection starting at `start`. */
export function nthAt(text: string, part: string, start: number): number {
  if (!part) return 0;
  let n = 0;
  for (let i = text.indexOf(part); i >= 0 && i < start; i = text.indexOf(part, i + 1)) n++;
  return n;
}

/** The last places used, newest first, each once. */
export function remember(list: Place[], p: Place, max = 8): Place[] {
  return [p, ...list.filter((q) => q.path !== p.path || q.heading !== p.heading)].slice(0, max);
}

const STOP = new Set(
  "about above after again also among another anything because been before being below between both cannot could does doing done down during each either else even every from have having here into itself just like make many more most much must need never only other ought over same shall should some such than that their them then there these they thing think this those though through today tomorrow under until upon very want well were what when where which while will with would your yours".split(" "),
);

/** The words of an item worth searching for where it may go: the longest first. */
export function keywords(text: string, max = 4): string[] {
  const plain = text
    .replace(/!\[\[[^\]]*\]\]/g, " ")
    .replace(/\[\[([^\]|#]*)[^\]]*\]\]/g, " $1 ")
    .replace(/https?:\/\/\S+/g, " ")
    .replace(/\[[\w-]+::[^\]]*\]/g, " ")
    .replace(/^\s*(?:[-*+]|\d+[.)])\s+(?:\[.\]\s+)?/gm, "");
  const seen = new Map<string, number>();
  for (const m of plain.matchAll(/[\p{L}\p{N}][\p{L}\p{N}'’-]{3,}/gu)) {
    const w = m[0].toLowerCase().replace(/['’-]+$/, "");
    if (w.length < 4 || STOP.has(w) || /^\d+$/.test(w) || seen.has(w)) continue;
    seen.set(w, seen.size);
  }
  return [...seen.keys()].sort((a, b) => b.length - a.length || seen.get(a)! - seen.get(b)!).slice(0, max);
}

/** Notes the words were found in, best first: found by more of the words, then by more
 * matches. `skip` leaves out the item's own note, the inbox and the like. */
export function rankFound(found: { word: string; hits: { path: string; total_matches: number }[] }[], skip: (path: string) => boolean, max = 6): string[] {
  const score = new Map<string, [number, number]>();
  for (const f of found) {
    for (const h of f.hits) {
      if (skip(h.path) || !isMarkdownPath(h.path)) continue;
      const s = score.get(h.path) ?? [0, 0];
      score.set(h.path, [s[0] + 1, s[1] + h.total_matches]);
    }
  }
  return [...score.entries()]
    .sort((a, b) => b[1][0] - a[1][0] || b[1][1] - a[1][1] || a[0].localeCompare(b[0]))
    .slice(0, max)
    .map(([p]) => p);
}

/** A note's name for showing: no folder, no `.md`. */
export const nameOf = (path: string) => path.replace(/^.*\//, "").replace(/\.md$/, "");

/** What an item is, for the line above it. */
export function itemLabel(it: ReviewItem): string {
  if (it.kind === "task") return `An open task in the daily note of ${it.date ?? nameOf(it.path)}`;
  if (it.from === "inbox") {
    const when = it.date ? it.date.replace("T", " ") : nameOf(it.path);
    return `Captured ${when}${it.source ? ` · ${it.source}` : ""}`;
  }
  return `${it.from} · ${nameOf(it.path)}`;
}

/** A new note's name from an item: its first line of text, without Markdown or characters a
 * file name cannot have. */
export function titleFrom(text: string): string {
  for (const raw of text.split("\n")) {
    let l = raw
      .replace(/!\[\[[^\]]*\]\]/g, "")
      .replace(/^\s*(?:[-*+]|\d+[.)])\s+(?:\[.\]\s+)?/, "")
      .replace(/^#+\s+/, "")
      .replace(/\[\[([^\]|]*\|)?([^\]]*)\]\]/g, "$2")
      .replace(/[\\/:*?"<>|#^[\]]/g, " ")
      .replace(/\s+/g, " ")
      .trim();
    if (!l) continue;
    if (l.length > 60) l = l.slice(0, 60).replace(/\s+\S*$/, "") || l.slice(0, 60);
    return l.replace(/[.\s]+$/, "");
  }
  return "Untitled";
}

/** A task's dates from what was typed: `fri` (scheduled), `due fri`, `fri due 12-24`. Empty:
 * no dates. Null when something is not a date. */
export function parseTaskDates(input: string, now = new Date()): { scheduled?: string; due?: string } | null {
  const out: { scheduled?: string; due?: string } = {};
  const words = input.trim().toLowerCase().split(/\s+/).filter(Boolean);
  let field: "scheduled" | "due" = "scheduled";
  for (let i = 0; i < words.length; i++) {
    const w = words[i];
    if (w === "due" || w === "📅") {
      field = "due";
      continue;
    }
    if (w === "scheduled" || w === "sch" || w === "⏳") {
      field = "scheduled";
      continue;
    }
    const word = w === "next" && i + 1 < words.length ? `next ${words[++i]}` : w;
    const d = parseDateInput(word, null, now);
    if (!d) return null;
    out[field] = d;
    field = "scheduled";
  }
  return out;
}

/** Picture embeds in an item's text (`![[page.jpg]]`): their link targets. */
export function imageEmbeds(text: string): string[] {
  const out: string[] = [];
  for (const m of text.matchAll(/!\[\[([^\]|#]+)(?:[|#][^\]]*)?\]\]/g)) {
    if (/\.(png|jpe?g|gif|svg|webp|bmp|avif|heic)$/i.test(m[1].trim())) out.push(m[1].trim());
  }
  return out;
}

/** The status item: what is waiting, and that a review is due. Nothing while nothing waits. */
export function statusText(s: ReviewStatus | null): { text: string; title: string; level?: "warn" } | null {
  if (!s || s.waiting === 0) return null;
  const parts = [
    s.inbox ? `${s.inbox} in ${s.folder}` : "",
    s.sources ? `${s.sources} in other folders` : "",
    s.tasks ? `${s.tasks} open task${s.tasks === 1 ? "" : "s"} in old daily notes` : "",
  ].filter(Boolean);
  const next = s.next ? `the next review is due ${s.next.replace("T", " ")}` : "no review day is set";
  return {
    text: s.due ? `📥 ${s.waiting} · review due` : `📥 ${s.waiting}`,
    title: `${parts.join(", ")}. ${s.due ? "A review is due: click to start it." : `Click to review; ${next}.`}`,
    level: s.due ? "warn" : undefined,
  };
}

/** Whether to say that a review is due: once for each due time, and only with something to
 * review. `told` is the due time already told of on this device. */
export function shouldTell(s: ReviewStatus | null, told: string | null): boolean {
  return !!s && s.due && s.waiting > 0 && !!s.next && s.next !== told;
}

/** Milliseconds until the next review is due (local time), or null. */
export function untilDue(s: ReviewStatus | null, now = Date.now()): number | null {
  if (!s?.next || s.due) return null;
  const t = new Date(`${s.next}:00`).getTime();
  return Number.isNaN(t) ? null : Math.max(0, t - now);
}
