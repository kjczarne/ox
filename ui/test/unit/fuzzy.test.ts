import assert from "node:assert/strict";
import { test } from "node:test";
import { fuzzy, rank } from "../../src/fuzzy.ts";

test("matches subsequences and prefers word starts and substrings", () => {
  assert.equal(fuzzy("xyz", "Split right"), null);
  assert.deepEqual(fuzzy("spr", "Split right")!.indices.length, 3);
  const r = rank(["Open command palette", "Split right", "Split down", "Close pane"], "split r", (s) => s);
  assert.equal(r[0].item, "Split right");
  assert.deepEqual(rank(["Focus pane to the left", "Close pane"], "fpl", (s) => s).map((r) => r.item), ["Focus pane to the left"]);
});

test("empty query keeps everything", () => {
  assert.equal(rank(["a", "b"], "", (s) => s).length, 2);
});
