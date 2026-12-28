import assert from "node:assert/strict";
import { test } from "node:test";
import { parser, GFM } from "@lezer/markdown";
import { obsidianMarkdown } from "../../src/editor/mdext.ts";
import { definitionAt, definitionFollows, spanAt } from "../../src/editor/pandoc.ts";

const md = parser.configure([GFM, obsidianMarkdown]);
/** The nodes with one of these names, with their text. */
function nodes(text: string, ...names: string[]) {
  const out: string[] = [];
  md.parse(text).iterate({ enter: (n) => void (names.includes(n.name) && out.push(`${n.name}:${text.slice(n.from, n.to)}`)) });
  return out;
}

test("spans, nested and with links in them", () => {
  assert.deepEqual(nodes("a [b **c**]{.cloze n=1} d", "Span", "StrongEmphasis"), ["Span:[b **c**]{.cloze n=1}", "StrongEmphasis:**c**"]);
  assert.deepEqual(nodes("[a [b]{.x} [l](u) [[W]]]{.y}", "Span", "Link", "WikiLink"), ["Span:[a [b]{.x} [l](u) [[W]]]{.y}", "Span:[b]{.x}", "Link:[l](u)", "WikiLink:[[W]]"]);
  assert.deepEqual(nodes("`[a]{.x}` [l](u){.x} [^1]{.x} [a] {.x} \\[a]{.x}", "Span"), []);
  assert.deepEqual(nodes("[`a]`]{.x} [$x]$ y]{.x}", "Span"), ["Span:[`a]`]{.x}", "Span:[$x]$ y]{.x}"]);
  assert.equal(spanAt('[a]{hint="}" .x}', 0)?.end, 16);
  assert.equal(spanAt("[a\n\nb]{.x}", 0), null);
});

test("definition lists", () => {
  const t = "# H\n\nterm\n:   def\n    more\n\n    second\n\n    - item\n: other\n\nterm 2\n\n~ d *x*\n\nafter\n";
  assert.deepEqual(nodes(t, "Definition"), ["Definition::   def\n    more\n\n    second\n\n    - item", "Definition:: other", "Definition:~ d *x*"]);
  assert.deepEqual(nodes(t, "Paragraph").map((x) => x.slice(10)), ["term", "def\n    more", "second", "item", "other", "term 2", "d *x*", "after"]);
  assert.deepEqual(nodes(t, "CodeBlock"), []);
  // Not a caption, not the second line of a paragraph, not a div's fence.
  assert.deepEqual(nodes("| a |\n| - |\n| b |\n\n: Caption {#tbl-a}\n\ntwo\nlines\n: x\n\nt\n::: {.a}\n:::\n", "Definition"), []);
  assert.deepEqual(nodes("::: {.flashcards}\nt\n: d\n:::\n", "Definition", "DivFence"), ["DivFence:::: {.flashcards}", "Definition:: d", "DivFence::::"]);
  assert.equal(definitionAt(":x"), -1);
  assert.equal(definitionAt(":   x"), 4);
  assert.ok(!definitionFollows([]) && !definitionFollows(["- item"]) && definitionFollows(["a", ""]));
});
