import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { appearanceCss, parseSize } from "../../src/appearance.ts";
import { HELP } from "../../src/help.ts";
import { monthGrid, shiftMonth } from "../../src/plugins/calendar/grid.ts";
import { fillInteractive, parseFolderRules, ruleFor } from "../../src/plugins/templates/fill.ts";

test("calendar months are whole weeks, starting Monday or Sunday", () => {
  const nov = monthGrid("2026-11-01", 1);
  assert.equal(nov[0][0], "2026-10-26");
  assert.equal(nov[nov.length - 1][6], "2026-12-06");
  assert.equal(nov.length, 6);
  const sun = monthGrid("2026-11-01", 0);
  assert.equal(sun[0][0], "2026-11-01");
  assert.equal(sun.length, 5);
  assert.equal(monthGrid("2027-02-01", 1).length, 4, "February 2027 starts on a Monday");
  assert.equal(shiftMonth("2026-12-01", 1), "2027-01-01");
  assert.equal(shiftMonth("2026-01-01", -1), "2025-12-01");
});

test("template prompts, selection, clipboard and cursor", async () => {
  const asked: string[] = [];
  const r = await fillInteractive("Hi {{prompt:Name|Ann}}, again {{prompt:Name}}.\n{{cursor}}{{selection}} {{clipboard}}{{cursor}}", {
    selection: "SEL",
    ask: async (q, def) => {
      asked.push(`${q}=${def}`);
      return "Bo";
    },
    clipboard: async () => "CLIP",
  });
  assert.deepEqual(asked, ["Name=Ann"], "each question once");
  assert.equal(r!.text, "Hi Bo, again Bo.\nSEL CLIP");
  assert.equal(r!.cursor, "Hi Bo, again Bo.\n".length);
  const cancelled = await fillInteractive("{{prompt:Q}}", { ask: async () => null });
  assert.equal(cancelled, null);
  const plain = await fillInteractive("no placeholders", { ask: async () => "x" });
  assert.deepEqual(plain, { text: "no placeholders", cursor: null });
});

test("folder templates: the most specific folder wins", () => {
  const rules = parseFolderRules("# comment\nProjects = Templates/Project\nProjects/Grants -> Templates/Grant.md\n/ → Templates/Any\nnonsense");
  assert.deepEqual(rules, [
    { folder: "Projects", template: "Templates/Project.md" },
    { folder: "Projects/Grants", template: "Templates/Grant.md" },
    { folder: "", template: "Templates/Any.md" },
  ]);
  assert.equal(ruleFor("Projects/Grants/NIH.md", rules), "Templates/Grant.md");
  assert.equal(ruleFor("Projects/Alpha.md", rules), "Templates/Project.md");
  assert.equal(ruleFor("Projectsish/A.md", rules), "Templates/Any.md");
  assert.equal(ruleFor("A.md", parseFolderRules("Projects = T")), null);
});

test("appearance settings become CSS variables per theme", () => {
  const empty = { background: "", sidebar: "", text: "", accent: "", h1: "", h2: "", h3: "", h4: "", h5: "", h6: "" };
  const sizes = { h1: "", h2: "", h3: "", h4: "", h5: "", h6: "" };
  assert.equal(appearanceCss({ interface_font: "", text_font: "", mono_font: "", text_size: 0, heading_size: sizes, light: empty, dark: empty }), "");
  const css = appearanceCss({
    interface_font: "IBM Plex Sans",
    text_font: "Georgia, serif",
    mono_font: "",
    text_size: 18,
    heading_size: { ...sizes, h1: "2.2em", h3: "20px", h4: "1.2em; color: red" },
    light: { ...empty, background: "#fdf6e3", h1: "#b58900" },
    dark: { ...empty, h2: "#268bd2" },
  });
  assert.match(css, /--font-ui: "IBM Plex Sans", system-ui/);
  assert.match(css, /--font-text: Georgia, serif, /);
  assert.match(css, /--editor-font-size: 18px;/);
  assert.match(css, /:root \{[^}]*--bg: #fdf6e3;[^}]*--h1: #b58900;/);
  assert.match(css, /:root\[data-theme="dark"\] \{\s*--h2: #268bd2;\s*\}/);
  assert.doesNotMatch(css, /--font-mono/);
  assert.match(css, /--h1-size: 2\.2em;/);
  assert.match(css, /--h3-size: 20px;/);
  assert.doesNotMatch(css, /--h4-size|red/, "only sizes in em or px");
  assert.deepEqual([parseSize("1.6em"), parseSize(" 26px "), parseSize("2rem"), parseSize("0em"), parseSize("")], [{ n: 1.6, unit: "em" }, { n: 26, unit: "px" }, null, null, null]);
});

test("every command has help text", () => {
  const ids = new Set<string>();
  const walk = (dir: string) => {
    for (const name of readdirSync(dir)) {
      const p = join(dir, name);
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.tsx?$/.test(name)) for (const m of readFileSync(p, "utf8").matchAll(/\bid: "([a-z]+:[a-z0-9:-]+)",\s*(?:\n\s*)?title:/g)) ids.add(m[1]);
    }
  };
  walk(join(import.meta.dirname, "../../src"));
  assert.ok(ids.size > 90, `found ${ids.size} commands`);
  const missing = [...ids].filter((id) => !HELP[id] && id !== "file:open-by-name");
  assert.deepEqual(missing, []);
});
