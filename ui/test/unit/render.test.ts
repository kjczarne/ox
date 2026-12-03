import assert from "node:assert/strict";
import { test } from "node:test";
import { parseDateInput } from "../../src/render/dateinput.ts";
import { inlineHtml } from "../../src/render/inline.ts";
import { tableHtml } from "../../src/render/table.ts";

test("inline Markdown renders links, tags, emphasis and escapes HTML", () => {
  const h = inlineHtml("Call **Bob** about [[Projects/Alpha|Alpha]] #todo/later <b>x</b> and [site](https://x.org)");
  assert.ok(h.includes("<strong>Bob</strong>"));
  assert.ok(h.includes('<a class="ox-link" data-link="Projects/Alpha">Alpha</a>'));
  assert.ok(h.includes('data-tag="todo/later"'));
  assert.ok(h.includes("&lt;b&gt;x&lt;/b&gt;"));
  assert.ok(h.includes('href="https://x.org"'));
  assert.ok(inlineHtml("a ==hi== b").includes('<mark class="ox-hl">hi</mark>'));
  assert.ok(inlineHtml("`a*b*c`").includes("<code>a*b*c</code>"));
  assert.ok(!inlineHtml("price #123").includes("ox-tag"));
});

test("tables keep alignment and escaped pipes", () => {
  const h = tableHtml("| a | b |\n| :-- | --: |\n| x \\| y | [[N\\|n]] |");
  assert.ok(h.includes('<th style="text-align:left" data-row="0" data-col="0"><div class="ox-cell">a</div></th>'));
  assert.ok(h.includes('<td style="text-align:left" data-row="1" data-col="0"><div class="ox-cell">x | y</div></td>'));
  assert.ok(h.includes('data-link="N"'));
  // A short row gets empty cells; a line break in a cell is one.
  const short = tableHtml("| a | b |\n| --- | --- |\n| one<br>two |");
  assert.ok(short.includes('<div class="ox-cell">one<br>two</div>'));
  assert.ok(short.includes('data-row="1" data-col="1"><div class="ox-cell"></div>'));
});

test("date input for rescheduling", () => {
  const now = new Date(2026, 10, 26, 15, 0);
  assert.equal(parseDateInput("tomorrow", null, now), "2026-11-27");
  assert.equal(parseDateInput("+3d", "2026-11-30", now), "2026-12-03");
  assert.equal(parseDateInput("2w", null, now), "2026-12-10");
  assert.equal(parseDateInput("2026-01-02", null, now), "2026-01-02");
  assert.equal(parseDateInput("someday", null, now), null);
});
