import assert from "node:assert/strict";
import { test } from "node:test";
import { editText, frozenColumns, frozenLayout, nextSort, parseEdit, sameProp, withFrozen } from "../../src/plugins/database/cells.ts";

test("a click on a column cycles its sort, and Shift adds columns to it", () => {
  const A = (property: string, direction = "ASC") => ({ property, direction });
  assert.deepEqual(nextSort([], "year", false), [A("year")]);
  assert.deepEqual(nextSort([A("year")], "year", false), [A("year", "DESC")]);
  assert.deepEqual(nextSort([A("year", "DESC")], "year", false), []);
  assert.deepEqual(nextSort([A("year"), A("file.name")], "author", false), [A("author")], "a plain click replaces the sort");
  assert.deepEqual(nextSort([A("year")], "author", true), [A("year"), A("author")]);
  assert.deepEqual(nextSort([A("year"), A("author")], "author", true), [A("year"), A("author", "DESC")]);
  assert.deepEqual(nextSort([A("year"), A("author", "DESC")], "author", true), [A("year")]);
  assert.deepEqual(nextSort([A("note.year")], "year", false), [A("note.year", "DESC")], "note.year is year");
  assert.ok(sameProp("note.Course", "Course") && !sameProp("file.name", "name") && sameProp("formula.x", "formula.x"));
});

test("cell values become editor text and back", () => {
  assert.equal(editText({ $link: "People/Ann Lee.md", display: "Ann Lee" }, "text"), "[[Ann Lee]]");
  assert.equal(editText({ $link: "People/Ann Lee.md", display: "Ann" }, "text"), "[[Ann Lee|Ann]]");
  assert.equal(editText(["a", { $link: "B.md", display: "B" }], "list"), "a, [[B]]");
  assert.equal(editText({ $date: "2026-11-28 14:30" }, "datetime"), "2026-11-28T14:30");
  assert.equal(editText({ $date: "2026-11-28" }, "date"), "2026-11-28");
  assert.equal(editText(null, "text"), "");
  assert.deepEqual(parseEdit("a, [[B, C]], d", "list"), ["a", "[[B, C]]", "d"]);
  assert.equal(parseEdit("42", "number"), 42);
  assert.equal(parseEdit("  ", "text"), null);
  assert.equal(parseEdit("2026-11-28T14:30", "datetime"), "2026-11-28T14:30:00");
  assert.equal(parseEdit("draft", "text"), "draft");
});

test("frozen columns: named as in the view's order, drawn first, each sticking after the ones before", () => {
  const cols = [{ key: "file.name" }, { key: "note.author" }, { key: "year" }, { key: "formula.age" }];
  // Names match however the view writes them (`author` is `note.author`); unknown ones are ignored.
  const frozen = frozenColumns(["formula.age", "author", "nope", 3], cols);
  assert.deepEqual([...frozen].sort(), [1, 3]);
  assert.deepEqual([...frozenColumns(undefined, cols)], []);
  assert.deepEqual([...frozenColumns("file.name", cols)], []);
  // Frozen ones first, in the view's order, then the rest; offsets add up their widths.
  const l = frozenLayout([220, 150, 120, 90], frozen);
  assert.deepEqual(l.order, [1, 3, 0, 2]);
  assert.deepEqual([...l.left], [[1, 0], [3, 150]]);
  assert.equal(l.edge, 3);
  assert.deepEqual(frozenLayout([220, 150], new Set()), { order: [0, 1], left: new Map(), edge: null });
  // Freezing and unfreezing gives the names to save, in the view's order; none left: null.
  assert.deepEqual(withFrozen(cols, frozen, 0, true), ["file.name", "note.author", "formula.age"]);
  assert.deepEqual(withFrozen(cols, frozen, 1, false), ["formula.age"]);
  assert.equal(withFrozen(cols, new Set([2]), 2, false), null);
});
