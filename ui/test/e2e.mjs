// End-to-end test: builds a throwaway vault, starts `ox serve` on it and drives the UI in
// headless Chrome with real key presses. Run `npm run build` and `cargo build` first, then
// `npm run e2e`. Set CHROME to the browser binary if it is not found automatically, and
// OX_BIN to use another ox binary.

import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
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
const today = new Date();
const TODAY = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;

// ---------------------------------------------------------------------------------------------
// Vault

const vault = mkdtempSync(join(tmpdir(), "ox-e2e-"));
const put = (p, text) => {
  mkdirSync(dirname(join(vault, p)), { recursive: true });
  writeFileSync(join(vault, p), text);
};
const disk = (p) => readFileSync(join(vault, p), "utf8");

put(".obsidian/daily-notes.json", JSON.stringify({ folder: "Daily", template: "Templates/Daily" }));
put(".obsidian/templates.json", JSON.stringify({ folder: "Templates" }));
put(
  ".obsidian/hotkeys.json",
  JSON.stringify({
    "editor:focus-left": [{ modifiers: ["Alt"], key: "H" }],
    "editor:focus-right": [{ modifiers: ["Alt"], key: "L" }],
    "daily-notes:goto-prev": [{ modifiers: ["Alt", "Ctrl"], key: "S" }],
    "daily-notes:goto-next": [{ modifiers: ["Alt", "Ctrl"], key: "F" }],
    "theme:use-dark": [{ modifiers: ["Alt", "Ctrl", "Mod"], key: "D" }],
    "daily-notes": [{ modifiers: ["Alt", "Ctrl"], key: "D" }],
    "excalidraw:open": [{ modifiers: ["Alt"], key: "G" }],
  }),
);
put(".obsidian.vimrc", '" test vimrc\nexmap today daily:today\nexmap dark ox theme:dark\nnmap <Space>t :today<CR>\n');
put("Templates/Daily.md", "---\ntags:\n  - daily\ndate: {{date}}\n---\n\n# {{title}}\n\n## Tasks\n\n## Notes\n");
put("Daily/2026-11-20.md", "# 2026-11-20\nOlder entry, see [[Alpha]].\n");
put("Daily/2026-11-24.md", "# 2026-11-24\nWorked on [[Beta]].\n");
put("Projects/Alpha.md", "---\naliases: [First Project]\ntags: [project]\n---\n# Alpha\n\nLinks to [[Beta]] and [md](Beta.md).\n\n## Plans\nplan\n\n## Notes\nnotes\n");
put("Projects/Beta.md", "# Beta\n\n## Details\nBack to [[Alpha]]. ^block-1\n");
put("Gamma.md", "# Gamma\n\nLinks: [[Alpha]], [[report.html]]\n");
put(
  "Reports/report.html",
  '<!doctype html><html><head><title>Weekly Report</title><script type="application/yaml" id="frontmatter">\ntags: [report]\n</script></head><body><h1>Weekly report</h1><h2>Findings</h2><script>document.body.append("ran")</script></body></html>',
);

// M2/M3 fixtures
const plus = (n) => {
  const d = new Date();
  d.setDate(d.getDate() + n);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
};
const fence = "```";
put(
  "Preview.md",
  `---\ndate: ${TODAY}\n---\n# Preview\n\nSome **bold** text, a [[Gamma]] link and #todo/later/demo.\n\nInline $x^2$ math.\n\n- [ ] toggle me  [due:: ${TODAY}]\n\n${fence}mermaid\ngraph LR\n  A --> B\n${fence}\n\n<div id="plain"><b>HTML block</b></div>\n\n<div id="s"><!-- ox:scripts --></div>\n<script>document.getElementById("s").textContent = "ran"</script>\n\n![[Beta#Details]]\n`,
);
put("Todo.md", `# Todo\n- [ ] pay rent  [due:: ${plus(3)}]\n- [ ] renew passport  [start:: ${TODAY}] [due:: ${plus(30)}]\n`);
put("Tasks Board.md", `# Board\n\n${fence}tasks\nnot done\ndue on or before in 2 weeks\nsort by due\n${fence}\n`);
const timeline = /````markdown\n(```query[\s\S]*?)\n````/.exec(readFileSync(join(here, "../../docs/deadline-timeline.md"), "utf8"))[1];
put("Timeline.md", `---\ndate: ${TODAY}\n---\n# Timeline\n\n${timeline}\n`);
// The timeline plugin
put(
  "Deadlines/Plan.md",
  `# Plan\n- [ ] alpha milestone #proj/a  [start:: ${plus(-2)}]  [due:: ${plus(2)}]  [id:: alpha]\n- [ ] beta follow-up #proj/a  [due:: ${plus(6)}]  [dependsOn:: alpha]\n- [ ] overdue thing #proj/b  [due:: ${plus(-4)}]\n- [ ] far deadline #proj/b  [due:: ${plus(40)}]\n`,
);
put("Deadlines/Due Dates.md", `# Board\n\n${fence}timeline\npath includes Deadlines/Plan\nwindow 3 days before, 3 weeks after\n${fence}\n`);
const planLine = (n) => disk("Deadlines/Plan.md").split("\n")[n];

// ---------------------------------------------------------------------------------------------
// Harness

let failures = 0;
let passes = 0;
const log = (...a) => console.log(...a);
async function check(name, fn) {
  currentTest = name;
  try {
    await fn();
    passes++;
    log(`  ok    ${name}`);
  } catch (e) {
    failures++;
    log(`  FAIL  ${name}\n        ${e.message}`);
    if (process.env.OX_E2E_DEBUG) {
      const focus = await page.evaluate(() => `${document.activeElement?.tagName}.${document.activeElement?.className}`);
      log(`        focus: ${focus}; state: ${JSON.stringify(await state())}`);
      await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, `fail-${failures}.png`) });
    }
  }
}
function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function waitFor(fn, what, timeout = 4000) {
  const end = Date.now() + timeout;
  let last;
  while (Date.now() < end) {
    try {
      last = await fn();
      if (last) return last;
    } catch (e) {
      last = e;
    }
    await sleep(50);
  }
  throw new Error(`timed out waiting for ${what} (last: ${JSON.stringify(last)?.slice(0, 200)})`);
}

const server = spawn(OX, ["serve", vault, "--port", String(PORT), "--token", "e2e"], { stdio: ["ignore", "pipe", "pipe"] });
let serverOut = "";
server.stdout.on("data", (d) => (serverOut += d));
server.stderr.on("data", (d) => (serverOut += d));
await waitFor(() => serverOut.includes("serving at"), "ox serve to start", 10000);

const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--no-sandbox", "--window-size=1400,900"] });
const page = await browser.newPage();
await page.setViewport({ width: 1400, height: 900 });
const pageErrors = [];
let currentTest = "";
page.on("pageerror", (e) => {
  pageErrors.push(`${e.message} (during: ${currentTest})`);
  if (process.env.OX_E2E_DEBUG) log(`        pageerror during ${currentTest}: ${e.stack}`);
});
page.on("console", (m) => {
  if (m.type() !== "error") return;
  pageErrors.push(`${m.text()} (during: ${currentTest})`);
  if (process.env.OX_E2E_DEBUG) log(`        console.error during ${currentTest}: ${m.text()}\n${m.stackTrace().map((f) => `          at ${f.url}:${f.lineNumber}:${f.columnNumber}`).join("\n")}`);
});
await page.goto(`http://127.0.0.1:${PORT}/#token=e2e`);
await page.waitForSelector(".app");

const state = () =>
  page.evaluate(() => {
    const panes = [...document.querySelectorAll(".pane")].map((p) => ({
      id: p.dataset.leaf,
      active: p.classList.contains("active"),
      pinned: p.classList.contains("pinned"),
      tab: p.querySelector(".tab.active .tab-title")?.textContent ?? null,
    }));
    return { panes, active: panes.find((p) => p.active) ?? null, theme: document.documentElement.dataset.theme };
  });
const press = async (...keys) => {
  for (const k of keys) await page.keyboard.press(k);
};
const chord = async (mods, key) => {
  for (const m of mods) await page.keyboard.down(m);
  await page.keyboard.press(key);
  for (const m of [...mods].reverse()) await page.keyboard.up(m);
};
const type = (t) => page.keyboard.type(t, { delay: 5 });
const activeTab = async () => (await state()).active?.tab;
const waitTab = (title) => waitFor(async () => (await activeTab()) === title, `active tab ${title}`);
const pickerRows = () => page.$$eval(".picker-row .picker-label", (els) => els.map((e) => e.textContent));
const editorText = () => page.evaluate(() => document.querySelector(".pane.active .cm-content")?.innerText ?? "");
async function palette(text) {
  await chord(["Control"], "p");
  await page.waitForSelector(".picker-input");
  await type(text);
  await sleep(100);
  await press("Enter");
  await sleep(150);
}
/** Wait until the active pane's editor has focus (focus moves after a note finishes loading). */
const editorFocused = () =>
  waitFor(() => page.evaluate(() => !!document.activeElement?.closest(".pane.active .cm-editor")), "editor focus");
async function ex(command) {
  await editorFocused();
  await press("Escape");
  await type(":" + command);
  await press("Enter");
  await sleep(150);
}

log(`ox e2e against ${vault}`);

// ---------------------------------------------------------------------------------------------
// Tests

await check("default layout pins today's daily note, created from the template", async () => {
  const s = await waitFor(async () => {
    const s = await state();
    return s.panes.length === 2 && s.panes[0].tab === TODAY && s;
  }, "two panes with today's note");
  assert(s.panes[0].pinned, "left pane is pinned");
  assert(!s.panes[1].pinned, "right pane is not pinned");
  const text = disk(`Daily/${TODAY}.md`);
  assert(text.includes(`# ${TODAY}`) && text.includes(`date: ${TODAY}`), "template variables expanded");
});

await check("quick switcher opens a note by name in the unpinned pane", async () => {
  await chord(["Control"], "o");
  await page.waitForSelector(".picker-input");
  await type("alpha");
  await waitFor(async () => (await pickerRows())[0] === "Alpha", "Alpha first");
  await press("Enter");
  await waitTab("Alpha");
  const s = await state();
  assert(s.panes[0].tab === TODAY, "pinned pane still shows today");
  assert(!s.active.pinned, "opened in the unpinned pane");
});

await check("quick switcher matches aliases", async () => {
  await chord(["Control"], "o");
  await type("first proj");
  await waitFor(async () => (await pickerRows()).includes("First Project"), "alias row");
  await press("Escape");
});

await check("quick switcher jumps to a heading with note#heading", async () => {
  await chord(["Control"], "o");
  await type("beta#det");

  await waitFor(async () => (await pickerRows())[0] === "Details", "heading row");
  await press("Enter");
  await waitTab("Beta");
  await waitFor(() => page.evaluate(() => document.querySelector(".statusbar")?.textContent.includes("3:1")), "cursor on line 3");
});

await check("vim editing and :w save to disk", async () => {
  await editorFocused();
  await press("Escape", "G", "o");
  await type("Typed by vim");
  await ex("w");
  await waitFor(() => disk("Projects/Beta.md").includes("Typed by vim"), "Beta.md updated");
});

await check("wikilink completion after [[ (and autosave)", async () => {
  await press("o");
  await type("See [[gam");
  await page.waitForSelector(".cm-tooltip-autocomplete");
  await sleep(150); // completions ignore Enter for 75 ms after they appear
  await press("Enter", "Escape");
  await waitFor(() => disk("Projects/Beta.md").includes("See [[Gamma]]"), "completed link saved", 5000);
});

await check("follow link under cursor (Alt+Enter) and navigate back", async () => {
  await editorFocused();
  await chord(["Alt"], "Enter");
  await waitTab("Gamma");
  await chord(["Control", "Alt"], "ArrowLeft");
  await waitTab("Beta");
});

await check("split right duplicates the note into a new pane", async () => {
  const before = (await state()).panes.length;
  await chord(["Control"], "\\");
  await waitFor(async () => (await state()).panes.length === before + 1, "one more pane");
  assert((await activeTab()) === "Beta", "new pane shows Beta");
});

await check("imported Obsidian hotkey focuses the pane to the left", async () => {
  const s0 = await state();
  const i0 = s0.panes.findIndex((p) => p.active);
  await chord(["Alt"], "h");
  await waitFor(async () => (await state()).panes.findIndex((p) => p.active) === i0 - 1, "left neighbour active");
});

await check("notes opened from the pinned pane go elsewhere", async () => {
  await chord(["Alt"], "h");
  await chord(["Alt"], "h");
  await waitFor(async () => (await state()).active?.pinned, "pinned pane active");
  await chord(["Control"], "o");
  await type("gamma");
  await waitFor(async () => (await pickerRows())[0] === "Gamma", "Gamma row");
  await press("Enter");
  await waitTab("Gamma");
  const s = await state();
  assert(!s.active.pinned, "Gamma opened in an unpinned pane");
  assert(s.panes[0].tab === TODAY, "pinned pane unchanged");
});

await check("vimrc exmap runs Ox commands (:today, :dark)", async () => {
  await ex("today");
  await waitTab(TODAY);
  await ex("dark");
  await waitFor(async () => (await state()).theme === "dark", "dark theme");
});

await check("imported daily-notes hotkey goes to the previous daily note", async () => {
  await chord(["Control", "Alt"], "s");
  await waitTab("2026-11-24");
  await chord(["Control", "Alt"], "s");
  await waitTab("2026-11-20");
});

await check("rename updates links across the vault", async () => {
  await chord(["Control"], "o");
  await type("alpha");
  await waitFor(async () => (await pickerRows())[0] === "Alpha", "Alpha row");
  await press("Enter");
  await waitTab("Alpha");
  await palette("rename note");
  await page.waitForSelector(".prompt .picker-input");
  const v = await page.$eval(".prompt .picker-input", (el) => [el.value, el.selectionStart, el.selectionEnd]);
  assert(v[0] === "Projects/Alpha", `prompt shows the path (${v[0]})`);
  await type("Alpha Renamed");
  await press("Enter");
  await waitTab("Alpha Renamed");
  await waitFor(() => existsSync(join(vault, "Projects/Alpha Renamed.md")), "renamed file");
  assert(disk("Daily/2026-11-20.md").includes("[[Alpha Renamed]]"), "daily note link updated");
  assert(disk("Gamma.md").includes("[[Alpha Renamed]]"), "Gamma link updated");
  assert(disk("Projects/Beta.md").includes("Back to [[Alpha Renamed]]"), "Beta link updated");
});

await check("outline lists the active note's headings", async () => {
  const rows = await waitFor(async () => {
    const r = await page.$$eval(".outline-row", (els) => els.map((e) => e.textContent));
    return r.includes("Plans") && r;
  }, "outline rows");
  assert(rows.includes("Notes"), "Notes heading");
});

await check("external edits reload an open, unmodified note", async () => {
  await chord(["Control"], "o");
  await type("gamma");
  await waitFor(async () => (await pickerRows())[0] === "Gamma", "Gamma row");
  await press("Enter");
  await waitTab("Gamma");
  put("Gamma.md", "# Gamma\n\nEXTERNAL EDIT\n");
  await waitFor(async () => (await editorText()).includes("EXTERNAL EDIT"), "editor shows external edit");
});

await check("an external edit during unsaved typing shows a conflict, not data loss", async () => {
  await editorFocused();
  await press("Escape", "G", "o");
  await type("local words");
  put("Gamma.md", "# Gamma\n\nSECOND EXTERNAL EDIT\n");
  await page.waitForSelector(".banner.warn", { timeout: 4000 });
  assert((await editorText()).includes("local words"), "local text kept");
  await press("Escape");
  await palette("keep my version");
  await waitFor(() => disk("Gamma.md").includes("local words"), "kept version saved");
});

await check("HTML notes render sandboxed; scripts stay off without opt-in", async () => {
  await chord(["Control"], "o");
  await type("report");
  await waitFor(async () => (await pickerRows())[0]?.startsWith("report"), "report row");
  await press("Enter");
  const sandbox = await waitFor(() => page.$eval(".pane.active .html-frame", (f) => f.getAttribute("sandbox")), "iframe");
  assert(!sandbox.includes("allow-scripts"), `no scripts (${sandbox})`);
  assert(!sandbox.includes("allow-same-origin"), "no same-origin");
  await palette("toggle source view");
  await waitFor(async () => (await editorText()).includes("<!doctype html>"), "source view");
});

await check("file tree filter opens a file from the keyboard", async () => {
  await chord(["Control", "Shift"], "e");
  await page.waitForSelector(".filetree:focus");
  await press("/");
  await type("beta");
  await press("Enter");
  await waitTab("Beta");
});

await check("command palette lists commands with their hotkeys", async () => {
  await chord(["Control"], "p");
  await type("split right");
  const hint = await waitFor(() => page.$eval(".picker-row.selected .picker-hint", (e) => e.textContent), "hint");
  assert(hint.includes("\\"), `hotkey shown (${hint})`);
  await press("Escape");
});

await check("vim folding: zM folds sections, zR unfolds", async () => {
  await chord(["Control"], "o");
  await type("alpha renamed");
  await waitFor(async () => (await pickerRows())[0] === "Alpha Renamed", "Alpha Renamed row");
  await press("Enter");
  await waitTab("Alpha Renamed");
  await editorFocused();
  await press("Escape", "g", "g");
  await chord(["Shift"], "z");
  await type("M");
  await waitFor(() => page.$(".pane.active .cm-foldPlaceholder"), "fold placeholder");
  await type("zR");
  await waitFor(async () => !(await page.$(".pane.active .cm-foldPlaceholder")), "unfolded");
});

await check("insert template expands variables at the cursor", async () => {
  put("Templates/Meeting.md", "## Meeting {{date:YYYY}} about {{title}}\n");
  await sleep(300);
  await editorFocused();
  await press("Escape", "G", "o", "Escape");
  await palette("insert template");
  await waitFor(async () => (await pickerRows()).includes("Meeting"), "template row");
  await type("meeting");
  await press("Enter");
  await waitFor(() => disk("Projects/Alpha Renamed.md").includes(`## Meeting ${TODAY.slice(0, 4)} about Alpha Renamed`), "template text", 5000);
});

await check("new note from the palette goes next to the current note", async () => {
  await palette("new note");
  await page.waitForSelector(".prompt .picker-input");
  await type("Fresh idea");
  await press("Enter");
  await waitTab("Fresh idea");
  assert(existsSync(join(vault, "Projects/Fresh idea.md")), "created in Projects/");
});

await check("tabs: new tab, cycle and close", async () => {
  const leaf = (await state()).active.id;
  const count = () => page.$$eval(`[data-leaf="${leaf}"] .tab`, (t) => t.length);
  const n0 = await count();
  await chord(["Control"], "t");
  await waitFor(async () => (await count()) === n0 + 1, "tab added");
  await chord(["Control"], "Tab");
  await chord(["Control"], "w");
  await waitFor(async () => (await count()) === n0, "tab closed");
});

await check("move to trash closes the tab and keeps the file in .trash", async () => {
  await chord(["Control"], "o");
  await type("fresh idea");
  await waitFor(async () => (await pickerRows())[0] === "Fresh idea", "row");
  await press("Enter");
  await waitTab("Fresh idea");
  await palette("move note to trash");
  await waitFor(() => existsSync(join(vault, ".trash/Projects/Fresh idea.md")), "in .trash");
  assert(!existsSync(join(vault, "Projects/Fresh idea.md")), "gone from Projects");
  assert((await activeTab()) !== "Fresh idea", "tab closed");
});

await check("images open in an image view", async () => {
  put("Images/dot.png", Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==", "base64"));
  await sleep(400);
  await chord(["Control"], "o");
  await type("dot.png");
  await waitFor(async () => (await pickerRows())[0]?.includes("dot.png"), "image row");
  await press("Enter");
  await waitFor(() => page.$eval(".pane.active .image-view img", (i) => i.complete && i.naturalWidth === 1).catch(() => false), "image loaded");
});

await check("editing .ox/keymap.toml in Ox rebinds keys live", async () => {
  await palette("edit hotkeys");
  await waitTab("keymap.toml");
  await editorFocused();
  await press("Escape", "G", "o");
  await type('"theme:light" = ["Alt+Shift+L"]');
  await ex("w");
  await waitFor(() => disk(".ox/keymap.toml").includes("theme:light"), "keymap saved");
  await page.evaluate(() => (document.documentElement.dataset.theme = "dark"));
  await waitFor(async () => {
    await chord(["Alt", "Shift"], "l");
    return (await state()).theme === "light";
  }, "new binding works");
});

const openNote = async (q, title) => {
  await chord(["Control"], "o");
  await type(q);
  await waitFor(async () => (await pickerRows())[0] === title, `${title} row`);
  await press("Enter");
  await waitTab(title);
};
const rightTab = (name) =>
  page.evaluate((n) => [...document.querySelectorAll(".sidebar.right .side-tabs button")].find((b) => b.textContent === n).click(), name);

await check("live preview renders markup away from the cursor", async () => {
  await openNote("preview", "Preview");
  await page.waitForSelector(".pane.active .cm-ox-link");
  await page.waitForSelector(".pane.active .katex");
  await page.waitForSelector(".pane.active .cm-ox-checkbox");
  const text = await editorText();
  assert(!text.includes("**bold**"), "bold markers hidden");
  assert(!text.includes("[[Gamma]]"), "wikilink brackets hidden");
});

await check("Mermaid, HTML blocks (sandboxed, scripts only on opt-in) and embeds render", async () => {
  await page.waitForSelector(".pane.active .ox-mermaid svg", { timeout: 15000 });
  const frames = await waitFor(async () => {
    const f = await page.$$eval(".pane.active .cm-ox-html iframe", (fs) => fs.map((x) => x.getAttribute("sandbox")));
    return f.length === 2 && f;
  }, "two HTML frames");
  assert(!frames[0].includes("allow-scripts"), `plain block has no scripts (${frames[0]})`);
  assert(frames[1].includes("allow-scripts") && !frames[1].includes("allow-same-origin"), `opted-in block: ${frames[1]}`);
  await waitFor(() => page.$eval(".pane.active .cm-ox-embed", (e) => e.textContent.includes("Details")), "embedded section");
});

await check("clicking a checkbox in the editor completes the task", async () => {
  await page.click(".pane.active .cm-ox-checkbox");
  await waitFor(() => disk("Preview.md").includes(`- [x] toggle me  [due:: ${TODAY}]  [completion:: ${TODAY}]`), "task completed on disk", 5000);
});

await check("a tasks block lists tasks and completes them in their own note", async () => {
  await openNote("tasks board", "Tasks Board");
  await waitFor(() => page.$$eval(".pane.active .ox-task", (ts) => ts.some((t) => t.textContent.includes("pay rent"))), "pay rent listed");
  await page.evaluate(() =>
    [...document.querySelectorAll(".pane.active .ox-task")].find((t) => t.textContent.includes("pay rent")).querySelector(".ox-cb").click(),
  );
  await waitFor(() => disk("Todo.md").includes("- [x] pay rent"), "Todo.md updated");
  await waitFor(() => page.$$eval(".pane.active .ox-task", (ts) => !ts.some((t) => t.textContent.includes("pay rent"))), "list refreshed");
});

await check("the deadline timeline renders from a query block with a view script", async () => {
  await openNote("timeline", "Timeline");
  await page.waitForSelector(".pane.active iframe.ox-view-frame", { timeout: 8000 });
  const rows = await waitFor(
    async () => {
      for (const f of page.frames()) {
        const n = await f.evaluate(() => document.querySelectorAll(".dl-task").length).catch(() => 0);
        const chips = await f.evaluate(() => document.querySelectorAll(".dl-chip").length).catch(() => 0);
        if (n + chips > 0) return { n, chips };
      }
      return false;
    },
    "timeline rows",
    8000,
  );
  assert(rows.chips >= 1, `passport task shows as a later chip (${JSON.stringify(rows)})`);
});

await check("reading view and source view toggle", async () => {
  await openNote("preview", "Preview");
  await palette("toggle reading");
  await page.waitForSelector(".pane.active .ox-reading");
  await chord(["Control"], "e");
  await waitFor(async () => !(await page.$(".pane.active .ox-preview")), "source view");
  assert((await editorText()).includes("**bold**"), "source shows markup");
  await chord(["Control"], "e");
  await page.waitForSelector(".pane.active .ox-live");
});

await check("search pane finds text anywhere in words and opens results", async () => {
  await chord(["Control", "Shift"], "f");
  await type("ggle me");
  await waitFor(() => page.$$eval(".search-pane .pane-file-name", (fs) => fs.some((f) => f.textContent.includes("Preview"))), "Preview found");
  await openNote("gamma", "Gamma");
  await page.click(".search-pane .pane-line");
  await waitTab("Preview");
});

await check("search and replace across notes", async () => {
  await page.click(".search-pane .search-input");
  await chord(["Control"], "a");
  await type("renew passport");
  await waitFor(() => page.$$eval(".search-pane .pane-file-name", (fs) => fs.length === 1), "one result");
  await page.evaluate(() => [...document.querySelectorAll(".search-pane .btn")].find((b) => b.textContent.trim() === "Replace").click());
  const [find, repl] = await page.$$(".replace-box input:not([type])");
  await find.type("passport");
  await repl.type("visa");
  await page.evaluate(() => [...document.querySelectorAll(".replace-box .btn")].find((b) => b.textContent.includes("Replace all")).click());
  await page.waitForSelector(".prompt-buttons");
  await press("y");
  await waitFor(() => disk("Todo.md").includes("renew visa"), "replaced on disk");
});

await check("backlinks, graph and tags panes", async () => {
  await openNote("gamma", "Gamma");
  await rightTab("Backlinks");
  await waitFor(() => page.$$eval(".backlinks-pane .pane-file-name", (fs) => fs.some((f) => f.textContent.includes("Preview"))), "Preview links to Gamma");
  await rightTab("Graph");
  await waitFor(() => page.$$eval(".graph-node", (n) => n.length >= 2), "graph nodes");
  await rightTab("Tags");
  await waitFor(() => page.$$eval(".tag-name", (t) => t.some((x) => x.textContent === "#todo")), "tags listed");
  await rightTab("Outline");
});

await check("named workspaces save and load", async () => {
  const count = async () => (await state()).panes.length;
  const n0 = await count();
  await palette("save workspace as");
  await page.waitForSelector(".prompt .picker-input");
  await type("writing");
  await press("Enter");
  await chord(["Control"], "\\");
  await waitFor(async () => (await count()) === n0 + 1, "split");
  await palette("load workspace");
  await waitFor(async () => (await pickerRows()).includes("writing"), "workspace listed");
  await press("Enter");
  await waitFor(async () => (await count()) === n0, "layout restored");
});

const tlRows = () => page.$$eval(".pane.active .ox-timeline-block .tl-task .tl-text", (els) => els.map((e) => e.textContent));
const configToml = () => (existsSync(join(vault, ".ox/config.toml")) ? disk(".ox/config.toml") : "");
const settingRow = (name) =>
  page.evaluateHandle((n) => [...document.querySelectorAll(".setting-row")].find((r) => r.querySelector(".setting-name")?.textContent === n), name);

await check("a timeline block draws open tasks by due date, with later ones as chips", async () => {
  await openNote("due dates", "Due Dates");
  await waitFor(async () => (await tlRows()).length === 3, "three timeline rows", 8000);
  const rows = await tlRows();
  assert(rows.join("|") === "overdue thing|alpha milestone|beta follow-up", `rows: ${rows}`);
  const chips = await page.$$eval(".pane.active .ox-tl-chip", (els) => els.map((e) => e.textContent));
  assert(chips.length === 1 && chips[0].includes("far deadline"), `chips: ${chips}`);
  const late = await page.$eval(".pane.active .tl-task.lv-over .tl-badge", (e) => e.textContent);
  assert(late === "4d late", `badge: ${late}`);
  const blocked = await page.$$eval(".pane.active .tl-task.blocked .tl-text", (els) => els.map((e) => e.textContent));
  assert(blocked.join() === "beta follow-up", `blocked: ${blocked}`);
  assert(await page.$(".pane.active .tl-deps path"), "dependency arrow drawn");
});

await check("timeline keys move a due date, and Undo puts it back", async () => {
  await page.focus(".pane.active .ox-tl-frame");
  await press("j", "l");
  await waitFor(() => planLine(1).includes(`[due:: ${plus(3)}]`), "due +1 on disk");
  assert(planLine(1).includes(`[start:: ${plus(-2)}]`) && planLine(1).includes("[id:: alpha]"), `rest of the line kept: ${planLine(1)}`);
  await press("l");
  await waitFor(() => planLine(1).includes(`[due:: ${plus(4)}]`), "due +2 on disk");
  const undo = await waitFor(() => page.$$(".notice .btn").then((b) => (b.length === 1 ? b[0] : null)), "one Undo notice for both changes");
  await undo.click();
  await waitFor(() => planLine(1).includes(`[due:: ${plus(2)}]`), "due restored");
});

await check("dragging a bar's end moves the due date", async () => {
  const sel = '.pane.active .tl-task[data-key="Deadlines/Plan.md:1"] .tl-bar';
  await waitFor(() => page.$eval(sel, (b) => b.title.includes("→") && b.title.includes("5 days")), "alpha drawn as a five-day bar");
  const box = await (await page.$(sel)).boundingBox();
  const col = (box.width + 4) / 5;
  await page.mouse.move(box.x + box.width - 3, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 3 + col, box.y + box.height / 2, { steps: 4 });
  await page.mouse.move(box.x + box.width - 3 + 2 * col + 2, box.y + box.height / 2, { steps: 4 });
  await page.mouse.up();
  await waitFor(() => planLine(1).includes(`[due:: ${plus(4)}]`), "due moved two days by dragging");
  await sleep(200);
  assert(!(await page.$(".modal")), "a drag does not open the editor");
});

await check("the task editor changes fields in the line's own format", async () => {
  await waitFor(async () => (await tlRows()).includes("beta follow-up"), "beta drawn");
  await page.evaluate(() =>
    [...document.querySelectorAll(".pane.active .tl-task")].find((r) => r.textContent.includes("beta")).querySelector(".tl-text").click(),
  );
  await page.waitForSelector(".task-editor input.date-due");
  await page.click(".task-editor input.date-due");
  await type("+3d");
  await waitFor(() => page.$eval(".task-editor .line-preview", (e, v) => e.textContent.includes(v), `[due:: ${plus(9)}]`), "preview shows the new date");
  await press("Enter");
  await waitFor(() => planLine(2) === `- [ ] beta follow-up #proj/a  [due:: ${plus(9)}]  [dependsOn:: alpha]`, `saved (${planLine(2)})`);
  assert(!(await page.$(".modal")), "editor closed");
});

await check("Settings: switching the timeline plugin off shows the code; on draws it again", async () => {
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="plugins"]');
  await page.click('.plugin-row[data-plugin="timeline"] .switch');
  await waitFor(() => /\[plugins\.timeline\]\s*\nenabled = false/.test(configToml()), "enabled = false written");
  await press("Escape");
  await waitFor(async () => !(await page.$(".pane.active .ox-timeline-block")), "block gone");
  assert((await editorText()).includes("path includes Deadlines/Plan"), "the block's source shows");
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="plugins"]');
  await page.click('.plugin-row[data-plugin="timeline"] .switch');
  await waitFor(() => configToml().includes("enabled = true"), "enabled = true written");
  await press("Escape");
  await waitFor(async () => (await tlRows()).length === 3, "block drawn again", 6000);
  await sleep(600);
  const notices = await page.$$eval(".notice", (n) => n.map((x) => x.textContent));
  assert(!notices.some((n) => n.includes("Reloaded configuration")), `no reload notice for settings changes: ${notices}`);
});

await check("plugin options are saved to .ox/config.toml and apply at once", async () => {
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="plugin:timeline"]');
  const row = await settingRow("Further-out chips");
  const input = await row.$("input");
  await input.click();
  await chord(["Control"], "a");
  await type("0");
  await press("Enter");
  await waitFor(() => configToml().includes("later_chips = 0"), "later_chips written");
  await waitFor(async () => (await page.$$(".pane.active .ox-tl-chip")).length === 0, "chips gone");
  const reset = await (await settingRow("Further-out chips")).$(".setting-reset");
  await reset.click();
  await waitFor(() => !configToml().includes("later_chips"), "reset removes the key");
  await waitFor(async () => (await page.$$(".pane.active .ox-tl-chip")).length === 1, "chips back");
  await press("Escape");
});

await check("the Deadlines view opens in a tab with lanes, zoom and a filter", async () => {
  await palette("open deadlines view");
  await waitTab("Deadlines");
  await page.waitForSelector(".pane.active .ox-deadlines .tl-task", { timeout: 8000 });
  const lanes = await page.$$eval(".pane.active .ox-deadlines .tl-lane", (ls) => ls.map((l) => l.textContent));
  assert(lanes.includes("#proj/a") && lanes.includes("#proj/b"), `lanes: ${lanes}`);
  const before = await page.$eval(".pane.active .dl-range", (e) => e.textContent);
  await page.click('.pane.active [data-zoom="month"]');
  await waitFor(() => page.$eval('.pane.active [data-zoom="month"]', (b) => b.getAttribute("aria-pressed") === "true"), "months");
  await page.focus(".pane.active .ox-deadlines .ox-tl-frame");
  await press("]");
  await waitFor(async () => (await page.$eval(".pane.active .dl-range", (e) => e.textContent)) !== before, "range moved");
  await press("t");
  await page.click(".pane.active .dl-filter");
  await type("#proj/a");
  await waitFor(
    () =>
      page.$$eval(".pane.active .ox-deadlines .tl-task .tl-text", (els) => els.map((e) => e.textContent).sort().join("|") === "alpha milestone|beta follow-up"),
    "filtered to #proj/a",
  );
  await sleep(1800); // the workspace save is debounced
  const saved = JSON.stringify(JSON.parse(disk(".ox/workspace.json")).layout);
  assert(saved.includes('"path":"ox:timeline"') && saved.includes('"filter":"#proj/a"'), `view state saved: ${saved.slice(0, 300)}`);
});

await check("workspace layout survives a reload", async () => {
  await sleep(1800); // workspace saves are debounced
  const before = await state();
  await page.reload();
  await page.waitForSelector(".app");
  await waitFor(async () => (await state()).panes.length === before.panes.length, "same pane count");
  const after = await state();
  assert(after.panes[0].pinned && after.panes[0].tab === TODAY, "pinned daily note restored");
  assert(existsSync(join(vault, ".ox/workspace.json")), "workspace.json written");
});

await check("no errors in the page", async () => {
  const errors = pageErrors.filter((e) => !e.includes("frame is sandboxed")); // the sandbox blocking scripts is expected
  assert(errors.length === 0, errors.join("\n"));
});

// ---------------------------------------------------------------------------------------------

if (process.env.OX_E2E_SCREENSHOT) await page.screenshot({ path: process.env.OX_E2E_SCREENSHOT });
await browser.close();
server.kill();
if (!process.env.OX_E2E_KEEP) rmSync(vault, { recursive: true, force: true });
log(`\n${passes} passed, ${failures} failed`);
process.exit(failures ? 1 : 0);
