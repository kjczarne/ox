import assert from "node:assert/strict";
import { test } from "node:test";
import { dropGap, dropTo, edgeScroll, findAgain, findTables, markTags, rowTagInput, rowTagShown, tableAtLine, tabTitle, usesDepth } from "../../src/plugins/tabletab/model.ts";

const note = [
  "---",
  "a: | not a table |",
  "---",
  "# Results",
  "",
  "| Star   | Period |",
  "| ------ | ------ |",
  "| LST-07 | 3.4 d  |",
  "| LST-11 | 1.9 d  |{d2}",
  "Text after it, no pipe.",
  "",
  "```",
  "| in | code |",
  "| -- | ---- |",
  "```",
  "",
  "> | quoted | table |",
  "> | ------ | ----- |",
  "",
  "- | in | a list |",
  "  | -- | ------ |",
  "",
  "a | b",
  "--- | ---",
  "1 | 2",
  "",
  "Text | with a pipe",
  "---",
  "",
  "$$",
  "| x | y |",
  "| - | - |",
  "$$",
].join("\n");

test("a note's tables, as live preview draws them", () => {
  const spots = findTables(note);
  assert.deepEqual(
    spots.map((s) => [s.line, s.header]),
    [
      [5, "| Star   | Period |"],
      [22, "a | b"],
    ],
    "not in frontmatter, code, quotes, lists or maths; a setext heading is not one",
  );
  assert.equal(note.slice(spots[0].from, spots[0].to), "| Star   | Period |\n| ------ | ------ |\n| LST-07 | 3.4 d  |\n| LST-11 | 1.9 d  |{d2}");
  assert.equal(note.slice(spots[1].from, spots[1].to), "a | b\n--- | ---\n1 | 2");
  assert.equal(tableAtLine(spots, note, 7), 0);
  assert.equal(tableAtLine(spots, note, 9), -1, "the line after a table");
  assert.equal(tableAtLine(spots, note, 24), 1);
  assert.deepEqual(findTables("| a | b |\n| --- |\n| 1 | 2 |"), [], "a delimiter row needs as many cells as the header");
});

test("a table is found again after the note changed", () => {
  const spots = findTables(note);
  const before = "| New | table |\n| --- | ----- |\n| x | y |\n\n";
  const moved = findTables(before + note);
  // By a place in it (moved with the edit), by its header, then by its place in the order.
  assert.equal(findAgain(moved, { at: spots[0].from + before.length + 3, index: 0 }), 1);
  assert.equal(findAgain(moved, { index: 0, header: "| Star   | Period |" }), 1);
  const renamed = findTables(note.replace("| Star   | Period |", "| Target | Period |"));
  assert.equal(findAgain(renamed, { index: 0, header: "| Star   | Period |" }), 0, "its header changed: its place");
  assert.equal(findAgain(findTables("No tables"), { index: 0, header: "| a |" }), -1);
  // Two tables with one header: the one nearest its old place.
  const twice = findTables("| a |\n| - |\n\n| a |\n| - |\n\n| a |\n| - |\n");
  assert.equal(findAgain(twice, { index: 2, header: "| a |" }), 2);
});

test("the Depth column takes a depth, and shows it", () => {
  assert.equal(rowTagInput("2"), "{d2}");
  assert.equal(rowTagInput(" d3 "), "{d3}");
  assert.equal(rowTagInput("{d4}"), "{d4}");
  assert.equal(rowTagInput("{depth=5}"), "{depth=5}");
  assert.equal(rowTagInput(""), "");
  for (const bad of ["0", "two", "{sd2}", "2 3", "-1"]) assert.equal(rowTagInput(bad), null, bad);
  assert.equal(rowTagShown("{d2}"), "2");
  assert.equal(rowTagShown(" {depth=3}"), "3");
  assert.equal(rowTagShown(""), "");
  assert.ok(usesDepth("text{d2}"));
  assert.ok(usesDepth("{sd3}\nx\n{e}"));
  assert.ok(!usesDepth("{e} alone, or {x}"));
});

test("tags in a cell are marked, never inside an element's attributes", () => {
  assert.equal(markTags("LST-11{d2}"), 'LST-11<span class="ox-depth-tag">{d2}</span>');
  assert.equal(markTags('<a href="x{d2}">a{sd3}</a>'), '<a href="x{d2}">a<span class="ox-depth-tag">{sd3}</span></a>');
  assert.equal(tabTitle("Report", 0, 1), "Table · Report");
  assert.equal(tabTitle("Report", 1, 3), "Table 2 · Report");
});

test("a row or column dragged by its handle: the gap under the pointer, where it lands, the grid scrolled at its edges", () => {
  // Three body rows (rows 1–3) with their middles at 15, 35 and 55.
  const mids = [15, 35, 55];
  assert.equal(dropGap(mids, 0, 1), 1, "above the first body row: before it, under the header");
  assert.equal(dropGap(mids, 20, 1), 2);
  assert.equal(dropGap(mids, 35, 1), 3, "on a middle: after it");
  assert.equal(dropGap(mids, 90, 1), 4, "past the last: after it");
  assert.equal(dropGap([40, 120], 10), 0, "columns count from 0");
  assert.equal(dropGap([], 10, 1), 1);
  // Row 1 dropped in each gap: before itself or just after itself is where it is.
  assert.equal(dropTo(1, 1), null);
  assert.equal(dropTo(1, 2), null);
  assert.equal(dropTo(1, 3), 2);
  assert.equal(dropTo(1, 4), 3);
  assert.equal(dropTo(3, 1), 1);
  assert.equal(dropTo(3, 3), null);
  assert.equal(dropTo(3, 4), null);
  assert.equal(dropTo(0, 2), 1, "a column");
  // Scrolling: none in the middle, faster toward an end and past it, as fast as it goes there.
  assert.equal(edgeScroll(200, 0, 400), 0);
  assert.equal(edgeScroll(32, 0, 400), 0);
  assert.ok(edgeScroll(20, 0, 400) < 0 && edgeScroll(20, 0, 400) > edgeScroll(4, 0, 400));
  assert.equal(edgeScroll(-50, 0, 400), -16);
  assert.ok(edgeScroll(390, 0, 400) > 0);
  assert.equal(edgeScroll(450, 0, 400), 16);
});
