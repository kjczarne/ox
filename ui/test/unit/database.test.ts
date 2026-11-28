import assert from "node:assert/strict";
import { test } from "node:test";
import { editText, nextSort, parseEdit, sameProp } from "../../src/plugins/database/cells.ts";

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
