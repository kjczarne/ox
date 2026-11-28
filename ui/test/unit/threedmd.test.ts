import assert from "node:assert/strict";
import { test } from "node:test";
import { depthLevels, lineShows, scanDepth } from "../../src/plugins/threedmd/scan.ts";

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
