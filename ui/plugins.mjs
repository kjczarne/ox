// The plugins a build holds (docs/src/install.md, "A lighter build"). Each plugin's plugin.json
// says what it is and needs; this reads them, works out the choice, and gives it to Vite (the
// module `virtual:ox-plugins`) and to the Makefile (Cargo's features).
//
//   node plugins.mjs list               the plugins, what each needs, and what this build leaves out
//   node plugins.mjs check              exit with an error when the choice cannot be built
//   node plugins.mjs features [prefix]  Cargo's features for the choice, comma-separated
//   node plugins.mjs left-out           the IDs left out, comma-separated
//
// The choice: OX_WITHOUT or OX_ONLY (IDs, separated by spaces or commas), else, when OX_BUILD is
// set (`make desktop`, `make ox`, `make android`), `without` or `only` in ox-build.toml at the
// repository's root. Anything else, the tests included, builds every plugin.

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const DIR = join(here, "src/plugins");
const FILE = join(here, "../ox-build.toml");

/** The order plugins are registered and switched on in; one not named here comes after, by ID. */
const ORDER =
  "mermaid timeline team github calendar templates export agent database kanban notebook threedmd tabletab citations syncthing git banners reminders inbox flashcards comments logbook terminal sendto lint quarto".split(" ");

/** The core's features that belong to plugins (crates/ox-core/Cargo.toml). */
export const CARGO = ["terminal", "kernels", "libgit", "citations", "sheets", "flashcards", "ics"];

export function manifests() {
  const at = (id) => (ORDER.indexOf(id) + 1 || ORDER.length + 1);
  return readdirSync(DIR)
    .filter((d) => existsSync(join(DIR, d, "plugin.json")))
    .sort((a, b) => at(a) - at(b) || a.localeCompare(b))
    .map((d) => ({ requires: [], uses: [], cargo: [], libraries: [], ...JSON.parse(readFileSync(join(DIR, d, "plugin.json"), "utf8")) }));
}

const words = (s) => s.split(/[\s,]+/).filter(Boolean);

/** `without` and `only` from ox-build.toml: an array of strings each, and nothing else. */
export function parseFile(text) {
  const out = {};
  const rest = text.replace(/^\s*#.*$/gm, "").replace(/^[ \t]*(\w+)[ \t]*=[ \t]*\[([^\]]*)\][ \t]*(?:#.*)?$/gm, (_, key, list) => {
    if (key !== "without" && key !== "only") throw new Error(`ox-build.toml: ${key} is not a setting (without, only)`);
    const ids = [...list.replace(/#.*$/gm, "").matchAll(/"([^"]*)"|'([^']*)'|([^\s,]+)/g)].map((m) => {
      if (m[3]) throw new Error(`ox-build.toml: ${key}: ${m[3]} needs quotes`);
      return m[1] ?? m[2];
    });
    out[key] = ids;
    return "";
  });
  if (rest.trim()) throw new Error(`ox-build.toml: not understood: ${rest.trim().split("\n")[0]}`);
  return out;
}

/** The IDs chosen, from `all` manifests. Throws, saying what to change, when it cannot be built. */
export function choose(all, { without, only }) {
  const ids = all.map((m) => m.id);
  if (without?.length && only?.length) throw new Error("Choose with WITHOUT or with ONLY, not both");
  for (const id of [...(without ?? []), ...(only ?? [])]) {
    if (!ids.includes(id)) throw new Error(`There is no plugin ${id}. The plugins: ${[...ids].sort().join(", ")}`);
  }
  const chosen = ids.filter((id) => (only?.length ? only.includes(id) : !without?.includes(id)));
  for (const m of all) {
    const gone = chosen.includes(m.id) ? m.requires.filter((r) => !chosen.includes(r)) : [];
    if (gone.length) throw new Error(`${m.id} needs ${gone.join(" and ")}: ${only?.length ? "choose" : "leave out"} both, or neither`);
  }
  return chosen;
}

/** This build's choice, from the environment and ox-build.toml. */
export function selection(env = process.env) {
  const all = manifests();
  let want = { without: words(env.OX_WITHOUT ?? ""), only: words(env.OX_ONLY ?? "") };
  if (!want.without.length && !want.only.length && env.OX_BUILD && existsSync(FILE)) want = parseFile(readFileSync(FILE, "utf8"));
  const ids = choose(all, want);
  return { chosen: all.filter((m) => ids.includes(m.id)), absent: all.filter((m) => !ids.includes(m.id)) };
}

/** Cargo's features for a choice: a feature goes when every plugin that needs it is left out. */
export function cargoFeatures({ chosen }) {
  return CARGO.filter((f) => chosen.some((m) => m.cargo.includes(f)));
}

const VIRTUAL = "virtual:ox-plugins";
const ABSENT = "\0ox-absent:";

/** The Vite plugin: `virtual:ox-plugins` with the plugins chosen, the libraries of the others
 * replaced by a module that says what is missing, and a check that nothing left out came back. */
export function oxPlugins(sel = selection()) {
  const { chosen, absent } = sel;
  const kept = new Set(chosen.flatMap((m) => m.libraries));
  const libraries = new Map(absent.flatMap((m) => m.libraries.filter((l) => !kept.has(l)).map((l) => [l, m.name])));
  return {
    name: "ox-plugins",
    enforce: "pre",
    resolveId(id) {
      if (id === VIRTUAL) return `\0${VIRTUAL}`;
      if (libraries.has(id)) return ABSENT + id;
    },
    load(id) {
      if (id === `\0${VIRTUAL}`) {
        const imports = chosen.map((m, i) => `import * as p${i} from "/src/plugins/${m.id}/index";`);
        const list = chosen.map((m, i) => `Object.values(p${i}).find((x) => x?.id === ${JSON.stringify(m.id)} && x.activate)`);
        const gone = absent.map((m) => ({ id: m.id, name: m.name, description: m.description, views: m.contributes.views ?? [] }));
        return `${imports.join("\n")}\nexport const plugins = [${list.join(", ")}];\nexport const absent = ${JSON.stringify(gone)};\n`;
      }
      if (id.startsWith(ABSENT)) return `throw new Error(${JSON.stringify(`the ${libraries.get(id.slice(ABSENT.length))} plugin is not in this build of Ox`)});\nexport default null;\nexport const NotebookWidgets = null;`;
    },
    generateBundle(_, bundle) {
      for (const c of Object.values(bundle)) {
        for (const id of Object.keys(c.modules ?? {})) {
          const back = absent.find((m) => new RegExp(`/src/plugins/${m.id}/index\\.tsx?$`).test(id));
          if (back) this.error(`${back.id} was left out, but something imports ${id}: use pluginApi("${back.id}") (src/plugins.ts)`);
        }
      }
    },
  };
}

function list({ chosen, absent }) {
  const row = (m) =>
    [`  ${m.id.padEnd(11)} ${m.name}`, m.requires.length && `needs ${m.requires.join(", ")}`, m.uses.length && `uses ${m.uses.join(", ")}`, [...m.cargo, ...m.libraries.map((l) => l.replace(/^.*\/manager$/, "ipywidgets"))].length && `brings ${[...m.cargo, ...m.libraries.map((l) => l.replace(/^.*\/manager$/, "ipywidgets"))].join(", ")}`]
      .filter(Boolean)
      .join(" · ");
  console.log(["In the build:", ...chosen.map(row), ...(absent.length ? ["Left out:", ...absent.map(row)] : [])].join("\n"));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    const sel = selection();
    const [cmd = "list", prefix = ""] = process.argv.slice(2);
    if (cmd === "list") list(sel);
    else if (cmd === "features") console.log(cargoFeatures(sel).map((f) => prefix + f).join(","));
    else if (cmd === "left-out") console.log(sel.absent.map((m) => m.id).join(","));
    else if (cmd !== "check") throw new Error(`unknown command ${cmd}`);
  } catch (e) {
    console.error(String(e.message ?? e));
    process.exit(1);
  }
}
