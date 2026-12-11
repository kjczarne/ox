import assert from "node:assert/strict";
import { test } from "node:test";
import { activePanelTab, locate, movePanel, movePanelToSidebar, movePanelToSplit, movePanelToTab, registerPanel, resetSides, restoreSide, showPanel, sidebarPanels, sideSnapshot, sides, unregisterPanel } from "../../src/sidebars.ts";
import { activeTab, layout, leaves, newLeaf, newTab, panelPath, panelTab, replaceLayout, selectTab, type LayoutNode } from "../../src/layout.ts";

const panel = (id: string, side: "left" | "right", section: "top" | "bottom") => ({ id, title: id, render: () => null as any, home: { side, section } });

test("panels move between sections and sidebars, and sections come and go", () => {
  for (const id of ["files", "search"]) registerPanel(panel(id, "left", "top"));
  for (const id of ["outline", "backlinks", "graph", "tags"]) registerPanel(panel(id, "right", "top"));
  registerPanel(panel("calendar", "left", "bottom"));
  assert.deepEqual(sides.left.sections.map((s) => s.tabs), [["files", "search"], ["calendar"]]);

  // Outline on top, graph below, as in the request.
  movePanel("graph", { side: "right", index: 1 });
  assert.deepEqual(sides.right.sections.map((s) => s.tabs), [["outline", "backlinks", "tags"], ["graph"]]);
  assert.equal(sides.right.sections[1].active, "graph");

  // Reorder within a section, before the first tab.
  movePanel("tags", { side: "right", index: 0, at: 0 });
  assert.deepEqual(sides.right.sections[0].tabs, ["tags", "outline", "backlinks"]);

  // A section's only panel moved away: the section closes.
  movePanel("calendar", { side: "right", index: 1, at: 0 });
  assert.deepEqual(sides.left.sections.map((s) => s.tabs), [["files", "search"]]);
  assert.deepEqual(sides.right.sections[1].tabs, ["calendar", "graph"]);
  assert.deepEqual(locate("calendar"), { side: "right", index: 1 });

  // A third section folds into the bottom one.
  movePanel("search", { side: "right", index: 2 });
  assert.equal(sides.right.sections.length, 2);
  assert.deepEqual(sides.right.sections[1].tabs, ["calendar", "graph", "search"]);
});

test("old workspaces (one tab per sidebar) still restore", () => {
  restoreSide("right", { open: false, width: 333, tab: "backlinks" });
  assert.equal(sides.right.open, false);
  assert.equal(sides.right.width, 333);
  assert.equal(sides.right.sections[0].active, "backlinks");
  restoreSide("left", { open: true, width: 250, split: 0.5, sections: [{ tabs: ["files"], active: "files" }, { tabs: ["calendar", "files"], active: "calendar" }] });
  assert.deepEqual(sideSnapshot("left").sections, [
    { tabs: ["files"], active: "files" },
    { tabs: ["calendar"], active: "calendar" },
  ]);
});

const shape = (n: LayoutNode = layout.root): unknown =>
  n.type === "leaf" ? n.tabs.map((t) => t.path) : { [n.dir]: n.children.map((c) => shape(c)) };
const inSides = (id: string) => (["left", "right"] as const).some((side) => sides[side].sections.some((sec) => sec.tabs.includes(id)));

test("a panel moves into a tab and back, and is in one place at a time", () => {
  for (const id of ["files", "search"]) registerPanel(panel(id, "left", "top"));
  for (const id of ["outline", "backlinks", "graph", "tags", "agent"]) registerPanel(panel(id, "right", "top"));
  resetSides();
  replaceLayout(newLeaf([newTab("n1")]));
  const leaf = leaves()[0];
  const agent = panelPath("agent");

  // Into a tab: out of its sidebar, beside the active tab, and shown.
  assert.ok(movePanelToTab("agent", leaf.id));
  assert.deepEqual(shape(), ["n1", agent]);
  assert.equal(activeTab()?.path, agent);
  assert.equal(activePanelTab(), "agent");
  assert.equal(locate("agent"), null);
  assert.ok(!inSides("agent"));
  assert.ok(!sidebarPanels().some((p) => p.id === "agent"), "not offered to move to a tab again");

  // Registered again, reset or restored, it stays in its tab and out of the sidebars.
  registerPanel(panel("agent", "right", "top"));
  resetSides();
  restoreSide("right", { open: true, width: 300, sections: [{ tabs: ["outline", "agent"], active: "agent" }] });
  assert.ok(!inSides("agent"));
  assert.deepEqual(shape(), ["n1", agent]);

  // Shown (agent:open): its tab comes forward.
  selectTab(leaf.id, 0);
  assert.equal(showPanel("agent"), null);
  assert.equal(activeTab()?.path, agent);

  // Dragged onto a sidebar: out of the tabs and into that section.
  movePanel("agent", { side: "left", index: 0, at: 1 });
  assert.deepEqual(shape(), ["n1"]);
  assert.deepEqual(sides.left.sections[0].tabs, ["files", "agent", "search"]);

  // Into a tab again, then back by command: where it first appears, and shown there.
  movePanelToTab("agent", leaves()[0].id);
  assert.ok(!inSides("agent"));
  assert.equal(movePanelToSidebar("agent"), true);
  assert.deepEqual(shape(), ["n1"]);
  assert.ok(sides.right.sections[0].tabs.includes("agent"));
  assert.equal(sides.right.sections[0].active, "agent");
  assert.equal(movePanelToSidebar("agent"), false, "not in a tab");

  // Its plugin turned off: the tab goes; on again, the panel is back in its sidebar.
  movePanelToTab("agent", leaves()[0].id);
  unregisterPanel("agent");
  assert.deepEqual(shape(), ["n1"]);
  assert.equal(panelTab("agent"), null);
  registerPanel(panel("agent", "right", "top"));
  assert.ok(sides.right.sections[0].tabs.includes("agent"));

  // Dropped on a pane's half: a new pane on that side; its section closes when emptied.
  movePanel("graph", { side: "right", index: 1 });
  assert.deepEqual(sides.right.sections[1].tabs, ["graph"]);
  movePanelToSplit("graph", leaves()[0].id, "right");
  assert.deepEqual(shape(), { row: [["n1"], [panelPath("graph")]] });
  assert.equal(sides.right.sections.length, 1, "the section it left closed");
  // Into an empty pane: that pane, not a split of it.
  replaceLayout(newLeaf([]));
  movePanelToSplit("tags", leaves()[0].id, "bottom");
  assert.deepEqual(shape(), [panelPath("tags")]);
  assert.equal(movePanelToTab("nothing", leaves()[0].id), null, "an unknown panel");
});
