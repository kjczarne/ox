import { test } from "node:test";
import assert from "node:assert/strict";
import { lastLine, mustPick, nothingToSend, outcomeNotice, outputText, pickRow, shortPath, type Entry, type Outcome } from "../../src/plugins/sendto/model.ts";

const entry: Entry = {
  program: "pandoc",
  title: null,
  from_note: true,
  line: "pandoc --to revealjs Talk.md",
  cwd: "/v/Talks",
  output: "/v/Talks/Talk.html",
  approved: false,
  error: null,
};
const done: Outcome = {
  program: "pandoc",
  line: "pandoc --to revealjs Talk.md",
  ok: true,
  code: 0,
  stdout: "",
  stderr: "",
  output: "/v/Talks/Talk.html",
  wrote: true,
};

test("sendto: why there is nothing to send a note to", () => {
  assert.equal(nothingToSend({ programs: [entry], refused: [] }, "Talk.md"), null);
  assert.equal(nothingToSend({ programs: [], refused: [{ program: "marp", reason: "marp is not one of the programs…" }] }, "Talk.md"), "marp is not one of the programs…");
  assert.match(nothingToSend({ programs: [], refused: [] }, "Talks/Talk.md")!, /^Talks\/Talk\.md has no options for a program in its frontmatter/);
});

test("sendto: the notice after a run", () => {
  assert.deepEqual(outcomeNotice(done, "/v"), { text: "pandoc wrote Talks/Talk.html", kind: "info" });
  assert.deepEqual(outcomeNotice({ ...done, output: "/home/x/cv.html" }, "/v/"), { text: "pandoc wrote /home/x/cv.html", kind: "info" });
  assert.deepEqual(outcomeNotice({ ...done, wrote: false }, "/v"), { text: "pandoc finished, but Talks/Talk.html is not there", kind: "warn" });
  assert.deepEqual(outcomeNotice({ ...done, output: null }, "/v"), { text: "pandoc finished", kind: "info" });
  assert.deepEqual(outcomeNotice({ ...done, ok: false, code: 64, stderr: "[WARNING] x\nUnknown output format revealjz\n\n" }, "/v"), {
    text: "pandoc failed (status 64): Unknown output format revealjz",
    kind: "error",
  });
  assert.deepEqual(outcomeNotice({ ...done, ok: false, code: null }, "/v"), { text: "pandoc was stopped: it printed nothing", kind: "error" });
});

test("sendto: paths, lines, labels and output", () => {
  assert.equal(shortPath("/v/Talks/Talk.html", "/v"), "Talks/Talk.html");
  assert.equal(shortPath("/vault2/Talk.html", "/v"), "/vault2/Talk.html");
  assert.equal(lastLine("a\n  b  \r\n\n"), "b");
  assert.equal(lastLine(""), "");
  assert.deepEqual(pickRow(entry), { label: "pandoc", detail: "pandoc --to revealjs Talk.md" });
  assert.deepEqual(pickRow({ ...entry, line: null, error: "pandoc.output: no variable ${this.nope}" }), { label: "pandoc", detail: "pandoc.output: no variable ${this.nope}" });
  assert.deepEqual(pickRow({ ...entry, program: "quarto", title: "Render with Quarto", line: "quarto render Talk.md" }), { label: "Render with Quarto", detail: "quarto render Talk.md" });
  assert.equal(outputText({ ...done, stdout: "out", stderr: "warn" }), "$ pandoc --to revealjs Talk.md\n\nout\n\nwarn\n\n(exit status 0)");
});

test("sendto: when to ask which program", () => {
  const quarto: Entry = { ...entry, program: "quarto", title: "Render with Quarto", from_note: false, line: "quarto render Talk.md" };
  // The note's one program runs straight away; anything else is a choice, even one alone.
  assert.equal(mustPick({ programs: [entry], refused: [] }), false);
  assert.equal(mustPick({ programs: [entry, quarto], refused: [] }), true);
  assert.equal(mustPick({ programs: [entry, { ...entry, program: "marp" }], refused: [] }), true);
  assert.equal(mustPick({ programs: [quarto], refused: [] }), true);
  assert.equal(mustPick({ programs: [], refused: [] }), false);
});
