import { test } from "node:test";
import assert from "node:assert/strict";
import {
  crossrefKind,
  divFence,
  fenceLang,
  includePath,
  isCellOption,
  labelsOf,
  parseAttrs,
  projectRoot,
  referenceText,
  shortcodes,
  stripAttrs,
  trailingAttrs,
} from "../../src/editor/pandoc.ts";
import { groupAt } from "../../src/plugins/citations/scan.ts";

test("pandoc: fence languages in braces", () => {
  for (const [info, lang] of [
    ["python", "python"],
    ["{python}", "python"],
    ["{python echo=false}", "python"],
    ["{.python}", "python"],
    ["{r, echo=FALSE}", "r"],
    ["{mermaid}", "mermaid"],
    ["", ""],
  ])
    assert.equal(fenceLang(info), lang, info);
  assert.ok(isCellOption("#| echo: false") && isCellOption("%%| fig-cap: x") && !isCellOption("# | no"));
});

test("pandoc: attribute blocks, but not depth tags or prose", () => {
  assert.deepEqual(parseAttrs('#fig-a .wide width=50% title="Two words"'), {
    id: "fig-a",
    classes: ["wide"],
    kv: [
      ["width", "50%"],
      ["title", "Two words"],
    ],
  });
  assert.deepEqual(parseAttrs("-")?.classes, ["unnumbered"]);
  for (const no of ["d2", "", "a b", "#a #b", "=x", "just some words"]) assert.equal(parseAttrs(no), null, no);
  assert.equal(trailingAttrs("Results {#sec-results}")?.at, 7);
  assert.equal(stripAttrs("Results {#sec-results .unnumbered}"), "Results");
  assert.equal(stripAttrs("Depth {d2}"), "Depth {d2}");
});

test("pandoc: fenced divs", () => {
  assert.deepEqual(divFence("::: {.callout-note collapse=true}")?.attrs?.classes, ["callout-note"]);
  assert.deepEqual(divFence(":::: warning ::::")?.attrs?.classes, ["warning"]);
  assert.deepEqual(divFence(":::"), { colons: 3, attrs: null });
  for (const empty of ["::: {}", "::: { }", ":::: {} ::::"]) assert.deepEqual(divFence(empty)?.attrs, { id: null, classes: [], kv: [] }, empty);
  for (const no of ["::", "    ::: x", "::: two words", "::: {d2}"]) assert.equal(divFence(no), null, no);
});

test("pandoc: labels and their numbers, as the core finds them", () => {
  const t =
    "---\ntitle: x {#fig-not}\n---\n# Results {#sec-results .unnumbered}\n\n![Growth by year](g.png){#fig-growth width=50%}\n\n" +
    "::: {#fig-panel}\n![](a.png)\n\nBoth panels\n:::\n\n| a |\n|---|\n| 1 |\n\n: Totals {#tbl-totals}\n\n" +
    "$$ E = mc^2 $$ {#eq-energy}\n\n$$\nx\n$$ {#eq-two}\n\n" +
    '```{python}\n#| label: fig-plot\n#| fig-cap: "A plot"\nplot()\n```\n\n```\n![x](y){#fig-code}\n```\n\n## Plain {.unlisted}\n';
  const got = labelsOf(t).map((l) => [l.id, l.number, l.caption]);
  assert.deepEqual(got, [
    ["sec-results", 1, "Results"],
    ["fig-growth", 1, "Growth by year"],
    ["fig-panel", 2, "Both panels"],
    ["tbl-totals", 1, "Totals"],
    ["eq-energy", 1, null],
    ["eq-two", 2, null],
    ["fig-plot", 3, "A plot"],
  ]);
  const labels = labelsOf(t);
  assert.equal(referenceText(labels[0]), "Results");
  assert.equal(referenceText(labels[2]), "Figure 2");
  assert.equal(labels[1].line, 5);
});

test("pandoc: cross-references are not citations", () => {
  assert.equal(crossrefKind("fig-growth"), "fig");
  assert.equal(crossrefKind("smith2020"), null);
  assert.equal(crossrefKind("fig-"), null);
  assert.equal(groupAt("[@fig-growth]", 0), null);
  assert.deepEqual(
    groupAt("[@fig-a; @smith2020]", 0)?.keys.map((k) => k.key),
    ["smith2020"],
  );
});

test("pandoc: shortcodes, and the paths of includes", () => {
  const t = 'A {{< include _intro.qmd >}} and {{< embed "my nb.ipynb#fig-a" echo=true >}}, not {{{< meta x >}}}.';
  const sc = shortcodes(t);
  assert.deepEqual(
    sc.map((s) => [s.name, s.args, s.kv, t.slice(s.argFrom, s.argTo)]),
    [
      ["include", ["_intro.qmd"], [], "_intro.qmd"],
      ["embed", ["my nb.ipynb#fig-a"], [["echo", "true"]], "my nb.ipynb#fig-a"],
    ],
  );
  assert.equal(t.slice(sc[0].from, sc[0].to), "{{< include _intro.qmd >}}");
  assert.equal(includePath("_intro.qmd", "Book/Ch1.qmd", null), "Book/_intro.qmd");
  assert.equal(includePath("../shared/x.md", "Book/Ch1.qmd", null), "shared/x.md");
  assert.equal(includePath("/shared/x.md", "Site/Book/Ch1.qmd", "Site"), "Site/shared/x.md");
  assert.equal(includePath("/x.md", "Book/Ch1.qmd", null), "x.md");
  assert.equal(includePath("../../x.md", "Ch1.qmd", null), null);
  const files = new Set(["Site/_quarto.yml"]);
  assert.equal(projectRoot("Site/Book/Ch1.qmd", (p) => files.has(p)), "Site");
  assert.equal(projectRoot("Other/Ch1.qmd", (p) => files.has(p)), null);
});
