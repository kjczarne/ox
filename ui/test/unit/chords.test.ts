import assert from "node:assert/strict";
import { test } from "node:test";
import { eventChord, isReplayedKey, markReplayedKey, normBinding, normChord, resolveBindings, unnamedKey } from "../../src/chords.ts";

test("normalises chords for Linux and macOS", () => {
  assert.equal(normChord("mod+shift+o"), "Ctrl+Shift+O");
  assert.equal(normChord("Mod+Shift+O", true), "Shift+Meta+O");
  assert.equal(normChord("Alt+Ctrl+Mod+D"), "Ctrl+Alt+D");
  assert.equal(normChord("ctrl+left"), "Ctrl+ArrowLeft");
  assert.equal(normChord("F1"), "F1");
  assert.equal(normChord("Ctrl++"), "Ctrl++");
  assert.equal(normBinding("Mod+K  Mod+S"), "Ctrl+K Ctrl+S");
});

test("event chords use the physical key", () => {
  const ev = (key: string, code: string, mods: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}) => ({
    key, code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods,
  });
  assert.equal(eventChord(ev(":", "Semicolon", { ctrlKey: true, shiftKey: true })), "Ctrl+Shift+;");
  assert.equal(eventChord(ev("ß", "KeyS", { altKey: true })), "Alt+S");
  assert.equal(eventChord(ev("ArrowLeft", "ArrowLeft", { ctrlKey: true, altKey: true })), "Ctrl+Alt+ArrowLeft");
  assert.equal(eventChord(ev("Shift", "ShiftLeft", { shiftKey: true })), null);
  // WebKitGTK names Shift+Tab "Unidentified" (GTK's ISO_Left_Tab); its code still says Tab.
  assert.equal(eventChord(ev("Unidentified", "Tab", { ctrlKey: true, shiftKey: true })), "Ctrl+Shift+Tab");
  assert.equal(unnamedKey({ key: "Unidentified", code: "Tab" }), "Tab");
  assert.equal(unnamedKey({ key: "Tab", code: "Tab" }), null);
  assert.equal(unnamedKey({ key: "Unidentified", code: "KeyA" }), null);
});

test("user bindings replace defaults; empty lists unbind", () => {
  const r = resolveBindings({ "a:x": ["Mod+O"], "a:y": ["Mod+P"] }, { "a:x": ["Alt+O"], "a:y": [] });
  assert.deepEqual(r.byCommand.get("a:x"), ["Alt+O"]);
  assert.equal(r.byCommand.get("a:y"), undefined);
  assert.equal(r.byBinding.get("Ctrl+O"), undefined);
});

test("platform-native bindings win over Mod+Ctrl collapses", () => {
  const r = resolveBindings({}, {
    "daily:today": ["Ctrl+Alt+D"],
    "theme:dark": ["Mod+Ctrl+Alt+D", "Mod+Alt+Shift+D"],
    "theme:toggle": ["Mod+Alt+Shift+D"],
  });
  assert.deepEqual(r.byBinding.get("Ctrl+Alt+D"), ["daily:today"]);
  // A genuine conflict stays visible.
  assert.deepEqual(r.byBinding.get("Ctrl+Alt+Shift+D"), ["theme:dark", "theme:toggle"]);
  // On macOS the two are different keys.
  const mac = resolveBindings({}, { "daily:today": ["Ctrl+Alt+D"], "theme:dark": ["Mod+Ctrl+Alt+D"] }, true);
  assert.deepEqual(mac.byBinding.get("Ctrl+Alt+Meta+D"), ["theme:dark"]);
});

test("sequences register their prefixes", () => {
  const r = resolveBindings({}, { "x:y": ["Mod+K Mod+S"] });
  assert.ok(r.prefixes.has("Ctrl+K"));
  assert.deepEqual(r.byBinding.get("Ctrl+K Ctrl+S"), ["x:y"]);
});

test("a key an editor replays is known as one, and no other key is", () => {
  const pressed = { key: "Escape" };
  const replay = { key: "Escape" };
  markReplayedKey(replay);
  assert.ok(isReplayedKey(replay));
  assert.ok(!isReplayedKey(pressed));
});
