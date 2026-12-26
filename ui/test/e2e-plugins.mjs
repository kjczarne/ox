// Outside plugins (P22), end to end: the examples and a plugin that uses every part of the
// standard, in a vault of their own. Run by `npm run e2e`, after the main suite.
import { execFileSync, spawn } from "node:child_process";
import { createServer } from "node:http";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import puppeteer from "puppeteer-core";

const here = dirname(fileURLToPath(import.meta.url));
const OX = process.env.OX_BIN ?? join(here, "../../target/debug/ox");
const CHROME =
  process.env.CHROME ??
  ["/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"].find(existsSync);
const PORT = 7790 + Math.floor(Math.random() * 100);
const dir = mkdtempSync(join(tmpdir(), "ox-plugins-"));
const vault = join(dir, "vault");
const put = (p, text) => {
  mkdirSync(dirname(join(vault, p)), { recursive: true });
  writeFileSync(join(vault, p), text);
};
const disk = (p) => readFileSync(join(vault, p), "utf8");
const install = (name) => cpSync(join(here, "../../examples/plugins", name), join(vault, ".ox/extensions", name), { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const waitFor = async (fn, what, timeout = 8000) => {
  const end = Date.now() + timeout;
  let last;
  while (Date.now() < end) {
    last = await Promise.resolve().then(fn).catch((e) => ((last = e.message), null));
    if (last) return last;
    await sleep(50);
  }
  throw new Error(`timed out waiting for ${what} (last: ${JSON.stringify(last)})`);
};
const assert = (c, m) => {
  if (!c) throw new Error(m);
};
let passes = 0;
let failures = 0;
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

// The network, for ox.fetch: no CORS headers, so the page itself could not read it.
const site = createServer((req, res) => {
  let body = "";
  req.on("data", (d) => (body += d));
  req.on("end", () => {
    if (req.url === "/none") return res.writeHead(204).end();
    res.writeHead(req.url === "/missing" ? 404 : 200, { "content-type": "application/json", "x-seen": req.headers["x-sent"] ?? "" });
    res.end(JSON.stringify({ method: req.method, body }));
  });
});
await new Promise((r) => site.listen(0, "127.0.0.1", r));
const SITE = `http://127.0.0.1:${site.address().port}`;

put(".ox/config.toml", "[daily]\nopen_on_startup = false\n");
put("Index.md", "# Index\n\n```folder-index\nProjects\n```\n\nThe end.\n");
put("Projects/Alpha.md", "---\ntags: [x]\n---\n# Alpha\n\nThe <b>first</b> one.\n");
put("Projects/Beta.md", "# Beta\n\nThe second.\n- [ ] water the plants 📅 2026-01-02\n- [ ] call the plumber\n");
put("Probe.md", "# Probe\n\n```probe\nblock text\n```\n\n::: {.probe-div kind=\"loud\"}\nInside.\n:::\n\nA {{< probe-sc one two=2 >}} here, TBD.\n\n[a link](probe:123)\n\nThe end.\n");
put("Data/rows.csv", "a,b\n1,<i>2</i>\n");
put("Fail.md", "# Fail\n");

const env = { ...process.env, XDG_CONFIG_HOME: join(dir, "config"), XDG_STATE_HOME: join(dir, "state") };
const start = async (args) => {
  let out = "";
  const proc = spawn(OX, [...args, "--token", "e2e"], { stdio: ["ignore", "pipe", "pipe"], env });
  proc.stdout.on("data", (d) => (out += d));
  proc.stderr.on("data", (d) => (out += d));
  const url = await waitFor(() => /serving at (\S+)/.exec(out)?.[1], "ox to start", 15000);
  return { url, out: () => out, stop: () => new Promise((r) => (proc.exitCode !== null || proc.signalCode ? r() : (proc.on("exit", r), proc.kill()))) };
};
const errors = [];
const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--no-sandbox", "--window-size=1400,900"] });
let page;
const open = async (url) => {
  page = await browser.newPage();
  await page.setViewport({ width: 1400, height: 900 });
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto(url);
  await page.waitForSelector(".app");
};
const chord = async (mods, key) => {
  for (const m of mods) await page.keyboard.down(m);
  await page.keyboard.press(key);
  for (const m of mods) await page.keyboard.up(m);
};
const note = async (name) => {
  await chord(["Control"], "o");
  await page.waitForSelector(".picker-input");
  await page.keyboard.type(name);
  await waitFor(() => page.$$eval(".picker-row .picker-label", (r, n) => r[0]?.textContent.includes(n), name), `${name} in the switcher`);
  await page.keyboard.press("Enter");
  await waitFor(async () => (await tab()) === name, `the tab ${name}`);
};
const tab = () => page.$eval(".pane.active .tab.active .tab-title", (t) => t.textContent);
const palette = async (q) => {
  await chord(["Control"], "p");
  await page.waitForSelector(".picker-input");
  await page.keyboard.type(q);
  await waitFor(() => page.$(".picker-row"), `${q} in the palette`);
  await page.keyboard.press("Enter");
};
const settings = async (section = "plugins") => {
  if (!(await page.$(".settings"))) await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click(`.settings-nav-item[data-section="${section}"]`);
};
const closeSettings = async () => {
  await page.keyboard.press("Escape");
  await waitFor(async () => !(await page.$(".settings")), "settings closed");
};
const row = (id) => `.plugin-outside[data-plugin="${id}"]`;
const status = (id) => page.$eval(row(id), (r) => r.dataset.status);
const allow = async (id) => {
  await settings();
  await page.waitForSelector(`${row(id)} .plugin-allow`);
  await page.$eval(`${row(id)} .plugin-allow`, (b) => b.click());
  await waitFor(async () => (await status(id)) === "allowed", `${id} allowed`);
  await closeSettings();
};
const text = (sel) => page.$eval(sel, (e) => e.textContent);
const body = () => page.evaluate(() => document.querySelector(".pane.active").innerText);

let server = await start(["serve", vault, "--port", String(PORT)]);
await open(server.url);

await check("a plugin that arrives in the vault runs nothing until it is allowed on this device", async () => {
  await note("Index");
  await waitFor(async () => (await body()).includes("Projects"), "the block as code");
  install("folder-index");
  await waitFor(() => page.$$eval(".notice", (n) => n.some((x) => x.textContent.includes("not allowed on this device: Folder index"))), "the notice");
  assert(!(await page.$(".pane.active .folder-index")), "not run");
  await settings();
  await page.waitForSelector(row("folder-index"));
  assert((await status("folder-index")) === "new", "new");
  const about = await text(row("folder-index"));
  assert(about.includes("by The authors of Ox") && about.includes("Licence: MIT") && about.includes("your notes"), about);
  assert((await text(".settings")).includes("full access"), "the warning");
  await closeSettings();
  await allow("folder-index");
  await waitFor(async () => (await text(".pane.active .folder-index")).includes("Alpha"), "the block drawn");
  assert((await page.$$(".pane.active .folder-index li")).length === 2, "two notes");
  assert((await text(".pane.active .folder-index")).includes("The <b>first</b> one."), "a note's HTML is text");
  assert(readFileSync(join(dir, "config/ox/extensions.json"), "utf8").includes("folder-index"), "recorded outside the vault");
});

await check("its block follows the notes, and its links open notes, in a new tab with a middle click", async () => {
  put("Projects/Gamma.md", "# Gamma\n\nThe third.\n");
  await waitFor(() => page.$$eval(".pane.active .folder-index li", (l) => l.length === 3 && l[0].textContent.includes("Gamma")), "Gamma first");
  const link = await page.$(".pane.active .folder-index li a");
  const tabs = (await page.$$(".pane.active .tab")).length;
  await link.click({ button: "middle" });
  await waitFor(async () => (await page.$$(".pane.active .tab")).length === tabs + 1 && (await tab()) === "Gamma", "Gamma in a new tab");
});

await check("a view with a command, settings, a status item, tasks and storage", async () => {
  install("task-focus");
  await allow("task-focus");
  await palette("Task focus: open");
  await waitFor(async () => (await text(".task-focus-task")).includes("water the plants"), "the most urgent task");
  await page.evaluate(() => [...document.querySelectorAll(".task-focus .btn")].find((b) => b.textContent === "Done").click());
  await waitFor(() => /- \[x\] water the plants/.test(disk("Projects/Beta.md")), "the task done in its note");
  await waitFor(async () => (await text(".task-focus-task")).includes("call the plumber"), "the next task");
  await waitFor(() => page.$$eval(".status-item", (s) => s.some((x) => x.textContent.includes("1 done today"))), "the count");
  assert(JSON.parse(disk(".ox/extensions/task-focus/data.json")).done.count === 1, "kept in the vault");
  await settings();
  assert((await status("task-focus")) === "allowed", "what it keeps does not change it");
  await page.click('.settings-nav-item[data-section="plugin:task-focus"]');
  await waitFor(async () => (await text(".settings")).includes("Count in the status bar"), "its options");
  await page.evaluate(() => [...document.querySelectorAll(".settings .setting-row")].find((r) => r.textContent.includes("Count in the status bar")).querySelector(".switch").click());
  await waitFor(() => /\[plugins\.task-focus\]\s*\nshow_count = false/.test(disk(".ox/config.toml")), "saved in the vault's settings");
  await waitFor(() => page.$$eval(".status-item", (s) => !s.some((x) => x.textContent.includes("done today"))), "the count gone");
  await closeSettings();
});

const PROBE = {
  standard: 1,
  id: "probe",
  name: "Probe",
  version: "1.0.0",
  description: "Uses every part of the standard.",
  author: "Tests",
  license: "LicenseRef-None",
  uses: ["notes", "network"],
  contributes: {
    renderers: ["probe"],
    divs: ["probe-div"],
    shortcodes: ["probe-sc"],
    commands: [{ id: "probe:mark", title: "Probe: mark", help: "Marks." }],
    panels: [{ id: "probe:side", title: "Probe side", side: "left" }],
    fileViews: [{ extensions: ["csv"], title: "Rows" }],
    urlSchemes: ["probe"],
    settings: [{ key: "word", name: "Word", type: "text", default: "hi" }],
  },
};
const PROBE_JS = `
const seen = (globalThis.__probe = { stops: 0, urls: [], refused: {} });
export default async function activate(ox) {
  const refuse = (name, f) => { try { f(); seen.refused[name] = false; } catch (e) { seen.refused[name] = e.message; } };
  refuse("renderer", () => ox.registerRenderer("other", () => {}));
  refuse("command", () => ox.registerCommand("probe:other", () => {}));
  ox.registerRenderer("probe", (el, source) => { el.innerHTML = "<div class=probe-block></div>"; el.firstChild.textContent = ox.settings().word + ":" + source.trim(); });
  ox.registerDiv("probe-div", async (el, source, ctx) => { el.innerHTML = "<div class=probe-div-out>" + ctx.attrs.kind + await ox.markdown(source) + "</div>"; });
  ox.registerShortcode("probe-sc", (el, call) => { el.textContent = "sc(" + call.args.join() + "," + call.named.two + ")"; });
  ox.registerCommand("probe:mark", () => ox.editor.insert("MARK"));
  ox.registerPanel("probe:side", (el) => { el.textContent = "in the panel"; return () => seen.stops++; });
  ox.registerFileView("csv", async (el, ctx) => { el.innerHTML = "<pre class=probe-csv></pre>"; el.firstChild.textContent = (await ox.notes.read(ctx.path)).text; });
  ox.registerUrlHandler("probe", (href, from) => seen.urls.push(href + " " + from));
  ox.registerCompletionSource((ctx) => { const w = ctx.matchBefore(/@@\\w*/); return w && { from: w.from, options: [{ label: "@@probe" }] }; });
  const { Decoration, MatchDecorator, ViewPlugin } = ox.codemirror.view;
  const marks = new MatchDecorator({ regexp: /\\bTBD\\b/g, decoration: Decoration.mark({ class: "probe-tbd" }) });
  ox.registerEditorExtension(() => ViewPlugin.fromClass(class { constructor(v) { this.deco = marks.createDeco(v); } update(u) { this.deco = marks.updateDeco(u, this.deco); } }, { decorations: (v) => v.deco }));
  ox.onDisable(() => seen.stops++);
  seen.ox = ox;
}
`;
const probe = (over = {}, code = PROBE_JS) => {
  put(".ox/extensions/probe/main.js", code);
  put(".ox/extensions/probe/plugin.json", JSON.stringify({ ...PROBE, ...over }, null, 2));
};

await check("blocks, divs, shortcodes, panels, file views, links and the editor", async () => {
  probe();
  put(".ox/extensions/probe/styles.css", ".probe-block { color: rgb(1, 2, 3); }");
  await allow("probe");
  await note("Probe");
  await waitFor(async () => (await text(".pane.active .probe-block")) === "hi:block text", "the block");
  assert((await page.$eval(".probe-block", (e) => getComputedStyle(e).color)) === "rgb(1, 2, 3)", "its styles");
  await waitFor(async () => (await text(".pane.active .probe-div-out")).includes("loud") && (await text(".pane.active .probe-div-out")).includes("Inside."), "the div");
  await waitFor(async () => (await body()).includes("sc(one,2)"), "the shortcode");
  await waitFor(() => page.$(".pane.active .probe-tbd"), "the editor extension");
  await waitFor(() => page.$$eval(".sidebar.left .side-tab-list button", (b) => b.some((x) => x.textContent.includes("Probe side"))), "the panel's tab");
  await page.evaluate(() => [...document.querySelectorAll(".sidebar.left .side-tab-list button")].find((b) => b.textContent.includes("Probe side")).click());
  await waitFor(async () => (await text(".extension-panel")) === "in the panel", "the panel");
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .cm-content *")].find((e) => e.children.length === 0 && e.textContent === "a link").dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, ctrlKey: true })));
  await waitFor(() => page.evaluate(() => globalThis.__probe.urls.join() === "probe:123 Probe.md"), "the link opened");
  const refused = await page.evaluate(() => globalThis.__probe.refused);
  assert(/plugin.json/.test(refused.renderer) && /plugin.json/.test(refused.command), `names not in the manifest: ${JSON.stringify(refused)}`);
  await palette("Probe: mark");
  await waitFor(async () => disk("Probe.md").includes("MARK"), "the command's text saved");
  await page.evaluate(() => globalThis.__probe.ox.ui.open("Data/rows.csv", { where: "tab" }));
  await waitFor(async () => (await text(".pane.active .probe-csv")).includes("<i>2</i>"), "the file view");
});

await check("notes are written on the version read, and the rest of what a plugin can do", async () => {
  const r = await page.evaluate(async (SITE) => {
    const { ox } = globalThis.__probe;
    const out = {};
    const code = (p) => p.then(() => "no error", (e) => e.code ?? e.message);
    const a = await ox.notes.create("New/Made.md", "one\n");
    const b = await ox.notes.write("New/Made.md", "two\n", a.hash);
    out.stale = await code(ox.notes.write("New/Made.md", "three\n", a.hash));
    out.nohash = await code(ox.notes.write("New/Made.md", "three\n"));
    out.again = await code(ox.notes.create("New/Made.md", "x"));
    out.read = (await ox.notes.read("New/Made.md")).text;
    out.same = b.hash === (await ox.notes.read("New/Made.md")).hash;
    out.hidden = await code(ox.notes.create(".ox/extensions/x/main.js", "x"));
    out.query = (await ox.query('list from "Projects"')).groups.flatMap((g) => g.rows).length;
    const res = await ox.fetch(`${SITE}/x`, { method: "POST", headers: { "x-sent": "yes" }, body: "grüße" });
    out.fetch = [res.status, res.headers.get("x-seen"), await res.json()];
    out.missing = (await ox.fetch(`${SITE}/missing`)).ok;
    out.none = (await ox.fetch(`${SITE}/none`)).status;
    out.file = await code(ox.fetch("file:///etc/hostname"));
    await ox.storage.set("a", { n: [1] });
    ox.storage.get("a").n.push(2);
    out.kept = ox.storage.get("a");
    out.escape = ox.escape("<a b=\"c\">&'");
    out.blob = (await ox.notes.blob("Data/rows.csv")).size;
    const div = document.createElement("div");
    document.querySelector(".pane.active").append(div);
    const stop = ox.render(div, "To [[Alpha]] and **b**", "Index.md");
    out.render = [!!div.querySelector(".cm-content"), div.textContent.includes("[["), div.textContent.includes("Alpha")];
    stop();
    // A plain link must not take Ox's page away.
    const opened = [];
    const real = window.open;
    window.open = (u) => opened.push(u);
    div.innerHTML = '<a href="https://example.org/">web</a><a href="Other.md">other</a>';
    for (const a of div.children) a.click();
    ox.ui.openUrl("mailto:a@example.org");
    window.open = real;
    div.remove();
    out.opened = opened;
    out.badUrl = await code((async () => ox.ui.openUrl("file:///etc"))());
    out.markdown = await ox.markdown("**b** <script>x</script>");
    return out;
  }, SITE);
  const want = { stale: "conflict", read: "two\n", same: true, query: 3, missing: false, blob: 15, render: [true, false, true], opened: ["https://example.org/", "mailto:a@example.org"], none: 204, kept: { n: [1] }, escape: "&lt;a b=&quot;c&quot;&gt;&amp;&#39;" };
  for (const [k, v] of Object.entries(want)) assert(JSON.stringify(r[k]) === JSON.stringify(v), `${k}: ${JSON.stringify(r[k])}`);
  assert(/needs the hash/.test(r.nohash) && r.again === "exists", `${r.nohash} ${r.again}`);
  assert(r.hidden !== "no error" && r.file !== "no error" && r.badUrl !== "no error", "hidden files and file: addresses");
  assert(JSON.stringify(r.fetch) === JSON.stringify([200, "yes", { method: "POST", body: "grüße" }]), JSON.stringify(r.fetch));
  assert(r.markdown.includes("<strong>b</strong>") && !r.markdown.includes("<script>"), r.markdown);
});

await check("a note open and being typed in keeps both the typing and a plugin's changes", async () => {
  put("Typed.md", "# Typed\n\nStart.\n");
  await waitFor(() => page.evaluate(() => globalThis.__probe.ox.notes.list().some((f) => f.path === "Typed.md")), "the note known");
  await page.evaluate(() => globalThis.__probe.ox.ui.open("Typed.md", { where: "tab" }));
  await waitFor(async () => (await tab()) === "Typed", "the note open");
  await page.click(".pane.active .cm-content");
  await page.keyboard.press("G");
  await page.keyboard.press("o");
  // Edits by the plugin while keys come in, on the same lines and others.
  const edits = page.evaluate(async () => {
    const { ox } = globalThis.__probe;
    for (let i = 0; i < 20; i++) {
      await ox.notes.edit("Typed.md", (t) => `${t.replace(/\n*$/, "")}\nplugin${i};\n`);
      await new Promise((r) => setTimeout(r, 25));
    }
  });
  for (let i = 0; i < 40; i++) await page.keyboard.type(`k${i};`, { delay: 3 });
  await edits;
  await page.keyboard.press("Escape");
  const whole = () => {
    const t = disk("Typed.md");
    return Array.from({ length: 20 }, (_, i) => `plugin${i};`).every((x) => t.includes(x)) && t.match(/k\d+;/g)?.length === 40;
  };
  await waitFor(whole, "everything on disk");
  const said = (await page.$$eval(".notice", (n) => n.map((x) => x.textContent))).filter((x) => x.includes("on disk"));
  assert(!said.length, `notices: ${said.join(" / ")}`);
  const r = await page.evaluate(async () => {
    const { ox } = globalThis.__probe;
    const a = await ox.notes.read("Typed.md");
    await ox.notes.write("Typed.md", "# Typed\n\nWritten.\n", a.hash);
    const stale = await ox.notes.write("Typed.md", "no", a.hash).then(() => "written", (e) => e.code);
    const promise = await ox.notes.edit("Typed.md", async () => "x").then(() => "written", (e) => e.message);
    return { stale, promise, text: ox.editor.text() };
  });
  assert(r.stale === "conflict" && /promise/.test(r.promise) && r.text.includes("Written."), JSON.stringify(r));
  // A closed file keeps its line endings.
  put("Crlf.md", "one\r\ntwo\r\n");
  await page.evaluate(() => globalThis.__probe.ox.notes.edit("Crlf.md", (t) => t.replace("two", "2\n3")));
  assert(disk("Crlf.md") === "one\r\n2\r\n3\r\n", JSON.stringify(disk("Crlf.md")));
});

await check("a setting draws blocks again, and off, everything it added goes", async () => {
  await note("Probe");
  await settings("plugin:probe");
  const input = await page.waitForSelector(".settings .setting-row input");
  await input.click({ count: 3 });
  await page.keyboard.type("yo");
  await page.keyboard.press("Tab");
  await closeSettings();
  await waitFor(async () => (await text(".pane.active .probe-block")) === "yo:block text", "drawn again");
  await settings();
  await page.$eval(`${row("probe")} .switch`, (s) => s.click());
  await closeSettings();
  await waitFor(async () => !(await page.$(".probe-block")) && !(await page.$(".probe-tbd")) && !(await page.$("style[data-extension=probe]")), "its drawings gone");
  await waitFor(async () => !(await page.$$eval(".side-tab-list button", (b) => b.some((x) => x.textContent.includes("Probe side")))), "its panel gone");
  assert((await page.evaluate(() => globalThis.__probe.stops)) === 2, "it cleaned up, and so did its panel");
  const late = await page.evaluate(() => { try { globalThis.__probe.ox.registerRenderer("probe", () => {}); return "registered"; } catch (e) { return e.message; } });
  assert(/stopped/.test(late), late);
  await settings();
  await page.$eval(`${row("probe")} .switch`, (s) => s.click());
  await closeSettings();
  await waitFor(() => page.$(".pane.active .probe-block"), "on again");
});

await check("a plugin that changes stops until it is allowed again, and one with errors says so", async () => {
  probe({}, PROBE_JS.replace('source.trim()', '"second version"'));
  await waitFor(async () => !(await page.$(".pane.active .probe-block")), "stopped");
  await waitFor(() => page.$$eval(".notice", (n) => n.some((x) => x.textContent.includes("Probe changed"))), "the notice");
  await allow("probe");
  await waitFor(async () => (await text(".pane.active .probe-block")).includes("second version"), "the new version");
  // Not JSON.
  put(".ox/extensions/probe/plugin.json", "{\n  oops\n}");
  await settings();
  await waitFor(async () => (await status("probe")) === "broken", "broken");
  assert((await text(row("probe"))).includes("plugin.json:2"), await text(row("probe")));
  assert(!(await page.$(`${row("probe")} .plugin-allow`)), "it cannot be allowed");
  await closeSettings();
  // Good again, but it throws as it starts.
  probe({}, 'export default function () { "probe probe-div probe-sc probe:mark probe:side"; throw new Error("no luck"); }');
  await settings();
  await waitFor(async () => (await status("probe")) === "changed", "changed");
  await closeSettings();
  await allow("probe");
  await settings();
  await waitFor(async () => (await text(row("probe"))).includes("no luck"), "its error in Settings");
  await page.$eval(`${row("probe")} .plugin-forget`, (b) => b.click());
  await waitFor(async () => (await status("probe")) === "new", "no longer allowed");
  await closeSettings();
});

await check("they start with Ox, tabs and all, and wait after a start that did not finish", async () => {
  await palette("Task focus: open");
  await page.waitForSelector(".task-focus-task");
  await sleep(1800); // workspace saves are debounced
  await page.reload();
  await page.waitForSelector(".app");
  await page.waitForSelector(".task-focus-task");
  // As if the page had stopped while they started.
  await page.evaluateOnNewDocument(() => localStorage.setItem("ox-extensions-starting", "1"));
  await page.reload();
  await page.waitForSelector(".app");
  await waitFor(() => page.$$eval(".notice", (n) => n.some((x) => x.textContent.includes("did not finish starting"))), "the notice");
  assert(!(await page.$(".task-focus-task")), "not started");
  await settings();
  await page.waitForSelector(".extensions-release");
  await page.$eval(".extensions-release", (b) => b.click());
  await closeSettings();
  await page.waitForSelector(".task-focus-task");
  await page.close();
});

await check("--no-extensions starts Ox with none, and another device asks again", async () => {
  await server.stop();
  server = await start(["serve", vault, "--port", String(PORT), "--no-extensions"]);
  await open(server.url);
  await settings();
  await waitFor(async () => (await text(".extensions-stopped")).includes("--no-extensions"), "the reason");
  assert(!(await page.$(".task-focus-task")), "none run");
  await page.close();
  await server.stop();
  env.XDG_CONFIG_HOME = join(dir, "another-device");
  server = await start(["serve", vault, "--port", String(PORT)]);
  await open(server.url);
  await settings();
  await waitFor(async () => (await status("folder-index")) === "new" && (await status("task-focus")) === "new", "new there");
  await page.close();
  await server.stop();
});

await check("ox plugin new, check and dev: a plugin made, checked, run and reloaded", async () => {
  const ox = (...args) => {
    try {
      return { code: 0, out: execFileSync(OX, ["plugin", ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }) };
    } catch (e) {
      return { code: e.status, out: e.stdout + e.stderr };
    }
  };
  const folder = join(dir, "tea-count");
  assert(ox("new", folder).code === 0 && existsSync(join(folder, "ox-plugin.d.ts")), "made");
  assert(ox("new", folder).code !== 0, "not over one that is there");
  const good = ox("check", folder);
  assert(good.code === 0 && good.out.includes("no errors"), good.out);
  const js = readFileSync(join(folder, "main.js"), "utf8");
  writeFileSync(join(folder, "main.js"), js.replace("const goal =", "const goal = ="));
  const bad = ox("check", folder);
  assert(bad.code === 1 && /main\.js:\d+: SyntaxError/.test(bad.out), bad.out);
  writeFileSync(join(folder, "main.js"), js);
  const dev = await start(["plugin", "dev", folder, "--port", String(PORT)]);
  try {
    await open(dev.url);
    await note("Try it");
    await waitFor(async () => /of 500 words/.test(await text(".pane.active .tea-count")), "it runs, not allowed anywhere");
    writeFileSync(join(folder, "main.js"), js.replace("words`;", "WORDS`;"));
    await waitFor(async () => /of 500 WORDS/.test(await text(".pane.active .tea-count")), "reloaded");
    await settings();
    assert((await status("tea-count")) === "dev", "in development");
    await page.close();
  } finally {
    await dev.stop();
  }
  const skills = join(dir, "skills");
  assert(ox("skill", skills).code === 0 && readFileSync(join(skills, "ox-plugin/SKILL.md"), "utf8").startsWith("---\nname: ox-plugin"), "the skill");
  writeFileSync(join(skills, "ox-plugin/SKILL.md"), "mine");
  assert(ox("skill", skills).code !== 0 && readFileSync(join(skills, "ox-plugin/SKILL.md"), "utf8") === "mine", "not over changes");
});

await check("no errors in the page", async () => assert(!errors.length, errors.join("\n")));

await browser.close();
await server.stop(); // still running when a check failed before stopping it
site.close();
rmSync(dir, { recursive: true, force: true });
console.log(`\n${passes} passed, ${failures} failed`);
process.exit(failures ? 1 : 0);
