import assert from "node:assert/strict";
import { test } from "node:test";
import { history, undo } from "@codemirror/commands";
import { EditorState, Transaction, type TransactionSpec } from "@codemirror/state";
import { cellHistory, cellsField, insertCell, mergeUp, NotebookModel, setKind, setupFacet, spansFromCells, splitCell, type CellTarget } from "../../src/editor/cells.ts";
import { ansiToHtml, collapseReturns } from "../../src/render/ansi.ts";
import { mergeStreams, pickMime } from "../../src/render/outputdata.ts";
import type { CellSpan } from "../../src/types.ts";

// A text view as the core makes it (crates/ox-core/src/notebook.rs): a blank line between cells.
const TEXT = "# Title\n\nText\n\n```python\nx = 1\ny = 2\n```\n\n## Notes";
const SPANS: CellSpan[] = [
  { kind: "markdown", start: 0, key: "a" },
  { kind: "markdown", start: 2, key: "b" },
  { kind: "code", start: 4, key: "c" },
  { kind: "markdown", start: 9, key: "d" },
];

function editor(text = TEXT, spans = SPANS): CellTarget & { state: EditorState } {
  const model = new NotebookModel({ language: "python", kernel: null, cells: spans });
  const e = {
    state: EditorState.create({ doc: text, extensions: [setupFacet.of({ model, cells: spans }), cellsField, history(), cellHistory] }),
    // Commands pass a spec; undo passes a finished transaction.
    dispatch: (spec: TransactionSpec | Transaction) => {
      e.state = spec instanceof Transaction ? spec.state : e.state.update(spec).state;
    },
  };
  return e;
}
const map = (e: { state: EditorState }) => spansFromCells(e.state.doc, e.state.field(cellsField)).map((s) => `${s.kind[0]}${s.start}${s.key ?? "+"}`).join(" ");
const at = (e: { state: EditorState }, text: string) => e.state.doc.toString().indexOf(text);
const edit = (e: CellTarget & { state: EditorState }, from: number, to: number, insert = "") => e.dispatch({ changes: { from, to, insert } });

test("the cell map follows edits", () => {
  const e = editor();
  assert.equal(map(e), "m0a m2b c4c m9d");
  edit(e, at(e, "Text") + 4, at(e, "Text") + 4, "!\nmore");
  assert.equal(map(e), "m0a m2b c5c m10d", "a line added in a cell moves the cells below");
  // Deleting a whole cell (its text and the blank line after it) leaves the next one.
  edit(e, at(e, "Text"), at(e, "```python"));
  assert.equal(map(e), "m0a c2c m7d");
  // A backspace at the start of a cell takes the blank line before it: still a cell.
  edit(e, at(e, "## Notes") - 1, at(e, "## Notes"));
  assert.equal(map(e), "m0a c2c m6d");
  // Joining its first line onto the line above merges it into the cell above.
  edit(e, at(e, "## Notes") - 1, at(e, "## Notes"));
  assert.equal(map(e), "m0a c2c");
});

test("split, merge, change kind and insert, with undo", () => {
  const e = editor();
  e.dispatch({ selection: { anchor: at(e, "y = 2") } });
  assert.ok(splitCell(e));
  assert.equal(e.state.doc.toString(), "# Title\n\nText\n\n```python\nx = 1\n```\n\n```python\ny = 2\n```\n\n## Notes");
  assert.equal(map(e), "m0a m2b c4c c8+ m12d");
  assert.ok(mergeUp(e, 3));
  assert.equal(e.state.doc.toString(), TEXT, "merging two code cells joins their code");
  assert.equal(map(e), "m0a m2b c4c m9d");
  // Markdown: the new cell starts at the cursor's line, after a blank line.
  e.dispatch({ selection: { anchor: at(e, "Text") } });
  assert.equal(splitCell(e), false, "not on a cell's first line");
  assert.ok(setKind(e, 1, "code"));
  assert.equal(e.state.doc.toString(), TEXT.replace("Text", "```python\nText\n```"));
  assert.equal(map(e), "m0a c2b c6c m11d");
  assert.ok(setKind(e, 1, "markdown"));
  assert.equal(e.state.doc.toString(), TEXT);
  assert.equal(map(e), "m0a m2b c4c m9d");
  assert.ok(insertCell(e, 3, "code", "below"));
  assert.ok(e.state.doc.toString().endsWith("## Notes\n\n```python\n\n```"));
  assert.equal(map(e), "m0a m2b c4c m9d c11+");
  assert.equal(e.state.doc.lineAt(e.state.selection.main.head).number, 13, "the cursor inside the new block");
  assert.ok(insertCell(e, 0, "markdown", "above"));
  assert.ok(e.state.doc.toString().startsWith("\n\n# Title"));
  assert.equal(map(e), "m0+ m2a m4b c6c m11d c13+");
  undo(e);
  undo(e);
  assert.equal(e.state.doc.toString(), TEXT, "undo takes the inserted cells away");
  assert.equal(map(e), "m0a m2b c4c m9d");
});

test("cells in an empty notebook", () => {
  const e = editor("", []);
  assert.equal(map(e), "");
  assert.ok(insertCell(e, 0, "code", "below"));
  assert.equal(e.state.doc.toString(), "```python\n\n```");
  assert.equal(map(e), "c0+");
});

test("terminal text: colours and progress bars", () => {
  assert.equal(ansiToHtml("\x1b[0;31mZeroDivisionError\x1b[0m: x <1>"), '<span class="ansi-fg-1">ZeroDivisionError</span>: x &lt;1&gt;');
  assert.equal(ansiToHtml("\x1b[1;92mok\x1b[0m"), '<span class="ansi-fg-10 ansi-bold">ok</span>');
  assert.equal(ansiToHtml("\x1b[38;5;196mred\x1b[39m"), '<span style="color:rgb(255,0,0)">red</span>');
  assert.equal(ansiToHtml("\x1b[2Kclear"), "clear");
  assert.equal(collapseReturns("load 10%\rload 100%\nrows\r\n"), "load 100%\nrows\n");
});

test("which output shows", () => {
  assert.equal(pickMime({ "text/plain": "x", "text/html": "<b>x</b>" }), "text/html");
  assert.equal(pickMime({ "text/plain": "x", "application/vnd.plotly.v1+json": {}, "text/html": "" }), "application/vnd.plotly.v1+json");
  assert.equal(pickMime({ "image/png": "", "text/plain": "<Figure>" }), "image/png");
  assert.equal(pickMime({ "application/vnd.jupyter.widget-view+json": {} }), "application/vnd.jupyter.widget-view+json");
  const merged = mergeStreams([
    { output_type: "stream", name: "stdout", text: "a" },
    { output_type: "stream", name: "stdout", text: ["b\n"] },
    { output_type: "stream", name: "stderr", text: "c" },
    { output_type: "stream", name: "stdout", text: "d" },
  ]);
  assert.deepEqual(merged.map((o) => o.text), ["ab\n", "c", "d"]);
});
