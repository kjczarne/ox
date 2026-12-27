import assert from "node:assert/strict";
import { test } from "node:test";
import { cellText, compareCells } from "../../src/plugins/database/cells.ts";
import {
  addLane,
  archiveCard,
  cardInfo,
  cardLabel,
  cardStatus,
  dueLevel,
  emptyBoard,
  moveCard,
  moveLane,
  newCard,
  parseBoard,
  serializeBoard,
  setCardText,
  setCollapsed,
} from "../../src/plugins/kanban/model.ts";

const BOARD = `---

kanban-plugin: board

---

## To Do

- [ ] Write the abstract  [due:: 2026-12-01]  [assignee:: Ann] #conf
- [ ] Book flights @{2026-12-10}
    - [x] compare prices  [completion:: 2026-11-20]


## Done

**Complete**
- [x] Register  [completion:: 2026-11-02]


***

## Archive

- [x] Old thing

%% kanban:settings
\`\`\`
{"kanban-plugin":"board","list-collapse":[false,true]}
\`\`\`
%%`;

test("a board is read and written back unchanged", () => {
  const b = parseBoard(BOARD);
  assert.deepEqual(
    b.lanes.map((l) => [l.title, l.complete, l.cards.length]),
    [
      ["To Do", false, 2],
      ["Done", true, 1],
    ],
  );
  assert.equal(b.archive?.length, 1);
  assert.deepEqual(b.settings, { "kanban-plugin": "board", "list-collapse": [false, true] });
  assert.equal(b.lanes[0].cards[1].lines.length, 2, "the indented line belongs to its card");
  assert.equal(b.lanes[0].cards[0].line, 8, "cards know their line");
  assert.equal(serializeBoard(b), BOARD);
  assert.equal(serializeBoard(parseBoard(emptyBoard())), emptyBoard());
});

test("cards: status, label and fields in Dataview, emoji and Kanban form", () => {
  const [a, b] = parseBoard(BOARD).lanes[0].cards;
  assert.equal(cardStatus(a), " ");
  assert.equal(cardLabel(a), "Write the abstract #conf");
  const ia = cardInfo(a);
  assert.equal(ia.due, "2026-12-01");
  assert.deepEqual(ia.fields, []);
  assert.deepEqual(ia.assignees, ["Ann"]);
  assert.deepEqual(ia.tags, ["conf"]);
  assert.equal(cardInfo(b).due, "2026-12-10");
  assert.equal(cardLabel(b), "Book flights");
  const e = newCard("Call [[Ann Lee]] ⏫ 📅 2026-12-05");
  assert.deepEqual([cardInfo(e).due, cardInfo(e).priority, cardInfo(e).link], ["2026-12-05", "high", "Ann Lee"]);
  // Dates counted from another come to their day.
  const r = newCard("Pack 🛫 due-1w [scheduled:: due - 2 days] 📅 2026-12-20");
  assert.deepEqual([cardInfo(r).start, cardInfo(r).scheduled, cardLabel(r)], ["2026-12-13", "2026-12-18", "Pack"]);
  assert.equal(cardInfo(newCard("Pack [start:: due-2d]")).start, null);
  const edited = setCardText(b, "Book trains\nnote under it");
  assert.deepEqual(edited.lines, ["- [ ] Book trains", "    note under it", "    - [x] compare prices  [completion:: 2026-11-20]"]);
});

test("moving cards and lists, archiving, collapsing", () => {
  const b = parseBoard(BOARD);
  const m = moveCard(b, { lane: 0, index: 0 }, { lane: 1, index: 0 });
  assert.deepEqual(
    m.lanes.map((l) => l.cards.map(cardLabel)),
    [["Book flights"], ["Write the abstract #conf", "Register"]],
  );
  assert.deepEqual(b.lanes[0].cards.length, 2, "the original board is left as it was");
  const down = moveCard(b, { lane: 0, index: 0 }, { lane: 0, index: 2 });
  assert.deepEqual(down.lanes[0].cards.map(cardLabel), ["Book flights", "Write the abstract #conf"]);
  const lanes = moveLane(addLane(b, "Later"), 2, 0);
  assert.deepEqual(lanes.lanes.map((l) => l.title), ["Later", "To Do", "Done"]);
  assert.deepEqual(lanes.settings?.["list-collapse"], [false, false, true], "collapse flags move with their lists");
  const arch = archiveCard(b, { lane: 1, index: 0 });
  assert.deepEqual(arch.archive?.map(cardLabel), ["Old thing", "Register"]);
  assert.deepEqual(setCollapsed(b, 0, true).settings?.["list-collapse"], [true, true]);
  assert.ok(serializeBoard(m).includes("**Complete**\n- [ ] Write the abstract"));
});

test("due levels follow the timeline's", () => {
  assert.equal(dueLevel("2026-11-27", "2026-11-28"), "over");
  assert.equal(dueLevel("2026-11-28", "2026-11-28"), "today");
  assert.equal(dueLevel("2026-11-30", "2026-11-28"), "soon");
  assert.equal(dueLevel("2026-12-04", "2026-11-28"), "week");
  assert.equal(dueLevel("2026-12-24", "2026-11-28"), "later");
  assert.equal(dueLevel("2026-12-04", "2026-11-28", 7, 14), "soon");
});

test("database cells sort and read as text", () => {
  assert.equal(cellText({ $link: "A/B.md", display: "B" }), "B");
  assert.equal(cellText(["x", { $date: "2026-11-28" }]), "x, 2026-11-28");
  const vals = ["Order 10", null, "Order 9", "", "order 1"];
  assert.deepEqual([...vals].sort(compareCells), ["order 1", "Order 9", "Order 10", null, ""]);
  assert.ok(compareCells(2, 10) < 0);
});
