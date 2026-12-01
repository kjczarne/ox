import { test } from "node:test";
import assert from "node:assert/strict";
import { fromBase64, splitMath, toBase64 } from "../../src/render/widgets/text.ts";
import { safeStyle, safeUrl } from "../../src/render/widgets/sanitize.ts";
import { NotebookModel } from "../../src/editor/cells.ts";

test("widgets: math in widget text, as Jupyter's widgets typeset it", () => {
  assert.deepEqual(splitMath("Area: $\\pi r^2$ and $$E=mc^2$$."), [
    { text: "Area: " },
    { tex: "\\pi r^2", display: false },
    { text: " and " },
    { tex: "E=mc^2", display: true },
    { text: "." },
  ]);
  assert.deepEqual(splitMath("\\(a\\) \\[b\\]"), [{ tex: "a", display: false }, { text: " " }, { tex: "b", display: true }]);
  // A lone dollar, or one across lines, is not maths.
  assert.deepEqual(splitMath("costs $5"), [{ text: "costs $5" }]);
  assert.deepEqual(splitMath("$a\nb$"), [{ text: "$a\nb$" }]);
});

test("widgets: binary buffers travel as base64 and come back as they were", () => {
  const bytes = new Uint8Array(70000).map((_, i) => (i * 7) % 256);
  const s = toBase64(bytes);
  const back = fromBase64(s);
  assert.equal(back.byteLength, bytes.length);
  assert.deepEqual(new Uint8Array(back.buffer), bytes);
  // A view into part of a buffer sends only that part.
  assert.equal(toBase64(new DataView(bytes.buffer, 1, 3)), Buffer.from([7, 14, 21]).toString("base64"));
  assert.equal(toBase64(new ArrayBuffer(0)), "");
});

test("widgets: HTML from widgets keeps web addresses and harmless styles only", () => {
  assert.ok(safeUrl("https://example.org/a.png", true));
  assert.ok(safeUrl("data:image/png;base64,AAAA", true));
  assert.ok(!safeUrl("data:image/svg+xml,<svg onload=x>", true), "SVG can carry scripts");
  assert.ok(!safeUrl("x.png", true), "a relative address would point into Ox");
  assert.ok(!safeUrl("javascript:alert(1)", false));
  assert.ok(!safeUrl(" JavaScript:alert(1)", false));
  assert.ok(safeUrl("mailto:a@b.c", false) && safeUrl("#top", false) && safeUrl("http://x.org", false));
  assert.ok(!safeUrl("//evil.org/x", false));
  assert.ok(safeStyle("color: red; font-weight: bold"));
  assert.ok(!safeStyle("position: fixed; inset: 0"), "nothing covers Ox");
  assert.ok(!safeStyle("background: url(javascript:x)"));
  assert.ok(!safeStyle("width: expression(alert(1))"));
});

test("widgets: a notebook read again keeps outputs that did not change, so live widgets stay", () => {
  const view = { output_type: "display_data", data: { "application/vnd.jupyter.widget-view+json": { model_id: "s1", version_major: 2 } }, metadata: {} };
  const cells = (outs: unknown[]) => [
    { kind: "code" as const, start: 0, key: "a", execution_count: 1, outputs: [view] },
    { kind: "code" as const, start: 3, key: "b", execution_count: 2, outputs: outs },
  ];
  const state = { version_major: 2, version_minor: 0, state: { s1: { model_name: "IntSliderModel", model_module: "@jupyter-widgets/controls", model_module_version: "2.0.0", state: { value: 3 } } } };
  const m = new NotebookModel({ language: "python", kernel: null, cells: cells([]) as never, widgets: state });
  assert.equal(m.widgets?.state.s1.state.value, 3);
  const a = m.outputs.get("a");
  const b = m.outputs.get("b");
  m.update({ language: "python", kernel: null, cells: cells([{ output_type: "stream", name: "stdout", text: "new" }]) as never, widgets: null });
  assert.equal(m.outputs.get("a"), a, "unchanged: the same object, so its view is not drawn again");
  assert.notEqual(m.outputs.get("b"), b, "changed: drawn again");
  assert.equal(m.widgets, null);
});
