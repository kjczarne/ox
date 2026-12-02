import { test } from "node:test";
import assert from "node:assert/strict";
import { changeRow, describe, pollDelay, sides, splitConflicts, type GitStatus } from "../../src/plugins/git/model.ts";

const clean: GitStatus = {
  enabled: true,
  running: null,
  last: null,
  pending_push: false,
  problem: null,
  backend: "git",
  top: "/home/x/vault",
  prefix: "",
  syncthing: false,
  branch: "main",
  upstream: "origin/main",
  ahead: 0,
  behind: 0,
  changes: [],
  conflicts: [],
  operation: null,
  has_remote: true,
};
const text = (s: Partial<GitStatus>) => describe({ ...clean, ...s }).text;

test("git: the status item says where the branch is", () => {
  assert.deepEqual(describe(clean), { text: "Git: main ✓", title: "Branch main, following origin/main\nClick for the changed files", level: "ok" });
  assert.equal(text({ changes: [{ path: "a.md", kind: "modified" }, { path: "b.md", kind: "untracked" }] }), "Git: main · 2 changed");
  assert.equal(text({ ahead: 2, behind: 1 }), "Git: main · ↑2 ↓1");
  assert.equal(text({ upstream: null }), "Git: main · not pushed yet");
  assert.equal(text({ has_remote: false, upstream: null }), "Git: main · no remote");
  assert.equal(text({ branch: null }), "Git: detached");
  const c = describe({ ...clean, conflicts: ["a.md"], operation: "rebase", pending_push: true, ahead: 1, behind: 0 });
  assert.equal(c.text, "Git: main · 1 conflict", "no counts mid-pull");
  assert.equal(c.level, "error");
  assert.match(c.title, /A pull \(rebase\) is under way: 1 file in conflict/);
  assert.match(c.title, /pushes once the conflicts are resolved\nClick to resolve the conflicts$/);
  assert.match(describe({ ...clean, prefix: "notes/", top: "/r" }).title, /The repository is \/r; the vault is notes in it/);
  assert.match(describe({ ...clean, backend: "library" }).title, /libgit2/);
});

test("git: problems, work under way, failures and Syncthing", () => {
  const p = describe({ ...clean, problem: { code: "no_repo", message: "The vault is not in a Git repository." } });
  assert.deepEqual([p.text, p.level], ["Git: no repository", "warn"]);
  assert.match(p.title, /^The vault is not in a Git repository\.\nClick for the plugin's options$/);
  assert.equal(describe({ ...clean, problem: { code: "not_installed", message: "m" } }).level, "error");
  assert.deepEqual([describe(clean, null, "sync").text, describe(clean, null, "sync").level], ["Git: syncing…", "busy"]);
  assert.equal(describe({ ...clean, running: "push" }).text, "Git: pushing…");
  assert.equal(describe(null).text, "Git: …");
  assert.equal(describe(null, "Lost the connection").text, "Git: ?");
  const f = describe({ ...clean, last: { at: 0, action: "push", ok: false, message: "Could not reach the remote" } });
  assert.equal(f.level, "warn");
  assert.match(f.title, /The last push failed: Could not reach the remote/);
  const st = describe({ ...clean, syncthing: true });
  assert.equal(st.level, "warn");
  assert.match(st.title, /Syncthing syncs this vault too, \.git and all/);
  assert.equal(pollDelay({ ...clean, running: "sync" }), 1500);
  assert.equal(pollDelay(clean), 10000);
});

test("git: conflict markers split into the two versions", () => {
  const file = "# Note\n\n<<<<<<< HEAD\nfirst line, theirs\n=======\nfirst line, ours\n>>>>>>> 1a2b3c4 (ours)\n\nkept\n<<<<<<< HEAD\nA\n||||||| parent of 1a2b3c4\nbase\n=======\nB\n>>>>>>> 1a2b3c4 (ours)\nend\n";
  const s = splitConflicts(file);
  assert.equal(s.count, 2);
  assert.equal(s.first, "# Note\n\nfirst line, theirs\n\nkept\nA\nend\n");
  assert.equal(s.second, "# Note\n\nfirst line, ours\n\nkept\nB\nend\n");
  // In a rebase (a pull) the first side is the remote's; in a merge, yours.
  assert.deepEqual(sides(file, "rebase"), { mine: s.second, theirs: s.first, count: 2 });
  assert.deepEqual(sides(file, "merge"), { mine: s.first, theirs: s.second, count: 2 });
  // CRLF files, a line that only looks like a marker, and an unfinished block.
  assert.equal(splitConflicts("a\r\n<<<<<<< HEAD\r\nx\r\n=======\r\ny\r\n>>>>>>> z\r\n").second, "a\r\ny\r\n");
  assert.equal(splitConflicts("a\n======= not a marker\n<<<<<<<< eight\n").count, 0);
  assert.deepEqual(splitConflicts("<<<<<<< HEAD\nx\n"), { first: "<<<<<<< HEAD\nx\n", second: "<<<<<<< HEAD\nx\n", count: 0 });
});

test("git: changed files as rows", () => {
  assert.deepEqual(changeRow({ path: "Projects/Plan.md", kind: "modified" }), { label: "Plan", detail: "Projects", hint: "changed" });
  assert.deepEqual(changeRow({ path: "New.md", kind: "untracked" }), { label: "New", detail: "", hint: "new" });
  assert.deepEqual(changeRow({ path: "B/Two.md", kind: "renamed", from: "A/One.md" }), { label: "Two", detail: "B · was A/One.md", hint: "renamed" });
});
