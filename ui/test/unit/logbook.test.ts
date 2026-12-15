import { test } from "node:test";
import assert from "node:assert/strict";
import {
  barParts,
  sealNotice,
  stampingNotice,
  stampTime,
  blobAddress,
  blobSummary,
  blockOptions,
  bookOf,
  csvRows,
  dateShown,
  entryKindsFor,
  flowYaml,
  identitySkeleton,
  isTable,
  kindLabel,
  logBlock,
  logLines,
  matrixBlock,
  matrixMore,
  matrixTable,
  noteLines,
  resultsLine,
  sizeText,
  subjectsField,
  valueText,
  who,
  type Bar,
  type KindInfo,
  type LogItem,
  type Matrix,
} from "../../src/plugins/logbook/model.ts";

const LOT = "LOT-01JDA000000000000000000004";
const VHH = "VHH-01JDA000000000000000000001";

test("who recorded a record: a person, or an agent for a person", () => {
  assert.equal(who({ type: "human", user: "Ana Tester" }), "Ana Tester");
  assert.equal(who({ type: "agent", agent: "claude-code", model: "claude-opus-5-5", on_behalf_of: "Ana Tester" }), "claude-code (claude-opus-5-5) for Ana Tester");
  assert.equal(who({ type: "agent", agent: "claude-code", model: "unknown", on_behalf_of: "Ana" }), "claude-code for Ana");
  assert.equal(who(undefined), "");
});

test("values with units and qualifiers, and an entry's results in a line", () => {
  assert.equal(valueText({ value: 4.2, unit: "nM", qualifier: "=" }), "4.2 nM");
  assert.equal(valueText({ value: 0.1, unit: "nM", qualifier: "<" }), "< 0.1 nM");
  assert.equal(valueText({ value: 0.93, unit: "1" }), "0.93");
  assert.equal(valueText({ value: "aggregated" }), "aggregated");
  const r = (subject: string, measure: string, value: number, unit: string) => ({ entry: "EXP-1", subject, measure, value, unit });
  assert.equal(resultsLine([r(LOT, "KD", 4.2, "nM"), r(LOT, "kon", 150000, "1/(M.s)")]), "KD 4.2 nM · kon 150000 1/(M.s)");
  // About two subjects: each named.
  assert.equal(resultsLine([r(LOT, "KD", 4.2, "nM"), r(VHH, "KD", 5, "nM")], (id) => id.slice(0, 3)), "KD 4.2 nM (LOT) · KD 5 nM (VHH)");
  // The rows of a result table are counted.
  const row = { ...r(LOT, "KD", 4.1, "nM"), table: true };
  assert.equal(resultsLine([r(LOT, "KD", 4.2, "nM"), row, row]), "KD 4.2 nM · 2 rows in its table");
  assert.equal(resultsLine([row]), "1 row in its table");
});

test("dates as the log shows them", () => {
  assert.equal(dateShown("2026-11-20T14:30:00-05:00"), "2026-11-20 14:30");
  assert.equal(dateShown("2026-11-20"), "2026-11-20");
  assert.equal(dateShown(undefined), "");
  assert.equal(dateShown("someday"), "someday");
});

test("an entity's log: newest first as the core gives it, drafts, corrections and descendants marked", () => {
  const items: LogItem[] = [
    {
      entry: { id: "EXP-2", path: "Lab/entries/bli2.md", kind: "binding_bli@1", status: "sealed", date: "2026-11-22T10:00:00-05:00", recorded_by: { type: "agent", agent: "claude-code", on_behalf_of: "Ana" } },
      via: LOT,
      generation: 1,
      results: [{ entry: "EXP-2", subject: LOT, measure: "KD", value: 4.6, unit: "nM" }],
    },
    {
      entry: { id: "EXP-1", path: "Lab/entries/bli.md", kind: "binding_bli@1", status: "sealed", date: "2026-11-20T14:30:00-05:00", label: "first run", recorded_by: { type: "human", user: "Ana" } },
      via: LOT,
      generation: 1,
      superseded_by: "EXP-2",
      results: [],
    },
    { entry: { id: "EXP-0", path: "Lab/entries/expr.md", kind: "expression@1", status: "draft", date: "2026-11-18" }, via: VHH, generation: 0, results: [] },
  ];
  const lines = logLines(items);
  assert.deepEqual(
    lines.map((l) => [l.id, l.kind, l.date, l.who, l.draft, l.supersededBy ?? "", l.via ?? ""]),
    [
      ["EXP-2", "binding_bli", "2026-11-22 10:00", "claude-code for Ana", false, "", LOT],
      ["EXP-1", "binding_bli", "2026-11-20 14:30", "Ana", false, "EXP-2", LOT],
      ["EXP-0", "expression", "2026-11-18", "", true, "", ""],
    ],
  );
  assert.equal(lines[0].results, "KD 4.6 nM");
  assert.equal(lines[1].label, "first run");
});

test("the log of a note outside a logbook names each note and what it links through", () => {
  const lines = noteLines([
    { path: "Actions/Follow-up.md", date: "2026-11-21", key: "meeting", via: "Meetings/Review.md", generation: 1 },
    { path: "Meetings/Review.md", date: "2026-11-20", key: "project", via: "Projects/Alpha.md", generation: 0 },
    { path: "Meetings/Someday.md", key: "project", via: "Projects/Alpha.md", generation: 0 },
  ]);
  assert.deepEqual(
    lines.map((l) => [l.name, l.date, l.key, l.via ?? ""]),
    [
      ["Follow-up", "2026-11-21", "meeting", "Review"],
      ["Review", "2026-11-20", "project", ""],
      ["Someday", "", "project", ""],
    ],
  );
});

test("the record bar: kind, name, ID, status and problems", () => {
  const base: Bar = { id: "EXP-1", kind: "binding_bli@1", title: "Binding by BLI", type: "entry", status: "draft", logbook: "Lab", errors: 0, warnings: 0 };
  assert.deepEqual(barParts(base), {
    kind: "Binding by BLI",
    name: "EXP-1",
    id: "EXP-1",
    status: "Draft",
    statusClass: "draft",
    problems: null,
    stamp: null,
    stampTitle: null,
    stampClass: null,
  });
  assert.equal(barParts({ ...base, status: "sealed" }).status, "Sealed");
  const sup = barParts({ ...base, status: "superseded", superseded_by: { id: "EXP-2", path: "Lab/entries/bli2.md" } });
  assert.deepEqual([sup.status, sup.statusClass], ["Superseded by EXP-2", "superseded"]);
  assert.equal(barParts({ ...base, errors: 2, warnings: 1 }).problems, "2 errors, 1 warning");
  assert.equal(barParts({ ...base, errors: 1 }).problems, "1 error");
  const ent = barParts({ ...base, type: "entity", kind: "vhh@1", title: "", label: "clone A", status: undefined });
  assert.deepEqual([ent.kind, ent.name, ent.status], ["vhh", "clone A", null]);
});

test("the record bar: a sealed entry's timestamp, or that it waits for one (OX-164)", () => {
  const sealed: Bar = { id: "EXP-1", kind: "binding_bli@1", title: "", type: "entry", status: "sealed", logbook: "Lab", errors: 0, warnings: 0 };
  assert.equal(barParts(sealed).stamp, null, "a logbook that names no authority shows none");
  const stamped = barParts({ ...sealed, stamp: { time: "2026-12-15T10:31:02Z", authority: "CN=Example TSA", waiting: false } });
  assert.deepEqual([stamped.stamp, stamped.stampClass], ["Timestamped 2026-12-15 10:31 UTC", "stamped"]);
  assert.match(stamped.stampTitle!, /by CN=Example TSA .* at 2026-12-15T10:31:02Z/);
  const waiting = barParts({ ...sealed, stamp: { waiting: true } });
  assert.deepEqual([waiting.stamp, waiting.stampClass], ["Not yet timestamped", "waiting"]);
  assert.match(waiting.stampTitle!, /next commit/);
  assert.equal(barParts({ ...sealed, type: "entity", stamp: { waiting: true } }).stamp, null, "an entity is never timestamped");
});

test("the notices after sealing and timestamping (OX-164)", () => {
  assert.deepEqual(sealNotice("EXP-1", undefined), { text: "Sealed EXP-1", level: "info" });
  assert.deepEqual(sealNotice("EXP-1", { time: "2026-12-15T10:31:02Z", waiting: false }), { text: "Sealed EXP-1, timestamped 2026-12-15 10:31 UTC", level: "info" });
  const offline = sealNotice("EXP-1", { waiting: true, error: "could not reach https://tsa.example/" });
  assert.equal(offline.level, "warn");
  assert.match(offline.text, /^Sealed EXP-1; not yet timestamped: could not reach https:\/\/tsa\.example\/\. Its token is asked for at the next commit\.$/);

  assert.deepEqual(stampingNotice({ stamped: [], waiting: [] }), { text: "No sealed entry is waiting for a timestamp", level: "info" });
  assert.deepEqual(stampingNotice({ stamped: [{ id: "EXP-1", path: "Lab/.logbook/timestamps/EXP-1.tsr", time: "2026-12-15T10:31:02Z" }], waiting: [] }), { text: "Timestamped EXP-1", level: "info" });
  const two = [1, 2].map((i) => ({ id: `EXP-${i}`, path: "", time: "" }));
  assert.deepEqual(stampingNotice({ stamped: two, waiting: ["EXP-3"], error: "offline" }), { text: "Timestamped 2 sealed entries; 1 sealed entry not yet timestamped: offline", level: "warn" });
  assert.deepEqual(stampingNotice({ stamped: [], waiting: ["EXP-3", "EXP-4"], error: "offline" }), { text: "2 sealed entries not yet timestamped: offline", level: "warn" });
  assert.equal(stampTime("2026-12-15T10:31:02+01:00"), "2026-12-15 10:31");
});

test("code blocks: a log and a matrix, from their options", () => {
  assert.deepEqual(blockOptions("# a comment\nid: VHH-1\n Depth : all\nnonsense\n"), { id: "VHH-1", depth: "all" });
  assert.deepEqual(logBlock(`id: ${VHH}\ndepth: 1\nkinds: binding_bli, qc_sec\ndrafts: yes\nlimit: 5`), { id: VHH, depth: "1", kinds: ["binding_bli", "qc_sec"], drafts: true, limit: 5 });
  assert.deepEqual(logBlock("id: [[Alpha]]"), { id: "Alpha", depth: undefined, kinds: [], drafts: false, limit: undefined });
  assert.ok("error" in logBlock("depth: 1"));
  assert.ok("error" in logBlock("id: X\ndepth: deep"));
  assert.ok("error" in logBlock("id: X\nlimit: none"));
  assert.deepEqual(matrixBlock("kinds: lot\nmeasures: KD, kon\nentries: binding_bli\ntag: #lead"), { entity_kinds: ["lot"], entry_kinds: ["binding_bli"], measures: ["KD", "kon"], tag: "lead", at: undefined });
  assert.deepEqual(matrixBlock(""), { entity_kinds: [], entry_kinds: [], measures: [], tag: undefined, at: undefined });
});

test("the matrix as a table: units in the head unless a cell's own differs", () => {
  const m: Matrix = {
    columns: [{ measure: "KD", unit: "nM" }, { measure: "titer", unit: "mg/L" }],
    rows: [
      { entity: { id: LOT, path: "Lab/lots/b1.md", kind: "lot@1", label: "B1" }, cells: [{ value: 4.2, unit: "nM", qualifier: "=", entry: "EXP-1", date: "2026-11-20T14:30:00Z" }, null] },
      { entity: { id: "LOT-2", path: "Lab/lots/b2.md", kind: "lot@1" }, cells: [{ value: 900, unit: "pM", qualifier: "<", entry: "EXP-3" }, { value: 12.5, unit: "mg/L", entry: "EXP-4" }] },
    ],
  };
  const t = matrixTable(m);
  assert.deepEqual(t.head, ["Entity", "KD (nM)", "titer (mg/L)"]);
  assert.deepEqual(
    t.rows.map((r) => [r.name, ...r.cells.map((c) => c.text)]),
    [
      ["B1", "4.2", ""],
      ["LOT-2", "< 900 pM", "12.5"],
    ],
  );
  assert.equal(t.rows[0].cells[0].entry, "EXP-1");
  assert.equal(t.rows[0].cells[0].date, "2026-11-20 14:30");
});

test("a large matrix draws a page of its rows, and says how to see the rest", () => {
  const rows = Array.from({ length: 1234 }, (_, i) => ({ entity: { id: `LOT-${i}`, path: `Lab/lots/${i}.md`, kind: "lot@1" }, cells: [{ value: i, unit: "nM", entry: "EXP-1" }] }));
  const m: Matrix = { columns: [{ measure: "KD", unit: "nM" }], rows };
  const t = matrixTable(m);
  assert.equal(t.rows.length, 500);
  assert.equal(t.total, 1234);
  assert.equal(matrixMore(t, true), "The first 500 of 1,234 entities. Narrow them by kind, entry, measure or tag; Copy CSV copies them all.");
  assert.match(matrixMore(t, false)!, /Logbook: open the matrix/);
  assert.equal(matrixMore(matrixTable(m, 2000), true), null);
});

test("blob links: their names, sizes, and what a link says", () => {
  const hex = "a".repeat(64);
  assert.equal(blobAddress(`sha256:${hex}`), `sha256:${hex}`);
  assert.equal(blobAddress("sha256:abc"), null);
  assert.equal(blobAddress(`https://example.com/${hex}`), null);
  assert.equal(sizeText(512), "512 B");
  assert.equal(sizeText(12_400), "12.4 kB");
  assert.equal(sizeText(3_100_000), "3.1 MB");
  assert.equal(blobSummary({ address: `sha256:${hex}`, exists: true, size: 120, name: "results table", text: "a,b\n" }), "120 B");
  assert.equal(blobSummary({ address: `sha256:${hex}`, exists: true, size: 2_000_000 }), "2.0 MB, not text");
  assert.match(blobSummary({ address: `sha256:${hex}`, exists: false }), /not in this logbook's blob store/);
});

test("CSV rows, quoted as RFC 4180 writes them", () => {
  assert.deepEqual(csvRows('subject,measure,value\nLOT-1,KD,3.1\r\n"a, b","say ""hi""",\n'), [
    ["subject", "measure", "value"],
    ["LOT-1", "KD", "3.1"],
    ["a, b", 'say "hi"', ""],
  ]);
  assert.deepEqual(csvRows("x,y"), [["x", "y"]]);
  // An entry's result table is a table, whatever its file was called; other text is not.
  assert.equal(isTable({ address: "sha256:a", exists: true, name: "results table", text: "a,b\n" }), true);
  assert.equal(isTable({ address: "sha256:a", exists: true, name: "plate.CSV", text: "a,b\n" }), true);
  assert.equal(isTable({ address: "sha256:a", exists: true, name: "notes.txt", text: "a,b\n" }), false);
  assert.equal(isTable({ address: "sha256:a", exists: true, name: "results table" }), false);
  assert.deepEqual(csvRows(""), []);
});

test("new records: an identity to fill in, entry kinds for an entity, and its subjects", () => {
  const lot: KindInfo = { kind: "lot@1", type: "entity", identity: { required: ["batch"], properties: { batch: {}, site: {} } } };
  assert.equal(identitySkeleton(lot), "{batch: }");
  assert.equal(identitySkeleton({ kind: "x@1", type: "entity", identity: { properties: { a: {}, b: {} } } }), "{a: , b: }");
  const bli: KindInfo = { kind: "binding_bli@1", type: "entry", subjects: { kinds: ["lot", "vhh"], roles: ["sample", "reference"] } };
  const note: KindInfo = { kind: "note@1", type: "entry", subjects: { min: 0 } };
  const ml: KindInfo = { kind: "training_run@1", type: "entry", subjects: { kinds: ["dataset"] } };
  assert.deepEqual(entryKindsFor([lot, bli, note, ml], "lot@1").map((k) => k.kind), ["binding_bli@1", "note@1"]);
  assert.deepEqual(entryKindsFor([lot, bli, note, ml], null).map((k) => k.kind), ["binding_bli@1", "note@1", "training_run@1"]);
  assert.equal(subjectsField([LOT], bli), `subjects=[{ref: ${LOT}, role: sample}]`);
  assert.equal(subjectsField([LOT, VHH], note), `subjects=[{ref: ${LOT}}, {ref: ${VHH}}]`);
  assert.equal(subjectsField([], bli), null);
});

test("the logbook a note is in, and kinds as a picker names them", () => {
  const books = [{ dir: "Lab" }, { dir: "Lab/Team" }, { dir: "Bench" }];
  assert.equal(bookOf(books, "Lab/Team/vhh/a.md")?.dir, "Lab/Team");
  assert.equal(bookOf(books, "Lab/vhh/a.md")?.dir, "Lab");
  assert.equal(bookOf(books, "Laboratory/a.md"), null);
  assert.equal(bookOf(books, null), null);
  assert.equal(bookOf([{ dir: "" }], "any/note.md")?.dir, "");
  assert.equal(kindLabel({ kind: "vhh@1", title: "VHH" }), "VHH (vhh@1)");
  assert.equal(kindLabel({ kind: "note@1" }), "note@1");
});

test("an identity as one line of YAML to edit, reading back as the same values", () => {
  assert.equal(flowYaml({ chains: [{ name: "H", sequence: "QVQLVESGG" }] }), "{chains: [{name: H, sequence: QVQLVESGG}]}");
  // Strings YAML would read as something else are quoted; numbers and booleans are not.
  assert.equal(flowYaml({ batch: "12", ok: "yes", n: 3, f: false, note: "a: b", s: " x" }), '{batch: "12", ok: "yes", n: 3, f: false, note: "a: b", s: " x"}');
  assert.equal(flowYaml({ label: "clone K" }), "{label: clone K}");
  assert.equal(flowYaml({}), "{}");
  assert.equal(flowYaml(null), "");
});

