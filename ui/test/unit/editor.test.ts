import assert from "node:assert/strict";
import { test } from "node:test";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { syntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { checklistAction, lineChanges } from "../../src/editor/checklist.ts";
import { linkAt, linkClickMode, linkText, parseWikiInner } from "../../src/editor/links.ts";
import { obsidianMarkdown } from "../../src/editor/mdext.ts";
import { currentHeading, findSubpath, headingsOf, noteNameFrom } from "../../src/editor/outline.ts";

const md = (doc: string) => EditorState.create({ doc, extensions: [markdown({ base: markdownLanguage, extensions: [obsidianMarkdown] })] });

test("finds the link under the cursor", () => {
  const s = EditorState.create({ doc: "See [[Note#Head|alias]] and [x](sub/My%20Note.md#h) or https://example.org." });
  assert.deepEqual(linkAt(s, 8), { kind: "wiki", target: "Note", subpath: "#Head", embed: false });
  assert.deepEqual(linkAt(s, 30), { kind: "markdown", target: "sub/My Note.md", subpath: "#h", embed: false });
  assert.deepEqual(linkAt(s, 60), { kind: "url", target: "https://example.org", embed: false });
  assert.equal(linkAt(s, 1), null);
  assert.deepEqual(parseWikiInner("A\\|b"), { target: "A" });
});

test("clicks on links: a new tab, or a split with Alt; and the text Copy link gives", () => {
  assert.equal(linkClickMode({ button: 0, altKey: false }), "tab", "Ctrl+click");
  assert.equal(linkClickMode({ button: 1, altKey: false }), "tab", "the middle button");
  assert.equal(linkClickMode({ button: 0, altKey: true }), "split-right", "Ctrl+Alt+click");
  assert.equal(linkText({ kind: "wiki", target: "Note", subpath: "#Head", embed: false }), "[[Note#Head]]");
  assert.equal(linkText({ kind: "wiki", target: "", subpath: "#Head", embed: false }), "[[#Head]]");
  assert.equal(linkText({ kind: "markdown", target: "sub/My Note.md", embed: false }), "sub/My Note.md");
  assert.equal(linkText({ kind: "url", target: "https://example.org", embed: false }), "https://example.org");
});

test("a heading as a note's name", () => {
  for (const [heading, name] of [
    ["Packing list", "Packing list"],
    ["**Call** with [[People/Ana|Ana]]: what/why?", "Call with Ana what why"],
    ["See [the plan](Plan.md) #1", "See the plan 1"],
    ["...", ""],
  ])
    assert.equal(noteNameFrom(heading), name);
});

test("outline headings, current section and subpaths", () => {
  const s = md("# One\ntext\n## Two\n```\n# not a heading\n```\nSetext\n---\nend ^blk\n");
  const hs = headingsOf(s);
  assert.deepEqual(hs.map((h) => [h.level, h.text, h.line]), [[1, "One", 0], [2, "Two", 2], [2, "Setext", 6]]);
  assert.equal(currentHeading(hs, s.doc.line(5).from), 1);
  assert.equal(findSubpath(s, "#two"), 2);
  assert.equal(findSubpath(s, "#One#Two"), 2);
  assert.equal(findSubpath(s, "#^blk"), 8);
  assert.equal(findSubpath(s, "#missing"), null);
});

test("Obsidian syntax nodes", () => {
  const s = md("[[Link]] ![[img.png]] #tag/sub ==hi== %%c%% $x^2$ #123 a#b");
  const names: string[] = [];
  syntaxTree(s).iterate({ enter: (n) => void names.push(n.name) });
  for (const n of ["WikiLink", "Embed", "Hashtag", "Highlight", "OxComment", "InlineMath"]) assert.ok(names.includes(n), n);
  assert.equal(names.filter((n) => n === "Hashtag").length, 1);
});

test("frontmatter is a block with YAML inside, only at the start of the note", () => {
  const s = md("---\ntitle: x\n# not: heading\n---\n# Real\n\n---\nafter a rule\n");
  const names: string[] = [];
  syntaxTree(s).iterate({ enter: (n) => void names.push(n.name) });
  assert.ok(names.includes("Frontmatter"));
  assert.equal(names.filter((n) => n === "Frontmatter").length, 1);
  assert.deepEqual(headingsOf(s).map((h) => h.text), ["Real"]);
});

test("toggle checkbox: lines become tasks, tasks toggle", () => {
  assert.deepEqual(checklistAction("Buy milk"), { kind: "insert", at: 0, text: "- [ ] " });
  assert.deepEqual(checklistAction(""), { kind: "insert", at: 0, text: "- [ ] " });
  assert.deepEqual(checklistAction("    indented"), { kind: "insert", at: 4, text: "- [ ] " });
  assert.deepEqual(checklistAction("- item"), { kind: "insert", at: 2, text: "[ ] " });
  assert.deepEqual(checklistAction("\t* item"), { kind: "insert", at: 3, text: "[ ] " });
  assert.deepEqual(checklistAction("12. step"), { kind: "insert", at: 4, text: "[ ] " });
  assert.deepEqual(checklistAction("> - quoted"), { kind: "insert", at: 4, text: "[ ] " });
  assert.deepEqual(checklistAction("> said"), { kind: "insert", at: 2, text: "- [ ] " });
  assert.deepEqual(checklistAction("**bold**"), { kind: "insert", at: 0, text: "- [ ] " }, "emphasis is not a list marker");
  assert.deepEqual(checklistAction("- [ ] task"), { kind: "toggle" });
  assert.deepEqual(checklistAction("  - [x] done"), { kind: "toggle" });
  assert.deepEqual(checklistAction("1) [/] half"), { kind: "toggle" });
});

test("a task's toggle changes only its status and its done date", () => {
  const apply = (a: string, b: string) => {
    const cs = lineChanges(10, a, b);
    let out = a;
    for (const c of [...cs].reverse()) out = out.slice(0, c.from - 10) + c.insert + out.slice(c.to - 10);
    return { out, cs };
  };
  const done = apply("- [ ] Write it", "- [x] Write it ✅ 2026-11-28");
  assert.equal(done.out, "- [x] Write it ✅ 2026-11-28");
  assert.deepEqual(done.cs, [
    { from: 13, to: 14, insert: "x" },
    { from: 24, to: 24, insert: " ✅ 2026-11-28" },
  ]);
  const undone = apply("- [x] Write it  [completion:: 2026-11-28]", "- [ ] Write it");
  assert.equal(undone.out, "- [ ] Write it");
  assert.deepEqual(undone.cs[0], { from: 13, to: 14, insert: " " });
  const recur = "- [ ] Water 🔁 every day 📅 2026-11-28";
  const next = "- [ ] Water 🔁 every day 📅 2026-11-29\n- [x] Water 🔁 every day 📅 2026-11-28 ✅ 2026-11-28";
  assert.equal(apply(recur, next).out, next);
  assert.deepEqual(lineChanges(0, "same", "same"), []);
});
