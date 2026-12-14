import { test } from "node:test";
import assert from "node:assert/strict";
import { groupByType, parseTypes, typeLabel } from "../../src/linktypes.ts";
import type { MentionFile } from "../../src/types.ts";

const f = (path: string, types?: string[]): MentionFile => ({ path, items: [], types });

test("linktypes: backlinks grouped by type, the text's links first", () => {
  const g = groupByType([f("runs/r1.md", ["", "subjects"]), f("lots/b2.md", ["derived_from"]), f("Notes/a.md", [""])]);
  assert.deepEqual(
    g.map((x) => [x.type, x.files.map((y) => y.path)]),
    [
      ["", ["runs/r1.md", "Notes/a.md"]],
      ["derived_from", ["lots/b2.md"]],
      ["subjects", ["runs/r1.md"]],
    ],
  );
  assert.equal(typeLabel(""), "In the text");
  assert.equal(typeLabel("subjects"), "subjects");
});

test("linktypes: no headings when nothing is typed", () => {
  const files = [f("a.md", [""]), f("b.md")];
  assert.deepEqual(groupByType(files), [{ type: null, files }]);
  assert.deepEqual(groupByType([]), []);
});

test("linktypes: types typed by hand", () => {
  assert.deepEqual(parseTypes("derived_from, produced_by"), ["derived_from", "produced_by"]);
  assert.deepEqual(parseTypes("body subjects body"), ["", "subjects"]);
  assert.equal(parseTypes("  "), undefined);
});
