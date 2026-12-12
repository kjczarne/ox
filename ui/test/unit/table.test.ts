import assert from "node:assert/strict";
import { test } from "node:test";
import {
  applyOp,
  cellAt,
  cellOffset,
  cellSource,
  cellText,
  displayWidth,
  emptyTable,
  formatTable,
  lineDiff,
  moveColumnTo,
  moveRowTo,
  parseTable,
  rowTag,
  setRowTag,
  splitRow,
  type Table,
} from "../../src/editor/tablemodel.ts";

const fmt = (src: string) => formatTable(parseTable(src)!);

test("a table lined up as Obsidian writes it stays byte for byte", () => {
  // A common style: pipes at both ends, dashes as wide as the column.
  const src = [
    "| Item                          | Count | Price |",
    "| ----------------------------- | ----- | ----- |",
    "| Apples (red, from the market) | 12    | 0.40  |",
  ].join("\n");
  assert.equal(fmt(src), src);
  const centered = ["| Feature      |  Value  |", "| ------------ | :-----: |", "| **Vim mode** | enabled |"].join("\n");
  assert.equal(fmt(centered), centered);
});

test("a ragged table is lined up by its columns' alignment", () => {
  const src = "|a|b|c|\n|:-|:-:|-:|\n|long cell|x|1|\n|y||12345|";
  assert.equal(
    fmt(src),
    ["| a         |  b  |     c |", "| :-------- | :-: | ----: |", "| long cell |  x  |     1 |", "| y         |     | 12345 |"].join("\n"),
  );
  // Without the outer pipes, and with a short row and a long one: every row gets every column.
  assert.equal(fmt("a | b\n--- | ---\n1\n1 | 2 | 3"), ["| a   | b   |     |", "| --- | --- | --- |", "| 1   |     |     |", "| 1   | 2   | 3   |"].join("\n"));
});

test("wide characters take two columns, marks none", () => {
  assert.equal(displayWidth("abc"), 3);
  assert.equal(displayWidth("日本語"), 6);
  assert.equal(displayWidth("😀 ok"), 5);
  assert.equal(displayWidth("é"), 1);
  assert.equal(displayWidth("a​b"), 2);
  assert.equal(fmt("| 名前 | x |\n| --- | --- |\n| a | b |"), ["| 名前 | x   |", "| ---- | --- |", "| a    | b   |"].join("\n"));
});

test("escaped pipes, code and wikilink aliases stay in their cell", () => {
  assert.deepEqual(splitRow("| a \\| b | `x|y` | [[Note|alias]] |  |"), ["a \\| b", "`x|y`", "[[Note|alias]]", ""]);
  assert.deepEqual(splitRow("| ends with \\|"), ["ends with \\|"]);
  // What a cell shows while edited, and what is written for what was typed.
  assert.equal(cellText("[[Note\\|alias]] \\| x"), "[[Note|alias]] | x");
  assert.equal(cellSource(" [[Note|alias]] | x "), "[[Note\\|alias]] \\| x");
  assert.equal(cellSource("a \\| b"), "a \\| b", "an escaped pipe stays escaped once");
  assert.equal(cellSource("one\ntwo"), "one<br>two");
  for (const raw of ["plain", "a \\| b", "[[N\\|n]]", "**bold** `code`"]) assert.equal(cellSource(cellText(raw)), raw);
});

test("a place in the table's text is in a cell, and back", () => {
  const src = ["| a   | bb  |", "| --- | --- |", "| x   | yy  |"].join("\n");
  assert.deepEqual(cellAt(src, 0), { row: 0, col: 0 });
  assert.deepEqual(cellAt(src, 2), { row: 0, col: 0 });
  assert.deepEqual(cellAt(src, 6), { row: 0, col: 0 }, "just before the pipe");
  assert.deepEqual(cellAt(src, 7), { row: 0, col: 1 });
  assert.deepEqual(cellAt(src, src.indexOf("---")), { row: 0, col: 0 }, "the separator counts as the header");
  assert.deepEqual(cellAt(src, src.indexOf("yy") + 1), { row: 1, col: 1 });
  assert.equal(cellOffset(src, 1, 1), src.indexOf("yy"));
  assert.equal(cellOffset(src, 1, 1, true), src.indexOf("yy") + 2);
  assert.equal(cellOffset(src, 0, 0), 2);
  // An empty cell's text goes after the space that follows its pipe.
  assert.equal(cellOffset("|     | b   |\n| --- | --- |", 0, 0), 2);
  assert.equal(cellOffset("|| b |\n| --- | --- |", 0, 0), 1);
});

test("rows and columns are inserted, deleted and moved; the header and the last column stay", () => {
  const t: Table = { rows: [["h1", "h2"], ["a", "b"], ["c", "d"]], align: ["left", null] };
  const at = (op: Parameters<typeof applyOp>[1], row: number, col: number) => applyOp(t, op, row, col);
  assert.deepEqual(at("row-below", 1, 0).table.rows, [["h1", "h2"], ["a", "b"], ["", ""], ["c", "d"]]);
  assert.deepEqual(at("row-above", 0, 1), { table: { rows: [["h1", "h2"], ["", ""], ["a", "b"], ["c", "d"]], align: ["left", null] }, row: 1, col: 1 });
  assert.deepEqual(at("delete-row", 2, 0), { table: { rows: [["h1", "h2"], ["a", "b"]], align: ["left", null] }, row: 1, col: 0 });
  assert.equal(at("delete-row", 0, 0).table, t, "the header is not deleted");
  assert.deepEqual(at("move-row-up", 2, 1).table.rows, [["h1", "h2"], ["c", "d"], ["a", "b"]]);
  assert.equal(at("move-row-up", 1, 0).table, t, "nothing goes above the header");
  assert.equal(at("move-row-down", 2, 0).table, t);
  assert.deepEqual(at("column-right", 0, 0), { table: { rows: [["h1", "", "h2"], ["a", "", "b"], ["c", "", "d"]], align: ["left", null, null] }, row: 0, col: 1 });
  assert.deepEqual(at("column-left", 1, 0).table.align, [null, "left", null]);
  assert.deepEqual(at("move-column-right", 1, 0), { table: { rows: [["h2", "h1"], ["b", "a"], ["d", "c"]], align: [null, "left"] }, row: 1, col: 1 });
  assert.deepEqual(at("delete-column", 1, 1), { table: { rows: [["h1"], ["a"], ["c"]], align: ["left"] }, row: 1, col: 0 });
  const one: Table = { rows: [["h"], ["a"]], align: [null] };
  assert.equal(applyOp(one, "delete-column", 0, 0).table, one, "the last column stays");
  assert.deepEqual(at("align-center", 0, 1).table.align, ["left", "center"]);
  assert.deepEqual(at("align-none", 0, 0).table.align, [null, null]);
  assert.equal(formatTable(emptyTable(2)), "|     |     |\n| --- | --- |\n|     |     |");
});

test("a row or a column moved to any place: the rest close up, tags and alignment go with it", () => {
  const t: Table = { rows: [["h1", "h2", "h3"], ["a", "b", "c"], ["d", "e", "f"], ["g", "h", "i"]], align: ["left", null, "right"], tags: ["", " {d2}", "", "{d3}"] };
  // Down past two rows, and back up to the first.
  assert.deepEqual(moveRowTo(t, 1, 3), { ...t, rows: [["h1", "h2", "h3"], ["d", "e", "f"], ["g", "h", "i"], ["a", "b", "c"]], tags: ["", "", "{d3}", " {d2}"] });
  assert.deepEqual(moveRowTo(t, 3, 1).rows.map((r) => r[0]), ["h1", "g", "a", "d"]);
  assert.deepEqual(moveRowTo(t, 3, 1).tags, ["", "{d3}", " {d2}", ""]);
  // The header neither moves nor is moved past; out of range or in place, nothing changes.
  for (const [from, to] of [[0, 2], [2, 0], [1, 4], [5, 1], [2, 2]]) assert.deepEqual(moveRowTo(t, from, to), t, `${from} → ${to}`);
  // A column from the first place to the last, and back; its alignment goes with it.
  assert.deepEqual(moveColumnTo(t, 0, 2), { ...t, rows: [["h2", "h3", "h1"], ["b", "c", "a"], ["e", "f", "d"], ["h", "i", "g"]], align: [null, "right", "left"] });
  assert.deepEqual(moveColumnTo(moveColumnTo(t, 0, 2), 2, 0), t);
  for (const [from, to] of [[-1, 0], [0, 3], [1, 1]]) assert.deepEqual(moveColumnTo(t, from, to), t, `${from} → ${to}`);
  // The table it came from is not changed.
  assert.deepEqual(t.rows[1], ["a", "b", "c"]);
  // Written back, only the moved row's lines change, and the tags stay after their rows.
  const src = "| Item  | Qty |\n| ----- | --: |\n| figs  |   3 |\n| dates |   2 |{d2}\n| limes |   5 |";
  const moved = formatTable(moveRowTo(parseTable(src)!, 3, 1));
  assert.equal(moved, "| Item  | Qty |\n| ----- | --: |\n| limes |   5 |\n| figs  |   3 |\n| dates |   2 |{d2}");
  assert.deepEqual(lineDiff(src, moved), { from: src.indexOf("| figs"), to: src.length, insert: moved.slice(moved.indexOf("| limes")) });
});

test("only the lines that change are rewritten", () => {
  const apply = (a: string, d: ReturnType<typeof lineDiff>) => (d ? a.slice(0, d.from) + d.insert + a.slice(d.to) : a);
  const a = "| a   |\n| --- |\n| x   |\n| y   |";
  assert.equal(lineDiff(a, a), null);
  const typed = "| a   |\n| --- |\n| xz  |\n| y   |";
  assert.deepEqual(lineDiff(a, typed), { from: 16, to: 23, insert: "| xz  |" });
  for (const b of [
    "| a   |\n| --- |\n| x   |\n| y   |\n|     |", // a row added at the end
    "| a   |\n| --- |\n|     |\n| x   |\n| y   |", // in the middle
    "| a   |\n| --- |\n| y   |", // a row deleted
    "| a   |\n| --- |\n| x   |", // the last row deleted
    "| aaaa |\n| ---- |\n| x    |\n| y    |", // every line
  ]) {
    const d = lineDiff(a, b);
    assert.equal(apply(a, d), b);
  }
  const d = lineDiff(a, "| a   |\n| --- |\n| x   |\n| y   |\n|     |")!;
  assert.equal(d.from, a.length, "an added last row touches no line before it");
});

test("text that is not a table is not parsed as one", () => {
  assert.equal(parseTable("| a |"), null);
  assert.equal(parseTable("| a |\n| b |"), null);
  assert.ok(parseTable("| a |\n|:-:|"));
});

test("a depth tag after a row is the row's, not a cell, and stays after it", () => {
  const src = "| Star   | Period |\n| ------ | ------ |\n| LST-07 | 3.4 d  |\n| LST-11 | 1.9 d  |{d2}\n| LST-19 | 5.7 d  | {depth=3}";
  const t = parseTable(src)!;
  assert.equal(t.align.length, 2, "no third column");
  assert.deepEqual(t.rows[2], ["LST-11", "1.9 d"]);
  assert.deepEqual(t.tags, ["", "", "{d2}", " {depth=3}"]);
  assert.equal(formatTable(t), src, "byte for byte");
  assert.equal(rowTag("| a |{d2}  "), "{d2}  ");
  assert.equal(rowTag("| a {d2} |"), "", "inside a cell it is the cell's text");
  assert.equal(rowTag("| a \\|{d2}"), "", "after an escaped pipe it is the cell's text");
  assert.deepEqual(splitRow("| a | b |{d2}"), ["a", "b"]);
  assert.deepEqual(cellAt(src, src.indexOf("1.9")), { row: 2, col: 1 });
  // Cells typed into, rows added, moved and deleted: each tag stays with its row.
  const typed = formatTable({ ...t, rows: t.rows.map((r, i) => (i === 2 ? ["LST-11", "1.95 d"] : r)) });
  assert.ok(typed.includes("| LST-11 | 1.95 d |{d2}\n"), typed);
  const moved = applyOp(applyOp(t, "row-above", 2, 0).table, "move-row-up", 4, 0).table;
  assert.deepEqual(moved.rows.map((r) => r[0]), ["Star", "LST-07", "", "LST-19", "LST-11"]);
  assert.deepEqual(moved.tags, ["", "", "", " {depth=3}", "{d2}"]);
  assert.deepEqual(applyOp(t, "delete-row", 2, 0).table.tags, ["", "", " {depth=3}"]);
  // Tags given and taken away; with none left the table has none.
  const tagged = setRowTag(parseTable("| a |\n| --- |\n| x |")!, 1, "{d2}");
  assert.equal(formatTable(tagged), "| a   |\n| --- |\n| x   |{d2}");
  assert.deepEqual(setRowTag(tagged, 1, ""), parseTable("| a |\n| --- |\n| x |"));
  assert.equal(formatTable(setRowTag(t, 3, "{d4}")).split("\n")[4], "| LST-19 | 5.7 d  | {d4}", "the spaces before it kept");
  assert.equal(parseTable("| a |\n| --- |\n| x |")!.tags, undefined);
});
