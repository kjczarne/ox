import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { cardAt, deckRows, dueText, interval, listDue, listToCards, newCard, nextCloze, outermost, remindersOf, sides, statusText, terms, withId, type NoteCard } from "../../src/plugins/flashcards/model.ts";

const dir = join(import.meta.dirname, "../../../standard/flashcards/tests");

test("cards are parted for drawing as the standard's tests say", () => {
  let n = 0;
  for (const f of readdirSync(dir).filter((f) => f.endsWith(".md"))) {
    const lines = readFileSync(join(dir, f), "utf8").split("\n");
    const { cards } = JSON.parse(readFileSync(join(dir, f.replace(".md", ".json")), "utf8"));
    for (const c of cards) {
      n++;
      const box = cardAt(lines, c.line);
      assert.ok(box, `${f}:${c.line}`);
      const source = lines.slice(box.open + 1, box.close).join("\n");
      if (c.kind === "term") {
        assert.ok(terms(source).some((t) => t.id === c.id && t.front === c.front), `${f}: ${c.front}`);
        const all = cards.filter((x: { line: number }) => x.line > box.open && x.line < box.close);
        assert.equal(terms(source).length, all.length, f);
      } else {
        assert.deepEqual([box.open, box.close], [c.line, c.end], f);
        const s = sides(source);
        assert.equal(s.front.trim(), c.front, `${f}:${c.line}`);
        assert.equal((s.back ?? "").trim(), c.back, `${f}:${c.line}`);
      }
    }
  }
  assert.ok(n > 15, String(n));
});

test("the card around a line", () => {
  const lines = "a\n::: {.flashcard #x}\nq\n::: {.note}\nz\n:::\n. . .\na\n:::\nb\n::: {.flashcard}\nopen".split("\n");
  assert.equal(cardAt(lines, 0), null);
  assert.deepEqual([cardAt(lines, 4)?.open, cardAt(lines, 4)?.close], [1, 8]);
  assert.equal(cardAt(lines, 9), null);
  assert.equal(cardAt(lines, 11), null);
});

test("new cards, clozes and IDs", () => {
  const c = newCard("abc234", true);
  assert.equal(c.text, "::: {.flashcard #abc234 .both}\n\n\n. . .\n\n\n:::");
  assert.equal(c.text.slice(0, c.cursor), "::: {.flashcard #abc234 .both}\n");
  const q = newCard("abc234", false, "Why?\n");
  assert.equal(sides(q.text.split("\n").slice(1, -1).join("\n")).front, "Why?");
  assert.equal(q.text.slice(q.cursor), "\n:::");
  assert.equal(nextCloze("no clozes [x](y)"), 1);
  assert.equal(nextCloze("[a [b]{.cloze n=3}]{.cloze} [c]{.cloze n=1}"), 5);
  assert.equal(withId("::: {.flashcard #ab .both #abc}", "ab", "new234"), "::: {.flashcard #new234 .both #abc}");
  assert.equal(withId("[el #1]{#w2}", "w2", "new234"), "[el #1]{#new234}");
});

test("a list becomes cards", () => {
  assert.equal(listToCards("- perro: dog\n- el gato – cat\n3. a :: b: c\n"), "::: {.flashcards}\nperro\n:   dog\n\nel gato\n:   cat\n\na\n:   b: c\n:::");
  assert.equal(listToCards("* rivers\n    * Nile\n    * Congo\n* one:\n  * sea"), "::: {.flashcards}\nrivers\n:   - Nile\n    - Congo\n\none\n:   sea\n:::");
  assert.equal(listToCards("- a term alone\n- b: c"), null);
  assert.equal(terms(listToCards("- a: 1\n- b: 2")!.split("\n").slice(1, -1).join("\n")).length, 2);
});

test("what is said of when", () => {
  assert.deepEqual([30_000, 600_000, 7_200_000, 86_400_000 * 3, 86_400_000 * 45, 86_400_000 * 500].map(interval), ["< 1 min", "10 min", "2 h", "3 d", "1.5 mo", "1.4 y"]);
  const a = (stage: number, days: number | null, suspended = false) => ({ ask: "", stage, due: 0, days, suspended, buried: false });
  assert.equal(dueText([]), "new");
  assert.equal(dueText([a(0, null), a(2, 4)]), "in 4 d");
  assert.equal(dueText([a(2, -3)]), "due");
  assert.equal(dueText([a(2, 0, true)]), "suspended");
  assert.equal(dueText([a(3, null), a(2, 9)]), "learning");
  const card = (...asks: NoteCard["asks"]) => ({ asks }) as NoteCard;
  assert.equal(listDue([card(a(2, 0)), card(a(0, null)), card(a(1, null)), card(a(2, 3))]), "2 due · 1 new");
  const left = { new: 2, learning: 0, due: 3 };
  assert.equal(statusText({ left, days: [], wait: null, cards: 9 })?.text, "🃏 5");
  assert.equal(statusText({ left: { new: 0, learning: 0, due: 0 }, days: [], wait: null, cards: 9 }), null);
  const days = [
    { date: "2026-12-27", cards: 4 },
    { date: "2026-12-28", cards: 0 },
    { date: "2026-12-29", cards: 1 },
  ];
  const at = new Date(2026, 11, 27, 12).getTime();
  assert.deepEqual(remindersOf(days, "9:00", at).map((r) => [new Date(r.at).getDate(), r.text]), [[29, "1 card to review"]]);
  assert.equal(remindersOf(days, "18:00", at).length, 2);
  assert.deepEqual(remindersOf(days, "", at), []);
  assert.deepEqual(remindersOf(days, "25:00", at), []);
});

test("decks are a tree", () => {
  const d = (name: string) => ({ name, cards: 1, new: 0, learning: 0, due: 0 });
  assert.deepEqual(deckRows([d("b"), d("a b"), d("a/z"), d("a")]).map((r) => [r.label, r.depth]), [["a", 0], ["z", 1], ["a b", 0], ["b", 0]]);
  assert.deepEqual(outermost(["a/z", "a", "ab"]), ["a", "ab"]);
});
