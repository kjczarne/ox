import assert from "node:assert/strict";
import { test } from "node:test";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { syntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { linkAt, parseWikiInner } from "../../src/editor/links.ts";
import { obsidianMarkdown } from "../../src/editor/mdext.ts";
import { currentHeading, findSubpath, headingsOf } from "../../src/editor/outline.ts";

const md = (doc: string) => EditorState.create({ doc, extensions: [markdown({ base: markdownLanguage, extensions: [obsidianMarkdown] })] });

test("finds the link under the cursor", () => {
  const s = EditorState.create({ doc: "See [[Note#Head|alias]] and [x](sub/My%20Note.md#h) or https://example.org." });
  assert.deepEqual(linkAt(s, 8), { kind: "wiki", target: "Note", subpath: "#Head", embed: false });
  assert.deepEqual(linkAt(s, 30), { kind: "markdown", target: "sub/My Note.md", subpath: "#h", embed: false });
  assert.deepEqual(linkAt(s, 60), { kind: "url", target: "https://example.org", embed: false });
  assert.equal(linkAt(s, 1), null);
  assert.deepEqual(parseWikiInner("A\\|b"), { target: "A" });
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
