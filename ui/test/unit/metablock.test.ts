import { test } from "node:test";
import assert from "node:assert/strict";
import { editMeta, metaBlockAt, metaKeys, metaSummary } from "../../src/editor/metablock.ts";

const at = (t: string) => {
  const l = t.split("\n");
  return [(n: number) => l[n] ?? "", l.length] as const;
};

test("meta: the quiet line", () => {
  assert.deepEqual(metaSummary('startTime: "14:00"\nendTime: 15:00  # sharp\nattendees: ["[[Jane Doe]]", "[[Sam Lee]]"]\n'), ["14:00 – 15:00", "[[Jane Doe]], [[Sam Lee]]"]);
  assert.deepEqual(metaSummary("date: 2027-01-12\nallDay: true\ntags:\n  - work/launch\n  - q1\nroom: 12, upstairs\nempty:\n"), ["2027-01-12", "all day", "#work/launch #q1", "room: 12, upstairs"]);
  assert.deepEqual(metaSummary(""), []);
  assert.deepEqual(metaKeys("a: [x, 'y, z']\nb: [[Note]]"), [{ key: "a", values: ["x", "y, z"] }, { key: "b", values: ["[[Note]]"] }]);
});

test("meta: which block a line is in", () => {
  const t = at("## A\n\n```meta\na: 1\n```\ntext\n```meta\nb: 1\n```\n## B\n```js\nx\n```");
  assert.deepEqual(metaBlockAt(...t, 3), { open: 2, close: 4 });
  assert.equal(metaBlockAt(...t, 5), null);
  assert.equal(metaBlockAt(...t, 7), null, "not under a heading");
  assert.equal(metaBlockAt(...t, 11), null);
  assert.equal(metaBlockAt(...at("## A\n```meta\na: 1"), 2), null, "never closed");
});

test("meta: going to a section's block, or making one", () => {
  assert.deepEqual(editMeta(...at("## A\n\n```meta\na: 1\n```"), 0), { goto: 3 });
  assert.deepEqual(editMeta(...at("## A\n\ntext"), 0), { after: 0, insert: "\n\n```meta\n\n```", cursor: 3 });
  assert.deepEqual(editMeta(...at("## A\ntext"), 0), { after: 0, insert: "\n\n```meta\n\n```\n", cursor: 3 });
});
