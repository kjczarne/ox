import assert from "node:assert/strict";
import { test } from "node:test";
import { applyChanges, diffLines, merge3 } from "../../src/merge3.ts";

/** Reference: apply both sets of hunks to the base. */
function reference(base: string, mine: string, theirs: string): string {
  const bl = base.split("\n");
  const hunks = [...diffLines(bl, mine.split("\n")), ...diffLines(bl, theirs.split("\n"))].sort((a, b) => a.aStart - b.aStart || a.aEnd - b.aEnd);
  const out: string[] = [];
  let i = 0;
  for (const h of hunks) {
    out.push(...bl.slice(i, h.aStart), ...h.lines);
    i = h.aEnd;
  }
  out.push(...bl.slice(i));
  return out.join("\n");
}

test("diffLines finds the changed lines", () => {
  const h = diffLines(["a", "b", "c", "d"], ["a", "x", "c", "d", "e"]);
  assert.deepEqual(h, [
    { aStart: 1, aEnd: 2, lines: ["x"] },
    { aStart: 4, aEnd: 4, lines: ["e"] },
  ]);
  assert.deepEqual(diffLines(["a"], ["a"]), []);
  assert.deepEqual(diffLines([], ["a"]), [{ aStart: 0, aEnd: 0, lines: ["a"] }]);
});

test("edits on different lines merge; the same lines conflict", () => {
  const base = "# Note\n\nintro\n\n## Log\n- one\n";
  const mine = "# Note\n\nintro, edited by me\n\n## Log\n- one\n";
  const theirs = "# Note\n\nintro\n\n## Log\n- one\n- two (agent)\n";
  const c = merge3(base, mine, theirs)!;
  assert.ok(c);
  assert.equal(applyChanges(mine, c), "# Note\n\nintro, edited by me\n\n## Log\n- one\n- two (agent)\n");
  assert.equal(merge3(base, "# Note\n\nmine\n\n## Log\n- one\n", "# Note\n\ntheirs\n\n## Log\n- one\n"), null);
  // Adjacent lines count as overlapping.
  assert.equal(merge3("a\nb\nc\n", "A\nb\nc\n", "a\nB\nc\n"), null);
});

test("merging matches applying both sets of changes, on random edits", () => {
  let seed = 7;
  const rnd = (n: number) => ((seed = (seed * 1103515245 + 12345) % 2147483648), seed % n);
  const words = ["a", "b", "c", "d", "", "e"];
  const mutate = (lines: string[]) => {
    const out = [...lines];
    const k = 1 + rnd(2);
    for (let i = 0; i < k; i++) {
      const at = rnd(out.length + 1);
      const op = rnd(3);
      if (op === 0) out.splice(at, 0, words[rnd(words.length)] + rnd(9));
      else if (op === 1 && out.length > 1) out.splice(Math.min(at, out.length - 1), 1);
      else if (out.length) out[Math.min(at, out.length - 1)] = "x" + rnd(99);
    }
    return out;
  };
  let merged = 0;
  for (let i = 0; i < 3000; i++) {
    const base = Array.from({ length: 3 + rnd(8) }, () => words[rnd(words.length)]);
    const B = base.join("\n") + (rnd(2) ? "\n" : "");
    const mine = mutate(B.split("\n")).join("\n");
    const theirs = mutate(B.split("\n")).join("\n");
    const c = merge3(B, mine, theirs);
    if (!c) continue;
    merged++;
    assert.equal(applyChanges(mine, c), reference(B, mine, theirs), JSON.stringify({ B, mine, theirs, c }));
  }
  assert.ok(merged > 300, `${merged} merges`);
});
