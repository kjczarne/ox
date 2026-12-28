// Flashcards (P24) without a DOM: a card's parts for drawing it, the text the commands write,
// decks as a tree, and what the status bar and the reminder say. What a card is, for reviewing,
// is the core's (crates/ox-core/src/flashcards/format.rs), after standard/flashcards.

import { attrGet, definitionAt, definitionFollows, divFence, spanAt, type Attrs } from "../../editor/pandoc";

/** Which card: by its ID, or by its note and question while it has none. */
export interface CardRef {
  id: string | null;
  path: string;
  line: number;
  front: string;
}

/** A card as it is asked. `stage`: 0 new, 1 learning, 2 in review, 3 learning again. */
export interface Asked {
  key: string | null;
  ask: string;
  ref: CardRef;
  kind: "basic" | "cloze" | "term";
  deck: string;
  tags: string[];
  front: string;
  back: string;
  stage: number;
  /** How long until it comes again for each grade (ms). */
  grades: number[];
}

export interface Counts {
  new: number;
  learning: number;
  due: number;
}

export interface Next {
  card: Asked | null;
  left: Counts;
  /** How long until a card being learnt comes, when nothing else is left (ms). */
  wait: number | null;
  held: { new: number; due: number };
  /** What was written to the log, to undo it. */
  lines?: [number, string][];
}

export interface Deck extends Counts {
  name: string;
  cards: number;
}

export interface DeckList {
  decks: Deck[];
  left: Counts;
  aside: { why: "suspended" | "buried" | "duplicate"; ref: CardRef; ask: string; deck: string; front: string }[];
}

export interface CardsStatus {
  left: Counts;
  /** How many cards there will be on each day, from today. */
  days: { date: string; cards: number }[];
  wait: number | null;
  cards: number;
}

export interface Stats {
  past: { date: string; grades: number[]; new: number }[];
  coming: { date: string; cards: number }[];
  remembered: { days: number; asked: number; kept: number }[];
  goal: number;
  stages: { new: number; learning: number; review: number; suspended: number };
  streak: number;
}

export interface NoteCard {
  ref: CardRef;
  end: number;
  kind: Asked["kind"];
  deck: string;
  both: boolean;
  duplicate: boolean;
  asks: { ask: string; stage: number; due: number | null; days: number | null; suspended: boolean; buried: boolean }[];
}

export const total = (c: Counts) => c.new + c.learning + c.due;
export const plural = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;

// ---------------------------------------------------------------------------------------------
// A card's text

const CODE = /^\s*(`{3,}|~{3,})/;

/** Go through lines that are not code, with how many divs are open around each. */
function* plainLines(lines: string[]): Generator<{ i: number; line: string; depth: number; fence: ReturnType<typeof divFence> }> {
  let code: string | null = null;
  let depth = 0;
  for (let i = 0; i < lines.length; i++) {
    const m = CODE.exec(lines[i]);
    if (code) {
      if (m && m[1].startsWith(code) && !lines[i].trim().slice(m[1].length).trim()) code = null;
      continue;
    }
    if (m) {
      code = m[1];
      continue;
    }
    const fence = divFence(lines[i]);
    if (fence && !fence.attrs) depth = Math.max(0, depth - 1);
    yield { i, line: lines[i], depth, fence };
    if (fence?.attrs) depth++;
  }
}

/** The question and the answer in a `.flashcard` div's text: parted by `. . .`, or its fields.
 * The answer is null when there is none (a card of clozes). */
export function sides(source: string): { front: string; back: string | null } {
  const lines = source.split("\n");
  const text = (a: number, b: number) => lines.slice(a, b).join("\n").replace(/^(\s*\n)+/, "").trimEnd();
  const fields: string[] = [];
  let from = -1;
  for (const { i, line, depth, fence } of plainLines(lines)) {
    if (depth === 0 && line.trim() === ". . .") return { front: text(0, i), back: text(i + 1, lines.length) };
    if (depth !== 0 || !fence) continue;
    if (fence.attrs?.classes.includes("field")) from = i + 1;
    else if (!fence.attrs && from >= 0) {
      fields.push(text(from, i));
      from = -1;
    }
  }
  const filled = fields.filter((f) => f.trim());
  if (!filled.length) return { front: text(0, lines.length), back: null };
  // With clozes, the field that has them is the text.
  const at = Math.max(0, filled.findIndex(hasCloze));
  const [front] = filled.splice(at, 1);
  return { front, back: filled.length ? filled.join("\n\n") : null };
}

function hasCloze(text: string): boolean {
  for (let i = text.indexOf("["); i >= 0; i = text.indexOf("[", i + 1)) if (spanAt(text, i)?.attrs.classes.includes("cloze")) return true;
  return false;
}

/** The terms of a `.flashcards` div's text: each one's ID, and its text. */
export function terms(source: string): { id: string | null; front: string }[] {
  const lines = source.split("\n");
  const out: { id: string | null; front: string }[] = [];
  for (const { i, line, depth, fence } of plainLines(lines)) {
    if (depth || fence || !line.trim() || line.startsWith("    ") || definitionAt(line) >= 0 || (i > 0 && lines[i - 1].trim())) continue;
    const def = [i + 1, i + 2].find((j) => lines[j]?.trim());
    if (def === undefined || definitionAt(lines[def]) < 0 || !definitionFollows(lines.slice(0, def))) continue;
    const t = line.trim();
    const s = spanAt(t, 0);
    out.push(s && s.end === t.length ? { id: s.attrs.id ?? null, front: t.slice(1, s.textEnd) } : { id: null, front: t });
  }
  return out;
}

/** The card (a `.flashcard` or `.flashcards` div) around line `line`, from 0: its fences. */
export function cardAt(lines: string[], line: number): { open: number; close: number; attrs: Attrs } | null {
  const open: { at: number; attrs: Attrs; card: boolean }[] = [];
  for (const { i, fence } of plainLines(lines)) {
    if (!fence) continue;
    if (fence.attrs) {
      const card = fence.attrs.classes.some((c) => c === "flashcard" || c === "flashcards") && !open.some((o) => o.card);
      open.push({ at: i, attrs: fence.attrs, card });
    } else {
      const o = open.pop();
      if (o?.card && o.at <= line && i >= line) return { open: o.at, close: i, attrs: o.attrs };
    }
    if (i > line && !open.some((o) => o.card && o.at <= line)) return null;
  }
  return null;
}

/** The number of the next cloze in a card's text. */
export function nextCloze(text: string): number {
  let n = 0;
  let unnumbered = 0;
  for (let i = text.indexOf("["); i >= 0; i = text.indexOf("[", i + 1)) {
    const s = spanAt(text, i);
    if (!s?.attrs.classes.includes("cloze")) continue;
    const v = Number(attrGet(s.attrs, "n"));
    if (Number.isInteger(v) && v > 0) n = Math.max(n, v);
    else unnumbered++;
  }
  return n + unnumbered + 1;
}

/** A new card, and where the cursor goes in it (in the question, or in the answer when the
 * question is given). */
export function newCard(id: string, both: boolean, question = ""): { text: string; cursor: number } {
  const head = `::: {.flashcard #${id}${both ? " .both" : ""}}\n`;
  const q = question.trim();
  const text = `${head}${q}\n\n. . .\n\n\n:::`;
  return { text, cursor: q ? text.length - 4 : head.length };
}

/** The lines of a list as a `.flashcards` div: `term: definition` (also `term :: definition`,
 * `term – definition`), or an item with its definition in the items under it. Null when a line
 * is neither. */
export function listToCards(text: string): string | null {
  const items: { term: string; def: string[] }[] = [];
  let base: number | null = null;
  for (const raw of text.replace(/\t/g, "    ").split("\n")) {
    if (!raw.trim()) continue;
    const m = /^( *)(?:[-*+]|\d+[.)])\s+(?:\[.\]\s+)?(.*)$/.exec(raw);
    const indent = (m ? m[1] : /^ */.exec(raw)![0]).length;
    base ??= indent;
    if (indent > base && items.length) {
      items[items.length - 1].def.push((m ? m[2] : raw).trim());
      continue;
    }
    const line = (m ? m[2] : raw).trim();
    const parts = /^(.+?)(?:\s*::\s*|:\s+|\s+[–—-]\s+|\s*→\s*)(.+)$/.exec(line);
    items.push(parts ? { term: parts[1].trim(), def: [parts[2].trim()] } : { term: line.replace(/:$/, ""), def: [] });
  }
  if (!items.length || items.some((i) => !i.def.length || !i.term)) return null;
  const body = items.map((i) => `${i.term}\n${i.def.length === 1 ? `:   ${i.def[0]}` : i.def.map((d, k) => (k ? `    - ${d}` : `:   - ${d}`)).join("\n")}`);
  return `::: {.flashcards}\n${body.join("\n\n")}\n:::`;
}

/** A fence's or a term's line with another ID in place of `old`. */
export function withId(line: string, old: string, id: string): string {
  const esc = old.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return line.replace(new RegExp(`(\\{[^}]*)#${esc}(?=[\\s}])`), `$1#${id}`);
}

// ---------------------------------------------------------------------------------------------
// What is said

/** `10 min`, `3 d`, `2.5 mo`, `1.2 y`. */
export function interval(ms: number): string {
  const min = ms / 60_000;
  const days = min / 1440;
  const short = (n: number) => String(n < 10 ? Math.round(n * 10) / 10 : Math.round(n));
  if (min < 1) return "< 1 min";
  if (min < 60) return `${Math.round(min)} min`;
  if (days < 1) return `${Math.round(min / 60)} h`;
  if (days < 31) return `${Math.round(days)} d`;
  if (days < 365) return `${short(days / 30.4)} mo`;
  return `${short(days / 365)} y`;
}

/** When a card in a note is due, over all that it asks. */
export function dueText(asks: NoteCard["asks"]): string {
  if (!asks.length) return "new";
  if (asks.every((a) => a.suspended)) return "suspended";
  const live = asks.filter((a) => !a.suspended);
  if (live.some((a) => a.stage === 1 || a.stage === 3)) return "learning";
  const seen = live.filter((a) => a.stage === 2).map((a) => a.days ?? 0);
  if (!seen.length) return live.every((a) => a.buried) ? "tomorrow" : "new";
  const d = Math.min(...seen);
  return d <= 0 ? "due" : d === 1 ? "tomorrow" : `in ${interval(d * 86_400_000)}`;
}

/** The same for a list's cards: `2 due · 3 new`. */
export function listDue(cards: NoteCard[]): string {
  const n = (what: string) => cards.filter((c) => dueText(c.asks) === what).length;
  const parts = [
    ["due", n("due") + n("learning")],
    ["new", n("new")],
  ].filter(([, k]) => k) as [string, number][];
  return parts.length ? parts.map(([w, k]) => `${k} ${w}`).join(" · ") : cards.length ? "none due" : "";
}

/** Decks as rows: the last part of the name, and how deep it is. */
export function deckRows(decks: Deck[]): (Deck & { label: string; depth: number })[] {
  const key = (d: Deck) => d.name.split("/").join("\u0000").toLowerCase();
  return [...decks]
    .sort((a, b) => (key(a) < key(b) ? -1 : key(a) > key(b) ? 1 : 0))
    .map((d) => {
      const parts = d.name.split("/");
      return { ...d, label: parts[parts.length - 1], depth: parts.length - 1 };
    });
}

/** The decks to review when these are chosen: one under another chosen one adds nothing. */
export function outermost(names: string[]): string[] {
  return names.filter((n) => !names.some((o) => o !== n && n.startsWith(`${o}/`)));
}

export function statusText(s: CardsStatus | null): { text: string; title: string } | null {
  const n = s ? total(s.left) : 0;
  if (!s || !n) return null;
  return { text: `🃏 ${n}`, title: `${plural(n, "flashcard")} left today: ${s.left.due} due, ${s.left.learning} being learnt, ${s.left.new} new. Click to review` };
}

/** Each day's reminder at `time` (HH:MM) that has cards to tell of and is not past at `now`. */
export function remindersOf(days: CardsStatus["days"], time: string, now: number): { at: number; title: string; text: string }[] {
  const m = /^\s*(\d{1,2}):(\d{2})\s*$/.exec(time);
  if (!m || +m[1] > 23 || +m[2] > 59) return [];
  return days.flatMap(({ date, cards }) => {
    const [y, mo, d] = date.split("-").map(Number);
    const at = new Date(y, mo - 1, d, +m[1], +m[2]).getTime();
    return cards && at > now ? [{ at, title: "Ox: flashcards", text: `${plural(cards, "card")} to review` }] : [];
  });
}

export const GRADES = [
  { grade: 1, label: "Again", what: "Not remembered" },
  { grade: 2, label: "Hard", what: "Remembered with effort" },
  { grade: 3, label: "Good", what: "Remembered" },
  { grade: 4, label: "Easy", what: "Remembered at once" },
];
