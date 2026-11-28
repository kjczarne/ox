import assert from "node:assert/strict";
import { test } from "node:test";
import { locate, movePanel, registerPanel, restoreSide, sideSnapshot, sides } from "../../src/sidebars.ts";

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
