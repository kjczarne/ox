// The Flashcards plugin (P24): cards written in notes (standard/flashcards) drawn in the editor,
// commands that make them, and the `ox:flashcards` view that asks them. The core finds the cards,
// schedules them (FSRS) and keeps their progress in .ox/flashcards.

import type { EditorView } from "@codemirror/view";
import { createSignal } from "solid-js";
import { noteEditor, notePath } from "../../actions";
import { api, inApp } from "../../api";
import { onFlashcards, onIndexChange, started } from "../../bus";
import { readingView } from "../../editor/livepreview";
import { registerFixes, refreshNoteChecks } from "../../editor/notecheck";
import { isMarkdownPath } from "../../notekind";
import { definePlugin, type PluginContext } from "../../plugins";
import type { RenderContext } from "../../render/renderers";
import type { Attrs } from "../../editor/pandoc";
import { notify, vault } from "../../state";
import { cardAt, dueText, listDue, listToCards, newCard, nextCloze, remindersOf, sides, statusText, terms, total, plural, withId, type CardsStatus, type NoteCard } from "./model";
import manifest from "./plugin.json";
import { mountFlashcards, show } from "./review";

/** What the core knows of each note's cards, asked once until the index or the progress changes. */
const known = new Map<string, Promise<NoteCard[]>>();
/** The boxes drawn, to say again when their cards are due. */
const boxes = new Set<() => void>();

function cardsOf(path: string): Promise<NoteCard[]> {
  let p = known.get(path);
  if (!p) {
    p = api.cardsOfNote(path).then(
      (r) => r.cards,
      () => [],
    );
    known.set(path, p);
  }
  return p;
}

/** A card, or a list of cards, in a note: a box with its deck and when it is due. */
function draw(list: boolean) {
  return (el: HTMLElement, source: string, { path, attrs }: RenderContext & { attrs: Attrs }) => {
    el.classList.add("fc-card");
    const head = document.createElement("div");
    head.className = "fc-card-head";
    const deck = document.createElement("span");
    const kind = document.createElement("span");
    const due = document.createElement("span");
    due.className = "fc-card-due";
    kind.textContent = attrs.classes.includes("both") ? "⇄" : "";
    kind.title = "Asked both ways";
    head.append(deck, kind, due);
    el.append(head);
    const views: EditorView[] = [];
    const part = (text: string, cls: string) => {
      const v = readingView(text, path, 1);
      v.dom.classList.add(cls);
      views.push(v);
      el.append(v.dom);
    };
    const { front, back } = list ? { front: source, back: null } : sides(source);
    part(front, "fc-card-front");
    if (back !== null) {
      el.append(document.createElement("hr"));
      part(back, "fc-card-back");
    }
    const wanted = list ? terms(source) : [{ id: attrs.id ?? null, front: front.trim() }];
    let live = true;
    const say = () =>
      void cardsOf(path).then((all) => {
        if (!live) return;
        const mine = wanted.flatMap((w) => all.find((c) => c.ref.id === w.id && c.ref.front.trim() === w.front) ?? []);
        deck.textContent = mine[0]?.deck ?? "";
        const twice = mine.some((c) => c.duplicate);
        due.textContent = twice ? "⚠ its ID is used twice" : list ? listDue(mine) : mine[0] ? dueText(mine[0].asks) : "";
        due.classList.toggle("warn", twice);
        due.classList.toggle("due", /due$|^learning$/.test(due.textContent) && due.textContent !== "none due");
      });
    say();
    boxes.add(say);
    return () => {
      live = false;
      boxes.delete(say);
      for (const v of views) v.destroy();
    };
  };
}

// ---------------------------------------------------------------------------------------------
// Commands

/** The editor of the note shown, if it can take a card. */
function target(): { view: EditorView; path: string } | null {
  const path = notePath();
  const view = noteEditor()?.view;
  if (path && view && isMarkdownPath(path) && !view.state.readOnly) return { view, path };
  notify("Open a Markdown note to write a flashcard in", "warn");
  return null;
}

const linesOf = (view: EditorView) => view.state.doc.toString().split("\n");

/** Put `text`, a block, in place of `from`–`to`, with a blank line on each side. */
function putBlock(view: EditorView, from: number, to: number, text: string, cursor: number) {
  const doc = view.state.doc;
  const before = doc.sliceString(Math.max(0, from - 2), from);
  const after = doc.sliceString(to, to + 2);
  const lead = !from || before.endsWith("\n\n") || (from === 1 && before === "\n") ? "" : before.endsWith("\n") ? "\n" : "\n\n";
  const tail = after === "" || after === "\n\n" || after === "\n" ? "" : after.startsWith("\n") ? "\n" : "\n\n";
  view.dispatch({ changes: { from, to, insert: lead + text + tail }, selection: { anchor: from + lead.length + cursor }, scrollIntoView: true, userEvent: "input" });
  view.focus();
}

async function make(both: boolean) {
  const t = target();
  if (!t) return;
  const { id } = await api.cardNewId();
  const { state } = t.view;
  const s = state.selection.main;
  if (!s.empty) {
    const c = newCard(id, both, state.sliceDoc(s.from, s.to));
    const a = state.doc.lineAt(s.from).from;
    // Only whole lines become a card; a part of one is copied into a card below it.
    const whole = !state.sliceDoc(a, s.from).trim() && !state.sliceDoc(s.to, state.doc.lineAt(s.to).to).trim();
    if (whole) return putBlock(t.view, a, s.to, c.text, c.cursor);
    return below(t.view, s.to, c);
  }
  return below(t.view, s.head, newCard(id, both));
}

/** A card under the line at `pos` (on it, when it is blank); under a card the cursor is in. */
function below(view: EditorView, pos: number, c: { text: string; cursor: number }) {
  const doc = view.state.doc;
  const line = doc.lineAt(pos);
  const card = cardAt(linesOf(view), line.number - 1);
  if (card) {
    const at = doc.line(card.close + 1).to;
    return putBlock(view, at, at, c.text, c.cursor);
  }
  if (line.text.trim()) return putBlock(view, line.to, line.to, c.text, c.cursor);
  return putBlock(view, line.from, line.to, c.text, c.cursor);
}

/** Leave the selection (or the word at the cursor) out: a cloze. Outside a card, its paragraph
 * becomes one. */
async function cloze() {
  const t = target();
  if (!t) return;
  const at = t.view.state.selection.main;
  const range = at.empty ? t.view.state.wordAt(at.head) : at;
  const text = range ? t.view.state.sliceDoc(range.from, range.to) : "";
  if (!range || !text.trim() || /\n\s*\n/.test(text)) return notify("Select the words to leave out, within one paragraph", "warn");
  const { id } = await api.cardNewId();
  const state = t.view.state;
  if (state.sliceDoc(range.from, range.to) !== text) return;
  const from = range.from + (text.length - text.trimStart().length);
  const word = text.trim();
  const lines = linesOf(t.view);
  const no = state.doc.lineAt(from).number - 1;
  const card = cardAt(lines, no);
  if (card?.attrs.classes.includes("flashcards")) return notify("A list's cards have no clozes: write this one as a card of its own", "warn");
  if (card) {
    const n = nextCloze(lines.slice(card.open, card.close).join("\n"));
    const insert = `[${word}]{.cloze n=${n}}`;
    t.view.dispatch({ changes: { from, to: from + word.length, insert }, selection: { anchor: from + insert.length }, userEvent: "input" });
    return t.view.focus();
  }
  let a = no;
  let b = state.doc.lineAt(from + word.length).number - 1;
  while (a > 0 && lines[a - 1].trim() && !/^\s*(#{1,6}\s|:::)/.test(lines[a - 1])) a--;
  while (b + 1 < lines.length && lines[b + 1].trim() && !/^\s*(#{1,6}\s|:::)/.test(lines[b + 1])) b++;
  const start = state.doc.line(a + 1).from;
  const end = state.doc.line(b + 1).to;
  const body = state.sliceDoc(start, from) + `[${word}]{.cloze n=1}`;
  const head = `::: {.flashcard #${id}}\n`;
  putBlock(t.view, start, end, `${head}${body}${state.sliceDoc(from + word.length, end)}\n:::`, head.length + body.length);
}

function fromList() {
  const t = target();
  if (!t) return;
  const { state } = t.view;
  const s = state.selection.main;
  const from = state.doc.lineAt(s.from).from;
  const to = state.doc.lineAt(s.empty || s.to === s.from ? s.to : state.sliceDoc(s.to - 1, s.to) === "\n" ? s.to - 1 : s.to).to;
  const text = s.empty ? null : listToCards(state.sliceDoc(from, to));
  if (!text) return notify("Select a list: each item a term and its definition (`term: definition`), or with the definition in the items under it", "warn", 8000);
  putBlock(t.view, from, to, text, text.length);
}

/** Give the card at a line an ID of its own. */
async function renew(view: EditorView, pos: number, old?: string) {
  const { id } = await api.cardNewId();
  const line = view.state.doc.lineAt(Math.min(pos, view.state.doc.length));
  const was = old ?? /\{[^}]*#([A-Za-z][\w.-]*)[^}]*\}/.exec(line.text)?.[1];
  const text = was ? withId(line.text, was, id) : line.text;
  if (text === line.text) return notify("Put the cursor on the line with the card's ID", "warn");
  view.dispatch({ changes: { from: line.from, to: line.to, insert: text }, userEvent: "input" });
}

function renewHere() {
  const t = target();
  if (!t) return;
  const doc = t.view.state.doc;
  const here = doc.lineAt(t.view.state.selection.main.head);
  const card = cardAt(linesOf(t.view), here.number - 1);
  // In a list, the term's own line has the ID.
  void renew(t.view, card?.attrs.classes.includes("flashcard") ? doc.line(card.open + 1).from : here.from);
}

// ---------------------------------------------------------------------------------------------

function activate(ctx: PluginContext) {
  const [status, setStatus] = createSignal<CardsStatus | null>(null);
  let timer: number | undefined;
  let debounce: number | undefined;
  let off = false;

  const start = () => void show("review");
  const toldKey = () => `ox.flashcards.told:${vault()?.root ?? ""}`;

  const refresh = async () => {
    let s: CardsStatus;
    try {
      s = await api.cardStatus();
    } catch {
      return;
    }
    if (off) return;
    setStatus(s);
    const { reminder, system } = ctx.settings();
    const next = remindersOf(s.days, reminder, Date.now());
    clearTimeout(timer);
    // Again when the reminder is due (or in an hour at most, for a computer that slept).
    timer = window.setTimeout(() => void refresh(), Math.min((next[0]?.at ?? Infinity) - Date.now() + 1000, 3600e3));
    tell(s);
    if (inApp()) await api.appScheduleCards(system ? next : []).catch(() => {});
  };

  /** Once a day, from the time set: how many cards are left. */
  const tell = (s: CardsStatus) => {
    const n = total(s.left);
    const today = s.days[0]?.date;
    // The reminder's time today has passed when none is left to come for today.
    if (!n || !today || !remindersOf([{ date: today, cards: n }], ctx.settings().reminder, 0).some((r) => r.at <= Date.now())) return;
    try {
      if (localStorage.getItem(toldKey()) === today) return;
      localStorage.setItem(toldKey(), today);
    } catch {
      return;
    }
    const text = `${plural(n, "flashcard")} to review today`;
    notify(`🃏 ${text}`, "info", 0, [{ label: "Review", run: start }], "flashcards-due");
    if (!ctx.settings().system || typeof Notification === "undefined" || Notification.permission !== "granted") return;
    try {
      const note = new Notification("Ox: flashcards", { body: text, tag: "ox-flashcards" });
      note.onclick = () => {
        window.focus();
        start();
        note.close();
      };
    } catch {
      // A webview without notifications.
    }
  };

  ctx.registerDivRenderer("flashcard", draw(false));
  ctx.registerDivRenderer("flashcards", draw(true));
  ctx.registerView({ id: "flashcards", title: "Flashcards", mount: (el, vctx) => mountFlashcards(el, vctx, ctx, () => void refresh()) });
  ctx.registerCommand(
    { id: "flashcards:open", title: "Flashcards: decks", run: () => show("decks") },
    { id: "flashcards:review", title: "Review flashcards", run: start },
    { id: "flashcards:stats", title: "Flashcards: statistics", run: () => show("stats") },
    { id: "flashcard:new", title: "New flashcard", run: () => make(false) },
    { id: "flashcard:new-both", title: "New two-way flashcard", run: () => make(true) },
    { id: "flashcard:cloze", title: "Flashcard: leave the selection out (cloze)", run: cloze },
    { id: "flashcard:from-list", title: "Flashcards from the selected list", run: fromList },
    { id: "flashcard:new-id", title: "Give the flashcard a new ID", run: renewHere },
  );
  ctx.registerStatusItem({ id: "flashcards", render: () => statusText(status()), onClick: start });
  const unFix = registerFixes("flashcards", (d) => {
    const old = /ID (\S+) is already used/.exec(d.message)?.[1];
    return old ? [{ name: "Give it a new ID", apply: (view, from) => void renew(view, from, old) }] : [];
  });
  refreshNoteChecks();

  const changed = () => {
    known.clear();
    clearTimeout(debounce);
    debounce = window.setTimeout(() => {
      for (const say of [...boxes]) say();
      void refresh();
    }, 400);
  };
  const unIndex = onIndexChange(changed);
  const unCards = onFlashcards(changed);
  const pending = async () => {
    if (!inApp()) return;
    const p = await api.appPendingCards().catch(() => null);
    if (p?.cards && !off) start();
  };
  const onVisible = () => {
    if (document.visibilityState !== "visible") return;
    void refresh();
    void started.then(pending);
  };
  document.addEventListener("visibilitychange", onVisible);
  const unSettings = ctx.onSettingsChange(changed);
  void refresh();
  void started.then(pending);
  ctx.onDisable(() => {
    off = true;
    clearTimeout(timer);
    clearTimeout(debounce);
    unFix();
    unIndex();
    unCards();
    unSettings();
    document.removeEventListener("visibilitychange", onVisible);
    refreshNoteChecks();
    if (inApp()) void api.appScheduleCards([]).catch(() => {});
  });
}

export const flashcardsPlugin = definePlugin(manifest, { activate });
