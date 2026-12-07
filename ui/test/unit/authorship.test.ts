import { test } from "node:test";
import assert from "node:assert/strict";
import { colorOf, initials, nameOnly, PEOPLE_COLORS, slotOf } from "../../src/people.ts";
import { authorOf, blameNow, historyRow, lineTitle, matchLines, NOBODY, YOURS } from "../../src/plugins/git/blame.ts";
import type { BlameData, Commit } from "../../src/plugins/git/model.ts";

const jane: Commit = { id: "a1b2c3d4e5f6", time: 1_765_000_000, author: "Jane Doe", email: "jane@example.com", summary: "Plan the week" };
const bot: Commit = { id: "ffeeddccbbaa", time: 1_765_100_000, author: "Joe", email: "joe@example.com", summary: "Fix", coauthors: ["claude-code <claude-code@agents.invalid>"] };

const data = (text: string | null, lines: number[]): BlameData => ({
  commits: [jane, bot],
  lines,
  text,
  binary: false,
  me: { name: "Me Myself", email: "me@example.com", from: "git" },
});

test("a person's colour is theirs everywhere, or the one set for them", () => {
  assert.equal(slotOf("Jane Doe"), slotOf("  jane doe "));
  assert.ok(slotOf("Jane Doe") >= 0 && slotOf("Jane Doe") < PEOPLE_COLORS);
  assert.match(colorOf("Jane Doe"), /^var\(--person-[1-8]\)$/);
  assert.equal(colorOf("Jane Doe", { "Jane Doe": { color: "#2a9d8f" } }), "#2a9d8f");
  assert.equal(colorOf("Jane Doe", { "Jane Doe": { color: "" } }), colorOf("Jane Doe"));
  // Eight names do not all land on one colour.
  const slots = new Set(["Ann", "Bob", "Cy", "Di", "Ed", "Flo", "Gus", "Hal"].map(slotOf));
  assert.ok(slots.size >= 4, String([...slots]));
});

test("initials and names", () => {
  assert.equal(initials("Jane Doe"), "JD");
  assert.equal(initials("Jane van der Berg"), "JB");
  assert.equal(initials("claude-code"), "CC");
  assert.equal(initials("Jane"), "Ja");
  assert.equal(initials("łukasz"), "Łu");
  assert.equal(initials("  "), "?");
  assert.equal(nameOnly("The Bot <bot@example.com>"), "The Bot");
  assert.equal(nameOnly("Plain"), "Plain");
});

test("the note's lines now, matched to its last commit's", () => {
  assert.deepEqual(matchLines(["a", "b", "c"], ["a", "b", "c"]), [0, 1, 2]);
  assert.deepEqual(matchLines(["a", "b", "c"], ["a", "B", "c", "d"]), [0, -1, 2, -1]);
  assert.deepEqual(matchLines(["a", "b", "c"], ["new", "a", "c"]), [-1, 0, 2]);
  assert.deepEqual(matchLines([], ["x"]), [-1]);
});

test("who wrote each line now: a commit's, yours, or no one's", () => {
  const d = data("# Plan\n\nMonday\r\nTuesday\n", [0, 0, 1, 1]);
  // As committed (with Windows line endings on disk): every line is its commit's; the empty
  // line after the last line break is no one's.
  assert.deepEqual(blameNow(d, "# Plan\n\nMonday\nTuesday\n"), [0, 0, 1, 1, NOBODY]);
  // An edited line and a new one are yours.
  assert.deepEqual(blameNow(d, "# Plan\n\nMonday!\nTuesday\nWednesday"), [0, 0, YOURS, 1, YOURS]);
  // Not committed at all.
  assert.deepEqual(blameNow(data(null, []), "a\nb"), [YOURS, YOURS]);
  assert.equal(authorOf(d, YOURS), "Me Myself");
  assert.equal(authorOf(d, 1), "Joe");
});

test("what a line and a commit say", () => {
  const now = (1_765_100_000 + 3 * 86400) * 1000;
  const t = lineTitle(bot, data(null, []).me, now);
  assert.match(t, /^Joe, \d{4}-\d\d-\d\d \(3 days ago\) · with claude-code · Fix \(ffeeddc\)\. Click/);
  assert.match(lineTitle(null, data(null, []).me, now), /^Me Myself: not committed yet/);
  assert.deepEqual(historyRow(bot, now), { label: "Fix", detail: "Joe · with claude-code", hint: "3 days ago · ffeeddc" });
  assert.equal(historyRow({ ...jane, summary: "" }, now).label, "(no message)");
});
