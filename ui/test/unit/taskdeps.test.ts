import assert from "node:assert/strict";
import { test } from "node:test";
import { idAt, lineIds, newId, spotAt } from "../../src/plugins/timeline/deps-model.ts";

const at = (line: string) => {
  const col = line.indexOf("|");
  return { text: line.slice(0, col) + line.slice(col + 1), col };
};

test("the cursor in a list of IDs a task waits for", () => {
  let { text, col } = at("- [ ] Write it ⛔ ab12,cd|");
  let s = spotAt(text, col)!;
  assert.equal(s.kind, "dep");
  assert.equal(s.format, "emoji");
  assert.equal(s.prefix, "cd");
  assert.equal(text.slice(s.from, s.to), "cd");
  assert.deepEqual(s.taken, ["ab12"]);

  ({ text, col } = at("- [ ] Write it [dependsOn:: ab12, |] [due:: 2027-01-04]"));
  s = spotAt(text, col)!;
  assert.equal(s.format, "dataview");
  assert.equal(s.prefix, "");
  assert.equal(s.from, col);
  assert.deepEqual(s.taken, ["ab12"]);

  // In the middle of an ID: the whole ID is replaced.
  ({ text, col } = at("- [ ] Write it ⛔ ab|12,cd34 📅 2027-01-04"));
  s = spotAt(text, col)!;
  assert.equal(text.slice(s.from, s.to), "ab12");
  assert.deepEqual(s.taken, ["cd34"]);

  // Right after a comma, with a space and another field after it: the new ID goes at the
  // cursor (a phone's slower typing asks here, before the next letter).
  ({ text, col } = at("- [ ] Write it ⛔ ab12,| 📅 2027-01-04"));
  s = spotAt(text, col)!;
  assert.equal(s.from, col);
  assert.equal(s.to, col);
  assert.equal(s.prefix, "");
  assert.deepEqual(s.taken, ["ab12"]);

  // ⛔ and a space; ⛔ alone is left as typed.
  ({ text, col } = at("- [ ] Write it ⛔ |"));
  assert.equal(spotAt(text, col)?.prefix, "");
  ({ text, col } = at("- [ ] Write it ⛔|"));
  assert.equal(spotAt(text, col), null);
  // Outside the field.
  ({ text, col } = at("- [ ] Wri|te it ⛔ ab12"));
  assert.equal(spotAt(text, col), null);
  ({ text, col } = at("- [ ] Write it ⛔ ab12 📅| 2027-01-04"));
  assert.equal(spotAt(text, col), null);
});

test("the cursor in a task's own ID", () => {
  let { text, col } = at("- [ ] Write it 🆔 wr|");
  let s = spotAt(text, col)!;
  assert.equal(s.kind, "id");
  assert.equal(s.prefix, "wr");
  assert.deepEqual(s.taken, []);
  ({ text, col } = at("- [ ] Write it [id:: |]"));
  s = spotAt(text, col)!;
  assert.equal(s.kind, "id");
  assert.equal(s.format, "dataview");
});

test("the ID under the cursor, and the IDs on a line", () => {
  let { text, col } = at("- [ ] Ship ⛔ ab12, c|d34 🆔 ship");
  assert.deepEqual(idAt(text, col), { id: "cd34", kind: "dep", from: text.indexOf("cd34"), to: text.indexOf("cd34") + 4 });
  ({ text, col } = at("- [ ] Ship ⛔ ab12 🆔 sh|ip"));
  assert.equal(idAt(text, col)?.kind, "id");
  ({ text, col } = at("- [ ] Sh|ip ⛔ ab12"));
  assert.equal(idAt(text, col), null);
  assert.deepEqual(lineIds("- [ ] Ship ⛔ ab12,cd34 🆔 ship"), { id: "ship", deps: ["ab12", "cd34"] });
  assert.deepEqual(lineIds("- [ ] Ship [dependsOn:: ab12, cd34] [id:: ship]"), { id: "ship", deps: ["ab12", "cd34"] });
  assert.deepEqual(lineIds("- [ ] Ship"), { id: null, deps: [] });
});

test("new IDs are new", () => {
  const seq = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5];
  let i = 0;
  const id = newId((x) => x === "aaaaaa", () => seq[i++]);
  assert.equal(id.length, 6);
  assert.notEqual(id, "aaaaaa");
  assert.match(newId(() => false), /^[a-z2-9]{6}$/);
});
