import { test } from "node:test";
import assert from "node:assert/strict";
import { fileExt, imageEmbeds, itemLabel, keywords, nthAt, parseTaskDates, rankFound, remember, shouldTell, splitFrontmatter, statusText, titleFrom, untilDue, type ReviewStatus } from "../../src/plugins/inbox/model.ts";

test("a selection is the nth time its text occurs", () => {
  const t = "buy milk\nmilk the cow\nmilk";
  assert.equal(nthAt(t, "milk", t.indexOf("milk")), 0);
  assert.equal(nthAt(t, "milk", t.indexOf("milk the")), 1);
  assert.equal(nthAt(t, "milk", t.lastIndexOf("milk")), 2);
  assert.deepEqual(splitFrontmatter("---\ncaptured: x\n---\nbody\n"), ["---\ncaptured: x\n---\n", "body\n"]);
  assert.deepEqual(splitFrontmatter("---\r\na: 1\r\n---\r\nbody"), ["---\r\na: 1\r\n---\r\n", "body"]);
  assert.deepEqual(splitFrontmatter("no frontmatter"), ["", "no frontmatter"]);
  assert.deepEqual(splitFrontmatter("---\nnever closed"), ["", "---\nnever closed"]);
});

test("the words searched for where an item goes, and what is found", () => {
  assert.deepEqual(keywords("- [ ] Ask [[Jane Doe]] about the Kubernetes migration ![[p.jpg]] https://example.com/x [due:: 2026-12-10]"), ["kubernetes", "migration", "jane"]);
  assert.deepEqual(keywords("the and of it"), []);
  const found = [
    { word: "kubernetes", hits: [{ path: "Notes/K8s.md", total_matches: 9 }, { path: "My Projects/Plan.md", total_matches: 1 }, { path: "Inbox/x.md", total_matches: 5 }] },
    { word: "migration", hits: [{ path: "My Projects/Plan.md", total_matches: 2 }, { path: "Notes/pic.png", total_matches: 2 }] },
  ];
  assert.deepEqual(rankFound(found, (p) => p.startsWith("Inbox/")), ["My Projects/Plan.md", "Notes/K8s.md"]);
  // The last places: newest first, each once.
  const a = { path: "A.md", heading: "" };
  const b = { path: "B.md", heading: "Tasks" };
  assert.deepEqual(remember(remember(remember([], a), b), a), [a, b]);
  assert.equal(remember(Array.from({ length: 9 }, (_, i) => ({ path: `${i}.md`, heading: "" })), a).length, 8);
});

test("what an item is called, and a new note's name from it", () => {
  assert.equal(itemLabel({ kind: "note", path: "Inbox/2026-12-06 14.03.md", from: "inbox", hash: "", text: "", date: "2026-12-06T14:03", source: "android" }), "Captured 2026-12-06 14:03 · android");
  assert.equal(itemLabel({ kind: "note", path: "Clippings/Article.md", from: "Clippings", hash: "", text: "" }), "Clippings · Article");
  assert.equal(itemLabel({ kind: "task", path: "Daily/2026-11-20.md", from: "daily", hash: "", text: "- [ ] x", line: 3, date: "2026-11-20" }), "An open task in the daily note of 2026-11-20");
  assert.equal(titleFrom("![[page.jpg]]\n\n- [ ] Plan: the [[Kubernetes|K8s]] move?\nmore"), "Plan the K8s move");
  assert.equal(titleFrom("## A very long idea about how notes, tasks and projects might all fit together one day"), "A very long idea about how notes, tasks and projects might");
  assert.equal(titleFrom("  \n"), "Untitled");
  assert.deepEqual(imageEmbeds("![[a.JPG]] ![[note]] ![[b.png|300]] ![[c.pdf]]"), ["a.JPG", "b.png"]);
});

test("a task's dates as typed", () => {
  const now = new Date("2026-12-07T10:00:00"); // a Monday
  assert.deepEqual(parseTaskDates("", now), {});
  assert.deepEqual(parseTaskDates("fri", now), { scheduled: "2026-12-11" });
  assert.deepEqual(parseTaskDates("due tomorrow", now), { due: "2026-12-08" });
  assert.deepEqual(parseTaskDates("+3d due 2026-12-24", now), { scheduled: "2026-12-10", due: "2026-12-24" });
  assert.deepEqual(parseTaskDates("next mon", now), { scheduled: "2026-12-14" });
  assert.equal(parseTaskDates("someday", now), null);
});

test("the status item, and saying once that a review is due", () => {
  const s: ReviewStatus = { inbox: 3, sources: 1, tasks: 2, waiting: 6, last: "2026-11-30", next: "2026-12-07T09:00", due: true, folder: "Inbox" };
  assert.deepEqual(statusText(s), {
    text: "📥 6 · review due",
    title: "3 in Inbox, 1 in other folders, 2 open tasks in old daily notes. A review is due: click to start it.",
    level: "warn",
  });
  assert.equal(statusText({ ...s, waiting: 0 }), null);
  assert.equal(statusText({ ...s, due: false, next: "2026-12-14T09:00" })?.text, "📥 6");
  assert.equal(shouldTell(s, null), true);
  assert.equal(shouldTell(s, "2026-12-07T09:00"), false, "told already");
  assert.equal(shouldTell({ ...s, waiting: 0 }, null), false, "nothing to review");
  assert.equal(shouldTell({ ...s, due: false }, null), false);
  const at = new Date("2026-12-14T09:00:00").getTime();
  assert.equal(untilDue({ ...s, due: false, next: "2026-12-14T09:00" }, at - 60_000), 60_000);
  assert.equal(untilDue(s), null);
});

test("a captured file keeps its name's extension, else its type's", () => {
  assert.equal(fileExt("Cat photo.JPEG"), "jpg");
  assert.equal(fileExt("notes.pdf", "application/pdf"), "pdf");
  assert.equal(fileExt("image", "image/png"), "png", "a pasted picture has no name of its own");
  assert.equal(fileExt("README"), "bin");
});
