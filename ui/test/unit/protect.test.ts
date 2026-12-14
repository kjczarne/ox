import { test } from "node:test";
import assert from "node:assert/strict";
import { lockedRanges, topKey, touchesLocked } from "../../src/editor/lockedkeys.ts";

const NOTE = [
  "---",
  "id: LOT-01JDA000000000000000000004",
  "kind: lot@1",
  "derived_from:",
  "  - id: VHH-01JDA000000000000000000001",
  "    relation: expressed_from",
  "",
  "label: lot B1",
  "---",
  "id: in the body is not a key",
].join("\n");

const at = (s: string) => NOTE.indexOf(s);

test("protect: a locked key spans its lines, a list under it included", () => {
  const r = lockedRanges(NOTE, ["id", "derived_from"]);
  assert.deepEqual(r, [
    [at("id: LOT"), at("id: LOT") + "id: LOT-01JDA000000000000000000004".length],
    [at("derived_from"), at("    relation: expressed_from") + "    relation: expressed_from".length],
  ]);
  assert.deepEqual(lockedRanges(NOTE, []), []);
  assert.deepEqual(lockedRanges("no frontmatter\nid: x\n", ["id"]), []);
});

test("protect: which edits touch a locked key", () => {
  const r = lockedRanges(NOTE, ["id"]);
  const [from, to] = r[0];
  assert.ok(touchesLocked(r, from + 4, from + 5), "a character of the value");
  assert.ok(touchesLocked(r, from + 4, from + 4), "typing inside it");
  assert.ok(!touchesLocked(r, to, to), "a new line after it");
  assert.ok(!touchesLocked(r, from, from), "a line before it");
  assert.ok(touchesLocked(r, from - 1, from + 1), "joining it to the line above");
  const kind = at("kind:");
  assert.ok(!touchesLocked(r, kind, kind + 4), "another key");
});

test("protect: top-level keys, quoted or not", () => {
  assert.equal(topKey("derived_from:"), "derived_from");
  assert.equal(topKey('"odd key": 1'), "odd key");
  assert.equal(topKey("  - id: x"), null);
  assert.equal(topKey("# comment: x"), null);
  assert.equal(topKey("url: https://example.org"), "url");
});
