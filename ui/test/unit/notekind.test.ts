import { test } from "node:test";
import assert from "node:assert/strict";
import { isMarkdownPath, linkNameOf, linkNameResolves, noteBadge, noteStem, stripNoteExt } from "../../src/notekind.ts";

test("Markdown notes by extension, .qmd included", () => {
  for (const p of ["a.md", "b.markdown", "Survey.3dmd", "Talks/Talk.qmd", "UP.QMD"]) assert.ok(isMarkdownPath(p), p);
  for (const p of ["page.html", "nb.ipynb", "pic.png", "Talk.qmd.ipynb", "qmd"]) assert.ok(!isMarkdownPath(p), p);
});

test("names drop a Markdown extension only", () => {
  assert.equal(noteStem("Talks/Report.qmd"), "Report");
  assert.equal(noteStem("Report.md"), "Report");
  assert.equal(noteStem("page.html"), "page.html");
  assert.equal(stripNoteExt("Talks/Report.qmd"), "Talks/Report");
  assert.equal(stripNoteExt(".qmd"), ".qmd");
  assert.equal(stripNoteExt("a/.md"), "a/.md");
  assert.equal(noteBadge("Talk.qmd"), "qmd");
  assert.equal(noteBadge("Survey.3dmd"), "3dmd");
  assert.equal(noteBadge("Note.md"), null);
  assert.equal(noteBadge("page.html"), null);
});

test("a bare link finds a .qmd, .3dmd, .html or .ipynb file, as the core resolves it", () => {
  const names = new Set(["note", "report.qmd", "survey.3dmd", "page.html", "growth.ipynb", "pic.png"].map((n) => n));
  assert.equal(linkNameOf("Talks/Report.qmd"), "report.qmd");
  assert.equal(linkNameOf("Note.md"), "note");
  for (const n of ["note", "report", "report.qmd", "survey", "page", "growth", "pic.png"]) assert.ok(linkNameResolves(n, names), n);
  for (const n of ["pic", "missing", "report.md", "v1.2 notes"]) assert.ok(!linkNameResolves(n, names), n);
});
