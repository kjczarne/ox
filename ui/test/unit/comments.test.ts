import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { commentKind, footnoteDefs, latest, parseComments, parseDoc, stepRef, threadAt, threadSummary, type CommentKind } from "../../src/comments.ts";

// The core reads these too (comments.rs): the editor and the core must agree on what a comment is.
const cases = JSON.parse(readFileSync(new URL("../../../crates/ox-core/testdata/comments/cases.json", import.meta.url), "utf8"));

test("the golden cases read as the core reads them", () => {
  for (const c of cases) {
    const got = parseComments(c.text, c.kind as CommentKind).threads.map(({ at: _at, ...t }) => t);
    assert.deepEqual(got, c.threads, c.name);
    // `at` is where the reference starts.
    for (const t of parseComments(c.text, c.kind as CommentKind).threads) {
      if (t.at != null) assert.ok(c.text.startsWith(c.kind === "md" ? `[^${t.id}]` : `<a class="comment-ref" href="#${t.id}"`, t.at), `${c.name}: ${t.id}`);
    }
  }
});

test("references, definitions and the highlight each reference is on", () => {
  const text = "A ==b==[^c1] and ==kept[^c2]== and[^c3].\n\n[^c1]: **Ana**, 2026-12-07 09:00: one\n    - **Bo**, 2026-12-08 10:00: two\n[^c2]: **Ana**, 2026-12-06 09:00: x\n[^c3]: y\n";
  const p = parseComments(text);
  assert.deepEqual(
    p.refs.map((r) => [r.id, text.slice(r.from, r.to), r.mark && text.slice(r.mark.from, r.mark.to), r.mark && text.slice(r.mark.textFrom, r.mark.textTo), r.mark?.kept]),
    [
      ["c1", "[^c1]", "==b==", "b", false],
      ["c2", "[^c2]", "==kept[^c2]==", "kept", true],
      ["c3", "[^c3]", null, null, undefined],
    ],
  );
  assert.deepEqual(
    p.defs.map((d) => text.slice(d.from, d.to)),
    ["[^c1]: **Ana**, 2026-12-07 09:00: one\n    - **Bo**, 2026-12-08 10:00: two", "[^c2]: **Ana**, 2026-12-06 09:00: x", "[^c3]: y"],
  );
  assert.equal(latest(p.threads[0]), "2026-12-08 10:00");
  assert.equal(threadSummary(p.threads[0]), "Ana: one (+1 reply)");
  assert.equal(threadSummary(p.threads[2]), "Someone: y");
  // At the cursor: on a reference or its highlight, in a definition, or the nearest on the line.
  assert.equal(threadAt(p, text, text.indexOf("b==") + 1)?.id, "c1");
  assert.equal(threadAt(p, text, text.indexOf("one"))?.id, "c1");
  assert.equal(threadAt(p, text, text.indexOf("[^c3]") + 2)?.id, "c3");
  assert.equal(threadAt(p, text, text.indexOf("and[^c3]"))?.id, "c3");
  assert.equal(threadAt(p, text, text.length)?.id, undefined);
  // Next and previous go round.
  assert.equal(stepRef(p, 0, 1)?.id, "c1");
  assert.equal(stepRef(p, text.indexOf("[^c3]"), 1)?.id, "c1");
  assert.equal(stepRef(p, 0, -1)?.id, "c3");
});

test("ordinary footnotes, which notes take comments, and an editor's document", async () => {
  const defs = footnoteDefs("Text[^1] and[^note].\n\n[^1]: First\n    and more.\n[^note]: Named.\n[^c1]: A comment.\n");
  assert.deepEqual([...defs], [
    ["1", "First\nand more."],
    ["note", "Named."],
  ]);
  assert.equal(commentKind("A/B.md"), "md");
  assert.equal(commentKind("x.ipynb"), "md");
  assert.equal(commentKind("page.HTML"), "html");
  assert.equal(commentKind("x.base"), null);
  assert.deepEqual(parseComments("No comments here [^1].").threads, []);
  // An editor's document is read once per version.
  const { Text } = await import("@codemirror/state");
  const doc = Text.of(["A ==b==[^c1].", "", "[^c1]: **Ana**, 2026-12-07 09:00: one"]);
  assert.equal(parseDoc(doc), parseDoc(doc));
  assert.equal(parseDoc(doc).threads[0].anchor, "b");
  const edited = doc.replace(0, 1, Text.of(["The"]));
  assert.equal(parseDoc(edited).threads[0].at, 9, "read again when it changes");
});

test("the panel's logic: whose remarks, short times, the vault's list, notebook cells", async () => {
  const { countText, editable, filterThreads, isMine, notebookPlace, threadOn, when } = await import("../../src/plugins/comments/model.ts");
  const { Text } = await import("@codemirror/state");
  const text = "A ==b==[^c1] and[^c2].\n\n[^c1]: **Ana Nowak**, 2026-12-07 09:00: one\n    - **Bo**, 2026-12-08 10:00: two\n    - **ana nowak**, 2026-12-08 11:00: three\n[^c2]: **Bo**, 2026-12-06 09:00: x\n";
  const p = parseComments(text);
  const [c1, c2] = p.threads;
  // Yours: by name, case and spacing aside, and `Name <email>` reads as the name.
  assert.ok(isMine(c1.comment, "Ana  Nowak <ana@example.org>"));
  assert.ok(!isMine(c1.comment, null) && !isMine(c1.comment, "Bo"));
  assert.deepEqual(editable(c1, "Ana Nowak"), { reply: 1, remark: c1.replies[1] });
  assert.deepEqual(editable(c2, "Bo"), { remark: c2.comment });
  assert.equal(editable(c2, "Ana Nowak"), null);
  // Times in short.
  const now = new Date(2026, 11, 8, 12, 0);
  assert.deepEqual(
    ["2026-12-08 10:00", "2026-12-07 09:00", "2026-11-30 08:15", "2025-12-07 09:00", "2026-12-08", "soon"].map((t) => when(t, now)),
    ["10:00", "yesterday 09:00", "30 Nov 08:15", "7 Dec 2025", "today", "soon"],
  );
  // The vault's list: newest first, every word somewhere in the thread or its note's path.
  const listed = [
    { ...c2, path: "B.md" },
    { ...c1, path: "A/Note.md" },
  ];
  assert.deepEqual(filterThreads(listed, "").map((t) => t.id), ["c1", "c2"]);
  assert.deepEqual(filterThreads(listed, "bo three").map((t) => t.id), ["c1"]);
  assert.deepEqual(filterThreads(listed, "b.md").map((t) => t.id), ["c2"]);
  assert.deepEqual(filterThreads(listed, "nobody").map((t) => t.id), []);
  // Hovering: on the highlight or the reference, not elsewhere on the line.
  assert.equal(threadOn(p, text.indexOf("b==") + 1)?.id, "c1");
  assert.equal(threadOn(p, text.indexOf("[^c2]") + 1)?.id, "c2");
  assert.equal(threadOn(p, 0), null);
  // A notebook: a Markdown cell's threads go at its end; the last cell's at the note's end; code
  // cells and selections over two cells take none.
  const doc = Text.of(["# Title", "Some text.", "", "x = 1", "", "More text."]);
  const cells = [
    { kind: "markdown" as const, from: 0, key: "a" },
    { kind: "code" as const, from: doc.line(4).from, key: "b" },
    { kind: "markdown" as const, from: doc.line(6).from, key: "c" },
  ];
  assert.deepEqual(notebookPlace(doc, cells, 2, 7), { defs_at: doc.line(2).to });
  assert.deepEqual(notebookPlace(doc, cells, doc.line(6).from, doc.length), {});
  assert.ok("refuse" in notebookPlace(doc, cells, doc.line(4).from, doc.line(4).to));
  assert.ok("refuse" in notebookPlace(doc, cells, 2, doc.line(6).to));
  assert.deepEqual(notebookPlace(doc, [], 2, 7), {});
  assert.deepEqual([0, 1, 5].map(countText), ["No comments", "1 comment", "5 comments"]);
});

test("comments on code: where a new one goes, where threads sit, the note's order, stepping", async () => {
  const { codePlace, mergeThreads, placeCodeThreads, stepPlace } = await import("../../src/plugins/comments/model.ts");
  const { Text } = await import("@codemirror/state");
  // A notebook's text view: a Markdown cell, a code cell, a Markdown cell.
  const doc = Text.of(["# Title", "", "```python", "import os", "x = 1", "```", "", "The end."]);
  const cells = [
    { kind: "markdown" as const, from: 0, key: "m1" },
    { kind: "code" as const, from: doc.line(3).from, key: "k1" },
    { kind: "markdown" as const, from: doc.line(8).from, key: "m2" },
  ];
  const x = doc.line(5).from;
  // Words on a line of code: the cell, the line of its code, the words.
  assert.deepEqual(codePlace(doc, cells, x, x + 1, false), { key: "k1", line: 1, anchor: "x" });
  // The cursor on a line: the line, no words.
  assert.deepEqual(codePlace(doc, cells, doc.line(4).from, doc.line(4).from, false), { key: "k1", line: 0, anchor: "" });
  // Text is not code; a fence, or a selection out of the cell, is refused.
  assert.equal(codePlace(doc, cells, 2, 4, false), null);
  assert.equal(codePlace(doc, cells, doc.line(8).from, doc.line(8).to, false), null);
  assert.ok("refuse" in codePlace(doc, cells, doc.line(3).from, doc.line(3).to, false)!);
  assert.ok("refuse" in codePlace(doc, cells, doc.line(6).from, doc.line(6).to, false)!);
  assert.ok("refuse" in codePlace(doc, cells, x, doc.line(8).to, false)!);
  // A paired note: its cells are its code blocks, with their ends; text between them is not code.
  const note = Text.of(["# Note", "", "```python", "a = 1", "```", "", "Words.", "", "```python", "b = 2", "```"]);
  const blocks = [
    { kind: "code" as const, from: note.line(3).from, to: note.line(5).to, key: "s1" },
    { kind: "code" as const, from: note.line(9).from, to: note.line(11).to, key: null },
  ];
  assert.equal(codePlace(note, blocks, 2, 3, true), null);
  assert.equal(codePlace(note, blocks, note.line(7).from, note.line(7).to, true), null);
  assert.deepEqual(codePlace(note, blocks, note.line(10).from, note.line(10).to, true), { key: null, block: 1, line: 0, anchor: "b = 2" });
  assert.ok("refuse" in codePlace(note, blocks, note.line(4).from, note.line(7).to, true)!);
  // Threads placed: on their words while those are on their line, else on the line; a line past
  // the code is its last line.
  const remark = { author: "Ana", time: "2026-12-07 09:00", text: "Why?" };
  const placed = placeCodeThreads(
    doc,
    cells,
    new Map([
      [
        "k1",
        [
          { id: "c2", line: 1, anchor: "= 1", comment: remark },
          { id: "c3", line: 0, anchor: "gone", comment: remark },
          { id: "c4", line: 9, comment: remark },
        ],
      ],
    ]),
  );
  assert.deepEqual(
    placed.map((p) => [p.thread.id, doc.sliceString(p.from, p.to), p.thread.line, p.thread.cell]),
    [
      ["c2", "= 1", 4, "k1"],
      ["c3", "import os", 3, "k1"],
      ["c4", "x = 1", 4, "k1"],
    ],
  );
  // In the note's order with its footnotes; stepping goes round them all.
  const footnote = { id: "c1", anchor: null, kept: false, line: 7, at: doc.line(8).from, def_line: 9, comment: remark, replies: [] };
  assert.deepEqual(
    mergeThreads([footnote], placed.map((p) => p.thread)).map((t) => t.id),
    ["c3", "c4", "c2", "c1"],
  );
  const places = [{ id: "c1", from: 50, to: 55 }, ...placed.map((p) => ({ id: p.thread.id, from: p.from, to: p.to }))];
  assert.equal(stepPlace(places, 0, 1)?.id, "c3");
  assert.equal(stepPlace(places, 60, 1)?.id, "c3");
  assert.equal(stepPlace(places, 0, -1)?.id, "c1");
  assert.equal(stepPlace([], 0, 1), null);
});
