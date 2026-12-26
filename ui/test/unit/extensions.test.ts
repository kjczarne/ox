import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { bodiless, escapeText, named, registeredSettings, requireNamed } from "../../src/extmanifest.ts";

test("a plugin registers only what its manifest names", () => {
  requireNamed("renderers", ["a"], "a");
  assert.throws(() => requireNamed("renderers", ["a"], "b"), /contributes\.renderers/);
  assert.throws(() => requireNamed("commands", undefined, "b"), /plugin\.json/);
});

test("settings, attributes, text and bodies", () => {
  assert.deepEqual(registeredSettings([{ key: "a", name: "A", type: "toggle", default: true, device: true }]), [{ key: "a", name: "A", type: "toggle", default: true }]);
  assert.deepEqual(registeredSettings(undefined), []);
  assert.deepEqual(named([["k", "v"]]), { k: "v" });
  assert.equal(escapeText(`<a href="x">'&`), "&lt;a href=&quot;x&quot;&gt;&#39;&amp;");
  assert.ok(bodiless(204) && !bodiless(200));
});

test("the guide's page names every method of the standard", () => {
  const root = new URL("../../../", import.meta.url);
  const types = readFileSync(new URL("standard/plugin/ox-plugin.d.ts", root), "utf8");
  const page = readFileSync(new URL("docs/src/plugin-standard.md", root), "utf8");
  const ox = types.slice(types.indexOf("export interface Ox {"), types.indexOf("export interface BlockContext"));
  const methods = [...ox.matchAll(/^  (?:readonly )?(\w+)[(:]/gm)].map((m) => m[1]);
  assert.ok(methods.length > 25, String(methods.length));
  for (const m of methods) if (!["standard", "version", "id"].includes(m)) assert.ok(page.includes(m), `${m} is not on the page`);
});
