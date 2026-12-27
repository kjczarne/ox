// Kanban boards in the Obsidian Kanban plugin's format, so the same files work in both apps:
//
//   ---
//
//   kanban-plugin: board
//
//   ---
//
//   ## To Do
//
//   - [ ] A card  [due:: 2026-12-01]
//       - [ ] an indented line belongs to the card above
//
//
//   ## Done
//
//   **Complete**
//   - [x] Finished
//
//
//   ***
//
//   ## Archive
//
//   - [x] Put away
//
//   %% kanban:settings
//   ```
//   {"kanban-plugin":"board","list-collapse":[false,true]}
//   ```
//   %%
//
// No DOM here, so unit tests can import it.

import { parseDateRule, resolveDates } from "../../render/dateinput";
import { splitNames } from "../team/model";
import { diffDays } from "../timeline/dates";

export interface Card {
  /** The card's lines: `- [ ] text` and any indented lines under it. */
  lines: string[];
  /** Where the card starts in the file (0-based), when it was read from one. */
  line?: number;
}

export interface Lane {
  title: string;
  /** "Mark cards in this list as complete" (`**Complete**` under the heading). */
  complete: boolean;
  cards: Card[];
}

export interface Board {
  /** The frontmatter block, as written (without the blank lines after it). */
  head: string;
  /** Lines before the first lane that are not part of the board (kept as they are). */
  preamble: string[];
  lanes: Lane[];
  /** Cards archived below `***` and `## Archive`, if the board has an archive. */
  archive: Card[] | null;
  /** The settings block's JSON, if there is one. */
  settings: Record<string, any> | null;
}

const LANE = /^##\s+(.*?)\s*$/;
const CARD = /^[-*+] /;

export function parseBoard(text: string): Board {
  const src = text.replace(/\r\n/g, "\n");
  let head = "";
  let body = src;
  let offset = 0;
  const fm = /^---\n[\s\S]*?\n---[ \t]*(?:\n|$)/.exec(src);
  if (fm) {
    head = fm[0].replace(/\n$/, "");
    body = src.slice(fm[0].length);
    offset = (fm[0].match(/\n/g) ?? []).length;
  }
  const board: Board = { head, preamble: [], lanes: [], archive: null, settings: null };
  const lines = body.split("\n");
  let lane: Lane | null = null;
  let inArchive = false;
  let afterRule = false;
  let card: Card | null = null;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (/^%%\s*kanban:settings/.test(line)) {
      const block: string[] = [];
      for (i++; i < lines.length && lines[i].trim() !== "%%"; i++) block.push(lines[i]);
      const json = block.join("\n").replace(/^```\w*\n?|\n?```\s*$/g, "").trim();
      try {
        board.settings = json ? JSON.parse(json) : {};
      } catch {
        board.settings = null;
        board.preamble.push("%% kanban:settings", ...block, "%%");
      }
      continue;
    }
    if (line.trim() === "***") {
      afterRule = true;
      card = null;
      continue;
    }
    const h = LANE.exec(line);
    if (h) {
      card = null;
      if (afterRule && h[1].toLowerCase() === "archive") {
        inArchive = true;
        board.archive = [];
        lane = null;
        continue;
      }
      inArchive = false;
      lane = { title: h[1], complete: false, cards: [] };
      board.lanes.push(lane);
      continue;
    }
    if (line.trim() === "**Complete**" && lane && !card) {
      lane.complete = true;
      continue;
    }
    if (CARD.test(line) && (lane || inArchive)) {
      card = { lines: [line], line: offset + i };
      (inArchive ? board.archive! : lane!.cards).push(card);
      continue;
    }
    // Indented lines (even ones of only spaces) belong to the card above.
    if (/^\s+/.test(line) && line.length && card) {
      card.lines.push(line);
      continue;
    }
    if (!line.trim()) continue;
    // Text outside any card: keep it with the board so nothing is lost.
    if (!lane && !inArchive) board.preamble.push(line);
    else if (card) card.lines.push(line);
    else (inArchive ? (board.archive ??= []) : lane!.cards).push({ lines: [line] });
  }
  return board;
}

const cardText = (cards: Card[]) => cards.map((c) => `${c.lines.join("\n")}\n`).join("");

/** The board as text, the way the Kanban plugin writes it. */
export function serializeBoard(b: Board): string {
  let out = b.head ? `${b.head}\n\n` : "";
  if (b.preamble.length) out += `${b.preamble.join("\n")}\n\n`;
  for (const l of b.lanes) {
    out += `## ${l.title}\n\n`;
    if (l.complete) out += "**Complete**\n";
    out += cardText(l.cards);
    out += "\n\n";
  }
  if (b.archive) out += `***\n\n## Archive\n\n${cardText(b.archive)}`;
  if (b.settings) out += `${b.archive ? "\n" : "\n\n"}%% kanban:settings\n\`\`\`\n${JSON.stringify(b.settings)}\n\`\`\`\n%%`;
  return out;
}

// ---------------------------------------------------------------------------------------------
// Cards

const STATUS = /^([-*+] )\[(.)\] ?/;

/** The status character of a card (" " open, "x" done…), or null for a plain list item. */
export function cardStatus(c: Card): string | null {
  return STATUS.exec(c.lines[0])?.[2] ?? null;
}

/** The card's first line without the list marker and checkbox. */
export function cardTitle(c: Card): string {
  return c.lines[0].replace(STATUS, "").replace(CARD, "");
}

/** Change a card's text (the first line, keeping its checkbox; more lines become indented). */
export function setCardText(c: Card, text: string): Card {
  const m = STATUS.exec(c.lines[0]);
  const prefix = m ? `${m[1]}[${m[2]}] ` : "- ";
  const [first, ...more] = text.replace(/\r\n/g, "\n").split("\n");
  const extra = more.filter((l) => l.trim()).map((l) => (/^\s/.test(l) ? l : `    ${l}`));
  return { lines: [prefix + first, ...extra, ...c.lines.slice(1)], line: c.line };
}

export function newCard(text: string): Card {
  return setCardText({ lines: ["- [ ] "] }, text);
}

/** Fields written on a card, in Dataview (`[due:: 2026-12-01]`), Tasks emoji (`📅 2026-12-01`)
 * or Kanban (`@{2026-12-01}`) form. */
export interface CardInfo {
  due: string | null;
  scheduled: string | null;
  start: string | null;
  done: string | null;
  priority: string | null;
  fields: [string, string][];
  tags: string[];
  /** The first wikilink's target: the note the card stands for. */
  link: string | null;
  /** `[assignee:: …]`: who the card is for, as written. */
  assignees: string[];
  /** `[estimate:: …]`, as written. */
  estimate: string | null;
}

/** A Dataview field; its value may hold links (`[assignee:: [[Jane Doe]]]`). */
const DV = /[[(]([\w-]+)::\s*((?:\[\[[^\]]*\]\]|[^\])[])*?)\s*[\])]/g;
const EMOJI: [string, keyof CardInfo][] = [
  ["📅", "due"],
  ["⏳", "scheduled"],
  ["🛫", "start"],
  ["✅", "done"],
];
/** A date counted from another after its emoji (`🛫 due-2d`), as the core reads it. */
const EMOJI_RULE = "(?:due|scheduled|start)\\s*[+-]\\s*\\d{1,4}\\s*(?:days?|d|weeks?|w)\\b";
const EMOJI_RULES = new RegExp(`[⏳🛫]\\uFE0F?\\s*${EMOJI_RULE}`, "giu");
const PRIORITIES: [string, string][] = [
  ["🔺", "highest"],
  ["⏫", "high"],
  ["🔼", "medium"],
  ["🔽", "low"],
  ["⏬", "lowest"],
];

export function cardInfo(c: Card): CardInfo {
  const t = cardTitle(c);
  const info: CardInfo = { due: null, scheduled: null, start: null, done: null, priority: null, fields: [], tags: [], link: null, assignees: [], estimate: null };
  for (const m of t.matchAll(DV)) {
    const k = m[1].toLowerCase();
    const v = m[2].trim();
    if (k === "due" || k === "scheduled" || k === "start") info[k] = parseDateRule(k, v) ?? v.slice(0, 10);
    else if (k === "completion") info.done = v.slice(0, 10);
    else if (k === "priority") info.priority = v.toLowerCase();
    else if ((k === "assignee" || k === "assignees") && !info.assignees.length) info.assignees = splitNames(v);
    else if (k === "estimate" && !info.estimate) info.estimate = v;
    else info.fields.push([m[1], v]);
  }
  for (const [mark, key] of EMOJI) {
    const m = new RegExp(`${mark}\\uFE0F?\\s*(\\d{4}-\\d{2}-\\d{2})`).exec(t);
    if (m && !info[key]) (info as any)[key] = m[1];
    const r = (key === "scheduled" || key === "start") && !info[key] ? new RegExp(`${mark}\\uFE0F?\\s*(${EMOJI_RULE})`, "i").exec(t) : null;
    if (r) (info as any)[key] = parseDateRule(key as "scheduled" | "start", r[1]);
  }
  const k = /(?:^|\s)@\{(\d{4}-\d{2}-\d{2})\}/.exec(t);
  if (k && !info.due) info.due = k[1];
  // Dates counted from another (`due-2d`): the days they come to.
  Object.assign(info, resolveDates(info));
  for (const [mark, p] of PRIORITIES) if (!info.priority && t.includes(mark)) info.priority = p;
  for (const m of t.matchAll(/(?:^|\s)#([^\s#,.;:!?()[\]]+)/g)) info.tags.push(m[1]);
  info.link = /\[\[([^\]|#]+)/.exec(t.replace(DV, ""))?.[1]?.trim() ?? null;
  return info;
}

/** The card's words, without its fields, dates, tags' clutter and link syntax. */
export function cardLabel(c: Card): string {
  return textLabel(cardTitle(c));
}

/** Task text without its fields and dates. */
export function textLabel(text: string): string {
  return text
    .replace(DV, "")
    .replace(/[📅⏳🛫➕✅❌]️?\s*\d{4}-\d{2}-\d{2}/gu, "")
    .replace(EMOJI_RULES, "")
    .replace(/(?:^|\s)@@?\{[^}]*\}/g, " ")
    .replace(/[🔺⏫🔼🔽⏬]️?/gu, "")
    .replace(/🔁[^📅⏳🛫➕✅❌]*/gu, "")
    .replace(/(?:🆔|⛔)️?\s*[\w-]+(?:\s*,\s*[\w-]+)*/gu, "")
    .replace(/\s\^[\w-]+\s*$/, "")
    .replace(/\s+/g, " ")
    .trim();
}

// ---------------------------------------------------------------------------------------------
// Moves (each returns a new board)

const clone = (b: Board): Board => structuredClone(b);

/** Where a card is: lane index (-1 for the archive) and position. */
export interface At {
  lane: number;
  index: number;
}

function list(b: Board, lane: number): Card[] {
  return lane < 0 ? (b.archive ??= []) : b.lanes[lane].cards;
}

export function moveCard(b: Board, from: At, to: At): Board {
  const n = clone(b);
  const [card] = list(n, from.lane).splice(from.index, 1);
  if (!card) return b;
  let at = to.index;
  if (from.lane === to.lane && from.index < at) at--;
  const dest = list(n, to.lane);
  dest.splice(Math.max(0, Math.min(at, dest.length)), 0, card);
  return n;
}

export function moveLane(b: Board, from: number, to: number): Board {
  const n = clone(b);
  const [lane] = n.lanes.splice(from, 1);
  let at = to;
  if (from < at) at--;
  n.lanes.splice(Math.max(0, Math.min(at, n.lanes.length)), 0, lane);
  const collapse = n.settings?.["list-collapse"];
  if (Array.isArray(collapse)) {
    const [c] = collapse.splice(from, 1);
    collapse.splice(Math.max(0, Math.min(at, collapse.length)), 0, c ?? false);
  }
  return n;
}

export function updateCard(b: Board, at: At, card: Card | Card[]): Board {
  const n = clone(b);
  list(n, at.lane).splice(at.index, 1, ...(Array.isArray(card) ? card : [card]));
  return n;
}

export function addCard(b: Board, lane: number, card: Card, top = false): Board {
  const n = clone(b);
  if (top) n.lanes[lane].cards.unshift(card);
  else n.lanes[lane].cards.push(card);
  return n;
}

export function removeCard(b: Board, at: At): Board {
  const n = clone(b);
  list(n, at.lane).splice(at.index, 1);
  return n;
}

export function archiveCard(b: Board, at: At): Board {
  const n = clone(b);
  const [card] = list(n, at.lane).splice(at.index, 1);
  if (card) (n.archive ??= []).push(card);
  return n;
}

export function addLane(b: Board, title: string): Board {
  const n = clone(b);
  n.lanes.push({ title, complete: false, cards: [] });
  const collapse = n.settings?.["list-collapse"];
  if (Array.isArray(collapse)) collapse.push(false);
  return n;
}

export function updateLane(b: Board, lane: number, patch: Partial<Pick<Lane, "title" | "complete">>): Board {
  const n = clone(b);
  Object.assign(n.lanes[lane], patch);
  return n;
}

export function removeLane(b: Board, lane: number): Board {
  const n = clone(b);
  n.lanes.splice(lane, 1);
  const collapse = n.settings?.["list-collapse"];
  if (Array.isArray(collapse)) collapse.splice(lane, 1);
  return n;
}

export function isCollapsed(b: Board, lane: number): boolean {
  return !!b.settings?.["list-collapse"]?.[lane];
}

export function setCollapsed(b: Board, lane: number, collapsed: boolean): Board {
  const n = clone(b);
  n.settings ??= { "kanban-plugin": "board" };
  const c: boolean[] = Array.isArray(n.settings["list-collapse"]) ? n.settings["list-collapse"] : [];
  while (c.length < n.lanes.length) c.push(false);
  c[lane] = collapsed;
  n.settings["list-collapse"] = c;
  return n;
}

/** A new board with the usual lanes. */
export function emptyBoard(): string {
  return serializeBoard({
    head: "---\n\nkanban-plugin: board\n\n---",
    preamble: [],
    lanes: [
      { title: "To Do", complete: false, cards: [] },
      { title: "In Progress", complete: false, cards: [] },
      { title: "Done", complete: true, cards: [] },
    ],
    archive: null,
    settings: { "kanban-plugin": "board" },
  });
}

/** A due date's urgency, as the timeline colours it. */
export function dueLevel(due: string, today: string, soon = 3, week = 7): "over" | "today" | "soon" | "week" | "later" {
  const n = diffDays(today, due);
  if (n < 0) return "over";
  if (n === 0) return "today";
  if (n <= soon) return "soon";
  if (n <= week) return "week";
  return "later";
}
