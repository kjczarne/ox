import { test } from "node:test";
import assert from "node:assert/strict";
import { conflictRow, describe, formatBytes, pollDelay, type SyncStatus } from "../../src/plugins/syncthing/model.ts";

const ok: SyncStatus = {
  enabled: true,
  scan_after_save: true,
  conflicts: 0,
  last_scan: null,
  address: "http://127.0.0.1:8384",
  config_file: null,
  problem: null,
  folder: { id: "vault", label: "Notes", path: "/home/x/vault", sub: "", paused: false, devices: ["PHONE", "LAPTOP"] },
  state: "idle",
  error: "",
  need_items: 0,
  need_bytes: 0,
  pull_errors: 0,
  devices: { total: 2, connected: 1, paused: 0 },
  remote: { completion: 100, need_bytes: 0, need_items: 0 },
};
const text = (s: Partial<SyncStatus>) => describe({ ...ok, ...s }).text;

test("syncthing: the status item says how the vault's folder is doing", () => {
  assert.deepEqual(describe(ok), {
    text: "Syncthing: up to date",
    title: "Folder “Notes” (vault)\nShared with 2 devices: 1 online\nClick to open Syncthing",
    level: "ok",
  });
  assert.equal(text({ state: "syncing", need_items: 3, need_bytes: 5 * 1024 * 1024 }), "Syncthing: syncing, 3 left (5.0 MB)");
  assert.equal(describe({ ...ok, state: "sync-preparing", need_items: 0 }).level, "busy");
  assert.equal(text({ state: "scanning" }), "Syncthing: scanning");
  assert.equal(text({ state: "scan-waiting" }), "Syncthing: scanning");
  assert.equal(text({ folder: { ...ok.folder!, paused: true } }), "Syncthing: paused");
  assert.equal(text({ devices: { total: 2, connected: 0, paused: 0 } }), "Syncthing: no devices online");
  assert.equal(describe({ ...ok, devices: { total: 2, connected: 0, paused: 0 } }).level, "ok", "being offline is not an alarm");
  assert.equal(text({ devices: { total: 0, connected: 0, paused: 0 } }), "Syncthing: not shared with a device");
  const err = describe({ ...ok, state: "error", error: "folder marker missing" });
  assert.equal(err.text, "Syncthing: error");
  assert.equal(err.level, "error");
  assert.match(err.title, /folder marker missing/);
  // A vault inside a bigger folder says where.
  assert.match(describe({ ...ok, folder: { ...ok.folder!, sub: "Notes/vault/" } }).title, /the vault at Notes\/vault in it/);
  // The others still catching up shows in the tooltip only.
  assert.match(describe({ ...ok, remote: { completion: 95.5, need_bytes: 10, need_items: 2 } }).title, /The other devices have 95% of it \(2 items to go\)/);
});

test("syncthing: problems reaching it are said plainly", () => {
  const p = (code: string) => describe({ ...ok, folder: null, problem: { code, message: `the ${code} message` } });
  assert.deepEqual(
    ["not_configured", "unreachable", "unauthorized", "no_folder", "bad_address", "http"].map((c) => [p(c).text, p(c).level]),
    [
      ["Syncthing: not set up", "warn"],
      ["Syncthing: not running", "error"],
      ["Syncthing: wrong API key", "error"],
      ["Syncthing: vault not shared", "warn"],
      ["Syncthing: bad address", "error"],
      ["Syncthing: error", "error"],
    ],
  );
  assert.match(p("unreachable").title, /^the unreachable message\nClick for the plugin's options$/);
  assert.equal(describe(null).text, "Syncthing: …");
  assert.deepEqual([describe(null, "Lost the connection").text, describe(null, "x").level], ["Syncthing: ?", "warn"]);
});

test("syncthing: conflicts, failed files and failed scans ask for attention", () => {
  const c = describe({ ...ok, conflicts: 2 });
  assert.equal(c.text, "Syncthing: up to date · 2 conflicts");
  assert.equal(c.level, "warn");
  assert.match(c.title, /2 conflict copies to resolve \(syncthing:conflicts\)\nClick to resolve the conflicts$/);
  assert.equal(text({ conflicts: 1, problem: { code: "unreachable", message: "m" }, folder: null }), "Syncthing: not running · 1 conflict");
  assert.equal(describe({ ...ok, conflicts: 1, problem: { code: "unreachable", message: "m" }, folder: null }).level, "error", "the worse of the two");
  const git = describe({ ...ok, git: true });
  assert.equal(git.text, "Syncthing: up to date");
  assert.equal(git.level, "warn");
  assert.match(git.title, /Syncthing copies its \.git folder too/);
  const pulls = describe({ ...ok, pull_errors: 3 });
  assert.equal(pulls.text, "Syncthing: up to date · 3 not synced");
  assert.equal(pulls.level, "warn");
  const scan = describe({ ...ok, last_scan: { at: 0, paths: 1, ok: false, error: "Syncthing answered 500" } });
  assert.equal(scan.level, "warn");
  assert.match(scan.title, /The last scan after a save failed: Syncthing answered 500/);
  assert.match(describe({ ...ok, last_scan: { at: Date.now(), paths: 1, ok: true, error: null } }).title, /Last scan after a save: /);
});

test("syncthing: asks again sooner while it syncs", () => {
  assert.equal(pollDelay({ ...ok, state: "syncing", need_items: 1 }), 2000);
  assert.equal(pollDelay(ok), 8000);
  assert.equal(pollDelay({ ...ok, folder: null, problem: { code: "not_configured", message: "" } }), 30000);
});

test("syncthing: conflict copies as rows, and sizes", () => {
  assert.deepEqual(
    conflictRow({ path: "Notes/Shared.sync-conflict-20261202-102644-EHZ6OV2.md", original: "Notes/Shared.md", when: "2026-12-02 10:26:44", device: "EHZ6OV2", original_exists: true, size: 40 }),
    { label: "Shared", detail: "Notes · copy from 2026-12-02 10:26:44", hint: "" },
  );
  assert.deepEqual(
    conflictRow({ path: "Gone.sync-conflict-20261202-102644-EHZ6OV2.md", original: "Gone.md", when: "2026-12-02 10:26:44", device: "EHZ6OV2", original_exists: false, size: 4 }),
    { label: "Gone", detail: "copy from 2026-12-02 10:26:44", hint: "note gone" },
  );
  assert.deepEqual([formatBytes(512), formatBytes(1536), formatBytes(20 * 1024 * 1024), formatBytes(3 * 1024 ** 3)], ["512 B", "1.5 KB", "20 MB", "3.0 GB"]);
});
