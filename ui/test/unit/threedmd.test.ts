import assert from "node:assert/strict";
import { test } from "node:test";
import { depthChoices, depthLevels, lineShows, scanDepth, shownText } from "../../src/plugins/threedmd/scan.ts";

const shown = (text: string, max: number) => {
  const lines = text.split("\n");
  const infos = scanDepth(lines);
  return lines.map((l, i) => `${lineShows(infos[i], l, max)[0]}:${l}`);
};

test("block tags, spans and their overrides", () => {
  const text = "Intro.\n\n{d2}\nTwo.\nStill two.\n\nPlain.\n\n{sd3}\nThree.\n\n{d1}\nOne inside.\n{e}\nAfter.";
  const infos = scanDepth(text.split("\n"));
  assert.deepEqual(infos.map((i) => `${i.kind[0]}${i.depth ?? ""}`), ["t", "b", "t", "t2", "t2", "b", "t", "b", "t", "t3", "b", "t", "t1", "t", "t1"], "After. is still {d1}'s block: no blank line before it");
  assert.deepEqual(depthLevels(infos), [1, 2, 3]);
  assert.deepEqual(shown(text, 1), ["a:Intro.", "a:", "n:{d2}", "n:Two.", "n:Still two.", "a:", "a:Plain.", "a:", "n:{sd3}", "n:Three.", "a:", "n:{d1}", "a:One inside.", "n:{e}", "a:After."]);
  assert.equal(shown(text, 3)[9], "a:Three.");
});

test("inline tags and spans, and code left alone", () => {
  const text = "Top{d1}, detail{d3}.\nA {sd2}deep part{e} end.\n```python\n{d5}\nx = 1\n```\nOpen {sd4}across\nlines{e} done.";
  const infos = scanDepth(text.split("\n"));
  const runs = (i: number) => infos[i].segs.map((g) => (g.marker ? "#" : `${text.split("\n")[i].slice(g.from, g.to)}@${g.depth ?? "-"}`));
  assert.deepEqual(runs(0), ["Top@1", "#", ", detail@3", "#", ".@-"]);
  assert.deepEqual(runs(1), ["A @-", "#", "deep part@2", "#", " end.@-"]);
  assert.deepEqual(infos.slice(2, 6).map((i) => i.kind), ["code", "code", "code", "code"], "nothing is read inside code");
  assert.deepEqual(runs(7), ["lines@4", "#", " done.@-"], "a span carries on to the next line");
  assert.deepEqual(depthLevels(infos), [1, 2, 3, 4]);
  // A line whose text is all deeper than the depth goes; one with some left stays, in part.
  assert.equal(lineShows(infos[6], "Open {sd4}across", 1), "part");
  assert.equal(lineShows(scanDepth(["{sd4}all deep{e}"])[0], "{sd4}all deep{e}", 1), "none");
  // `{e}` on its own line closes the inline span when no block span is open.
  const e = scanDepth(["Plain {sd2}deep", "{e}", "back."]);
  assert.deepEqual(e.map((i) => i.kind), ["text", "text", "text"]);
  assert.equal(e[2].segs.length, 0, "the span is closed");
});

test("a trailing tag takes its list item, heading or table row, and reaches over a wrapped paragraph's lines", () => {
  assert.deepEqual(shown("- one\n- two{d2}\n- three", 1), ["a:- one", "n:- two{d2}", "a:- three"]);
  assert.deepEqual(shown("Intro:\n- a{d2}\n- b", 1), ["a:Intro:", "n:- a{d2}", "a:- b"]);
  assert.deepEqual(shown("- one\n- two wraps\n  onto a second line{d2}", 1), ["a:- one", "n:- two wraps", "n:  onto a second line{d2}"]);
  assert.deepEqual(shown("- parent\n  - child{d3}\n- sibling", 2), ["a:- parent", "n:  - child{d3}", "a:- sibling"]);
  assert.deepEqual(shown("> - one\n> - two{d2}", 1), ["a:> - one", "n:> - two{d2}"]);
  assert.deepEqual(shown("## Methods\nWe did X.{d2}\n## Results\nY.", 1), ["a:## Methods", "n:We did X.{d2}", "a:## Results", "a:Y."]);
  assert.deepEqual(shown("| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |{d3}", 2), ["a:| a | b |", "a:|---|---|", "a:| 1 | 2 |", "n:| 3 | 4 |{d3}"]);
  // In a paragraph, the tag takes the text back to the tag before it, on the line before too.
  const text = "Six years{d1}, starting in Poland\nin 1939{d2}.";
  const infos = scanDepth(text.split("\n"));
  const runs = (i: number) => infos[i].segs.map((g) => (g.marker ? "#" : `${text.split("\n")[i].slice(g.from, g.to)}@${g.depth ?? "-"}`));
  assert.deepEqual(runs(0), ["Six years@1", "#", ", starting in Poland@2"]);
  assert.deepEqual(runs(1), ["in 1939@2", "#", ".@-"]);
  assert.deepEqual(shown(text, 1), ["p:Six years{d1}, starting in Poland", "p:in 1939{d2}."]);
  // A block's start stops it: the paragraph before a blank line keeps its text.
  assert.deepEqual(shown("Before.\n\nAfter{d2}.", 1), ["a:Before.", "a:", "p:After{d2}."]);
});

test("code and maths are not read for tags", () => {
  const runs = (text: string, i = 0) => {
    const infos = scanDepth(text.split("\n"));
    return infos[i].segs.map((g) => (g.marker ? "#" : `${text.split("\n")[i].slice(g.from, g.to)}@${g.depth ?? "-"}`));
  };
  assert.deepEqual(runs("Write `x{d2}` or ``{e}`` to tag{d3}."), ["Write `x{d2}` or ``{e}`` to tag@3", "#", ".@-"]);
  assert.deepEqual(runs("Euler: $\\mathrm{e}^x$ and $x_{d2}$."), [], "no tags outside the maths");
  const display = scanDepth("{d2}\n$$\n\\sum_{d1} \\mathrm{e}\n$$".split("\n"));
  assert.deepEqual(display.map((i) => `${i.kind}${i.depth ?? ""}:${i.segs.length}`), ["tag:0", "text2:0", "text2:0", "text2:0"]);
  assert.deepEqual(scanDepth("$$\n{d1}\n$$".split("\n")).map((i) => i.kind), ["text", "text", "text"], "a tag line inside maths is maths");
  assert.deepEqual(runs("It cost $5 and $10{d2}."), ["It cost $5 and $10@2", "#", ".@-"], "dollar amounts are not maths");
  assert.deepEqual(runs("Run `make`{d2}, then wait."), ["Run `make`@2", "#", ", then wait.@-"]);
  assert.deepEqual(depthLevels(scanDepth(["Math: $x_{d2}$ and `{sd3}`."])), []);
});

test("a table's text as it shows at a depth: deeper rows left out, tags removed", () => {
  const text = "| Item | Qty |\n|---|---|\n| apples | 3 |\n| pears | 2 |{d2}\n| plums | {sd3}5, bruised{e} |";
  const lines = text.split("\n");
  const infos = scanDepth(lines);
  assert.equal(shownText(infos, lines, 1), "| Item | Qty |\n|---|---|\n| apples | 3 |\n| plums |  |");
  assert.equal(shownText(infos, lines, 2), "| Item | Qty |\n|---|---|\n| apples | 3 |\n| pears | 2 |\n| plums |  |");
  assert.equal(shownText(infos, lines, Infinity), "| Item | Qty |\n|---|---|\n| apples | 3 |\n| pears | 2 |\n| plums | 5, bruised |", "all of it, without the tags");
  // A table without tags is as written.
  const plain = ["| a |", "|---|", "| 1 |"];
  assert.equal(shownText(scanDepth(plain), plain, 1), null);
  // A row whose text is all deeper goes, pipes and all; without its header there is no table.
  const cell = ["| a | b |", "|---|---|", "| {sd2}x{e} | {sd2}y{e} |", "| 1 | 2 |"];
  assert.equal(shownText(scanDepth(cell), cell, 1), "| a | b |\n|---|---|\n| 1 | 2 |");
  const head = ["| a | b |{d2}", "|---|---|", "| 1 | 2 |"];
  assert.equal(shownText(scanDepth(head), head, 1), "");
  // A block-tagged table: nothing at depth 1.
  const tagged = ["{d2}", "| a |", "|---|", "| 1 |"];
  assert.equal(shownText(scanDepth(tagged).slice(1), tagged.slice(1), 1), "");
});

test("the depths offered: depth 1, where the untagged text shows alone, and those the tags use", () => {
  const text = "# Brief\n\nThe gist. {sd2}Some colour.{e}\n\n{d3}\nDeep detail.\n\nThe end.";
  const lines = text.split("\n");
  const infos = scanDepth(lines);
  assert.deepEqual(depthLevels(infos), [2, 3], "the depths the tags use");
  assert.deepEqual(depthChoices(depthLevels(infos)), [1, 2, 3]);
  // At depth 1 the untagged text shows, and nothing tagged.
  assert.deepEqual(shown(text, 1), ["a:# Brief", "a:", "p:The gist. {sd2}Some colour.{e}", "a:", "n:{d3}", "n:Deep detail.", "a:", "a:The end."]);
  assert.deepEqual(depthChoices([1, 4]), [1, 4], "depth 1 once, and no depths the note does not use");
  assert.deepEqual(depthChoices([]), [], "none for a note without tags");
});
