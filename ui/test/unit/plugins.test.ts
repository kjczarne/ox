import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { CARGO, cargoFeatures, choose, manifests, oxPlugins, parseFile, selection } from "../../plugins.mjs";
import { exportConfig, mermaidConfig } from "../../src/plugins/mermaid/model.ts";

const all = manifests();
const ids = all.map((m) => m.id);

test("every plugin has a plugin.json that says what it is", () => {
  const dir = join(import.meta.dirname, "../../src/plugins");
  assert.deepEqual([...ids].sort(), readdirSync(dir).filter((d) => statSync(join(dir, d)).isDirectory()).sort());
  for (const m of all) {
    assert.ok(m.name && m.description && typeof m.defaultEnabled === "boolean", m.id);
    for (const r of [...m.requires, ...m.uses]) assert.ok(ids.includes(r), `${m.id} names ${r}`);
    for (const f of m.cargo) assert.ok(CARGO.includes(f), `${m.id} names the core's ${f}`);
    const keys = m.contributes.settings.map((s: { key: string }) => s.key);
    assert.equal(new Set(keys).size, keys.length, m.id);
    for (const s of m.contributes.settings) {
      assert.ok(s.name && ["toggle", "number", "text", "select"].includes(s.type), `${m.id}.${s.key}`);
      assert.equal(typeof s.default, { toggle: "boolean", number: "number", text: "string", select: "string" }[s.type as string], `${m.id}.${s.key}`);
      if (s.type === "select") assert.ok(s.options.some((o: { value: string }) => o.value === s.default), `${m.id}.${s.key}`);
    }
  }
});

test("a build's plugins: all, without some, or only some", () => {
  assert.deepEqual(choose(all, {}), ids);
  assert.deepEqual(choose(all, { without: ["github", "team"] }), ids.filter((i) => i !== "github" && i !== "team"));
  assert.deepEqual(choose(all, { only: ["export", "calendar"] }).sort(), ["calendar", "export"]);
  assert.throws(() => choose(all, { without: ["gihub"] }), /no plugin gihub\. The plugins: agent, banners/);
  assert.throws(() => choose(all, { without: ["sendto"] }), /lint needs sendto: leave out both, or neither/);
  assert.throws(() => choose(all, { only: ["lint"] }), /lint needs sendto: choose both, or neither/);
  assert.throws(() => choose(all, { only: ["lint"], without: ["git"] }), /not both/);
  assert.deepEqual(selection({ OX_WITHOUT: "github, team" }).absent.map((m) => m.id).sort(), ["github", "team"]);
  assert.deepEqual(selection({}).absent, [], "everything, unless asked");
});

test("the core's features follow the plugins", () => {
  const f = (w: object) => {
    const c = choose(all, w);
    return cargoFeatures({ chosen: all.filter((m) => c.includes(m.id)) });
  };
  assert.deepEqual(f({}), CARGO);
  assert.deepEqual(f({ without: ["citations", "github"] }), CARGO.filter((x) => x !== "citations"));
  assert.deepEqual(f({ only: ["export"] }), []);
});

test("ox-build.toml", () => {
  assert.deepEqual(parseFile('# mine\nwithout = ["github", \'team\'] # work\n'), { without: ["github", "team"] });
  assert.deepEqual(parseFile('only = [\n  "export",\n  "calendar",\n]\n'), { only: ["export", "calendar"] });
  assert.deepEqual(parseFile(readFileSync(join(import.meta.dirname, "../../../ox-build.example.toml"), "utf8")), { without: ["github", "team"] });
  assert.throws(() => parseFile('witout = ["a"]'), /witout is not a setting/);
  assert.throws(() => parseFile("without = [github]"), /github needs quotes/);
  assert.throws(() => parseFile('without = "github"'), /not understood/);
});

test("the module of the plugins, and what stands in for a library left out", () => {
  const c = choose(all, { without: ["notebook"] });
  const p = oxPlugins({ chosen: all.filter((m) => c.includes(m.id)), absent: all.filter((m) => !c.includes(m.id)) });
  const code = p.load("\0virtual:ox-plugins")!;
  assert.match(code, /from "\/src\/plugins\/timeline\/index"/);
  assert.doesNotMatch(code, /plugins\/notebook/);
  assert.match(code, /export const absent = \[\{"id":"notebook","name":"Notebooks"/);
  assert.match(p.load(p.resolveId("plotly.js-dist-min")!)!, /the Notebooks plugin is not in this build of Ox/);
  assert.equal(p.resolveId("mermaid"), undefined);
});

test("no plugin imports another's index, except its types", () => {
  const root = join(import.meta.dirname, "../../src");
  const bad: string[] = [];
  const walk = (dir: string) => {
    for (const n of readdirSync(dir)) {
      const p = join(dir, n);
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.tsx?$/.test(n)) {
        for (const m of readFileSync(p, "utf8").matchAll(/^import (?!type\b)[^;]*? from "(?:\.\.\/|\.\/plugins\/|\.\.\/plugins\/)([a-z]+)(?:\/index)?";/gm)) if (ids.includes(m[1])) bad.push(`${p}: ${m[1]}`);
      }
    }
  };
  walk(root);
  // `../comments` in src/editor is Ox's own src/comments.ts.
  assert.deepEqual(bad.filter((b) => !/src\/(editor|render|components)\/[^:]*: comments$/.test(b)), []);
});

test("Mermaid's settings", () => {
  assert.equal(mermaidConfig({ theme: "auto" }, true).theme, "dark");
  assert.equal(mermaidConfig({}, false).theme, "default");
  assert.equal(mermaidConfig({ theme: "forest", look: "handDrawn", layout: "elk" }, true).theme, "forest");
  assert.equal(mermaidConfig({ look: "handDrawn" }, true).look, "handDrawn");
  assert.equal(mermaidConfig({}, true).securityLevel, "strict");
  assert.equal(exportConfig({ theme: "dark" }).theme, "default", "exports are on white");
  assert.equal(exportConfig({ theme: "neutral" }).theme, "neutral");
});
