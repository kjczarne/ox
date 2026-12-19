import assert from "node:assert/strict";
import { test } from "node:test";
import {
  ago,
  boardColumns,
  cardMatches,
  conflictRow,
  describe,
  iterationsOf,
  lineTicket,
  mappingProblems,
  mentionedIssue,
  moveSelection,
  nextPullIn,
  pendingRow,
  statusTypes,
  stripPlace,
  ticketFor,
  ticketUrl,
  withStatusType,
  type GhStatus,
  type ProjectConfig,
  type ProjectMeta,
} from "../../src/plugins/github/model.ts";
import type { TaskOut } from "../../src/types.ts";

const item = (description: string, more: Partial<TaskOut> = {}): TaskOut =>
  ({
    path: "Roadmap",
    line: 0,
    raw: "",
    status: " ",
    status_type: "TODO",
    status_name: "Todo",
    description,
    due: null,
    scheduled: null,
    start: null,
    created: null,
    done: null,
    cancelled: null,
    priority: "none",
    recurrence: null,
    tags: [],
    heading: null,
    urgency: 0,
    children: [],
    assignees: [],
    source: "github:an-org/5",
    item: { id: `PVTI_${description}`, url: null, updated: null, reference: null, iteration: null },
    ...more,
  }) as TaskOut;

const status = (more: Partial<GhStatus> = {}): GhStatus => ({
  sources: [{ name: "github:an-org/5", kind: "project", title: "Roadmap", items: 3, pulled: "2026-12-18T10:00:00Z", statuses: ["Todo", "Done"], url: null }],
  pending: [],
  conflicts: [],
  pulled: "2026-12-18T10:00:00Z",
  error: null,
  offline: false,
  token: "settings",
  interval: 10,
  ...more,
});

test("the status item says what waits and what went wrong", () => {
  const now = Date.parse("2026-12-18T10:05:00Z");
  assert.equal(ago("2026-12-18T10:04:30Z", now), "just now");
  assert.equal(ago("2026-12-18T08:05:00Z", now), "2 h ago");
  assert.equal(describe(status(), null, now).text, "GitHub");
  assert.match(describe(status(), null, now).title, /Last pull: 5 min ago/);
  const p = { id: 1, source: "github:an-org/5", item: "PVTI_1", title: "Fix it", field: "due", before: "2026-12-18", after: "2026-12-19" };
  assert.equal(describe(status({ pending: [p] }), null, now).text, "GitHub ⇡1");
  assert.equal(describe(status({ pending: [p], offline: true }), null, now).text, "GitHub offline ⇡1");
  const c = { id: 2, source: "github:an-org/5", item: "PVTI_1", title: "Fix it", field: "due", theirs: "2026-12-24", mine: "2026-12-21" };
  assert.deepEqual([describe(status({ conflicts: [c] }), null, now).text, describe(status({ conflicts: [c] }), null, now).level], ["GitHub ⚠1", "warn"]);
  assert.equal(describe(null, "no token", now).level, "error");
  assert.equal(pendingRow(p).label, "Fix it: due 2026-12-18 → 2026-12-19");
  assert.equal(pendingRow({ ...p, field: "assignees", before: [], after: ["Ann"] }).label, "Fix it: assignees nobody → Ann");
  assert.equal(conflictRow(c).detail, "GitHub has 2026-12-24; yours was 2026-12-21");
  // Pulls: at once the first time, never within a minute, none at 0.
  assert.equal(nextPullIn(null, 10, now), 0);
  assert.equal(nextPullIn(now - 60_000, 10, now), 9 * 60_000);
  assert.equal(nextPullIn(now, 0.5, now), 60_000);
  assert.equal(nextPullIn(now, 0, now), null);
});

test("a project's items make a column per status, filtered by person and iteration", () => {
  const sprint = { id: "it3", title: "Sprint 3", start: "2026-12-14", end: "2026-12-27" };
  const tasks = [
    item("a", { status_name: "Done", assignees: ["Ann Lee"] }),
    item("b", { assignees: ["Bo"], item: { id: "b", url: null, updated: null, reference: "an-org/app#2", iteration: sprint } }),
    item("c", { status_name: "" }),
    item("d", { item: { id: "d", url: null, updated: null, reference: null, iteration: { ...sprint, id: "it2", title: "Sprint 2", start: "2026-11-30" } } }),
  ];
  const cols = boardColumns(tasks, ["Todo", "In Progress", "Done"]);
  assert.deepEqual(cols.map((c) => [c.name, c.cards.map((t) => t.description)]), [["", ["c"]], ["Todo", ["b", "d"]], ["In Progress", []], ["Done", ["a"]]]);
  assert.deepEqual(boardColumns(tasks.slice(0, 2), ["Todo", "Done"]).map((c) => c.name), ["Todo", "Done"]);
  const f = { who: "", iteration: "", text: "" };
  assert.deepEqual(tasks.filter((t) => cardMatches(t, { ...f, who: "ann lee" })).map((t) => t.description), ["a"]);
  assert.deepEqual(tasks.filter((t) => cardMatches(t, { ...f, who: "-" })).map((t) => t.description), ["c", "d"]);
  assert.deepEqual(tasks.filter((t) => cardMatches(t, { ...f, iteration: "Sprint 3" })).map((t) => t.description), ["b"]);
  assert.deepEqual(tasks.filter((t) => cardMatches(t, { ...f, iteration: "-" })).map((t) => t.description), ["a", "c"]);
  assert.deepEqual(tasks.filter((t) => cardMatches(t, { ...f, text: "app#2" })).map((t) => t.description), ["b"]);
  assert.deepEqual(iterationsOf(tasks), ["Sprint 2", "Sprint 3"]);
  // Keys: h/l skip empty columns, j/k stay in the column.
  const sizes = cols.map((c) => c.cards.length);
  assert.deepEqual(moveSelection(sizes, { col: 1, row: 1 }, "l"), { col: 3, row: 0 });
  assert.deepEqual(moveSelection(sizes, { col: 1, row: 0 }, "j"), { col: 1, row: 1 });
  assert.deepEqual(moveSelection(sizes, { col: 1, row: 1 }, "j"), { col: 1, row: 1 });
  assert.deepEqual(moveSelection(sizes, { col: 0, row: 0 }, "h"), { col: 0, row: 0 });
});

test("tickets on lines and in frontmatter, and their addresses", () => {
  assert.equal(lineTicket("- [ ] Ask [gh_ticket:: an-org/app#12] 📅 2026-12-20"), "an-org/app#12");
  assert.equal(lineTicket("- [ ] Ask (gh_ticket:: https://github.com/an-org/app/issues/12)"), "https://github.com/an-org/app/issues/12");
  assert.equal(lineTicket("- [ ] Ask"), null);
  assert.equal(mentionedIssue("See https://github.com/an-org/app/pull/13 for it"), "https://github.com/an-org/app/pull/13");
  assert.equal(mentionedIssue("Fixed in an-org/app#14."), "an-org/app#14");
  assert.equal(mentionedIssue("a/b/c and #5"), null);
  assert.equal(ticketUrl("an-org/app#12"), "https://github.com/an-org/app/issues/12");
  assert.equal(ticketUrl("PVTI_x"), null);
  assert.equal(ticketFor(item("x")), "PVTI_x");
  assert.equal(ticketFor(item("y", { item: { id: "PVTI_y", url: null, updated: null, reference: "o/r#1", iteration: null } })), "o/r#1");
  const text = "---\ntags: [x]\ngh_ticket: an-org/app#12\n---\n\n# Plan\nBody\n";
  const p = stripPlace(text)!;
  assert.equal(p.ticket, "an-org/app#12");
  assert.equal(text.slice(p.at), "Body\n");
  assert.equal(stripPlace("---\ngh_ticket:\n  - \"o/r#3\"\n---\nText")!.ticket, "o/r#3");
  assert.equal(stripPlace("---\ntitle: x\n---\n# Plan\n"), null);
  assert.equal(stripPlace("# No frontmatter\ngh_ticket: o/r#1\n"), null);
});

test("the mapping: status types, and what must be set", () => {
  const meta: ProjectMeta = {
    id: "PVT_5",
    title: "Roadmap",
    url: "",
    fields: [
      { id: "F1", name: "Status", kind: "SINGLE_SELECT", options: [["Backlog", "a"], ["Doing", "b"], ["Done", "c"]], iterations: [] },
      { id: "F2", name: "Due", kind: "DATE", options: [], iterations: [] },
    ],
  };
  const p: ProjectConfig = { owner: "an-org", number: 5, status: "Status", todo: [], in_progress: ["In Progress"], done: [], cancelled: [], priority: null, estimate: null, start: "", due: "Due", scheduled: "", iteration: "", repository: "" };
  assert.deepEqual(statusTypes(p, meta).map((o) => o.type), ["todo", "todo", "todo"]);
  assert.deepEqual(mappingProblems(p, meta), ["Say which status means done."]);
  const q = withStatusType(withStatusType(p, "Done", "done"), "Doing", "in_progress");
  assert.deepEqual(statusTypes(q, meta).map((o) => o.type), ["todo", "in_progress", "done"]);
  assert.deepEqual(withStatusType(q, "Done", "todo").done, []);
  assert.deepEqual(mappingProblems(q, meta), []);
  assert.equal(mappingProblems({ ...q, status: "Due" }, meta).length, 1);
  assert.deepEqual(mappingProblems({ ...q, repository: "no-slash" }, meta), ["no-slash is not owner/repository."]);
});
