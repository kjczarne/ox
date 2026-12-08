import { test } from "node:test";
import assert from "node:assert/strict";
import { joinPath, outputCreated, previewLine, shQuote, tabsOf, variableValue } from "../../src/plugins/quarto/model.ts";

test("quarto: the file a render wrote", () => {
  const err = "processing file: Talk.qmd\n\npandoc\n  to: html\n\nOutput created: Talk.html\n";
  assert.equal(outputCreated(err), "Talk.html");
  assert.equal(outputCreated("Output created: _site/index.html\nOutput created: _site/Posts/Talk.html\n"), "_site/Posts/Talk.html");
  assert.equal(outputCreated("ERROR: no such format"), null);
  assert.equal(joinPath("/home/me/vault/Talks", "Talk.html"), "/home/me/vault/Talks/Talk.html");
  assert.equal(joinPath("/home/me/vault/Site", "../out/x.html"), "/home/me/vault/out/x.html");
  assert.equal(joinPath("/home/me/vault", "/tmp/x.pdf"), "/tmp/x.pdf");
});

test("quarto: project variables", () => {
  const y = "site:\n  name: Ox notes\n  url: https://example.com\nauthor: Ana\nversion: 1.4\ntags: [a, b]\n";
  assert.equal(variableValue(y, "site.name"), "Ox notes");
  assert.equal(variableValue(y, "author"), "Ana");
  assert.equal(variableValue(y, "version"), "1.4");
  assert.equal(variableValue(y, "tags"), "a, b");
  assert.equal(variableValue(y, "site.missing"), null);
  assert.equal(variableValue(y, "nope"), null);
});

test("quarto: a tabset's tabs, by its highest headings", () => {
  const src = "Dropped.\n\n## R\n\nR code.\n\n### Detail\n\nMore R.\n\n## Python\n\n```\n## not a tab\n```\n\nPython code.\n";
  assert.deepEqual(tabsOf(src), [
    { title: "R", body: "R code.\n\n### Detail\n\nMore R." },
    { title: "Python", body: "```\n## not a tab\n```\n\nPython code." },
  ]);
  assert.deepEqual(tabsOf("No headings"), []);
  assert.deepEqual(tabsOf("# One {#sec-one}\nx")[0].title, "One");
});

test("quarto: the preview's command line", () => {
  assert.equal(previewLine("", "Talks/My Talk.qmd"), "cd Talks && quarto preview 'My Talk.qmd'");
  assert.equal(previewLine("/opt/quarto/bin/quarto", "Talk.qmd"), "/opt/quarto/bin/quarto preview Talk.qmd");
  assert.equal(previewLine("", "it's/-x.qmd"), "cd 'it'\\''s' && quarto preview ./-x.qmd");
  assert.equal(shQuote("a b"), "'a b'");
});
