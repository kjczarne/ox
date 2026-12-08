import assert from "node:assert/strict";
import { test } from "node:test";
import { activeLeafId, addTab, applyMoves, closeLeaf, closeOtherTabs, closeTab, layout, leaves, markActive, moveTab, moveTabToSplit, navTarget, newLeaf, newTab, reopenClosedTab, replaceLayout, setTab, splitLeaf, toggleZoom, zoomedLeafId, type LayoutNode } from "../../src/layout.ts";
import { setNarrow } from "../../src/screen.ts";
import { zoneAt } from "../../src/dnd.ts";

const shape = (n: LayoutNode = layout.root): unknown =>
  n.type === "leaf" ? n.tabs.map((t) => t.path) : { [n.dir]: n.children.map((c) => shape(c)) };

function setup() {
  const a = newLeaf([newTab("a1"), newTab("a2"), newTab("a3")]);
  const b = newLeaf([newTab("b1")]);
  replaceLayout({ type: "split", id: "s0", dir: "row", children: [a, b], sizes: [1, 1] });
  const [la, lb] = leaves();
  return { la, lb, tab: (p: string) => leaves().flatMap((l) => l.tabs).find((t) => t.path === p)!.id };
}

test("tabs reorder within a tab bar", () => {
  const { la, tab } = setup();
  assert.equal(moveTab(tab("a1"), la.id, 3), true);
  assert.deepEqual(shape(), { row: [["a2", "a3", "a1"], ["b1"]] });
  moveTab(tab("a1"), la.id, 0);
  assert.deepEqual(shape(), { row: [["a1", "a2", "a3"], ["b1"]] });
  assert.equal(moveTab(tab("a2"), la.id, 2), false, "dropping a tab just after itself changes nothing");
  assert.equal(moveTab(tab("a2"), la.id, 1), false);
});

test("a tab moves to another pane, and an emptied pane closes", () => {
  const { lb, tab } = setup();
  moveTab(tab("a2"), lb.id, 0);
  assert.deepEqual(shape(), { row: [["a1", "a3"], ["a2", "b1"]] });
  assert.equal(leaves()[1].active, 0, "the moved tab is shown");
  assert.equal(activeLeafId(), leaves()[1].id);
  moveTab(tab("b1"), leaves()[0].id, 2);
  moveTab(tab("a2"), leaves()[0].id, 0);
  assert.deepEqual(shape(), ["a2", "a1", "a3", "b1"]);
});

test("dropping on a pane's half splits it", () => {
  const { la, lb, tab } = setup();
  moveTabToSplit(tab("a3"), lb.id, "bottom");
  assert.deepEqual(shape(), { row: [["a1", "a2"], { column: [["b1"], ["a3"]] }] });
  moveTabToSplit(tab("a2"), la.id, "left");
  assert.deepEqual(shape(), { row: [["a2"], ["a1"], { column: [["b1"], ["a3"]] }] }, "same direction: a sibling, not a nested split");
  assert.equal(moveTabToSplit(tab("a2"), leaves()[0].id, "right"), null, "a pane's only tab cannot split its own pane");
  // Moving the only tab out of a pane into a split elsewhere closes the old pane.
  moveTabToSplit(tab("a2"), leaves()[2].id, "top");
  assert.deepEqual(shape(), { row: [["a1"], { column: [["a2"], ["b1"], ["a3"]] }] });
  assert.equal(activeLeafId(), leaves()[1].id, "the new pane is active");
});

test("drop zones: the nearest edge within a quarter, else the middle", () => {
  const r = { left: 0, top: 0, width: 400, height: 200 };
  assert.equal(zoneAt(200, 100, r), "center");
  assert.equal(zoneAt(20, 100, r), "left");
  assert.equal(zoneAt(390, 100, r), "right");
  assert.equal(zoneAt(200, 190, r), "bottom");
  assert.equal(zoneAt(200, 10, r), "top");
  assert.equal(zoneAt(30, 195, r), "bottom", "the nearer edge wins in a corner");
});

test("on a phone, notes open in the one pane: never a new split, pinned or not", () => {
  const pinned = newLeaf([newTab("daily")], true);
  replaceLayout(pinned);
  markActive(pinned.id);
  // On a desktop, a pinned pane keeps its note: the note goes to a new pane beside it.
  const desk = navTarget();
  assert.equal(desk.created, true);
  replaceLayout(newLeaf([newTab("daily")], true));
  markActive(leaves()[0].id);
  setNarrow(true);
  try {
    const phone = navTarget();
    assert.deepEqual(phone, { leafId: leaves()[0].id, created: false });
    assert.equal(leaves().length, 1);
  } finally {
    setNarrow(false);
  }
});

test("zoom: one pane fills the workspace until another pane comes forward or the layout changes", () => {
  const { la, lb, tab } = setup();
  const sizes = JSON.stringify(layout.root);
  assert.equal(toggleZoom(la.id), true);
  assert.equal(zoomedLeafId(), la.id);
  assert.equal(activeLeafId(), la.id, "the zoomed pane is the active one");
  assert.equal(JSON.stringify(layout.root), sizes, "zooming leaves the layout as it was");
  assert.equal(toggleZoom(la.id), false, "again: unzoomed");
  assert.equal(zoomedLeafId(), null);

  toggleZoom(lb.id);
  markActive(lb.id);
  assert.equal(zoomedLeafId(), lb.id, "the zoomed pane coming forward again keeps the zoom");
  markActive(la.id);
  assert.equal(zoomedLeafId(), null, "another pane coming forward unzooms, as in tmux");

  toggleZoom(la.id);
  moveTab(tab("a2"), lb.id, 0);
  assert.equal(zoomedLeafId(), null, "a tab moved to another pane shows that pane");

  toggleZoom(la.id);
  splitLeaf(la.id, "column", null);
  assert.equal(zoomedLeafId(), null, "a split unzooms");
  assert.equal(leaves().length, 3);

  toggleZoom(la.id);
  closeLeaf(leaves()[1].id);
  assert.equal(zoomedLeafId(), la.id, "closing a hidden pane keeps the zoom");
  closeLeaf(leaves()[1].id);
  assert.equal(zoomedLeafId(), null, "a lone pane is not zoomed");
  assert.equal(toggleZoom(la.id), false, "and cannot be");

  const { lb: b2 } = setup();
  toggleZoom(b2.id);
  closeLeaf(b2.id);
  assert.equal(zoomedLeafId(), null, "closing the zoomed pane unzooms");
  toggleZoom(leaves()[0].id);
  setup();
  assert.equal(zoomedLeafId(), null, "a new layout starts unzoomed");
});

test("closed tabs reopen, the last closed first, where they were and as they were", () => {
  const { la, lb, tab } = setup();
  const all = () => true;
  const here = () => leaves()[0].id;
  reopenClosedTab(() => false, here); // tabs closed by earlier tests are forgotten
  setTab(la.id, tab("a2"), { back: ["older"], mode: "source", view: { zoom: 2 } });
  closeTab(la.id, tab("a2"));
  closeTab(la.id, addTab(la.id, null).id); // an empty tab is not kept
  closeLeaf(lb.id);
  assert.deepEqual(shape(), ["a1", "a3"]);

  let r = reopenClosedTab(all, here)!;
  assert.equal(r.tab.path, "b1", "the last closed first; its pane has gone, so in the one given");
  assert.deepEqual(shape(), ["a1", "a3", "b1"]);
  r = reopenClosedTab(all, here)!;
  assert.deepEqual(shape(), ["a1", "a2", "a3", "b1"], "in its pane, at its place");
  assert.equal(leaves()[0].active, 1, "and shown");
  assert.deepEqual([r.tab.back, r.tab.mode, r.tab.view], [["older"], "source", { zoom: 2 }], "with its history, mode and view");
  assert.notEqual(r.tab.id, "", "a tab of its own");
  assert.equal(reopenClosedTab(all, here), null, "nothing more: the empty tab was not kept");

  // Several tabs closed at once come back in their order.
  markActive(leaves()[0].id);
  closeOtherTabs(leaves()[0].id); // a2 is shown: a1, a3 and b1 close
  assert.deepEqual(shape(), ["a2"]);
  for (let i = 0; i < 3; i++) reopenClosedTab(all, here);
  assert.deepEqual(shape(), ["a1", "a2", "a3", "b1"]);

  // A closed tab follows its note when it moves; one the caller refuses (deleted) is passed over.
  closeTab(leaves()[0].id, tab("a1"));
  closeTab(leaves()[0].id, tab("a3"));
  applyMoves([["a1", "x/a1"]]);
  r = reopenClosedTab((p) => p !== "a3", here)!;
  assert.equal(r.tab.path, "x/a1");
  assert.equal(reopenClosedTab(all, here), null, "the refused one is gone");
});
