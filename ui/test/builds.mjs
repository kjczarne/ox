// `make check-builds`: the UI builds with each plugin left out alone (and what needs it), and
// with one plugin alone. The build itself fails when a plugin left out is still imported
// (plugins.mjs), so this only has to run it.
import { build } from "vite";
import solid from "vite-plugin-solid";
import { choose, manifests, oxPlugins } from "../plugins.mjs";

const all = manifests();
const size = async (want) => {
  const ids = choose(all, want);
  const sel = { chosen: all.filter((m) => ids.includes(m.id)), absent: all.filter((m) => !ids.includes(m.id)) };
  const out = await build({ configFile: false, logLevel: "error", plugins: [oxPlugins(sel), solid()], build: { target: "es2022", write: false, chunkSizeWarningLimit: 9000 } });
  return out.output.reduce((n, c) => n + (c.code ?? c.source).length, 0) / 1e6;
};
const full = await size({});
console.log(`every plugin: ${full.toFixed(2)} MB`);
for (const m of all) {
  const without = [m.id, ...all.filter((x) => x.requires.includes(m.id)).map((x) => x.id)];
  console.log(`without ${without.join(", ")}: ${((await size({ without })) - full).toFixed(2)} MB`);
}
console.log(`templates alone: ${(await size({ only: ["templates"] })).toFixed(2)} MB`);
