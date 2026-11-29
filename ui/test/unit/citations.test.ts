import { test } from "node:test";
import assert from "node:assert/strict";
import { groupAtPos, keyOfName, scanCitations } from "../../src/plugins/citations/scan.ts";

const keys = (text: string) => scanCitations(text).map((g) => g.keys.map((k) => k.key));

test("citations: Pandoc's bracketed citations, as the core reads them", () => {
  const t = "As shown [@smith2020]. See [see @smith2020, p. 12; also @doe2021, chap. 3] and [-@doe2021, pp. 33-35].";
  const gs = scanCitations(t);
  assert.deepEqual(gs.map((g) => g.text), ["[@smith2020]", "[see @smith2020, p. 12; also @doe2021, chap. 3]", "[-@doe2021, pp. 33-35]"]);
  assert.deepEqual(gs.map((g) => g.keys.map((k) => k.key)), [["smith2020"], ["smith2020", "doe2021"], ["doe2021"]]);
  assert.equal(t.slice(gs[0].keys[0].from, gs[0].keys[0].to), "@smith2020");
  assert.equal(groupAtPos(gs, t.indexOf("p. 12"))?.text, gs[1].text);
  // Internal punctuation belongs to the key; a sentence's full stop does not.
  assert.deepEqual(keys("[@smith:2020.a] [@doe_2021.] [@{odd key}] [@Müller2020]"), [["smith:2020.a"], ["doe_2021"], ["odd key"], ["Müller2020"]]);
});

test("citations: what is not one", () => {
  const t =
    "Mail [chris@example.com] or [x @ y]. ![@img](a.png), [@a](http://x) and [@a][ref]. `[@code]` $[@math]$ %%[@comment]%% \\[@escaped]\n[@def]: http://x\n```\n[@fenced]\n```\n$$\n[@maths]\n$$\nA bare @smith2020. [see @a; and nothing] [[@x#Heading]] [[Not a reference]]";
  assert.deepEqual(scanCitations(t), []);
  assert.deepEqual(keys("---\nref: \"[@inyaml]\"\n---\n[@body]"), [["body"]]);
  assert.deepEqual(keys("~~~\n[@x]\n~~~\n[@y] %%\n[@z]\n%% [@w]"), [["y"], ["w"]]);
});

test("citations: links to literature notes count, with their text", () => {
  const t = "See [[@liu2021]] and [[Literature/@zhang2023|GearNet]] but not [[Liu]].";
  const gs = scanCitations(t);
  assert.deepEqual(
    gs.map((g) => [g.kind, g.text, g.alias, g.target]),
    [
      ["link", "[@liu2021]", undefined, "@liu2021"],
      ["link", "[@zhang2023]", "GearNet", "Literature/@zhang2023"],
    ],
  );
  assert.equal(t.slice(gs[1].from, gs[1].to), "[[Literature/@zhang2023|GearNet]]");
  // Another name pattern for literature notes.
  assert.deepEqual(scanCitations("[[ref-liu2021]] [[@liu2021]]", "ref-{{citekey}}").map((g) => g.keys[0].key), ["liu2021"]);
  assert.equal(keyOfName("Literature/@smith2020.md"), "smith2020");
  assert.equal(keyOfName("@"), null);
  assert.equal(keyOfName("smith", "@{{citekey}}"), null);
});
