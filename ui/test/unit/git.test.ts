import { test } from "node:test";
import assert from "node:assert/strict";
import { ago, changeLetter, changeRow, describe, describeAll, gateRows, pollDelay, repoFor, sides, splitConflicts, syncAllSummary, type GitStatus } from "../../src/plugins/git/model.ts";

const clean: GitStatus = {
  folder: "",
  name: "vault",
  listed: false,
  auto: { every: 0, on_start: false, when_hidden: false },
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
  assert.deepEqual(describe(clean), { text: "Git: main ✓", title: "Branch main, following origin/main", level: "ok" });
  assert.equal(text({ changes: [{ path: "a.md", kind: "modified" }, { path: "b.md", kind: "untracked" }] }), "Git: main · 2 changed");
  assert.equal(text({ ahead: 2, behind: 1 }), "Git: main · ↑2 ↓1");
  assert.equal(text({ upstream: null }), "Git: main · not pushed yet");
  assert.equal(text({ has_remote: false, upstream: null }), "Git: main · no remote");
  assert.equal(text({ branch: null }), "Git: detached");
  const c = describe({ ...clean, conflicts: ["a.md"], operation: "rebase", pending_push: true, ahead: 1, behind: 0 });
  assert.equal(c.text, "Git: main · 1 conflict", "no counts mid-pull");
  assert.equal(c.level, "error");
  assert.match(c.title, /A pull \(rebase\) is under way: 1 file in conflict/);
  assert.match(c.title, /pushes once the conflicts are resolved$/);
  assert.match(describe({ ...clean, prefix: "notes/", top: "/r" }).title, /The repository is \/r; the vault is notes in it/);
  assert.match(describe({ ...clean, folder: "Daily", prefix: "Daily/", top: "/r" }).title, /The repository is \/r; this folder is Daily in it/);
  assert.match(describe({ ...clean, backend: "library" }).title, /libgit2/);
});

test("git: problems, work under way, failures and Syncthing", () => {
  const p = describe({ ...clean, problem: { code: "no_repo", message: "The vault is not in a Git repository." } });
  assert.deepEqual([p.text, p.level], ["Git: no repository", "warn"]);
  assert.equal(p.title, "The vault is not in a Git repository.");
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
  const all = (...repos: GitStatus[]) => ({ enabled: true, repos });
  assert.equal(pollDelay(all({ ...clean, running: "sync" })), 1500);
  assert.equal(pollDelay(all(clean)), 10000);
  assert.equal(pollDelay(all()), 30000);
  assert.equal(pollDelay(null), 5000);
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

const team: GitStatus = { ...clean, folder: "Group/Shared", name: "Team", listed: true, top: "/v/Group/Shared" };
const all = (...repos: GitStatus[]) => ({ enabled: true, repos });

test("git: several repositories summed up in the status item", () => {
  const one = describeAll(all(clean));
  assert.equal(one.text, "Git: main ✓");
  assert.match(one.title, /\nClick for the Git panel$/);
  assert.deepEqual(describeAll(all()), { text: "Git: no repositories", title: "The Git plugin syncs no repository in this vault.\nClick for the Git panel, to add one", level: "ok" });
  assert.equal(describeAll(all(clean, team)).text, "Git: 2 repos ✓");
  const busy = describeAll(all(clean, team), null, { "Group/Shared": "sync" });
  assert.deepEqual([busy.text, busy.level], ["Git: syncing… (Team)", "busy"]);
  const mixed = describeAll(
    all(
      { ...clean, changes: [{ path: "a.md", kind: "modified" }], ahead: 1 },
      { ...team, conflicts: ["Group/Shared/x.md"], operation: "rebase", behind: 4 },
      { ...team, folder: "Gone", name: "Gone", problem: { code: "no_folder", message: "Gone is not a folder of the vault" } },
    ),
  );
  assert.equal(mixed.text, "Git: 3 repos · 1 conflict · 1 problem · 1 changed · ↑1", "no counts from a repository mid-pull");
  assert.equal(mixed.level, "error");
  assert.equal(mixed.title, "vault: main · 1 changed · ↑1\nTeam: main · 1 conflict\nGone: error\nClick for the Git panel");
  assert.equal(describeAll(null, "Lost the connection").text, "Git: ?");
});

test("git: which repository holds a note", () => {
  const list = [clean, team, { ...team, folder: "Vault", name: "Vault" }];
  assert.equal(repoFor("Group/Shared/Plan.md", list)?.name, "Team", "the longest folder");
  assert.equal(repoFor("Vault/Other.md", list)?.folder, "Vault");
  assert.equal(repoFor("Vaultstorm/a.md", list)?.folder, "", "a folder name is not a prefix");
  assert.equal(repoFor("Daily/a.md", [team]), null);
  assert.equal(repoFor(null, list), null);
});

test("git: letters, times and the sum of a sync", () => {
  assert.deepEqual(["modified", "untracked", "added", "deleted", "renamed", "odd"].map(changeLetter), ["M", "?", "A", "D", "R", "M"]);
  const now = Date.UTC(2026, 11, 7, 12, 0, 0);
  const s = now / 1000;
  assert.equal(ago(s - 20, now), "just now");
  assert.equal(ago(s - 5 * 60, now), "5 min ago");
  assert.equal(ago(s - 3 * 3600, now), "3 h ago");
  assert.equal(ago(s - 30 * 3600, now), "yesterday");
  assert.equal(ago(s - 4 * 86400, now), "4 days ago");
  assert.match(ago(s - 40 * 86400, now), /^2026-10-2[78]$/);
  assert.deepEqual(syncAllSummary([]), { text: "no repository to sync", ok: true });
  assert.deepEqual(syncAllSummary([{ name: "a", ok: true, summary: "Up to date" }, { name: "b", ok: true, summary: "Nothing to commit" }]), { text: "Up to date", ok: true });
  assert.deepEqual(
    syncAllSummary([
      { name: "a", ok: true, summary: "Up to date" },
      { name: "b", ok: true, summary: "Committed 2 files, pushed 1 commit" },
      { name: "c", ok: false, summary: "Could not reach the remote" },
    ]),
    { text: "b: Committed 2 files, pushed 1 commit; c: Could not reach the remote", ok: false },
  );
});

test("git: the Logbook's gate's problems, as the panel lists them (OX-163)", () => {
  const rows = gateRows([
    { rule: "LB109", name: "not-canonical", severity: "warning", path: "Lab/vhh/a.md", message: "not in canonical form" },
    { rule: "LB402", name: "sealed-changed", severity: "error", path: "Lab/entries/x.md", line: 4, message: "in commit 0123456789: EXP-1 is sealed" },
    { rule: "LB409", name: "sealed-deleted", severity: "error", path: "Lab/entries/a.md", message: "EXP-2 is sealed: never deleted" },
  ]);
  assert.deepEqual(
    rows.map((r) => [r.rule, r.place, r.error]),
    [
      ["LB409", "Lab/entries/a.md", true],
      ["LB402", "Lab/entries/x.md:5", true],
      ["LB109", "Lab/vhh/a.md", false],
    ],
  );
  assert.equal(rows[1].line, 4, "zero-based, to open the file at it");
  assert.equal(rows[1].title, "Lab/entries/x.md:5: error LB402 sealed-changed: in commit 0123456789: EXP-1 is sealed");
  assert.deepEqual(gateRows(undefined), []);
});
