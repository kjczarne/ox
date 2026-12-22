import assert from "node:assert/strict";
import { test } from "node:test";
import { countCrossings, edgePath, fit, layout, reveal, step, type GEdge, type GNode } from "../../src/plugins/timeline/graph-model.ts";

const O = { nodeW: 100, nodeH: 40, gap: 50, spacing: 10, groupGap: 30 };
const n = (key: string, date?: string): GNode => ({ key, date });
const e = (from: string, to: string): GEdge => ({ from, to });

test("each task sits after every task it waits for", () => {
  // a → b → d, a → c → d, d → e: a diamond with a tail.
  const nodes = ["a", "b", "c", "d", "e"].map((k) => n(k));
  const edges = [e("a", "b"), e("a", "c"), e("b", "d"), e("c", "d"), e("d", "e")];
  const l = layout(nodes, edges, O);
  const layerOf = (k: string) => l.boxes.get(k)!.layer;
  assert.deepEqual(["a", "b", "c", "d", "e"].map(layerOf), [0, 1, 1, 2, 3]);
  for (const x of edges) assert.ok(l.boxes.get(x.from)!.x < l.boxes.get(x.to)!.x);
  assert.equal(l.width, 4 * 100 + 3 * 50);
  // b and c share a layer without overlapping.
  const [b, c] = [l.boxes.get("b")!, l.boxes.get("c")!];
  assert.equal(b.x, c.x);
  assert.ok(Math.abs(b.y - c.y) >= 40 + 10);
  // A chain through one task per layer is a straight line.
  assert.equal(l.boxes.get("d")!.y, l.boxes.get("e")!.y);
});

test("a task that waits for several, and one that blocks several", () => {
  const nodes = ["x", "y", "z", "w"].map((k) => n(k));
  const l = layout(nodes, [e("x", "w"), e("y", "w"), e("z", "w")], O);
  assert.equal(l.boxes.get("w")!.layer, 1);
  assert.equal(l.routes.length, 3);
  // The waiting task sits in the middle of the three it waits for.
  const ys = ["x", "y", "z"].map((k) => l.boxes.get(k)!.y).sort((a, b) => a - b);
  assert.equal(l.boxes.get("w")!.y, ys[1]);
  const fan = layout(nodes, [e("w", "x"), e("w", "y"), e("w", "z")], O);
  assert.equal(fan.boxes.get("w")!.layer, 0);
  assert.deepEqual(["x", "y", "z"].map((k) => fan.boxes.get(k)!.layer), [1, 1, 1]);
});

test("long edges pass between the layers, and the order keeps edges from crossing", () => {
  // a1 → b1 → c1 and a2 → b2 → c2, with a1 → c1 skipping a layer. Listed so that the first
  // order crosses: b2 before b1.
  const nodes = ["a1", "a2", "b2", "b1", "c2", "c1"].map((k) => n(k));
  const edges = [e("a1", "b1"), e("b1", "c1"), e("a2", "b2"), e("b2", "c2"), e("a1", "c1"), e("a2", "b1")];
  const l = layout(nodes, edges, O);
  const long = l.routes.find((r) => r.from === "a1" && r.to === "c1")!;
  assert.equal(long.points.length, 3, "through one point in the layer between");
  assert.equal(countCrossings(l), 0);
});

test("groups are stacked by their earliest date, and loops draw their back edge", () => {
  const nodes = [n("late", "2027-02-01"), n("late2"), n("soon", "2027-01-05"), n("soon2"), n("alone", "2027-01-20")];
  const l = layout(nodes, [e("late", "late2"), e("soon", "soon2")], O);
  const g = (k: string) => l.boxes.get(k)!.group;
  assert.deepEqual([g("soon"), g("alone"), g("late")], [0, 1, 2]);
  assert.ok(l.boxes.get("soon")!.y < l.boxes.get("alone")!.y && l.boxes.get("alone")!.y < l.boxes.get("late")!.y);
  assert.equal(l.height, 3 * 40 + 2 * 30);

  const loop = layout(["p", "q", "r"].map((k) => n(k)), [e("p", "q"), e("q", "r"), e("r", "p")], O);
  const backs = loop.routes.filter((r) => r.back);
  assert.equal(backs.length, 1);
  const b = backs[0];
  // Drawn from the prerequisite (later in the flow) back to the task waiting for it.
  assert.ok(b.points[0][0] > b.points[b.points.length - 1][0]);
  assert.ok(loop.boxes.get(b.from)!.x > loop.boxes.get(b.to)!.x);
});

test("edges to tasks not drawn, and self-edges, are left out", () => {
  const l = layout([n("a"), n("b")], [e("a", "b"), e("a", "b"), e("a", "a"), e("a", "missing")], O);
  assert.equal(l.routes.length, 1);
  assert.equal(layout([], [], O).width, 0);
});

test("top to bottom at phone width", () => {
  const l = layout([n("a"), n("b"), n("c")], [e("a", "b"), e("a", "c")], { ...O, vertical: true });
  assert.equal(l.boxes.get("a")!.y, 0);
  assert.equal(l.boxes.get("b")!.y, 40 + 50);
  assert.equal(l.boxes.get("b")!.y, l.boxes.get("c")!.y);
  assert.notEqual(l.boxes.get("b")!.x, l.boxes.get("c")!.x);
  assert.equal(l.height, 2 * 40 + 50);
  const r = l.routes[0];
  assert.deepEqual(r.points[0], [l.boxes.get("a")!.x + 50, 40]);
  assert.match(edgePath(r.points, true), /^M[\d.]+,40 C/);
});

test("keys move along edges and within a layer", () => {
  const nodes = ["a", "b", "c", "d"].map((k) => n(k));
  const edges = [e("a", "b"), e("a", "c"), e("b", "d"), e("c", "d")];
  const l = layout(nodes, edges, O);
  const [top, bottom] = ["b", "c"].sort((p, q) => l.boxes.get(p)!.y - l.boxes.get(q)!.y);
  assert.ok(["b", "c"].includes(step(l, edges, "a", "l")!));
  assert.equal(step(l, edges, "a", "h"), null);
  assert.equal(step(l, edges, top, "j"), bottom);
  assert.equal(step(l, edges, bottom, "k"), top);
  assert.equal(step(l, edges, bottom, "j"), null);
  assert.equal(step(l, edges, "d", "h") !== null, true);
  assert.equal(step(l, edges, "nope", "h"), null);
});

test("edge paths, fitting and revealing", () => {
  assert.equal(edgePath([[0, 0], [100, 50]]), "M0,0 C50,0 50,50 100,50");
  assert.equal(edgePath([]), "");
  const l = layout([n("a"), n("b")], [e("a", "b")], O);
  const f = fit(l, 1000, 500);
  assert.equal(f.scale, 1, "never larger than life");
  assert.equal(f.x, (1000 - 250) / 2);
  const small = fit(l, 141, 100);
  assert.ok(small.scale < 1 && small.scale >= 0.2);
  const box = l.boxes.get("b")!;
  const r = reveal(box, { scale: 1, x: -500, y: 0 }, 300, 200);
  assert.ok(box.x + r.x >= 24);
});
