import assert from "node:assert/strict";
import { test } from "node:test";
import { addressKind, joinPath, pluginSettings, progressText, repoName, withoutCommands } from "../../src/setup.ts";

test("how an address is reached", () => {
  for (const u of ["git@example.org:me/notes.git", "example.org:notes", "ssh://git@example.org:2222/n", " git@h:n "]) assert.equal(addressKind(u), "ssh", u);
  for (const u of ["https://example.org/me/notes.git", "HTTP://example.org/n"]) assert.equal(addressKind(u), "https", u);
  for (const u of ["", "notes", "/srv/notes.git", "file:///srv/n", "ext::sh -c id", "git@example.org", "git@example.org:"]) assert.equal(addressKind(u), "other", u);
});

test("the new folder's name", () => {
  assert.equal(repoName("git@example.org:me/notes.git"), "notes");
  assert.equal(repoName("git@example.org:notes"), "notes");
  assert.equal(repoName("https://example.org/me/my.notes/"), "my.notes");
  assert.equal(repoName("https://example.org"), "");
  assert.equal(repoName(""), "");
  assert.equal(joinPath("/storage/Documents/", "notes"), "/storage/Documents/notes");
});

test("a clone's progress", () => {
  assert.equal(progressText(null), "Connecting…");
  assert.equal(progressText({ phase: "connect", done: 0, total: 0, bytes: 0 }), "Connecting…");
  assert.equal(progressText({ phase: "receive", done: 1, total: 3, bytes: 2_500_000 }), "Receiving: 33% (2.5 MB)");
  assert.equal(progressText({ phase: "receive", done: 1, total: 2, bytes: 0 }), "Receiving: 50%");
  assert.equal(progressText({ phase: "files", done: 5, total: 5, bytes: 0 }), "Writing the files: 100%");
});

test("what is saved once the vault is open", () => {
  assert.deepEqual(pluginSettings("git", { token: " t ", username: "" }, false), { "plugins.git.enabled": true, "plugins.git.token": "t" });
  assert.deepEqual(pluginSettings("git", {}, true), {});
  assert.equal(withoutCommands("add the public key at the Git host (git:ssh shows it)"), "add the public key at the Git host");
  assert.equal(withoutCommands("copy its API key (Actions → Settings) into the Syncthing plugin's options."), "copy its API key (Actions → Settings).");
});
