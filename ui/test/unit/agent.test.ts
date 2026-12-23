import assert from "node:assert/strict";
import { test } from "node:test";
import {
  agentName,
  applyEvent,
  diffView,
  emptyText,
  historyRow,
  noteLabel,
  notePickRows,
  notesOnly,
  sendsContext,
  withNote,
  withoutNote,
  linkify,
  modelChoices,
  permissionKeys,
  statusText,
  step,
  toolLabel,
  usableAgents,
  usageText,
  when,
  type AgentInfo,
  type Conv,
  type ConvState,
} from "../../src/plugins/agent/model.ts";

const state = (over: Partial<ConvState> = {}): ConvState => ({
  id: "c1",
  agent: "ollama",
  title: "T",
  model: "qwen3",
  running: false,
  status: null,
  permission: null,
  options: [],
  usage: null,
  readonly: "",
  ...over,
});

test("events are applied one by one; a missed one means fetching the conversation again", () => {
  assert.equal(step(0, 1), "next");
  assert.equal(step(4, 5), "next");
  assert.equal(step(4, 4), "stale", "already seen (it came before the conversation was fetched)");
  assert.equal(step(4, 2), "stale");
  assert.equal(step(4, 6), "gap");
  const c: Conv = { state: null, items: [], seq: 0 };
  applyEvent(c, 1, { kind: "item", index: 0, item: { kind: "user", text: "Hi" } });
  applyEvent(c, 2, { kind: "item", index: 1, item: { kind: "assistant", text: "" } });
  applyEvent(c, 3, { kind: "thinking", index: 1, text: "Hmm" });
  applyEvent(c, 4, { kind: "delta", index: 1, text: "Hel" });
  applyEvent(c, 5, { kind: "delta", index: 1, text: "lo." });
  applyEvent(c, 6, { kind: "state", state: state({ running: true }) });
  applyEvent(c, 7, { kind: "item", index: 2, item: { kind: "tool", id: "t", name: "search", status: "in_progress" } });
  applyEvent(c, 8, { kind: "item", index: 2, item: { kind: "tool", id: "t", name: "search", status: "completed", result: "2 notes" } });
  assert.equal(c.seq, 8);
  assert.deepEqual(c.items[1], { kind: "assistant", text: "Hello.", thinking: "Hmm" });
  assert.equal(c.items.length, 3, "an item sent again replaces it");
  assert.equal(c.items[2].status, "completed");
  assert.equal(c.state?.running, true);
  // An item past the end (a gap) is not put in a hole.
  applyEvent(c, 9, { kind: "item", index: 7, item: { kind: "notice" } });
  assert.equal(c.items.length, 3);
});

test("the status says what the turn is doing and for how long", () => {
  const t0 = 1_000_000;
  assert.equal(statusText(null, "Ollama", t0), "");
  assert.equal(statusText({ phase: "waiting", since: t0 }, "Ollama", t0 + 500), "Waiting for Ollama (loading the model?)");
  assert.equal(statusText({ phase: "waiting", since: t0 }, "Hermes", t0 + 12_000), "Waiting for Hermes · 12 s");
  assert.equal(statusText({ phase: "thinking", since: t0 }, "Ollama", t0 + 34_000), "Thinking · 34 s");
  assert.equal(statusText({ phase: "tool", tool: "search", since: t0 }, "Ollama", t0 + 3_000), "Running search · 3 s");
  assert.equal(statusText({ phase: "starting", since: t0 }, "Claude Code", t0 + 95_000), "Starting Claude Code · 1 min 35 s");
  assert.equal(statusText({ phase: "approval", since: t0 }, "Ollama", t0 + 9_000), "Waiting for your approval");
});

test("context use", () => {
  assert.equal(usageText(null), "");
  assert.equal(usageText({ used: 0 }), "");
  assert.equal(usageText({ used: 9830, size: 16384 }), "60% of context");
  assert.equal(usageText({ used: 20000, size: 16384 }), "100% of context");
  assert.equal(usageText({ used: 12345 }), "12.3k tokens");
  assert.equal(usageText({ used: 900 }), "900 tokens");
});

test("Enter allows once and Escape refuses, whatever the agent calls them", () => {
  const opts = [
    { id: "no", name: "Reject", kind: "reject_once" },
    { id: "always", name: "Always", kind: "allow_always" },
    { id: "yes", name: "Allow", kind: "allow_once" },
  ];
  assert.deepEqual(
    Object.fromEntries(Object.entries(permissionKeys(opts)).map(([k, v]) => [k, v?.id])),
    { allow: "yes", reject: "no" },
  );
  const k = permissionKeys([{ id: "a", name: "A", kind: "allow_always" }, { id: "r", name: "R", kind: "reject_always" }]);
  assert.equal(k.allow?.id, "a");
  assert.equal(k.reject?.id, "r");
  assert.deepEqual(permissionKeys([]), { allow: null, reject: null });
});

test("changes are shown as diffs with a little context", () => {
  assert.deepEqual(diffView(null, "a\nb\n"), [
    { op: "+", text: "a" },
    { op: "+", text: "b" },
  ]);
  assert.deepEqual(diffView("same\n", "same\n"), []);
  const old = Array.from({ length: 20 }, (_, i) => `line ${i + 1}`).join("\n") + "\n";
  const next = old.replace("line 10\n", "line ten\n");
  const d = diffView(old, next);
  assert.deepEqual(d[0], { op: "…", text: "6 lines" });
  assert.deepEqual(
    d.filter((l) => l.op === "-" || l.op === "+"),
    [
      { op: "-", text: "line 10" },
      { op: "+", text: "line ten" },
    ],
  );
  assert.deepEqual(d[d.length - 1], { op: "…", text: "7 lines" });
  assert.equal(d.filter((l) => l.op === " ").length, 6, "three lines either side");
});

test("tool calls are labelled by what they were for", () => {
  assert.equal(toolLabel({ kind: "tool", name: "read_note", args: { path: "Projects/Alpha.md" } }), "read_note · Projects/Alpha.md");
  assert.equal(toolLabel({ kind: "tool", name: "search", args: { query: "launch" } }), "search · launch");
  // A harness's title often names the file already.
  assert.equal(toolLabel({ kind: "tool", name: "Read Alpha.md", args: { file_path: "Alpha.md" } }), "Read Alpha.md");
  assert.equal(toolLabel({ kind: "tool" }), "tool");
});

test("wikilinks in answers become links the panel follows", () => {
  assert.equal(linkify("See [[Grant Proposal]]."), "See [Grant Proposal](ox-note:Grant%20Proposal).");
  assert.equal(linkify("[[A#Part|the part]]"), "[the part](ox-note:A%23Part)");
});

const agents: AgentInfo[] = [
  { id: "ollama", name: "Ollama", kind: "builtin", found: true, command: "", hint: "" },
  { id: "hermes", name: "Hermes", kind: "preset", found: true, command: "hermes acp", hint: "" },
  { id: "claude-code", name: "Claude Code", kind: "preset", found: false, command: "", hint: "Install it" },
];

test("the history lists title, agent, model and when", () => {
  const now = new Date(2026, 11, 15, 18, 0).getTime();
  const today = new Date(2026, 11, 15, 9, 5).getTime();
  const earlier = new Date(2026, 10, 2, 14, 30).getTime();
  const lastYear = new Date(2025, 4, 1).getTime();
  assert.equal(when(today, now), "09:05");
  assert.equal(when(earlier, now), "2 Nov 14:30");
  assert.equal(when(lastYear, now), "1 May 2025");
  assert.deepEqual(historyRow({ id: "x", agent: "hermes", model: "", title: "Plan the launch", created: today, updated: today, running: false }, agents, now), {
    label: "Plan the launch",
    detail: "Hermes · 09:05",
  });
  assert.deepEqual(historyRow({ id: "y", agent: "ollama", model: "qwen3", title: "", created: earlier, updated: earlier, running: true }, agents, now), {
    label: "Conversation",
    detail: "answering · Ollama · qwen3 · 2 Nov 14:30",
  });
  assert.equal(agentName("gone", agents), "gone");
});

test("the model menu offers Ollama's models, or the harness's", () => {
  assert.deepEqual(modelChoices(null, ["a", "b"], "b"), [
    { value: "a", name: "a" },
    { value: "b", name: "b" },
  ]);
  assert.deepEqual(modelChoices(state({ model: "gone:1b" }), ["a"], ""), [
    { value: "gone:1b", name: "gone:1b" },
    { value: "a", name: "a" },
  ]);
  const h = state({
    agent: "hermes",
    model: "m1",
    options: [{ id: "model", name: "Model", category: "model", current: "m1", options: [{ value: "m1", name: "One" }] }],
  });
  assert.deepEqual(modelChoices(h, ["ollama-model"], ""), [{ value: "m1", name: "One" }]);
  assert.deepEqual(modelChoices(state({ agent: "hermes" }), ["x"], ""), []);
});

test("only agents found here are offered, the preferred first", () => {
  assert.deepEqual(
    usableAgents(agents, "hermes").map((a) => a.id),
    ["hermes", "ollama"],
  );
  assert.deepEqual(
    usableAgents(agents, "claude-code").map((a) => a.id),
    ["ollama", "hermes"],
  );
});

test("a notes-only conversation: its notes, what goes along, and what it says it sees", () => {
  const only = state({ access: "notes", notes: ["Projects/Alpha.md", "Beta.md"] });
  assert.equal(notesOnly(only), true);
  assert.equal(notesOnly(state()), false);
  assert.equal(notesOnly(null), false);
  assert.equal(noteLabel("Projects/Alpha.md"), "Alpha");
  assert.equal(noteLabel("Page.html"), "Page.html");
  assert.deepEqual(withNote(["a.md"], "b.md"), ["a.md", "b.md"]);
  assert.deepEqual(withNote(["a.md"], "a.md"), ["a.md"]);
  assert.deepEqual(withoutNote(["a.md", "b.md"], "a.md"), ["b.md"]);
  // The open note goes along only when it is one of the notes.
  assert.equal(sendsContext(only, "Beta.md"), true);
  assert.equal(sendsContext(only, "Gamma.md"), false);
  assert.equal(sendsContext(state(), "Gamma.md"), true);
  assert.equal(sendsContext(state(), null), false);
  const harness = emptyText(only, "Claude Code", false, true);
  assert.match(harness, /^Claude Code sees the notes below, and nothing else of the vault/);
  assert.match(harness, /sandbox that hides the vault/);
  assert.doesNotMatch(emptyText(only, "Ollama", true, true), /sandbox/);
  assert.match(emptyText(only, "Ollama", true, false), /reads them with Ox's tools\./);
  assert.match(emptyText(state({ access: "notes", notes: [] }), "Ollama", true, true), /no notes yet/);
  assert.match(emptyText(state(), "Ollama", true, true), /^Ask about your notes/);
});

test("the notes picker starts with the chosen notes, then finds others", () => {
  assert.deepEqual(notePickRows([], ["a.md", "b.md"], ""), [
    { kind: "note", path: "a.md", chosen: false },
    { kind: "note", path: "b.md", chosen: false },
  ]);
  assert.deepEqual(notePickRows(["b.md"], ["a.md", "b.md", "a.md"], ""), [
    { kind: "start", count: 1 },
    { kind: "note", path: "b.md", chosen: true },
    { kind: "note", path: "a.md", chosen: false },
  ]);
  // While searching, no Start row, and the notes in the order found.
  assert.deepEqual(notePickRows(["b.md"], ["a.md", "b.md"], "x"), [
    { kind: "note", path: "a.md", chosen: false },
    { kind: "note", path: "b.md", chosen: true },
  ]);
});

test("a notes-only conversation is marked in the history", () => {
  const agents: AgentInfo[] = [{ id: "ollama", name: "Ollama", kind: "builtin", found: true, command: "", hint: "" }];
  const now = new Date(2026, 11, 23, 12, 0).getTime();
  assert.equal(
    historyRow({ id: "x", agent: "ollama", model: "", title: "T", created: now, updated: now, running: false, access: "notes", notes: ["a.md"] }, agents, now).detail,
    "Ollama · only 1 note · 12:00",
  );
});
