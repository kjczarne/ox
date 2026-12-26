// A build with few plugins, end to end (`make check-builds`): the UI with templates and the
// calendar alone and an `ox` with none of the plugins' core features, on a vault a full build
// used. What is not there must say so, and nothing of the vault's may be lost.
import { spawn, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import puppeteer from "puppeteer-core";

const here = dirname(fileURLToPath(import.meta.url));
const OX = process.env.OX_BIN ?? join(here, "../../target/light/debug/ox");
const CHROME =
  process.env.CHROME ??
  ["/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"].find(existsSync);
const PORT = 7790 + Math.floor(Math.random() * 100);
const dir = mkdtempSync(join(tmpdir(), "ox-light-"));
const vault = join(dir, "vault");
const put = (p, text) => {
  mkdirSync(dirname(join(vault, p)), { recursive: true });
  writeFileSync(join(vault, p), text);
};
const disk = (p) => readFileSync(join(vault, p), "utf8");

const CONFIG = '[plugins.team]\nenabled = true\ncapacity = "30h" # mine\n\n[plugins.git]\nenabled = true\n\n[citations]\nlibrary = "refs.json"\n';
const BOARD = "---\nkanban-plugin: board\n---\n\n## To do\n\n- [ ] Sow the beans\n";
put(".ox/config.toml", CONFIG);
put("Board.md", BOARD);
put("refs.json", '[{ "id": "smith2020", "type": "book", "title": "Beans" }]');
put("Note.md", "# Note\n\nAs [@smith2020] says.\n\n```mermaid\nflowchart LR\n  Seed --> Sprout\n```\n");
const chart = { output_type: "display_data", metadata: {}, data: { "application/vnd.plotly.v1+json": { data: [], layout: {} }, "text/plain": ["Figure()"] } };
put("Chart.ipynb", JSON.stringify({ cells: [{ cell_type: "code", execution_count: 1, id: "c1", metadata: {}, outputs: [chart], source: ["fig"] }], metadata: {}, nbformat: 4, nbformat_minor: 5 }));
const tab = (id, path) => ({ id, path, back: [], fwd: [] });

execFileSync("npx", ["vite", "build", "--logLevel", "error", "--outDir", join(dir, "ui"), "--emptyOutDir"], { cwd: join(here, ".."), env: { ...process.env, OX_ONLY: "templates calendar" }, stdio: ["ignore", "ignore", "inherit"] });
const env = { ...process.env, XDG_CONFIG_HOME: join(dir, "config"), XDG_STATE_HOME: join(dir, "state") };
const server = spawn(OX, ["serve", vault, "--port", String(PORT), "--token", "e2e", "--ui-dir", join(dir, "ui")], { stdio: ["ignore", "pipe", "pipe"], env });
let out = "";
server.stdout.on("data", (d) => (out += d));
server.stderr.on("data", (d) => (out += d));
const waitFor = async (fn, what, timeout = 8000) => {
  const end = Date.now() + timeout;
  while (Date.now() < end) {
    const r = await Promise.resolve().then(fn).catch(() => null);
    if (r) return r;
    await new Promise((r) => setTimeout(r, 50));
  }
  throw new Error(`timed out waiting for ${what}`);
};
let failures = 0;
let passes = 0;
const check = async (name, fn) => {
  try {
    await fn();
    passes++;
    console.log(`  ok    ${name}`);
  } catch (e) {
    failures++;
    console.log(`  FAIL  ${name}\n        ${e.message}`);
  }
};
const assert = (c, m) => {
  if (!c) throw new Error(m);
};
const errors = [];
const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--no-sandbox", "--window-size=1400,900"] });
try {
  await waitFor(() => out.includes("serving at"), "ox serve to start");
  const page = await browser.newPage();
  await page.setViewport({ width: 1400, height: 900 });
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  const text = () => page.$eval(".pane", (e) => e.innerText);
  const open = async (name) => {
    await page.keyboard.down("Control");
    await page.keyboard.press("o");
    await page.keyboard.up("Control");
    await page.waitForSelector(".picker-input");
    await page.keyboard.type(name);
    await waitFor(() => page.$eval(".picker-row", (e, n) => e.textContent.toLowerCase().includes(n.toLowerCase()), name), `${name} listed`);
    await page.keyboard.press("Enter");
  };
  await page.goto(`http://127.0.0.1:${PORT}/#token=e2e`);
  await waitFor(() => page.$(".status-bar, .statusbar, .side-tabs"), "Ox to start", 15000).catch(async (e) => {
    throw new Error(`${e.message}: the page says ${await page.evaluate(() => document.body.innerText.slice(0, 400))}`);
  });

  await check("diagrams and citations show as they are written", async () => {
    await open("Note");
    await waitFor(async () => (await text()).includes("Seed --> Sprout") && (await text()).includes("[@smith2020]"), "the note's source");
    assert(!(await page.$(".ox-mermaid")), "no diagram");
  });
  await check("a board opens as text, and is not changed", async () => {
    await open("Board");
    await waitFor(async () => (await text()).includes("Sow the beans"), "the board's text");
    assert(disk("Board.md") === BOARD, "the same bytes");
  });
  await check("a chart in a notebook says what it needs", async () => {
    await open("Chart");
    await waitFor(async () => (await text()).includes("Notebooks plugin is not in this build"), "the reason");
  });
  await check("a tab of a plugin left out stays, and says so", async () => {
    await waitFor(() => existsSync(join(vault, ".ox/workspace.json")), "the workspace saved");
    // As a full build leaves it: the Team tab open.
    await page.goto("about:blank");
    await new Promise((r) => setTimeout(r, 1500));
    const ws = JSON.parse(disk(".ox/workspace.json"));
    const leaf = (n) => (n.type === "leaf" ? n : leaf(n.children[0]));
    const l = leaf(ws.layout.root ?? ws.layout);
    l.tabs = [tab("t-team", "ox:team")];
    l.active = 0;
    writeFileSync(join(vault, ".ox/workspace.json"), JSON.stringify(ws));
    await page.goto(`http://127.0.0.1:${PORT}/#token=e2e`);
    await waitFor(() => page.evaluate(() => document.body.innerText.includes("comes from the Team plugin, which is not in this build of Ox")), "the reason", 15000);
  });
  await check("Settings lists what is not in the build, and keeps its settings", async () => {
    await page.keyboard.down("Control");
    await page.keyboard.press(",");
    await page.keyboard.up("Control");
    await page.waitForSelector(".settings");
    await page.click('.settings-nav-item[data-section="plugins"]');
    const rows = (cls) => page.$$eval(cls, (r) => r.map((e) => e.dataset.plugin));
    assert((await rows(".plugin-row")).join() === "calendar,templates", `present: ${await rows(".plugin-row")}`);
    assert((await rows(".plugin-absent")).includes("team"), "team absent");
    await page.$eval('.plugin-row[data-plugin="calendar"] .switch', (s) => s.click());
    await waitFor(() => disk(".ox/config.toml").includes("[plugins.calendar]"), "a setting saved");
    assert(disk(".ox/config.toml").startsWith(CONFIG.trimEnd().split("\n\n[citations]")[0]), `the others' settings kept: ${disk(".ox/config.toml")}`);
  });
  await check("no errors", async () => assert(!errors.length && !out.includes("panicked"), errors.join("\n") || out));
} catch (e) {
  failures++;
  console.log(`  FAIL  ${e.message}\n${errors.join("\n")}\n${out}`);
} finally {
  await browser.close();
  server.kill();
  rmSync(dir, { recursive: true, force: true });
}
console.log(`${passes} passed, ${failures} failed`);
process.exit(failures ? 1 : 0);
