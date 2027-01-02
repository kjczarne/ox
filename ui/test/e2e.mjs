// End-to-end test: builds a throwaway vault, starts `ox serve` on it and drives the UI in
// headless Chrome with real key presses. Run `npm run build` and `cargo build` first, then
// `npm run e2e`. Set CHROME to the browser binary if it is not found automatically, and
// OX_BIN to use another ox binary.

import { execFile, execFileSync, spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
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
    "editor:focus-right": [{ modifiers: ["Alt"], key: "L" }, { modifiers: ["Ctrl", "Mod"], key: "L" }],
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
// For the review: open tasks left in an old daily note, a note to put things in, and a review
// done today (so none is due until the check makes one due).
put("Daily/2026-11-10.md", "# 2026-11-10\n\n## Tasks\n- [ ] oil the bicycle chain\n- [ ] an old idea to drop\n");
put("Projects/Home.md", "# Home\n\n## Tasks\n- [ ] fix the gate\n\n## Ideas\n");
put(".ox/review.toml", `last = "${TODAY}"\n`);
put("Projects/Alpha.md", "---\naliases: [First Project]\ntags: [project]\n---\n# Alpha\n\nLinks to [[Beta]] and [md](Beta.md).\n\n## Plans\nplan\n\n## Notes\nnotes\n");
put("Projects/Beta.md", "# Beta\n\n## Details\nBack to [[Alpha]]. ^block-1\n");
put("Gamma.md", "# Gamma\n\nLinks: [[Alpha]], [[report.html]]\n");
put("Checklist.md", "# Checklist\n\nBuy milk\n- bread\n- [ ] eggs\n");
// A table with rows and text tagged deeper, and one without tags.
put("Depth/Stock.md", "# Stock\n\nSummary.{d1}\n\n| Fruit | Count |\n|---|---|\n| figs | 3 |\n| dates | 2 |{d2}\n| limes | {sd3}5, bruised{e} |\n\n| Plain | Table |\n|---|---|\n| x | y |\n\nThe end.\n");
// Tagged only deeper than 1: untagged text, and text at depths 2 and 3.
put("Depth/Orchard.md", "# Orchard\n\n| Fruit | Count | Note |\n| --- | --: | --- |\n| figs | 3 | ripe |\n| dates | 2 | dry |{d2}\n| limes | 5 | sour |\n\nThe end.\n");
put("Depth/Ledger.md", "# Ledger\n\nSummary.{d1}\n\n| Item | Qty |\n| --- | --: |\n| figs | 3 |\n| dates | 2 |{d2}\n| limes | 5{d3} |\n\nThe end.\n");
put("Quick close.md", "# Quick close\n\nFirst line.\n");
put("Reopen me.md", "# Reopen me\n\nOne.\nTwo.\nThree.\n");
put("Depth/Brief.md", "# Brief\n\nThe gist. {sd2}Some colour.{e}\n\n{d3}\nDeep detail.\n\nThe end.\n");
put("Quarto/Talk.qmd", "---\ntitle: Talk\n---\n# Talk\n\nSome **bold** words and $x^2$.\n");
put("Quarto/Quarto index.md", "# Quarto index\n\nSlides: [[Talk]] and [[Talk.qmd|the qmd]].\n");
put(
  "Quarto/Syntax.md",
  '# Syntax {#sec-syntax}\n\n::: {.callout-tip title="Read this"}\nInside the tip.\n:::\n\n::: {}\nA plain div.\n:::\n\n![Growth by year](../Images/tall.svg){#fig-growth width=40}\n\n' +
    "As @fig-growth and [@fig-growth] show, in @sec-syntax. Press {{< kbd Ctrl-K >}}.\n\n```{mermaid}\n%%| fig-cap: Flow\ngraph LR; A-->B\n```\n\n{{< include _part.md >}}\n\nEnd.\n",
);
put("Quarto/_part.md", "Included words.\n");
put("Quarto/Site/_quarto.yml", "project:\n  type: website\n");
put("Quarto/Site/_variables.yml", "site:\n  name: Ox notes\n");
put("Quarto/Site/Post.qmd", "---\ntitle: Post\n---\n# Post\n\nWelcome to {{< var site.name >}}.\n\n::: {.panel-tabset}\n## R\n\nR words.\n\n## Python\n\nPython words.\n:::\n");
// Running Quarto: a `.qmd` with cells (outputs in `_Run.ipynb`), embeds of a cell by its label,
// and a notebook with saved outputs to export and convert.
put("Quarto/Run.qmd", "---\njupyter: oxtest\n---\n# Run\n\n```{python}\n#| label: fig-hello\nhello\n```\n\n```{python}\n#| eval: false\nnever\n```\n");
put("Quarto/Embeds.md", "# Embeds\n\n![[Run.qmd#^fig-hello]]\n\n{{< embed Run.qmd#fig-hello echo=true >}}\n");
const PNG_1PX = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
put(
  "Quarto/Convert.ipynb",
  JSON.stringify(
    {
      cells: [
        { cell_type: "markdown", id: "m1", metadata: {}, source: ["# Convert"] },
        { cell_type: "code", id: "c1", execution_count: 1, metadata: {}, source: ["#| label: fig-dot\n", "plot()"], outputs: [{ output_type: "display_data", metadata: {}, data: { "image/png": PNG_1PX, "text/plain": ["<Figure>"] } }] },
        { cell_type: "code", id: "c2", execution_count: 2, metadata: {}, source: ["#| echo: false\n", "hidden_code()"], outputs: [{ output_type: "stream", name: "stdout", text: ["shown output\n"] }] },
        { cell_type: "code", id: "c3", execution_count: 3, metadata: {}, source: ["fig"], outputs: [{ output_type: "display_data", metadata: {}, data: { "application/vnd.plotly.v1+json": { data: [{ type: "bar", y: [1, 3] }], layout: { height: 300 } }, "text/plain": ["Figure()"] } }] },
      ],
      metadata: { kernelspec: { name: "oxtest", display_name: "Test kernel", language: "python" } },
      nbformat: 4,
      nbformat_minor: 5,
    },
    null,
    1,
  ) + "\n",
);
put("Depth/Survey.3dmd", "# Survey\n\nThree candidates passed.{d1} Two were close calls.{d3}\n\n{d2}\nBatch details.\n\n{sd3}\nDeep one.\n\nDeep two.\n{e}\n\nThe end.\n");
// Notebooks: one written as Jupyter writes them (crates/ox-core/testdata), and a Plotly chart.
put("Reports/Growth report.ipynb", readFileSync(join(here, "../../crates/ox-core/testdata/notebooks/jupyter.ipynb"), "utf8"));
put("Field data.md", "# Field data\n\nUsed in [[Growth report]].\n");
put("Reports/Paired.md", "---\njupyter: oxtest\n---\n# Paired\n\nText first.\n\n```python\nhello\n```\n\n```bash\nnot run\n```\n\n```python\nfig\n```\n");
put(
  "Reports/Run me.ipynb",
  JSON.stringify(
    {
      cells: [
        { cell_type: "markdown", id: "r0", metadata: {}, source: ["# Run me"] },
        { cell_type: "code", execution_count: null, id: "r1", metadata: {}, outputs: [], source: ["hi"] },
        { cell_type: "code", execution_count: null, id: "r2", metadata: {}, outputs: [], source: ["1/0"] },
        { cell_type: "code", execution_count: null, id: "r3", metadata: {}, outputs: [], source: ["fig"] },
      ],
      metadata: {},
      nbformat: 4,
      nbformat_minor: 5,
    },
    null,
    1,
  ) + "\n",
);
put(
  "Reports/Chart.ipynb",
  JSON.stringify(
    {
      cells: [
        { cell_type: "markdown", id: "m1", metadata: {}, source: ["# Chart"] },
        {
          cell_type: "code",
          execution_count: 1,
          id: "c1",
          metadata: {},
          outputs: [{ data: { "application/vnd.plotly.v1+json": { data: [{ type: "bar", x: ["a", "b"], y: [1, 3] }], layout: { height: 300 } }, "text/html": ["<div>fallback</div>"] }, metadata: {}, output_type: "display_data" }],
          source: ["fig"],
        },
      ],
      metadata: {},
      nbformat: 4,
      nbformat_minor: 5,
    },
    null,
    1,
  ) + "\n",
);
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
const timeline = /````markdown\n(```query[\s\S]*?)\n````/.exec(readFileSync(join(here, "../../docs/src/examples/deadline-timeline-query.md"), "utf8"))[1];
put("Timeline.md", `---\ndate: ${TODAY}\n---\n# Timeline\n\n${timeline}\n`);
// The timeline plugin
put(
  "Deadlines/Plan.md",
  `# Plan\n- [ ] alpha milestone #proj/a  [start:: ${plus(-2)}]  [due:: ${plus(2)}]  [id:: alpha]\n- [ ] beta follow-up #proj/a  [due:: ${plus(6)}]  [dependsOn:: alpha]\n- [ ] overdue thing #proj/b  [due:: ${plus(-4)}]\n- [ ] far deadline #proj/b  [due:: ${plus(40)}]\n`,
);
put("Deadlines/Due Dates.md", `# Board\n\n${fence}timeline\npath includes Deadlines/Plan\nwindow 3 days before, 3 weeks after\n${fence}\n`);
const planLine = (n) => disk("Deadlines/Plan.md").split("\n")[n];
// Task dependencies (P20): a chain across two notes, a task outside it, and a board
put("Chain/Steps.md", `# Steps\n- [ ] gather data 🆔 gather 🛫 ${plus(1)} 📅 ${plus(3)}\n- [ ] analyse results ⛔ gather 🆔 analyse 🛫 ${plus(4)} 📅 ${plus(6)}\n- [ ] order parts 📅 ${plus(2)}\n`);
put("Chain/Findings.md", `# Findings\n- [ ] write up findings ⛔ analyse 🛫 ${plus(7)} 📅 ${plus(10)}\n`);
put("Moving/Moving Boxes.md", `---\n\nkanban-plugin: board\n\n---\n\n## To Do\n\n- [ ] pack boxes 🆔 pack\n- [ ] move house ⛔ pack\n\n\n## Done\n\n\n\n%% kanban:settings\n${fence}\n{"kanban-plugin":"board"}\n${fence}\n%%`);
const chainLine = (f, n) => disk(`Chain/${f}.md`).split("\n")[n];
// M4: tag registry, schemas, terminal settings
put(".ox/tags.yaml", "todo: Tasks\ntodo/later: Put off until later\nproject: Projects\nproj: Project tasks\ndaily: Daily notes\nreport: Reports\n");
put(
  ".ox/schemas/project.yaml",
  "type: object\nrequired: [status, owner]\nproperties:\n  status:\n    description: Where the project stands\n    enum: [planned, active, done]\n  owner:\n    type: string\n    description: Who runs it\n  budget: {type: number}\n",
);
// Databases (Obsidian Bases) and a Kanban board
put("Books/Dune.md", "---\nauthor: Frank Herbert\nyear: 1965\nrating: 5\nread: true\n---\n# Dune\n");
put("Books/Emma.md", "---\nauthor: Jane Austen\nyear: 1815\nrating: 4\nread: false\n---\n# Emma\n");
put(
  "Wide shelf.base",
  'filters:\n  and:\n    - file.inFolder("Books")\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - author\n      - year\n      - rating\n      - read\n    columnSize:\n      file.name: 300\n      note.author: 400\n      note.year: 400\n      note.rating: 400\n      note.read: 400\n',
);
put("Books/Ubik.md", "---\nauthor: Philip K. Dick\nyear: 1969\nrating: 4\nread: true\n---\n# Ubik\n");
put(
  "Books/Books.base",
  'filters:\n  and:\n    - file.inFolder("Books")\n    - file.ext == "md"\nformulas:\n  age: 2026 - year\nproperties:\n  note.author:\n    displayName: Author\nviews:\n  - type: table\n    name: Table\n    order: [file.name, author, year, formula.age, read]\n    sort:\n      - property: year\n        direction: DESC\n  - type: cards\n    name: Cards\n    order: [file.name, author]\n',
);
put("Reading.md", `# Reading\n\n${fence}base\nfilters: 'file.inFolder("Books") && rating >= 5'\nviews:\n  - type: table\n    name: Best\n    order: [file.name, rating]\n${fence}\n\n![[Books.base#Cards]]\n`);
const BOARD = `---\n\nkanban-plugin: board\n\n---\n\n## To Do\n\n- [ ] Draft the plan  [due:: ${plus(3)}]\n- [ ] Ask Ann\n\n\n## Doing\n\n\n\n## Done\n\n**Complete**\n- [x] Kick-off  [completion:: ${plus(-2)}]\n\n\n\n\n%% kanban:settings\n${fence}\n{"kanban-plugin":"board","list-collapse":[false,false,false]}\n${fence}\n%%`;
put("Boards/Plan Board.md", BOARD);

// A pretend Ollama for the agent chat: it reads a note with a tool, then answers; asked to
// write, it calls write_note (which Ox asks the user about).
const ollamaCalls = [];
const ollama = createServer((req, res) => {
  let body = "";
  req.on("data", (d) => (body += d));
  req.on("end", () => {
    if (req.url === "/api/tags") {
      res.writeHead(200, { "Content-Type": "application/json" });
      return res.end(JSON.stringify({ models: [{ name: "fake:1b" }] }));
    }
    const msg = JSON.parse(body);
    ollamaCalls.push(msg);
    const last = msg.messages[msg.messages.length - 1];
    const line = (m, done, more = {}) => JSON.stringify({ model: "fake:1b", message: { role: "assistant", ...m }, done, ...more }) + "\n";
    res.writeHead(200, { "Content-Type": "application/x-ndjson" });
    if (last.role === "user" && /^Stop short/.test(last.content)) {
      // The model's runner dies partway: the stream ends without `done`.
      res.write(line({ content: "", thinking: "Let me think about" }, false));
      setTimeout(() => res.end(), 50);
    } else if (last.role === "user" && /^Run long/.test(last.content)) {
      // Generation stops at the end of the context window.
      res.write(line({ content: "A long answer that" }, false));
      setTimeout(() => res.end(line({ content: "" }, true, { done_reason: "length", prompt_eval_count: 3000, eval_count: 1096 })), 50);
    } else if (last.role === "user" && /^Answer slowly/.test(last.content)) {
      // A slow answer, in three parts over three seconds (long enough to reload the page).
      res.write(line({ content: "Part one. " }, false));
      setTimeout(() => res.write(line({ content: "Part two. " }, false)), 1500);
      setTimeout(() => res.end(line({ content: "The end." }, true, { done_reason: "stop" })), 3000);
    } else if (last.role === "user" && /write/i.test(last.content)) {
      res.end(line({ content: "", tool_calls: [{ function: { name: "write_note", arguments: { path: "Agent/Reply.md", content: "Hi from the agent\n" } } }] }, true));
    } else if (last.role === "user") {
      res.end(line({ content: "", tool_calls: [{ function: { name: "read_note", arguments: { path: "Gamma" } } }] }, true));
    } else {
      res.write(line({ content: "Gamma links to " }, false));
      setTimeout(() => res.end(line({ content: last.content.includes("Gamma") ? "[[Gamma]], as read." : "done." }, true)), 50);
    }
  });
});
await new Promise((r) => ollama.listen(0, "127.0.0.1", r));

// A pretend Syncthing (its REST API, as crates/ox-core/src/syncthing.rs calls it): the vault is
// its folder "vault", shared with a phone that is online. Its API key is "e2e-key".
const stCalls = [];
const stState = { state: "idle", needTotalItems: 0, needBytes: 0, globalBytes: 4096, inSyncBytes: 4096 };
const syncthing = createServer((req, res) => {
  stCalls.push(`${req.method} ${req.url}`);
  const answer = (code, v) => {
    res.writeHead(code, { "Content-Type": "application/json" });
    res.end(typeof v === "string" ? v : JSON.stringify(v));
  };
  if (req.headers["x-api-key"] !== "e2e-key") return answer(403, "CSRF Error");
  const path = req.url.split("?")[0];
  if (path === "/rest/system/status") return answer(200, { myID: "ME", tilde: "/nowhere" });
  if (path === "/rest/config/folders") return answer(200, [{ id: "vault", label: "Vault", path: realpathSync(vault), paused: false, devices: [{ deviceID: "ME" }, { deviceID: "PHONE" }] }]);
  if (path === "/rest/db/status") return answer(200, stState);
  if (path === "/rest/system/connections") return answer(200, { connections: { PHONE: { connected: true, paused: false } } });
  if (path === "/rest/db/completion") return answer(200, { completion: 100, needBytes: 0, needItems: 0 });
  if (path === "/rest/db/scan" && req.method === "POST") return answer(200, "");
  answer(404, "not found");
});
await new Promise((r) => syncthing.listen(0, "127.0.0.1", r));

// A pretend GitHub (its GraphQL API, as crates/ox-core/src/github/ calls it): the organisation
// an-org's project 5, with a status, a priority, hours, a due date and a sprint. Its token is
// "e2e-gh". It keeps every call, and mutations change the items as GitHub would.
const ghCalls = [];
const monday = (() => {
  const d = new Date();
  return plus(-((d.getDay() + 6) % 7));
})();
const ghFields = [
  { __typename: "ProjectV2Field", id: "F_title", name: "Title", dataType: "TITLE" },
  { __typename: "ProjectV2Field", id: "F_who", name: "Assignees", dataType: "ASSIGNEES" },
  { __typename: "ProjectV2SingleSelectField", id: "F_status", name: "Status", dataType: "SINGLE_SELECT", options: [{ id: "o_todo", name: "Todo" }, { id: "o_ip", name: "In Progress" }, { id: "o_done", name: "Done" }] },
  { __typename: "ProjectV2SingleSelectField", id: "F_prio", name: "Priority", dataType: "SINGLE_SELECT", options: [{ id: "p0", name: "P0" }, { id: "p1", name: "P1" }, { id: "p2", name: "P2" }] },
  { __typename: "ProjectV2Field", id: "F_hours", name: "Hours", dataType: "NUMBER" },
  { __typename: "ProjectV2Field", id: "F_due", name: "Due", dataType: "DATE" },
  { __typename: "ProjectV2IterationField", id: "F_sprint", name: "Sprint", dataType: "ITERATION", configuration: { iterations: [{ id: "it1", title: "Sprint 1", startDate: monday, duration: 14 }], completedIterations: [] } },
];
const ghSelect = (field, name, optionId) => ({ __typename: "ProjectV2ItemFieldSingleSelectValue", name, optionId, field: { name: field } });
const ghIssue = (id, n, title, login, values) => ({
  id,
  type: "ISSUE",
  isArchived: false,
  updatedAt: `${TODAY}T08:00:00Z`,
  fieldValues: { nodes: [{ __typename: "ProjectV2ItemFieldTextValue", text: title, field: { name: "Title" } }, ...values] },
  content: { __typename: "Issue", id: `I_${n}`, number: n, title, url: `https://github.com/an-org/app/issues/${n}`, state: "OPEN", repository: { nameWithOwner: "an-org/app" }, assignees: { nodes: login ? [{ login }] : [] }, labels: { nodes: [] } },
});
const ghItems = [
  ghIssue("PVTI_12", 12, "Fix the login", "ann-gh", [
    ghSelect("Status", "In Progress", "o_ip"),
    ghSelect("Priority", "P1", "p1"),
    { __typename: "ProjectV2ItemFieldNumberValue", number: 4, field: { name: "Hours" } },
    { __typename: "ProjectV2ItemFieldDateValue", date: plus(3), field: { name: "Due" } },
    { __typename: "ProjectV2ItemFieldIterationValue", title: "Sprint 1", iterationId: "it1", startDate: monday, duration: 14, field: { name: "Sprint" } },
  ]),
  ghIssue("PVTI_14", 14, "Update the docs", "bo-gh", [ghSelect("Status", "In Progress", "o_ip"), { __typename: "ProjectV2ItemFieldNumberValue", number: 3, field: { name: "Hours" } }, { __typename: "ProjectV2ItemFieldDateValue", date: plus(5), field: { name: "Due" } }]),
  { id: "PVTI_20", type: "DRAFT_ISSUE", isArchived: false, updatedAt: `${TODAY}T09:00:00Z`, fieldValues: { nodes: [ghSelect("Status", "Todo", "o_todo")] }, content: { __typename: "DraftIssue", id: "DI_20", title: "Write the plan", assignees: { nodes: [] } } },
];
const github = createServer((req, res) => {
  let body = "";
  req.on("data", (d) => (body += d));
  req.on("end", () => {
    const answer = (code, v) => {
      res.writeHead(code, { "Content-Type": "application/json" });
      res.end(JSON.stringify(v));
    };
    const call = { method: req.method, url: req.url, body: body ? JSON.parse(body) : null };
    ghCalls.push(call);
    if (req.headers.authorization !== "Bearer e2e-gh") return answer(401, { message: "Bad credentials" });
    if (req.url !== "/graphql") return answer(404, { message: "Not Found" });
    const q = call.body.query;
    const vars = call.body.variables ?? {};
    if (q.includes("repositoryOwner")) return answer(200, { data: { repositoryOwner: { __typename: "Organization" } } });
    if (q.includes("projectV2(number")) {
      if (vars.n !== 5) return answer(200, { data: { organization: { projectV2: null } } });
      const proj = { id: "PVT_5", title: "Roadmap", url: "https://github.com/orgs/an-org/projects/5", fields: { nodes: ghFields } };
      if (q.includes("items(")) proj.items = { pageInfo: { hasNextPage: false, endCursor: null }, nodes: ghItems };
      return answer(200, { data: { organization: { projectV2: proj } } });
    }
    if (q.includes("node(id")) return answer(200, { data: { node: ghItems.find((i) => i.id === vars.id) ?? null } });
    if (q.includes("updateProjectV2ItemFieldValue")) {
      const field = ghFields.find((f) => f.id === vars.f);
      const item = ghItems.find((i) => i.id === vars.i);
      const opt = field.options?.find((o) => o.id === vars.v.singleSelectOptionId);
      if (!field || !item || !opt) return answer(200, { errors: [{ message: "the pretend GitHub only changes single-select fields" }] });
      item.fieldValues.nodes = [...item.fieldValues.nodes.filter((n) => n.field.name !== field.name), ghSelect(field.name, opt.name, opt.id)];
      item.updatedAt = new Date().toISOString();
      return answer(200, { data: { updateProjectV2ItemFieldValue: { projectV2Item: { id: item.id } } } });
    }
    answer(200, { errors: [{ message: `the pretend GitHub has no answer to ${q.slice(0, 80)}` }] });
  });
});
await new Promise((r) => github.listen(0, "127.0.0.1", r));
const ghMutations = () => ghCalls.filter((c) => c.body?.query?.trim().startsWith("mutation"));

// Calendars as Outlook and Google publish them: what is served at /work.ics, and with what status.
const icsServed = { status: 200, body: "" };
const icsServer = createServer((req, res) => {
  if (req.url.startsWith("/sign-in")) {
    res.writeHead(200, { "Content-Type": "text/html" });
    return res.end("<!doctype html><title>Sign in</title>");
  }
  res.writeHead(icsServed.status, { "Content-Type": "text/calendar" });
  res.end(icsServed.body);
});
await new Promise((r) => icsServer.listen(0, "127.0.0.1", r));

// This computer's settings (where Syncthing's key goes) and Syncthing's own (none) are kept
// out of the user's home.
const xdgDir = mkdtempSync(join(tmpdir(), "ox-e2e-xdg-"));
const deviceToml = () => (existsSync(join(xdgDir, "config/ox/device.toml")) ? readFileSync(join(xdgDir, "config/ox/device.toml"), "utf8") : "");
// Whether bubblewrap can make a sandbox here, for notes-only conversations with a harness (P21).
const hasBwrap = spawnSync("bwrap", ["--bind", "/", "/", "--dev", "/dev", "--unshare-pid", "--proc", "/proc", "--", "true"]).status === 0;
// A harness for the Agent panel on this computer: Ox's own stand-in ACP agent (`ox test-acp`).
mkdirSync(join(xdgDir, "config/ox"), { recursive: true });
// GitHub's address and token on this computer, written before the plugin is switched on, so the
// first pull goes to the pretend GitHub and never to github.com.
writeFileSync(
  join(xdgDir, "config/ox/device.toml"),
  `[plugins.agent.agents.stand-in]\nname = "Stand-in"\ncommand = ${JSON.stringify(OX)}\nargs = ["test-acp"]\n\n[plugins.github]\napi = "http://127.0.0.1:${github.address().port}"\ntoken = "e2e-gh"\n`,
);
put("Agent/ACP target.md", "# ACP target\n\nA line.\n");
// Notes-only conversations (P21): a note to give the agent, and one it must never see.
put("Scoped/Scope brief.md", "# Scope brief\n\nThe brief says the heron flies at dawn.\n");
put("Scoped/Launch secret.md", "# Launch secret\n\nThe launch code is quetzal-4321.\n");
put("Scoped/Scope extra.md", "# Scope extra\n\nOpened from outside.\n");
// Two notes Syncthing could not reconcile: one with its note, one whose note is gone.
put("Synced/Shared.md", "# Shared\n\nThe quokka meeting is on Monday.\n\nBring the slides.\n");
put("Synced/Shared.sync-conflict-20261202-102644-EHZ6OV2.md", "# Shared\n\nThe quokka meeting is on Tuesday.\n\nBring the slides.\n");
put("Synced/Gone.sync-conflict-20261201-090000-EHZ6OV2.md", "# Gone\n\nOnly the copy is left.\n");
// Banners: a tall image (so the crop has room to move) and a note with it across the top.
put("Images/tall.svg", '<svg xmlns="http://www.w3.org/2000/svg" width="400" height="800"><rect width="400" height="400" fill="#c33"/><rect y="400" width="400" height="400" fill="#33c"/></svg>');
put("Banner note.md", '---\nbanner: "![[tall.svg]]"\nbanner_y: 0.5\n---\n# Banner note\n\nUnder the banner.\n');
// Pasted images go beside the note (Obsidian's "./"); a note to paste into.
put(".obsidian/app.json", JSON.stringify({ attachmentFolderPath: "./" }));
put("Clips/Paste board.md", "# Paste board\n\nFirst line.\n");
// Tables: a ragged one to edit in place, one wider than the note, one to change from its text.
put("Tables/Groceries.md", "# Groceries\n\nWhat to buy.\n\n|Item|Qty|Note|\n|:-|-:|-|\n|apples|3|red|\n|pears||ripe|\n\nThat is all.\n");
const wideCols = Array.from({ length: 14 }, (_, i) => `Column ${i + 1}`);
put("Tables/Wide table.md", `# Wide table\n\n| ${wideCols.join(" | ")} |\n| ${wideCols.map(() => "---").join(" | ")} |\n| ${wideCols.map((c) => `the value of ${c}`).join(" | ")} |\n\nA line after the table, ${"long enough to wrap onto a second line in the note, ".repeat(4)}\n`);
put("Tables/From text.md", "# From text\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\nEnd.\n");
// A note long enough to scroll, with callouts drawn as blocks along the way.
put("Long read.md", `# Long read\n\n${Array.from({ length: 80 }, (_, i) => `## Part ${i + 1}\n\nThe text of part ${i + 1}, ${"long enough to wrap onto a second line at most widths, ".repeat(3)}\n${i % 10 === 9 ? "\n> [!note] A callout\n> Drawn as a block.\n" : ""}`).join("\n")}`);
// For Git: a note to change in two places, and .git left out of Syncthing (else both warn).
// A daily note's shape: rendered task blocks, then a heading over a list of tasks.
put("Stacked.md", `# Stacked\n\n## Due\n\n${"```"}tasks\nnot done\npath includes Todo\n${"```"}\n\n### Also\n\n${"```"}tasks\nnot done\npath includes Todo\n${"```"}\n\n### Chores\n\n- [ ] one\n- [ ] two\n    - [ ] three\n    - [ ] four\n- [ ] five\n`);
put("Link clicks.md", "First line.\n\n[[Link target]]\n\n[site](https://example.org)\n\n[[#Lower]]\n\n```tasks\npath includes Link target\n```\n\n## Lower\n\nEnd.\n");
put("Link target.md", "# Link target\n\n- [ ] see [[Link clicks]]\n");
put("GitNote.md", "# Git note\n\nThe meeting is at noon.\n\nAgenda follows.\n");
put(".stignore", ".git\n");
const exportDir = mkdtempSync(join(tmpdir(), "ox-e2e-export-"));
// Quarto: a stand-in that writes down its arguments and says what it made, as Quarto does.
const quartoDir = mkdtempSync(join(tmpdir(), "ox-e2e-quarto-"));
const fakeQuarto = join(quartoDir, "quarto");
writeFileSync(
  fakeQuarto,
  '#!/bin/sh\nprintf \'%s\\n\' "$*" > quarto-args.txt\nlast=""\nfor a in "$@"; do last="$a"; done\nif [ "$last" = render ]; then mkdir -p _site; echo x > _site/index.html; echo "Output created: _site/index.html" >&2\nelse out="${last%.*}.html"; echo x > "$out"; echo "Output created: $out" >&2; fi\n',
);
chmodSync(fakeQuarto, 0o755);
// The Lint plugin: a stand-in for markdownlint-cli2 that prints its kind of lines (MD018, a
// heading without the space after its #) for `:path` and `folder/**/*.md`, and fixes with --fix.
const fakeLint = join(quartoDir, "mdlint");
writeFileSync(
  fakeLint,
  `#!/bin/sh
echo "markdownlint-cli2 v0.0.0 (a stand-in)"
fix=""
found=0
for a in "$@"; do [ "$a" = --fix ] && fix=1; done
lint() {
  if [ -n "$fix" ]; then sed -i 's/^#\\([^# ]\\)/# \\1/' "$1"; return; fi
  awk -v f="$1" '/^#[^# ]/ { printf "%s:%d:1 error MD018/no-missing-space-atx No space after hash on atx style heading [Context: \\"%s\\"]\\n", f, NR, $0; bad = 1 } END { exit bad }' "$1" >&2 || found=1
}
for a in "$@"; do
  case "$a" in
    --fix) ;;
    :*) lint "\${a#:}" ;;
    */\\*\\*/\\*.md) for f in "\${a%/\\*\\*/\\*.md}"/*.md; do lint "$f"; done ;;
  esac
done
echo "Summary: done"
exit $found
`,
);
chmodSync(fakeLint, 0o755);
put(
  ".ox/config.toml",
  `[plugins.terminal]\nshell = "/bin/sh"\nclaude_command = "echo claude-would-start-here"\n\n[plugins.agent]\nurl = "http://127.0.0.1:${ollama.address().port}"\nmodel = "fake:1b"\n\n[plugins.export]\nfolder = "${exportDir}"\n\n[plugins.templates]\nfolder_templates = "People = Templates/Person"\n\n[plugins.sendto]\nallowed = "pandoc\\nfake"\n\n[plugins.sendto.programs.fake]\ncommand = "sh"\nargs = ["-c", "printf '%s\\\\n' \\"$@\\" > sent-args.txt; echo made > made.txt; echo sent", "sh"]\n\n[plugins.quarto]\ncommand = "${fakeQuarto}"\n\n[plugins.lint]\ncommand = "${fakeLint}"\n\n[citations]\nlibrary = "refs.json"\nzotero = "off"\nnotes_folder = "Literature"\n\n[links]\nid_key = "id"\nproperty_keys = ["derived_from", "subjects"]\n\n[plugins.github]\n\n[[plugins.github.projects]]\nowner = "an-org"\nnumber = 5\ndue = "Due"\niteration = "Sprint"\npriority = { field = "Priority", P0 = "highest", P1 = "high", P2 = "medium" }\nestimate = { field = "Hours" }\n\n[people."Ann Lee"]\ngithub = "ann-gh"\nteam = "Platform"\ncapacity = "20h"\n\n[people."Bo Chen"]\ngithub = "bo-gh"\nteam = "Platform"\n`,
);
// Links by ID and typed links in the frontmatter (OX-139, OX-140): invented samples and a run.
put("Samples/Sample B7.md", "---\nid: SMP-01JD7\ntitle: Sample B7 of the trial\nderived_from: [SMP-01JD6]\n---\n# Sample B7\n");
put("Samples/Sample B6.md", '---\nid: SMP-01JD6\nrelated: "[[Linked from front]]"\n---\n# Sample B6\n');
put("Linked from front.md", "# Linked from front\n");
put("Assays/Run one.md", "---\nsubjects:\n  - {ref: SMP-01JD7, role: sample}\n---\n# Run one\n\nMeasured [[SMP-01JD7]] and [[SMP-01JD6|the parent]].\n");
// Schemas one folder down (OX-144): `lot/1.yaml` and `lot/2.yaml` are `lot@1` and `lot@2`.
put(".ox/schemas/lot/1.yaml", "type: object\nrequired: [batch]\n");
put(".ox/schemas/lot/2.yaml", "type: object\nrequired: [batch, site]\n");
put("Lots/Lot eight.md", "---\nkind: lot@1\nbatch: B8\n---\n# Lot eight\n\nSee #nonsense/lot here.\n");
put("Lots/Lot nine.md", "---\nkind: lot@2\nbatch: B9\n---\n# Lot nine\n");
// Send to: options for a fake program (sh, which writes down its arguments).
put("Send/Send Me.md", '---\nfake:\n  to: revealjs\n  V: {theme: white}\n  title: "${this.stem}"\n  o: made.txt\n---\n# Slides to send\n');
// A note that leaves out Quarto and the linter (offered for every note): nothing to send it to.
put("Send/Kept Back.md", "---\nquarto: false\nlint: false\n---\n# Kept back\n");
// The Lint plugin: a heading without its space, for the stand-in linter.
put("Lint/Rough draft.md", "# Rough draft\n\n#no-space heading\nSome text.\n");
put("Templates/Person.md", "---\ntags: [person]\n---\n# {{title}}\n\nMet on {{date}}.\n");
put("Templates/Standup.md", "## Standup with {{prompt:Who?|the team}}\n- {{cursor}}\n");
// A template with logic (Jinja): a choice, a question only some answers lead to, and lookups.
put(
  "Templates/Triage.md",
  '---\nox-template: jinja\ntags: [triage]\n---\n# {{ title }}\n{% set kind = choose(["Bug", "Idea"], question="Kind of issue?") %}\nKind: {{ kind }}\n{% if kind == "Bug" %}\nSteps: {{ prompt("Steps to reproduce?", "none") }}\n{% endif %}\nLead: {{ note("Triage/Board").lead }}\n{% for t in tasks("not done\\npath includes Triage/Board") %}\n- {{ t.description }}\n{% endfor %}\n{{ cursor() }}\n',
);
put("Templates/Broken.md", "---\nox-template: jinja\n---\n# {{ title }}\n{% if %}\n");
put("Triage/Board.md", "---\nlead: Bo\n---\n- [ ] Fix the login\n- [x] Old one\n");
put("Export Me.md", "# Export Me\n\nSee [[Gamma]] and ==this==.\n\n> [!note] Box\n> Inside\n\nMaths $x^2$ here.\n\n```timeline\npath includes Deadlines/Plan\n```\n\n```tasks\nnot done\npath includes Todo\n```\n");
put("Checks.md", "---\nkind: project\nstatus: paused\n---\n# Checks\n\nSee #nonsense/x here.\n");
// A reference library (CSL JSON; Zotero is off) and a note citing it both ways.
put(
  "refs.json",
  JSON.stringify([
    { id: "smith2020", type: "article-journal", title: "Deep learning for proteins", author: [{ family: "Smith", given: "Ann" }, { family: "Jones", given: "Bo" }], issued: { "date-parts": [[2020]] }, "container-title": "Nature", abstract: "Proteins, learned deeply." },
    { id: "doe2021", type: "book", title: "A book", author: [{ family: "Doe", given: "Cy" }], issued: { "date-parts": [[2021]] }, publisher: "MIT Press" },
  ]),
);
put("Cites.md", "# Cites\n\nAs shown [@smith2020, p. 3]. See [[@doe2021]] and [@nobody].\n\nMore:\n");

// ---------------------------------------------------------------------------------------------
// Harness

let failures = 0;
let passes = 0;
const log = (...a) => console.log(...a);
/** OX_E2E_ONLY: a pattern for the names of the checks to run, while working on them. */
const only = process.env.OX_E2E_ONLY ? new RegExp(process.env.OX_E2E_ONLY) : null;
async function check(name, fn) {
  if (only && !only.test(name)) return;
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
      const said = serverOut.slice(serverSeen).split("\n").filter((l) => l.startsWith("ox:")).slice(-10);
      if (said.length) log(`        the server said:\n${said.map((l) => `          ${l}`).join("\n")}`);
      await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, `fail-${failures}.png`) });
    }
    // A check that fails at phone size must not leave the ones after it there.
    if ((page.viewport()?.width ?? 1400) < 1000) await page.setViewport({ width: 1400, height: 900 }).catch(() => {});
  }
  // A panic in one of the server's threads (the watcher's, say) fails no check by itself, and
  // the checks that fail later would not say why: name the check it came during.
  const panics = serverOut.slice(serverSeen).split("\n").filter((l) => l.includes("panicked"));
  if (panics.length) log(`        the server panicked during this check:\n${panics.map((l) => `          ${l}`).join("\n")}`);
  serverSeen = serverOut.length;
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

// A Jupyter kernel for the notebook tests: `ox test-kernel` (echoes code, `1/0` fails, `fig`
// shows a Plotly chart), found through JUPYTER_PATH as Jupyter finds kernels.
const jupyterDir = mkdtempSync(join(tmpdir(), "ox-e2e-jupyter-"));
mkdirSync(join(jupyterDir, "kernels/oxtest"), { recursive: true });
writeFileSync(join(jupyterDir, "kernels/oxtest/kernel.json"), JSON.stringify({ argv: [OX, "test-kernel", "{connection_file}"], display_name: "Test kernel", language: "python" }));
// And one that speaks ipywidgets: `widgets` shows a slider printing into an Output widget,
// `html` an HTML widget with a script in it, `anywidget` a counter button.
mkdirSync(join(jupyterDir, "kernels/oxwidgets"), { recursive: true });
writeFileSync(join(jupyterDir, "kernels/oxwidgets/kernel.json"), JSON.stringify({ argv: [OX, "test-kernel", "--widgets", "{connection_file}"], display_name: "Widget kernel", language: "python" }));
const server = spawn(OX, ["serve", vault, "--port", String(PORT), "--token", "e2e"], { stdio: ["ignore", "pipe", "pipe"], env: { ...process.env, JUPYTER_PATH: jupyterDir, XDG_CONFIG_HOME: join(xdgDir, "config"), XDG_STATE_HOME: join(xdgDir, "state"), STHOMEDIR: "", STCONFDIR: "" } });
let serverOut = "";
let serverSeen = 0;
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
// A crashed page fails every check after it: say where it went.
page.on("error", (e) => {
  pageErrors.push(`the page crashed: ${e.message} (during: ${currentTest})`);
  log(`        the page crashed during ${currentTest}: ${e.message}`);
});
page.on("console", (m) => {
  if (m.type() !== "error") return;
  pageErrors.push(`${m.text()} (during: ${currentTest})`);
  if (process.env.OX_E2E_DEBUG) log(`        console.error during ${currentTest}: ${m.text()}\n${m.stackTrace().map((f) => `          at ${f.url}:${f.lineNumber}:${f.columnNumber}`).join("\n")}`);
});
// A check can hold back the replies to reads of notes for a while (window.__oxHoldReads, in ms),
// to act while one is in flight; window.__oxHeld counts those held. The client makes its socket
// as the page loads, so this goes in first.
await page.evaluateOnNewDocument(() => {
  window.__oxHeld = 0;
  Object.defineProperty(WebSocket.prototype, "onmessage", {
    configurable: true,
    set(fn) {
      if (!fn) return;
      this.addEventListener("message", (m) => {
        const ms = window.__oxHoldReads;
        if (!ms || typeof m.data !== "string" || !m.data.includes('"result":{"content":')) return fn.call(this, m);
        window.__oxHeld++;
        setTimeout(() => {
          window.__oxHeld--;
          fn.call(this, m);
        }, ms);
      });
    },
  });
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
/** The active editor's heights as CodeMirror reckons them and as the page draws them. They must
 * agree: where they do not (a block widget with a margin), clicks and Vim's j and k land on the
 * wrong lines. */
const heightsAgree = (what) =>
  waitFor(
    () =>
      page.evaluate(() => {
        const el = document.querySelector(".pane.active .cm-content");
        const v = (el.cmTile ?? el.cmView).view;
        // The bottom of what is drawn (the last line, or a block widget under it), by CodeMirror's
        // reckoning and on the page.
        const drawn = [...v.contentDOM.children].filter((c) => !c.classList.contains("cm-gap"));
        const last = drawn[drawn.length - 1];
        return !!last && Math.abs(last.getBoundingClientRect().bottom - v.documentTop - v.lineBlockAt(v.viewport.to).bottom) <= 1;
      }),
    `CodeMirror's heights to match the page (${what})`,
  );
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
  // The tab's title changes before its note has loaded: wait for the text.
  await waitFor(async () => (await editorText()).includes("Links:"), "Gamma shown");
  await chord(["Control", "Alt"], "ArrowLeft");
  await waitTab("Beta");
  await waitFor(async () => (await editorText()).includes("Details"), "Beta shown");
});

await check("back before a followed link's note has loaded: the tab shows its note, not the link's", async () => {
  await editorFocused();
  // The cursor is back on [[Gamma]]. Gamma's text is held back, so Back comes while it loads.
  await page.evaluate(() => (window.__oxHoldReads = 800));
  try {
    await chord(["Alt"], "Enter");
    await waitTab("Gamma");
    await waitFor(() => page.evaluate(() => window.__oxHeld > 0), "Gamma being read");
    await chord(["Control", "Alt"], "ArrowLeft");
    await waitTab("Beta");
    await waitFor(() => page.evaluate(() => window.__oxHeld === 0), "Gamma's text arrived", 5000);
  } finally {
    await page.evaluate(() => (window.__oxHoldReads = 0));
  }
  await sleep(300);
  const text = await editorText();
  assert(text.includes("Details") && !text.includes("Links:"), `the Beta tab shows: ${text}`);
  assert((await activeTab()) === "Beta", "the tab is Beta");
});

await check("keys typed while a followed link's note loads (as an agent types) go into that note", async () => {
  await editorFocused();
  // The cursor is still on [[Gamma]]. Gamma's text is held back while the keys come.
  await page.evaluate(() => (window.__oxHoldReads = 1500));
  try {
    await chord(["Alt"], "Enter");
    await waitTab("Gamma");
    await waitFor(() => page.evaluate(() => window.__oxHeld > 0), "Gamma being read");
    await press("Escape", "G", "o");
    await type("typed while Gamma loaded");
    await press("Escape");
    assert(await page.evaluate(() => window.__oxHeld > 0), "Gamma arrived before the typing ended: hold it longer");
  } finally {
    await page.evaluate(() => (window.__oxHoldReads = 0));
  }
  await waitFor(async () => {
    const t = await editorText();
    return t.includes("Links:") && t.includes("typed while Gamma loaded");
  }, "typed into Gamma", 5000);
  await waitFor(() => disk("Gamma.md").includes("typed while Gamma loaded"), "saved in Gamma.md", 5000);
  assert(!disk("Projects/Beta.md").includes("typed while"), "nothing typed into Beta");
  await chord(["Control", "Alt"], "ArrowLeft");
  await waitTab("Beta");
  await waitFor(async () => (await editorText()).includes("Details"), "Beta shown");
});

await check("a key held while a note loads, pressed again once it shows, does not close a palette opened meanwhile", async () => {
  // Beta's text is held back while it loads in place of Gamma, so the Escape below is held for it.
  const open = async (q, title) => {
    await chord(["Control"], "o");
    await page.waitForSelector(".picker-input");
    await type(q);
    await waitFor(async () => (await pickerRows())[0] === title, `${title} first in the switcher`);
    await press("Enter");
    await waitTab(title);
  };
  try {
    await open("gamma", "Gamma");
    await editorFocused();
    await page.evaluate(() => (window.__oxHoldReads = 1500));
    try {
      await open("beta", "Beta");
      await waitFor(() => page.evaluate(() => window.__oxHeld > 0), "Beta being read");
      // Into the editor, which still shows Gamma while Beta loads.
      await page.focus(".pane.active .cm-content");
      await press("Escape");
      await chord(["Control"], "p");
      await page.waitForSelector(".picker-input");
      assert(await page.evaluate(() => window.__oxHeld > 0), "Beta arrived before the palette opened: hold it longer");
    } finally {
      await page.evaluate(() => (window.__oxHoldReads = 0));
    }
    await waitFor(async () => (await editorText()).includes("Details"), "Beta shown, the Escape pressed again in it", 5000);
    await sleep(200);
    assert(await page.$(".picker-input"), "the palette still open");
    await press("Escape");
    await waitFor(async () => !(await page.$(".picker-input")), "the palette closed by its own Escape");
    // Back in the editor, though the one the palette was opened from has made way for Beta's.
    await editorFocused();
  } finally {
    if (await page.$(".picker-input")) await press("Escape");
  }
});

await check("[[note# completes the note's headings and blocks, with the note name once", async () => {
  await waitFor(async () => (await editorText()).includes("Details"), "Beta shown");
  await editorFocused();
  await press("Escape", "G", "o");
  const accept = async (typed, label) => {
    await type(typed);
    await waitFor(
      () => page.$$eval(".cm-tooltip-autocomplete li", (els, label) => els.some((e) => e.querySelector(".cm-completionLabel")?.textContent === label), label),
      `${label} offered`,
    );
    await sleep(150); // completions ignore Enter for 75 ms after they appear
    await press("Enter");
  };
  await accept("Plans in [[Alpha#Pla", "Plans");
  await accept(", here [[#Det", "Details");
  await accept(", a block [[Beta#^blo", "^block-1");
  await press("Escape");
  const line = () => disk("Projects/Beta.md").split("\n").find((l) => l.startsWith("Plans in"));
  const want = "Plans in [[Alpha#Plans]], here [[#Details]], a block [[Beta#^block-1]]";
  await waitFor(() => line() === want, "the links saved whole", 5000).catch(() => {
    throw new Error(`saved: ${line()}`);
  });
});

await check("split right duplicates the note into a new pane", async () => {
  const before = (await state()).panes.length;
  await chord(["Control"], "\\");
  await waitFor(async () => (await state()).panes.length === before + 1, "one more pane");
  assert((await activeTab()) === "Beta", "new pane shows Beta");
});

await check("imported Obsidian hotkey focuses the pane to the left", async () => {
  // The new pane's editor takes the focus once its note is loaded; a key before that is undone.
  await editorFocused();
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

await check("Alt+Z zooms the active pane to fill the workspace, and again brings the other panes back as they were", async () => {
  const geometry = () =>
    page.evaluate(() => ({
      workspace: Math.round(document.querySelector(".workspace").getBoundingClientRect().width),
      panes: [...document.querySelectorAll(".pane")].map((p) => {
        const r = p.getBoundingClientRect();
        return { id: p.dataset.leaf, x: Math.round(r.x), w: Math.round(r.width), h: Math.round(r.height), zoomed: p.classList.contains("zoomed") };
      }),
    }));
  const act = (await state()).active.id;
  const before = await geometry();
  assert(before.panes.length >= 2 && before.panes.findIndex((p) => p.id === act) > 0, "panes to the left of the active one");
  const zoomedAlone = async () => {
    const g = await geometry();
    return g.panes.every((p) => (p.id === act ? p.zoomed && Math.abs(p.w - g.workspace) <= 1 : p.w === 0));
  };
  await editorFocused();
  await chord(["Alt"], "z");
  await waitFor(zoomedAlone, "the active pane alone, as wide as the workspace");
  assert(await page.$eval(`[data-leaf="${act}"] .zoom-btn`, (b) => b.getAttribute("aria-pressed") === "true"), "its zoom button shows the zoom");
  await editorFocused();
  await waitFor(() => JSON.parse(disk(".ox/workspace.json")).zoomed === true, "the zoom saved with the workspace");
  await chord(["Alt"], "z");
  await waitFor(async () => JSON.stringify(await geometry()) === JSON.stringify(before), "every pane back, at its size");
  // The button zooms too; moving to another pane shows them all again, as in tmux.
  await page.click(`[data-leaf="${act}"] .zoom-btn`);
  await waitFor(zoomedAlone, "zoomed by the button");
  await editorFocused();
  await chord(["Alt"], "h");
  await waitFor(async () => {
    const s = await state();
    return s.active.id !== act && JSON.stringify(await geometry()) === JSON.stringify(before);
  }, "the pane to the left active, and the layout as it was");
  await waitFor(() => JSON.parse(disk(".ox/workspace.json")).zoomed === undefined, "the saved workspace unzoomed");
  await chord(["Alt"], "l");
  await waitFor(async () => (await state()).active.id === act, "back to the first pane");
  await editorFocused();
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

await check("an external edit on other lines merges into unsaved typing", async () => {
  await editorFocused();
  await press("Escape", "G", "o");
  await type("local words");
  put("Gamma.md", "# Gamma\n\nSECOND EXTERNAL EDIT\n");
  await waitFor(async () => {
    const t = await editorText();
    return t.includes("SECOND EXTERNAL EDIT") && t.includes("local words");
  }, "both changes in the editor");
  assert(!(await page.$(".banner.warn")), "no conflict");
  await waitFor(() => disk("Gamma.md").includes("SECOND EXTERNAL EDIT") && disk("Gamma.md").includes("local words"), "merged text saved");
  await press("Escape");
});

await check("an external edit on the same line shows a conflict; Compare merges it", async () => {
  await editorFocused();
  await press("g", "g", "j", "j", "A");
  await type(" MINE");
  put("Gamma.md", disk("Gamma.md").replace("SECOND EXTERNAL EDIT", "THEIRS"));
  await page.waitForSelector(".banner.warn", { timeout: 5000 });
  assert((await editorText()).includes("SECOND EXTERNAL EDIT MINE"), "local text kept");
  await press("Escape");
  await page.evaluate(() => [...document.querySelectorAll(".banner.warn .btn")].find((b) => b.textContent.trim() === "Compare").click());
  await page.waitForSelector(".merge-dialog .cm-mergeView");
  const sides = await page.$$eval(".merge-dialog .cm-content", (els) => els.map((e) => e.textContent));
  assert(sides[0].includes("SECOND EXTERNAL EDIT MINE") && sides[1].includes("THEIRS"), `both versions shown: ${sides}`);
  await page.evaluate(() => [...document.querySelectorAll(".merge-dialog .btn")].find((b) => b.textContent.includes("Keep the left side")).click());
  await waitFor(() => disk("Gamma.md").includes("SECOND EXTERNAL EDIT MINE") && !disk("Gamma.md").includes("THEIRS"), "kept version saved");
  await waitFor(async () => !(await page.$(".banner.warn")), "conflict cleared");
});

await check("typing while an external edit is being read in is kept, merged with it", async () => {
  await page.focus(".pane.active .cm-content");
  await editorFocused();
  // The new version's text is held back, so the typing lands while it is on its way.
  await page.evaluate(() => (window.__oxHoldReads = 1000));
  try {
    put("Gamma.md", disk("Gamma.md").replace("# Gamma\n", "# Gamma\n\nTHIRD EXTERNAL EDIT\n"));
    await waitFor(() => page.evaluate(() => window.__oxHeld > 0), "the new version being read", 5000);
    await press("Escape", "G", "o");
    await type("typed meanwhile");
  } finally {
    await page.evaluate(() => (window.__oxHoldReads = 0));
  }
  await waitFor(async () => {
    const t = await editorText();
    return t.includes("THIRD EXTERNAL EDIT") && t.includes("typed meanwhile");
  }, "both in the editor", 5000);
  await waitFor(() => disk("Gamma.md").includes("THIRD EXTERNAL EDIT") && disk("Gamma.md").includes("typed meanwhile"), "both saved", 5000);
  assert(!(await page.$(".banner.warn")), "no conflict");
  await press("Escape");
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
  await editorFocused();
  await press("Escape", "G", "o", "Escape");
  await palette("insert template");
  await waitFor(async () => (await pickerRows()).includes("Meeting"), "template row");
  await type("meeting");
  // The list filters as results arrive: an Enter before they do picks a row of an earlier
  // query, so pick only once Meeting is first.
  await waitFor(async () => (await pickerRows())[0] === "Meeting", "Meeting first");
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
  const before = await activeTab();
  await chord(["Control"], "Tab");
  const next = await activeTab();
  await chord(["Control", "Shift"], "Tab");
  await waitFor(async () => (await activeTab()) === before, "Ctrl+Shift+Tab goes back");
  await chord(["Control"], "Tab");
  await waitFor(async () => (await activeTab()) === next, "Ctrl+Tab again");
  await chord(["Control"], "w");
  await waitFor(async () => (await count()) === n0, "tab closed");
});

await check("the tab bar scrolls to show the active tab, and the mouse wheel scrolls it", async () => {
  const panes0 = (await state()).panes.length;
  await chord(["Control"], "\\");
  await waitFor(async () => (await state()).panes.length === panes0 + 1, "a pane of its own");
  try {
    // Zoomed, for a tab bar as wide as the workspace (a split of a split can be narrower than one tab).
    const leaf = (await state()).active.id;
    await chord(["Alt"], "z");
    await waitFor(() => page.$eval(`[data-leaf="${leaf}"]`, (p) => p.classList.contains("zoomed")), "the pane zoomed");
    const strip = `[data-leaf="${leaf}"] .tabs`;
    const count = () => page.$$eval(`${strip} > .tab`, (t) => t.length);
    // A split of an empty tab starts with no tabs, of a note with that note.
    const n0 = await count();
    for (let i = 0; i < 12; i++) await chord(["Control"], "t");
    await waitFor(async () => (await count()) === n0 + 12, "12 new tabs");
    const bar = () =>
      page.$eval(strip, (s) => {
        const tabs = [...s.querySelectorAll(":scope > .tab")];
        const a = s.querySelector(".tab.active").getBoundingClientRect();
        const r = s.getBoundingClientRect();
        return { active: tabs.findIndex((t) => t.classList.contains("active")), last: tabs.length - 1, shown: a.left >= r.left - 1 && a.right <= r.right + 1, scroll: s.scrollLeft, overflows: s.scrollWidth > s.clientWidth };
      });
    await waitFor(async () => {
      const b = await bar();
      return b.overflows && b.active === b.last && b.shown && b.scroll > 0;
    }, "the last tab shown, the bar scrolled to it");
    await chord(["Control"], "Tab");
    await waitFor(async () => {
      const b = await bar();
      return b.active === 0 && b.shown && b.scroll === 0;
    }, "Ctrl+Tab round to the first tab, the bar scrolled back");
    const box = await page.$eval(strip, (s) => {
      const r = s.getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
    });
    await page.mouse.move(box.x, box.y);
    await page.mouse.wheel({ deltaY: 300 });
    await waitFor(async () => (await bar()).scroll > 0, "the wheel scrolls the bar");
  } finally {
    // Whatever happened above, the pane and its tabs go, so later checks find the layout as it was.
    await press("Escape");
    await palette("close pane");
    await waitFor(async () => (await state()).panes.length === panes0, "the pane closed");
  }
});

await check("in the pinned pane, Ctrl+T opens a new tab there and Ctrl+Alt+D opens today in it", async () => {
  const pinned = (await state()).panes.find((p) => p.pinned).id;
  await page.$eval(`[data-leaf="${pinned}"] .tabbar`, (el) => el.dispatchEvent(new MouseEvent("mousedown", { bubbles: true })));
  await waitFor(async () => (await state()).active?.id === pinned, "pinned pane active");
  const count = () => page.$$eval(`[data-leaf="${pinned}"] .tab`, (t) => t.length);
  const n0 = await count();
  await chord(["Control"], "t");
  await waitFor(async () => (await count()) === n0 + 1 && (await state()).active.id === pinned, "new tab in the pinned pane");
  await chord(["Control", "Alt"], "d");
  await waitFor(async () => (await state()).active.id === pinned && (await activeTab()) === TODAY && (await count()) === n0 + 1, "today in that new tab");
  await chord(["Control"], "w");
  await waitFor(async () => (await count()) === n0, "closed again");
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
  // One taller than the tab fits it, the right shape.
  await chord(["Control"], "o");
  await type("tall.svg");
  await waitFor(async () => (await pickerRows())[0]?.includes("tall.svg"), "tall image row");
  await press("Enter");
  await waitFor(() => page.$eval(".pane.active .image-view img", (i) => i.complete && i.naturalWidth === 400).catch(() => false), "tall image loaded");
  const fit = await page.$eval(".pane.active .image-view", (v) => {
    const r = v.querySelector("img").getBoundingClientRect();
    return { view: v.clientHeight, scroll: v.scrollHeight, w: r.width, h: r.height };
  });
  assert(fit.scroll <= fit.view && fit.h < 800 && Math.abs(fit.h - 2 * fit.w) <= 1, `fits the tab (${JSON.stringify(fit)})`);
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
/** Open a file just written: the switcher lists it once the core has indexed it. */
const openFresh = async (q, title, row = title) => {
  await waitFor(async () => {
    await chord(["Control"], "o");
    await page.waitForSelector(".picker-input");
    await type(q);
    const found = await waitFor(async () => (await pickerRows())[0]?.startsWith(row), `${title} row`, 1000).then(
      () => true,
      () => false,
    );
    if (!found) await press("Escape");
    return found;
  }, `${title} in the switcher`, 8000);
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

await check("Ctrl+L makes lines tasks and completes tasks, over a collapsed Ctrl+Cmd+L hotkey", async () => {
  await openNote("checklist", "Checklist");
  await ex("3");
  await chord(["Control"], "l");
  await waitFor(() => page.evaluate(() => ((e) => (e.cmTile ?? e.cmView).view)(document.querySelector(".pane.active .cm-content")).state.doc.line(3).text === "- [ ] Buy milk"), "a checkbox before Buy milk");
  // Lines 4 and 5 in visual line mode: the list item gets a checkbox, the task is completed.
  await ex("4");
  await press("V", "j");
  await chord(["Control"], "l");
  await press("Escape");
  await ex("w");
  let saved = "";
  await waitFor(
    () => (saved = disk("Checklist.md")) === `# Checklist\n\n- [ ] Buy milk\n- [ ] bread\n- [x] eggs ✅ ${TODAY}\n`,
    "lines toggled on disk",
    5000,
  ).catch((e) => {
    throw new Error(`${e.message}: ${JSON.stringify(saved)}`);
  });
  assert((await activeTab()) === "Checklist", "Ctrl+L did not move to another pane");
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
  // The notice comes with the reply, after the line is on disk; the second change replaces it.
  const undoNotices = () => page.$$eval(".notice", (ns) => ns.filter((n) => n.querySelector(".btn")).map((n) => n.textContent));
  const first = await waitFor(async () => { const ns = await undoNotices(); return ns.length === 1 && ns[0]; }, "the first change's notice");
  await press("l");
  await waitFor(() => planLine(1).includes(`[due:: ${plus(4)}]`), "due +2 on disk");
  await waitFor(async () => { const ns = await undoNotices(); return ns.length === 1 && ns[0] !== first; }, "one Undo notice for both changes");
  await page.$eval(".notice .btn", (b) => b.click());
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
  // The file is written before the editor hears back and closes the dialog.
  await waitFor(async () => !(await page.$(".modal")), "editor closed");
});

await check("Settings: switching the timeline plugin off shows the code; on draws it again", async () => {
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="plugins"]');
  // The switch itself: earlier checks' notices can be stacked over where it is on screen.
  const flip = () => page.$eval('.plugin-row[data-plugin="timeline"] .switch', (s) => s.click());
  await flip();
  await waitFor(() => /\[plugins\.timeline\]\s*\nenabled = false/.test(configToml()), "enabled = false written");
  await press("Escape");
  await waitFor(async () => !(await page.$(".pane.active .ox-timeline-block")), "block gone");
  assert((await editorText()).includes("path includes Deadlines/Plan"), "the block's source shows");
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="plugins"]');
  await flip();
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

const dlTexts = () => page.$$eval(".pane.active .ox-deadlines .tl-task .tl-text", (els) => els.map((e) => e.textContent).sort().join("|"));
const setDlFilter = async (text) => {
  await page.$eval(".pane.active .dl-filter", (i) => {
    i.focus();
    i.select();
  });
  await type(text);
};
const toggleLayer = (k) => page.evaluate((k) => document.querySelector(`.pane.active [data-layer="${k}"]`).closest("label").click(), k);

await check("the Deadlines view: Finished hides finished tasks, and each layer says how many it has", async () => {
  put(
    "Deadlines/Layers.md",
    `# Layers\n- [x] shipped draft #layers  [due:: ${plus(1)}]  [completion:: ${TODAY}]\n- [ ] weekly sync #layers  [due:: ${plus(2)}]  [repeat:: every week]\n- [ ] someday plan #layers  [scheduled:: ${plus(3)}]\n- [ ] open item #layers  [due:: ${plus(4)}]\n`,
  );
  await setDlFilter("#layers");
  // Finished and recurrences are shown at first; scheduled-only tasks are not.
  await waitFor(async () => (await dlTexts()) === "open item|shipped draft|weekly sync", "the #layers tasks", 8000);
  const counts = () => page.$$eval(".pane.active [data-layer-count]", (els) => els.filter((e) => e.offsetParent).map((e) => `${e.dataset.layerCount}=${e.textContent}`).join(" "));
  await waitFor(async () => (await counts()) === "done=1 rec=1 sched=1 deps=0 crit=0", `layer counts (${await counts()})`);
  assert(await page.$eval('.pane.active [data-layer="deps"]', (b) => b.closest(".dl-layer").classList.contains("empty")), "an empty layer is dimmed");
  await toggleLayer("done");
  await waitFor(async () => (await dlTexts()) === "open item|weekly sync", "Finished off hides the finished task");
  await toggleLayer("sched");
  await waitFor(async () => (await dlTexts()) === "open item|someday plan|weekly sync", "Scheduled only on shows it");
  assert((await counts()) === "done=1 rec=1 sched=1 deps=0 crit=0", `counts stay whether shown or not: ${await counts()}`);
  await toggleLayer("done");
  await toggleLayer("sched");
  await waitFor(async () => (await dlTexts()) === "open item|shipped draft|weekly sync", "back as it was");
});

await check("the Deadlines view's calendar: tasks on their days, ] and [ by month, a click edits, c back to the timeline", async () => {
  // Wide enough for the tasks' names: a month in a narrow pane shows dots.
  await page.setViewport({ width: 1800, height: 900 });
  await page.click('.pane.active .ox-deadlines [data-layout="calendar"]');
  await page.waitForSelector(".pane.active .ox-dcal:not(.narrow) .dc-day");
  assert(await page.$eval(".pane.active .ox-deadlines", (v) => v.classList.contains("dl-calendar")), "calendar layout");
  const month = await page.$eval(".pane.active .dl-range", (e) => e.textContent);
  await page.focus(".pane.active .ox-dcal");
  // Show the month of the task due in four days.
  if (plus(4).slice(0, 7) !== TODAY.slice(0, 7)) await press("]");
  const on = (d) => page.$$eval(`.pane.active .dc-day[data-date="${d}"] .dc-item`, (els) => els.map((e) => e.textContent));
  await waitFor(async () => (await on(plus(4))).includes("open item"), "due on its day");
  await waitFor(async () => (await on(plus(9))).some((t) => t.includes("↻") && t.includes("weekly sync")) || plus(9).slice(0, 7) !== plus(4).slice(0, 7), "the next date of a recurring task");
  await press("t");
  await waitFor(async () => (await page.$eval(".pane.active .dl-range", (e) => e.textContent)) === month, "t: this month");
  await press("]");
  await waitFor(async () => (await page.$eval(".pane.active .dl-range", (e) => e.textContent)) !== month, "]: the next month");
  await press("[");
  await waitFor(async () => (await page.$eval(".pane.active .dl-range", (e) => e.textContent)) === month, "[: back");
  // A click on a task edits it.
  if (plus(4).slice(0, 7) !== TODAY.slice(0, 7)) await press("]");
  // Found and clicked in one step: near a month's end the day is in the next month's grid too,
  // which is still there until this month's tasks have come.
  await waitFor(
    () =>
      page.evaluate((d) => {
        const item = [...document.querySelectorAll(`.pane.active .dc-day[data-date="${d}"] .dc-item`)].find((e) => e.textContent === "open item");
        item?.click();
        return !!item;
      }, plus(4)),
    "the task again",
  );
  await page.waitForSelector(".task-editor input.remind");
  await press("Escape");
  await waitFor(async () => !(await page.$(".task-editor")), "editor closed");
  await page.focus(".pane.active .ox-dcal");
  await press("t");
  await press("c");
  await waitFor(() => page.$eval(".pane.active .ox-deadlines", (v) => !v.classList.contains("dl-calendar")), "c: the timeline again");
  await page.waitForSelector(".pane.active .ox-deadlines .tl-task");
  await page.setViewport({ width: 1400, height: 900 });
  // Leave the view as the checks after this one expect it.
  await setDlFilter("#proj/a");
  await waitFor(async () => (await dlTexts()) === "alpha milestone|beta follow-up", "filtered to #proj/a again");
});

// Task dependencies (P20)

const completions = () => page.$$eval(".cm-tooltip-autocomplete li", (els) => els.map((e) => e.querySelector(".cm-completionLabel")?.textContent ?? e.textContent));
const editorLinks = (label) => page.$$eval(`.task-editor-links[aria-label="${label}"] .task-link-name`, (els) => els.map((e) => e.textContent));
const editorDesc = () => page.$eval(".task-editor .task-editor-fields input", (i) => i.value).catch(() => "");
const clickDlTask = (text) => page.evaluate((t) => [...document.querySelectorAll(".pane.active .tl-task")].find((r) => r.textContent.includes(t)).querySelector(".tl-text").click(), text);
const noticeUndo = (text) =>
  waitFor(
    () => page.evaluate((t) => {
      const n = [...document.querySelectorAll(".notice")].reverse().find((x) => x.textContent.includes(t));
      const b = n && [...n.querySelectorAll("button")].find((x) => x.textContent === "Undo");
      if (b) b.click();
      return !!b;
    }, text),
    `a notice saying "${text}", with Undo`,
  );

await check("the task editor: what a task waits for and blocks, its ID and its graph; a click in the graph edits that task, and Alt+← comes back", async () => {
  await setDlFilter("path includes Chain");
  await waitFor(async () => (await dlTexts()) === "analyse results|gather data|order parts|write up findings", `the chain's tasks (${await dlTexts()})`, 8000);
  await clickDlTask("analyse results");
  await page.waitForSelector(".task-editor input.task-id");
  await waitFor(async () => (await editorLinks("Waits for")).join("|") === "gather data", "waits for gather data");
  assert((await editorLinks("Blocks")).join("|") === "write up findings", `blocks: ${await editorLinks("Blocks")}`);
  assert((await page.$eval(".task-editor input.task-id", (i) => i.value)) === "analyse", "its ID");
  await waitFor(() => page.$$eval(".task-editor .tg-node", (n) => n.length === 3), "the graph: the task and its neighbours");
  assert(await page.$eval(".task-editor .tg-node.focus", (n) => n.textContent.includes("analyse results")), "the task picked out");
  await page.evaluate(() => [...document.querySelectorAll(".task-editor .tg-node")].find((n) => n.textContent.includes("write up findings")).click());
  await waitFor(async () => (await editorDesc()).includes("write up findings"), "editing write up findings");
  await waitFor(async () => (await editorLinks("Waits for")).join("|") === "analyse results", "its own links");
  await page.focus(".task-editor .task-editor-fields input");
  await chord(["Alt"], "ArrowLeft");
  await waitFor(async () => (await editorDesc()).includes("analyse results"), "Alt+←: back to analyse results");
  await waitFor(() => page.$$eval(".task-editor .tg-node", (n) => n.length === 3), "its graph again");
  // Changes not saved: asked before going, and Stay keeps them.
  await page.click(".task-editor input.estimate");
  await type("2h");
  await page.evaluate(() => [...document.querySelectorAll(".task-editor .tg-node")].find((n) => n.textContent.includes("gather data")).click());
  await page.waitForSelector(".task-editor-ask");
  await page.evaluate(() => [...document.querySelectorAll(".task-editor-ask button")].find((b) => b.textContent === "Stay").click());
  await waitFor(async () => !(await page.$(".task-editor-ask")), "Stay");
  assert((await page.$eval(".task-editor input.estimate", (i) => i.value)) === "2h" && (await editorDesc()).includes("analyse results"), "still this task, with its change");
  await page.click(".task-editor input.estimate");
  await chord(["Control"], "a");
  await press("Backspace");
  // Wait for another task too: one without an ID gets one, shown before saving and undone with the rest.
  await page.click('.task-editor-links[aria-label="Waits for"] .task-link-add');
  await page.waitForSelector(".task-picker-input");
  await type("order");
  await waitFor(() => page.$$eval(".task-picker-list li", (ls) => ls[0]?.textContent.includes("order parts")), "order parts offered");
  await press("Enter");
  await waitFor(async () => (await editorLinks("Waits for")).join("|") === "gather data|order parts", "added");
  await waitFor(() => page.$eval(".task-editor-others", (e) => e.textContent.includes("order parts") && e.textContent.includes("🆔")).catch(() => false), "the other line shown");
  // Clicked in the page, not at a point: the modal scrolls, and its content can still move.
  await waitFor(() => page.$eval(".task-editor button[type=submit]", (b) => !b.disabled), "Save enabled");
  await page.$eval(".task-editor button[type=submit]", (b) => b.click());
  const id = await waitFor(() => /^- \[ \] order parts 📅 \S+ 🆔 ([a-z0-9]{6})$/u.exec(chainLine("Steps", 3))?.[1], `order parts given an ID (${chainLine("Steps", 3)})`);
  assert(chainLine("Steps", 2).includes(`⛔ gather,${id}`), `analyse waits for both: ${chainLine("Steps", 2)}`);
  await waitFor(async () => !(await page.$(".modal")), "editor closed");
  await noticeUndo("1 other task changed");
  await waitFor(() => chainLine("Steps", 3) === `- [ ] order parts 📅 ${plus(2)}` && chainLine("Steps", 2).includes("⛔ gather 🆔"), "Undo puts both lines back");
});

await check("moving a task later pushes the tasks waiting for it, in other notes too, with one Undo; Shift+drag moves it alone", async () => {
  await clickDlTask("gather data");
  await page.waitForSelector(".task-editor input.date-due");
  await page.click(".task-editor input.date-due");
  await type(plus(4));
  await waitFor(() => page.$eval(".task-editor-others-head", (e) => e.textContent === "And 2 other lines").catch(() => false), "the two tasks it pushes shown");
  await press("Enter");
  await waitFor(() => chainLine("Steps", 1).includes(`📅 ${plus(4)}`), "gather due a day later");
  await waitFor(() => chainLine("Steps", 2).includes(`🛫 ${plus(5)} 📅 ${plus(7)}`), `analyse pushed a day (${chainLine("Steps", 2)})`);
  await waitFor(() => chainLine("Findings", 1).includes(`🛫 ${plus(8)} 📅 ${plus(11)}`), `write up findings, in another note, pushed (${chainLine("Findings", 1)})`);
  await noticeUndo("moved 2 waiting tasks");
  await waitFor(() => chainLine("Steps", 1).includes(`📅 ${plus(3)}`) && chainLine("Steps", 2).includes(`🛫 ${plus(4)} 📅 ${plus(6)}`) && chainLine("Findings", 1).includes(`🛫 ${plus(7)} 📅 ${plus(10)}`), "one Undo puts all three back");
  // Settings → Tasks: what moving a task later does.
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="tasks"]');
  await page.select('.settings select[aria-label="Moving a task later"]', "keep_gaps");
  await waitFor(() => /\[tasks\][^[]*push_waiting = "keep_gaps"/.test(configToml()), "push_waiting written");
  await page.select('.settings select[aria-label="Moving a task later"]', "use_slack");
  await waitFor(() => configToml().includes('push_waiting = "use_slack"'), "and back");
  await press("Escape");
  // Shift+drag the end of gather's bar two days later: it moves alone. An earlier check left
  // the view at Months in a narrow pane, where the bar is a few pixels wide or scrolled away.
  await palette("zoom or unzoom pane");
  await page.click('.pane.active [data-zoom="day"]');
  await waitFor(() => page.$eval('.pane.active [data-zoom="day"]', (b) => b.getAttribute("aria-pressed") === "true"), "days");
  const sel = '.pane.active .tl-task[data-key="Chain/Steps.md:1"] .tl-bar';
  await waitFor(() => page.$eval(sel, (b) => b.title.includes("3 days")).catch(() => false), "gather drawn as a three-day bar");
  await page.$eval(sel, (b) => b.scrollIntoView({ block: "nearest", inline: "center" }));
  const box = await (await page.$(sel)).boundingBox();
  const col = (box.width + 4) / 3;
  await page.keyboard.down("Shift");
  await page.mouse.move(box.x + box.width - 3, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 3 + col, box.y + box.height / 2, { steps: 4 });
  await page.mouse.move(box.x + box.width - 3 + 2 * col + 2, box.y + box.height / 2, { steps: 4 });
  const tip = await page.$eval('.pane.active .tl-task[data-key="Chain/Steps.md:1"] .tl-drag-tip', (t) => t.textContent).catch(() => "");
  await page.mouse.up();
  await page.keyboard.up("Shift");
  assert(tip.endsWith("· alone"), `the tip says it moves alone: ${tip}`);
  await waitFor(() => chainLine("Steps", 1).includes(`📅 ${plus(5)}`), "gather due two days later");
  await sleep(300);
  assert(chainLine("Steps", 2).includes(`🛫 ${plus(4)} 📅 ${plus(6)}`), `analyse not moved: ${chainLine("Steps", 2)}`);
  await page.click('.pane.active [data-zoom="month"]');
  await waitFor(() => page.$eval('.pane.active [data-zoom="month"]', (b) => b.getAttribute("aria-pressed") === "true"), "back to months");
  await palette("zoom or unzoom pane");
});

await check("the Deadlines graph: tasks after what they wait for, keys along the arrows, Alt+click around a task, Esc for all, p the critical path", async () => {
  await page.focus(".pane.active .ox-deadlines .ox-tl-frame");
  await press("g");
  await waitFor(() => page.$eval(".pane.active .ox-deadlines", (v) => v.classList.contains("dl-graph")), "the graph layout");
  const nodes = () => page.$$eval(".pane.active .ox-deadlines .tg-node", (ns) => ns.map((n) => n.dataset.key).sort().join("|"));
  const all = "Chain/Findings.md:1|Chain/Steps.md:1|Chain/Steps.md:2";
  await waitFor(async () => (await nodes()) === all, `the chain (${await nodes()})`);
  assert(await page.$eval(".pane.active .dl-focus", (f) => getComputedStyle(f).display === "none"), "no Around box with no task focused");
  // Left to right, or top to bottom in a narrow pane.
  const x = (k) => page.$eval(`.pane.active .tg-node[data-key="${k}"]`, (n) => (n.closest(".ox-tgraph").classList.contains("vertical") ? n.getBoundingClientRect().y : n.getBoundingClientRect().x));
  assert((await x("Chain/Steps.md:1")) < (await x("Chain/Steps.md:2")) && (await x("Chain/Steps.md:2")) < (await x("Chain/Findings.md:1")), "each after what it waits for");
  assert(await page.$eval(".pane.active .ox-deadlines .tg-note", (n) => n.textContent.startsWith("1 task without dependencies")), "the task without any counted");
  assert((await page.$$(".pane.active .ox-deadlines path.tg-edge.conflict")).length === 1, "the wait Shift+drag broke is red");
  const focused = () => page.evaluate(() => document.activeElement?.dataset?.key ?? null);
  await page.focus('.pane.active .tg-node[data-key="Chain/Steps.md:1"]');
  await press("l");
  await waitFor(async () => (await focused()) === "Chain/Steps.md:2", "l: along the arrow");
  await press("l");
  await waitFor(async () => (await focused()) === "Chain/Findings.md:1", "l again: into the other note");
  await press("h");
  await waitFor(async () => (await focused()) === "Chain/Steps.md:2", "h: back");
  await page.keyboard.down("Alt");
  await page.click('.pane.active .tg-node[data-key="Chain/Findings.md:1"]');
  await page.keyboard.up("Alt");
  await waitFor(async () => (await nodes()) === "Chain/Findings.md:1|Chain/Steps.md:2", "Alt+click: the task and its neighbours");
  assert(await page.$eval(".pane.active .dl-focus", (f) => !f.hidden && f.textContent.includes("write up findings")), "says around which task");
  await page.focus(".pane.active .ox-deadlines .ox-tgraph");
  await press("Escape");
  await waitFor(async () => (await nodes()) === all, "Esc: every task again");
  await waitFor(() => page.$eval(".pane.active .dl-focus", (f) => getComputedStyle(f).display === "none"), "and the Around box gone");
  await press("p");
  await waitFor(() => page.$$eval(".pane.active .ox-deadlines .tg-node.critical", (n) => n.length === 3), "p: the critical path outlined");
  await waitFor(() => page.$$eval(".pane.active .ox-deadlines path.tg-edge.critical", (n) => n.length === 2), "and its arrows");
  await press("p");
  await waitFor(() => page.$$eval(".pane.active .ox-deadlines .tg-node.critical", (n) => n.length === 0), "p again: off");
  // At phone width the graph runs top to bottom, and so does the task editor's. The phone
  // layout closes the sidebars, and widening the window does not reopen them.
  const sides = await page.evaluate(() => ({ left: !!document.querySelector(".sidebar.left"), right: !!document.querySelector(".sidebar.right") }));
  try {
    await page.setViewport({ width: 412, height: 860 });
    await waitFor(() => page.$(".app.phone"), "the phone layout");
    await waitFor(() => page.$(".pane.active .ox-deadlines .ox-tgraph.vertical"), "top to bottom");
    const y = (k) => page.$eval(`.pane.active .tg-node[data-key="${k}"]`, (n) => n.getBoundingClientRect().y);
    assert((await y("Chain/Steps.md:1")) < (await y("Chain/Steps.md:2")) && (await y("Chain/Steps.md:2")) < (await y("Chain/Findings.md:1")), "each below what it waits for");
    assert(await page.$eval(".pane.active .ox-deadlines .ox-tgraph", (g) => g.getBoundingClientRect().right <= 412), "the graph fits the phone");
    await page.focus('.pane.active .tg-node[data-key="Chain/Steps.md:2"]');
    await press("Enter");
    await waitFor(() => page.$(".task-editor .ox-tgraph.vertical .tg-node"), "the editor's graph, top to bottom");
    assert(await page.$eval(".task-editor-host", (h) => h.getBoundingClientRect().right <= 412), "the editor fits the phone");
    await press("Escape");
    await waitFor(async () => !(await page.$(".task-editor")), "the editor closed");
  } finally {
    await page.setViewport({ width: 1400, height: 900 });
    await waitFor(async () => !(await page.$(".app.phone")), "the desktop layout again");
    for (const side of ["left", "right"]) {
      if (sides[side] && !(await page.$(`.sidebar.${side}`))) await palette(`show ${side} sidebar`);
      await waitFor(async () => !!(await page.$(`.sidebar.${side}`)) === sides[side], `the ${side} sidebar as it was`);
    }
  }
  await page.waitForSelector(".app:not(.phone) .pane.active .ox-deadlines .ox-tgraph");
  await page.focus(".pane.active .ox-deadlines .ox-tgraph");
  await press("g");
  await waitFor(() => page.$eval(".pane.active .ox-deadlines", (v) => !v.classList.contains("dl-graph")), "g: the timeline again");
  await setDlFilter("#proj/a");
  await waitFor(async () => (await dlTexts()) === "alpha milestone|beta follow-up", "filtered to #proj/a again");
});

await check("in a note: ⛔ completes open tasks by description, giving one with no ID an ID; hovering an ID shows its task; Show this task's graph", async () => {
  await openNote("findings", "Findings");
  await waitFor(async () => (await editorText()).includes("write up findings"), "the note");
  await page.evaluate(() => {
    const el = document.querySelector(".pane.active .cm-content");
    const v = (el.cmTile ?? el.cmView).view;
    const l = v.state.doc.line(2);
    v.dispatch({ selection: { anchor: l.from + l.text.indexOf("analyse") + "analyse".length } });
    v.focus();
  });
  await press("i");
  // The comma first, and the list it opens, as slower typing on a phone does: the ID then goes
  // after the comma, not past the cursor.
  await type(",");
  await waitFor(async () => (await completions()).includes("order parts"), "tasks offered after the comma");
  await type("ord");
  await waitFor(async () => (await completions()).includes("order parts"), `order parts offered (${await completions()})`);
  await sleep(150); // completions ignore Enter for 75 ms after they appear
  const at = (await completions()).indexOf("order parts");
  for (let i = 0; i < at; i++) await press("ArrowDown");
  await press("Enter", "Escape");
  const id = await waitFor(() => /^- \[ \] order parts 📅 \S+ 🆔 ([a-z0-9]{6})$/u.exec(chainLine("Steps", 3))?.[1], `order parts given an ID (${chainLine("Steps", 3)})`, 5000);
  await waitFor(() => chainLine("Findings", 1).includes(`⛔ analyse,${id} `), `its ID written after ⛔ (${chainLine("Findings", 1)})`, 5000);
  // Hovering the first ID: the task that has it.
  const spot = await page.evaluate(() => {
    const el = document.querySelector(".pane.active .cm-content");
    const v = (el.cmTile ?? el.cmView).view;
    const l = v.state.doc.line(2);
    const c = v.coordsAtPos(l.from + l.text.indexOf("analyse") + 2);
    return { x: c.left + 1, y: (c.top + c.bottom) / 2 };
  });
  await page.mouse.move(spot.x, spot.y);
  await page.mouse.move(spot.x + 1, spot.y, { steps: 2 });
  const card = await waitFor(() => page.$eval(".ox-dep-hover", (c) => c.textContent).catch(() => null), "the hover card");
  assert(card.startsWith("Waits for") && card.includes("analyse results"), `hover: ${card}`);
  await page.mouse.move(5, 5);
  // The Deadlines graph around the task at the cursor.
  await palette("show this task's graph");
  await waitFor(() => page.$eval(".pane.active .ox-deadlines", (v) => v.classList.contains("dl-graph")).catch(() => false), "a Deadlines tab as a graph");
  await waitFor(() => page.$eval(".pane.active .tg-node.focus", (n) => n.dataset.key === "Chain/Findings.md:1").catch(() => false), "around write up findings");
  await chord(["Control"], "w");
  await waitTab("Findings");
});

await check("a Kanban card shows what it waits for and how many wait for it, until the other is done", async () => {
  await openNote("moving boxes", "Moving Boxes");
  const card = (t) => `[...document.querySelectorAll(".pane.active .kb-card")].find((c) => c.textContent.includes(${JSON.stringify(t)}))`;
  await waitFor(() => page.evaluate(`${card("move house")}?.querySelector(".kb-blocked")?.title === "Waiting for: pack boxes"`), "move house waits for pack boxes", 6000);
  assert(await page.evaluate(`${card("pack boxes")}?.querySelector(".kb-blocks")?.textContent.trim() === "blocks 1"`), "pack boxes blocks one");
  await page.evaluate(`${card("pack boxes")}.querySelector(".kb-check").click()`);
  await waitFor(() => page.evaluate(`!${card("move house")}?.querySelector(".kb-blocked")`), "no longer waiting once it is done", 6000);
  await chord(["Control"], "w");
});

const pad2 = (n) => String(n).padStart(2, "0");
const remindStamp = (ms) => {
  const d = new Date(ms);
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
};
const reminderNotices = () => page.$$eval(".notice.reminder", (ns) => ns.map((n) => n.querySelector(".notice-text").textContent));
const reminderButton = (task, label) =>
  page.evaluate(
    (task, label) => [...[...document.querySelectorAll(".notice.reminder")].find((n) => n.textContent.includes(task)).querySelectorAll("button")].find((b) => b.textContent === label).click(),
    task,
    label,
  );

await check("a task's reminder comes as a notice with Open, Done and Snooze, and Show reminders lists it", async () => {
  put(
    "Reminders.md",
    `# Reminders\n- [ ] water the plants [remind:: ${remindStamp(Date.now() - 60e3)}]\n- [ ] feed the cat 📅 ${plus(1)} [remind:: ${remindStamp(Date.now() - 2 * 60e3)}]\n- [ ] call the plumber\n`,
  );
  await waitFor(async () => (await reminderNotices()).length === 2, "two reminders shown", 8000);
  const texts = await reminderNotices();
  assert(texts.some((t) => t === "⏰ feed the cat — Due tomorrow · Reminders"), `the notice says when it is due: ${texts}`);
  const buttons = await page.$eval(".notice.reminder", (n) => [...n.querySelectorAll("button")].map((b) => b.textContent).join(","));
  assert(buttons === "Open,Done,Snooze", `buttons: ${buttons}`);
  await palette("show reminders");
  await waitFor(async () => (await pickerRows()).join("|") === "feed the cat|water the plants", "Show reminders lists both, soonest first");
  await press("Escape");
  // Done completes the task; Snooze moves its reminder on (15 minutes by default).
  await reminderButton("feed the cat", "Done");
  await waitFor(() => disk("Reminders.md").includes("- [x] feed the cat"), "the task completed", 5000);
  await reminderButton("water the plants", "Snooze");
  await waitFor(() => {
    const m = /water the plants \[remind:: ([^\]]+)\]/.exec(disk("Reminders.md"));
    const ahead = m ? Date.parse(m[1].replace(" ", "T")) - Date.now() : 0;
    return ahead > 13 * 60e3 && ahead < 16 * 60e3;
  }, "snoozed for 15 minutes", 5000);
  await waitFor(async () => (await reminderNotices()).length === 0, "the notices gone");
});

await check("Set a reminder on this task writes [remind:: …] on the line at the cursor", async () => {
  await openNote("reminders", "Reminders");
  await waitFor(async () => (await editorText()).includes("call the plumber"), "the note shown");
  await page.evaluate(() => {
    const line = [...document.querySelectorAll(".pane.active .cm-line")].find((l) => l.textContent.includes("call the plumber"));
    const b = line.getBoundingClientRect();
    window.__at = { x: b.right - 4, y: b.top + b.height / 2 };
  });
  const at = await page.evaluate(() => window.__at);
  await page.mouse.click(at.x, at.y);
  await palette("set a reminder on this task");
  await page.waitForSelector(".prompt input");
  assert((await page.$eval(".prompt input", (i) => i.value)) === "tomorrow 9am", "a reminder tomorrow at 9 is offered");
  await press("Enter");
  await waitFor(async () => (await editorText()).includes(`call the plumber [remind:: ${plus(1)} 09:00]`), "the field written");
  await chord(["Control"], "s");
  await waitFor(() => disk("Reminders.md").includes(`- [ ] call the plumber [remind:: ${plus(1)} 09:00]`), "saved");
  // The snoozed reminder would come later in the run: finish its task.
  put("Reminders.md", disk("Reminders.md").replace("- [ ] water the plants", "- [x] water the plants"));
  await waitFor(async () => {
    await palette("show reminders");
    const rows = await waitFor(async () => (await pickerRows()).length && (await pickerRows()), "rows");
    await press("Escape");
    return rows.join("|") === "call the plumber";
  }, "only the plumber's reminder is left", 6000);
});

await check("a reminder two days before the due date (due-2d) comes then, and a recurring task's next occurrence keeps it", async () => {
  put(
    "Relative.md",
    `# Relative\n- [ ] renew the passport 🔁 every week 📅 ${plus(2)} [remind:: due-2d 00:00]\n- [ ] book the dentist 📅 ${plus(9)} [remind:: due-2d]\n\n\`\`\`tasks\npath includes Relative\nnot done\n\`\`\`\n`,
  );
  // Two days before the passport is due is today at midnight: it has come. The dentist's is a week off.
  await waitFor(async () => (await reminderNotices()).some((t) => t === "⏰ renew the passport — Due in 2 days · Relative"), "the passport's reminder shown", 8000);
  assert(!(await reminderNotices()).some((t) => t.includes("dentist")), "not the dentist's yet");
  await palette("show reminders");
  await waitFor(async () => (await pickerRows()).join("|") === "renew the passport|call the plumber|book the dentist", `listed by when each comes (${await pickerRows()})`);
  await press("Escape");
  // Done: the next occurrence is due a week later, and its reminder is two days before that.
  await reminderButton("renew the passport", "Done");
  await waitFor(() => disk("Relative.md").includes(`- [ ] renew the passport 🔁 every week 📅 ${plus(9)} [remind:: due-2d 00:00]`), `the next occurrence keeps due-2d (${disk("Relative.md")})`, 5000);
  assert(disk("Relative.md").includes("- [x] renew the passport"), "this one done");
  await waitFor(async () => (await reminderNotices()).length === 0, "the notice gone, and none for the next occurrence");
  // A task list shows when each reminder comes, with the rule in its title.
  await openNote("relative", "Relative");
  await waitFor(
    () => page.$$eval(".pane.active .ox-remind", (cs) => cs.map((c) => `${c.textContent}|${c.title}`).sort().join(";")).then((t) => t === `⏰ ${plus(7)} 00:00|reminder: due-2d 00:00;⏰ ${plus(7)}|reminder: due-2d`),
    "each ⏰ shows its time",
  );
  // Neither comes in the rest of the run; finish both.
  put("Relative.md", disk("Relative.md").replaceAll("- [ ] ", "- [x] "));
  await chord(["Control"], "w");
});

await check("start and scheduled dates counted from the due date (due-2d) show their day, and follow it in the task editor", async () => {
  put("Counted.md", `# Counted\n- [ ] pack the bags 📅 ${plus(20)} [start:: due-7d] ⏳ due-2d\n- [ ] no deadline [start:: due-1d]\n\n\`\`\`tasks\npath includes Counted\nsort by description reverse\n\`\`\`\n`);
  await openFresh("counted", "Counted");
  const chips = () => page.$$eval(".pane.active .ox-date-start, .pane.active .ox-date-scheduled", (cs) => cs.map((c) => `${c.textContent}|${c.title}|${c.classList.contains("missing")}`).join(";"));
  const want = (due) => `🛫 ${plus(due - 7)}|start date: due-7d|false;⏳ ${plus(due - 2)}|scheduled date: due-2d|false;🛫 due-1d|start date due-1d: the task has no due date|true`;
  await waitFor(async () => (await chips()) === want(20), `the days worked out (${await chips()})`, 8000);
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .ox-task")].find((t) => t.textContent.includes("pack the bags")).querySelector('[title="Edit task"]').click());
  await page.waitForSelector(".task-editor input.date-start");
  assert((await page.$eval(".task-editor input.date-start", (i) => i.value)) === "due-7d", "the start as written");
  // The due date alone changes: both follow, in the hint and on the line.
  await page.focus(".task-editor input.date-due");
  await type(plus(25));
  await waitFor(() => page.$eval(".task-editor", (e, d) => e.textContent.includes(`→ ${d}`), plus(18)), "the start's new day");
  await page.focus(".task-editor input.date-scheduled");
  await type("3 days before due");
  await press("Enter");
  await waitFor(() => disk("Counted.md").includes(`- [ ] pack the bags 📅 ${plus(25)} [start:: due-7d] ⏳ due-3d\n`), `written as rules (${disk("Counted.md")})`, 5000);
  await waitFor(async () => !(await page.$(".task-editor")), "the editor closed");
  put("Counted.md", "# Counted\n");
  await chord(["Control"], "w");
});


// ---------------------------------------------------------------------------------------------
// M4: schemas, tags, MCP, terminal

const lintMarks = (kind) => page.$$eval(`.pane.active .cm-lintRange-${kind}`, (els) => els.map((e) => e.textContent));

await check("notes are checked against their schema and the tag registry", async () => {
  await openNote("checks", "Checks");
  await waitFor(async () => (await lintMarks("warning")).some((t) => t.includes("#nonsense/x")), "undeclared tag namespace warned");
  await waitFor(async () => (await lintMarks("error")).some((t) => t.startsWith("status")), "status value is not in the enum");
  const status = await page.$eval(".status-problems", (e) => e.textContent);
  assert(status.includes("● 2") && status.includes("▲ 1"), `status bar: ${status}`);
});

await check("typing #to offers registered tags first", async () => {
  await editorFocused();
  await press("Escape", "G", "o");
  await type("#to");
  await waitFor(async () => (await completions()).length > 0, "completion list");
  const items = await completions();
  assert(items[0] === "#todo" || items[0] === "#todo/later", `first: ${items.slice(0, 5)}`);
  assert(items.includes("#todo/later"), `items: ${items.slice(0, 8)}`);
  await press("Escape", "Escape");
});

await check("frontmatter keys complete from the schema, with docs on hover", async () => {
  await editorFocused();
  await press("Escape", "g", "g", "j", "j", "o");
  await type("ow");
  await waitFor(async () => (await completions()).includes("owner"), "owner offered");
  await press("Escape", "Escape", "u");
  await sleep(200);
  const box = await page.evaluate(() => {
    const line = [...document.querySelectorAll(".pane.active .cm-line")].find((l) => l.textContent.startsWith("status:"));
    const r = document.createRange();
    const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
    const node = walker.nextNode();
    r.setStart(node, 1);
    r.setEnd(node, 3);
    const b = r.getBoundingClientRect();
    return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
  });
  await page.mouse.move(box.x, box.y);
  await waitFor(() => page.$eval(".cm-ox-schema-hover", (e) => e.textContent).catch(() => ""), "hover docs").then((t) =>
    assert(t.includes("Where the project stands") && t.includes("Schema project"), `hover: ${t}`),
  );
  await page.mouse.move(5, 5);
});

await check("inserting required keys adds the schema's missing keys", async () => {
  await palette("insert the schema's required");
  await waitFor(async () => (await editorText()).includes("owner:"), "owner added");
  await editorFocused();
  await press("A");
  await type(" Ada");
  await press("Escape");
  await waitFor(() => disk("Checks.md").includes("owner: Ada"), "saved");
});

await check("the problems list covers the whole vault and jumps to a problem", async () => {
  await palette("show problems in every note");
  await waitFor(async () => (await pickerRows()).some((r) => r.includes("#nonsense/x")), "problem listed");
  await type("nonsense");
  await press("Enter");
  await waitTab("Checks");
});

// MCP, driven the way Claude Code drives it: `ox mcp` on stdio, which reaches this running Ox.
function mcpClient() {
  const proc = spawn(OX, ["mcp", "--vault", vault], { stdio: ["pipe", "pipe", "pipe"] });
  let buf = "";
  const waiting = new Map();
  proc.stdout.on("data", (d) => {
    buf += d;
    let i;
    while ((i = buf.indexOf("\n")) >= 0) {
      const line = buf.slice(0, i);
      buf = buf.slice(i + 1);
      if (!line.trim()) continue;
      const msg = JSON.parse(line);
      waiting.get(msg.id)?.(msg);
      waiting.delete(msg.id);
    }
  });
  let next = 1;
  const request = (method, params) =>
    new Promise((resolve, reject) => {
      const id = next++;
      waiting.set(id, resolve);
      proc.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n");
      setTimeout(() => reject(new Error(`no answer to ${method}`)), 10000);
    });
  const tool = async (name, args = {}) => {
    const r = await request("tools/call", { name, arguments: args });
    return { text: r.result.content[0].text, error: r.result.isError };
  };
  return { request, tool, close: () => proc.stdin.end() };
}

await check("Claude Code via MCP reads the active note and selection", async () => {
  const mcp = mcpClient();
  try {
    const init = await mcp.request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "claude-code", version: "e2e" } });
    assert(init.result.serverInfo.name === "ox", JSON.stringify(init));
    const tools = (await mcp.request("tools/list", {})).result.tools.map((t) => t.name);
    assert(tools.includes("get_active_note") && tools.includes("write_note"), `tools: ${tools}`);
    await editorFocused();
    await press("Escape", "g", "g");
    await press("/");
    await type("Checks");
    await press("Enter", "V");
    await sleep(100);
    const active = await mcp.tool("get_active_note");
    assert(!active.error && active.text.startsWith("Active note: Checks.md") && active.text.includes("owner: Ada"), active.text.slice(0, 200));
    const sel = await mcp.tool("get_selection");
    assert(sel.text.startsWith("Selection in Checks.md") && sel.text.endsWith("# Checks"), sel.text);
    await press("Escape");
  } finally {
    mcp.close();
  }
});

await check("a note Claude Code writes appears in Ox, and it can open it", async () => {
  const mcp = mcpClient();
  try {
    await mcp.request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "claude-code", version: "e2e" } });
    const w = await mcp.tool("write_note", { path: "Replies/Agent reply.md", content: "# Agent reply\n\nWritten through MCP.\n" });
    assert(!w.error && w.text.startsWith("Created Replies/Agent reply.md"), w.text);
    await chord(["Control"], "o");
    await type("agent reply");
    await waitFor(async () => (await pickerRows())[0] === "Agent reply", "the new note is in the switcher");
    await press("Escape");
    const o = await mcp.tool("open_note", { path: "Agent reply" });
    assert(!o.error, o.text);
    await waitTab("Agent reply");
    assert((await editorText()).includes("Written through MCP"), "content shown");
    const v = await mcp.tool("validate", { path: "Checks.md" });
    assert(v.text.includes("schema project") && v.text.includes("#nonsense/x"), v.text);
  } finally {
    mcp.close();
  }
});

const termText = () => page.$eval(".pane.active .ox-terminal .xterm-rows", (e) => e.textContent).catch(() => "");

await check("a terminal runs a shell in the vault folder; Ctrl+W stays in the shell", async () => {
  const before = (await state()).panes.length;
  await palette("open a terminal");
  await waitFor(async () => (await state()).panes.length === before + 1, "terminal split opened");
  await waitTab("Terminal");
  await page.waitForSelector(".pane.active .ox-terminal .xterm");
  await waitFor(() => page.evaluate(() => document.activeElement?.classList.contains("xterm-helper-textarea")), "terminal focused");
  await type("echo ox-$((6*7)) && pwd\r");
  await waitFor(async () => (await termText()).includes("ox-42"), "command output", 8000);
  assert((await termText()).includes(vault.split("/").pop()), "runs in the vault folder");
  await type("abc def");
  await chord(["Control"], "w");
  await sleep(300);
  assert((await activeTab()) === "Terminal", "Ctrl+W did not close the tab");
  assert(!(await termText()).includes("abc def"), "Ctrl+W deleted a word in the shell");
  await chord(["Control"], "u");
});

await check("Ctrl+Shift+V pastes into the terminal once", async () => {
  // With the clipboard readable, a second paste (Ox reading the clipboard as well as the
  // browser pasting) would show.
  await browser.defaultBrowserContext().overridePermissions(`http://127.0.0.1:${PORT}`, ["clipboard-read", "clipboard-write", "clipboard-sanitized-write"]);
  await page.evaluate(() => navigator.clipboard.writeText("echo pasted-$((6*7))"));
  await chord(["Control", "Shift"], "V");
  await waitFor(async () => (await termText()).includes("echo pasted-$((6*7))"), "the line pasted");
  await sleep(300);
  await press("Enter");
  await waitFor(async () => (await termText()).includes("pasted-42"), "the pasted command ran", 8000);
  const times = (await termText()).split("echo pasted-").length - 1;
  assert(times === 1, `pasted ${times} times: ${await termText()}`);
});

await check("the note and selection can be sent to the terminal", async () => {
  await chord(["Alt"], "h");
  await waitFor(() => page.evaluate(() => !document.activeElement?.closest(".ox-terminal")), "focus left the terminal");
  await openNote("checks", "Checks");
  await editorFocused();
  await press("Escape", "g", "g", "j", "V");
  await palette("send the note and selection");
  await waitFor(async () => (await activeTab()) === "Terminal", "terminal focused");
  await waitFor(async () => (await termText()).includes("In @Checks.md, lines 2"), "context pasted");
  await chord(["Control"], "u");
  await chord(["Control"], "c");
});

await check("Settings shows the MCP server and the tag registry", async () => {
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="agents"]');
  const mcpStatus = () =>
    page.evaluate(() => [...document.querySelectorAll(".settings .setting-row")].find((r) => r.querySelector(".setting-name")?.textContent === "MCP server")?.querySelector(".setting-status")?.textContent);
  await waitFor(async () => (await mcpStatus()) === "On", "MCP on");
  await waitFor(() => page.evaluate(() => [...document.querySelectorAll(".settings .setting-desc")].some((d) => d.textContent.includes("fake:1b"))), "Ollama reachable");
  const cmd = await page.$eval(".settings-code", (e) => e.textContent);
  assert(cmd.startsWith("claude mcp add --scope local ox -- ") && cmd.includes(" mcp --vault "), cmd);
  await page.click('.settings-nav-item[data-section="tags"]');
  await waitFor(() => page.$$eval(".schema-row code", (els) => els.map((e) => e.textContent).includes("project")), "schema listed");
  const desc = await page.$eval(".settings .setting-desc", (e) => e.textContent);
  assert(desc.startsWith("6 tags in .ox/tags.yaml"), desc);
  await press("Escape");
});

// ---------------------------------------------------------------------------------------------
// Sidebars, navigation, calendar, help, templates, export, appearance, agent chat

const focusUnpinned = async () => {
  await press("Escape");
  const id = (await state()).panes.find((p) => !p.pinned)?.id;
  await page.click(`[data-leaf="${id}"] .tabbar`);
  await sleep(100);
};
const sideTabs = (side) => page.$$eval(`.sidebar.${side} .side-section`, (secs) => secs.map((s) => [...s.querySelectorAll(".side-tab-list button")].map((b) => b.textContent)));

await check("sidebars hide and show with the status bar buttons and commands", async () => {
  await press("Escape");
  const [leftBtn, rightBtn] = await page.$$(".status-side-toggle");
  await leftBtn.click();
  await waitFor(async () => !(await page.$(".sidebar.left")), "left hidden");
  await leftBtn.click();
  await waitFor(async () => !!(await page.$(".sidebar.left")), "left shown");
  await page.click(".sidebar.right .side-collapse");
  await waitFor(async () => !(await page.$(".sidebar.right")), "right hidden by its own button");
  await rightBtn.click();
  await waitFor(async () => !!(await page.$(".sidebar.right")), "right shown");
  await palette("hide left sidebar");
  await waitFor(async () => !(await page.$(".sidebar.left")), "left hidden by command");
  await palette("show left sidebar");
  await waitFor(async () => !!(await page.$(".sidebar.left")), "left shown by command");
});

await check("the calendar sits under the files, and a panel dragged to the foot of a sidebar opens below", async () => {
  const left = await sideTabs("left");
  assert(JSON.stringify(left) === JSON.stringify([["Files", "Search"], ["Calendar"]]), JSON.stringify(left));
  await page.evaluate(() => {
    const dt = new DataTransfer();
    const tab = [...document.querySelectorAll(".sidebar.right .side-tab-list button")].find((b) => b.textContent === "Graph");
    tab.dispatchEvent(new DragEvent("dragstart", { dataTransfer: dt, bubbles: true }));
    window.__dt = dt;
  });
  await waitFor(async () => !!(await page.$(".sidebar.right .panel-drop-zone.below")), "drop zone");
  await page.evaluate(() => {
    const z = document.querySelector(".sidebar.right .panel-drop-zone.below");
    z.dispatchEvent(new DragEvent("dragover", { dataTransfer: window.__dt, bubbles: true, cancelable: true }));
    z.dispatchEvent(new DragEvent("drop", { dataTransfer: window.__dt, bubbles: true, cancelable: true }));
  });
  await waitFor(async () => JSON.stringify((await sideTabs("right"))[1]) === '["Graph"]', "graph below");
  assert((await sideTabs("right"))[0][0] === "Outline", "outline stays on top");
  assert(await page.$(".sidebar.right .side-section:nth-of-type(2) .graph-pane, .sidebar.right .side-section ~ .side-section .graph-pane"), "graph drawn below");
});

await check("back and forward: the tab bar's buttons and Alt+arrows", async () => {
  await focusUnpinned();
  await openNote("Gamma", "Gamma");
  await openNote("Beta", "Beta");
  await page.click(".pane.active .nav-btn:first-child");
  await waitTab("Gamma");
  await editorFocused();
  await chord(["Alt"], "ArrowRight");
  await waitTab("Beta");
  await chord(["Alt"], "ArrowLeft");
  await waitTab("Gamma");
  assert(!(await page.$eval(".pane.active .nav-btn:last-child", (b) => b.disabled)), "forward is possible");
});

await check("clicking a calendar day opens its daily note in the active tab, after asking to create it", async () => {
  const day = TODAY.slice(0, 8) + (TODAY.endsWith("-01") ? "02" : "01");
  await focusUnpinned();
  const tabsBefore = await page.$$eval(".pane.active .tab", (t) => t.length);
  await page.click(`.cal-day[data-date="${day}"]`);
  await page.waitForSelector(".prompt-title");
  assert((await page.$eval(".prompt-title", (e) => e.textContent)).startsWith("Create the daily note"), "asks first");
  await press("y");
  await waitTab(day);
  assert((await page.$$eval(".pane.active .tab", (t) => t.length)) === tabsBefore, "same tab, not a new one");
  assert(disk(`Daily/${day}.md`).includes(`# ${day}`), "made from the daily template");
  await waitFor(() => page.$eval(`.cal-day[data-date="${day}"]`, (e) => e.classList.contains("has-note") && e.classList.contains("open")), "marked in the calendar");
});

await check("help explains a command picked in the palette", async () => {
  await palette("help: explain");
  await waitFor(async () => !!(await page.$(".picker-input")) && (await page.$eval(".picker-input", (e) => e.placeholder)).startsWith("Help for which"), "help picker");
  await type("navigate back");
  await sleep(100);
  await press("Enter");
  await page.waitForSelector(".help-dialog");
  const text = await page.$eval(".help-dialog", (e) => e.textContent);
  assert(text.includes("Navigate back") && text.includes("nav:back") && text.includes("Alt+") && text.includes("mouse"), text);
  await press("Escape");
  await waitFor(async () => !(await page.$(".help-dialog")), "closed");
});

await check("templates: a new note from a template asks its question and puts the cursor at {{cursor}}", async () => {
  await focusUnpinned();
  await palette("new note from template");
  await waitFor(async () => (await pickerRows()).includes("Standup"), "template listed");
  await type("standup");
  // The list filters as results arrive: pick only once Standup is first.
  await waitFor(async () => (await pickerRows())[0] === "Standup", "Standup first");
  await press("Enter");
  await page.waitForSelector(".prompt input");
  await type("Standup Notes");
  await press("Enter");
  await waitFor(() => page.evaluate(() => document.querySelector(".prompt-title")?.textContent === "Who?"), "the template's question");
  assert((await page.$eval(".prompt input", (e) => e.value)) === "the team", "default answer");
  await page.$eval(".prompt input", (e) => e.select());
  await type("Ann");
  await press("Enter");
  await waitTab("Standup Notes");
  // New notes go next to the open note.
  const path = await page.$eval(".status-path", (e) => e.textContent);
  assert(path.endsWith("Standup Notes.md"), path);
  await editorFocused();
  await type("iDone");
  await press("Escape");
  await waitFor(() => existsSync(join(vault, path)) && disk(path) === "## Standup with Ann\n- Done\n", "typed at the cursor", 5000);
});

await check("templates with logic: a choice leads to a question, lookups fill in, and a broken template makes no note", async () => {
  await focusUnpinned();
  await palette("new note from template");
  await waitFor(async () => (await pickerRows()).includes("Triage"), "template listed");
  await type("triage");
  await waitFor(async () => (await pickerRows())[0] === "Triage", "Triage first");
  await press("Enter");
  await page.waitForSelector(".prompt input");
  await type("Login Bug");
  await press("Enter");
  // choose(): a list to pick from, its default first.
  await waitFor(() => page.evaluate(() => document.querySelector(".picker-input")?.getAttribute("placeholder") === "Kind of issue?"), "the choice");
  await waitFor(async () => JSON.stringify(await pickerRows()) === JSON.stringify(["Bug", "Idea"]), "its options");
  await press("Enter");
  // Choosing Bug leads to the steps question, with its default.
  await waitFor(() => page.evaluate(() => document.querySelector(".prompt-title")?.textContent === "Steps to reproduce?"), "the question the choice led to");
  assert((await page.$eval(".prompt input", (e) => e.value)) === "none", "default answer");
  await page.$eval(".prompt input", (e) => e.select());
  await type("Click twice");
  await press("Enter");
  await waitTab("Login Bug");
  const path = await page.$eval(".status-path", (e) => e.textContent);
  await editorFocused();
  await type("iDone");
  await press("Escape");
  const want = "---\ntags: [triage]\n---\n# Login Bug\nKind: Bug\nSteps: Click twice\nLead: Bo\n- Fix the login\nDone\n";
  await waitFor(() => existsSync(join(vault, path)) && disk(path) === want, "rendered, typed at cursor()", 5000);
  // A mistake names the template and line, and no note is made.
  await palette("new note from template");
  await waitFor(async () => (await pickerRows()).includes("Broken"), "broken template listed");
  await type("broken");
  await waitFor(async () => (await pickerRows())[0] === "Broken", "Broken first");
  await press("Enter");
  await page.waitForSelector(".prompt input");
  await type("Never Made");
  await press("Enter");
  await waitFor(() => page.$$eval(".notice", (n) => n.some((x) => x.textContent.includes("Templates/Broken.md, line 5: syntax error"))), "error notice");
  const dir = path.includes("/") ? path.slice(0, path.lastIndexOf("/") + 1) : "";
  assert(!existsSync(join(vault, `${dir}Never Made.md`)), "no half-made note");
});

await check("templates: a new note in a folder with a folder template starts from it", async () => {
  await chord(["Control"], "o");
  await page.waitForSelector(".picker-input");
  await type("People/Zed Ray");
  await sleep(200);
  await chord(["Alt"], "Enter");
  await waitTab("Zed Ray");
  await waitFor(() => existsSync(join(vault, "People/Zed Ray.md")) && disk("People/Zed Ray.md").includes("# Zed Ray\n\nMet on " + TODAY), "folder template applied");
});

await check("export: GitHub-flavored Markdown, HTML with typeset maths, and PDF", async () => {
  await openNote("Export Me", "Export Me");
  await palette("export note as github");
  await waitFor(() => existsSync(join(exportDir, "Export Me.md")), "Markdown written", 8000);
  const md = readFileSync(join(exportDir, "Export Me.md"), "utf8");
  assert(md.includes("See [Gamma](Gamma.md) and <mark>this</mark>.") && md.includes("> [!NOTE]\n> **Box**\n> Inside"), md);
  assert(md.includes("- [ ] alpha milestone #proj/a") && md.includes("[Todo](Todo.md)") && !md.includes("ox-block") && !md.includes("\n\n\n"), `query blocks as lists: ${md}`);
  await palette("export note as html");
  await waitFor(() => existsSync(join(exportDir, "Export Me.html")), "HTML written", 8000);
  const html = readFileSync(join(exportDir, "Export Me.html"), "utf8");
  assert(html.includes("<math") && html.includes('class="callout callout-note"') && html.includes("<title>Export Me</title>"), html.slice(0, 400));
  // The timeline and tasks blocks are drawn as in the note, with the styles they need.
  assert(html.includes('class="ox-render ox-render-timeline') && html.includes("ox-tl-frame") && html.includes("tl-bar"), "timeline drawn");
  assert(html.includes('class="ox-render ox-render-tasks') && html.includes("ox-task-list"), "tasks drawn");
  assert(/<style id="ox-drawn">[\s\S]*\.tl-bar/.test(html), "timeline styles copied");
  assert(!html.includes("data-source=") && !html.includes("<button"), "nothing left to click");
  await palette("export note…");
  await page.waitForSelector(".export-dialog");
  await page.click('.export-format input[value="pdf"]');
  // Where it goes is asked again for the new format, and the dialog's lines change with it: click
  // Export once they have.
  await waitFor(() => page.$eval(".export-target code", (c) => c.textContent.endsWith("Export Me.pdf")).catch(() => false), "the PDF's path shown");
  // The dialog's own key: the notices of the two exports above stand over its lower right corner.
  await chord(["Control"], "Enter");
  await waitFor(() => page.$eval(".export-dialog .btn.primary", (b) => b.textContent === "Exporting…").catch(() => true), "the export started");
  await waitFor(() => existsSync(join(exportDir, "Export Me.pdf")), "PDF printed", 60000).catch(async (e) => {
    throw new Error(`${e.message}; the dialog says: ${await page.$eval(".export-dialog", (d) => d.textContent).catch(() => "(closed)")}`);
  });
  assert(readFileSync(join(exportDir, "Export Me.pdf")).subarray(0, 5).toString() === "%PDF-", "a PDF");
});

await check("appearance: a heading colour applies at once and is saved per theme", async () => {
  await openNote("Export Me", "Export Me");
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="appearance"]');
  await page.waitForSelector(".color-table");
  await page.evaluate(() => {
    const input = document.querySelector('input[aria-label="Heading 1, light theme"]');
    input.value = "#aa0000";
    input.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await waitFor(() => /\[appearance\.light\]\s*\nh1 = "#aa0000"/.test(configToml()), "saved to config.toml", 5000);
  await press("Escape");
  await waitFor(() => page.evaluate(() => getComputedStyle(document.querySelector(".pane.active .cm-h1")).color === "rgb(170, 0, 0)"), "heading recoloured");
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="appearance"]');
  await page.click(".color-cell.set .setting-reset");
  await waitFor(() => !configToml().includes("#aa0000"), "reset");
  await press("Escape");
});

await check("appearance: heading sizes in em or pixels, converted when the unit changes", async () => {
  await openNote("Export Me", "Export Me");
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="appearance"]');
  await page.waitForSelector('input[aria-label="Heading 1 size"]');
  const set = (label, value) =>
    page.evaluate(
      (label, value) => {
        const el = document.querySelector(`[aria-label="${label}"]`);
        el.value = value;
        el.dispatchEvent(new Event("change", { bubbles: true }));
      },
      label,
      value,
    );
  // 1.6em of 16px text is 26px (rounded) in pixels.
  await set("Heading 1 unit", "px");
  await waitFor(() => /\[appearance\.heading_size\]\s*\nh1 = "26px"/.test(configToml()), "converted to pixels", 5000);
  await waitFor(() => page.$eval('input[aria-label="Heading 1 size"]', (e) => e.value === "26"), "the field shows 26");
  await set("Heading 1 size", "30");
  await waitFor(() => configToml().includes('h1 = "30px"'), "30px saved", 5000);
  await set("Heading 2 size", "2");
  await waitFor(() => /h1 = "30px"\s*\nh2 = "2em"/.test(configToml()), "saved to config.toml", 5000);
  await press("Escape");
  await waitFor(() => page.evaluate(() => getComputedStyle(document.querySelector(".pane.active .cm-h1")).fontSize === "30px"), "heading resized");
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="appearance"]');
  await page.waitForSelector('input[aria-label="Heading 1 size"]');
  // One at a time: each reset writes config.toml.
  const reset = (name) =>
    page.evaluate((name) => [...document.querySelectorAll(".setting-row")].find((r) => r.querySelector(".setting-name")?.textContent === name).querySelector(".setting-reset").click(), name);
  await reset("Heading 1");
  await waitFor(() => !configToml().includes("30px"), "heading 1 reset");
  await reset("Heading 2");
  await waitFor(() => !configToml().includes('h2 = "2em"'), "heading 2 reset");
  await press("Escape");
  await waitFor(() => page.evaluate(() => getComputedStyle(document.querySelector(".pane.active .cm-h1")).fontSize === `${1.6 * parseFloat(getComputedStyle(document.querySelector(".pane.active .cm-content")).fontSize)}px`), "built-in size again");
});

await check("the agent chat answers from the notes through Ollama, and asks before writing", async () => {
  await palette("agent: show the chat");
  await page.waitForSelector(".agent-box");
  await waitFor(() => page.$eval(".agent-model", (e) => e.value === "fake:1b"), "model from the options");
  await page.focus(".agent-box");
  await type("What does Gamma link to?");
  await press("Enter");
  await waitFor(() => page.evaluate(() => [...document.querySelectorAll(".agent-msg.assistant .agent-text")].some((e) => e.textContent.includes("Gamma links to Gamma, as read."))), "answer", 8000);
  assert(await page.$eval(".agent-tool summary", (e) => e.textContent.includes("read_note")), "tool shown");
  assert(await page.$('.agent-msg.assistant a[href="ox-note:Gamma"]'), "wikilink became a link");
  const first = ollamaCalls[0];
  assert(first.model === "fake:1b" && first.messages[0].content.includes("Open note: Export Me.md"), "context sent");
  assert(first.tools.some((t) => t.function.name === "write_note"), "writes offered (they are asked for)");
  await page.focus(".agent-box");
  await type("Please write a reply note");
  await press("Enter");
  await page.waitForSelector(".agent-approve");
  assert((await page.$eval(".agent-approve", (e) => e.textContent)).includes("Agent/Reply.md"), "shows what changes");
  await page.click(".agent-approve .btn.primary");
  await waitFor(() => existsSync(join(vault, "Agent/Reply.md")) && disk("Agent/Reply.md") === "Hi from the agent\n", "written after allowing", 8000);
});

// The Agent panel's footer: the model menu, small, under the question box and left of Send.
const agentFooter = () =>
  page.evaluate(() => {
    const r = (sel) => {
      const b = document.querySelector(`.agent-panel ${sel}`).getBoundingClientRect();
      return { top: b.top, bottom: b.bottom, left: b.left, right: b.right, height: b.height };
    };
    return { box: r(".agent-box"), menu: r(".agent-model"), send: r(".agent-send") };
  });
const footerPlaced = ({ box, menu, send }) =>
  menu.top >= box.bottom - 1 && menu.right <= send.left && Math.abs((menu.top + menu.bottom) / 2 - (send.top + send.bottom) / 2) < 4 && menu.height <= 26;
const agentTexts = (sel) => page.$$eval(`.agent-panel ${sel}`, (els) => els.map((e) => e.textContent));
const agentSays = (sel, text) => agentTexts(sel).then((t) => t.some((x) => x.includes(text)));
const agentIdle = () => waitFor(async () => (await page.$eval(".agent-send", (b) => b.textContent.trim())) === "Send", "the turn over", 8000);
const agentAsk = async (text) => {
  await page.focus(".agent-box");
  await type(text);
  await press("Enter");
};
const agentTitle = () => page.$eval(".agent-title-text", (e) => e.textContent);
/** Start a conversation with an agent picked by name (more than one is on this computer). */
const agentNewWith = async (name) => {
  await palette("agent: new conversation with");
  await waitFor(async () => (await pickerRows()).includes(name), `${name} offered`);
  await type(name);
  await waitFor(async () => (await pickerRows())[0] === name, `${name} first`);
  await press("Enter");
  await waitFor(async () => (await page.$eval(".agent-title-agent", (e) => e.textContent)).includes(name) && (await agentTitle()) === "New conversation", `a conversation with ${name}`);
};
const openConversation = async (title) => {
  await palette("agent: open an earlier conversation");
  await waitFor(async () => (await pickerRows()).includes(title), `${title} listed`);
  await type(title);
  await waitFor(async () => (await pickerRows())[0] === title, `${title} first`);
  await press("Enter");
  await waitFor(async () => (await agentTitle()) === title, `${title} open`);
};

await check("the agent's model menu is small, below the question box and left of Send", async () => {
  const w = await agentFooter();
  assert(footerPlaced(w), JSON.stringify(w));
  assert(!(await page.$(".agent-head select")), "no menu at the top");
});

await check("the agent chat never stops in silence: a stream cut short and a full context window say so", async () => {
  await agentNewWith("Ollama");
  await agentAsk("Stop short");
  await waitFor(() => agentSays(".agent-msg.error", "Ollama stopped in the middle of the answer"), "the cut reported", 8000);
  assert(await agentSays(".agent-thinking pre", "Let me think about"), "the thinking so far kept");
  await agentIdle();
  await agentAsk("Run long");
  await waitFor(() => agentSays(".agent-msg.notice.warn", "The answer was cut off: it reached the end of the"), "the full context window reported", 8000);
  assert(await agentSays(".agent-msg.assistant .agent-text", "A long answer that"), "the answer so far kept");
  assert((await page.$eval(".agent-usage", (e) => e.textContent)) === "25% of context", "how much of the context it used");
  await agentIdle();
});

await check("a reload in the middle of an answer picks it up again, and the conversation is still there", async () => {
  await agentAsk("Answer slowly");
  await waitFor(() => agentSays(".agent-msg.assistant .agent-text", "Part one."), "the answer begun", 8000);
  assert(await page.$(".agent-status"), "a status line while it answers");
  await page.reload();
  await page.waitForSelector(".app");
  await palette("agent: show the chat");
  await page.waitForSelector(".agent-box");
  await waitFor(() => agentSays(".agent-msg.assistant .agent-text", "Part one. Part two. The end."), "the answer finished after the reload", 8000);
  assert(await agentSays(".agent-msg.user", "Stop short"), "the earlier questions too");
  assert((await agentTitle()) === "Stop short", "titled by its first question");
  await agentIdle();
});

await check("earlier conversations: listed newest first, opened, gone on with, and deleted", async () => {
  await palette("agent: open an earlier conversation");
  await waitFor(async () => {
    const rows = await pickerRows();
    return rows[0] === "Stop short" && rows.includes("What does Gamma link to?");
  }, "listed, newest first");
  await press("Escape");
  await openConversation("What does Gamma link to?");
  await waitFor(() => page.$('.agent-msg.assistant a[href="ox-note:Gamma"]'), "with its answers, links and all");
  const calls = ollamaCalls.length;
  await agentAsk("And again?");
  await waitFor(() => ollamaCalls.length > calls, "Ollama asked");
  assert(ollamaCalls[calls].messages.some((m) => m.role === "user" && m.content === "What does Gamma link to?"), "the conversation so far sent with it");
  await agentIdle();
  const chats = () => readdirSync(join(vault, ".ox/chats")).filter((f) => f.endsWith(".jsonl")).length;
  const before = chats();
  await palette("agent: open an earlier conversation");
  await type("Stop short");
  await waitFor(async () => (await pickerRows())[0] === "Stop short", "found");
  await chord(["Shift"], "Enter");
  await page.waitForSelector(".prompt .btn.primary");
  assert((await page.$eval(".prompt-title", (e) => e.textContent)).includes("Stop short"), "asks first");
  await press("y");
  await waitFor(() => chats() === before - 1, "its file gone");
  assert((await agentTitle()) === "What does Gamma link to?", "the open conversation stays");
});

await check("a harness over ACP (as Hermes or Claude Code): thinking, a change shown and written through Ox, models and modes, Stop, and on after a reload", async () => {
  await openNote("ACP target", "ACP target");
  await agentNewWith("Stand-in");
  await waitFor(() => page.$eval(".agent-model", (e) => e.value === "fast"), "its models in the menu", 15000);
  assert(await page.$(".agent-mode"), "and its modes");
  assert(footerPlaced(await agentFooter()), "in the same place");
  await agentAsk("Hello there");
  await waitFor(() => agentSays(".agent-msg.assistant .agent-text", "You said: Hello there"), "answered", 15000);
  assert(await agentSays(".agent-thinking pre", "Thinking about: Hello there"), "its thinking shown");
  // A change: shown as a diff, allowed with Enter, written through Ox into the open note.
  await agentAsk("write Agent/ACP target.md");
  await page.waitForSelector(".agent-approve .agent-diff");
  assert((await page.$eval(".agent-approve", (e) => e.textContent)).includes("+ Written by the stand-in agent."), "the change as a diff");
  await press("Enter");
  await waitFor(() => disk("Agent/ACP target.md") === "# ACP target\n\nA line.\nWritten by the stand-in agent.\n", "written", 8000);
  await waitFor(async () => (await page.$eval(".pane.active .cm-content", (e) => e.innerText)).includes("Written by the stand-in agent."), "the open note shows it");
  assert(readFileSync(join(vault, ".ox/agents.json"), "utf8").includes("ACP target"), "recorded as the agent's change");
  await waitFor(() => agentSays(".agent-tool", "Write Agent/ACP target.md"), "the tool call listed");
  // Its model and mode, from the footer's menus.
  await page.select(".agent-model", "deep");
  await waitFor(() => configToml().includes('stand-in = "deep"'), "the model remembered for its next conversation");
  await page.select(".agent-mode", "code");
  await waitFor(() => page.$eval(".agent-mode", (e) => e.value === "code"), "the mode changed");
  await agentAsk("model");
  await waitFor(() => agentSays(".agent-msg.assistant .agent-text", "Model: deep, mode: code"), "the agent uses them", 8000);
  // Stop.
  await agentAsk("slow");
  await waitFor(() => agentSays(".agent-msg.assistant .agent-text", "Working…"), "working", 8000);
  await waitFor(async () => (await page.$eval(".agent-send", (b) => b.textContent.trim())) === "Stop", "Stop offered");
  await page.click(".agent-send");
  await waitFor(() => agentSays(".agent-msg.notice", "Stopped."), "stopped", 8000);
  await agentIdle();
  // On after a reload: the same session of the agent.
  await page.reload();
  await page.waitForSelector(".app");
  await palette("agent: show the chat");
  await waitFor(async () => (await agentTitle()) === "Hello there", "the harness's conversation again");
  await agentAsk("history");
  await waitFor(() => agentSays(".agent-msg.assistant .agent-text", "Earlier: Hello there | write Agent/ACP target.md | model | slow"), "it goes on", 8000);
  await agentIdle();
  // Settings → Agents: listed, checked; another added to this computer's settings and removed.
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="agents"]');
  const row = (name) =>
    page.evaluate((n) => {
      const r = [...document.querySelectorAll(".settings .setting-row")].find((r) => r.querySelector(".setting-name")?.textContent === n);
      return r ? { status: r.querySelector(".setting-status")?.textContent, desc: r.querySelector(".setting-desc")?.textContent ?? "" } : null;
    }, name);
  const button = (name, label) =>
    page.evaluate(
      (n, l) => [...[...document.querySelectorAll(".settings .setting-row")].find((r) => r.querySelector(".setting-name")?.textContent === n).querySelectorAll("button")].find((b) => b.textContent.trim() === l).click(),
      name,
      label,
    );
  await waitFor(async () => (await row("Stand-in"))?.status === "Found", "listed as found");
  if (hasBwrap) assert((await row("Stand-in")).desc.includes("Notes-only conversations run in a sandbox"), "ready for notes-only conversations");
  else assert((await row("Stand-in")).desc.includes("cannot have a notes-only conversation"), "says why not");
  await button("Stand-in", "Check");
  await waitFor(async () => (await row("Stand-in"))?.desc.includes("Stand-in agent 1.0 answers"), "checked", 8000);
  await page.type('input[aria-label="Harness ID"]', "e2e-extra");
  await page.type('input[aria-label="Harness command line"]', "/bin/true --acp");
  await press("Enter");
  await waitFor(() => deviceToml().includes("[plugins.agent.agents.e2e-extra]") && deviceToml().includes('args = ["--acp"]'), "kept in this computer's settings");
  assert(!configToml().includes("e2e-extra"), "not in the vault's");
  await waitFor(async () => (await row("e2e-extra"))?.status === "Found", "listed");
  await button("e2e-extra", "Remove");
  await waitFor(async () => !deviceToml().includes("e2e-extra") && !(await row("e2e-extra")), "removed");
  assert(deviceToml().includes("[plugins.agent.agents.stand-in]"), "the other kept");
  await press("Escape");
  // Later checks use the first conversation.
  await openConversation("What does Gamma link to?");
});

await check("a notes-only conversation: only its notes go to the agent, chips add and take them off, and a harness in a sandbox cannot reach the vault", async () => {
  if (!hasBwrap) {
    // No sandbox on this computer: a harness is refused, saying why.
    await openNote("Scope brief", "Scope brief");
    await palette("agent: new conversation on this note");
    await waitFor(async () => (await pickerRows()).includes("Stand-in"), "the agents offered");
    await type("Stand-in");
    await press("Enter");
    await waitFor(() => page.evaluate(() => [...document.querySelectorAll(".notice")].some((n) => n.textContent.includes("bubblewrap"))), "refused, saying why");
    return;
  }
  const lastAnswer = () => agentTexts(".agent-msg.assistant .agent-text").then((t) => t[t.length - 1] ?? "");
  const answers = () => agentTexts(".agent-msg.assistant .agent-text").then((t) => t.length);
  /** Ask, and the new answer once the turn is over. */
  const reply = async (q) => {
    const n = await answers();
    await agentAsk(q);
    await waitFor(async () => (await answers()) > n, `an answer to ${q}`, 15000);
    await agentIdle();
    return lastAnswer();
  };
  const chips = () => agentTexts(".agent-note-name");
  await openNote("Scope brief", "Scope brief");
  await palette("agent: new conversation on this note");
  await waitFor(async () => (await pickerRows()).includes("Stand-in"), "the agents offered");
  assert((await page.$eval(".picker-input", (e) => e.placeholder)).includes("these notes only"), "asked for a notes-only conversation");
  await type("Stand-in");
  await waitFor(async () => (await pickerRows())[0] === "Stand-in", "Stand-in first");
  await press("Enter");
  await waitFor(async () => (await page.$eval(".agent-title-agent", (e) => e.textContent)).includes("Stand-in") && (await agentTitle()) === "New conversation", "a conversation with the stand-in");
  await waitFor(async () => JSON.stringify(await chips()) === '["Scope brief"]', "the open note as its one note");
  assert((await page.$eval(".agent-title-only", (e) => e.textContent)) === "only 1 note", "marked at the top");
  const empty = await page.$eval(".agent-empty", (e) => e.textContent);
  assert(empty.includes("sees the notes below, and nothing else of the vault") && empty.includes("sandbox"), empty);
  assert(!(await page.$(".agent-context input[type=checkbox]")), "no note-text box: the notes' text always goes");
  // The note's text went with the first question, and nothing of the other.
  let a = await reply("context");
  assert(a.includes("the heron flies at dawn") && !a.includes("quetzal"), a);
  // Its own tools find the vault empty; Ox's tools, through the `ox mcp` it was given, reach the one note.
  a = await reply(`ls ${vault}`);
  assert(a.includes(`Listing ${vault}: []`), a);
  a = await reply(`cat ${join(vault, "Scoped/Launch secret.md")}`);
  assert(a.startsWith("Could not read"), a);
  a = await reply("tools");
  assert(a.includes("read_note") && a.includes("write_note") && !a.includes("backlinks") && !a.includes("query"), a);
  a = await reply('tool read_note {"path":"Scope brief"}');
  assert(a.includes("the heron flies at dawn"), a);
  a = await reply('tool read_note {"path":"Launch secret"}');
  assert(a.startsWith("Tool error") && a.includes("is not one of the notes in this conversation") && !a.includes("quetzal"), a);
  a = await reply(`fsread ${join(vault, "Scoped/Launch secret.md")}`);
  assert(a.startsWith("Ox refused"), a);
  // /tmp and the session's runtime folder (its D-Bus, systemd's socket) are the sandbox's own.
  a = await reply("ls /tmp");
  assert(a.startsWith("Listing /tmp") && !a.includes(basename(exportDir)), a);
  if (process.env.XDG_RUNTIME_DIR) {
    a = await reply(`ls ${process.env.XDG_RUNTIME_DIR}`);
    assert(a.startsWith("Listing") && !a.includes("bus"), a);
  }
  // Another note open: it is not sent, and the foot offers to add it.
  await openNote("Launch secret", "Launch secret");
  await waitFor(() => agentSays(".agent-not-here", "Launch secret is not in this conversation"), "the open note is not in it");
  a = await reply("context");
  assert(!a.includes("Launch secret") && !a.includes("quetzal"), a);
  // Ox without focus (the desktop app behind another window): a note opened from outside, here
  // through MCP, is still the open note to the panel.
  const other = await browser.newPage();
  const mcp = mcpClient();
  try {
    await other.bringToFront();
    await waitFor(() => page.evaluate(() => !document.hasFocus()), "Ox without focus");
    await mcp.request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "claude-code", version: "e2e" } });
    const o = await mcp.tool("open_note", { path: "Scope extra" });
    assert(!o.error, o.text);
    await waitFor(() => agentSays(".agent-not-here", "Scope extra is not in this conversation"), "the panel follows it");
  } finally {
    mcp.close();
    await other.close();
    await page.bringToFront();
  }
  await openNote("Launch secret", "Launch secret");
  await waitFor(() => agentSays(".agent-not-here", "Launch secret is not in this conversation"), "Launch secret open again");
  await page.click(".agent-not-here .btn");
  await waitFor(async () => JSON.stringify(await chips()) === '["Scope brief","Launch secret"]', "added");
  a = await reply('tool read_note {"path":"Launch secret"}');
  assert(a.includes("quetzal-4321"), `reached at once: ${a}`);
  // Taken off with its ×: out of reach again, and the agent is told.
  await page.evaluate(() => [...document.querySelectorAll(".agent-note")].find((c) => c.textContent.includes("Launch secret")).querySelector(".agent-note-off").click());
  await waitFor(async () => JSON.stringify(await chips()) === '["Scope brief"]', "taken off");
  a = await reply("context");
  assert(a.includes("no longer reach them: Scoped/Launch secret.md") && !a.includes("heron"), `told once, and the other note not sent again: ${a}`);
  a = await reply('tool read_note {"path":"Launch secret"}');
  assert(a.includes("is not one of the notes"), a);
  const file = readdirSync(join(vault, ".ox/chats")).map((f) => readFileSync(join(vault, ".ox/chats", f), "utf8")).find((t) => t.includes('"access":"notes"'));
  assert(file && file.includes("Scoped/Scope brief.md"), "kept with the conversation");
  // Chosen in a picker: the open note first, Enter adds another, Start begins (here with Ollama).
  await palette("agent: new conversation on chosen notes");
  await waitFor(async () => (await pickerRows())[0] === "Start with this note", "Start with the open note");
  await type("Scope brief");
  await waitFor(async () => (await pickerRows())[0] === "Scope brief", "the note found");
  await press("Enter");
  await waitFor(async () => (await pickerRows())[0] === "Start with these 2 notes", "two chosen");
  await press("Enter");
  await waitFor(async () => (await pickerRows()).includes("Ollama"), "then the agent");
  await type("Ollama");
  await waitFor(async () => (await pickerRows())[0] === "Ollama", "Ollama first");
  await press("Enter");
  await waitFor(async () => JSON.stringify(await chips()) === '["Launch secret","Scope brief"]', "a conversation on both");
  assert(!(await page.$eval(".agent-empty", (e) => e.textContent)).includes("sandbox"), "Ox's own agent needs none");
  // At phone width (Ox's own agent has notes-only conversations on Android): the chips fit. Only
  // the width changes: making the page mobile would reload it, and with it the panel.
  const sides = await page.evaluate(() => ({ left: !!document.querySelector(".sidebar.left"), right: !!document.querySelector(".sidebar.right") }));
  try {
    await page.setViewport({ width: 412, height: 860 });
    await waitFor(() => page.$(".app.phone"), "the phone layout");
    await palette("agent: show the chat");
    await waitFor(async () => JSON.stringify(await chips()) === '["Launch secret","Scope brief"]', "the chips on the phone").catch(async (e) => {
      if (process.env.OX_E2E_DEBUG) await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, "phone-chips.png") });
      const seen = await page.evaluate(() => ({ chips: [...document.querySelectorAll(".agent-note-name")].map((n) => n.textContent), drawer: document.querySelector(".sidebar.right")?.className ?? null, title: document.querySelector(".agent-title-text")?.textContent ?? null }));
      throw new Error(`${e.message}: ${JSON.stringify(seen)}`);
    });
    const fit = await page.evaluate(() =>
      [...document.querySelectorAll(".agent-note, .agent-note-add, .agent-box")].every((e) => {
        const r = e.getBoundingClientRect();
        return r.width > 0 && r.left >= 0 && r.right <= 412;
      }),
    );
    assert(fit, "the chips, + and the box fit the phone");
  } finally {
    await page.setViewport({ width: 1400, height: 900 });
    await waitFor(async () => !(await page.$(".app.phone")), "the desktop layout again");
    for (const side of ["left", "right"]) {
      if (sides[side] && !(await page.$(`.sidebar.${side}`))) await palette(`show ${side} sidebar`);
      await waitFor(async () => !!(await page.$(`.sidebar.${side}`)) === sides[side], `the ${side} sidebar as it was`);
    }
  }
  // Later checks use the first conversation.
  await palette("agent: show the chat");
  await openConversation("What does Gamma link to?");
});

await check("tabs: drag to reorder, onto a pane's lower half to split it, and back into a tab bar", async () => {
  await focusUnpinned();
  await openNote("Gamma", "Gamma");
  await palette("new tab");
  await openNote("Beta", "Beta");
  const leafId = (await state()).active.id;
  const titles = (id) => page.$$eval(`[data-leaf="${id}"] .tab .tab-title`, (els) => els.map((e) => e.textContent));
  const before = await titles(leafId);
  // Fire HTML drag events the way the browser does (headless Chrome cannot drag with the mouse).
  const drag = (fromSel, toSel, where) =>
    page.evaluate(
      async (fromSel, toSel, where) => {
        const dt = new DataTransfer();
        const from = document.querySelector(fromSel);
        from.dispatchEvent(new DragEvent("dragstart", { dataTransfer: dt, bubbles: true }));
        await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
        const to = document.querySelector(toSel);
        const r = to.getBoundingClientRect();
        const at = { clientX: r.left + r.width * where[0], clientY: r.top + r.height * where[1] };
        to.dispatchEvent(new DragEvent("dragover", { dataTransfer: dt, bubbles: true, cancelable: true, ...at }));
        await new Promise((r) => requestAnimationFrame(r));
        const hint = document.querySelector(".pane-drop-hint")?.className ?? null;
        window.__dragInfo = { from: from.textContent, fromClass: from.className, to: to.className, marker: [...document.querySelectorAll(".drop-before")].map((e) => e.className) };
        to.dispatchEvent(new DragEvent("drop", { dataTransfer: dt, bubbles: true, cancelable: true, ...at }));
        from.dispatchEvent(new DragEvent("dragend", { dataTransfer: dt, bubbles: true }));
        return hint;
      },
      fromSel,
      toSel,
      where,
    );
  // The last tab to the front of the bar.
  const last = before.length;
  await drag(`[data-leaf="${leafId}"] .tab:nth-child(${last})`, `[data-leaf="${leafId}"] .tab:first-child`, [0.1, 0.5]);
  const moved = before[last - 1];
  const reordered = await titles(leafId);
  assert(reordered[0] === moved && reordered.length === before.length, JSON.stringify({ before, reordered, info: await page.evaluate(() => window.__dragInfo) }));
  // That tab onto the pane's lower half: a new pane below with it.
  const panes = (await state()).panes.length;
  const hint = await drag(`[data-leaf="${leafId}"] .tab:first-child`, `[data-leaf="${leafId}"] .pane-drop`, [0.5, 0.9]);
  assert(hint?.includes("bottom"), `bottom half shown: ${hint}`);
  await waitFor(async () => (await state()).panes.length === panes + 1, "a new pane");
  const st = await state();
  assert(st.active.tab === moved && st.active.id !== leafId, `${moved} in the new pane, active`);
  const box = (id) => page.$eval(`[data-leaf="${id}"]`, (e) => (({ top, bottom, left }) => ({ top, bottom, left }))(e.getBoundingClientRect()));
  const above = await box(leafId);
  const below = await box(st.active.id);
  assert(below.top >= above.bottom - 2 && Math.abs(below.left - above.left) < 2, `stacked below the old pane: ${JSON.stringify({ above, below })}`);
  assert(!(await titles(leafId)).includes(moved), "moved, not copied");
  // And back into the first pane's tab bar: the emptied pane closes.
  await drag(`[data-leaf="${st.active.id}"] .tab:first-child`, `[data-leaf="${leafId}"] .tabs`, [0.99, 0.5]);
  await waitFor(async () => (await state()).panes.length === panes, "pane closed again");
  assert((await titles(leafId)).includes(moved), `${moved} back in the bar`);
  assert(!(await page.$(".pane-drop")), "no drop overlay left behind");
});

await check("a file dragged from the tree onto a pane's right half opens in a new pane there", async () => {
  await palette("focus file tree");
  await page.waitForSelector(".tree-row.kind-markdown");
  await focusUnpinned();
  const panes = (await state()).panes.length;
  const leafId = (await state()).active.id;
  const name = await page.evaluate(async (leafId) => {
    const dt = new DataTransfer();
    // The first note at the top level of the tree.
    const row = [...document.querySelectorAll(".tree-row.kind-markdown")].find((r) => r.style.paddingLeft === "8px");
    row.dispatchEvent(new DragEvent("dragstart", { dataTransfer: dt, bubbles: true }));
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    const to = document.querySelector(`[data-leaf="${leafId}"] .pane-drop`);
    const r = to.getBoundingClientRect();
    const at = { clientX: r.right - 10, clientY: r.top + r.height / 2 };
    to.dispatchEvent(new DragEvent("dragover", { dataTransfer: dt, bubbles: true, cancelable: true, ...at }));
    to.dispatchEvent(new DragEvent("drop", { dataTransfer: dt, bubbles: true, cancelable: true, ...at }));
    row.dispatchEvent(new DragEvent("dragend", { dataTransfer: dt, bubbles: true }));
    return row.querySelector(".tree-name").textContent.trim();
  }, leafId);
  await waitFor(async () => (await state()).panes.length === panes + 1 && (await activeTab()) === name, `${name} opened in a new pane`);
  await palette("close pane");
  await waitFor(async () => (await state()).panes.length === panes, "closed again");
});

// Panels in tabs (P16): a sidebar panel moved into a pane as a tab that does not close.
/** Drag one element onto another with HTML drag events, dropping at a fraction of the target's
 * box; returns the drop hint shown on a pane, if any. */
const dragOnto = (fromSel, toSel, where) =>
  page.evaluate(
    async (fromSel, toSel, where) => {
      const dt = new DataTransfer();
      const from = document.querySelector(fromSel);
      from.dispatchEvent(new DragEvent("dragstart", { dataTransfer: dt, bubbles: true }));
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      const to = document.querySelector(toSel);
      const r = to.getBoundingClientRect();
      const at = { clientX: r.left + r.width * where[0], clientY: r.top + r.height * where[1] };
      to.dispatchEvent(new DragEvent("dragover", { dataTransfer: dt, bubbles: true, cancelable: true, ...at }));
      await new Promise((r) => requestAnimationFrame(r));
      const hint = document.querySelector(".pane-drop-hint")?.className ?? null;
      to.dispatchEvent(new DragEvent("drop", { dataTransfer: dt, bubbles: true, cancelable: true, ...at }));
      from.dispatchEvent(new DragEvent("dragend", { dataTransfer: dt, bubbles: true }));
      return hint;
    },
    fromSel,
    toSel,
    where,
  );
const paneTitles = (id) => page.$$eval(`[data-leaf="${id}"] .tab .tab-title`, (els) => els.map((e) => e.textContent));
const noticeTexts = () => page.$$eval(".notice", (n) => n.map((x) => x.textContent));
const clearNotices = () => page.$$eval(".notice", (ns) => ns.forEach((n) => n.click()));
/** The pane notes open in for these checks: the widest unpinned one, unzoomed and active (a
 * click on a narrow pane's tab bar can land on its buttons). */
const mainPane = async () => {
  await press("Escape");
  if (await page.$(".pane.zoomed")) await runCommandNamed("Zoom or unzoom pane");
  const id = await page.$$eval(".pane", (ps) =>
    ps
      .filter((p) => !p.classList.contains("pinned") && !p.querySelector(".tab.active")?.textContent.includes("Terminal"))
      .map((p) => ({ id: p.dataset.leaf, w: p.getBoundingClientRect().width }))
      .sort((a, b) => b.w - a.w)[0].id,
  );
  await page.$eval(`[data-leaf="${id}"] .tabbar .tabs`, (el) => el.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 })));
  await waitFor(async () => (await state()).active?.id === id, "the main pane active");
  return id;
};
/** Every panel in a tab back to its sidebar, so that a failed check leaves none behind; and the
 * layout saved so, as a check after this one may reload the page (setting a phone's viewport
 * does). */
const panelsBack = async () => {
  await press("Escape");
  for (let i = 0; i < 5; i++) {
    const id = await page
      .$eval(".tab[data-panel-tab]", (t) => {
        t.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
        return t.dataset.panelTab;
      })
      .catch(() => null);
    if (!id) break;
    await runCommandNamed("Move panel back to the sidebar");
    await waitFor(async () => !(await page.$(`.tab[data-panel-tab="${id}"]`)), `${id} back in its sidebar`);
  }
  await waitFor(() => !existsSync(join(vault, ".ox/workspace.json")) || !disk(".ox/workspace.json").includes("ox:panel:"), "the layout saved without panel tabs", 5000);
};
/** Show a tab as a mousedown on it does (a click on a tab at the end of a crowded tab bar can
 * land on the pane's buttons drawn over it). */
const selectTabEl = (sel) => page.$eval(sel, (t) => t.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 })));
/** Run a command from the palette once it is the first row. (The palette fills its rows as it
 * can: Enter pressed before then runs whichever command was first, such as the one used last.)
 * The query goes into the palette's own field, so that no key can land in a note. */
const runCommandNamed = async (title) => {
  await chord(["Control"], "p");
  await page.waitForSelector(".picker-input");
  await page.$eval(
    ".picker-input",
    (i, v) => {
      i.value = v;
      i.dispatchEvent(new Event("input", { bubbles: true }));
    },
    title.toLowerCase(),
  );
  let rows = [];
  await waitFor(async () => (rows = await pickerRows())[0] === title, `${title} first in the palette`).catch(async (e) => {
    const open = await page.evaluate(() => {
      const m = document.querySelector(".modal");
      return m ? `${m.className}: ${m.textContent.slice(0, 160)}` : "no modal";
    });
    throw new Error(`${e.message}: the palette shows ${JSON.stringify(rows.slice(0, 4))}; open: ${open}`);
  });
  await press("Enter");
};
/** Move a panel to a tab with the command, once the panel picker (not the palette before it)
 * shows the panel first. */
const panelToTab = async (title) => {
  await runCommandNamed("Move a panel to a tab");
  await waitFor(async () => (await pickerRows()).includes("Files"), "the panel picker");
  await page.$eval(
    ".picker-input",
    (i, v) => {
      i.value = v;
      i.dispatchEvent(new Event("input", { bubbles: true }));
    },
    title.toLowerCase(),
  );
  let rows = [];
  await waitFor(async () => (rows = await pickerRows())[0] === title, `${title} first in the panel picker`).catch(async (e) => {
    const more = await page.evaluate(() => ({
      inputs: [...document.querySelectorAll(".picker-input")].map((i) => `${i.placeholder}=${i.value}`),
      tabs: [...document.querySelectorAll(".tab")].map((t) => t.textContent),
      side: [...document.querySelectorAll("[data-panel]")].map((b) => b.dataset.panel),
    }));
    throw new Error(`${e.message}: rows ${JSON.stringify(rows)}; ${JSON.stringify(more)}`);
  });
  await press("Enter");
  await waitTab(title);
};

await check("the Agent chat dragged from the sidebar onto a pane becomes a tab that does not close", async () => {
  try {
    const main = await mainPane();
    const order = (await sideTabs("right"))[0];
    const at = order.indexOf("Agent");
    assert(at >= 0, JSON.stringify(order));
    const panes = (await state()).panes.length;
    // Onto the lower half of the pane notes open in: a new pane there, holding the chat. (Below,
    // not beside: the column it makes goes again with the pane, leaving the panes' widths as
    // the checks after this one expect them.)
    const hint = await dragOnto('.sidebar.right .side-tab-list button[data-panel="agent"]', `[data-leaf="${main}"] .pane-drop`, [0.5, 0.95]);
    assert(hint?.includes("bottom"), `the lower half shown as the target: ${hint}`);
    await waitTab("Agent");
    const agentPane = (await state()).active.id;
    assert(agentPane !== main && (await state()).panes.length === panes + 1, "a new pane");
    assert(!(await sideTabs("right")).flat().includes("Agent"), "out of the sidebar");
    assert(await page.$(".pane.active .panel-in-tab .agent-panel"), "the chat drawn in the pane");
    assert(await page.$(".pane.active .agent-msg.assistant"), "the conversation went with it");
    assert(!(await page.$('.tab[data-panel-tab="agent"] .tab-close')), "no × on its tab");
    assert(!(await page.$(".pane-drop")), "no drop overlay left behind");
    assert(!(await page.$(".sidebar .panel-drop")), "nor the sidebars'");
    await waitFor(() => page.evaluate(() => document.activeElement?.classList.contains("agent-box")), "the chat's box has the keyboard");
    assert(!(await page.$eval(".statusbar", (e) => e.textContent.includes("ox:panel"))), "no path in the status bar");

    // Ctrl+W, middle-click and Close pane leave it, and say how it goes.
    await clearNotices();
    await chord(["Control"], "w");
    await waitFor(async () => (await noticeTexts()).some((n) => n.includes("Agent panel stays open")), "a notice says why");
    assert((await noticeTexts()).some((n) => n.includes("turning off the Agent chat plugin closes it")), JSON.stringify(await noticeTexts()));
    await page.$eval('.tab[data-panel-tab="agent"]', (t) => t.dispatchEvent(new MouseEvent("mousedown", { button: 1, bubbles: true })));
    await runCommandNamed("Close pane");
    await waitFor(async () => (await noticeTexts()).some((n) => n.includes("This pane holds the Agent panel")), "the pane stays, and says why");
    assert((await state()).panes.length === panes + 1 && (await paneTitles(agentPane)).join() === "Agent", "tab and pane still there");
    await clearNotices();

    // A link in the chat opens in another pane, never over the chat.
    await page.$eval(`[data-leaf="${agentPane}"] .agent-msg.assistant a[href="ox-note:Gamma"]`, (a) => a.click());
    await waitTab("Gamma");
    assert((await state()).active.id !== agentPane, "in another pane");
    assert((await paneTitles(agentPane)).join() === "Agent", "the chat's pane keeps it");

    // Dragged back onto the right sidebar's tab row, at the place it came from: its pane closes.
    const rest = (await sideTabs("right"))[0];
    const target = at < rest.length ? `.sidebar.right .side-tab-list button[data-panel]:nth-child(${at + 1})` : ".sidebar.right .side-tabs-end";
    await dragOnto('.tab[data-panel-tab="agent"]', target, [0.05, 0.5]);
    await waitFor(async () => JSON.stringify((await sideTabs("right"))[0]) === JSON.stringify(order), `back in its place (${JSON.stringify(order)})`);
    await waitFor(async () => (await state()).panes.length === panes, "its pane, left empty, closed");
    assert(await page.$(".sidebar.right .agent-panel"), "shown in the sidebar");
    assert(!(await page.$(".sidebar .drop-before")), "no drop marker left behind");
  } finally {
    await panelsBack();
  }
});

await check("the outline moved to a tab by command shows the note beside it, and goes back by command", async () => {
  try {
    await mainPane();
    await openNote("Long read", "Long read");
    const leafId = (await state()).active.id;
    const order = (await sideTabs("right"))[0];
    await runCommandNamed("Move a panel to a tab");
    await waitFor(async () => (await pickerRows()).includes("Files"), "the panel picker");
    const offered = await pickerRows();
    assert(offered.includes("Outline") && offered.includes("Files"), `every panel in a sidebar is offered: ${JSON.stringify(offered)}`);
    await type("Outline");
    await press("Enter");
    await waitTab("Outline");
    // Its own tab is active, and it shows the note it was opened beside.
    await waitFor(() => page.$$eval(".pane.active .panel-in-tab .outline-row", (rs) => rs.some((r) => r.textContent.includes("Part 2"))), "the note's headings");
    // A heading clicked: the note comes forward.
    await page.evaluate(() => [...document.querySelectorAll(".pane.active .panel-in-tab .outline-row")].find((r) => r.textContent.includes("Part 2")).click());
    await waitTab("Long read");
    assert((await state()).active.id === leafId, "in its pane");
    // Back: the outline's tab, then the command.
    await selectTabEl('.tab[data-panel-tab="outline"]');
    await waitTab("Outline");
    await runCommandNamed("Move panel back to the sidebar");
    await waitFor(async () => !(await page.$('.tab[data-panel-tab="outline"]')), "the tab gone");
    await waitFor(async () => (await sideTabs("right"))[0].includes("Outline"), "back in the right sidebar");
    assert(await page.$(".sidebar.right .outline"), "shown there");
    // Its old place, as other checks find it (a plain move within the sidebar).
    await dragOnto('.sidebar.right .side-tab-list button[data-panel="outline"]', ".sidebar.right .side-tab-list button[data-panel]:first-child", [0.05, 0.5]);
    await waitFor(async () => JSON.stringify((await sideTabs("right"))[0]) === JSON.stringify(order), "in its old place");
  } finally {
    await panelsBack();
  }
});

await check("turning a plugin off closes its panel's tab; on again, the panel is back in its sidebar", async () => {
  try {
    await mainPane();
    const beside = await activeTab();
    await panelToTab("Agent");
    // The chat, in the tab in front of the note, still names that note as the one it is about.
    await waitFor(async () => (await page.$eval(".pane.active .panel-in-tab .agent-context", (c) => c.textContent)).includes(beside), `the chat about ${beside}`);
    const flip = () => page.$eval('.plugin-row[data-plugin="agent"] .switch', (s) => s.click());
    await chord(["Control"], ",");
    await page.waitForSelector(".settings");
    await page.click('.settings-nav-item[data-section="plugins"]');
    await flip();
    await waitFor(() => /\[plugins\.agent\][^[]*enabled = false/.test(configToml()), "enabled = false written");
    await press("Escape");
    await waitFor(async () => !(await page.$('.tab[data-panel-tab="agent"]')), "the tab closed");
    assert(!(await page.$(".agent-panel")), "the chat is nowhere");
    await chord(["Control"], ",");
    await page.waitForSelector(".settings");
    await page.click('.settings-nav-item[data-section="plugins"]');
    await flip();
    await waitFor(() => /\[plugins\.agent\][^[]*enabled = true/.test(configToml()), "enabled = true written");
    await press("Escape");
    await waitFor(async () => (await sideTabs("right"))[0].includes("Agent"), "back in the right sidebar");
    assert(!(await page.$('.tab[data-panel-tab="agent"]')), "and not in a tab");
  } finally {
    await panelsBack();
  }
});

await check("a database (.base file) opens as a table, sorted as the base says, and switches to cards", async () => {
  // Room to work: close the terminal an earlier check left open.
  await page.evaluate(() => [...document.querySelectorAll(".tab")].find((t) => t.textContent.includes("Terminal"))?.querySelector(".tab-close")?.click());
  await waitFor(async () => !(await state()).panes.some((p) => p.tab === "Terminal"), "terminal closed");
  await focusUnpinned();
  await chord(["Control"], "o");
  await type("Books.base");
  await waitFor(async () => ((await pickerRows())[0] ?? "").endsWith("Books.base"), "the base first in the switcher");
  await press("Enter");
  await waitTab("Books.base");
  await page.waitForSelector(".pane.active .db-table tbody tr");
  const heads = await page.$$eval(".pane.active .db-table th", (els) => els.map((e) => e.firstChild.textContent.trim()));
  assert(await page.$eval(".pane.active .db-table th:nth-child(3) .db-sort", (e) => e.textContent.includes("↓")), "the base's sort is shown");
  assert(JSON.stringify(heads) === JSON.stringify(["file name", "Author", "year", "age", "read"]), JSON.stringify(heads));
  const names = () => page.$$eval(".pane.active .db-table tbody tr td:first-child", (els) => els.map((e) => e.textContent));
  assert(JSON.stringify(await names()) === '["Ubik","Dune","Emma"]', "sorted by year, newest first");
  const dune = await page.$$eval(".pane.active .db-table tbody tr", (rows) => rows.find((r) => r.textContent.includes("Dune")).children[3].textContent);
  assert(dune.trim() === "61", `formula: ${dune}`);
  await page.$eval(".pane.active .db-table th:first-child", (th) => th.click());
  await waitFor(async () => JSON.stringify(await names()) === '["Dune","Emma","Ubik"]', "sorted by a click on the column");
  await waitFor(() => disk("Books/Books.base").includes("    sort:\n      - property: file.name\n        direction: ASC\n"), "the sort saved in the base");
  // Group by a column, saved too, then no grouping again.
  await page.select(".pane.active .db-group-by select", "author");
  await waitFor(() => page.$$eval(".pane.active .db-group", (g) => g.length === 3), "three groups");
  assert(disk("Books/Books.base").includes("    groupBy:\n      property: author\n      direction: ASC\n"), "groupBy saved");
  await page.select(".pane.active .db-group-by select", "");
  await waitFor(async () => !disk("Books/Books.base").includes("groupBy") && !(await page.$(".pane.active .db-group")), "grouping removed");
  // Edit a number, and tick a checkbox: both go into the notes' frontmatter.
  await page.evaluate(() => {
    const row = [...document.querySelectorAll(".pane.active .db-table tbody tr")].find((r) => r.textContent.includes("Dune"));
    row.children[2].dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
  });
  await page.waitForSelector(".pane.active .db-cell-input");
  await page.$eval(".pane.active .db-cell-input", (i) => i.select());
  await type("1966");
  await press("Enter");
  await waitFor(() => disk("Books/Dune.md").includes("\nyear: 1966\n") && disk("Books/Dune.md").includes("author: Frank Herbert\n"), "year written, the rest kept", 5000);
  await page.evaluate(() => {
    const row = [...document.querySelectorAll(".pane.active .db-table tbody tr")].find((r) => r.textContent.includes("Emma"));
    row.querySelector("input[type=checkbox]").click();
  });
  await waitFor(() => disk("Books/Emma.md").includes("read: true"), "checkbox written", 5000);
  // The middle button on a title: a new tab.
  const tabs = await page.$$eval(".pane.active .tab", (t) => t.length);
  await page.evaluate(() => {
    const a = [...document.querySelectorAll(".pane.active .db-title-link")].find((x) => x.textContent === "Ubik");
    a.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 1 }));
    a.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, cancelable: true, button: 1 }));
  });
  await waitTab("Ubik");
  assert((await page.$$eval(".pane.active .tab", (t) => t.length)) === tabs + 1, "in a new tab");
  await chord(["Control"], "w");
  // Closing a tab shows its right-hand neighbour: go back to the base.
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .tab")].find((t) => t.textContent.includes("Books.base")).dispatchEvent(new MouseEvent("mousedown", { bubbles: true })));
  await waitTab("Books.base");
  await page.type(".pane.active .db-filter", "austen");
  await waitFor(async () => JSON.stringify(await names()) === '["Emma"]', "filtered");
  await page.$eval(".pane.active .db-filter", (el) => {
    el.value = "";
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .db-views button")].find((b) => b.textContent === "Cards").click());
  await waitFor(() => page.$$eval(".pane.active .db-card", (els) => els.length === 3), "three cards");
  await chord(["Control"], "e");
  await waitFor(() => page.evaluate(() => !!document.querySelector(".pane.active .cm-content")?.textContent.includes("views:")), "the base's YAML");
  await chord(["Control"], "e");
  await page.waitForSelector(".pane.active .db-view");
});

await check("a base block and an embedded base are drawn inside a note", async () => {
  await openNote("Reading", "Reading");
  await waitFor(() => page.$$eval(".pane.active .ox-base-block .db-table tbody tr", (rows) => rows.length === 1 && rows[0].textContent.includes("Dune")), "the block's one row");
  await waitFor(() => page.$$eval(".pane.active .cm-ox-embed .db-card", (els) => els.length === 3), "the embed's cards view");
  // A sort chosen in a block is written into the block.
  await page.$eval(".pane.active .ox-base-block .db-table th:nth-child(2)", (th) => th.click());
  await waitFor(() => /```base\n[\s\S]*    sort:\n      - property: rating\n        direction: ASC\n```/.test(disk("Reading.md")), "sort saved in the block", 5000);
});

await check("a database's columns can be frozen, and stay in view as the table scrolls sideways", async () => {
  await focusUnpinned();
  await chord(["Control"], "o");
  await type("Wide shelf.base");
  await waitFor(async () => ((await pickerRows())[0] ?? "").endsWith("Wide shelf.base"), "the base first in the switcher");
  await press("Enter");
  await waitTab("Wide shelf.base");
  await page.waitForSelector(".pane.active .db-table tbody tr");
  const heads = () => page.$$eval(".pane.active .db-table thead th", (els) => els.map((e) => e.firstChild.textContent.trim()));
  const base = () => disk("Wide shelf.base");
  // From the keyboard: the command opens the Freeze menu, a checkbox per column.
  await palette("database freeze columns");
  await page.waitForSelector(".pane.active .db-freeze-menu input");
  const tick = (name) =>
    page.evaluate((n) => [...document.querySelectorAll(".pane.active .db-freeze-row")].find((r) => r.textContent.trim() === n).querySelector("input").click(), name);
  await tick("year");
  await waitFor(() => base().includes("    frozenColumns:\n      - year\n"), "the frozen column saved in the base");
  await waitFor(async () => (await heads()).join() === "year,file name,author,rating,read", "a frozen column comes first");
  await tick("file name");
  await waitFor(() => base().includes("    frozenColumns:\n      - file.name\n      - year\n"), "both saved, in the view's order");
  await waitFor(async () => (await heads()).join() === "file name,year,author,rating,read", "frozen columns first, in the view's order");
  await press("Escape");
  await waitFor(async () => !(await page.$(".pane.active .db-freeze-menu")), "Escape closes the menu");
  assert((await page.$eval(".pane.active .db-freeze-btn", (b) => b.textContent)) === "Freeze (2)", "the button counts them");
  // Scrolled sideways, the frozen columns stay where they were; the others move.
  const lefts = () =>
    page.evaluate(() => {
      const xs = (sel) => [...document.querySelectorAll(sel)].map((e) => Math.round(e.getBoundingClientRect().left));
      return { head: xs(".pane.active .db-table thead th"), row: xs(".pane.active .db-table tbody tr:first-child td") };
    });
  const before = await lefts();
  await page.$eval(".pane.active .db-table-wrap", (w) => (w.scrollLeft = 600));
  await waitFor(async () => {
    const after = await lefts();
    return (
      after.head[0] === before.head[0] && after.head[1] === before.head[1] && after.row[0] === before.row[0] && after.row[1] === before.row[1] && after.head[2] <= before.head[2] - 590 && after.row[2] <= before.row[2] - 590
    );
  }, `frozen columns stay, the rest scroll (${JSON.stringify(before)})`);
  // Unfrozen: the base as it was.
  await page.$eval(".pane.active .db-table-wrap", (w) => (w.scrollLeft = 0));
  await page.click(".pane.active .db-freeze-btn");
  await tick("file name");
  await waitFor(() => base().includes("    frozenColumns:\n      - year\n"), "one left");
  await waitFor(async () => (await heads()).join() === "year,file name,author,rating,read", "the table shows it");
  await tick("year");
  await waitFor(() => !base().includes("frozenColumns"), "the key taken out");
  await waitFor(async () => (await heads()).join() === "file name,author,year,rating,read", "the view's own order again");
  await press("Escape");
});

await check("Banners: an image across the top of a note, moved by dragging, locked, removed and added", async () => {
  await roomForNotes();
  await openNote("Banner note", "Banner note");
  await page.waitForSelector(".pane.active .ox-banner-img[src]");
  await waitFor(() => page.$eval(".pane.active .ox-banner-img", (i) => i.naturalWidth === 400), "the image loaded");
  // From one edge of the editor to the other, from its top.
  const geo = () =>
    page.evaluate(() => {
      const f = document.querySelector(".pane.active .ox-banner-frame").getBoundingClientRect();
      const sc = document.querySelector(".pane.active .cm-scroller");
      const s = sc.getBoundingClientRect();
      return { left: Math.round(f.left - s.left), right: Math.round(s.left + sc.clientWidth - f.right), top: Math.round(f.top - s.top), h: Math.round(f.height) };
    });
  await waitFor(async () => JSON.stringify(await geo()) === JSON.stringify({ left: 0, right: 0, top: 0, h: 250 }), `edge to edge (${JSON.stringify(await geo())})`);
  assert((await page.$eval(".pane.active .ox-banner-img", (i) => i.style.objectPosition)) === "50% 50%", "the crop in the middle");
  await heightsAgree("a banner");
  // Dragged down: more of the top shows, written into the frontmatter.
  const drag = async (dy) => {
    const b = await (await page.$(".pane.active .ox-banner-frame")).boundingBox();
    await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
    await page.mouse.down();
    await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2 + dy, { steps: 6 });
    await page.mouse.up();
  };
  await drag(80);
  await waitFor(() => /\nbanner_y: 0\.(\d+)\n/.test(disk("Banner note.md")) && Number(/\nbanner_y: ([\d.]+)\n/.exec(disk("Banner note.md"))[1]) < 0.5, "banner_y moved up the image");
  const y = /\nbanner_y: ([\d.]+)\n/.exec(disk("Banner note.md"))[1];
  assert((await page.$eval(".pane.active .ox-banner-img", (i) => i.style.objectPosition)) === `50% ${Math.round(Number(y) * 100000) / 1000}%`, "the crop shows it");
  assert(disk("Banner note.md").startsWith('---\nbanner: "![[tall.svg]]"\nbanner_y: '), "only its line changed");
  // Locked, a drag moves nothing.
  await palette("banners lock or unlock");
  await waitFor(() => disk("Banner note.md").includes("\nbanner_lock: true\n"), "banner_lock written");
  await drag(80);
  await sleep(600);
  assert(disk("Banner note.md").includes(`\nbanner_y: ${y}\n`), "a locked banner stays");
  // Source view shows the YAML only.
  await editorFocused();
  await chord(["Control"], "e");
  await waitFor(async () => !(await page.$(".pane.active .ox-banner")), "no banner in source view");
  await chord(["Control"], "e");
  await page.waitForSelector(".pane.active .ox-banner");
  // Removed, and added back from the vault's images.
  await palette("banners remove");
  // Every banner key goes, and the frontmatter with them, since nothing else was in it.
  await waitFor(() => disk("Banner note.md") === "# Banner note\n\nUnder the banner.\n", `every banner key gone (${JSON.stringify(disk("Banner note.md"))})`);
  await waitFor(async () => !(await page.$(".pane.active .ox-banner")), "no banner");
  await palette("banners add or change");
  await page.waitForSelector(".picker-input");
  await type("tall");
  await waitFor(async () => (await pickerRows())[0] === "tall.svg", "the image listed");
  await press("Enter");
  await waitFor(() => disk("Banner note.md").startsWith('---\nbanner: "![[tall.svg]]"\n---\n'), "banner written");
  await page.waitForSelector(".pane.active .ox-banner-img[src]");
});

await check("a tab shows its note or database where it was left, after another tab", async () => {
  await roomForNotes();
  await openNote("Long read", "Long read");
  const v = () =>
    page.evaluate(() => {
      const sc = document.querySelector(".pane.active .cm-scroller");
      const el = document.querySelector(".pane.active .cm-content");
      const view = (el.cmTile ?? el.cmView).view;
      // What is in view: the line at the top and how far into it. The scroll offset itself can
      // differ when CodeMirror's estimates of the heights above change while the tab is hidden.
      const block = view.lineBlockAtHeight(sc.scrollTop);
      return { top: sc.scrollTop, line: view.state.doc.lineAt(block.from).number, into: Math.round(sc.scrollTop - block.top), cursor: view.state.selection.main.head };
    });
  await waitFor(
    () => page.evaluate(() => document.querySelector(".pane.active .cm-scroller").scrollHeight > 4000),
    "the note loaded",
  );
  await page.$eval(".pane.active .cm-scroller", (s) => (s.scrollTop = 2500));
  await waitFor(async () => (await v()).top > 2000, "scrolled down");
  // What is in view once it holds still: CodeMirror measures the lines it scrolled past, and the
  // view can move for a while after the scroll.
  let note = await v();
  let still = 0;
  await waitFor(async () => {
    await sleep(300);
    const now = await v();
    still = JSON.stringify(now) === JSON.stringify(note) ? still + 1 : 0;
    note = now;
    return still >= 3; // once is not enough on a busy machine
  }, "the note at rest", 10000);
  assert(note.line > 20, `scrolled down (${JSON.stringify(note)})`);
  // A database in a new tab, scrolled sideways.
  await chord(["Control"], "t");
  await chord(["Control"], "o");
  await type("Wide shelf.base");
  await waitFor(async () => ((await pickerRows())[0] ?? "").endsWith("Wide shelf.base"), "the base first in the switcher");
  await press("Enter");
  await waitTab("Wide shelf.base");
  await page.waitForSelector(".pane.active .db-table tbody tr");
  await page.$eval(".pane.active .db-table-wrap", (w) => (w.scrollLeft = 300));
  await sleep(300);
  // Back to the note, by its tab: the same lines in view, the cursor where it was.
  const clickTab = async (title) => {
    for (const t of await page.$$(".pane.active .tab")) {
      if ((await t.$eval(".tab-title", (e) => e.textContent)) !== title) continue;
      const b = await t.boundingBox();
      await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2);
      return waitTab(title);
    }
    throw new Error(`no tab ${title}`);
  };
  await clickTab("Long read");
  await waitFor(async () => {
    const now = await v();
    return now.line === note.line && Math.abs(now.into - note.into) <= 2 && now.cursor === note.cursor;
  }, `the note where it was (${JSON.stringify(note)}, now ${JSON.stringify(await v())})`);
  // And to the database: built again, scrolled sideways as it was.
  await clickTab("Wide shelf.base");
  await waitFor(() => page.$eval(".pane.active .db-table-wrap", (w) => w.scrollLeft === 300), "the table scrolled as it was");
  await chord(["Control"], "w");
});

const DOT_PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
/** Paste into the active note, as the browser does: a 1×1 PNG as a file, and any text. */
const pasteInto = (text = "") =>
  page.evaluate(
    (b64, text) => {
      const dt = new DataTransfer();
      dt.items.add(new File([Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))], "image.png", { type: "image/png" }));
      if (text) dt.setData("text/plain", text);
      document.querySelector(".pane.active .cm-content").dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
    },
    DOT_PNG,
    text,
  );
const docText = () => page.evaluate(() => ((e) => (e.cmTile ?? e.cmView).view)(document.querySelector(".pane.active .cm-content")).state.doc.toString());
const putCursor = (pos) =>
  page.evaluate((pos) => {
    const v = ((e) => (e.cmTile ?? e.cmView).view)(document.querySelector(".pane.active .cm-content"));
    v.dispatch({ selection: { anchor: pos < 0 ? v.state.doc.length : pos } });
  }, pos);
const pastedImages = () => readdirSync(join(vault, "Clips")).filter((f) => /^Pasted image \d{14}( \d+)?\.png$/.test(f));
let pasted = "";

await check("an image pasted into a note is saved beside it and embedded at the cursor", async () => {
  await openNote("Paste board", "Paste board");
  await editorFocused();
  await putCursor(-1);
  await pasteInto();
  await waitFor(() => pastedImages().length === 1, "the image saved in the note's folder");
  pasted = pastedImages()[0];
  assert(readFileSync(join(vault, "Clips", pasted)).equals(Buffer.from(DOT_PNG, "base64")), "the bytes as pasted");
  await waitFor(async () => (await docText()) === `# Paste board\n\nFirst line.\n![[${pasted}]]`, "the embed where the cursor was");
  // A spreadsheet's cells come with a picture of them: the text goes in, and no file.
  await putCursor(-1);
  await pasteInto("A1\tB1");
  await waitFor(async () => (await docText()).endsWith("A1\tB1"), "the text pasted");
  await sleep(300);
  assert(pastedImages().length === 1, `no second image (${pastedImages()})`);
  await ex("w");
  await waitFor(() => disk("Clips/Paste board.md") === `# Paste board\n\nFirst line.\n![[${pasted}]]A1\tB1`, "saved");
});

await check("an image in a note opens in a new tab with Ctrl+click or the middle button, and has a menu", async () => {
  await openNote("Paste board", "Paste board");
  // The embed is drawn while the cursor is elsewhere.
  await putCursor(0);
  const img = `.pane.active img[data-path="Clips/${pasted}"]`;
  await waitFor(() => page.$eval(img, (i) => i.complete && i.naturalWidth === 1).catch(() => false), "the embedded image drawn");
  const tabs = () => page.$$eval(".pane.active .tab", (t) => t.length);
  const before = await tabs();
  const mouseDown = (init) => page.$eval(img, (i, init) => i.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, ...init })), init);
  await mouseDown({ button: 0, ctrlKey: true });
  await waitTab(pasted);
  assert((await tabs()) === before + 1, "in a new tab");
  await waitFor(() => page.$eval(".pane.active .image-view img", (i) => i.complete && i.naturalWidth === 1).catch(() => false), "the image in its tab");
  await waitFor(() => page.$eval(".pane.active .image-view-bar", (b) => b.textContent.includes("1 × 1") && b.textContent.includes("Open with default app")).catch(() => false), "its size and the default app above it");
  // Closing a tab shows its neighbour: back to the note by name.
  const backToNote = async () => {
    await chord(["Control"], "w");
    await openNote("Paste board", "Paste board");
    await putCursor(0);
    await waitFor(() => page.$(img), "the note again");
  };
  await backToNote();
  await mouseDown({ button: 1 });
  await waitTab(pasted);
  await backToNote();
  // Right-click: the rest.
  await page.$eval(img, (i) => {
    const r = i.getBoundingClientRect();
    i.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left, clientY: r.top }));
  });
  const menu = () => page.$$eval(".context-menu button", (bs) => bs.map((b) => b.textContent));
  await waitFor(async () => (await menu()).join("|") === "Open in new tab|Open in split|Open with default app|Reveal in file tree|Copy path", `the image's menu (${await menu()})`);
  await press("Escape");
  await waitFor(async () => (await menu()).length === 0, "Escape closes it");
  // The file tree's menu has the default app too.
  await page.$eval(img, (i) => {
    const r = i.getBoundingClientRect();
    i.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left, clientY: r.top }));
  });
  await waitFor(async () => (await menu()).includes("Reveal in file tree"), "the menu again");
  await page.evaluate(() => [...document.querySelectorAll(".context-menu button")].find((b) => b.textContent === "Reveal in file tree").click());
  const row = () => page.evaluateHandle((name) => [...document.querySelectorAll(".tree-row")].find((r) => r.textContent.includes(name)) ?? null, pasted);
  await waitFor(async () => !!(await row()).asElement(), "the image in the file tree");
  const b = await (await row()).asElement().boundingBox();
  await page.mouse.click(b.x + 20, b.y + b.height / 2, { button: "right" });
  await waitFor(async () => (await menu()).includes("Open with default app"), `the file tree's menu (${await menu()})`);
  await press("Escape");
});

/** The table cell being edited: "row,col:text", or null. */
const cellEditing = () =>
  page.evaluate(() => {
    const a = document.activeElement;
    return a?.classList.contains("ox-cell-edit") ? `${a.parentElement.dataset.row},${a.parentElement.dataset.col}:${a.textContent}` : null;
  });
const tableCell = (r, c) => `.pane.active .cm-ox-table [data-row="${r}"][data-col="${c}"] .ox-cell`;
/** The line the cursor is on. */
const cursorLine = () =>
  page.evaluate(() => {
    const v = ((e) => (e.cmTile ?? e.cmView).view)(document.querySelector(".pane.active .cm-content"));
    return v.state.doc.lineAt(v.state.selection.main.head).text;
  });

await check("a table wider than the note scrolls sideways, and the note keeps its width", async () => {
  await openNote("Wide table", "Wide table");
  await putCursor(0);
  const sizes = () =>
    page.evaluate(() => {
      const w = document.querySelector(".pane.active .ox-table-wrap");
      const v = ((e) => (e.cmTile ?? e.cmView).view)(document.querySelector(".pane.active .cm-content"));
      const line = [...document.querySelectorAll(".pane.active .cm-line")].find((l) => l.textContent.startsWith("A line after"));
      if (!w || !line) return null;
      const cells = [...w.querySelectorAll("td")].map((td) => Math.round(td.getBoundingClientRect().height));
      return { table: w.clientWidth, scrolls: w.scrollWidth, editor: v.scrollDOM.clientWidth, editorScrolls: v.scrollDOM.scrollWidth, lineRight: line.getBoundingClientRect().right, editorRight: v.scrollDOM.getBoundingClientRect().right, cells: new Set(cells).size };
    });
  await waitFor(async () => !!(await sizes()), "the table drawn");
  const r = await sizes();
  assert(r.scrolls > r.table + 200, `the table scrolls sideways (${JSON.stringify(r)})`);
  assert(r.editorScrolls <= r.editor && r.lineRight <= r.editorRight, `the note does not widen with it (${JSON.stringify(r)})`);
  assert(r.cells === 1, `no column is squeezed onto two lines (${JSON.stringify(r)})`);
  await page.$eval(".pane.active .ox-table-wrap", (w) => (w.scrollLeft = 300));
  assert((await page.$eval(".pane.active .ox-table-wrap", (w) => w.scrollLeft)) === 300, "it scrolls");
});

await check("a rendered table's cells are edited in place, and the table's text is lined up as they change", async () => {
  await openNote("Groceries", "Groceries");
  // The note has loaded (its editor takes the focus then) before a cell is clicked.
  await editorFocused();
  await putCursor(0);
  await page.waitForSelector(tableCell(1, 1));
  // A click on "3" (right-aligned, so at the cell's right) edits it with the caret there.
  const box = await (await page.$(tableCell(1, 1))).boundingBox();
  await page.mouse.click(box.x + box.width - 2, box.y + box.height / 2);
  await waitFor(async () => (await cellEditing()) === "1,1:3", "the cell edited");
  assert((await page.$$(".pane.active .cm-ox-table .ox-cell-edit")).length === 1, "only that cell shows its text");
  await type("0");
  const top = "# Groceries\n\nWhat to buy.\n\n";
  await waitFor(async () => (await docText()) === `${top}| Item   | Qty | Note |\n| :----- | --: | ---- |\n| apples |  30 | red  |\n| pears  |     | ripe |\n\nThat is all.\n`, "the table lined up as it is typed in");
  // Tab to the next cell; a pipe typed there is escaped.
  await press("Tab");
  await waitFor(async () => (await cellEditing()) === "1,2:red", "Tab: the next cell");
  await type(" | dark");
  await chord(["Shift"], "Tab");
  await waitFor(async () => (await cellEditing()) === "1,1:30", "Shift+Tab: back");
  await press("Enter");
  await waitFor(async () => (await cellEditing()) === "2,1:", "Enter: the cell below");
  await type("2");
  // Tab in the last cell adds a row.
  await press("Tab", "Tab");
  await waitFor(async () => (await cellEditing()) === "3,0:", "a new row");
  await type("plums");
  const table = "| Item   | Qty | Note        |\n| :----- | --: | ----------- |\n| apples |  30 | red \\| dark |\n| pears  |   2 | ripe        |\n| plums  |     |             |";
  await waitFor(async () => (await docText()) === `${top}${table}\n\nThat is all.\n`, "every change in the note's text");
  // Escape: back to the note below the table, which stays rendered.
  await press("Escape");
  await editorFocused();
  assert((await cursorLine()) === "", "the cursor on the line after the table");
  await waitFor(() => page.$eval(tableCell(1, 2), (e) => e.textContent).catch(() => null), "the cell rendered");
  assert((await page.$eval(tableCell(1, 2), (e) => e.textContent)) === "red | dark", "the escaped pipe shows as a pipe");
  await ex("w");
  await waitFor(() => disk("Tables/Groceries.md") === `${top}${table}\n\nThat is all.\n`, "saved");
  // The right button's menu changes rows and columns.
  const b2 = await (await page.$(tableCell(2, 0))).boundingBox();
  await page.mouse.click(b2.x + 5, b2.y + b2.height / 2, { button: "right" });
  const menu = () => page.$$eval(".context-menu button", (bs) => bs.map((b) => b.textContent));
  await waitFor(async () => (await menu()).includes("Move row up"), "the table's menu");
  await page.evaluate(() => [...document.querySelectorAll(".context-menu button")].find((b) => b.textContent === "Move row up").click());
  await waitFor(async () => (await docText()).includes("| :----- | --: | ----------- |\n| pears  |   2 | ripe        |\n| apples |  30 | red \\| dark |"), "the row moved up");
});

await check("table commands work in the table's text, Edit table cells edits the cell under the cursor, and reading view leaves cells alone", async () => {
  await openNote("From text", "From text");
  await editorFocused();
  await putCursor((await docText()).indexOf("| 2 |") + 2);
  await palette("Table: insert column right");
  await waitFor(async () => (await docText()) === "# From text\n\n| a   | b   |     |\n| --- | --- | --- |\n| 1   | 2   |     |\n\nEnd.\n", "a column after b, lined up");
  // The cursor went to the new cell: edit it in place.
  await palette("Edit table cells");
  await waitFor(async () => (await cellEditing()) === "1,2:", "the new cell edited in place");
  await type("x");
  await press("Escape");
  // Escape goes back to the cell in the text (which shows as text again).
  await editorFocused();
  await waitFor(async () => (await cursorLine()) === "| 1   | 2   | x   |", "the cursor back in the table's text");
  await palette("Table: move column left");
  await palette("Table: align column right");
  await waitFor(async () => (await docText()) === "# From text\n\n| a   |     | b   |\n| --- | --: | --- |\n| 1   |   x | 2   |\n\nEnd.\n", "moved and aligned");
  await ex("w");
  // Reading view: clicking a cell does nothing.
  await putCursor(0);
  await palette("Toggle reading view");
  await page.waitForSelector(".pane.active .ox-reading " + tableCell(1, 0).replace(".pane.active ", ""));
  const box = await (await page.$(tableCell(1, 0))).boundingBox();
  await page.mouse.click(box.x + 3, box.y + box.height / 2);
  await sleep(200);
  assert((await cellEditing()) === null && (await page.$$(".pane.active .ox-cell-edit")).length === 0, "no cell edited in reading view");
  await palette("Toggle reading view");
});

await check("the middle button on a link in a note opens it in a new tab", async () => {
  await openNote("Export Me", "Export Me");
  // Links show as links on lines away from the cursor.
  await editorFocused();
  await press("Escape");
  await type("gg");
  await page.waitForSelector(".pane.active .cm-ox-link");
  const tabs = await page.$$eval(".pane.active .tab", (t) => t.length);
  await page.$eval(".pane.active .cm-ox-link", (a) => a.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 1 })));
  await waitFor(async () => (await page.$$eval(".pane.active .tab", (t) => t.length)) === tabs + 1 && (await activeTab()) === "Gamma", "a new tab with the linked note");
  await chord(["Control"], "w");
});

await check("links in a note: Ctrl+click and gF open a new tab, and right-click has a menu", async () => {
  await openNote("Link clicks", "Link clicks");
  await editorFocused();
  await press("Escape");
  await putCursor(0);
  const tabs = () => page.$$eval(".pane.active .tab", (t) => t.length);
  const before = await tabs();
  const newTab = async (what, title = "Link target") => {
    await waitFor(async () => (await tabs()) === before + 1 && (await activeTab()) === title, `${what}: a new tab with ${title}`);
    await chord(["Control"], "w");
    await waitFor(async () => (await tabs()) === before, "the tab closed");
    await openNote("Link clicks", "Link clicks");
    await waitFor(async () => (await editorText()).includes("First line."), "the note again");
    await editorFocused();
  };
  // Where a line's text is on screen, by its first characters.
  const at = (text, dx = 0) =>
    page.evaluate(
      (text, dx) => {
        const v = ((e) => (e.cmTile ?? e.cmView).view)(document.querySelector(".pane.active .cm-content"));
        const from = v.state.doc.toString().indexOf(text);
        const c = dx ? v.coordsAtPos(from + text.length, -1) : v.coordsAtPos(from + 4, 1);
        return { x: c.left + (dx || 2), y: (c.top + c.bottom) / 2 };
      },
      text,
      dx,
    );
  const click = async (text, opts = {}, dx = 0) => {
    const p = await at(text, dx);
    await page.mouse.click(p.x, p.y, opts);
  };
  const ctrlClick = async (text) => {
    await page.keyboard.down("Control");
    await click(text);
    await page.keyboard.up("Control");
  };
  // (The file tree's own menu, inside the app, may still be open.)
  const menu = () => page.$$eval("body > .context-menu button", (bs) => bs.map((b) => b.textContent).join("|"));
  const choose = (label) => page.evaluate((l) => [...document.querySelectorAll("body > .context-menu button")].find((b) => b.textContent === l).click(), label);
  const NOTE_MENU = "Open|Open in new tab|Open in split|Copy link";

  await page.waitForSelector(".pane.active .cm-ox-link");
  await ctrlClick("[[Link target]]");
  await newTab("Ctrl+click on a rendered link");
  // On the cursor's own line, the link shows its source.
  await putCursor(13); // the link's line
  await ctrlClick("[[Link target]]");
  await newTab("Ctrl+click on a link's source");
  await putCursor(13); // the link's line
  await type("gF");
  await newTab("gF");

  await putCursor(0);
  await click("[[Link target]]", { button: "right" });
  await waitFor(async () => (await menu()) === NOTE_MENU, `the link's menu (${await menu()})`);
  assert((await cursorLine()) === "First line.", "the cursor stays where it was");
  await choose("Open in new tab");
  await newTab("the menu");

  await putCursor(0);
  await click("[site](https", { button: "right" });
  await waitFor(async () => (await menu()) === "Open|Copy address", `a web link's menu (${await menu()})`);
  await press("Escape");
  await waitFor(async () => (await menu()) === "", "Escape closes it");
  // Beside the link is not on it.
  await click("[[Link target]]", { button: "right" }, 60);
  await sleep(200);
  assert((await menu()) === "", "no menu past the end of the link");

  await putCursor(0);
  await ctrlClick("[[#Lower]]");
  await newTab("a link to a heading of the same note", "Link clicks");

  // A link in a rendered task list.
  await putCursor(0);
  await page.waitForSelector(".pane.active .ox-tasks-block a[data-link]");
  await page.click(".pane.active .ox-tasks-block a[data-link]", { button: "right" });
  await waitFor(async () => (await menu()) === NOTE_MENU, `a rendered link's menu (${await menu()})`);
  await press("Escape");
});

await check("a Kanban board: opens as a board, adds a card, completes a card moved to Done, and sets a due date", async () => {
  await openNote("Plan Board", "Plan Board");
  await page.waitForSelector(".pane.active .kb-board .kb-card");
  const lanes = await page.$$eval(".pane.active .kb-lane-title", (els) => els.map((e) => e.textContent));
  assert(JSON.stringify(lanes) === '["To Do","Doing","Done"]', JSON.stringify(lanes));
  await sleep(300);
  assert(disk("Boards/Plan Board.md") === BOARD, "opening a board does not rewrite it");
  // Add a card to Doing.
  await page.evaluate(() => document.querySelectorAll(".pane.active .kb-lane")[1].querySelector(".kb-add").click());
  await page.waitForSelector(".pane.active .kb-new");
  await type("Write tests");
  await press("Enter");
  await waitFor(() => disk("Boards/Plan Board.md").includes("## Doing\n\n- [ ] Write tests\n"), "card added", 5000);
  // Drag the first card into Done: it is ticked, with today's completion date.
  await page.evaluate(() => {
    const dt = new DataTransfer();
    const card = document.querySelector(".pane.active .kb-lane .kb-card");
    card.dispatchEvent(new DragEvent("dragstart", { dataTransfer: dt, bubbles: true }));
    const done = document.querySelectorAll(".pane.active .kb-lane")[2].querySelector(".kb-cards");
    const r = done.getBoundingClientRect();
    const at = { clientX: r.left + 20, clientY: r.bottom - 4 };
    done.dispatchEvent(new DragEvent("dragover", { dataTransfer: dt, bubbles: true, cancelable: true, ...at }));
    done.dispatchEvent(new DragEvent("drop", { dataTransfer: dt, bubbles: true, cancelable: true, ...at }));
    card.dispatchEvent(new DragEvent("dragend", { dataTransfer: dt, bubbles: true }));
  });
  await waitFor(() => new RegExp(`\\*\\*Complete\\*\\*\\n- \\[x\\] Kick-off[^\\n]*\\n- \\[x\\] Draft the plan  \\[due:: ${plus(3)}\\][^\\n]*${TODAY}`).test(disk("Boards/Plan Board.md")), "moved and completed", 5000);
  // A due date for the new card, from its menu.
  await page.evaluate(() => {
    const card = [...document.querySelectorAll(".pane.active .kb-card")].find((c) => c.textContent.includes("Write tests"));
    card.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 300, clientY: 200 }));
  });
  await page.waitForSelector(".kb-menu");
  await page.evaluate(() => [...document.querySelectorAll(".kb-menu button")].find((b) => b.textContent.startsWith("Set due date")).click());
  await page.waitForSelector(".prompt input");
  await type(plus(5));
  await press("Enter");
  await waitFor(() => disk("Boards/Plan Board.md").includes(`- [ ] Write tests 📅 ${plus(5)}`), "due date written", 5000);
  await waitFor(() => page.evaluate(() => [...document.querySelectorAll(".pane.active .kb-due")].some((c) => c.textContent.includes("in 5d"))), "due chip");
});

await check("the board on the timeline: one lane per list, and Ctrl+click on a bar comes back to the card", async () => {
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .kb-head .btn")].find((b) => b.textContent.trim() === "Timeline").click());
  await waitTab("Deadlines");
  await waitFor(() => page.evaluate(() => [...document.querySelectorAll(".pane.active .tl-task")].some((r) => r.textContent.includes("Write tests") && r.querySelector(".tl-board-lane")?.textContent === "Doing")), "card with its list");
  const lane = await page.$eval(".pane.active .dl-lanes", (s) => s.value).catch(() => "");
  assert(lane === "column", `lanes by list: ${lane}`);
  await page.evaluate(() => {
    const row = [...document.querySelectorAll(".pane.active .tl-task")].find((r) => r.textContent.includes("Write tests"));
    row.querySelector(".tl-label").dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, ctrlKey: true }));
  });
  await waitFor(() => page.evaluate(() => !!document.querySelector(".kb-card.flash")?.textContent.includes("Write tests")), "the card shown on the board", 5000);
});

await check("the file tree's right-click menu: new note and new folder in a folder", async () => {
  const menuOn = async (name) => {
    await page.evaluate((name) => {
      const row = [...document.querySelectorAll(".filetree .tree-row")].find((r) => r.querySelector(".tree-name")?.textContent === name);
      const b = row.getBoundingClientRect();
      row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: b.left + 20, clientY: b.top + 5 }));
    }, name);
    await page.waitForSelector(".filetree .context-menu");
  };
  const item = (label) => page.evaluate((label) => [...document.querySelectorAll(".filetree .context-menu button")].find((b) => b.textContent.trim() === label).click(), label);
  await palette("focus file tree");
  await waitFor(() => page.$$eval(".filetree .tree-row .tree-name", (r) => r.some((x) => x.textContent === "Projects")), "the Projects folder in the tree");
  await menuOn("Projects");
  await item("New note here");
  await waitFor(() => page.evaluate(() => document.activeElement?.matches(".prompt input")), "the note prompt focused");
  assert((await page.$eval(".prompt", (p) => p.textContent)).includes("Projects"), "asked for a note in Projects");
  await type("Tree note");
  await press("Enter");
  await waitTab("Tree note");
  await waitFor(() => existsSync(join(vault, "Projects/Tree note.md")), "the note in the folder");
  await menuOn("Projects");
  await item("New folder here");
  await waitFor(() => page.evaluate(() => document.activeElement?.matches(".prompt input")), "the folder prompt focused");
  assert((await page.$eval(".prompt input", (i) => i.value)) === "Projects/", "the folder's path to start from");
  await type("Sub");
  await press("Enter");
  await waitFor(() => existsSync(join(vault, "Projects/Sub")), "the folder made");
});

/** Earlier checks leave the window split into narrow panes: keep the pinned pane and one other,
 * and give that one room (at least `min` pixels) by dragging the divider between them. */
async function roomForNotes(min = 400) {
  for (let i = 0; i < 6 && (await state()).panes.length > 2; i++) {
    const s = await state();
    if (s.active?.pinned) await palette("focus next pane");
    else await palette("close pane");
  }
  const width = () => page.$$eval(".pane", (ps) => Math.min(...ps.filter((p) => !p.classList.contains("pinned")).map((p) => p.getBoundingClientRect().width)));
  if ((await width()) < min) {
    const r = await page.$eval(".split > .resizer", (el) => {
      const b = el.getBoundingClientRect();
      return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
    });
    const by = min + 100 - (await width());
    await page.mouse.move(r.x, r.y);
    await page.mouse.down();
    await page.mouse.move(r.x - by, r.y, { steps: 8 });
    await page.mouse.up();
    await waitFor(async () => (await width()) >= min, "a pane wide enough to work in");
  }
}

await check("citations: [@key] and [[@key]] show as the style writes them, with the reference on hover; an unknown key is marked", async () => {
  // Earlier checks leave the window split three ways, the last pane too narrow to hover in
  // (under about 50 px a citation's pieces are a character wide).
  await roomForNotes();
  await openNote("cites", "Cites");
  await page.evaluate(() => document.activeElement?.blur());
  await waitFor(
    async () => JSON.stringify(await page.$$eval(".pane.active .cm-ox-cite", (c) => c.map((x) => x.textContent))) === JSON.stringify(["(Smith & Jones, 2020, p. 3)", "(Doe, 2021)"]),
    "formatted citations",
  );
  await waitFor(() => page.$$eval(".pane.active .cm-ox-cite-unknown", (u) => u.length === 1 && u[0].textContent === "@nobody"), "the unknown key underlined");
  // Its first piece: in a narrow pane the citation wraps, and its box's middle is between lines.
  const box = await page.$eval(".pane.active .cm-ox-cite", (c) => {
    const r = c.getClientRects()[0];
    return { x: r.x, y: r.y, width: r.width, height: r.height };
  });
  // A pointer moves a little while it rests on something; one jump does not always count as a hover.
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.move(box.x + box.width / 2 + 1, box.y + box.height / 2, { steps: 2 });
  const width = await page.$eval(".pane.active", (p) => Math.round(p.getBoundingClientRect().width));
  const card = await waitFor(() => page.$eval(".ox-cite-card", (c) => c.textContent).catch(() => null), `the hover card (the pane is ${width} px wide)`);
  assert(card.includes("Smith, A., & Jones, B. (2020). Deep learning for proteins.") && card.includes("Proteins, learned deeply.") && card.includes("Make note"), card);
  await page.mouse.move(5, 5);
});

await check("citations: following [[@key]] makes the literature note from its template; [@ completes from the library", async () => {
  await openNote("cites", "Cites");
  await page.evaluate(() => document.activeElement?.blur());
  const doe = await waitFor(() => page.$$(".pane.active .cm-ox-cite").then((c) => c[1] ?? null), "the link drawn as a citation");
  await doe.click();
  await waitTab("@doe2021");
  await waitFor(() => existsSync(join(vault, "Literature/@doe2021.md")), "the literature note made");
  const note = disk("Literature/@doe2021.md");
  assert(note.startsWith('---\ntitle: "A book"\nauthors: Cy Doe\nyear: 2021\n') && note.includes("# A book"), note);
  // Back in the note, `[@` completes from the library.
  await openNote("cites", "Cites");
  await editorFocused();
  await page.evaluate(() => {
    const el = document.querySelector(".pane.active .cm-content");
    const v = (el.cmTile ?? el.cmView).view;
    const at = v.state.doc.toString().indexOf("More:");
    v.dispatch({ selection: { anchor: at } });
    v.focus();
  });
  await press("A");
  await type(" [@smi");
  await waitFor(() => page.$$eval(".cm-tooltip-autocomplete li", (l) => l.some((x) => x.textContent.includes("@smith2020") && x.textContent.includes("Smith & Jones 2020"))), "the reference offered");
  await sleep(150); // completions ignore Enter for 75 ms after they appear
  await press("Enter");
  await press("Escape");
  await waitFor(() => disk("Cites.md").includes("More: [@smith2020]"), "the citation inserted", 5000);
});

await check("3DMD: a note at a depth hides what is tagged deeper, and exports as shown", async () => {
  await openNote("survey", "Survey.3dmd");
  const status = () => page.$eval('.statusbar .status-item[data-status="threedmd"]', (s) => s.textContent).catch(() => "");
  await waitFor(async () => (await status()) === "Depth: all", "the depth in the status bar");
  // At "all", everything shows and the tags are dimmed.
  assert(await page.$(".pane.active .cm-line.ox-3d-tag"), "tag lines dimmed");
  await page.evaluate(() => document.activeElement?.blur());
  await chord(["Alt"], "d");
  await waitFor(async () => (await pickerRows()).includes("Depth 1"), "the depths the note uses");
  assert((await pickerRows()).join("|") === "All of it|Depth 1|Depth 2|Depth 3 (the most detail)", `rows: ${await pickerRows()}`);
  await type("Depth 1");
  await press("Enter");
  await waitFor(async () => (await status()) === "Depth: 1 of 3", "depth 1");
  await page.evaluate(() => document.activeElement?.blur());
  const shown = () => page.$eval(".pane.active .cm-content", (c) => c.innerText);
  await waitFor(async () => {
    const t = await shown();
    return t.includes("Three candidates passed.") && !t.includes("close calls") && !t.includes("Batch details") && !t.includes("Deep one") && t.includes("The end.") && !t.includes("{d");
  }, "deeper content hidden", 5000);
  assert(await page.$(".pane.active .ox-3d-run"), "a marker where lines are hidden");
  await heightsAgree("hidden runs");
  await palette("depth: show more detail");
  await waitFor(async () => (await status()) === "Depth: 2 of 3", "depth 2");
  await page.evaluate(() => document.activeElement?.blur());
  await waitFor(async () => {
    const t = await shown();
    return t.includes("Batch details.") && !t.includes("Deep one");
  }, "depth 2 shown", 5000);
  // Export as the tab shows it.
  await palette("export note as github");
  await waitFor(() => existsSync(join(exportDir, "Survey.md")), "exported", 8000);
  const md = readFileSync(join(exportDir, "Survey.md"), "utf8");
  assert(md.includes("Batch details.") && !md.includes("Deep one") && !md.includes("close calls") && !md.includes("{d"), md);
  await palette("depth: show all");
  await waitFor(async () => (await status()) === "Depth: all", "all again");
  await waitFor(async () => (await shown()).includes("Deep two."), "all of it shown");
});

await check("3DMD: a rendered table shows the rows its depth shows, without the tags, and a click goes to its text", async () => {
  await openNote("stock", "Stock");
  await editorFocused();
  await putCursor(0);
  const status = () => page.$eval('.statusbar .status-item[data-status="threedmd"]', (s) => s.textContent).catch(() => "");
  await waitFor(async () => (await status()) === "Depth: all", "the depth in the status bar");
  /** Each rendered table's rows: "cell|cell", joined by " / ". */
  const tables = () => page.$$eval(".pane.active .cm-ox-table", (ts) => ts.map((t) => [...t.querySelectorAll("tr")].map((r) => [...r.children].map((c) => c.textContent.trim()).join("|")).join(" / ")));
  // At "all", every row, without its tags.
  await waitFor(async () => (await tables())[0] === "Fruit|Count / figs|3 / dates|2 / limes|5, bruised", `all the rows (${await tables()})`);
  assert((await tables())[1] === "Plain|Table / x|y", `the other table (${await tables()})`);
  const how = () => page.$$eval(".pane.active .cm-ox-table", (ts) => ts.map((t) => (t.classList.contains("ox-table-editable") ? "cells" : t.classList.contains("ox-table-to-source") ? "text" : "none")).join());
  assert((await how()) === "text,cells", `the tagged table is edited in its text, the other in place (${await how()})`);
  await page.evaluate(() => document.activeElement?.blur());
  await chord(["Alt"], "d");
  await waitFor(async () => (await pickerRows()).includes("Depth 1"), "the depths the note uses");
  await type("Depth 1");
  await press("Enter");
  await waitFor(async () => (await status()) === "Depth: 1 of 3", "depth 1");
  await waitFor(async () => (await tables())[0] === "Fruit|Count / figs|3 / limes|", `the rows and text tagged deeper left out (${await tables()})`);
  assert(!(await page.$(".pane.active .ox-3d-run")), "no marker under the table: it shows what is left");
  await heightsAgree("a table at a depth");
  await palette("depth: show more detail");
  await waitFor(async () => (await status()) === "Depth: 2 of 3", "depth 2");
  await waitFor(async () => (await tables())[0] === "Fruit|Count / figs|3 / dates|2 / limes|", `depth 2's rows (${await tables()})`);
  // A click on a cell puts the cursor in the table's text, where the tags are.
  const box = await (await page.$(tableCell(1, 0))).boundingBox();
  await page.mouse.click(box.x + 4, box.y + box.height / 2);
  await waitFor(async () => (await cursorLine()) === "| Fruit | Count |", `the cursor in the table's text (${await cursorLine()})`);
  await waitFor(async () => (await tables()).length === 1, "the table shows its text");
  assert((await cellEditing()) === null, "no cell edited in place");
  await palette("depth: show all");
  await waitFor(async () => (await status()) === "Depth: all", "all again");
});

await check("Table tab: a table with depth tags in a tab of its own, every row and tag as written; edits keep the tags", async () => {
  await openNote("ledger", "Ledger");
  await editorFocused();
  await putCursor(0);
  const status = () => page.$eval('.statusbar .status-item[data-status="threedmd"]', (s) => s.textContent).catch(() => "");
  await page.evaluate(() => document.activeElement?.blur());
  await chord(["Alt"], "d");
  await waitFor(async () => (await pickerRows()).includes("Depth 1"), "the depths");
  await type("Depth 1");
  await press("Enter");
  await waitFor(async () => (await status()).startsWith("Depth: 1"), "depth 1");
  // The rendered table, at depth 1, has a button for a tab of its own.
  await waitFor(() => page.$(".pane.active .ox-table-to-source"), "the tagged table drawn at its depth");
  const button = await page.waitForSelector(".pane.active .cm-ox-block .cm-ox-table-tab");
  const b = await button.boundingBox();
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  await page.mouse.down();
  await page.mouse.up();
  await waitTab("Table · Ledger");
  const grid = () =>
    page.$$eval(".pane.active .ox-tabletab-grid tr", (rs) =>
      rs
        .map((r) => [...r.querySelectorAll("[data-row]")].map((c) => c.textContent.trim()).join("|"))
        .filter(Boolean)
        .join(" / "),
    );
  await waitFor(async () => (await grid()) === "Item|Qty|Depth / figs|3| / dates|2|2 / limes|5{d3}|", `every row, the tags as written (${await grid()})`);
  assert(await page.$(".pane.active .ox-tabletab-grid .ox-depth-tag"), "the cell's tag drawn dimmed");
  await waitFor(() => page.evaluate(() => document.activeElement?.classList.contains("ox-tabletab")), "the grid has the focus");
  // A cell edited: typed into, then Tab; the table lined up, the tags where they were.
  const cell = (r, c) => `.pane.active .ox-tabletab-grid [data-row="${r}"][data-col="${c}"] .ox-cell`;
  const qty = await (await page.$(cell(1, 1))).boundingBox();
  const at = { x: qty.x + qty.width - 2, y: qty.y + qty.height / 2 };
  await page.mouse.click(at.x, at.y);
  await waitFor(() => page.evaluate(() => document.activeElement?.classList.contains("ox-cell-edit")), "the cell edited").catch(async (e) => {
    const seen = await page.evaluate((x, y) => ({
      under: document.elementFromPoint(x, y)?.outerHTML.slice(0, 160),
      focus: document.activeElement?.outerHTML.slice(0, 160),
      cells: [...document.querySelectorAll(".ox-tabletab .ox-cell-active")].map((c) => `${c.closest(".pane")?.className}:${c.dataset.row},${c.dataset.col}`),
      grids: document.querySelectorAll(".ox-tabletab-grid").length,
    }), at.x, at.y);
    throw new Error(`${e.message}; ${JSON.stringify({ at, qty, seen, state: await state() })}`);
  });
  await type("0");
  const table = (rows) => `# Ledger\n\nSummary.{d1}\n\n${rows}\n\nThe end.\n`;
  const lined = "| Item  |   Qty |\n| ----- | ----: |\n| figs  |    30 |\n| dates |     2 |{d2}\n| limes | 5{d3} |";
  await waitFor(() => disk("Depth/Ledger.md") === table(lined), `typed, lined up, saved (${JSON.stringify(disk("Depth/Ledger.md"))})`);
  // The Depth column: a number becomes the row's tag.
  await press("Escape");
  await press("j", "j", "l");
  await press("Enter");
  await waitFor(() => page.evaluate(() => document.activeElement?.closest("td")?.classList.contains("ox-tabletab-depth")), "the Depth cell edited");
  await type("2");
  await press("Escape");
  await waitFor(() => disk("Depth/Ledger.md") === table(lined.replace("| limes | 5{d3} |", "| limes | 5{d3} |{d2}")), `the row tagged (${JSON.stringify(disk("Depth/Ledger.md"))})`);
  // Table commands reach the tab; undo takes them back here.
  await palette("table insert row below");
  await waitFor(() => disk("Depth/Ledger.md").includes("| limes | 5{d3} |{d2}\n|       |       |\n"), "a row added below");
  await press("u");
  await waitFor(() => disk("Depth/Ledger.md") === table(lined.replace("| limes | 5{d3} |", "| limes | 5{d3} |{d2}")), "the row undone");
  // The note follows: its table, at depth 1, shows the new figure and not the row tagged 2.
  await chord(["Control"], "w");
  await waitFor(async () => (await activeTab()) !== "Table · Ledger", "the table's tab closed");
  await openNote("ledger", "Ledger");
  const rendered = () => page.$$eval(".pane.active .cm-ox-table tr", (rs) => rs.map((r) => [...r.children].map((c) => c.textContent.trim()).join("|")).join(" / "));
  await waitFor(async () => (await rendered()) === "Item|Qty / figs|30", `the note's table at depth 1 (${await rendered()})`);
  // table:tab from the table's text opens it again.
  await editorFocused();
  await putCursor(disk("Depth/Ledger.md").indexOf("| figs"));
  await palette("table edit in a tab");
  await waitTab("Table · Ledger");
  await chord(["Control"], "w");
  await waitFor(async () => (await activeTab()) !== "Table · Ledger", "closed again");
  await openNote("ledger", "Ledger");
  await palette("depth: show all");
  await waitFor(async () => (await status()) === "Depth: all", "all again");
});

await check("Table tab: rows and columns moved with Shift and a key, by their handles dragged (mouse and touch), and from a handle's menu", async () => {
  await openNote("orchard", "Orchard");
  await editorFocused();
  await putCursor(disk("Depth/Orchard.md").indexOf("| figs"));
  await palette("table edit in a tab");
  await waitTab("Table · Orchard");
  await waitFor(() => page.evaluate(() => document.activeElement?.classList.contains("ox-tabletab")), "the grid has the focus");
  const note = (...lines) => `# Orchard\n\n${lines.join("\n")}\n\nThe end.\n`;
  const head = "| Fruit | Count | Note |\n| ----- | ----: | ---- |";
  const figs = "| figs  |     3 | ripe |";
  const dates = "| dates |     2 | dry  |{d2}";
  const limes = "| limes |     5 | sour |";
  const saved = (want, what) => waitFor(() => disk("Depth/Orchard.md") === want, `${what} (${JSON.stringify(disk("Depth/Orchard.md"))})`);
  const current = () => page.$eval(".pane.active .ox-tabletab-grid .ox-cell-active", (c) => `${c.dataset.row},${c.dataset.col}`);
  const box = (sel) =>
    page.$eval(sel, (e) => {
      const r = e.getBoundingClientRect();
      return { x: r.x, y: r.y, w: r.width, h: r.height };
    });
  const rowHandle = (r) => `.pane.active .ox-tabletab-grid [data-handle-row="${r}"]`;
  const colHandle = (c) => `.pane.active .ox-tabletab-grid [data-handle-col="${c}"]`;
  const cellAt = (r, c) => `.pane.active .ox-tabletab-grid [data-row="${r}"][data-col="${c}"]`;
  assert(!(await page.$('.pane.active .ox-tabletab-grid [data-handle-row="0"]')), "the header row has no handle");

  // Shift+J moves the row down, the current cell with it; Shift+↑ moves it back up.
  await chord(["Shift"], "J");
  await saved(note(head, dates, figs, limes), "figs moved down a row");
  assert((await current()) === "2,0", `the current cell went with the row: ${await current()}`);
  await chord(["Shift"], "ArrowUp");
  await saved(note(head, figs, dates, limes), "and back up");
  // Shift+H moves a column left, with its alignment; u takes it back.
  await press("l");
  await chord(["Shift"], "H");
  await saved(note("| Count | Fruit | Note |\n| ----: | ----- | ---- |", "|     3 | figs  | ripe |", "|     2 | dates | dry  |{d2}", "|     5 | limes | sour |"), "Count moved to the left, right-aligned still");
  assert((await current()) === "1,0", `the current cell went with the column: ${await current()}`);
  await press("u");
  await saved(note(head, figs, dates, limes), "the move undone");
  // The Depth column is the tag after each row: it does not move.
  await clearNotices();
  await press("l", "l", "l");
  await waitFor(async () => (await current()) === "1,3", "on the Depth column");
  await chord(["Shift"], "H");
  await waitFor(() => page.$$eval(".notice", (ns) => ns.some((n) => n.textContent.includes("Depth column"))), "a notice that the Depth column stays");
  assert(disk("Depth/Orchard.md") === note(head, figs, dates, limes), "nothing moved");

  // The limes row dragged by its handle to above figs: a line shows where it goes, the row dimmed.
  const h3 = await box(rowHandle(3));
  const r1 = await box(cellAt(1, 0));
  await page.mouse.move(h3.x + h3.w / 2, h3.y + h3.h / 2);
  await page.mouse.down();
  await page.mouse.move(h3.x + h3.w / 2, r1.y + 3, { steps: 6 });
  const line = await waitFor(() => page.$(".pane.active .ox-tabletab-drop").then((l) => l && box(".pane.active .ox-tabletab-drop")), "the line where it would go");
  assert(line.h <= 3 && Math.abs(line.y + 1 - r1.y) <= 2, `the line above the first row: ${JSON.stringify({ line, r1 })}`);
  const dimmed = await page.$$eval(".pane.active .ox-tabletab-dragged", (cs) => cs.map((c) => c.dataset.row).join(","));
  assert(dimmed === "3,3,3,3", `the dragged row dimmed, its depth too: ${dimmed}`);
  await page.mouse.up();
  await saved(note(head, limes, figs, dates), "limes dragged to the top");
  assert(!(await page.$(".pane.active .ox-tabletab-drop")), "the line gone");
  assert((await current()).startsWith("1,"), `the moved row is the current one: ${await current()}`);
  // A drag let go where it started moves nothing; Escape drops a drag.
  const h2 = await box(rowHandle(2));
  await page.mouse.move(h2.x + h2.w / 2, h2.y + h2.h / 2);
  await page.mouse.down();
  await page.mouse.move(h2.x + h2.w / 2, h2.y + h2.h / 2 + 60, { steps: 4 });
  await waitFor(() => page.$(".pane.active .ox-tabletab-drop"), "a line below");
  await press("Escape");
  await waitFor(async () => !(await page.$(".pane.active .ox-tabletab-drop, .pane.active .ox-tabletab-dragged")), "the drag dropped");
  await page.mouse.up();
  await sleep(200);
  assert(disk("Depth/Orchard.md") === note(head, limes, figs, dates), "nothing moved by a dropped drag");

  // The Fruit column dragged by its handle past the last column.
  const c0 = await box(colHandle(0));
  const c2 = await box(cellAt(0, 2));
  await page.mouse.move(c0.x + c0.w / 2, c0.y + c0.h / 2);
  await page.mouse.down();
  await page.mouse.move(c2.x + c2.w - 3, c0.y + c0.h / 2, { steps: 6 });
  const down = await waitFor(() => page.$(".pane.active .ox-tabletab-drop").then((l) => l && box(".pane.active .ox-tabletab-drop")), "the line where it would go");
  assert(down.w <= 3 && down.h > 60, `a line down the table: ${JSON.stringify(down)}`);
  await page.mouse.up();
  const byCount = (...rows) => note("| Count | Note | Fruit |\n| ----: | ---- | ----- |", ...rows);
  await saved(byCount("|     5 | sour | limes |", "|     3 | ripe | figs  |", "|     2 | dry  | dates |{d2}"), "Fruit dragged to the end");
  assert((await current()).endsWith(",2"), `the moved column is the current one: ${await current()}`);

  // A click on a row's handle opens the menu for that row.
  const m1 = await box(rowHandle(1));
  await page.mouse.click(m1.x + m1.w / 2, m1.y + m1.h / 2);
  await waitFor(() => page.$(".ox-table-menu"), "the row's menu");
  assert((await current()).startsWith("1,"), "its row is the current one");
  await page.evaluate(() => [...document.querySelectorAll(".ox-table-menu button")].find((b) => b.textContent === "Move row down").click());
  await saved(byCount("|     3 | ripe | figs  |", "|     5 | sour | limes |", "|     2 | dry  | dates |{d2}"), "limes moved down from the menu");
  // Each move is one step to undo.
  await press("u");
  await saved(byCount("|     5 | sour | limes |", "|     3 | ripe | figs  |", "|     2 | dry  | dates |{d2}"), "the menu's move undone");
  await press("u");
  await saved(note(head, limes, figs, dates), "the column's drag undone");
  // A right-click on a column's handle: the menu for that column, not the browser's.
  const rc = await box(colHandle(1));
  await page.mouse.click(rc.x + rc.w / 2, rc.y + rc.h / 2, { button: "right" });
  await waitFor(() => page.$(".ox-table-menu"), "the column's menu");
  assert((await current()).endsWith(",1"), `its column is the current one: ${await current()}`);
  await press("Escape");
  await waitFor(async () => !(await page.$(".ox-table-menu")), "the menu closed");

  // At phone size, a row dragged by its handle with a finger. (Touch reloads the page, and the
  // tab comes back with it.)
  try {
    await page.setViewport({ width: 412, height: 860, isMobile: true, hasTouch: true });
    await waitFor(() => page.$(".app.phone"), "the phone layout");
    await waitTab("Table · Orchard");
    await page.waitForSelector(rowHandle(3));
    const t3 = await box(rowHandle(3));
    const t1 = await box(cellAt(1, 0));
    await page.touchscreen.touchStart(t3.x + t3.w / 2, t3.y + t3.h / 2);
    await page.touchscreen.touchMove(t3.x + t3.w / 2, t3.y - 10);
    await page.touchscreen.touchMove(t3.x + t3.w / 2, t1.y + 3);
    await page.touchscreen.touchEnd();
    await saved(note(head, dates, limes, figs), "dates dragged to the top with a finger");
  } finally {
    await page.setViewport({ width: 1400, height: 900 });
    await waitFor(async () => !(await page.$(".app.phone")), "the desktop layout again");
  }
  await page.waitForSelector(".app:not(.phone) .pane.active");
  await waitTab("Table · Orchard");
  await chord(["Control"], "w");
  await waitFor(async () => (await activeTab()) !== "Table · Orchard", "the table's tab closed");
});

await check("a note closed right after typing keeps what was typed", async () => {
  await openNote("quick close", "Quick close");
  await editorFocused();
  await page.evaluate(() => {
    const v = ((e) => (e.cmTile ?? e.cmView).view)(document.querySelector(".pane.active .cm-content"));
    v.dispatch({ changes: { from: v.state.doc.length, insert: "Typed just before closing.\n" }, userEvent: "input.type" });
  });
  await chord(["Control"], "w");
  await waitFor(() => disk("Quick close.md") === "# Quick close\n\nFirst line.\nTyped just before closing.\n", `saved as the tab closed (${JSON.stringify(disk("Quick close.md"))})`);
});

await check("Ctrl+Shift+T reopens the tab closed last: at its place, the note where it was left, its history kept", async () => {
  const tabs = () => page.$$eval(".pane.active .tab .tab-title", (t) => t.map((x) => x.textContent));
  await chord(["Control"], "t");
  await openNote("quick close", "Quick close");
  await openNote("reopen me", "Reopen me");
  await editorFocused();
  const at = await page.evaluate(() => {
    const v = ((e) => (e.cmTile ?? e.cmView).view)(document.querySelector(".pane.active .cm-content"));
    const pos = v.state.doc.toString().indexOf("Three.") + 2;
    v.dispatch({ selection: { anchor: pos } });
    return pos;
  });
  const before = await tabs();
  await chord(["Control"], "w");
  await waitFor(async () => !(await tabs()).includes("Reopen me"), "closed");
  await chord(["Control", "Shift"], "t");
  await waitTab("Reopen me");
  await waitFor(async () => JSON.stringify(await tabs()) === JSON.stringify(before), `back at its place (${JSON.stringify(await tabs())} for ${JSON.stringify(before)})`);
  await waitFor(
    () => page.evaluate((at) => {
      const e = document.querySelector(".pane.active .cm-content");
      return !!e && (e.cmTile ?? e.cmView).view.state.selection.main.head === at;
    }, at),
    "the cursor where it was",
  );
  await editorFocused();
  await chord(["Control", "Alt"], "ArrowLeft");
  await waitTab("Quick close");
  await chord(["Control"], "w");
  await waitFor(async () => !(await tabs()).includes("Quick close"), "closed again");
});

await check("3DMD: a note tagged only at 2 and 3 still reads at depth 1, its untagged text alone", async () => {
  await openNote("brief", "Brief");
  const status = () => page.$eval('.statusbar .status-item[data-status="threedmd"]', (s) => s.textContent).catch(() => "");
  await waitFor(async () => (await status()) === "Depth: all", "the depth in the status bar");
  await page.evaluate(() => document.activeElement?.blur());
  await chord(["Alt"], "d");
  await waitFor(async () => (await pickerRows()).includes("Depth 2"), "the depths offered");
  assert((await pickerRows()).join("|") === "All of it|Depth 1 (the untagged text only)|Depth 2|Depth 3 (the most detail)", `rows: ${await pickerRows()}`);
  await type("Depth 1");
  await press("Enter");
  await waitFor(async () => (await status()) === "Depth: 1 of 3", "depth 1");
  await page.evaluate(() => document.activeElement?.blur());
  const shown = () => page.$eval(".pane.active .cm-content", (c) => c.innerText);
  await waitFor(async () => {
    const t = await shown();
    return t.includes("The gist.") && t.includes("The end.") && !t.includes("Some colour") && !t.includes("Deep detail") && !t.includes("{");
  }, "the untagged text alone", 5000);
  // The export dialog offers depth 1 too, chosen as the tab shows it.
  await palette("export note…");
  await page.waitForSelector(".export-dialog .export-depth select");
  const depths = await page.$eval(".export-dialog .export-depth select", (s) => [...s.options].map((o) => o.value || "all").join() + ` (${s.value})`);
  assert(depths === "all,1,2,3 (1)", `the export dialog's depths: ${depths}`);
  await press("Escape");
  await waitFor(async () => !(await page.$(".export-dialog")), "the dialog closed");
  await palette("depth: show all");
  await waitFor(async () => (await status()) === "Depth: all", "all again");
});

// Notebooks

/** Put the cursor at the start of the first line matching `re` in the active editor. */
const cursorTo = (re) =>
  page.evaluate((src) => {
    const el = document.querySelector(".pane.active .cm-content");
    const v = (el.cmTile ?? el.cmView).view;
    const r = new RegExp(src);
    for (let n = 1; n <= v.state.doc.lines; n++) {
      const l = v.state.doc.line(n);
      if (r.test(l.text)) {
        v.dispatch({ selection: { anchor: l.from }, scrollIntoView: true });
        v.focus();
        return true;
      }
    }
    return false;
  }, re.source);
const NB = "Reports/Growth report.ipynb";
const nbCells = () => JSON.parse(disk(NB)).cells;

await check("a Jupyter notebook opens as Markdown with code cells and its saved outputs", async () => {
  await openNote("field data", "Field data");
  await waitFor(
    () =>
      page.evaluate(() => {
        const a = [...document.querySelectorAll(".pane.active .cm-ox-link")].find((x) => x.textContent.includes("Growth report"));
        a?.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
        return !!a;
      }),
    "the link to the notebook",
  );
  await waitTab("Growth report.ipynb");
  await waitFor(() => page.$$eval(".pane.active .nb-divider", (d) => d.length >= 2), "dividers between cells");
  // The editor draws what is near the screen: go to each cell before looking at its output.
  await cursorTo(/^print\("rows:"/);
  const first = await waitFor(() => page.$eval(".pane.active .nb-outputs", (o) => o.textContent).catch(() => null), "printed output");
  assert(first.includes("loading… 100%") && !first.includes("10%"), `a progress bar shows its last state: ${first}`);
  await cursorTo(/^df\.head\(\)/);
  await waitFor(() => page.$$eval(".pane.active .nb-table td", (t) => t.some((x) => x.textContent === "Kraków")), "the DataFrame as a table");
  await cursorTo(/^df\.plot\(\)/);
  await waitFor(() => page.$(".pane.active .nb-image"), "the figure");
  await heightsAgree("cell dividers and outputs");
  await cursorTo(/^1 \/ 0/);
  await waitFor(() => page.evaluate(() => [...document.querySelectorAll(".pane.active .nb-error-text .ansi-fg-1")].some((s) => s.textContent.includes("ZeroDivisionError"))), "the traceback in colour");
  await palette("focus outline");
  await waitFor(() => page.$$eval(".outline-row", (r) => r.map((x) => x.textContent.trim())).then((o) => o.includes("Growth report") && o.includes("Notes")), "headings in the outline");
  await press("Escape");
});

await check("editing a notebook changes only the cells you change in the file", async () => {
  const before = disk(NB);
  await cursorTo(/^# Growth report/);
  // The editor scrolls to the cursor a frame or two later: click the checkbox where it is once
  // it has stopped moving, not where it was when found (a click there misses it).
  const where = () =>
    page.evaluate(
      () =>
        new Promise((done) =>
          requestAnimationFrame(() =>
            requestAnimationFrame(() => {
              const cb = [...document.querySelectorAll(".pane.active .cm-ox-checkbox")].find((c) => c.closest(".cm-line")?.textContent.includes("Check the outliers"));
              cb?.scrollIntoView({ block: "center" });
              const r = cb?.getBoundingClientRect();
              done(r ? `${r.x + r.width / 2},${r.y + r.height / 2}` : null);
            }),
          ),
        ),
    );
  const at = await waitFor(async () => {
    const a = await where();
    return a && a === (await where()) ? a : null;
  }, "the task's checkbox, settled");
  const [x, y] = at.split(",").map(Number);
  await page.mouse.click(x, y);
  await waitFor(() => disk(NB).includes(`"- [x] Check the outliers 📅 2026-12-01 ✅ ${TODAY}\\n",`), "the task done in its cell", 5000);
  const a = before.split("\n");
  const b = disk(NB).split("\n");
  assert(a.length === b.length && a.filter((l, i) => l !== b[i]).length === 1, "one line of the file changed");
});

await check("notebook cells split, merge, insert and change kind from the palette", async () => {
  const base = disk(NB);
  assert(await cursorTo(/^See \[\[Methods/), "cursor on the Notes text");
  await palette("notebook: split the cell");
  await waitFor(() => nbCells().length === 9, "the split saved", 5000);
  const split = nbCells();
  assert(split[6].source.join("") === "## Notes\n" && /^[0-9a-f]{8}$/.test(split[7].id), `new cell: ${JSON.stringify(split[7])}`);
  await palette("notebook: merge the cell");
  await waitFor(() => disk(NB) === base, "merged back to the same file", 5000);
  assert(await cursorTo(/^## Notes/), "cursor on Notes");
  await palette("notebook: insert a code cell below");
  await press("i");
  await type("x = 42");
  await press("Escape");
  await waitFor(() => {
    const c = nbCells()[7];
    return c?.cell_type === "code" && c.source.join("") === "x = 42" && c.execution_count === null && Array.isArray(c.outputs);
  }, "the new code cell saved", 5000);
  await palette("notebook: make the cell a markdown");
  await waitFor(() => {
    const c = nbCells()[7];
    return c.cell_type === "markdown" && c.source.join("") === "x = 42" && !("outputs" in c);
  }, "the cell made Markdown", 5000);
});

await check("search finds text in a notebook's outputs and opens the notebook", async () => {
  await chord(["Control", "Shift"], "f");
  await page.waitForSelector(".search-pane .search-input");
  await page.evaluate(() => {
    const i = document.querySelector(".search-pane .search-input");
    i.value = "";
    i.dispatchEvent(new Event("input", { bubbles: true }));
    i.focus();
  });
  await type("Kraków");
  await waitFor(() => page.evaluate(() => [...document.querySelectorAll(".search-pane .pane-line-tag")].some((t) => t.textContent === "output")), "a hit marked as output");
  await openNote("gamma", "Gamma");
  await page.evaluate(() => document.querySelector(".search-pane .pane-line-tag").closest(".pane-line").click());
  await waitTab("Growth report.ipynb");
});

await check("a Plotly chart saved in a notebook draws without a network", async () => {
  await openNote("chart.ipynb", "Chart.ipynb");
  await waitFor(() => page.$$eval(".pane.active .nb-plotly .main-svg", (s) => s.length > 0), "the chart", 15000);
});

// Widgets: run by Ox's stand-in widget kernel (`ox test-kernel --widgets`).
put(
  "Reports/Widgets.ipynb",
  JSON.stringify(
    {
      cells: [
        { cell_type: "markdown", id: "w0", metadata: {}, source: ["# Widgets"] },
        { cell_type: "code", execution_count: null, id: "w1", metadata: {}, outputs: [], source: ["widgets"] },
        { cell_type: "code", execution_count: null, id: "w2", metadata: {}, outputs: [], source: ["html"] },
        { cell_type: "code", execution_count: null, id: "w3", metadata: {}, outputs: [], source: ["anywidget"] },
      ],
      metadata: { kernelspec: { display_name: "Widget kernel", language: "python", name: "oxwidgets" } },
      nbformat: 4,
      nbformat_minor: 5,
    },
    null,
    1,
  ) + "\n",
);
const RUN = "Reports/Run me.ipynb";
const runCells = () => JSON.parse(disk(RUN)).cells;

await check("Ctrl+Enter runs a cell in a kernel, asking for the kernel the first time", async () => {
  await openNote("run me", "Run me.ipynb");
  // The tab shows this notebook once its text is in the editor.
  await waitFor(() => cursorTo(/^hi$/), "cursor in the first code cell");
  assert((await page.$eval(".pane.active .nb-toolbar", (t) => t.textContent)).includes("Choose a kernel"), "no kernel yet");
  await chord(["Control"], "Enter");
  await waitFor(async () => (await pickerRows()).includes("Test kernel (oxtest)"), "the kernel picker");
  await press("Enter");
  await waitFor(() => page.$$eval(".pane.active .nb-outputs", (o) => o.some((x) => x.textContent.includes("hi"))), "the printed output", 15000);
  await waitFor(() => runCells()[1].outputs?.[0]?.text?.join("") === "hi" && runCells()[1].execution_count === 1, "the output saved", 5000);
  assert(JSON.parse(disk(RUN)).metadata.kernelspec.name === "oxtest", "the kernel recorded in the notebook");
  await waitFor(() => page.$eval(".pane.active .nb-kernel", (k) => k.textContent.includes("Test kernel") && k.textContent.includes("idle")), "the kernel idle in the bar");
});

await check("run all: an error stops nothing it should not, a chart draws, and outputs clear", async () => {
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .nb-toolbar button")].find((b) => b.textContent.includes("Run all")).click());
  await waitFor(() => runCells()[3].execution_count != null && runCells()[3].outputs.length === 1, "every cell run", 15000);
  const c = runCells();
  assert(c[2].outputs[0].ename === "ZeroDivisionError", "the error saved");
  assert(c[3].outputs[0].data["application/vnd.plotly.v1+json"], "the figure saved");
  await cursorTo(/^fig$/);
  await waitFor(() => page.$$eval(".pane.active .nb-plotly .main-svg", (s) => s.length > 0), "the chart", 15000);
  await waitFor(() => page.$$eval(".pane.active .nb-run-error", (e) => e.length === 1), "the failed cell marked");
  // Shift+Enter on the last cell runs it and adds a cell after it, as in Jupyter. The cursor is
  // put there again first: drawing the chart or the outputs' reload may have moved it or the focus.
  const ranBefore = c[3].execution_count;
  assert(await cursorTo(/^fig$/), "the last cell's line");
  await editorFocused();
  await chord(["Shift"], "Enter");
  await waitFor(() => page.evaluate(() => {
    const el = document.querySelector(".pane.active .cm-content");
    return (el.cmTile ?? el.cmView).view.state.doc.toString().endsWith("fig\n```\n\n```python\n\n```");
  }), "a new code cell after the last");
  // That run finishes before outputs are cleared; its output would otherwise land after the clear.
  await waitFor(() => runCells()[3].execution_count > ranBefore && runCells()[3].outputs.length === 1, "the last cell run again", 15000);
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .nb-toolbar button")].find((b) => b.textContent.includes("Clear outputs")).click());
  await waitFor(() => runCells().every((x) => x.cell_type !== "code" || (x.outputs.length === 0 && x.execution_count === null)), "outputs cleared", 5000);
});

const WIDGETS_NB = "Reports/Widgets.ipynb";
const widgetState = () => JSON.parse(disk(WIDGETS_NB)).metadata.widgets?.["application/vnd.jupyter.widget-state+json"]?.state ?? {};
const sliderReadouts = () => page.$$eval(".pane.active .widget-slider .widget-readout", (r) => r.map((x) => x.textContent).join());
const anyFrame = () =>
  waitFor(async () => {
    for (const f of page.frames()) {
      try {
        if (await f.$(".counter")) return f;
      } catch {}
    }
    return null;
  }, "the anywidget's frame", 15000);

await check("widgets: a slider prints into an Output widget, HTML is made safe, an anywidget runs in its frame", async () => {
  // Run me.ipynb's tab goes first: its editor would stay in the pane, hidden, toolbar and all.
  await waitTab("Run me.ipynb");
  await chord(["Control"], "w");
  await openNote("widgets", "Widgets.ipynb");
  await waitFor(() => page.$$eval(".pane.active .nb-run-btn", (b) => b.length === 3), "the three code cells");
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .nb-toolbar button")].find((b) => b.textContent.includes("Run all")).click());
  await waitFor(async () => (await sliderReadouts()) === "3", "the slider, live", 20000);
  await (await page.$(".pane.active .widget-slider .noUi-handle")).focus();
  await press("ArrowRight");
  await waitFor(() => page.$$eval(".pane.active .widget-output", (o) => o.some((x) => x.textContent.includes("n = 4"))), "the slider's print in the Output widget", 8000);
  const html = await waitFor(() => page.$eval(".pane.active .widget-html-content", (e) => e.innerHTML), "the HTML widget", 8000);
  assert(html.includes("<b>bold</b>") && !/onerror|script|javascript|img/i.test(html), `sanitised: ${html}`);
  assert((await page.evaluate(() => window.__oxPwned)) === undefined, "no script from the widget ran");
  const frame = await anyFrame();
  assert((await frame.$eval(".counter", (b) => b.textContent)) === "count 1", "the anywidget shows its state");
  assert(!(await page.$(".pane.active .counter")), "the anywidget's code runs in its frame, not in Ox's page");
  await frame.click(".counter");
  await waitFor(() => frame.$eval(".counter", (b) => b.textContent === "count 2"), "the click counted", 5000);
  // Escape in the frame goes back to the note, and Ox's keys work again.
  await press("Escape");
  await editorFocused();
});

await check("widgets keep their state when the kernel stops, and show from the notebook without one", async () => {
  await palette("Notebook: shut the kernel down");
  const saved = (pred) => Object.values(widgetState()).some(pred);
  await waitFor(() => saved((m) => m.model_name === "IntSliderModel" && m.state.value === 4) && saved((m) => m.model_name === "AnyModel" && m.state.count === 2), "the widgets' state saved", 10000);
  assert(saved((m) => m.model_name === "OutputModel" && JSON.stringify(m.state.outputs).includes("n = 4")), "the Output widget's outputs saved");
  assert(!saved((m) => "_esm" in m.state), "no anywidget code saved");
  assert(!JSON.stringify(JSON.parse(disk(WIDGETS_NB)).cells).includes("n = 4"), "the print stayed in the widget, not the cell");
  // The widgets still show; closed and opened again, they come from the saved state.
  assert((await sliderReadouts()) === "4", "the slider still shows");
  await chord(["Control"], "w");
  await openNote("widgets", "Widgets.ipynb");
  await waitFor(async () => (await sliderReadouts()) === "4", "the slider from the saved state", 10000);
  assert(await page.$$eval(".pane.active .widget-output", (o) => o.some((x) => x.textContent.includes("n = 4"))), "the Output widget from the saved state");
  await waitFor(() => page.$$eval(".pane.active .nb-widget-note", (n) => n.some((x) => x.textContent.includes("not saved"))), "the anywidget says its code is not saved");
});

const PAIRED_NB = "Reports/_Paired.ipynb";
const pairedNb = () => JSON.parse(disk(PAIRED_NB));
const editInView = (from, to) =>
  page.evaluate(
    (from, to) => {
      const el = document.querySelector(".pane.active .cm-content");
      const v = (el.cmTile ?? el.cmView).view;
      const i = v.state.doc.toString().indexOf(from);
      v.dispatch({ changes: { from: i, to: i + from.length, insert: to } });
    },
    from,
    to,
  );

await check("a note with jupyter: runs, its outputs in a notebook beside it, kept out of the way", async () => {
  await openNote("paired", "Paired");
  await waitFor(() => cursorTo(/^hello$/), "cursor in the first block");
  assert((await page.$eval(".pane.active .nb-toolbar", (t) => t.textContent)).includes("outputs in _Paired.ipynb"), "the bar names the outputs notebook");
  assert((await page.$$eval(".pane.active .nb-divider", (d) => d.length)) === 2, "the two Python blocks are cells; the bash block is text");
  await chord(["Control"], "Enter");
  await waitFor(() => page.$$eval(".pane.active .nb-outputs", (o) => o.some((x) => x.textContent.includes("hello"))), "the output under the block", 15000);
  await waitFor(() => existsSync(join(vault, PAIRED_NB)) && pairedNb().cells.some((c) => c.cell_type === "code" && c.outputs?.[0]?.text?.join("") === "hello"), "the output in the sidecar", 5000);
  const nb = pairedNb();
  assert(nb.metadata.ox.paired === "Paired.md" && nb.metadata.kernelspec.name === "oxtest", "paired, with its kernel");
  assert(nb.cells.map((c) => c.cell_type).join(",") === "raw,markdown,code,markdown,code", `the note's text as cells: ${nb.cells.map((c) => c.cell_type)}`);
  assert(disk("Reports/Paired.md") === "---\njupyter: oxtest\n---\n# Paired\n\nText first.\n\n```python\nhello\n```\n\n```bash\nnot run\n```\n\n```python\nfig\n```\n", "the note stays as it was written");
  // Not in the switcher: it opens through its note.
  await chord(["Control"], "o");
  await type("paired");
  await waitFor(async () => (await pickerRows()).length > 0, "switcher rows");
  assert(!(await pickerRows()).some((r) => r.includes("_Paired.ipynb")), `sidecar hidden: ${await pickerRows()}`);
  await press("Escape");
});

await check("a paired block's code changed since it ran shows so, until it runs again", async () => {
  await waitFor(() => cursorTo(/^hello$/), "the paired note");
  await editInView("\nhello\n", "\nhey\n");
  await waitFor(() => page.$$eval(".pane.active .nb-changed", (c) => c.length === 1), "code changed");
  assert(await page.$(".pane.active .nb-outputs.nb-stale"), "its outputs dimmed");
  await cursorTo(/^hey$/);
  await chord(["Control"], "Enter");
  await waitFor(() => page.$$eval(".pane.active .nb-outputs", (o) => o.some((x) => x.textContent.includes("hey"))), "the new output", 15000);
  await waitFor(() => page.$$eval(".pane.active .nb-changed", (c) => c.length === 0), "no longer changed");
  await waitFor(() => pairedNb().cells.some((c) => c.cell_type === "code" && c.source.join("") === "hey"), "the sidecar follows the note", 5000);
});

await check("taking jupyter: out of a note asks about its outputs, and keeps them as a notebook", async () => {
  await waitFor(() => cursorTo(/^hey$/), "the paired note");
  await editInView("jupyter: oxtest\n", "");
  await waitFor(() => page.$(".prompt"), "asked what to do with _Paired.ipynb", 8000);
  assert((await page.$eval(".prompt", (p) => p.textContent)).includes("_Paired.ipynb"), "the prompt names it");
  await press("y");
  await waitFor(() => !("ox" in (pairedNb().metadata ?? {})), "a notebook of its own", 5000);
  await waitFor(async () => !(await page.$(".pane.active .nb-toolbar")), "the note is a plain note again");
});


// Syncthing (P6), against the pretend Syncthing above.
const stItem = () => page.$eval('.status-item[data-status="syncthing"]', (e) => e.textContent).catch(() => null);
const switcherFinds = async (q) => {
  await chord(["Control"], "o");
  await type(q);
  await sleep(300);
  const rows = await pickerRows();
  await press("Escape");
  return rows;
};
const setOption = async (name, value) => {
  const input = await (await settingRow(name)).$("input");
  await input.click({ clickCount: 3 });
  await chord(["Control"], "a");
  await type(value);
  await press("Enter");
};

await check("Syncthing: switched on, its API key kept on this device, the status bar says how the vault syncs", async () => {
  assert((await switcherFinds("Shared.sync-conflict")).some((r) => r.startsWith("Shared.sync-conflict")), "a conflict copy is an ordinary note while the plugin is off");
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="plugins"]');
  await page.$eval('.plugin-row[data-plugin="syncthing"] .switch', (s) => s.click());
  await waitFor(() => /\[plugins\.syncthing\]\s*\nenabled = true/.test(configToml()), "enabled = true written");
  await waitFor(async () => (await stItem()) === "Syncthing: not set up · 2 conflicts", "not set up, two conflicts", 6000);
  await page.waitForSelector('.settings-nav-item[data-section="plugin:syncthing"]');
  await page.click('.settings-nav-item[data-section="plugin:syncthing"]');
  assert((await (await settingRow("API key")).$eval("input", (i) => i.type)) === "password", "the key is shown as dots");
  assert((await (await settingRow("API key")).$eval(".setting-desc", (d) => d.textContent)).includes("Kept on this device only"), "and said to stay on this device");
  await setOption("Syncthing's address", "http://127.0.0.1:1");
  await setOption("API key", "e2e-key");
  await waitFor(() => deviceToml().includes('api_key = "e2e-key"'), "the key in this computer's settings");
  assert(!configToml().includes("e2e-key") && !configToml().includes("127.0.0.1:1"), `nothing of it in the vault: ${configToml()}`);
  await waitFor(async () => (await stItem()) === "Syncthing: not running · 2 conflicts", `not running at a closed port (${await stItem()})`, 6000);
  await setOption("Syncthing's address", `http://127.0.0.1:${syncthing.address().port}`);
  await waitFor(async () => (await stItem()) === "Syncthing: up to date · 2 conflicts", "up to date", 6000);
  await press("Escape");
  const cls = await page.$eval('.status-item[data-status="syncthing"]', (e) => e.className);
  assert(cls.includes("warn"), `conflicts ask for attention: ${cls}`);
  assert(!(await switcherFinds("Shared.sync-conflict")).some((r) => r.startsWith("Shared.sync-conflict")), "conflict copies leave the switcher");
});

await check("Syncthing: a saved note is scanned at once, and the status bar follows Syncthing", async () => {
  await openNote("Shared", "Shared");
  await editorFocused();
  stCalls.length = 0;
  await press("Escape", "G", "o");
  await type("Lunch after.");
  await waitFor(() => disk("Synced/Shared.md").includes("Lunch after."), "autosaved");
  await waitFor(() => stCalls.some((c) => c.startsWith("POST /rest/db/scan?folder=vault&sub=Synced%2FShared.md")), `a scan of the note (${stCalls.filter((c) => c.startsWith("POST"))})`, 6000);
  await press("Escape");
  Object.assign(stState, { state: "syncing", needTotalItems: 2, needBytes: 3 * 1024 * 1024 });
  await palette("syncthing scan the vault");
  await waitFor(() => stCalls.some((c) => c === "POST /rest/db/scan?folder=vault"), "a scan of the whole vault");
  await waitFor(async () => (await stItem()) === "Syncthing: syncing, 2 left (3.0 MB) · 2 conflicts", "syncing", 6000);
  Object.assign(stState, { state: "idle", needTotalItems: 0, needBytes: 0 });
  await waitFor(async () => (await stItem()) === "Syncthing: up to date · 2 conflicts", "up to date again (asked again soon while it syncs)", 6000);
});

await check("Syncthing: a conflict copy opens beside its note; the merge is kept and the copy trashed", async () => {
  await page.click('.status-item[data-status="syncthing"]');
  await page.waitForSelector(".picker-input");
  await waitFor(async () => (await pickerRows()).join() === "Gone,Shared", `both conflicts listed (${await pickerRows()})`);
  await type("shared");
  await press("Enter");
  await page.waitForSelector(".merge-dialog .cm-mergeView");
  const sides = await page.$$eval(".merge-dialog .cm-content", (els) => els.map((e) => e.textContent));
  assert(sides[0].includes("on Monday") && sides[0].includes("Lunch after.") && sides[1].includes("on Tuesday"), `the note and the copy: ${sides}`);
  // Take the copy's day into the note, keeping the line written since.
  await page.waitForSelector(".merge-dialog .cm-merge-revert button");
  await page.$eval(".merge-dialog .cm-merge-revert button", (b) => b.dispatchEvent(new MouseEvent("mousedown", { bubbles: true })));
  await waitFor(() => page.$eval(".merge-dialog .cm-content", (e) => e.textContent.includes("on Tuesday")), "the copy's line taken");
  await page.evaluate(() => [...document.querySelectorAll(".merge-dialog .btn")].find((b) => b.textContent.includes("Keep the left side")).click());
  await waitFor(() => disk("Synced/Shared.md").includes("on Tuesday") && disk("Synced/Shared.md").includes("Lunch after."), "the merge saved");
  await waitFor(() => !existsSync(join(vault, "Synced/Shared.sync-conflict-20261202-102644-EHZ6OV2.md")), "the copy gone");
  assert(existsSync(join(vault, ".trash/Synced/Shared.sync-conflict-20261202-102644-EHZ6OV2.md")), "into .trash");
  assert((await editorText()).includes("on Tuesday"), "the open note follows");
  await waitFor(async () => (await stItem()) === "Syncthing: up to date · 1 conflict", "one conflict left", 6000);
});

await check("Syncthing: a conflict copy whose note is gone makes it again", async () => {
  await palette("syncthing resolve conflict");
  await waitFor(() => page.$eval(".modal .prompt-title", (e) => e.textContent.includes("Synced/Gone.md no longer exists")), "asked to restore");
  await press("y");
  await waitFor(() => existsSync(join(vault, "Synced/Gone.md")) && disk("Synced/Gone.md").includes("Only the copy is left."), "the note made from the copy");
  await waitFor(async () => (await stItem()) === "Syncthing: up to date", "no conflicts left", 6000);
});

await check("Vim's j and k go one line at a time below rendered blocks", async () => {
  await openNote("Stacked", "Stacked");
  await waitFor(() => page.$$eval(".pane.active .ox-tasks-block", (b) => b.length === 2), "both task blocks drawn", 8000);
  await heightsAgree("rendered blocks");
  const line = () =>
    page.evaluate(() => {
      const el = document.querySelector(".pane.active .cm-content");
      const v = (el.cmTile ?? el.cmView).view;
      return v.state.doc.lineAt(v.state.selection.main.head).number;
    });
  assert(await cursorTo(/five$/), "the last task");
  await press("Escape");
  const last = await line();
  // Up through the list, the blank line and the heading, to the blank line under the block.
  for (let i = 1; i <= 7; i++) {
    await press("k");
    await waitFor(async () => (await line()) === last - i, `k number ${i} to line ${last - i} (at ${await line()})`, 2000);
  }
  for (let i = 6; i >= 0; i--) {
    await press("j");
    await waitFor(async () => (await line()) === last - i, `back down to line ${last - i}`, 2000);
  }
});

const inboxItem = () => page.$eval('.status-item[data-status="inbox"]', (e) => e.textContent).catch(() => null);
const inboxNotes = () => (existsSync(join(vault, "Inbox")) ? readdirSync(join(vault, "Inbox")).filter((f) => f.endsWith(".md")) : []);
const reviewText = () => page.$eval(".review-text", (a) => a.value).catch(() => null);
/** Wait for the review to show `want`; on failure, say what it shows. */
const reviewShows = async (want, what) => {
  let seen = null;
  await waitFor(async () => (seen = await reviewText()) === want, what).catch(async (e) => {
    const view = await page.$eval(".review", (r) => r.innerText.replace(/\s+/g, " ").slice(0, 300)).catch(() => "no review");
    throw new Error(`${e.message}; it shows ${JSON.stringify(seen)}: ${view}`);
  });
};
const selectInReview = (part) =>
  page.evaluate((t) => {
    const a = document.querySelector(".review-text");
    const i = a.value.indexOf(t);
    a.focus();
    a.setSelectionRange(i, i + t.length);
  }, part);
const pickFirst = async (query, label) => {
  await page.waitForSelector(".picker-input");
  await type(query);
  await waitFor(async () => (await pickerRows())[0] === label, `${label} first among ${query}`);
  await press("Enter");
};

await check("Inbox: Alt+C captures into a note of its own; the status bar counts what waits, and says a review is due", async () => {
  await focusUnpinned();
  await waitFor(async () => (await inboxItem()) === "📥 2", "the two old tasks counted");
  // A review last done long ago: due now.
  put(".ox/review.toml", 'last = "2026-01-05"\n');
  await chord(["Alt"], "c");
  await page.waitForSelector(".capture-box .capture-text");
  await type("Call the plumber");
  await chord(["Shift"], "Enter");
  await type("[ ] buy milk");
  await chord(["Shift"], "Enter");
  await type("An idea for the house");
  await press("Enter");
  await waitFor(async () => !(await page.$(".capture-box")) && inboxNotes().length === 1, "captured, the box gone");
  const note = disk(`Inbox/${inboxNotes()[0]}`);
  assert(/^---\ncaptured: \d{4}-\d\d-\d\dT\d\d:\d\d\nsource: ox\n---\nCall the plumber\n- \[ \] buy milk\nAn idea for the house\n$/.test(note), note);
  assert(inboxNotes()[0].startsWith(TODAY), inboxNotes()[0]);
  await waitFor(async () => (await inboxItem()) === "📥 3 · review due", "three waiting, a review due", 6000);
  const notice = await waitFor(() => page.$$eval(".notice.review-due", (n) => n.map((x) => x.textContent).join("|")), "the review-due notice", 6000);
  assert(notice.includes("A review is due: 3 items waiting") && notice.includes("Start"), notice);
});

await check("Review: a part as a task, a part done, the rest moved; tasks in old daily notes dropped, undone and done", async () => {
  await page.$$eval(".notice.review-due button", (b) => b.find((x) => x.textContent === "Start").click());
  await waitFor(async () => (await reviewText())?.startsWith("Call the plumber"), "the capture first");
  const capture = `Inbox/${inboxNotes()[0]}`;
  // A part as a task under a heading, scheduled for Friday.
  await selectInReview("- [ ] buy milk");
  await press("t");
  await pickFirst("Home#Tasks", "Home › Tasks");
  await page.waitForSelector(".prompt-title");
  assert((await page.$eval(".prompt-title", (e) => e.textContent)).startsWith("When?"), "asks when");
  await type("fri");
  await press("Enter");
  const now = new Date();
  const fri = new Date(now.getFullYear(), now.getMonth(), now.getDate() + ((5 - now.getDay() + 7) % 7 || 7));
  const friday = `${fri.getFullYear()}-${String(fri.getMonth() + 1).padStart(2, "0")}-${String(fri.getDate()).padStart(2, "0")}`;
  await waitFor(() => /## Tasks\n- \[ \] fix the gate\n- \[ \] buy milk .*\n\n## Ideas\n$/.test(disk("Projects/Home.md")) && disk("Projects/Home.md").includes(friday), "the task in Home, scheduled");
  await reviewShows("Call the plumber\nAn idea for the house\n", "the rest stays");
  // A part done already: under the Work Log of today's daily note.
  await selectInReview("Call the plumber");
  await press("x");
  await waitFor(() => /## Work Log\n- \[x\] Call the plumber/.test(disk(`Daily/${TODAY}.md`)), "in the Work Log");
  await reviewShows("An idea for the house\n", "the idea left");
  // The rest moved under a heading: the capture is used up.
  await press("m");
  await pickFirst("Home#Ideas", "Home › Ideas");
  await waitFor(() => disk("Projects/Home.md").endsWith("## Ideas\nAn idea for the house\n") && !existsSync(join(vault, capture)), "moved; the capture in the trash");
  // The old daily note's tasks: cancelled, undone, dropped, undone, done; the last skipped.
  await reviewShows("- [ ] oil the bicycle chain", "the first old task");
  assert((await page.$eval(".review-from", (e) => e.textContent)).includes("daily note of 2026-11-10"), "says where it is from");
  assert((await page.$$eval(".review-keys button", (b) => b.map((x) => x.textContent.replace(/\s+/g, " ").trim()))).includes("c Cancel"), "a Cancel key");
  await press("c");
  const cancelled = new RegExp(`- \\[-\\] oil the bicycle chain( ❌ ${TODAY}|  \\[cancelled:: ${TODAY}\\])\n`);
  await waitFor(() => cancelled.test(disk("Daily/2026-11-10.md")), "cancelled, with today's date");
  await reviewShows("- [ ] an old idea to drop", "the next after cancelling");
  await press("u");
  await waitFor(() => disk("Daily/2026-11-10.md").includes("- [ ] oil the bicycle chain\n"), "cancelling undone");
  await reviewShows("- [ ] oil the bicycle chain", "shown again after cancelling");
  await press("d");
  await waitFor(() => disk("Daily/2026-11-10.md").includes("- [-] oil the bicycle chain"), "dropped");
  await reviewShows("- [ ] an old idea to drop", "the next");
  await press("u");
  await waitFor(() => disk("Daily/2026-11-10.md").includes("- [ ] oil the bicycle chain\n"), "undone");
  await reviewShows("- [ ] oil the bicycle chain", "shown again");
  await press("x");
  await waitFor(() => disk("Daily/2026-11-10.md").includes("- [x] oil the bicycle chain"), "done in place");
  // Keys wait while an action is under way: the next item first.
  await reviewShows("- [ ] an old idea to drop", "the last item");
  await press("s");
  await waitFor(() => page.$eval(".review-end-title", (e) => e.textContent).catch(() => null), "the end");
  assert((await page.$eval(".review-end", (e) => e.textContent)).includes("4 items put away, 1 left for next time"), await page.$eval(".review-end", (e) => e.textContent));
  await waitFor(() => disk(".ox/review.toml").includes(`last = "${TODAY}"`), "the review's date kept");
  await waitFor(async () => (await inboxItem()) === "📥 1", "one left, no review due", 6000);
  await chord(["Control"], "w");
  await waitFor(async () => !(await page.$(".review")), "the review's tab closed").catch(async (e) => {
    throw new Error(`${e.message}; ${JSON.stringify(await state())}, focus on ${await page.evaluate(() => document.activeElement?.className)}`);
  });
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
  const right = await sideTabs("right");
  assert(right.length === 2 && right[1].includes("Graph"), `sidebar sections restored: ${JSON.stringify(right)}`);
  // The review, opened and closed again before the layout was saved, stays closed.
  assert(!(await page.$(".review")), "the review's tab, closed before the reload, is not back");
});

await check("a panel in a tab comes back in its tab after a reload, and not in its sidebar", async () => {
  try {
    await mainPane();
    await panelToTab("Agent");
    await sleep(1800); // workspace saves are debounced
    await page.reload();
    await page.waitForSelector(".app");
    await waitFor(() => page.$('.tab[data-panel-tab="agent"]'), "the Agent's tab restored");
    assert(!(await sideTabs("right")).flat().includes("Agent"), "not in the sidebar too");
    assert(!(await page.$('.tab[data-panel-tab="agent"] .tab-close')), "still without a ×");
    await selectTabEl('.tab[data-panel-tab="agent"]');
    await waitTab("Agent");
    await waitFor(() => page.$(".pane.active .panel-in-tab .agent-panel"), "the chat drawn in its tab");
    await runCommandNamed("Move panel back to the sidebar");
    await waitFor(async () => !(await page.$('.tab[data-panel-tab="agent"]')), "the tab gone");
    await waitFor(async () => (await sideTabs("right"))[0].includes("Agent"), "back in the sidebar");
    // A reload at once, before the save that waits for a pause: the page saves the layout as it
    // goes, so the panel is not back in its tab.
    await page.reload();
    await page.waitForSelector(".app");
    await waitFor(async () => (await sideTabs("right"))[0].includes("Agent"), "in the sidebar after a reload at once");
    assert(!(await page.$('.tab[data-panel-tab="agent"]')), "not in a tab again");
  } finally {
    await panelsBack();
  }
});

await check("at phone size: one pane, a bottom bar, and the sidebars as drawers", async () => {
  await page.setViewport({ width: 412, height: 860, isMobile: true, hasTouch: true });
  await waitFor(() => page.$(".app.phone"), "the phone layout");
  const visiblePanes = () => page.$$eval(".pane", (ps) => ps.filter((p) => p.offsetParent).length);
  assert((await visiblePanes()) === 1, "one pane shows");
  assert(!(await page.$(".zoom-btn")), "no zoom button: the one pane fills the screen already");
  assert(!(await page.$(".statusbar")), "the bottom bar instead of the status bar");
  const labels = await page.$$eval(".phone-btn .phone-label", (b) => b.map((x) => x.textContent).join());
  assert(labels === "Files,Open,Today,Search,Commands,Panels", labels);
  assert(!(await page.$(".sidebar.left")) && !(await page.$(".sidebar.right")), "the drawers start closed");
  assert((await page.evaluate(() => document.documentElement.scrollWidth)) <= 412, "nothing wider than the screen");
  await page.tap(".phone-btn[aria-label=Files]");
  await waitFor(() => page.$(".sidebar.left .tree-row"), "the files drawer");
  // A note opened from the drawer closes it.
  let row = null;
  for (const r of await page.$$(".sidebar.left .tree-row")) if ((await r.evaluate((e) => e.textContent)).includes("Field data")) row = r;
  assert(row, "Field data in the drawer");
  await row.tap();
  await waitFor(async () => !(await page.$(".sidebar.left")) && (await activeTab()) === "Field data", "the note open, the drawer closed");
  // The switcher opens notes in the one pane, never in a new split.
  await page.tap(".phone-btn[aria-label=Open]");
  await page.waitForSelector(".picker-input");
  await type("growth");
  await waitFor(async () => (await pickerRows())[0] === "Growth report.ipynb", "the switcher's row");
  await press("Enter");
  await waitTab("Growth report.ipynb");
  assert((await visiblePanes()) === 1, "still one pane");
  // A notebook's buttons wrap rather than make the page wider than the screen, which would zoom
  // it all out (and put the foot of a drawer behind the bottom bar).
  await page.waitForSelector(".pane.active .nb-toolbar");
  assert((await page.evaluate(() => document.documentElement.scrollWidth)) <= 412, "a notebook is no wider than the screen");
  await page.setViewport({ width: 1400, height: 900 });
  await waitFor(async () => !(await page.$(".app.phone")), "the desktop layout again");
});

await check("Syncthing at phone size: the status at the foot of the file drawer, conflicts compared in one column", async () => {
  put("Synced/Shared.sync-conflict-20261203-080000-EHZ6OV2.md", disk("Synced/Shared.md").replace("on Tuesday", "on Wednesday"));
  await page.setViewport({ width: 412, height: 860, isMobile: true, hasTouch: true });
  await waitFor(() => page.$(".app.phone"), "the phone layout");
  await palette("syncthing scan the vault");
  await waitFor(() => page.$(".phone-btn[aria-label=Files] .phone-mark"), "the Files button marked", 6000);
  await page.tap(".phone-btn[aria-label=Files]");
  const item = await waitFor(() => page.$('.sidebar.left .drawer-status .status-item[data-status="syncthing"]'), "the status in the drawer");
  assert((await item.evaluate((e) => e.textContent)) === "Syncthing: up to date · 1 conflict", await item.evaluate((e) => e.textContent));
  // The scan's notice sits over the foot of the screen.
  await page.$$eval(".notice", (ns) => ns.forEach((n) => n.click()));
  await item.tap();
  await page.waitForSelector(".merge-dialog.unified .cm-editor");
  assert(!(await page.$(".merge-dialog .cm-mergeView")), "one column, not two");
  assert(await page.$(".merge-dialog .merge-reject"), "each change can take the copy's side");
  await page.evaluate(() => [...document.querySelectorAll(".merge-dialog .btn")].find((b) => b.textContent === "Use the copy").click());
  await waitFor(() => disk("Synced/Shared.md").includes("on Wednesday"), "the copy's version saved");
  await waitFor(() => !existsSync(join(vault, "Synced/Shared.sync-conflict-20261203-080000-EHZ6OV2.md")), "the copy gone");
  await waitFor(async () => !(await page.$(".phone-btn[aria-label=Files] .phone-mark")), "nothing to attend to", 6000);
  await page.setViewport({ width: 1400, height: 900 });
  await waitFor(async () => !(await page.$(".app.phone")), "the desktop layout again");
});

await check("at phone size, a panel moves into the one pane's tabs and back by command", async () => {
  try {
    await page.setViewport({ width: 412, height: 860, isMobile: true, hasTouch: true });
    await waitFor(() => page.$(".app.phone"), "the phone layout");
    await panelToTab("Agent");
    await waitFor(() => page.$(".pane.active .panel-in-tab .agent-box"), "the chat fills the pane");
    const footer = await agentFooter();
    assert(footerPlaced(footer), `the model menu below the box, left of Send: ${JSON.stringify(footer)}`);
    const width = await page.$eval(".pane.active .panel-in-tab", (e) => e.getBoundingClientRect().width);
    assert(width > 380, `the whole width: ${width}`);
    assert(!(await page.$(".sidebar.right")), "no drawer open");
    // Shown again by its command: the tab comes forward, and no drawer opens.
    await clearNotices();
    await runCommandNamed("Agent: show the chat");
    await waitTab("Agent");
    // The chat's box takes the focus a frame later: until it has, the palette opened next could
    // lose it, and its Enter go to the chat.
    await waitFor(() => page.evaluate(() => document.activeElement?.classList.contains("agent-box")), "the chat's box has the focus");
    assert(!(await page.$(".sidebar.right")), "still no drawer");
    await runCommandNamed("Move panel back to the sidebar");
    await waitFor(async () => !(await page.$('.tab[data-panel-tab="agent"]')), "the tab gone");
    await waitFor(() => page.$(".sidebar.right .agent-panel"), "back in the panels drawer, shown");
    await runCommandNamed("Hide right sidebar");
  } finally {
    await panelsBack();
    await page.setViewport({ width: 1400, height: 900 });
    await waitFor(async () => !(await page.$(".app.phone")), "the desktop layout again");
  }
});

// Git (P7), through the git program: the vault becomes a repository, with a bare one
// standing in for the remote and a second clone for another computer.
const gitDir = mkdtempSync(join(tmpdir(), "ox-e2e-git-"));
const bare = join(gitDir, "remote.git");
const elsewhere = join(gitDir, "elsewhere");
const sh = (cwd, ...args) =>
  execFileSync("git", args, {
    cwd,
    encoding: "utf8",
    env: { ...process.env, GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1", GIT_AUTHOR_NAME: "E2E", GIT_AUTHOR_EMAIL: "e2e@example.org", GIT_COMMITTER_NAME: "E2E", GIT_COMMITTER_EMAIL: "e2e@example.org" },
  });
const pushElsewhere = (file, change) => {
  sh(elsewhere, "pull", "-q", "--rebase");
  writeFileSync(join(elsewhere, file), change(readFileSync(join(elsewhere, file), "utf8")));
  sh(elsewhere, "commit", "-q", "-am", `elsewhere: ${file}`);
  sh(elsewhere, "push", "-q");
};
const gitItem = () => page.$eval('.status-item[data-status="git"]', (e) => e.textContent).catch(() => null);
const clickButton = (text) => page.evaluate((t) => [...document.querySelectorAll(".merge-dialog .btn")].find((b) => b.textContent === t).click(), text);

await check("Git: switched on, the status bar shows the branch; sync commits and pushes", async () => {
  mkdirSync(bare);
  sh(bare, "init", "-q", "--bare", "-b", "main");
  sh(vault, "init", "-q", "-b", "main");
  for (const [k, v] of [["user.name", "E2E"], ["user.email", "e2e@example.org"], ["commit.gpgsign", "false"], ["core.hooksPath", "/dev/null"]]) sh(vault, "config", k, v);
  sh(vault, "add", "-A", "--", ".", ":(exclude).ox/workspace.json", ":(exclude).ox/index.sqlite*", ":(exclude).ox/agents.json", ":(exclude).ox/chats");
  sh(vault, "commit", "-q", "-m", "start");
  sh(vault, "remote", "add", "origin", bare);
  sh(vault, "push", "-q", "-u", "origin", "main");
  sh(gitDir, "clone", "-q", bare, "elsewhere");
  for (const [k, v] of [["commit.gpgsign", "false"], ["core.hooksPath", "/dev/null"]]) sh(elsewhere, "config", k, v);
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="plugins"]');
  await page.$eval('.plugin-row[data-plugin="git"] .switch', (s) => s.click());
  await waitFor(() => /\[plugins\.git\]\s*\nenabled = true/.test(configToml()), "enabled = true written");
  await press("Escape");
  // Switching it on changed .ox/config.toml.
  await waitFor(async () => /^Git: main · \d+ changed$/.test((await gitItem()) ?? ""), "the branch and the changes", 8000);
  const title = await page.$eval('.status-item[data-status="git"]', (e) => e.title);
  assert(!title.includes("Syncthing"), `.git is left out of Syncthing here: ${title}`);
  await palette("git sync commit pull and push");
  await waitFor(async () => (await gitItem()) === "Git: main ✓", "in step with the remote", 10000);
  assert(sh(bare, "log", "-1", "--format=%s").startsWith("vault backup: "), sh(bare, "log", "-1", "--format=%s"));
  const tracked = sh(bare, "ls-tree", "-r", "--name-only", "main");
  assert(tracked.includes(".ox/config.toml") && !tracked.includes("workspace.json") && !tracked.includes("index.sqlite"), "this machine's own files are not committed");
});

await check("Git: a note changed on another computer comes in with a sync, into the open editor", async () => {
  await openNote("GitNote", "GitNote");
  pushElsewhere("GitNote.md", (t) => t.replace("Agenda follows.", "Agenda follows, from elsewhere."));
  await palette("git sync commit pull and push");
  await waitFor(async () => (await editorText()).includes("from elsewhere"), "the editor follows", 10000);
  await waitFor(async () => (await gitItem()) === "Git: main ✓", "in step", 10000);
});

await check("Git: a conflict stops the sync; resolved in the compare view, the sync finishes", async () => {
  pushElsewhere("GitNote.md", (t) => t.replace("at noon.", "at one, elsewhere."));
  assert(await cursorTo(/meeting is at noon/), "the line");
  await press("Escape", "A");
  await type(" Here too.");
  await press("Escape");
  await waitFor(() => disk("GitNote.md").includes("Here too."), "saved");
  await palette("git sync commit pull and push");
  await waitFor(async () => (await gitItem()) === "Git: main · 1 conflict", "one conflict", 10000);
  assert(disk("GitNote.md").includes("<<<<<<<"), "markers in the file");
  // The status item opens the Git panel, the conflict at the top of the repository's files.
  await page.click('.status-item[data-status="git"]');
  await page.waitForSelector(".git-panel .git-file.conflict");
  assert(
    await page.$eval(".git-panel", (p) => {
      const sec = p.closest(".sidebar.right .side-section");
      return !!sec && sec.querySelector(".side-tabs")?.textContent.includes("Outline");
    }),
    "the panel is in the right sidebar, beside the outline",
  );
  await page.click(".git-panel .git-file.conflict");
  await page.waitForSelector(".merge-dialog .cm-mergeView");
  const sides = await page.$$eval(".merge-dialog .cm-content", (els) => els.map((e) => e.textContent));
  assert(sides[0].includes("at noon. Here too.") && sides[1].includes("at one, elsewhere.") && !sides.join().includes("<<<<<<<"), `yours and the remote's: ${sides}`);
  assert(sides[0].includes("from elsewhere") && sides[1].includes("from elsewhere"), "what did not clash is in both");
  await clickButton("Keep the left side");
  await waitFor(() => !disk("GitNote.md").includes("<<<<<<<") && disk("GitNote.md").includes("at noon. Here too."), "resolved");
  await waitFor(async () => (await gitItem()) === "Git: main ✓", "the sync finished", 10000);
  assert(sh(bare, "show", "main:GitNote.md").includes("at noon. Here too."), "the resolution pushed");
  await waitFor(async () => (await editorText()).includes("Here too.") && !(await editorText()).includes("<<<<<<<"), "the editor follows");
});

await check("Git: a changed note opens beside the last commit; going back restores it", async () => {
  assert(await cursorTo(/Agenda follows/), "the line");
  await press("Escape", "A");
  await type(" Scratch that.");
  await press("Escape");
  await waitFor(() => disk("GitNote.md").includes("Scratch that."), "saved");
  await waitFor(async () => /^Git: main · \d+ changed$/.test((await gitItem()) ?? ""), "changed", 8000);
  // git:changes lists them in a picker.
  await palette("git changed files");
  await page.waitForSelector(".picker-input");
  await type("GitNote");
  await waitFor(async () => (await pickerRows())[0] === "GitNote", "the note listed");
  await press("Escape");
  // The panel lists them too: a click compares.
  await page.click('.status-item[data-status="git"]');
  await waitFor(async () => (await page.$$eval(".git-panel .git-file .git-file-name", (els) => els.map((e) => e.textContent))).includes("GitNote"), "the change in the panel", 8000);
  await page.evaluate(() => [...document.querySelectorAll(".git-panel .git-file")].find((r) => r.querySelector(".git-file-name")?.textContent === "GitNote").click());
  await page.waitForSelector(".merge-dialog .cm-mergeView");
  const sides = await page.$$eval(".merge-dialog .cm-content", (els) => els.map((e) => e.textContent));
  assert(sides[0].includes("Scratch that.") && !sides[1].includes("Scratch that."), `now and committed: ${sides}`);
  await clickButton("Use the committed version");
  await waitFor(() => !disk("GitNote.md").includes("Scratch that."), "back to the last commit");
  await waitFor(async () => !(await editorText()).includes("Scratch that."), "the editor too");
  await waitFor(async () => (await gitItem()) === "Git: main ✓", "nothing changed", 8000);
});

// Git: the panel, and several repositories (P11).
const gitRows = (sel) => page.$$eval(`.git-panel ${sel}`, (els) => els.map((e) => e.textContent.trim()));

await check("Git panel: the commit box commits with its message; the last commits are listed", async () => {
  put("GitPanel.md", "# Panel\n");
  await palette("git show the git panel");
  await page.waitForSelector(".git-panel .git-message");
  await waitFor(
    () =>
      page.$eval('.sidebar.right .side-tabs button[data-panel="git"]', (b) => {
        const s = b.closest(".side-tab-list").getBoundingClientRect();
        const r = b.getBoundingClientRect();
        return b.classList.contains("on") && r.left >= s.left - 1 && r.right <= s.right + 1;
      }),
    "the Git tab chosen and in sight",
  );
  await waitFor(async () => (await gitRows(".git-file .git-file-name")).includes("GitPanel"), "the new note listed", 8000);
  assert((await gitRows(".git-file .git-letter")).includes("?"), "marked new");
  await page.click(".git-panel .git-message");
  await page.keyboard.type("Notes from the panel");
  await chord(["Control"], "Enter");
  await waitFor(() => sh(vault, "log", "-1", "--format=%s").trim() === "Notes from the panel", "committed with the message", 8000);
  await waitFor(async () => (await page.$eval(".git-panel .git-message", (e) => e.value)) === "", "the box emptied");
  await waitFor(async () => (await gitRows(".git-log-summary"))[0] === "Notes from the panel", "listed first among the last commits", 8000);
  assert((await gitRows(".git-log-meta"))[0].startsWith("E2E · "), "who and when");
  // Keys: j moves through the rows; the header names the branch.
  await page.focus(".git-panel .git-head");
  await press("j");
  assert(await page.evaluate(() => document.activeElement?.classList.contains("git-row") && !document.activeElement.classList.contains("git-head")), "j moved down a row");
  assert((await gitRows(".git-head .git-branch"))[0].startsWith("main"), "the branch in the header");
  await palette("git sync every repository");
  await waitFor(async () => (await gitItem()) === "Git: main ✓", "pushed", 10000);
});

const teamBare = join(gitDir, "team.git");
const team = join(vault, "Team");
await check("Git: a second repository in a folder of the vault, added from the panel's list", async () => {
  mkdirSync(teamBare);
  sh(teamBare, "init", "-q", "--bare", "-b", "main");
  mkdirSync(team);
  writeFileSync(join(team, "Plan.md"), "# Plan\n\nThe team's plan.\n");
  sh(team, "init", "-q", "-b", "main");
  for (const [k, v] of [["user.name", "E2E"], ["user.email", "e2e@example.org"], ["commit.gpgsign", "false"], ["core.hooksPath", "/dev/null"]]) sh(team, "config", k, v);
  sh(team, "add", "-A");
  sh(team, "commit", "-q", "-m", "team start");
  sh(team, "remote", "add", "origin", teamBare);
  sh(team, "push", "-q", "-u", "origin", "main");
  await palette("git add a repository");
  await page.waitForSelector(".picker-input");
  await waitFor(async () => (await pickerRows()).includes("Team"), "the folder with a .git offered", 6000);
  await type("Team");
  await waitFor(async () => (await pickerRows())[0] === "Team", "picked");
  await press("Enter");
  await waitFor(() => /\[\[plugins\.git\.repos\]\]\s*\nfolder = ""/.test(configToml()) && /folder = "Team"/.test(configToml()), "the list, with the root kept", 6000);
  await waitFor(async () => /^Git: 2 repos/.test((await gitItem()) ?? ""), "two repositories", 8000);
  await waitFor(async () => (await gitRows(".git-head .git-name")).length === 2, "a section each", 6000);
  const names = await gitRows(".git-head .git-name");
  assert(names[1] === "Team", `the sections: ${names}`);
  // The vault's repository leaves the team's folder alone.
  await page.waitForSelector(".git-repo[data-folder=''] .git-sub");
  const rootFiles = await page.$$eval(".git-repo[data-folder=''] .git-file", (els) => els.map((e) => e.title));
  assert(!rootFiles.some((f) => f.startsWith("Team")), `the root does not list Team: ${rootFiles}`);
});

await check("Git: commands act on the active note's repository; git:sync syncs them all", async () => {
  await openNote("Plan", "Plan");
  await waitFor(async () => (await editorText()).includes("The team's plan."), "the note's text loaded");
  assert(await cursorTo(/team's plan/), "the line");
  await press("Escape", "A");
  await type(" Agreed.");
  await press("Escape");
  await waitFor(() => readFileSync(join(team, "Plan.md"), "utf8").includes("Agreed."), "saved");
  put("RootToo.md", "# Root\n");
  await palette("git sync this repository");
  await waitFor(() => sh(teamBare, "show", "main:Plan.md").includes("Agreed."), "the team's repository pushed", 10000);
  assert(!sh(bare, "ls-tree", "-r", "--name-only", "main").includes("RootToo.md"), "the vault's repository left as it was");
  await palette("git sync every repository");
  await waitFor(() => sh(bare, "ls-tree", "-r", "--name-only", "main").includes("RootToo.md"), "the vault's repository pushed too", 10000);
  const tracked = sh(bare, "ls-tree", "-r", "--name-only", "main");
  assert(!tracked.split("\n").some((f) => f.startsWith("Team")), `Team is not in the vault's repository: ${tracked}`);
  await waitFor(async () => (await gitItem()) === "Git: 2 repos ✓", "both in step", 10000);
});

// Authorship (P9): a note's history, who wrote each line, and agents in commits.
await check("Git: a note's history, as .mailmap names people; a commit opens beside the note before it", async () => {
  writeFileSync(join(vault, ".mailmap"), "Jane Doe <jane@example.com> <jd@old.example>\nThe Bot <bot@example.com> <bot@old.example>\n");
  sh(elsewhere, "pull", "-q", "--rebase");
  writeFileSync(join(elsewhere, "GitNote.md"), readFileSync(join(elsewhere, "GitNote.md"), "utf8").replace("Agenda follows", "Agenda follows (Jane)"));
  sh(elsewhere, "commit", "-q", "--author", "jd <jd@old.example>", "-am", "Jane's agenda", "-m", "Co-authored-by: Bot <bot@old.example>");
  sh(elsewhere, "push", "-q");
  await openNote("GitNote", "GitNote");
  await palette("git sync every repository");
  await waitFor(async () => (await editorText()).includes("Agenda follows (Jane)"), "her change came in", 10000);
  await palette("git the note's history");
  await page.waitForSelector(".picker-input");
  await waitFor(async () => (await pickerRows())[0] === "Jane's agenda", "newest first", 6000);
  const detail = await page.$eval(".picker-row .picker-detail", (e) => e.textContent);
  assert(detail === "Jane Doe · with The Bot", `who, as .mailmap names them: ${detail}`);
  assert((await pickerRows()).includes("start"), "back to the first commit");
  await press("Enter");
  await page.waitForSelector(".merge-dialog .cm-mergeView");
  const sides = await page.$$eval(".merge-dialog .cm-content", (els) => els.map((e) => e.textContent));
  assert(!sides[0].includes("(Jane)") && sides[1].includes("Agenda follows (Jane)"), `before and after: ${sides}`);
  assert(await page.$$eval(".merge-dialog .cm-content", (els) => els.every((e) => e.getAttribute("contenteditable") === "false")), "only to look at");
  await clickButton("Back to the history");
  await page.waitForSelector(".picker-input");
  await press("Escape");
  await waitFor(async () => !(await page.$(".picker-input")), "closed");
});

await check("Git: who wrote each line, in a gutter; lines changed since the last commit are yours", async () => {
  const marks = () => page.$$eval(".pane.active .cm-git-blame .git-blame-mark", (els) => els.map((e) => ({ label: e.textContent, title: e.title })));
  await palette("git who wrote each line");
  await page.waitForSelector(".pane.active .cm-git-blame .git-blame-mark");
  const m = await marks();
  const jane = m.find((x) => x.title.startsWith("Jane Doe"));
  assert(jane && jane.label === "JD" && jane.title.includes("with The Bot") && jane.title.includes("Jane's agenda"), `her line: ${JSON.stringify(m.slice(0, 8))}`);
  assert(m.some((x) => x.title.startsWith("E2E,")), "the rest are E2E's");
  // An edited line is yours.
  assert(await cursorTo(/meeting is at noon/), "the line");
  await press("Escape", "A");
  await type(" Mine now.");
  await press("Escape");
  await waitFor(async () => (await marks()).some((x) => x.title.startsWith("E2E: not committed yet")), "the edited line is yours", 4000);
  // A click on her line shows what her commit changed.
  const handles = await page.$$(".pane.active .git-blame-mark");
  for (const h of handles) {
    if ((await h.evaluate((e) => e.title)).startsWith("Jane Doe")) {
      await h.click();
      break;
    }
  }
  await page.waitForSelector(".merge-dialog .cm-mergeView");
  assert((await page.$eval(".merge-dialog .prompt-title", (e) => e.textContent)).includes("Jane's agenda"), "her commit");
  await press("Escape");
  await waitFor(async () => !(await page.$(".merge-dialog")), "closed with Escape");
  await palette("git who wrote each line");
  await waitFor(async () => (await marks()).length === 0, "the gutter off again");
});

await check("Agents: a note an agent writes is listed, and named in the next commit", async () => {
  const mcp = mcpClient();
  try {
    await mcp.request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "claude-code", version: "e2e" } });
    const w = await mcp.tool("write_note", { path: "From an agent.md", content: "# From an agent\n" });
    assert(!w.error, w.text);
  } finally {
    mcp.close();
  }
  await palette("notes agents changed");
  await page.waitForSelector(".picker-input");
  await waitFor(async () => (await pickerRows()).includes("From an agent"), "listed", 6000);
  assert((await page.$$eval(".picker-row .picker-detail", (els) => els.map((e) => e.textContent))).includes("claude-code"), "with the agent");
  await press("Escape");
  await palette("git show the git panel");
  await waitFor(async () => (await gitRows(".git-repo[data-folder=''] .git-file-agent")).includes("claude-code"), "the panel says which agent", 8000);
  await page.click(".git-repo[data-folder=''] .git-message");
  await page.keyboard.type("With an agent");
  await chord(["Control"], "Enter");
  await waitFor(() => sh(vault, "log", "-1", "--format=%s").trim() === "With an agent", "committed", 8000);
  const body = sh(vault, "log", "-1", "--format=%B");
  assert(body.includes("claude-code changed:\n- From an agent.md") && body.includes("Co-authored-by: claude-code <claude-code@agents.invalid>"), body);
  assert(!sh(vault, "ls-files").includes("agents.json"), "the record is never committed");
  await palette("notes agents changed");
  await page.waitForSelector(".picker-input");
  await waitFor(async () => !(await pickerRows()).includes("From an agent"), "no longer listed");
  await press("Escape");
});

await check("Git panel on a phone: in the Panels drawer", async () => {
  await page.setViewport({ width: 390, height: 800, isMobile: true, hasTouch: true });
  await waitFor(async () => !!(await page.$(".app.phone")), "the phone layout");
  await palette("git show the git panel");
  await waitFor(async () => page.$eval(".git-panel", (p) => p.getBoundingClientRect().width > 200).catch(() => false), "the panel shown", 6000);
  assert(await page.$eval(".git-panel", (p) => p.closest(".sidebar")?.getBoundingClientRect().right <= window.innerWidth + 1), "inside the screen");
  assert((await gitRows(".git-head .git-name")).length === 2, "both repositories");
  await page.setViewport({ width: 1400, height: 900 });
  await waitFor(async () => !(await page.$(".app.phone")), "the desktop layout again");
});

// Comments (P10): after the Git checks, so you are E2E (the vault's repository says so).
const REPORT = "Comments/Telescope report.md";
const REPORT_TEXT =
  "# Telescope report\n\nPeriods ranged from 1.0–5.7 d, with false-alarm probabilities below 0.005.\n\nThe rest is ==already highlighted== here, with a footnote[^1].\n\nAna thinks this is fine[^c1].\n\n[^1]: An ordinary footnote.\n\n[^c1]: **Ana Nowak**, 2026-12-06 14:03: Is it, though?\n";
const selectText = (text) =>
  page.evaluate((t) => {
    const el = document.querySelector(".pane.active .cm-content");
    const v = (el.cmTile ?? el.cmView).view;
    const i = v.state.doc.toString().indexOf(t);
    if (i < 0) return false;
    v.dispatch({ selection: { anchor: i, head: i + t.length } });
    v.focus();
    return true;
  }, text);
const selection = () =>
  page.evaluate(() => {
    const el = document.querySelector(".pane.active .cm-content");
    const s = (el.cmTile ?? el.cmView).view.state.selection.main;
    return { from: s.from, to: s.to };
  });
const commentCards = () =>
  page.$$eval(".comments-panel .comment-card", (els) =>
    els.map((e) => ({
      id: e.dataset.comment,
      anchor: e.querySelector(".comment-anchor").textContent,
      authors: [...e.querySelectorAll(".comment-author")].map((a) => a.textContent),
      words: [...e.querySelectorAll(".comment-words")].map((a) => a.textContent),
      path: e.querySelector(".comment-path")?.textContent ?? null,
    })),
  );
const notices = () => page.$$eval(".notice", (n) => n.map((x) => x.textContent).join("|"));

await check("Comments: a comment on the selected words, drawn in its author's colour; footnotes folded away", async () => {
  put(REPORT, REPORT_TEXT);
  // The panes again, after the phone layout.
  await waitFor(async () => (await state()).panes.some((p) => !p.pinned), "the panes");
  await focusUnpinned();
  await openFresh("telescope report", "Telescope report");
  await page.waitForSelector(".pane.active .cm-comment-ref");
  assert((await page.$$eval(".pane.active .cm-comment-ref", (els) => els.map((e) => e.textContent))).join() === "AN", "Ana's marker, her initials");
  const fn = await page.$$eval(".pane.active .cm-footnote-ref", (els) => els.map((e) => [e.textContent, e.title]));
  assert(fn.length === 1 && fn[0][0] === "1" && fn[0][1] === "An ordinary footnote.", `an ordinary footnote, drawn: ${JSON.stringify(fn)}`);
  assert((await page.$eval(".pane.active .cm-comment-defs", (e) => e.textContent)).includes("A comment"), "her footnote folded");
  assert(!(await editorText()).includes("Is it, though?"), "its words are not in the text");
  assert(await selectText("1.0–5.7 d"), "the words selected");
  await palette("comments comment on the selection");
  await waitFor(() => page.evaluate(() => document.activeElement?.matches(".comment-box .comment-text-input")), "the comment box, focused");
  assert((await page.$eval(".comment-box .comment-quote", (e) => e.textContent)) === "1.0–5.7 d", "the box quotes them");
  await type("The table says 5.4 d at most.");
  await press("Enter");
  await waitFor(async () => {
    const t = await docText();
    return t.includes("Periods ranged from ==1.0–5.7 d==[^c2], with") && /\n\[\^c1\]: \*\*Ana Nowak\*\*, 2026-12-06 14:03: Is it, though\?\n\[\^c2\]: \*\*E2E\*\*, \d{4}-\d\d-\d\d \d\d:\d\d: The table says 5\.4 d at most\.\n$/.test(t);
  }, "the comment in the note, signed");
  await putCursor(0);
  await waitFor(async () => (await page.$$eval(".pane.active .cm-comment-anchor", (els) => els.map((e) => e.textContent))).includes("1.0–5.7 d"), "its words highlighted");
  const who = await page.$$eval(".pane.active .cm-comment-ref", (els) => els.map((e) => [e.textContent, e.style.getPropertyValue("--who")]));
  // Each in its author's colour: one of eight picked from the name (two names may share one).
  assert(who.length === 2 && who[0][0] === "E2" && who.every(([, c]) => /^var\(--person-[1-8]\)$/.test(c)), `markers in each author's colour: ${JSON.stringify(who)}`);
  await waitFor(async () => (await page.$eval(".pane.active .cm-comment-defs", (e) => e.textContent)).includes("2 comments"), "both footnotes folded together");
  await waitFor(() => disk(REPORT).includes("[^c2]: **E2E**"), "saved", 6000);
});

await check("Comments panel: the note's threads in order; r replies, e edits your own, x resolves, and the note is as it was", async () => {
  await palette("comments show the note's comments");
  await waitFor(async () => (await commentCards()).length === 2, "two threads");
  const cards = await commentCards();
  assert(cards[0].id === "c2" && cards[0].anchor === "“1.0–5.7 d”" && cards[1].id === "c1" && cards[1].anchor === "At line 7", JSON.stringify(cards));
  await waitFor(() => page.evaluate(() => document.activeElement?.dataset.comment === "c2"), "the first thread focused");
  await press("r");
  await waitFor(() => page.evaluate(() => document.activeElement?.matches(".comments-panel .comment-reply-box textarea")), "the reply box, focused");
  await type("Fixed in the table.");
  await press("Enter");
  await waitFor(async () => /: The table says 5\.4 d at most\.\n {4}- \*\*E2E\*\*, \d{4}-\d\d-\d\d \d\d:\d\d: Fixed in the table\.\n$/.test(await docText()), "the reply in the footnote");
  await waitFor(async () => (await commentCards())[0].words.join("|") === "The table says 5.4 d at most.|Fixed in the table.", "the card shows it");
  await waitFor(() => page.evaluate(() => document.activeElement?.dataset.comment === "c2"), "the card keeps focus");
  // Your own last remark, edited.
  await press("e");
  await waitFor(() => page.evaluate(() => document.activeElement?.matches(".comments-panel .comment-reply-box textarea")), "the edit box, focused");
  assert((await page.$eval(".comments-panel .comment-reply-box textarea", (a) => a.value)) === "Fixed in the table.", "your words to edit");
  await page.$eval(".comments-panel .comment-reply-box textarea", (a) => a.select());
  await type("Fixed; 5.7 d is right.");
  await press("Enter");
  await waitFor(async () => (await docText()).includes(": Fixed; 5.7 d is right.\n") && !(await docText()).includes("Fixed in the table."), "edited");
  // Ana's is not yours.
  await waitFor(() => page.evaluate(() => document.activeElement?.dataset.comment === "c2"), "back on the card");
  await press("j");
  await press("e");
  await waitFor(async () => (await notices()).includes("None of this thread's remarks is yours"), "hers stays hers");
  assert(!(await page.$(".comments-panel .comment-reply-box")), "no box");
  // Resolved: the reference, the footnote and the highlight go.
  await press("k");
  await press("x");
  await waitFor(async () => (await docText()) === REPORT_TEXT, "the note as it was");
  await waitFor(async () => (await commentCards()).map((c) => c.id).join() === "c1", "one thread left");
  await waitFor(() => disk(REPORT) === REPORT_TEXT, "saved as it was", 6000);
});

await check("Comments: next and previous go round the note; hovering a marker shows its thread", async () => {
  await focusUnpinned();
  await cursorTo(/^# Telescope/);
  await palette("comments go to the next comment");
  const at = (await docText()).indexOf("[^c1]");
  await waitFor(async () => (await selection()).from === at, "at Ana's reference");
  await palette("comments go to the previous comment");
  await waitFor(async () => (await selection()).from === at, "round to it again");
  await putCursor(0);
  const marker = await page.waitForSelector(".pane.active .cm-comment-ref");
  await marker.hover();
  const card = await waitFor(() => page.$eval(".cm-tooltip .comment-hover", (e) => e.textContent).catch(() => ""), "the thread on hover");
  assert(card.includes("Ana Nowak") && card.includes("Is it, though?") && card.includes("Reply") && card.includes("Resolve"), card);
  await page.mouse.move(5, 5);
});

await check("Comments from an agent: under its name, through MCP; resolving is left to people", async () => {
  const mcp = mcpClient();
  try {
    await mcp.request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "claude-code", version: "e2e" } });
    const r = await mcp.tool("add_comment", { path: REPORT, quote: "false-alarm probabilities", text: "Which test gave these?" });
    assert(!r.error, r.text);
    const no = await mcp.tool("resolve_comment", { path: REPORT, id: "c1" });
    assert(no.error && /resolve/i.test(no.text), `refused: ${no.text}`);
  } finally {
    mcp.close();
  }
  await waitFor(() => disk(REPORT).includes("[^c2]: **claude-code**, "), "on disk, signed by the agent");
  await waitFor(async () => (await docText()).includes("==false-alarm probabilities==[^c2]"), "in the open note", 6000);
  await waitFor(async () => (await commentCards()).map((c) => `${c.id}:${c.authors.join()}`).join("|") === "c2:claude-code|c1:Ana Nowak", "the panel lists it first, in the note's order");
});

await check("Comments in every note: newest first, found by words; Enter opens the note at the comment", async () => {
  await focusUnpinned();
  await openNote("beta", "Beta");
  await palette("comments every comment in the vault");
  await waitFor(async () => (await commentCards()).filter((c) => c.path === "Telescope report").map((c) => c.id).join() === "c2,c1", "the agent's first, then Ana's", 6000);
  await waitFor(() => page.evaluate(() => !!document.activeElement?.closest(".comments-panel")), "the panel focused");
  await press("/");
  await type("nowak");
  await waitFor(async () => (await commentCards()).map((c) => c.id).join() === "c1", "found by her name");
  await press("Enter");
  await waitFor(() => page.evaluate(() => document.activeElement?.dataset.comment === "c1"), "on her card");
  await press("Enter");
  await waitTab("Telescope report");
  await waitFor(async () => (await selection()).from === (await docText()).indexOf("[^c1]"), "at her comment");
  await palette("comments show the note's comments");
});

await check("Comments on an HTML note: in its source, as a mark and a section of comments", async () => {
  put("Comments/Reviewed page.html", "<!doctype html>\n<html>\n<body>\n<p>Some words here.</p>\n</body>\n</html>\n");
  await focusUnpinned();
  await openFresh("reviewed page", "Reviewed page.html", "Reviewed page");
  await page.waitForSelector(".pane.active .html-frame");
  await palette("comments comment on the selection");
  await waitFor(async () => (await notices()).includes("Comment on an HTML note in its source"), "says where");
  // Rendered, the note is in no editor: the panel lists it as saved, not the note shown before.
  await waitFor(() => page.$eval(".comments-panel .comments-count", (e) => e.textContent === "No comments in Reviewed page.html").catch(() => false), "the panel on this note");
  await palette("toggle source view");
  await waitFor(async () => (await editorText()).includes("<p>Some words here.</p>"), "source view");
  assert(await selectText("words"), "selected");
  await palette("comments comment on the selection");
  await waitFor(() => page.evaluate(() => document.activeElement?.matches(".comment-box .comment-text-input")), "the comment box, focused");
  await type("Which words?");
  await press("Enter");
  await waitFor(async () => {
    const t = await docText();
    return (
      t.includes('<p>Some <mark>words</mark><a class="comment-ref" href="#c1" id="c1-ref"><sup>c1</sup></a> here.</p>') &&
      /<section class="comments">\n<div class="comment" id="c1">\n<p><strong>E2E<\/strong>, \d{4}-\d\d-\d\d \d\d:\d\d: Which words\?<\/p>\n<\/div>\n<\/section>\n<\/body>/.test(t)
    );
  }, "the mark, and the thread before </body>");
  await waitFor(async () => (await commentCards()).map((c) => `${c.anchor}:${c.authors.join()}`).join() === "“words”:E2E", "in the panel");
  await palette("comments resolve the comment at the cursor");
  await waitFor(async () => (await docText()) === "<!doctype html>\n<html>\n<body>\n<p>Some words here.</p>\n</body>\n</html>\n", "resolved: as it was");
  await palette("toggle source view");
});

const CODE_NB = "Comments/Code review.ipynb";
const CODE_NB_TEXT = `${JSON.stringify(
  {
    cells: [
      { cell_type: "markdown", id: "m1", metadata: {}, source: ["# Code review"] },
      { cell_type: "code", execution_count: null, id: "k1", metadata: {}, outputs: [], source: ["import math\n", "x = 1\n", "print(x)"] },
    ],
    metadata: {},
    nbformat: 4,
    nbformat_minor: 5,
  },
  null,
  1,
)}\n`;
const PAIRED_CODE = "Comments/Paired code.md";
const PAIRED_CODE_TEXT = "---\njupyter: oxtest\n---\n\n# Paired code\n\n```python\ny = 2\n```\n\nSome text.\n";

await check("Comments on code: a notebook's code cell and a paired note's block keep theirs beside the code", async () => {
  put(CODE_NB, CODE_NB_TEXT);
  put(PAIRED_CODE, PAIRED_CODE_TEXT);
  await focusUnpinned();
  await openFresh("code review", "Code review.ipynb");
  await waitFor(async () => (await docText()).includes("x = 1"), "the notebook's text");
  assert(await selectText("x = 1"), "the code selected");
  await palette("comments comment on the selection");
  await waitFor(() => page.evaluate(() => document.activeElement?.matches(".comment-box .comment-text-input")), "the comment box, focused");
  assert((await page.$eval(".comment-box .prompt-title", (e) => e.textContent)) === "Comment on the code", "it says the comment is on code");
  await type("Why one?");
  await press("Enter");
  const meta = () => JSON.parse(disk(CODE_NB)).cells[1].metadata?.ox?.comments ?? [];
  await waitFor(() => meta().length === 1 && meta()[0].anchor === "x = 1" && meta()[0].line === 1 && meta()[0].comment.author === "E2E", "kept in the cell's metadata", 6000);
  assert(!(await docText()).includes("[^c"), "no footnote in the text");
  await waitFor(async () => (await page.$$eval(".pane.active .cm-code-comment-ref", (els) => els.map((e) => e.textContent))).join() === "E2", "your marker beside the code");
  await waitFor(async () => (await page.$$eval(".pane.active .cm-code-comment", (els) => els.map((e) => e.textContent))).join() === "x = 1", "the words marked");
  // The panel lists it; r replies there, x resolves, and the notebook is as it was.
  await palette("comments show the note's comments");
  await waitFor(async () => (await commentCards()).map((c) => `${c.id}:${c.anchor}`).join() === "c1:“x = 1”", "in the panel");
  await waitFor(() => page.evaluate(() => document.activeElement?.dataset.comment === "c1"), "its card focused");
  await press("r");
  await waitFor(() => page.evaluate(() => document.activeElement?.matches(".comments-panel .comment-reply-box textarea")), "the reply box");
  await type("Because.");
  await press("Enter");
  await waitFor(() => meta()[0]?.replies?.[0]?.text === "Because.", "the reply in the metadata", 6000);
  await waitFor(async () => (await commentCards())[0]?.words.join("|") === "Why one?|Because.", "the card shows it");
  await waitFor(() => page.evaluate(() => document.activeElement?.dataset.comment === "c1"), "back on the card");
  await press("x");
  await waitFor(() => disk(CODE_NB) === CODE_NB_TEXT, "resolved: the notebook as it was", 6000);
  await waitFor(async () => !(await page.$(".pane.active .cm-code-comment-ref")), "the marker gone");
  // A paired note's code block: the thread goes in its outputs notebook; the note is untouched.
  await focusUnpinned();
  await openFresh("paired code", "Paired code");
  await waitFor(async () => (await docText()).includes("y = 2"), "the note");
  assert(await selectText("y = 2"), "its code selected");
  await palette("comments comment on the selection");
  await waitFor(() => page.evaluate(() => document.activeElement?.matches(".comment-box .comment-text-input")), "the comment box");
  await type("Two?");
  await press("Enter");
  const side = () => (existsSync(join(vault, "Comments/_Paired code.ipynb")) ? JSON.parse(disk("Comments/_Paired code.ipynb")).cells.filter((c) => c.cell_type === "code")[0]?.metadata?.ox?.comments ?? [] : []);
  await waitFor(() => side()[0]?.anchor === "y = 2", "in the outputs notebook", 8000);
  assert(disk(PAIRED_CODE) === PAIRED_CODE_TEXT, "the note untouched");
  await waitFor(async () => (await page.$$eval(".pane.active .cm-code-comment-ref", (els) => els.length)) === 1, "its marker beside the block");
  // A comment on the note's text is a footnote, numbered after it.
  assert(await selectText("Some text"), "its text selected");
  await palette("comments comment on the selection");
  await waitFor(() => page.evaluate(() => document.activeElement?.matches(".comment-box .comment-text-input")), "the comment box again");
  await type("And this?");
  await press("Enter");
  await waitFor(async () => (await docText()).includes("==Some text==[^c2]"), "a footnote, c2");
  await waitFor(async () => (await commentCards()).map((c) => c.id).join() === "c1,c2", "both in the panel, in the note's order");
});

await check("Comments panel on a phone: in the Panels drawer", async () => {
  await page.setViewport({ width: 390, height: 800, isMobile: true, hasTouch: true });
  await waitFor(async () => !!(await page.$(".app.phone")), "the phone layout");
  await openNote("telescope report", "Telescope report");
  await palette("comments show the note's comments");
  await waitFor(async () => page.$eval(".comments-panel", (p) => p.getBoundingClientRect().width > 200).catch(() => false), "the panel shown", 6000);
  assert(await page.$eval(".comments-panel", (p) => p.closest(".sidebar")?.getBoundingClientRect().right <= window.innerWidth + 1), "inside the screen");
  assert((await commentCards()).length === 2, "both threads");
  await page.setViewport({ width: 1400, height: 900 });
  await waitFor(async () => !(await page.$(".app.phone")), "the desktop layout again");
});

const sentArgs = join(vault, "Send/sent-args.txt");
const SENT = "--to\nrevealjs\n-V\ntheme=white\n--title\nSend Me\n-o\nmade.txt\nSend Me.md\n";
/** Send the open note, picking `label` from the programs offered. */
async function sendTo(label) {
  await palette("send note to a program");
  await page.waitForSelector(".picker-input");
  await waitFor(async () => (await pickerRows()).includes(label), `${label} offered`);
  await type(label);
  await waitFor(async () => (await pickerRows())[0] === label, `${label} first`);
  await press("Enter");
}

await check("Send to: a new command line is shown first, then runs in the note's folder", async () => {
  // After the phone layout, as the Comments checks do.
  await waitFor(async () => (await state()).panes.some((p) => !p.pinned), "the panes");
  await focusUnpinned();
  let seen = "";
  await waitFor(async () => {
    await chord(["Control"], "o");
    await page.waitForSelector(".picker-input");
    await type("send me");
    const found = await waitFor(async () => (await pickerRows())[0] === "Send Me", "Send Me row", 1000).then(
      () => true,
      () => false,
    );
    if (!found) {
      seen = `rows ${JSON.stringify(await pickerRows())}, input ${JSON.stringify(await page.$eval(".picker-input", (i) => i.value).catch(() => null))}, focus ${await page.evaluate(() => `${document.activeElement?.tagName}.${document.activeElement?.className}`)}`;
      await press("Escape");
    }
    return found;
  }, "Send Me in the switcher", 8000).catch((e) => {
    throw new Error(`${e.message}: ${seen}`);
  });
  await press("Enter");
  await waitTab("Send Me");
  // The program the note names, then the linter and Quarto's render, offered for every note;
  // each with its command line.
  await palette("send note to a program");
  await page.waitForSelector(".picker-input");
  await waitFor(async () => JSON.stringify(await pickerRows()) === '["fake","Lint the note","Render with Quarto"]', "the three programs");
  const details = await page.$$eval(".picker-row .picker-detail", (ds) => ds.map((d) => d.textContent));
  assert(details[0].startsWith("sh -c") && details[1] === `${fakeLint} ':Send/Send Me.md'` && details[2] === `${fakeQuarto} render 'Send Me.md'`, JSON.stringify(details));
  await press("Enter");
  await page.waitForSelector(".sendto-approve");
  const shown = await page.$eval(".sendto-approve", (e) => e.textContent);
  assert(shown.includes("Send Send/Send Me.md to fake?") && shown.includes("sh -c") && shown.includes("--to revealjs -V theme=white --title 'Send Me' -o made.txt 'Send Me.md'") && shown.includes(join(realpathSync(vault), "Send")), shown);
  await waitFor(() => page.evaluate(() => !!document.activeElement?.matches(".sendto-approve .btn.primary")), "Run focused");
  await press("Enter");
  await waitFor(() => existsSync(sentArgs), "the program ran", 8000);
  assert(readFileSync(sentArgs, "utf8") === SENT, readFileSync(sentArgs, "utf8"));
  await waitFor(async () => (await notices()).includes("fake wrote Send/made.txt"), "the notice");
});

await check("Send to: an approved line runs straight away; changed options are asked about again", async () => {
  rmSync(sentArgs);
  await sendTo("fake");
  await waitFor(() => existsSync(sentArgs), "ran again", 8000);
  assert(!(await page.$(".sendto-approve")), "not asked again");
  rmSync(sentArgs);
  put("Send/Send Me.md", '---\nfake:\n  to: revealjs\n  V: {theme: black}\n  title: "${this.stem}"\n  o: made.txt\n---\n# Slides to send\n');
  await waitFor(async () => {
    await sendTo("fake");
    return !!(await page.waitForSelector(".sendto-approve", { timeout: 1500 }).catch(() => null));
  }, "asked about the new options", 8000);
  assert((await page.$eval(".sendto-approve", (e) => e.textContent)).includes("theme=black"), "the new line");
  await press("Escape");
  await waitFor(async () => !(await page.$(".sendto-approve")), "closed");
  assert(!existsSync(sentArgs) && !(await notices()).includes("Running fake"), "not run");
  await openNote("kept back", "Kept Back");
  await palette("send note to a program");
  await waitFor(async () => (await notices()).includes("Send/Kept Back.md has no options for a program in its frontmatter"), "says what to add");
});

await check("Send to: Quarto's render, picked for a note that names no program, runs as the Quarto plugin's", async () => {
  await openNote("send me", "Send Me");
  await sendTo("Render with Quarto");
  await page.waitForSelector(".sendto-approve");
  const shown = await page.$eval(".sendto-approve", (e) => e.textContent);
  assert(shown.includes("to quarto?") && shown.includes(`${fakeQuarto} render 'Send Me.md'`), shown);
  await press("Enter");
  await waitFor(async () => (await notices()).includes("Quarto wrote Send/Send Me.html"), "Quarto's notice");
  assert(readFileSync(join(vault, "Send/quarto-args.txt"), "utf8") === "render Send Me.md\n", "the arguments");
});

await check("Send to from an agent: asked in Ox, naming the agent, then run", async () => {
  const mcp = mcpClient();
  try {
    await mcp.request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "claude-code", version: "e2e" } });
    const sent = mcp.tool("send_to", { path: "Send Me" });
    await page.waitForSelector(".sendto-approve");
    const shown = await page.$eval(".sendto-approve", (e) => e.textContent);
    assert(shown.includes("claude-code wants to send Send/Send Me.md to fake") && shown.includes("theme=black"), shown);
    await page.click(".sendto-approve .btn.primary");
    const r = await sent;
    assert(!r.error && r.text.includes("it succeeded") && r.text.includes("It wrote Send/made.txt") && r.text.includes("Output:\nsent"), r.text);
    assert(readFileSync(sentArgs, "utf8") === SENT.replace("white", "black"), readFileSync(sentArgs, "utf8"));
    // Approved now: the agent runs it again without asking.
    rmSync(sentArgs);
    const again = await mcp.tool("send_to", { path: "Send Me", program: "fake" });
    assert(!again.error && existsSync(sentArgs) && !(await page.$(".sendto-approve")), again.text);
  } finally {
    mcp.close();
  }
});

await check("a .qmd file is a Markdown note: live preview, bare links, backlinks and renames", async () => {
  await openNote("talk.qmd", "Talk.qmd");
  await page.waitForSelector(".pane.active .katex");
  assert(!(await editorText()).includes("**bold**"), "bold markers hidden");
  await rightTab("Backlinks");
  await waitFor(() => page.$$eval(".backlinks-pane .pane-file-name", (fs) => fs.some((f) => f.textContent.includes("Quarto index"))), "Quarto index links to Talk.qmd");
  await rightTab("Outline");
  await openNote("quarto index", "Quarto index");
  await waitFor(() => page.$$eval(".pane.active .cm-ox-link", (ls) => ls.length === 2), "two links");
  assert(!(await page.$(".pane.active .cm-ox-unresolved")), "the bare [[Talk]] finds Talk.qmd");
  await openNote("talk.qmd", "Talk.qmd");
  await palette("rename note");
  await page.waitForSelector(".prompt .picker-input");
  const v = await page.$eval(".prompt .picker-input", (el) => [el.value, el.value.slice(el.selectionStart, el.selectionEnd)]);
  assert(v[0] === "Quarto/Talk.qmd" && v[1] === "Talk", `the name is selected without .qmd (${v})`);
  await type("Keynote");
  await press("Enter");
  await waitTab("Keynote.qmd");
  await waitFor(() => existsSync(join(vault, "Quarto/Keynote.qmd")), "renamed file");
  await waitFor(() => disk("Quarto/Quarto index.md") === "# Quarto index\n\nSlides: [[Keynote]] and [[Keynote.qmd|the qmd]].\n", "links rewritten, the bare one bare");
});

await check("Quarto's syntax in a .md note: callout divs, figures, cross-references, shortcodes, {mermaid}, includes", async () => {
  await openNote("syntax", "Syntax");
  await waitFor(() => page.$eval(".pane.active .cm-line.cm-ox-callout-tip.cm-ox-callout-title", (l) => l.textContent.includes("Read this")), "the callout div's title");
  await waitFor(() => page.$$eval(".pane.active .cm-line.cm-ox-callout-tip", (ls) => ls.some((l) => l.textContent.includes("Inside the tip."))), "its body inside the callout");
  // `::: {}` is a div with no attributes: a faint bar, like any other div's fence.
  await waitFor(() => page.$$eval(".pane.active .cm-ox-div-bar", (bs) => bs.map((b) => b.textContent).join("|") === "div"), "the ::: {} fence as a div bar");
  assert(!(await page.$$eval(".pane.active .cm-line", (ls) => ls.some((l) => l.textContent.includes("{}")))), "no raw ::: {} line");
  await waitFor(
    () => page.$$eval(".pane.active .cm-ox-crossref", (cs) => cs.map((c) => c.textContent).join("|") === "Figure 1|Figure 1|Syntax"),
    "cross-references as Figure 1 and the section's heading",
  );
  await waitFor(() => page.$eval(".pane.active .cm-ox-figcaption", (c) => c.textContent === "Figure 1: Growth by year"), "the figure's caption");
  assert(!(await editorText()).includes("{#fig-growth"), "attributes are not shown as text in a figure");
  await waitFor(() => page.$eval(".pane.active .cm-ox-kbd", (k) => k.textContent === "Ctrl-K"), "the kbd shortcode");
  await page.waitForSelector(".pane.active .cm-ox-render-mermaid svg", { timeout: 15000 });
  await waitFor(() => page.$$eval(".pane.active .cm-ox-embed", (es) => es.some((e) => e.textContent.includes("Included words."))), "the include, embedded");
  // A cross-reference completes from the note's labels.
  await editorFocused();
  await press("Escape", "G", "o");
  await type("See @fig-");
  await waitFor(async () => (await completions()).includes("fig-growth"), "fig-growth offered");
  await sleep(150); // completions ignore Enter for 75 ms after they appear
  await press("Enter", "Escape");
  await waitFor(() => /\nSee @fig-growth\n?$/.test(disk("Quarto/Syntax.md")), "the reference inserted", 5000);
});

await check("Quarto plugin: var and tabsets draw; render and project render run quarto through Send to", async () => {
  await openNote("post.qmd", "Post.qmd");
  await waitFor(() => page.$eval(".pane.active .ox-var", (v) => v.textContent === "Ox notes"), "the var shortcode, from _variables.yml");
  await waitFor(() => page.$$eval(".pane.active .ox-tabset-tab", (ts) => ts.map((t) => t.textContent).join("|") === "R|Python"), "a tab per heading");
  await waitFor(() => page.$eval(".pane.active .ox-tabset-body", (b) => b.textContent.includes("R words.")), "the first tab");
  await page.click(".pane.active .ox-tabset-tab:nth-child(2)");
  await waitFor(() => page.$eval(".pane.active .ox-tabset-body", (b) => b.textContent.includes("Python words.") && !b.textContent.includes("R words.")), "the second tab");
  await palette("render the note with quarto");
  await page.waitForSelector(".sendto-approve");
  const shown = await page.$eval(".sendto-approve", (e) => e.textContent);
  assert(shown.includes(`${fakeQuarto} render Post.qmd`) && shown.includes(join(realpathSync(vault), "Quarto/Site")), shown);
  await press("Enter");
  await waitFor(async () => (await notices()).includes("Quarto wrote Quarto/Site/Post.html"), "the notice names the file");
  assert(await page.$$eval(".notice button", (bs) => bs.some((b) => b.textContent === "Open")), "Open offered");
  assert(readFileSync(join(vault, "Quarto/Site/quarto-args.txt"), "utf8") === "render Post.qmd\n", "the arguments");
  await palette("render the note's quarto project");
  await page.waitForSelector(".sendto-approve");
  assert((await page.$eval(".sendto-approve", (e) => e.textContent)).includes("Quarto/Site/_quarto.yml"), "asked about the project");
  await press("Enter");
  await waitFor(async () => (await notices()).includes("Quarto wrote Quarto/Site/_site/index.html"), "the project's notice");
  assert(readFileSync(join(vault, "Quarto/Site/quarto-args.txt"), "utf8") === "render\n", "rendered in the project's folder");
});

await check("Quarto notebooks: a .qmd runs, its outputs in _Run.ipynb; eval: false stays unrun; a cell's output embeds by its label", async () => {
  await openNote("run.qmd", "Run.qmd");
  await waitFor(() => cursorTo(/^hello$/), "cursor in the first cell");
  await palette("notebook: run all cells");
  await waitFor(async () => (await notices()).includes("A cell with #| eval: false was not run"), "the unrun cell is reported", 8000);
  await waitFor(() => page.$$eval(".pane.active .nb-outputs", (o) => o.some((x) => x.textContent.includes("hello"))), "the output under the cell", 15000);
  const sidecar = () => JSON.parse(disk("Quarto/_Run.ipynb"));
  await waitFor(() => existsSync(join(vault, "Quarto/_Run.ipynb")) && sidecar().cells.some((c) => c.cell_type === "code" && (c.outputs?.[0]?.text ?? []).join("").includes("hello")), "the outputs in _Run.ipynb", 5000);
  assert(sidecar().metadata.ox.paired === "Run.qmd", "the sidecar is the note's");
  const never = sidecar().cells.find((c) => c.cell_type === "code" && c.source.join("").includes("never"));
  assert(never && never.outputs.length === 0, "the eval: false cell has no outputs");
  await openNote("embeds", "Embeds");
  await waitFor(() => page.$$eval(".pane.active .cm-ox-embed-outputs", (o) => o.length === 2 && o.every((x) => x.textContent.includes("hello"))), "both embeds show the cell's output", 8000);
  await waitFor(() => page.$$eval(".pane.active .cm-ox-embed-code", (c) => c.length === 1 && c[0].textContent === "hello"), "echo=true shows the code, without its options");
});

await check("a notebook exports with its outputs, and converts to a note with its outputs beside it, and back", async () => {
  await openNote("convert.ipynb", "Convert.ipynb");
  await palette("export note as html");
  await waitFor(() => existsSync(join(exportDir, "Convert.html")), "HTML written", 8000);
  const html = readFileSync(join(exportDir, "Convert.html"), "utf8");
  assert(html.includes('<img class="nb-image" src="data:image/png;base64,') && html.includes("shown output"), "outputs in the HTML");
  assert(!html.includes("hidden_code") && !html.includes("#| label"), "echo: false and the options lines left out");
  assert(html.includes("main-svg") && !html.includes("data-draw="), "the Plotly chart drawn as in the notebook");
  await palette("export note as github");
  await waitFor(() => existsSync(join(exportDir, "Convert.md")), "Markdown written", 8000);
  const md = readFileSync(join(exportDir, "Convert.md"), "utf8");
  assert(md.includes("![](Convert_files/output-1.png)") && existsSync(join(exportDir, "Convert_files/output-1.png")), `the image beside the export: ${md}`);
  assert(md.includes("```\nshown output\n```") && !md.includes("hidden_code"), md);
  // To a note…
  await palette("make the notebook a note, its outputs beside it");
  await page.waitForSelector(".prompt");
  await press("y");
  await waitFor(() => existsSync(join(vault, "Quarto/Convert.md")) && existsSync(join(vault, "Quarto/_Convert.ipynb")) && !existsSync(join(vault, "Quarto/Convert.ipynb")), "Convert.md, and _Convert.ipynb beside it", 8000);
  assert(disk("Quarto/Convert.md").startsWith("---\njupyter: oxtest\n---\n"), disk("Quarto/Convert.md"));
  await waitTab("Convert");
  await waitFor(() => page.$$eval(".pane.active .nb-outputs", (o) => o.some((x) => x.textContent.includes("shown output"))), "the note shows the outputs", 8000);
  // …and back.
  await palette("make the note a notebook of its own");
  await page.waitForSelector(".prompt");
  await press("y");
  await waitFor(() => existsSync(join(vault, "Quarto/Convert.ipynb")) && !existsSync(join(vault, "Quarto/Convert.md")) && !existsSync(join(vault, "Quarto/_Convert.ipynb")), "Convert.ipynb again", 8000);
  const nb = JSON.parse(disk("Quarto/Convert.ipynb"));
  assert(!nb.metadata.ox && nb.cells.some((c) => c.outputs?.some((o) => o.data?.["image/png"])), "a notebook of its own, its outputs kept");
  await waitTab("Convert.ipynb");
});

const lintMarkText = () => page.$$eval(".pane.active .ox-lint-mark", (ms) => ms.map((m) => m.textContent).join(""));
/** The lines with a problem (tinted: a tag drawn as a chip is not underlined). */
const lintLines = () => page.$$eval(".pane.active .cm-line.ox-lint-line", (ls) => ls.map((l) => l.textContent).join("|"));
const lintStatus = () => page.$eval('.status-item[data-status="lint"]', (e) => e.textContent).catch(() => "");
const ROUGH = "Lint/Rough draft.md";

await check("Lint: a note linted once asked, its problems marked, counted, stepped to and kept with their lines", async () => {
  await openNote("rough draft", "Rough draft");
  await editorFocused();
  await palette("lint the note");
  await page.waitForSelector(".sendto-approve");
  const shown = await page.$eval(".sendto-approve", (e) => e.textContent);
  assert(shown.includes(`Run the linter on ${ROUGH}?`) && shown.includes("once for every note") && shown.includes(`${fakeLint} ':${ROUGH}'`) && shown.includes(realpathSync(vault)), shown);
  await waitFor(() => page.evaluate(() => !!document.activeElement?.matches(".sendto-approve .btn.primary")), "Run focused");
  await press("Enter");
  await waitFor(async () => (await notices()).includes(`1 lint problem in ${ROUGH}`), "the notice");
  assert((await notices()).includes("no linter config"), "it points to a starting config");
  await waitFor(async () => (await lintLines()).includes("no-space heading") && (await lintMarkText()).includes("heading"), "the problem marked on its line");
  await waitFor(async () => (await lintStatus()) === "1 lint", "counted in the status bar");
  await editorFocused();
  await press("Escape", "g", "g");
  await palette("lint: next problem");
  await waitFor(async () => (await cursorLine()) === "#no-space heading", "the cursor on the problem");
  await waitFor(async () => (await notices()).includes("1/1 MD018/no-missing-space-atx: No space after hash"), "what it is");
  // A line typed above: the mark stays with its line.
  await editorFocused();
  await press("Escape", "g", "g", "O");
  await type("Added above.");
  await press("Escape");
  await waitFor(() => disk(ROUGH).startsWith("Added above.\n"), "saved", 5000);
  assert((await lintLines()).includes("no-space heading") && !(await lintLines()).includes("Added"), "the mark moved with its line");
});

await check("Lint: a fix asked about, one undo away, then linted again; from Send to; cleared", async () => {
  await editorFocused();
  await palette("lint: fix the note");
  await page.waitForSelector(".sendto-approve");
  const shown = await page.$eval(".sendto-approve", (e) => e.textContent);
  assert(shown.includes(`Fix ${ROUGH} with the linter?`) && shown.includes("one undo") && shown.includes(`${fakeLint} --fix ':${ROUGH}'`), shown);
  await waitFor(() => page.evaluate(() => !!document.activeElement?.matches(".sendto-approve .btn.primary")), "Run focused");
  await press("Enter");
  await waitFor(() => disk(ROUGH).includes("\n# no-space heading\n"), "fixed on disk", 5000);
  await waitFor(async () => (await docText()).includes("\n# no-space heading\n"), "and in the editor");
  await waitFor(async () => (await notices()).includes(`Fixed: no lint problems left in ${ROUGH}`), "linted again");
  await waitFor(async () => !(await lintLines()) && !(await lintStatus()), "no marks, none counted");
  // One undo takes the fix back.
  await editorFocused();
  await press("Escape", "u");
  await waitFor(async () => (await docText()).includes("\n#no-space heading\n"), "undone in the editor");
  await waitFor(() => disk(ROUGH).includes("\n#no-space heading\n"), "and on disk", 5000);
  // Picked in Send to: linted, and not asked again (approved for every note).
  await sendTo("Lint the note");
  await waitFor(async () => (await lintLines()).includes("no-space heading"), "marked again, from Send to");
  assert(!(await page.$(".sendto-approve")), "not asked again");
  await palette("lint: clear the note's problems");
  await waitFor(async () => !(await lintLines()) && !(await lintStatus()), "cleared");
});

await check("Lint: on save when asked; a starting config written once; a folder's report in a terminal, its lines links", async () => {
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="plugin:lint"]');
  // Clicked in the page: notices can be stacked over the switch on screen.
  await (await settingRow("Lint on save")).$eval(".switch", (s) => s.click());
  await waitFor(() => /\[plugins\.lint\][^[]*on_save = true/.test(configToml()), "on_save written");
  await press("Escape");
  await editorFocused();
  await press("Escape", "G", "o");
  await type("#another-one");
  // The first Escape may only close the tag completions.
  await press("Escape", "Escape");
  await waitFor(async () => (await lintLines()).includes("another-one") && (await lintStatus()) === "2 lint", "linted on save", 8000);
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="plugin:lint"]');
  await (await settingRow("Lint on save")).$eval(".setting-reset", (b) => b.click());
  await waitFor(() => !configToml().includes("on_save"), "reset");
  await press("Escape");
  // A starting config, once.
  await palette("lint: write a starting config");
  await waitFor(async () => (await notices()).includes("Wrote .markdownlint.jsonc"), "written");
  assert(disk(".markdownlint.jsonc").includes('"MD018": false'), "with the rules that clash with notes off");
  await palette("lint: write a starting config");
  await waitFor(async () => (await notices()).includes("has a linter config already"), "not written over");
  // The note's folder in a terminal; a line of the report opens the note there.
  const before = (await state()).panes.length;
  await palette("lint a folder or the vault in a terminal");
  await page.waitForSelector(".picker-input");
  await waitFor(async () => JSON.stringify(await pickerRows()) === '["The note\'s folder, Lint","The whole vault"]', "which notes");
  await press("Enter");
  await waitFor(async () => (await state()).panes.length === before + 1, "a terminal beside the note");
  await waitTab("Lint");
  await waitFor(async () => (await termText()).includes(`${ROUGH}:4:1 error MD018`), "the report", 8000);
  assert(!(await page.$(".sendto-approve")), "approved already, for every note");
  const at = await page.evaluate((want) => {
    const row = [...document.querySelectorAll(".pane.active .ox-terminal .xterm-rows > div")].find((r) => r.textContent.replace(/\u00a0/g, " ").startsWith(want));
    const text = row && document.createTreeWalker(row, NodeFilter.SHOW_TEXT).nextNode();
    if (!text) return null;
    // The sixth character of the path.
    const r = document.createRange();
    r.setStart(text, 5);
    r.setEnd(text, 6);
    const b = r.getBoundingClientRect();
    return { x: b.left + b.width / 2, y: b.top + b.height / 2 };
  }, `${ROUGH}:4:1`);
  assert(at, "the report's line on screen");
  await waitFor(
    async () => {
      await page.mouse.move(at.x - 2, at.y);
      await page.mouse.move(at.x, at.y);
      await page.mouse.click(at.x, at.y);
      return (await activeTab()) === "Rough draft";
    },
    "the link opened the note",
    5000,
  );
  await waitFor(async () => (await cursorLine()) === "#no-space heading", "at the line");
  assert((await state()).panes.length === before + 1, "the terminal stays");
});

// ---------------------------------------------------------------------------------------------
// P15, step 4: links by ID, typed links, schemas one folder down

await check("a link by ID shows its note's title, opens it, and completion writes [[ID|name]]", async () => {
  // The check before leaves a terminal focused, which would take Ctrl+O.
  await page.evaluate(() => document.activeElement?.blur?.());
  await openNote("run one", "Run one");
  const link = await waitFor(
    () => page.$eval(".pane.active .cm-ox-id-link", (e) => [e.textContent, e.title]).catch(() => null),
    "the link by ID drawn",
  );
  assert(link[0] === "Sample B7 of the trial" && link[1] === "SMP-01JD7", `shown as ${link}`);
  assert((await editorText()).includes("the parent"), "a link with its own text keeps it");
  await page.click(".pane.active .cm-ox-id-link");
  await waitTab("Sample B7");
  await openNote("run one", "Run one");
  await editorFocused();
  await press("Escape", "G", "o");
  await type("Also [[smp-01jd6");
  await page.waitForSelector(".cm-tooltip-autocomplete");
  await sleep(150); // completions ignore Enter for 75 ms after they appear
  await press("Enter", "Escape");
  await waitFor(() => disk("Assays/Run one.md").includes("Also [[SMP-01JD6|Sample B6]]"), "linked by ID, with the name", 5000);
  // The switcher finds a note by its ID.
  await chord(["Control"], "o");
  await type("smp-01jd7");
  await waitFor(async () => (await pickerRows())[0] === "SMP-01JD7", "the ID first");
  await press("Enter");
  await waitTab("Sample B7");
});

await check("backlinks are grouped by the links' types, and the graph keeps to the types asked for", async () => {
  await openNote("sample b7", "Sample B7");
  await rightTab("Backlinks");
  await waitFor(
    async () => JSON.stringify(await page.$$eval(".backlinks-pane .backlinks-type", (els) => els.map((e) => e.textContent))) === '["In the text · 1","subjects · 1"]',
    "a group for the text and one for subjects",
  );
  await rightTab("Graph");
  const nodes = () => page.$$eval(".graph-node text", (els) => els.map((e) => e.textContent).sort().join(","));
  await waitFor(async () => (await nodes()).includes("Sample B6"), "derived_from in the whole graph");
  await page.click(".graph-types");
  await type("subjects");
  await press("Enter");
  await waitFor(async () => (await nodes()) === "Run one,Sample B7", "only the run, by subjects");
  await page.$eval(".graph-types", (e) => e.select());
  await press("Backspace", "Enter");
  await waitFor(async () => (await nodes()).includes("Sample B6"), "every type again");
  await rightTab("Outline");
});

await check("a link in the frontmatter is a backlink, and a rename rewrites it", async () => {
  await openNote("linked from front", "Linked from front");
  await rightTab("Backlinks");
  await waitFor(async () => (await page.$$eval(".backlinks-pane .backlinks-type", (els) => els.map((e) => e.textContent))).includes("related · 1"), "typed by its key");
  await rightTab("Outline");
  await palette("rename note");
  await page.waitForSelector(".prompt .picker-input");
  await type("Linked from the front");
  await press("Enter");
  await waitTab("Linked from the front");
  await waitFor(() => disk("Samples/Sample B6.md").includes('related: "[[Linked from the front]]"'), "the frontmatter link rewritten");
});

await check("schemas one folder down are a kind's versions", async () => {
  await openNote("lot nine", "Lot nine");
  await waitFor(async () => (await lintMarks("error")).length > 0, "lot@2 wants a site");
  await openNote("lot eight", "Lot eight");
  await waitFor(async () => (await lintMarks("warning")).some((t) => t.includes("#nonsense/lot")), "checked");
  assert((await lintMarks("error")).length === 0, `lot@1 is found and satisfied: ${await lintMarks("error")}`);
});

// ---------------------------------------------------------------------------------------------
// The Logbook (P15), made with `ox logbook` while Ox runs (the command line goes through
// it): an invented VHH, and a sealed note about it that links to it by ID and to a protocol by
// name.

const oxEnv = { ...process.env, XDG_CONFIG_HOME: join(xdgDir, "config"), XDG_STATE_HOME: join(xdgDir, "state") };
const oxRun = (...args) => {
  try {
    return execFileSync(OX, ["logbook", "-v", vault, ...args], { encoding: "utf8", env: oxEnv, stdio: ["ignore", "pipe", "pipe"] });
  } catch (e) {
    throw new Error(`ox logbook ${args.join(" ")}: exit ${e.status}\n${e.stdout}${e.stderr}`);
  }
};
const oxLogbook = (...args) => JSON.parse(oxRun("--json", ...args));
const SEQ = "QVQLQESGGGLVQAGGSLRLSCAAS";
const PROTOCOL = "Bench/protocols/Plate reader protocol.md";
let clone = "";
let entry = "";
let entryPath = "";

await check("Logbook: a sealed entry opens read-only, with a banner saying why", async () => {
  put(PROTOCOL, "# Method\n\nStep one.\n");
  oxLogbook("init", "Bench", "--pack", "biologics");
  clone = oxLogbook("new", "vhh", "--label", "clone K", "--user", "Ana Tester", "--set", `identity.chains=[{role: VHH, aa: ${SEQ}}]`).id;
  const e = oxLogbook("new", "note", "--user", "Ana Tester", "--set", `subjects=[{ref: ${clone}, role: subject}]`, "--body", `Read [[${clone}]] on the plate reader, as in [[Plate reader protocol]].\n`);
  assert(e.problems.length === 0, JSON.stringify(e.problems));
  [entry, entryPath] = [e.id, e.path];
  oxLogbook("seal", entry);
  assert(disk(entryPath).includes("\nstatus: sealed\n"), "sealed on disk");
  await openNote(entry, entry);
  const banner = await waitFor(() => page.$eval(".pane.active .banner.sealed", (b) => b.textContent).catch(() => null), "the sealed banner");
  assert(banner.includes(`Sealed: ${entry} never changes`) && banner.includes("supersedes it"), banner);
  const before = disk(entryPath);
  await editorFocused();
  await press("Escape");
  await type("ggddGotyped");
  await press("Escape");
  await sleep(300);
  assert((await docText()) === before, `the editor took no edit: ${await docText()}`);
  assert(disk(entryPath) === before, "nor did the file");
});

await check("Logbook: an entity's identity is locked in the editor, and the rest of it is not", async () => {
  await openNote(clone, clone);
  const locked = await waitFor(async () => {
    const ls = await page.$$eval(".pane.active .cm-ox-locked", (els) => els.map((l) => l.textContent));
    return ls.length > 0 && ls;
  }, "locked lines");
  assert(locked.some((l) => l.includes(SEQ)) && locked.some((l) => l.startsWith("id:")), locked.join(" | "));
  assert(!locked.some((l) => l.startsWith("label:")), `the label is free: ${locked.join(" | ")}`);
  await page.hover(".pane.active .cm-ox-locked");
  await waitFor(() => page.$eval(".pane.active .cm-ox-locked[title]", (l) => l.title === "Frozen: derive a new entity").catch(() => false), "the hint");
  const path = `Bench/vhh/${clone}.md`;
  const before = disk(path);
  const n = before.split("\n").findIndex((l) => l.includes(SEQ)) + 1;
  await editorFocused();
  await press("Escape");
  await type(`${n}Gx`);
  await sleep(200);
  assert((await docText()) === before, "the sequence is as it was");
  await type("Go");
  await type("Kept at 4 C.");
  await press("Escape");
  await waitFor(() => disk(path).startsWith(before) && disk(path).slice(before.length).trim() === "Kept at 4 C.", "the body saved, the frontmatter as it was");
});

await check("Logbook: a rename a sealed entry's link would break is refused, with the alias offered; a link by ID never breaks", async () => {
  await clearNotices();
  await openNote("plate reader protocol", "Plate reader protocol");
  await palette("rename note");
  await page.waitForSelector(".prompt .picker-input");
  await type("Plate reader method");
  await press("Enter");
  const text = await waitFor(async () => (await noticeTexts()).find((t) => t.includes("can't be renamed")), "the refusal");
  assert(text.includes(`linked to in a sealed entry, ${entry}`) && text.includes("add the name to its aliases"), text);
  assert(existsSync(join(vault, PROTOCOL)), "not renamed");
  await page.$$eval(".notice button", (bs) => bs.find((b) => b.textContent === 'Add "Plate reader method" as an alias').click());
  // An ordinary note in the logbook's folder: Ox's own writer, in Obsidian's style.
  await waitFor(() => disk(PROTOCOL) === "---\naliases:\n  - Plate reader method\n---\n# Method\n\nStep one.\n", "the alias written");
  // An entity, which the sealed entry links to by its ID: renamed freely, and the entry, which
  // never changes, finds it all the same.
  await clearNotices();
  await openNote(clone, clone);
  const sealedText = disk(entryPath);
  await palette("rename note");
  await page.waitForSelector(".prompt .picker-input");
  await type("clone K final");
  await press("Enter");
  await waitTab("clone K final");
  await waitFor(() => existsSync(join(vault, "Bench/vhh/clone K final.md")), "renamed");
  assert(!(await noticeTexts()).some((t) => t.includes("can't be renamed")), "not refused");
  assert(disk(entryPath) === sealedText, "the sealed entry is as it was");
  assert(oxLogbook("log", clone).some((i) => i.entry.id === entry), "and the entity's log still has it");
  await clearNotices();
});

await check("Logbook: a note a sealed entry links to, and the entry itself, stay out of the trash", async () => {
  await openNote("plate reader protocol", "Plate reader protocol");
  await palette("move note to trash");
  const t = await waitFor(async () => (await noticeTexts()).find((x) => x.includes("can't be moved to the trash")), "refused");
  assert(t.includes(`a sealed entry, ${entry}`) && t.includes("Move it to another folder instead") && !t.includes("as an alias"), t);
  assert(existsSync(join(vault, PROTOCOL)), "still there");
  await clearNotices();
  await openNote(entry, entry);
  await palette("move note to trash");
  const s = await waitFor(async () => (await noticeTexts()).find((x) => x.includes(`${entry} can't be moved to the trash`)), "the entry stays");
  assert(s.includes("LB409") && !s.startsWith("Move note to trash:"), s);
  assert(existsSync(join(vault, entryPath)), "the entry is where it was");
  await clearNotices();
});

/** Wait until `get()` gives `want`; on a timeout, say what it gave last. */
const waitText = async (get, want, what, timeout) => {
  let seen;
  await waitFor(async () => (seen = await get().catch((e) => `(${e.message.split("\n")[0]})`)) === want, what, timeout).catch((e) => {
    throw new Error(`${e.message}; it was ${JSON.stringify(seen)}`);
  });
};
/** The record bar of the active pane, as text ("" without one). */
const barText = () => page.$eval(".pane.active .lb-bar", (b) => b.textContent).catch(() => "");
const recordPath = (id) => join("Bench", readdirSync(join(vault, "Bench"), { recursive: true }).find((p) => p.endsWith(`${id}.md`)));
/** The bar of the record `id`, once the editor shows it (the tab's title changes first). */
const barOf = (id) => waitFor(async () => (await barText()).includes(id) && barText(), `the bar of ${id}`);
/** Open a note written a moment ago, once Ox has seen it. */
const openNew = (q, title) =>
  waitFor(
    async () => {
      await chord(["Control"], "o");
      await type(q);
      if (!(await waitFor(async () => (await pickerRows())[0] === title, `${title} row`, 1000).catch(() => false))) {
        await press("Escape");
        return false;
      }
      await press("Enter");
      await waitTab(title);
      return true;
    },
    `${title} opened`,
    8000,
  );

await check("Logbook: a record has a bar saying what it is, and the Log panel lists an entity's entries", async () => {
  await clearNotices();
  await openNote("clone K final", "clone K final");
  const bar = await barOf(clone);
  assert(bar.includes("VHH") && bar.includes("clone K") && bar.includes(clone) && bar.includes("Bench"), bar);
  await palette("Logbook: show the log");
  await waitFor(() => page.$(`.lb-panel .lb-log-item[data-id="${entry}"]`), "the sealed entry in the clone's log");
  // A link by ID to a record shows the record's label.
  await openNote(entry, entry);
  await waitFor(() => page.$eval(".pane.active .cm-ox-id-link", (e) => e.textContent === "clone K").catch(() => false), "the clone's link, by its label");
  // A note that is no record has no bar.
  await openNote("plate reader protocol", "Plate reader protocol");
  await waitFor(async () => !(await page.$(".pane.active .lb-bar")), "no bar");
});

await check("Logbook: an entry made, sealed and corrected from the palette", async () => {
  await openNote("clone K final", "clone K final");
  await barOf(clone);
  await palette("Logbook: new entry");
  await waitFor(async () => (await pickerRows()).some((r) => r.startsWith("Note")), "the kinds of entry about a VHH");
  await type("note");
  await waitFor(async () => (await pickerRows())[0]?.startsWith("Note"), "Note first");
  await press("Enter");
  // The logbook has a note entry already: offered as a start, and turned down.
  await waitFor(async () => (await page.$eval(".prompt", (p) => p.textContent).catch(() => "")).includes(`Start from ${entry}`), "offered the last note");
  await press("n");
  await waitFor(() => page.$eval(".prompt .prompt-title", (t) => t.textContent.includes("a title")).catch(() => false), "asked for a title");
  await type("Checked by eye");
  await press("Enter");
  const id = await waitFor(async () => {
    const b = await barText();
    return b.includes("Checked by eye") && b.includes("Draft") && page.$eval(".pane.active .lb-bar-id", (e) => e.textContent);
  }, "the new draft, open");
  const path = recordPath(id);
  assert(disk(path).includes(`{ref: ${clone}}`), `about the clone: ${disk(path)}`);
  // The n that turned the offer down answered it, and was not typed into the title.
  assert(disk(path).includes("\nlabel: Checked by eye\n"), `the title as typed: ${disk(path)}`);
  await palette("Logbook: seal this entry");
  await waitFor(() => page.$eval(".prompt", (p) => p.textContent.includes("never changes again")).catch(() => false), "asked first");
  await press("Enter");
  await waitFor(() => page.$eval(".pane.active .lb-bar-status", (e) => e.textContent === "Sealed").catch(() => false), "sealed, in the bar");
  assert(disk(path).includes("\nstatus: sealed\n"), "and on disk");
  await page.waitForSelector(".pane.active .banner.sealed");
  // A correction: a new draft that supersedes it. Once that is sealed, the old one says so.
  await palette("Logbook: correct this sealed entry");
  await waitFor(() => page.$eval(".prompt .prompt-title", (t) => t.textContent.includes("need correcting")).catch(() => false), "asked why");
  await type("Read the wrong well");
  await press("Enter");
  const fix = await waitFor(async () => (await barText()).includes(`corrects ${id}`) && page.$eval(".pane.active .lb-bar-id", (e) => e.textContent), "the correction, open");
  assert(disk(recordPath(fix)).includes("reason: Read the wrong well"), disk(recordPath(fix)));
  oxLogbook("seal", fix);
  await openNote(id, id);
  await barOf(id);
  await waitText(() => page.$eval(".pane.active .lb-bar-status", (e) => e.textContent), `Superseded by ${fix}`, "the old one, superseded", 8000);
  await clearNotices();
});

await check("Logbook: the log of an ordinary note, logbook blocks, and a link to a blob", async () => {
  put("Projects/Orchid.md", "# Orchid\n");
  put("Meetings/Orchid kickoff.md", '---\nproject: "[[Orchid]]"\ndate: 2026-12-01\n---\n# Kickoff\n');
  // A draft with a CSV file attached, and a note that shows logs and links to the file.
  const d = oxLogbook("new", "note", "--user", "Ana Tester", "--set", `subjects=[{ref: ${clone}}]`);
  writeFileSync(join(xdgDir, "wells.csv"), "well,signal\nA1,0.82\nB2,0.41\n");
  const blob = oxLogbook("attach", d.id, join(xdgDir, "wells.csv")).blob;
  put("Logbook dashboard.md", `# Dashboard\n\n\`\`\`logbook\nid: ${clone}\ndrafts: yes\n\`\`\`\n\n\`\`\`logbook\nid: [[Orchid]]\n\`\`\`\n\nThe plate: [wells](${blob})\n`);
  await openNew("orchid", "Orchid");
  await palette("Logbook: show the log");
  await waitFor(async () => {
    const items = await page.$$eval(".lb-panel .lb-log-item", (is) => is.map((i) => i.textContent));
    return items.length === 1 && items[0].includes("Orchid kickoff") && items[0].includes("project") && items[0].includes("2026-12-01");
  }, "the meeting in the project's log");
  await openNew("logbook dashboard", "Logbook dashboard");
  const blocks = await waitFor(async () => {
    const t = await page.$$eval(".pane.active .ox-logbook-block", (bs) => bs.map((b) => b.textContent));
    return t.length === 2 && t[0].includes(d.id) && t[1].includes("Orchid kickoff") && t;
  }, "both blocks drawn");
  assert(blocks[0].includes(entry) && blocks[0].includes("draft"), blocks[0]);
  await (await page.$(".pane.active .cm-ox-external")).click();
  const shown = await waitFor(() => page.$eval(".lb-blob", (b) => b.textContent).catch(() => null), "the blob");
  assert(shown.includes("wells.csv") && shown.includes(blob), shown);
  const cells = await page.$$eval(".lb-blob td", (td) => td.map((c) => c.textContent));
  assert(cells.join(",") === "A1,0.82,B2,0.41", cells.join(","));
  await press("Escape");
  await waitFor(async () => !(await page.$(".lb-blob")), "closed");
});

await check("Logbook: switched off, no bar, panel, blocks or commands; a sealed entry stays sealed", async () => {
  const flip = async () => {
    await chord(["Control"], ",");
    await page.waitForSelector(".settings");
    await page.click('.settings-nav-item[data-section="plugins"]');
    await page.$eval('.plugin-row[data-plugin="logbook"] .switch', (s) => s.click());
  };
  await flip();
  await waitFor(() => /\[plugins\.logbook\][^[]*enabled = false/.test(configToml()), "enabled = false written");
  await press("Escape");
  await waitFor(async () => !(await page.$(".pane.active .ox-logbook-block")), "the blocks gone");
  assert((await editorText()).includes("drafts: yes"), "their source shows");
  const tabs = await page.$$eval(".sidebar.right .side-tabs button", (bs) => bs.map((b) => b.textContent));
  assert(!tabs.includes("Log"), `no Log panel: ${tabs}`);
  await openNote(entry, entry);
  await waitFor(async () => (await page.$eval(".pane.active .banner.sealed", (b) => b.textContent).catch(() => "")).includes(entry), "the entry, sealed");
  assert(!(await page.$(".pane.active .lb-bar")), "no bar");
  await chord(["Control"], "p");
  await page.waitForSelector(".picker-input");
  await type("Logbook: seal");
  await sleep(200);
  assert(!(await pickerRows()).some((r) => r.startsWith("Logbook:")), `no Logbook commands: ${await pickerRows()}`);
  await press("Escape");
  await flip();
  await waitFor(() => /\[plugins\.logbook\][^[]*enabled = true/.test(configToml()), "enabled = true written");
  await press("Escape");
  await waitFor(async () => (await barText()).includes(entry), "the bar back");
});

await check("Logbook: the matrix, in its view and in a block, kept current; a cell opens its entry", async () => {
  const bli = (value, date) => {
    const e = oxLogbook("new", "binding_bli", "--user", "Ana Tester", "--date", date, "--set", `subjects=[{ref: ${clone}, role: sample}]`, "--set", `results=[{subject: ${clone}, measure: KD, value: ${value}, unit: nM}]`).id;
    oxLogbook("seal", e);
    return e;
  };
  bli(4.2, "2026-12-02T09:00:00Z");
  await palette("Logbook: open the matrix");
  const rowOf = (sel) => page.$$eval(`${sel} .lb-matrix tbody tr`, (rs) => rs.map((r) => r.textContent).find((t) => t.includes("clone K"))).catch(() => undefined);
  const row = await waitFor(() => rowOf(".pane.active .lb-matrix-view"), "the clone's row");
  assert(row.includes("4.2"), row);
  assert((await page.$$eval(".pane.active .lb-matrix thead th", (th) => th.map((h) => h.textContent))).includes("KD (nM)"), "the measure's column");
  // A later sealed result is the cell's value, without asking.
  const later = bli(3.1, "2026-12-03T09:00:00Z");
  await waitFor(async () => (await rowOf(".pane.active .lb-matrix-view"))?.includes("3.1"), "the later value");
  put("Matrix note.md", "# Matrix note\n\n```logbook-matrix\nkinds: vhh\nmeasures: KD\n```\n");
  await openNew("matrix note", "Matrix note");
  await waitFor(async () => (await rowOf(".pane.active .ox-logbook-block"))?.includes("3.1"), "the block's row");
  await page.$$eval(".pane.active .ox-logbook-block .lb-matrix td.clickable", (td) => td[0].click());
  await waitTab(later);
});

await check("Logbook and Git: a commit changing a sealed entry is refused; the panel lists why, and the row opens the entry", async () => {
  sh(vault, "add", "-A", "--", "Bench");
  sh(vault, "commit", "-q", "-m", "the bench");
  // Changed by another program: the editor's guard never saw it.
  const sealed = disk(entryPath);
  writeFileSync(join(vault, entryPath), sealed.replace("on the plate reader", "on the other plate reader"));
  await palette("git show the git panel");
  const box = ".git-panel .git-repo[data-folder=''] .git-message";
  await page.waitForSelector(box);
  const commitFromBox = async (message) => {
    await page.click(box);
    await page.keyboard.type(message);
    await chord(["Control"], "Enter");
  };
  await commitFromBox("Change a sealed entry");
  const gateRows = () => page.$$eval(".git-panel .git-repo[data-folder=''] .git-gate", (els) => els.map((e) => e.textContent));
  const listed = await waitFor(async () => (await gateRows()).find((t) => t.includes("LB402")), "the refusal listed with its rule", 10000);
  assert(listed.includes(entryPath), listed);
  await waitFor(async () => (await notices()).includes("The Logbook's gate refuses the commit: LB402"), "told why", 6000);
  assert(sh(vault, "log", "-1", "--format=%s").trim() === "the bench", "nothing committed");
  // Enter on the row opens the entry.
  await page.focus(".git-panel .git-repo[data-folder=''] .git-gate");
  await press("Enter");
  await waitTab(entry);
  // Put back, the commit goes, and the list is gone.
  writeFileSync(join(vault, entryPath), sealed);
  await palette("git show the git panel");
  await page.waitForSelector(box);
  await page.$eval(box, (b) => {
    b.value = "";
    b.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await commitFromBox("After the refusal");
  await waitFor(() => sh(vault, "log", "-1", "--format=%s").trim() === "After the refusal", "committed", 10000);
  await waitFor(async () => (await gateRows()).length === 0, "the list cleared");
  assert(sh(vault, "show", `HEAD:${entryPath}`) === sealed, "the sealed entry as it was");
});

// A timestamp authority on this machine (RFC 3161, `openssl ts -reply`), with a CA of its own,
// for the Logbook's tokens. While `tsaUp` is false it drops every connection, as an authority
// out of reach does.
const tsaDir = join(xdgDir, "tsa");
mkdirSync(tsaDir, { recursive: true });
const openssl = (...args) => execFileSync("openssl", args, { cwd: tsaDir, stdio: ["ignore", "pipe", "pipe"] });
const P256 = ["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes"];
openssl("req", "-x509", ...P256, "-keyout", "ca.key", "-out", "ca.pem", "-days", "30", "-subj", "/CN=E2E Timestamps Root", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign");
openssl("req", ...P256, "-keyout", "tsa.key", "-out", "tsa.csr", "-subj", "/CN=E2E Timestamps");
writeFileSync(join(tsaDir, "ext.cnf"), "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=critical,timeStamping\n");
openssl("x509", "-req", "-in", "tsa.csr", "-CA", "ca.pem", "-CAkey", "ca.key", "-CAcreateserial", "-out", "tsa.pem", "-days", "30", "-extfile", "ext.cnf");
writeFileSync(join(tsaDir, "serial"), "01\n");
writeFileSync(
  join(tsaDir, "tsa.cnf"),
  `[ tsa ]\ndefault_tsa = tsa1\n[ tsa1 ]\ndir = ${tsaDir}\nserial = $dir/serial\ncrypto_device = builtin\nsigner_cert = $dir/tsa.pem\nsigner_key = $dir/tsa.key\nsigner_digest = sha256\ndefault_policy = 1.2.3.4.1\ndigests = sha256\naccuracy = secs:1\nordering = yes\ntsa_name = yes\ness_cert_id_alg = sha256\n`,
);
let tsaUp = false;
let tsaAsked = 0;
const tsa = createServer((req, res) => {
  if (!tsaUp) return req.socket.destroy();
  const body = [];
  req.on("data", (c) => body.push(c));
  req.on("end", () => {
    const q = join(tsaDir, `q${++tsaAsked}.tsq`);
    writeFileSync(q, Buffer.concat(body));
    try {
      openssl("ts", "-reply", "-config", "tsa.cnf", "-queryfile", q, "-out", `${q}.tsr`);
      res.writeHead(200, { "content-type": "application/timestamp-reply" });
      res.end(readFileSync(`${q}.tsr`));
    } catch (e) {
      res.writeHead(500).end(String(e.stderr ?? e));
    }
  });
});
await new Promise((r) => tsa.listen(0, "127.0.0.1", r));

await check("Logbook: a sealed entry's timestamp in its bar, asked for again once the authority is back (OX-164)", async () => {
  // Not execFileSync: the authority answers from this process, which must not be blocked.
  const lb = (...args) =>
    new Promise((resolve, reject) =>
      execFile(OX, ["logbook", "-v", vault, "--json", "--in", "Stamps", ...args], { env: oxEnv }, (e, out, err) =>
        e ? reject(new Error(`ox logbook ${args.join(" ")}: ${e.message}\n${out}${err}`)) : resolve(JSON.parse(out)),
      ),
    );
  await lb("init", "Stamps", "--pack", "biologics");
  const config = "Stamps/.logbook/config.toml";
  put(config, disk(config).replace("authorities = []", `authorities = ["http://127.0.0.1:${tsa.address().port}/tsr"]`));
  put("Stamps/.logbook/timestamps/e2e-timestamps.pem", readFileSync(join(tsaDir, "ca.pem"), "utf8"));
  // Sealed while the authority is out of reach: in the queue, once Ox has read the config.
  const first = (await lb("new", "note", "--user", "Ana Tester", "--label", "Read before the outage")).id;
  await lb("seal", first);
  await waitFor(async () => (await lb("timestamp")).waiting.includes(first), "the config read: the first entry waits for its token", 8000);
  // Sealed from the palette: the notice and the bar say it waits.
  const second = (await lb("new", "note", "--user", "Ana Tester", "--label", "Read during the outage")).id;
  await openNew(second, second);
  await barOf(second);
  await clearNotices();
  await palette("Logbook: seal this entry");
  await waitFor(() => page.$eval(".prompt", (p) => p.textContent.includes("never changes again")).catch(() => false), "asked first");
  await press("Enter");
  await waitFor(async () => (await notices()).includes(`Sealed ${second}; not yet timestamped`), "told it waits", 8000);
  const stampText = () => page.$eval(".pane.active .lb-bar-stamp", (e) => e.textContent).catch(() => "");
  await waitText(stampText, "Not yet timestamped", "the bar says it waits", 8000);
  // The authority is back: one command asks for both tokens.
  tsaUp = true;
  await clearNotices();
  await palette("Logbook: timestamp the sealed entries waiting");
  await waitFor(async () => (await notices()).includes("Timestamped 2 sealed entries"), "told both are timestamped", 8000);
  const shown = await waitFor(async () => /^Timestamped \d{4}-\d{2}-\d{2} \d{2}:\d{2} UTC$/.test(await stampText()) && stampText(), "the bar shows when", 8000);
  const title = await page.$eval(".pane.active .lb-bar-stamp", (e) => e.title);
  assert(title.includes("by ") && title.includes("E2E Timestamps"), `by whom, in its tooltip: ${title} (${shown})`);
  for (const id of [first, second]) assert(existsSync(join(vault, `Stamps/.logbook/timestamps/${id}.tsr`)), `${id}'s token on disk`);
  // Each token's signature checks out against the logbook's certificate.
  const v = await lb("verify");
  assert(v.errors === 0, `verify: ${JSON.stringify(v.problems)}`);
  await clearNotices();
});

await check("Logbook: a plate export imported in its view: columns guessed and changed, a row with a problem left out (OX-165)", async () => {
  // Above the header, a title and a blank line, as instruments write them; the clone by its
  // label and by its ID; one sample the logbook does not have; a rate in a column no name maps.
  const plate = "Bench/plates/run 3.csv";
  put(plate, `Plate run 3,,,\nReader: invented,,,\n,,,\nWell,Sample,KD (nM),ka (1/Ms)\nA1,clone K,4.2,1.2e5\nA2,${clone},5.1,1.1e5\nA3,clone Z,6.0,1.0e5\n`);
  await clearNotices();
  await palette("Logbook: import a plate export");
  await page.waitForSelector(".pane.active .lb-import-view");
  await waitFor(
    async () => {
      await page.$$eval(".pane.active .lb-import-view .btn", (bs) => bs.find((b) => b.textContent.includes("A file of the vault")).click());
      if (!(await waitFor(async () => (await pickerRows()).includes(plate), "the plate in the picker", 1000).catch(() => false))) {
        await press("Escape");
        return false;
      }
      await type("run 3");
      await waitFor(async () => (await pickerRows())[0] === plate, "the plate first");
      await press("Enter");
      return true;
    },
    "the plate chosen",
    8000,
  );
  if (await page.$(".pane.active .lb-import-book")) await page.select(".pane.active .lb-import-book", "Bench");
  const use = (column) => page.$eval(`.pane.active select[aria-label="${column} is taken as"]`, (s) => s.value).catch(() => null);
  await waitFor(async () => (await use("Sample")) === "subject", "the sample column, the subject", 8000);
  assert((await use("KD (nM)")) === "measure:KD" && (await use("Well")) === "column:well" && (await use("ka (1/Ms)")) === "", `guessed: ${await use("KD (nM)")}, ${await use("Well")}, ${await use("ka (1/Ms)")}`);
  const header = await page.$eval(".pane.active .lb-import-header", (i) => i.value);
  assert(header === "4", `the header found on row 4: ${header}`);
  const problems = () => page.$$eval(".pane.active .lb-import-problems li", (ls) => ls.map((l) => l.textContent)).catch(() => []);
  const go = () => page.$eval(".pane.active .lb-import-go", (b) => ({ text: b.textContent, disabled: b.disabled }));
  await waitFor(async () => (await problems()).some((p) => p.startsWith("Row 7, Sample:") && p.includes("clone Z")), "the unknown sample, by row and column");
  assert((await go()).disabled, `nothing to make yet: ${(await go()).text}`);
  // The rate's column, mapped by hand; then the row with the problem left out.
  await page.select('.pane.active select[aria-label="ka (1/Ms) is taken as"]', "measure:kon");
  const rows = () => page.$$eval(".pane.active .lb-import-rows tbody tr", (rs) => rs.map((r) => r.textContent)).catch(() => []);
  await waitFor(async () => (await rows()).some((r) => r.includes("kon") && r.includes("120000") && r.includes("clone K")), "the rates, with the clone by its label");
  await page.$eval(".pane.active .lb-import-skip input", (c) => c.click());
  await waitFor(async () => !(await go()).disabled && (await go()).text === "Make the entry, with 4 rows of results", "ready to make", 8000);
  await page.click(".pane.active .lb-import-label");
  await type("Plate run 3");
  await page.click(".pane.active .lb-import-go");
  const id = await waitFor(async () => {
    const b = await barText();
    return b.includes("Plate run 3") && b.includes("Draft") && page.$eval(".pane.active .lb-bar-id", (e) => e.textContent);
  }, "the new entry, open", 8000);
  await waitFor(async () => (await notices()).includes(`Made ${id} with 4 rows of results; row 7 of the file left out for its problems`), "told what was made and left out");
  const text = disk(recordPath(id));
  for (const want of [`{ref: ${clone}, role: sample}`, "results_table:", "format: csv", "binding_bli@1#/results_row", "attachments:", "Imported from `run 3.csv`", "row 7 of the file left out"])
    assert(text.includes(want), `${want} in the entry: ${text}`);
  // Its results are the logbook's: the clone's log has the table's rows.
  const results = oxLogbook("log", clone, "--drafts").find((i) => i.entry.id === id)?.results ?? [];
  assert(results.length === 4 && results.every((r) => r.table && r.subject === clone), JSON.stringify(results));
  await clearNotices();
});

// Team tasks (P14): people, assignees and estimates, a GitHub project from the pretend
// GitHub above, the Team tab, and the timeline's lanes by person. The project and two people are
// in the config from the start; the GitHub plugin is off until the first check.
put("Crew/Login fix.md", "---\ngh_ticket: an-org/app#12\n---\n# Login fix\n\nNotes on the login.\n");
const ghItem = () => page.$eval('.status-item[data-status="github"]', (e) => e.textContent).catch(() => null);
const teamRows = () =>
  page.$$eval(".pane.active .team-grid tbody tr:not(.team-group)", (rs) =>
    rs.map((r) => ({ name: r.querySelector(".team-person")?.textContent ?? "", cells: [...r.querySelectorAll(".team-cell .team-hours")].map((c) => c.textContent), backlog: r.querySelector(".team-backlog")?.textContent ?? "" })),
  );
const teamRow = async (name) => (await teamRows()).find((r) => r.name.includes(name));
const teamTasks = () => page.$$eval(".pane.active .team-task .team-desc", (ds) => ds.map((d) => d.textContent.replace(/ #crew$/, "").trim()));
const crewLine = (start) => disk("Crew/Work.md").split("\n").find((l) => l.startsWith(`- [ ] ${start}`)) ?? "";
/** Select a task in Queue or Triage, with the view focused for its keys (a click from a script
 * moves no focus). */
const pickTeamTask = async (start) => {
  await page.evaluate((start) => [...document.querySelectorAll(".pane.active .team-task")].find((r) => r.querySelector(".team-desc").textContent.startsWith(start))?.click(), start);
  await waitFor(() => page.$eval(".pane.active .team-task.selected .team-desc", (d, start) => d.textContent.startsWith(start), start).catch(() => false), `${start} selected`);
  await page.focus(".pane.active .team-view");
};

await check("People: the roster in Settings; someone added, with a team and time away", async () => {
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="people"]');
  const heads = () => page.$$eval(".person-head", (hs) => hs.map((h) => `${h.querySelector(".person-name").textContent}: ${h.querySelector(".person-detail").textContent}`));
  await waitFor(async () => (await heads()).join(" | ") === "Ann Lee: Platform · @ann-gh · 20h | Bo Chen: Platform · @bo-gh", `both listed (${await heads()})`);
  await page.click(".person-add input");
  await type("Cy Dee");
  await press("Enter");
  await waitFor(() => configToml().includes('[people."Cy Dee"]'), "the entry written");
  const set = async (key, value) => {
    const input = await page.waitForSelector(`.person-entry.open input[data-person-key="${key}"]`);
    await input.click();
    await type(value);
    await press("Enter");
  };
  await set("team", "Platform");
  await waitFor(() => /\[people\."Cy Dee"\]\s*\nteam = "Platform"/.test(configToml()), `the team written: ${configToml().slice(-200)}`);
  await waitFor(() => page.$eval(".person-entry.open .person-detail", (d) => d.textContent === "Platform"), "the entry shows it");
  await set("away", `${plus(7)}..${plus(60)}`);
  await waitFor(() => configToml().includes(`"${plus(7)}..${plus(60)}"`), "the time away written");
  await press("Escape");
});

await check("GitHub: switched on with this device's token; the project pulled, and the status bar says so", async () => {
  assert(!ghCalls.length, "nothing asked of GitHub while the plugin is off");
  assert(!(await ghItem()), "no status item while it is off");
  await chord(["Control"], ",");
  await page.waitForSelector(".settings");
  await page.click('.settings-nav-item[data-section="plugins"]');
  await page.$eval('.plugin-row[data-plugin="github"] .switch', (s) => s.click());
  await waitFor(() => /\[plugins\.github\][^[]*enabled = true/.test(configToml()), "enabled = true written");
  await page.waitForSelector('.settings-nav-item[data-section="plugin:github"]');
  await page.click('.settings-nav-item[data-section="plugin:github"]');
  assert((await (await settingRow("Token")).$eval("input", (i) => i.type)) === "password", "the token is shown as dots");
  assert((await (await settingRow("API address")).$eval("input", (i) => i.value)) === `http://127.0.0.1:${github.address().port}`, "this device's address");
  assert(!configToml().includes("e2e-gh") && !configToml().includes(String(github.address().port)), "neither in the vault");
  await press("Escape");
  await waitFor(() => ghCalls.some((c) => c.body?.query?.includes("items(")), "the project pulled", 8000);
  await waitFor(async () => (await ghItem()) === "GitHub", `the status bar (${await ghItem()})`, 6000);
  const title = await page.$eval('.status-item[data-status="github"]', (e) => e.title);
  assert(title.startsWith("GitHub: Last pull:"), title);
  assert(existsSync(join(vault, ".ox/github/an-org-5.json")), "the project kept in this device's cache");
});

await check("GitHub: the project as a board; a card moved to the next list is pushed after a check", async () => {
  await palette("github a project as a board");
  await page.waitForSelector(".pane.active .gh-board .kb-lane-title", { timeout: 8000 });
  const lanes = await page.$$eval(".pane.active .gh-board .kb-lane-title", (els) => els.map((e) => e.textContent));
  assert(JSON.stringify(lanes) === '["Todo","In Progress","Done"]', JSON.stringify(lanes));
  const cards = () => page.$$eval(".pane.active .gh-board .kb-lane", (ls) => ls.map((l) => [...l.querySelectorAll(".kb-card .kb-text")].map((t) => t.textContent).sort()));
  await waitFor(async () => JSON.stringify(await cards()) === JSON.stringify([["Write the plan"], ["Fix the login", "Update the docs"], []]), `the cards (${JSON.stringify(await cards())})`);
  const chips = await page.$$eval(".pane.active .gh-board .kb-card", (cs) => cs.map((c) => c.textContent));
  assert(chips.some((c) => c.includes("Fix the login") && c.includes("#12")), `the issue's number on its card: ${chips}`);
  await page.focus(".pane.active .gh-board");
  await press("L");
  await waitFor(async () => JSON.stringify(await cards()) === JSON.stringify([[], ["Fix the login", "Update the docs", "Write the plan"], []]), `moved at once (${JSON.stringify(await cards())})`);
  await waitFor(
    () => ghMutations().some((c) => c.body.query.includes("updateProjectV2ItemFieldValue") && c.body.variables.i === "PVTI_20" && c.body.variables.v.singleSelectOptionId === "o_ip"),
    "the move pushed to GitHub",
    8000,
  );
  const read = ghCalls.findIndex((c) => c.body?.query?.includes("node(id") && c.body.variables.id === "PVTI_20");
  const wrote = ghCalls.findIndex((c) => c.body?.variables?.i === "PVTI_20");
  assert(read >= 0 && read < wrote, "GitHub's value read before the write");
  await waitFor(async () => (await ghItem()) === "GitHub", `nothing left waiting (${await ghItem()})`, 6000);
});

await check("GitHub: a note tied to an item shows the item in a strip at its top", async () => {
  await openNote("Login fix", "Login fix");
  const strip = () => page.$eval(".pane.active .ox-gh-strip", (s) => s.textContent).catch(() => "");
  await waitFor(async () => {
    const t = await strip();
    return t.includes("Roadmap") && t.includes("In Progress") && t.includes("Sprint 1") && t.includes(plus(3));
  }, `the strip (${await strip()})`, 6000);
});

await check("the Team tab: each person's load by week against their hours, from notes and from GitHub", async () => {
  put("Crew/Work.md", `# Work\n\n- [ ] Draft the budget #crew [assignee:: Ann Lee] [estimate:: 6h] [due:: ${plus(2)}]\n- [ ] Review the slides #crew [assignee:: Bo Chen] [estimate:: 1d] [due:: ${plus(3)}]\n- [ ] Plan the offsite #crew [assignee:: Ann Lee]\n`);
  await palette("open the team tab");
  await waitTab("Team");
  await page.waitForSelector('.pane.active .team-head select[aria-label="Team"] option[value="Platform"]', { timeout: 8000 });
  await page.select('.pane.active .team-head select[aria-label="Team"]', "Platform");
  // Each cell's hours are rounded for showing.
  const sum = (r) => r.cells.reduce((n, c) => n + Number(c.split("/")[0]), 0);
  const near = (a, b) => Math.abs(a - b) < 0.15;
  // Ann: the budget (6h) and the login (4h, from GitHub); the offsite has no end, so it waits in
  // the last column at the default estimate. Bo: the slides (a day) and the docs (3h).
  await waitFor(async () => {
    const [ann, bo, cy] = [await teamRow("Ann Lee"), await teamRow("Bo Chen"), await teamRow("Cy Dee")];
    return ann && bo && cy && near(sum(ann), 10) && ann.backlog === "2h" && near(sum(bo), 11) && sum(cy) === 0;
  }, `the loads (${JSON.stringify(await teamRows())})`, 8000);
  // This week from today: Ann's 4 hours for each work day left.
  const left = Math.max(0, 6 - (new Date().getDay() || 7));
  const annNow = (await teamRow("Ann Lee")).cells[0].split("/")[1];
  assert(annNow === `${4 * left}h`, `this week's hours from today: ${annNow}, not ${4 * left}h`);
  // Three weeks on: Ann's 20 hours, Bo's 30 (the plugin's default), and Cy away.
  const third = async (name) => (await teamRow(name)).cells[2];
  assert((await third("Ann Lee")) === "0/20h" && (await third("Bo Chen")) === "0/30h" && (await third("Cy Dee")) === "0/0h", `week three: ${await third("Ann Lee")}, ${await third("Bo Chen")}, ${await third("Cy Dee")}`);
  assert(!(await teamRows()).some((r) => r.name.includes("E2E")), "only the team's people");
});

await check("the Team tab: a person's queue in forecast order; priority and the task editor's assignees and estimate", async () => {
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .team-person")].find((p) => p.textContent.includes("Ann Lee")).click());
  await waitFor(async () => JSON.stringify(await teamTasks()) === JSON.stringify(["Fix the login", "Draft the budget", "Plan the offsite"]), `Ann's queue (${await teamTasks()})`, 6000);
  const finishes = await page.$$eval(".pane.active .team-finish", (fs) => fs.map((f) => f.textContent));
  assert(finishes.every((f) => f.startsWith("done ")), `a finish for each: ${finishes}`);
  await pickTeamTask("Draft the budget");
  await press("+");
  await waitFor(() => /🔼|\[priority:: medium\]/.test(crewLine("Draft the budget")), `a step up in priority (${crewLine("Draft the budget")})`);
  await waitFor(async () => (await notices()).includes("priority medium"), "said, with Undo");
  // Enter edits it: Bo added beside Ann, and a day instead of six hours. (Once the queue has the
  // line as it is now: the editor writes only over the line it was given.)
  await waitFor(
    () => page.evaluate(() => [...document.querySelectorAll(".pane.active .team-task")].some((r) => r.textContent.includes("Draft the budget") && r.querySelector(".team-prio.p-medium"))),
    "the queue shows the new priority",
  );
  await pickTeamTask("Draft the budget");
  await press("Enter");
  await page.waitForSelector(".task-editor input.assignees");
  assert((await page.$eval(".task-editor input.assignees", (i) => i.value)) === "Ann Lee", "its assignee");
  assert((await page.$eval(".task-editor input.estimate", (i) => i.value)) === "6h", "its estimate");
  // The people come a moment after the editor opens.
  const chipsNow = () => page.$$eval(".task-editor-people .chip", (cs) => cs.map((c) => c.textContent));
  await waitFor(async () => {
    const chips = await chipsNow();
    return ["Ann Lee", "Bo Chen", "Cy Dee"].every((n) => chips.some((c) => c.startsWith(n)));
  }, `everyone to pick from (${await chipsNow()})`);
  await page.evaluate(() => [...document.querySelectorAll(".task-editor-people .chip")].find((c) => c.textContent === "Bo Chen").click());
  await page.click(".task-editor input.estimate", { clickCount: 3 });
  await type("1d");
  await waitFor(() => page.$eval(".task-editor .line-preview", (e) => e.textContent.includes("[assignee:: Ann Lee, Bo Chen]") && e.textContent.includes("[estimate:: 1d]")), "the preview");
  await press("Enter");
  await waitFor(() => crewLine("Draft the budget").includes("[assignee:: Ann Lee, Bo Chen]") && crewLine("Draft the budget").includes("[estimate:: 1d]"), `saved (${crewLine("Draft the budget")})`);
  await waitFor(async () => !(await page.$(".modal")), "editor closed");
  await clearNotices();
});

await check("the Team tab: triage lists what tasks lack; e sets an estimate", async () => {
  await page.focus(".pane.active .team-view");
  await press("3");
  const lacks = () =>
    page.$$eval(".pane.active .team-task", (rs) => Object.fromEntries(rs.map((r) => [r.querySelector(".team-desc").textContent.replace(/ #crew$/, ""), [...r.querySelectorAll(".team-lacks")].map((l) => l.className.replace(/.*m-/, "")).join(" ")])));
  await waitFor(async () => {
    const l = await lacks();
    return l["Plan the offsite"] === "priority estimate due" && l["Write the plan"] === "assignee priority estimate due" && !("Draft the budget" in l);
  }, `triage (${JSON.stringify(await lacks())})`, 6000);
  await pickTeamTask("Plan the offsite");
  await press("e");
  await page.waitForSelector(".modal .prompt input");
  await type("3h");
  await press("Enter");
  await waitFor(() => crewLine("Plan the offsite").includes("[estimate:: 3h]"), `the estimate written (${crewLine("Plan the offsite")})`);
  await waitFor(async () => (await lacks())["Plan the offsite"] === "priority due", "it lacks less", 6000);
  await clearNotices();
});

await check("the Team tab at phone size: one person's weeks at a time", async () => {
  try {
    await page.setViewport({ width: 412, height: 860, isMobile: true, hasTouch: true });
    await waitFor(() => page.$(".app.phone"), "the phone layout");
    await waitTab("Team");
    await page.waitForSelector(".pane.active .team-layouts button");
    await page.evaluate(() => [...document.querySelectorAll(".pane.active .team-layouts button")].find((b) => b.textContent.startsWith("Load")).click());
    await page.waitForSelector('.pane.active .team-narrow select[aria-label="Person"]', { timeout: 6000 });
    const names = await page.$$eval('.pane.active .team-narrow select[aria-label="Person"] option', (os) => os.map((o) => o.textContent));
    assert(["Ann Lee", "Bo Chen", "Cy Dee"].every((n) => names.includes(n)), `a person at a time: ${names}`);
    const weeks = await page.$$eval(".pane.active .team-narrow .team-grid tr", (rs) => rs.length);
    assert(weeks === 6, `six weeks, one to a row: ${weeks}`);
    const wide = await page.$eval(".pane.active .team-view", (v) => v.scrollWidth <= v.clientWidth + 1);
    assert(wide, "nothing wider than the phone");
  } finally {
    await page.setViewport({ width: 1400, height: 900 });
    await waitFor(async () => !(await page.$(".app.phone")), "the desktop layout again");
  }
  await page.waitForSelector(".app:not(.phone) .pane.active");
});

await check("the timeline with lanes by person: forecast marks and each person's load", async () => {
  await palette("open deadlines view");
  await waitTab("Deadlines");
  await page.click('.pane.active [data-zoom="week"]');
  await setDlFilter("#crew");
  await page.select(".pane.active .dl-lanes", "person");
  await page.focus(".pane.active .ox-deadlines .ox-tl-frame");
  await press("t");
  const lanes = () => page.$$eval(".pane.active .ox-deadlines .tl-lane", (ls) => ls.map((l) => l.textContent));
  await waitFor(async () => (await lanes()).some((l) => l.includes("Ann Lee")) && (await lanes()).some((l) => l.includes("Bo Chen")), `lanes by person (${await lanes()})`, 6000);
  // A forecast mark on each task with dates (the budget, shared, may be drawn in both lanes).
  const marked = () =>
    page.$$eval(".pane.active .ox-deadlines .tl-task", (rs) => [...new Set(rs.filter((r) => r.querySelector(".tl-mark.forecast")).map((r) => r.querySelector(".tl-text")?.textContent.replace(/ #crew.*/, "").trim()))].sort());
  await waitFor(async () => JSON.stringify(await marked()) === JSON.stringify(["Draft the budget", "Review the slides"]), `forecast marks (on ${JSON.stringify(await marked())})`, 10000);
  const caps = await page.$$eval(".pane.active .tl-cap", (cs) => cs.map((c) => c.title));
  assert(caps.some((t) => t.includes("of 20h")), `Ann's weeks against her hours: ${caps.slice(0, 4)}`);
  // Back as the view was.
  await page.select(".pane.active .dl-lanes", "tag");
  await setDlFilter("#proj/a");
});

await check("the Mermaid plugin: its theme, look and layout apply to diagrams at once, and off, they show as code", async () => {
  put("Diagrams.md", `# Diagrams\n\n\`\`\`mermaid\nflowchart LR\n  Seed --> Sprout\n\`\`\`\n`);
  await waitFor(() => page.evaluate(() => fetch("/").then(() => true)), "the server");
  await openFresh("diagrams", "Diagrams");
  const svg = () => page.$eval(".pane.active .ox-mermaid svg", (e) => e.outerHTML).catch(() => "");
  const first = await waitFor(svg, "the diagram", 15000);
  const set = async (label, value) => {
    await chord(["Control"], ",");
    await page.waitForSelector(".settings");
    await page.click('.settings-nav-item[data-section="plugin:mermaid"]');
    const row = await settingRow(label);
    await (await row.$("select")).select(value);
    await press("Escape");
    await waitFor(async () => !(await page.$(".settings")), "settings closed");
  };
  await set("Theme", "forest");
  await waitFor(() => /\[plugins\.mermaid\]\s*\ntheme = "forest"/.test(configToml()), "the theme saved");
  const forest = await waitFor(async () => { const s = await svg(); return s.includes("#cde498") && s; }, "forest's green", 8000);
  assert(!first.includes("#cde498"), "it was not green before");
  // Back to following Ox's theme: switching it draws the diagram again.
  await set("Theme", "auto");
  const before = await waitFor(async () => { const s = await svg(); return !s.includes("#cde498") && s; }, "Ox's own theme", 8000);
  await palette("theme:toggle");
  await waitFor(async () => { const s = await svg(); return s && s.replace(/ox-mermaid-\d+/g, "") !== before.replace(/ox-mermaid-\d+/g, ""); }, "drawn in the other theme", 8000);
  await palette("theme:toggle");
  await set("Theme", "forest");
  await waitFor(async () => (await svg()).includes("#cde498"), "green again", 8000);
  await set("Layout", "elk");
  await waitFor(() => configToml().includes('layout = "elk"'), "the layout saved");
  await waitFor(async () => { const s = await svg(); return s && s.includes("Sprout") && s.replace(/ox-mermaid-\d+/g, "") !== forest.replace(/ox-mermaid-\d+/g, ""); }, "laid out again by ELK", 15000);
  const flip = async () => {
    await chord(["Control"], ",");
    await page.waitForSelector(".settings");
    await page.click('.settings-nav-item[data-section="plugins"]');
    assert(!(await page.$(".plugin-absent")), "a full build has every plugin");
    await page.$eval('.plugin-row[data-plugin="mermaid"] .switch', (s) => s.click());
    await press("Escape");
  };
  await flip();
  await waitFor(async () => !(await page.$(".pane.active .ox-mermaid")) && (await editorText()).includes("Seed --> Sprout"), "the diagram as code");
  await flip();
  await waitFor(svg, "drawn again", 8000);
});

// Section metadata (P26) and the calendar (P25). 14 January 2031 is a Tuesday, far from what the
// checks before these have.

const CAL_DAY = "Daily/2031-01-14.md";
const MEETINGS = "Calendar/Meetings.md";
const WORK = "Calendar/Mill work.md";
/** From phone size back to a desktop's, which loads the page again: done once it can be used. */
const backToDesktop = async () => {
  await page.setViewport({ width: 1400, height: 900 });
  await waitFor(() => page.evaluate(() => window.innerWidth === 1400 && !!document.querySelector(".app:not(.phone) .pane.active .ox-deadlines .dc-day, .app:not(.phone) .pane.active .ox-deadlines .dc-col")), "the desktop layout again", 10000);
};
const calBox = (title, date) =>
  page.evaluate(
    (title, date) => {
      const el = [...document.querySelectorAll(`.pane.active .ox-dcal ${date ? `.dc-col[data-date="${date}"] ` : ""}.dc-item`)].find((e) => e.textContent.includes(title));
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { x: r.x, y: r.y, w: r.width, h: r.height, text: el.textContent, cls: el.className };
    },
    title,
    date ?? null,
  );
/** Show the hours from `hour` on. */
const calScroll = (hour) =>
  page.evaluate((hour) => {
    const frame = document.querySelector(".pane.active .ox-dcal");
    frame.scrollIntoView({ block: "center" });
    frame.scrollTop = hour * 48;
  }, hour);
/** Where a time of a day is on the page (which must be in sight). */
const calPoint = (date, time) =>
  page.evaluate(
    (date, time) => {
      const [h, m] = time.split(":").map(Number);
      const frame = document.querySelector(".pane.active .ox-dcal");
      const r = frame.querySelector(`.dc-col[data-date="${date}"]`).getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + (h + m / 60) * 48 };
    },
    date,
    time,
  );
const calDrag = async (from, to, during) => {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move((from.x + to.x) / 2, (from.y + to.y) / 2, { steps: 3 });
  await page.mouse.move(to.x, to.y, { steps: 3 });
  try {
    if (during) await during();
  } finally {
    await page.mouse.up();
  }
};
const calFocus = async (title) => {
  await page.evaluate((title) => [...document.querySelectorAll(".pane.active .ox-dcal .dc-item")].find((e) => e.textContent.includes(title)).focus(), title);
};

await check("a section's metadata: a command makes the block under its heading, which shows as a line and is checked", async () => {
  put("Calendar/Harvest sections.md", "# Sections\n\n## Harvest talk\nWhat was said.\n\n## Loose end\nNothing.\n");
  await openFresh("Harvest sections", "Harvest sections");
  await editorFocused();
  await putCursor(disk("Calendar/Harvest sections.md").indexOf("What was"));
  await palette("Edit this section's metadata");
  await press("i");
  await type("startTime: 9:30");
  await waitFor(() => /## Harvest talk\n+```meta\nstartTime: 9:30\n```\n+What was said\./.test(disk("Calendar/Harvest sections.md")), "the block written under the heading");
  await press("Escape");
  await putCursor(0);
  await waitFor(() => page.$eval(".pane.active .ox-meta-line", (e) => e.textContent.includes("9:30")), "shown as a line");
});

await check("a heading extracted: its section becomes a note, a link takes its place, other notes' links follow, and Undo", async () => {
  const src = "# Camping trip\n\nIntro.\n\n## Packing: tents\n\nTwo of them.\n\n### Food\n\nOats.\n\n## Route\n\nNorth.\n";
  put("Extract/Camping trip.md", src);
  put("Extract/Camping links.md", "Bring [[Camping trip#Food]], see [[Camping trip#Route]].\n");
  await openFresh("Camping trip", "Camping trip");
  await editorFocused();
  await putCursor(src.indexOf("Oats"));
  await palette("Extract this heading into a new note");
  await waitFor(() => page.$eval(".prompt input", (e) => e.value === "Food"), "the heading's text suggested");
  await press("Escape");
  await putCursor(src.indexOf("Two of"));
  await palette("Extract this heading into a new note");
  await waitFor(() => page.$eval(".prompt input", (e) => e.value === "Packing tents"), "a name that a file can have");
  await press("Enter");
  await waitFor(() => existsSync(join(vault, "Extract/Packing tents.md")), "the new note");
  assert(disk("Extract/Packing tents.md") === "# Packing: tents\n\nTwo of them.\n\n## Food\n\nOats.\n", disk("Extract/Packing tents.md"));
  assert(disk("Extract/Camping trip.md") === "# Camping trip\n\nIntro.\n\n[[Packing tents]]\n\n## Route\n\nNorth.\n", disk("Extract/Camping trip.md"));
  assert(disk("Extract/Camping links.md") === "Bring [[Packing tents#Food]], see [[Camping trip#Route]].\n", disk("Extract/Camping links.md"));
  await waitFor(() => page.$eval(".pane.active .cm-content", (e) => !e.textContent.includes("Two of them")), "the open note without it");
  // The notice comes once the file list is read again.
  await waitFor(
    () =>
      page.evaluate(() => {
        const b = [...document.querySelectorAll(".notice")].find((n) => n.textContent.includes("Extracted into"))?.querySelector(".btn");
        b?.click();
        return !!b;
      }),
    "the notice with Undo",
  );
  await waitFor(() => !existsSync(join(vault, "Extract/Packing tents.md")), "undone");
  assert(disk("Extract/Camping trip.md") === src && disk("Extract/Camping links.md").includes("[[Camping trip#Food]]"), "as it was");
});

await check("a calendar in a daily note: the note's day and the two after it, with its tasks and events", async () => {
  put(MEETINGS, "# Meetings\n\n- Weekly sync #cal [date:: 2031-01-07] [startTime:: 14:00] [endTime:: 15:00] [repeat:: every week on Tuesday]\n");
  put(WORK, "# Work\n\n- [ ] send the invoice #cal [due:: 2031-01-15]\n- Fair #cal [date:: 2031-01-15] [endDate:: 2031-01-16] [allDay:: true]\n");
  put(CAL_DAY, `# Tuesday\n\n${fence}timeline\ntags include #cal\nlayout calendar\nspan 3 days\n${fence}\n\n## Day planner\n- [ ] 09:00 - 10:00 water the hedge #cal\n- Visit the mill #cal [startTime:: 11:00] [endTime:: 12:00]\n`);
  await openFresh("2031-01-14", "2031-01-14");
  await waitFor(() => calBox("water the hedge", "2031-01-14"), "the task in its hours", 10000);
  const hedge = await calBox("water the hedge", "2031-01-14");
  assert(Math.abs(hedge.h - 46) < 3 && hedge.text.includes("09:00 – 10:00"), `an hour high: ${JSON.stringify(hedge)}`);
  assert(await calBox("Visit the mill", "2031-01-14"), "an inline event of the note's day");
  assert((await calBox("Weekly sync", "2031-01-14")).text.includes("↻"), "a repeating event on its day");
  const strip = await page.$$eval(".pane.active .dc-strip .dc-item", (els) => els.map((e) => `${e.style.gridColumn} ${e.textContent}`));
  assert(strip.length === 2 && strip.some((s) => s.startsWith("2 / 4 Fair")) && strip.some((s) => s.startsWith("2 / 3 send the invoice")), `the strip: ${strip}`);
  assert((await page.$$eval(".pane.active .dc-planned", (els) => els.map((e) => e.textContent))).join() === "3h", "hours planned");
});

await check("dragging in the calendar: a task moves to another time and day, an event is resized, and each is undone", async () => {
  await calScroll(8);
  const at = await calPoint("2031-01-14", "09:30");
  const to = await calPoint("2031-01-15", "10:00");
  await calDrag(at, to, async () => {
    const tip = await page.$eval(".dc-tip", (e) => e.textContent);
    assert(tip === "Planned Wed 15 Jan, 09:30 – 10:30", `the tip while dragging: ${tip}`);
  });
  await waitFor(() => /- \[ \] 09:30 - 10:30 water the hedge #cal.*2031-01-15/.test(disk(CAL_DAY)), "the time and a scheduled date written");
  await waitFor(() => calBox("water the hedge", "2031-01-15"), "drawn on the other day");
  await noticeUndo("Planned Wed 15 Jan");
  await waitFor(() => disk(CAL_DAY).includes("- [ ] 09:00 - 10:00 water the hedge #cal\n"), "undone");
  // An event's end.
  const mill = await waitFor(() => calBox("Visit the mill", "2031-01-14"), "the event");
  await calDrag({ x: mill.x + mill.w / 2, y: mill.y + mill.h - 2 }, { x: mill.x + mill.w / 2, y: mill.y + mill.h + 36 });
  await waitFor(() => disk(CAL_DAY).includes("- Visit the mill #cal [startTime:: 11:00] [endTime:: 12:45]"), "its new end");
  // Esc drops a drag.
  const p = await calPoint("2031-01-14", "11:30");
  await page.mouse.move(p.x, p.y);
  await page.mouse.down();
  await page.mouse.move(p.x, p.y + 60, { steps: 3 });
  await press("Escape");
  await page.mouse.up();
  assert(!(await page.$(".dc-tip")) && !(await page.$(".modal")), "the drag is over");
  await sleep(150);
  assert(disk(CAL_DAY).includes("[startTime:: 11:00] [endTime:: 12:45]"), "nothing moved");
});

await check("a due task dragged into the hours is planned, and due when it was; onto another day it is due then", async () => {
  await calScroll(8);
  const due = await waitFor(() => calBox("send the invoice"), "the task in the strip");
  const to = await calPoint("2031-01-14", "10:00");
  await calDrag({ x: due.x + due.w / 2, y: due.y + due.h / 2 }, to);
  await waitFor(() => /- \[ \] 10:00 send the invoice #cal.*\[due:: 2031-01-15\].*2031-01-14/.test(disk(WORK)), "planned");
  await waitFor(() => calBox("send the invoice", "2031-01-14"), "a box on the day");
  const strip = await waitFor(() => page.evaluate(() => {
    const el = [...document.querySelectorAll(".pane.active .dc-strip .dc-item")].find((e) => e.textContent.includes("send the invoice"));
    const r = el?.getBoundingClientRect();
    return r && { x: r.x + r.width / 2, y: r.y + r.height / 2, w: r.width };
  }), "still due in the strip");
  await calDrag(strip, { x: strip.x + strip.w + 8, y: strip.y });
  await waitFor(() => disk(WORK).includes("[due:: 2031-01-16]"), "due a day later");
});

await check("a repeating event asks which days a change is for; one day alone goes into that day's daily note", async () => {
  await calScroll(11);
  await calDrag(await calPoint("2031-01-14", "14:20"), await calPoint("2031-01-15", "15:20"));
  await page.waitForSelector(".event-scope");
  assert((await page.$$eval(".event-scope [data-scope]", (b) => b.map((x) => x.dataset.scope))).join() === "this,later,all", "the three");
  await press("Escape");
  await waitFor(async () => !(await page.$(".event-scope")), "called off");
  assert(disk(MEETINGS).includes("[startTime:: 14:00]") && !disk(MEETINGS).includes("skipDates"), "nothing written");
  await waitFor(() => calBox("Weekly sync", "2031-01-14"), "where it was");
  await calDrag(await calPoint("2031-01-14", "14:20"), await calPoint("2031-01-15", "15:20"));
  await page.waitForSelector(".event-scope");
  await press("t");
  await waitFor(() => disk(MEETINGS).includes("[skipDates:: 2031-01-14]"), "that day taken out");
  await waitFor(() => existsSync(join(vault, "Daily/2031-01-15.md")) && /- Weekly sync.*\[startTime:: 15:00\].*\[endTime:: 16:00\]/.test(disk("Daily/2031-01-15.md")), "an event of its own in the new day's note");
});

await check("by keys in the calendar: move, lengthen, type another time, and take notes", async () => {
  await waitFor(() => calBox("Visit the mill", "2031-01-14"), "the event");
  await calFocus("Visit the mill");
  await press("J", "J", ">");
  await waitFor(() => disk(CAL_DAY).includes("[startTime:: 11:30] [endTime:: 13:30]"), "half an hour later and longer", 8000);
  await waitFor(() => page.evaluate(() => document.activeElement?.textContent.includes("Visit the mill")), "it keeps the focus");
  await press("r");
  await page.waitForSelector(".event-when input");
  await type("+1d");
  await waitFor(() => page.$eval(".event-when-shown", (e) => e.textContent.includes("Wed 15 Jan, 11:30 – 13:30")), "what it reads as");
  await page.$eval(".event-when input", (i) => i.select());
  await type("9am+45m");
  await press("Enter");
  await waitFor(() => disk(CAL_DAY).includes("[startTime:: 09:00] [endTime:: 09:45]"), "the typed time");
  await waitFor(() => page.evaluate(() => document.activeElement?.textContent.includes("Visit the mill")), "the focus again");
  await press("N");
  await waitFor(() => disk(CAL_DAY).includes("\n## Visit the mill\n"), "a section for its notes");
});

await check("a drag over empty hours makes an event in that day's daily note; n makes a task", async () => {
  await openNote("2031-01-14", "2031-01-14");
  await waitFor(() => page.$(".pane.active .dc-col"), "the calendar", 8000);
  await calScroll(13);
  const a = await calPoint("2031-01-16", "15:00");
  await calDrag({ x: a.x, y: a.y + 3 }, { x: a.x, y: a.y + 70 });
  await page.waitForSelector(".event-new");
  await waitFor(() => page.$eval(".event-new .event-when", (i) => i.value === "2031-01-16 15:00-16:30"), "the hours drawn");
  await page.click('.event-new [data-kind="event"]');
  await page.focus(".event-new .event-title");
  await type("Tasting #cal");
  await press("Enter");
  await waitFor(() => existsSync(join(vault, "Daily/2031-01-16.md")) && disk("Daily/2031-01-16.md").includes("- Tasting #cal [startTime:: 15:00] [endTime:: 16:30]"), "written under the planner heading");
  await waitFor(() => calBox("Tasting", "2031-01-16"), "drawn");
  await waitFor(() => page.evaluate(() => document.activeElement?.textContent.includes("Tasting")), "and selected");
  await press("Escape", "n");
  await page.waitForSelector(".event-new");
  await type("wash the glasses #cal");
  await page.click('.event-new [data-kind="task"]');
  await press("Enter");
  await waitFor(() => /- \[ \] \d\d:\d\d - \d\d:\d\d wash the glasses #cal.*2031-01-16/.test(disk("Daily/2031-01-16.md")), "a planned task");
});

await check("the event editor changes a title and a time, and deletes", async () => {
  await waitFor(() => calBox("Tasting", "2031-01-16"), "the event");
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .dc-item")].find((e) => e.textContent.includes("Tasting")).click());
  await page.waitForSelector(".event-editor");
  await page.$eval(".event-editor .event-end", (i) => i.select());
  await page.focus(".event-editor .event-end");
  await page.keyboard.down("Control");
  await page.keyboard.press("a");
  await page.keyboard.up("Control");
  await type("5pm");
  await press("Enter");
  await waitFor(() => disk("Daily/2031-01-16.md").includes("[startTime:: 15:00] [endTime:: 17:00]"), "the end written");
  await waitFor(async () => (await calBox("Tasting", "2031-01-16"))?.text.includes("17:00"), "drawn");
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .dc-item")].find((e) => e.textContent.includes("Tasting")).click());
  await page.waitForSelector(".event-editor .btn.danger");
  await page.click(".event-editor .btn.danger");
  await waitFor(() => !disk("Daily/2031-01-16.md").includes("Tasting"), "deleted");
  await noticeUndo("Deleted");
  await waitFor(() => disk("Daily/2031-01-16.md").includes("Tasting"), "and back");
});

await check("meetings as headings: offered after ## in a daily note, and added by a command", async () => {
  put(MEETINGS, "# Meetings\n\n- Weekly sync #cal [date:: 2031-01-07] [startTime:: 14:00] [endTime:: 15:00] [repeat:: every week on Tuesday]\n- Stock check #cal [date:: 2031-01-07] [startTime:: 16:00] [repeat:: every week on Tuesday]\n");
  put("Daily/2031-01-21.md", "# Tuesday\n\n## Notes\nx\n");
  await openFresh("2031-01-21", "2031-01-21");
  await editorFocused();
  await press("G", "o");
  await type("## ");
  await waitFor(async () => (await completions()).join() === "Weekly sync,Stock check", "the day's meetings offered", 6000);
  await sleep(150); // CodeMirror ignores Enter in the first moment a list shows
  await press("Enter");
  await press("Escape");
  await waitFor(() => disk("Daily/2031-01-21.md").includes("## Weekly sync"), "the title taken");
  await palette("events: add headings");
  await waitFor(() => /## Weekly sync\n+## Stock check\n/.test(disk("Daily/2031-01-21.md")), `the other one added (${JSON.stringify(disk("Daily/2031-01-21.md"))})`);
});

await check("a daily template's {{meetings}}: notes taken on a meeting to come make that day's note with its headings", async () => {
  const template = disk("Templates/Daily.md");
  put("Templates/Daily.md", "# {{title}}\n\n{{meetings}}\n\n## Log\n");
  put("Daily/2031-01-27.md", "# Monday\n\n```timeline\nlayout calendar\nspan 3 days\n#cal\n```\n");
  try {
    await openFresh("2031-01-27", "2031-01-27");
    await waitFor(() => calBox("Weekly sync", "2031-01-28"), "the meeting", 8000);
    await calFocus("Weekly sync");
    await press("N");
    await waitTab("2031-01-28");
    await waitFor(() => /^# 2031-01-28\n\n## Weekly sync\n+## Stock check\n+## Log\n$/.test(disk("Daily/2031-01-28.md")), "one heading for each meeting");
  } finally {
    put("Templates/Daily.md", template);
  }
});

await check("a daily template's {{worklog}}: the day's events as a list, with lines for the gaps", async () => {
  const template = disk("Templates/Daily.md");
  put("Templates/Daily.md", "# {{title}}\n\n## Work Log\n\n{{worklog:gaps}}\n");
  put("Daily/2031-02-03.md", "# Monday\n\n```timeline\nlayout calendar\nspan 3 days\n#cal\n```\n");
  try {
    await openFresh("2031-02-03", "2031-02-03");
    await waitFor(() => calBox("Stock check", "2031-02-04"), "the meeting", 8000);
    await calFocus("Stock check");
    await press("N");
    await waitTab("2031-02-04");
    // The two meetings: 14:00 to 15:00, and 16:00 with no end.
    await waitFor(() => disk("Daily/2031-02-04.md").includes("## Work Log\n\n- 14:00 - 15:00 - Weekly sync\n- ... - ... - ...\n- 16:00 - 16:30 - Stock check\n"), "the log");
  } finally {
    put("Templates/Daily.md", template);
  }
});

await check("a section made an event: the time in its heading is offered, and written under it", async () => {
  put("Calendar/Mill plans.md", "# Plans\n\n## 14:00 Roof talk\n\nSlates.\n");
  await openFresh("Mill plans", "Mill plans");
  await editorFocused();
  await putCursor(disk("Calendar/Mill plans.md").indexOf("Slates"));
  await palette("events: make this section an event");
  await waitFor(() => page.evaluate(() => document.activeElement?.value === "14:00"), "the heading's time offered");
  await chord(["Control"], "a");
  await type("2031-01-29 14-15:30");
  await press("Enter");
  await waitFor(() => /## 14:00 Roof talk\n+```meta\n[^`]*date: 2031-01-29\n[^`]*```\n+Slates\./.test(disk("Calendar/Mill plans.md")), "its metadata");
  const text = disk("Calendar/Mill plans.md");
  assert(/startTime: "?14:00"?\n/.test(text) && /endTime: "?15:30"?\n/.test(text), text);
});

await check("a list item made an event note leaves a link; Undo puts it back", async () => {
  await openNote("Mill work", "Mill work");
  await editorFocused();
  await putCursor(disk(WORK).indexOf("Fair"));
  await palette("events: make this event a note");
  await waitFor(() => existsSync(join(vault, "Events/2031-01-15 Fair.md")), "the note");
  assert(disk("Events/2031-01-15 Fair.md").includes("endDate: 2031-01-16"), disk("Events/2031-01-15 Fair.md"));
  assert(disk(WORK).includes("- [[2031-01-15 Fair|Fair]]\n") && /tags:.*cal/s.test(disk("Events/2031-01-15 Fair.md")), disk(WORK));
  await noticeUndo("Made an event note");
  await waitFor(() => !existsSync(join(vault, "Events/2031-01-15 Fair.md")) && disk(WORK).includes("- Fair #cal [date:: 2031-01-15]"), "undone");
});

await check("the calendar opens by its commands; 1, 3, 5, w, m and a change its days, and the task editor has a time", async () => {
  await palette("timeline:calendar-week");
  await waitTab("Deadlines");
  const cols = () => page.$$eval(".pane.active .ox-deadlines .dc-col", (els) => els.length);
  await waitFor(async () => (await cols()) === 7, "a week", 8000);
  await waitFor(() => page.evaluate(() => document.activeElement?.classList.contains("ox-dcal")), "the focus");
  for (const k of ["g", "c"]) {
    await press(k);
    await waitFor(() => page.$eval(".pane.active .ox-deadlines", (v) => !v.classList.contains("dl-calendar")), `${k}: another layout`);
    assert(!(await page.$eval(".pane.active .ox-deadlines .ox-dcal", (e) => e.offsetHeight)), `${k}: the hours are gone`);
    await palette("timeline:calendar-week");
    await waitFor(async () => (await cols()) === 7 && page.evaluate(() => document.activeElement?.classList.contains("ox-dcal")), "the week again", 8000);
  }
  await press("1");
  await waitFor(async () => (await cols()) === 1, "a day");
  assert(await page.$(`.pane.active .dc-col[data-date="${TODAY}"] .dc-now`), "the line at the time it is");
  await press("3");
  await waitFor(async () => (await cols()) === 3, "3 days");
  await press("5");
  await waitFor(async () => (await cols()) === 5, "5 days");
  await press("a");
  await waitFor(async () => (await page.$$(".pane.active .dc-listday")).length === 14, "a list of two weeks");
  await press("m");
  await waitFor(() => page.$(".pane.active .ox-deadlines .dc-day"), "a month");
  await setDlFilter("#clock");
  put("Calendar/Clock.md", `# Clock\n\n- [ ] 09:00 - 10:00 wind the clock #clock [scheduled:: ${TODAY}]\n- [ ] old thing #clock [due:: ${plus(-3)}]\n`);
  await page.focus(".pane.active .ox-deadlines .ox-dcal");
  await press("t", "1");
  await waitFor(() => calBox("wind the clock", TODAY), "today's task", 8000);
  const late = await waitFor(() => page.$eval(".pane.active .dc-fold.late", (e) => e.textContent), "what is late, folded");
  assert(late.includes("1 late"), late);
  await page.click(".pane.active .dc-fold.late");
  await waitFor(() => page.$eval(".pane.active .dc-strip .dc-item.under", (e) => e.textContent.includes("3d late")), "unfolded");
  await page.evaluate(() => [...document.querySelectorAll(".pane.active .dc-item")].find((e) => e.textContent.includes("wind the clock")).click());
  await page.waitForSelector(".task-editor input.time");
  assert((await editorDesc()) === "wind the clock #clock" && (await page.$eval(".task-editor input.time", (i) => i.value)) === "09:00 - 10:00", "the time apart from the text");
  await page.focus(".task-editor input.time");
  await type("8+2h");
  await press("Enter");
  await waitFor(() => disk("Calendar/Clock.md").includes("- [ ] 08:00 - 10:00 wind the clock #clock"), "the time written");
});

await check("the sidebar's calendar marks days with events", async () => {
  put("Calendar/Today.md", `# Today\n\n- Brass band [date:: ${TODAY}] [startTime:: 19:00]\n`);
  if (!(await page.$(".cal-day"))) await palette("calendar:show");
  await waitFor(() => page.$eval(`.cal-day[data-date="${TODAY}"]`, (e) => e.classList.contains("has-events") && e.title.includes("19:00 Brass band")), "today marked", 8000);
});

await check("the calendar on a phone: a month of dots with the day below, a swipe to the next days, and a box held to drag it", async () => {
  await page.setViewport({ width: 412, height: 860, isMobile: true, hasTouch: true });
  try {
    const frame = ".pane.active .ox-deadlines .ox-dcal";
    await page.waitForSelector(frame);
    await waitFor(() => calBox("wind the clock", TODAY), "the task");
    const label = () => page.$eval(".pane.active .dl-range", (e) => e.textContent);
    const before = await label();
    const r = await page.$eval(frame, (e) => { const b = e.getBoundingClientRect(); return { x: b.x, y: b.y, w: b.width, h: b.height }; });
    const y = r.y + r.h - 40;
    await page.touchscreen.touchStart(r.x + r.w - 40, y);
    await page.touchscreen.touchMove(r.x + r.w - 140, y);
    await page.touchscreen.touchMove(r.x + 80, y);
    await page.touchscreen.touchEnd();
    await waitFor(async () => (await label()) !== before, "the next day");
    await page.click(".pane.active .dl-today");
    await waitFor(async () => (await label()) === before, "today again");
    await waitFor(() => calBox("wind the clock", TODAY), "the task again");
    await calScroll(6);
    const p = await calPoint(TODAY, "09:00");
    await page.touchscreen.touchStart(p.x, p.y);
    await sleep(500);
    await page.touchscreen.touchMove(p.x, p.y + 24);
    await page.touchscreen.touchMove(p.x, p.y + 48);
    await page.touchscreen.touchEnd();
    await waitFor(() => disk("Calendar/Clock.md").includes("- [ ] 09:00 - 11:00 wind the clock"), "an hour later");
    await page.click('.pane.active [data-span="month"]');
    await waitFor(() => page.$(".pane.active .dc-below .dc-item"), "the day's items below");
    assert((await page.$$(".pane.active .dc-day .dc-dots i")).length > 0, "dots");
  } finally {
    await backToDesktop();
  }
});

// Calendars from elsewhere (P25, phase B). 11 March 2031 is a Tuesday.
const SUB_DAY = "Daily/2031-03-11.md";
const icsText = (...events) => ["BEGIN:VCALENDAR", "VERSION:2.0", "X-WR-CALNAME:Elsewhere", ...events.flatMap((e) => ["BEGIN:VEVENT", ...e, "END:VEVENT"]), "END:VCALENDAR", ""].join("\r\n");
const icsDay = (iso) => iso.replaceAll("-", "");
const icsReview = ["UID:review", "SUMMARY:Otter review", "LOCATION:Room 4", "DESCRIPTION:Bring <b>figures</b>\\nand tea", "URL:https://example.org/meet", "DTSTART:20310304T140000", "DTEND:20310304T150000", "RRULE:FREQ=WEEKLY;BYDAY=TU"];
const icsLunch = ["UID:lunch", "SUMMARY:Otter lunch", `DTSTART:${icsDay(TODAY)}T120000`, `DTEND:${icsDay(TODAY)}T130000`];
const icsAddress = () => `http://127.0.0.1:${icsServer.address().port}/work.ics?key=otter-secret`;
const notice = (text) => waitFor(() => page.$$eval(".notice", (els, t) => els.some((e) => e.textContent.includes(t)), text), `the notice “${text}”`);
const fill = async (sel, text) => {
  await page.$eval(sel, (i) => {
    i.focus();
    i.select();
  });
  await type(text);
};
const calClick = (title, date) =>
  page.evaluate((title, date) => [...document.querySelectorAll(`.pane.active .ox-dcal ${date ? `.dc-col[data-date="${date}"] ` : ""}.dc-item`)].find((e) => e.textContent.includes(title)).click(), title, date ?? null);

await check("a calendar from elsewhere is added by its address, which stays out of the vault, and shows read-only", async () => {
  icsServed.body = icsText(icsReview, icsLunch);
  put(SUB_DAY, `# Tuesday\n\n${fence}timeline\nlayout calendar\nspan 3 days\ndescription includes otter\n${fence}\n`);
  await openFresh("2031-03-11", "2031-03-11");
  await waitFor(() => page.$('.pane.active .dc-col[data-date="2031-03-11"]'), "the calendar", 8000);
  await palette("calendars:add");
  await page.waitForSelector(".calendar-form");
  await waitFor(() => page.evaluate(() => document.activeElement?.classList.contains("cal-name")), "the name asked first");
  await type("Work");
  await fill(".calendar-form .cal-address", icsAddress().replace("/work.ics", "/sign-in"));
  await press("Enter");
  const error = await waitFor(() => page.$eval(".calendar-form .task-editor-error", (e) => e.textContent).catch(() => null), "what is wrong with it");
  assert(error.includes("web page") && !error.includes("otter-secret"), error);
  assert(!deviceToml().includes("otter-secret"), "nothing saved");
  await fill(".calendar-form .cal-address", icsAddress());
  await press("Enter");
  await waitFor(async () => !(await page.$(".calendar-form")), "saved");
  await notice("Work: 2 events");
  const box = await waitFor(() => calBox("Otter review", "2031-03-11"), "its meeting");
  assert(box.cls.includes("from-cal") && !box.cls.includes("can-move") && box.text.includes("14:00 – 15:00"), JSON.stringify(box));
  assert(deviceToml().includes("otter-secret"), "kept in this device's settings");
  assert(!disk(".ox/config.toml").includes("otter-secret") && !disk(".ox/config.toml").includes("calendars"), "not in the vault's");
  assert(existsSync(join(xdgDir, "config/ox/calendars/work.json")), "its copy is on the device");
  // Neither a drag nor a key moves it.
  await calScroll(12);
  await calDrag(await calPoint("2031-03-11", "14:20"), await calPoint("2031-03-12", "15:20"));
  await waitFor(async () => !(await page.$(".modal, .event-scope")), "nothing asked");
  await calFocus("Otter review");
  await press("L");
  await notice("which Ox only reads");
  assert(await calBox("Otter review", "2031-03-11"), "where it was");
});

await check("a subscribed meeting's details: its place and text, a section for its notes, or a note of its own", async () => {
  await calClick("Otter review", "2031-03-11");
  await page.waitForSelector(".event-details");
  const said = await page.$eval(".event-details", (e) => e.innerText);
  assert(said.includes("Room 4") && said.includes("Bring <b>figures</b>\nand tea") && said.includes("From the calendar Work"), said);
  await press("Enter");
  await waitFor(() => disk(SUB_DAY).includes("\n## Otter review\n"), "a section in the day's note");
  // An empty heading is no notes yet.
  assert(!(await calBox("Otter review", "2031-03-11")).text.includes("✎"), "no notes yet");
  put(SUB_DAY, disk(SUB_DAY).replace("## Otter review\n", "## Otter review\n\nThe otters agreed.\n"));
  await waitFor(async () => (await calBox("Otter review", "2031-03-11"))?.text.includes("✎"), "it has notes");
  // A note for the meeting picked from the days around today.
  await palette("events:from-subscription");
  await waitFor(async () => (await pickerRows()).some((r) => r.includes("12:00 · Otter lunch · Work")), "today's meeting");
  await press("Enter");
  await waitFor(async () => (await pickerRows())[0] === "An event note", "which kind");
  await press("Enter");
  const note = `Events/${TODAY} Otter lunch.md`;
  await waitFor(() => existsSync(join(vault, note)), "the note");
  await waitTab(`${TODAY} Otter lunch`);
  assert(disk(note).includes("icsUid: lunch") && /startTime: "?12:00/.test(disk(note)), disk(note));
});

await check("the Deadlines tab: a box for each calendar, a mark when it cannot be fetched, and its settings", async () => {
  await palette("timeline:calendar-day");
  await waitTab("Deadlines");
  await setDlFilter("");
  await press("Enter");
  const lunches = () => page.$$eval(".pane.active .ox-deadlines .dc-item", (els) => els.filter((e) => e.textContent.includes("Otter lunch")).map((e) => e.className));
  await waitFor(async () => (await lunches()).length === 1, "the meeting, once though it has a note", 8000);
  assert((await lunches())[0].includes("from-cal"), "by its calendar");
  await page.click('.pane.active .dl-calendars [data-cal="work"]');
  await waitFor(async () => (await lunches()).length === 0, "switched off");
  await page.click('.pane.active .dl-calendars [data-cal="work"]');
  await waitFor(async () => (await lunches()).length === 1, "and on");
  icsServed.status = 403;
  await palette("calendars:refresh");
  await notice("Work: its server refuses it");
  await waitFor(() => page.$(".pane.active .dl-cal-error"), "marked");
  assert((await lunches()).length === 1, "the copy still shows");
  icsServed.status = 200;
  icsServed.body = icsText(icsReview, icsLunch.map((l) => l.replace("T120000", "T123000")));
  await palette("calendars:refresh");
  await waitFor(async () => (await calBox("Otter lunch", TODAY))?.text.includes("12:30"), "moved there, moved here");
  assert(!(await page.$(".pane.active .dl-cal-error")), "the mark is gone");
  // Its name and colour, without its address asked again.
  await palette("calendars:edit");
  await page.waitForSelector(".calendar-form");
  assert((await page.$eval(".calendar-form .cal-address", (i) => i.value)) === "", "the address is not shown");
  await page.click('.calendar-form [aria-label="Purple"]');
  await fill(".calendar-form .cal-name", "Office");
  await press("Enter");
  await waitFor(() => page.$eval(".pane.active .dl-calendars", (e) => e.textContent.includes("Office")), "its new name");
  assert(deviceToml().includes("otter-secret") && deviceToml().includes("#8e6bbf"), "the address kept, the colour new");
});

await check("a subscribed calendar on a phone: the meeting's details and the form fit", async () => {
  await page.setViewport({ width: 412, height: 860, isMobile: true, hasTouch: true });
  const fits = (sel) =>
    page.$eval(sel, (e) => {
      const out = [e, ...e.querySelectorAll("button, input, .cal-colors")].map((x) => x.getBoundingClientRect()).filter((r) => r.width && (r.left < 0 || r.right > window.innerWidth + 0.5));
      return out.length === 0;
    });
  try {
    await waitFor(() => calBox("Otter lunch", TODAY), "the meeting", 8000);
    await calClick("Otter lunch", TODAY);
    await page.waitForSelector(".event-details");
    assert(await fits(".event-details"), "the details fit");
    if (process.env.OX_E2E_DEBUG) await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, "cal-details-phone.png") });
    await press("Escape");
    await page.evaluate(() => document.querySelector(".pane.active .ox-dcal").focus());
    await palette("calendars:edit");
    await page.waitForSelector(".calendar-form");
    assert(await fits(".calendar-form"), "the form fits");
    if (process.env.OX_E2E_DEBUG) await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, "cal-form-phone.png") });
    await press("Escape");
    await waitFor(async () => !(await page.$(".calendar-form")), "closed");
  } finally {
    await backToDesktop();
  }
  if (process.env.OX_E2E_DEBUG) await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, "cal-desktop.png") });
});

await check("a calendar taken out: its events, address and copy go, the notes stay", async () => {
  await palette("calendars:edit");
  await page.waitForSelector(".calendar-form .btn.danger");
  await page.click(".calendar-form .btn.danger");
  await waitFor(() => page.evaluate(() => [...document.querySelectorAll(".prompt button")].some((b) => b.textContent.startsWith("Take it out"))), "asked first");
  await press("Enter");
  await notice("Office taken out");
  assert(!deviceToml().includes("otter-secret") && !existsSync(join(xdgDir, "config/ox/calendars/work.json")), "nothing left on the device");
  await waitFor(() => page.$eval(".pane.active .dl-calendars", (e) => e.hidden), "no box");
  const box = await waitFor(() => calBox("Otter lunch", TODAY), "the note made of it is an event by itself");
  assert(!box.cls.includes("from-cal"), box.cls);
});

await check("an .ics file is imported into a note, with one Undo, and a note's events are exported", async () => {
  const file = join(exportDir, "Regatta.ics");
  writeFileSync(file, icsText(["UID:a", "SUMMARY:Boat race", "DTSTART:20310318T100000", "DTEND:20310318T113000", "LOCATION:Pier"], ["UID:b", "SUMMARY:Rowing", "DTSTART:20310319T180000", "RRULE:FREQ=WEEKLY;COUNT=3"], ["UID:c", "SUMMARY:Harvest feast", "DTSTART;VALUE=DATE:20311127", "RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=4TH"]));
  const run = async () => {
    const [chooser] = await Promise.all([page.waitForFileChooser(), palette("events:import-ics")]);
    await chooser.accept([file]);
    await page.waitForSelector(".ics-import");
  };
  await run();
  const said = await page.$eval(".ics-import", (e) => e.innerText);
  assert(said.includes("3 events in Regatta.ics") && said.includes("1 event repeats in a way"), said);
  await press("Enter");
  await waitFor(() => page.evaluate(() => document.activeElement?.value === "Regatta"), "the note's name");
  await press("Enter");
  await waitFor(() => existsSync(join(vault, "Regatta.md")), "the note");
  const lines = "- Boat race [date:: 2031-03-18] [startTime:: 10:00] [endTime:: 11:30] [location:: Pier]\n- Rowing [repeat:: every week on Wednesday] [date:: 2031-03-19] [startTime:: 18:00] [endRecur:: 2031-04-02]\n";
  assert(disk("Regatta.md") === `# Regatta\n\n${lines}`, disk("Regatta.md"));
  assert(disk("Events/2031-11-27 Harvest feast.md").includes("FREQ=YEARLY"), "what lines cannot say is a note");
  await waitTab("Regatta");
  await palette("events:export-ics");
  await waitFor(async () => (await pickerRows())[0] === "The events of Regatta", "what to export");
  await press("Enter");
  await notice("2 events exported");
  // The file of that name is not Ox's: it is left alone.
  assert(readFileSync(file, "utf8").includes("Harvest feast"), "the other file is as it was");
  const out = readFileSync(join(exportDir, "Regatta 2.ics"), "utf8");
  assert(out.includes("SUMMARY:Boat race\r\n") && out.includes("RRULE:FREQ=WEEKLY") && out.includes("LOCATION:Pier"), out);
  await noticeUndo("3 events imported");
  await waitFor(() => !existsSync(join(vault, "Regatta.md")) && !existsSync(join(vault, "Events/2031-11-27 Harvest feast.md")), "all of it undone");
});

// Flashcards (P24). Their notes are written here, so that no earlier check has cards to count.
const fcCard = () => page.$eval(".pane.active .fc-ask", (e) => e.innerText.replace(/\s+/g, " ").trim());
const fcLog = () => {
  const dir = join(vault, ".ox/flashcards");
  const files = existsSync(dir) ? readdirSync(dir) : [];
  assert(files.length <= 1, `one log: ${files}`);
  return files.length ? disk(`.ox/flashcards/${files[0]}`).trim().split("\n").map((l) => JSON.parse(l)) : [];
};
await check("flashcards in a note: a box with its deck and when it is due, clozes, definition lists and sound", async () => {
  // A tenth of a second of silence.
  const wav = Buffer.alloc(844);
  wav.write("RIFF", 0), wav.writeUInt32LE(836, 4), wav.write("WAVEfmt ", 8), wav.writeUInt32LE(16, 16), wav.writeUInt16LE(1, 20), wav.writeUInt16LE(1, 22);
  wav.writeUInt32LE(8000, 24), wav.writeUInt32LE(8000, 28), wav.writeUInt16LE(1, 32), wav.writeUInt16LE(8, 34), wav.write("data", 36), wav.writeUInt32LE(800, 40);
  wav.fill(128, 44);
  put("Cards/perro.wav", wav);
  put("Cards/Capitals.md", "---\ndeck: geography\n---\n# Capitals\n\n::: {.flashcard}\nWhat is the capital of **Kenya**?\n\n. . .\n\nNairobi, on the [[Athi]].\n:::\n\n::: {.flashcard #cloz22}\n[Quito]{.cloze n=1 hint=\"city\"} is the capital of [Ecuador]{.cloze n=2}.\n:::\n\nThe end.\n");
  put("Cards/Spanish.md", "---\ndeck: spanish/animals\n---\n# Spanish\n\n::: {.flashcards .both}\nperro\n:   dog\n\n    ![[perro.wav]]\n\n[gato]{#gato22}\n:   cat\n:::\n\nA term\n:   and its *definition*, H<sub>2</sub>O\n\nThe end.\n");
  // The check before this one ends on a phone: the page loads again for the desktop.
  await page.waitForSelector(".app:not(.phone) .pane.active");
  await openFresh("Capitals", "Capitals");
  const box = await waitFor(() => page.$eval(".pane.active .fc-card", (e) => e.innerText.includes("Nairobi") && e.innerText.includes("geography") && e.innerText), "the card's box", 8000);
  if (process.env.OX_E2E_DEBUG) await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, "fc-note.png") });
  assert(!box.includes(":::") && !box.includes(". . .") && box.includes("new"), box);
  assert((await page.$$(".pane.active .fc-card hr")).length === 1, "one line between question and answer");
  assert((await page.$$eval(".pane.active .cm-ox-span-cloze", (e) => e.map((x) => x.textContent).join())) === "Quito,Ecuador", "the clozes, without their marks");
  await openFresh("Spanish", "Spanish");
  await waitFor(() => page.$eval(".pane.active .fc-card .fc-card-due", (e) => e.textContent === "2 new"), "a list's cards");
  await waitFor(() => page.$eval(".pane.active .fc-card audio", (e) => e.src.startsWith("blob:") && e.duration > 0), "the sound");
  const term = await page.evaluate(() => [...document.querySelectorAll(".pane.active .cm-ox-term")].map((e) => [e.textContent, getComputedStyle(e).fontWeight]));
  assert(JSON.stringify(term) === '[["perro","600"],["gato","600"],["A term","600"]]', JSON.stringify(term));
  assert(await page.evaluate(() => [...document.querySelectorAll(".pane.active .cm-ox-definition")].some((e) => e.textContent === "and its definition, H2O")), "a definition outside a card, without its colon");
  if (process.env.OX_E2E_DEBUG) await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, "fc-list.png") });
  await heightsAgree("cards");
});

await check("commands write flashcards: a new one, a cloze, a list, and a new ID for a copy", async () => {
  put("Cards/Drafts.md", "# Drafts\n\nThe Nile is long.\n\n- uno: one\n- dos: two\n\n::: {.flashcard #gato22}\nq\n. . .\na\n:::\n");
  await openFresh("Drafts", "Drafts");
  await ex("3");
  await type("0w");
  await ex("ox flashcard:cloze");
  await waitFor(() => /::: \{\.flashcard #[a-z][a-z2-9]{5}\}\nThe \[Nile\]\{\.cloze n=1\} is long\.\n:::\n\n- uno/.test(disk("Cards/Drafts.md")), "the paragraph as a cloze card");
  await ex("7");
  await type("Vj");
  await chord(["Control"], "p");
  await page.waitForSelector(".picker-input");
  await type("Flashcards from the selected list");
  await press("Enter");
  await waitFor(() => disk("Cards/Drafts.md").includes("\n\n::: {.flashcards}\nuno\n:   one\n\ndos\n:   two\n:::\n\n::: {.flashcard #gato22}"), "the list as cards");
  await ex("$");
  await ex("ox flashcard:new");
  await waitFor(() => page.evaluate(() => document.querySelector(".pane.active .cm-content").innerText.includes(". . .")), "a new card");
  await type("iWhy?");
  await press("Escape");
  await waitFor(() => /\n::: \{\.flashcard #[a-z][a-z2-9]{5}\}\nWhy\?\n\n\. \. \.\n\n\n:::\s*$/.test(disk("Cards/Drafts.md")), "the question typed in it");
  // `gato22` is in Spanish.md too, and Drafts.md comes first: the one there is marked.
  await openFresh("Spanish", "Spanish");
  await waitFor(() => page.$eval(".pane.active .fc-card-due", (e) => e.textContent.includes("used twice")), "the repeated ID");
  const line = disk("Cards/Spanish.md").split("\n").findIndex((l) => l.includes("gato22")) + 1;
  await ex(String(line));
  await ex("ox flashcard:new-id");
  await waitFor(() => /\[gato\]\{#(?!gato22)[a-z][a-z2-9]{5}\}/.test(disk("Cards/Spanish.md")), "its own ID");
  await waitFor(() => disk("Cards/Drafts.md").includes("#gato22"), "the other is left");
});

await check("a review: the answer on Space, grades, undo, burying, and progress in .ox only", async () => {
  const before = disk("Cards/Capitals.md");
  await palette("Flashcards: decks");
  await page.waitForSelector(".pane.active .fc-decks");
  const row = (n) => page.evaluate((n) => [...document.querySelectorAll(".pane.active .fc-deck")].find((r) => r.children[1].textContent === n)?.innerText.trim().split(/\s+/).slice(1).join(" "), n);
  // One of a card's asks a day: three cards in the deck, of which two notes' worth are new.
  await waitFor(async () => (await row("geography")) === "0 0 2 3", "geography's counts").catch(async (e) => { throw new Error(`${e.message}: ${await row("geography")}`); });
  assert((await row("animals")) === "0 0 2 4", `under spanish: ${await row("animals")}`);
  await waitFor(() => page.evaluate(() => document.activeElement?.classList.contains("fc-page")), "the keyboard");
  while ((await page.$eval(".pane.active .fc-deck.at .fc-deck-name", (e) => e.textContent)) !== "geography") await press("j");
  await press("Enter");
  await waitFor(async () => (await fcCard()).includes("capital of Kenya?"), "the question");
  assert(!(await fcCard()).includes("Nairobi"), "no answer yet");
  await press("3");
  assert(fcLog().length === 0, "no grade before the answer");
  await press("Space");
  await waitFor(async () => (await fcCard()).includes("Nairobi, on the Athi."), "the answer");
  const grades = await page.$$eval(".pane.active .fc-grade", (e) => e.map((x) => x.innerText.replace(/\s+/g, " ")));
  assert(grades[0].startsWith("Again 1 1 min") && /^Easy 4 \d+ d$/.test(grades[3]), grades.join("|"));
  await press("4");
  await waitFor(async () => (await fcCard()).includes("city is the capital of Ecuador."), "a cloze, with its hint");
  const text = disk("Cards/Capitals.md");
  const id = /\{\.flashcard #([a-z][a-z2-9]{5})\}\nWhat/.exec(text)?.[1];
  assert(id && text === before.replace("{.flashcard}", `{.flashcard #${id}}`), "only the ID is written to the note");
  await waitFor(() => fcLog().length === 1 && fcLog()[0].c === id && fcLog()[0].g === 4, "the log");
  await press("u");
  await waitFor(async () => (await fcCard()).includes("capital of Kenya?"), "undone, asked again");
  await press("Space", "4");
  await waitFor(async () => (await fcCard()).includes("city is the capital"), "the cloze again");
  await press("b");
  await waitFor(async () => (await fcCard()).includes("Quito is the capital of …"), "its other cloze");
  await press("Space");
  await waitFor(() => page.$eval(".pane.active .fc-back .cm-ox-span-cloze-shown", (e) => e.textContent === "Ecuador"), "the word left out");
  await press("Space");
  // Being learnt, it is all that is left: asked again before its ten minutes.
  await waitFor(async () => (await fcCard()).includes("Quito is the capital of …") && fcLog().length === 5, "learning");
  await press("Space", "3");
  await waitFor(() => page.$(".pane.active .fc-end"), "the end");
  await press("Escape");
  await waitFor(async () => (await row("geography")) === "0 0 0 3", "nothing left");
  assert(/^1 /.test(await page.$eval(".pane.active .fc-aside summary", (e) => e.textContent.replace(/\D+/g, "") + " ")), "one set aside");
  // The box in the note says when.
  await openFresh("Capitals", "Capitals");
  await waitFor(() => page.$eval(".pane.active .fc-card-due", (e) => /^in \d+ d$/.test(e.textContent)), "when it is due");
});

await check("cramming changes nothing, the statistics count, and a review goes on after a reload", async () => {
  const n = fcLog().length;
  await palette("Flashcards: decks");
  await page.waitForSelector(".pane.active .fc-decks");
  await waitFor(() => page.evaluate(() => document.activeElement?.classList.contains("fc-page")), "the keyboard");
  while ((await page.$eval(".pane.active .fc-deck.at .fc-deck-name", (e) => e.textContent)) !== "geography") await press((await page.$eval(".pane.active .fc-deck.at", (e) => e.sectionRowIndex)) > 1 ? "k" : "j");
  await press("c");
  await waitFor(() => page.$eval(".pane.active .fc-left", (e) => e.textContent === "Cramming: 3 left"), "three cards");
  for (let i = 2; i >= 0; i--) {
    await press("Space", "3");
    await waitFor(() => page.$eval(".pane.active .fc-left", (e, i) => e.textContent === `Cramming: ${i} left`, i), `${i} left`);
  }
  assert(fcLog().length === n, "nothing in the log");
  await press("Escape", "t");
  await waitFor(() => page.$eval(".pane.active .fc-stats", (e) => e.innerText.includes("1\nday in a row")), "the streak");
  const today = await page.$$eval(".pane.active .fc-chart", (e) => [...e[0].querySelectorAll(".fc-bar")].pop().title);
  assert(/: 3 reviews \(2 good, 1 easy\)$/.test(today), today);
  if (process.env.OX_E2E_DEBUG) await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, "fc-stats.png") });
  await palette("Review flashcards");
  await waitFor(() => fcCard(), "a card");
  const was = await fcCard();
  // The layout is saved a moment after a change.
  await waitFor(() => disk(".ox/workspace.json").includes('"review"'), "the layout saved");
  await page.reload();
  await waitFor(async () => (await fcCard()) === was, "the same card after a reload", 8000);
});

await check("flashcards on a phone: a tap shows the answer, large grades below, a swipe, and back leaves", async () => {
  await page.setViewport({ width: 412, height: 860, isMobile: true, hasTouch: true });
  try {
    await waitFor(() => page.$(".fc.phone .fc-ask"), "the phone's review", 8000);
    const n = fcLog().length;
    await page.tap(".fc-ask");
    await page.waitForSelector(".fc-grade-3");
    const g = await page.$$eval(".fc-grade", (e) => e.map((x) => x.getBoundingClientRect()).map((r) => [r.left, r.right, r.bottom, r.height]));
    assert(g.length === 4 && g.every(([l, r, b, h]) => l >= 0 && r <= 412 && b <= 860 && b > 700 && h >= 60), JSON.stringify(g));
    if (process.env.OX_E2E_DEBUG) await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, "fc-phone.png") });
    const swipe = async (from, to) => {
      await page.touchscreen.touchStart(from, 400);
      await page.touchscreen.touchMove((from + to) / 2, 402);
      await page.touchscreen.touchMove(to, 404);
      await page.touchscreen.touchEnd();
    };
    await swipe(320, 100);
    await sleep(300);
    assert(fcLog().length === n, "swiping is off until it is switched on");
    put(".ox/config.toml", `${existsSync(join(vault, ".ox/config.toml")) ? disk(".ox/config.toml") : ""}\n[plugins.flashcards]\nswipe = true\n`);
    await page.waitForSelector(".fc-ask.swipe");
    await waitFor(async () => {
      if (fcLog().length === n + 1) return true;
      if (!(await page.$(".fc-grade-3"))) await page.tap(".fc-ask");
      await swipe(100, 320);
      await sleep(300);
      return fcLog().length === n + 1;
    }, "a swipe to the right", 8000).catch(async (e) => { if (process.env.OX_E2E_DEBUG) await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, "fc-swipe.png") }); throw e; });
    assert(fcLog().pop().g === 3, "is Good");
    await page.goBack({ waitUntil: "load", timeout: 500 }).catch(() => {});
    await waitFor(() => page.$(".fc.phone .fc-decks"), "back to the decks");
    if (process.env.OX_E2E_DEBUG) await page.screenshot({ path: join(process.env.OX_E2E_DEBUG, "fc-decks.png") });
  } finally {
    await page.setViewport({ width: 1400, height: 900 });
  }
  await waitFor(async () => !(await page.$(".app.phone")), "the desktop layout again");
});

// The app's welcome screen (P27): the page as the app has it, with no vault open. A stand-in for
// the shell answers `app.*` and `setup.*`; everything else goes to `ox serve`.
async function welcome(answers, size = { width: 412, height: 860, isMobile: true, hasTouch: true }) {
  const context = await browser.createBrowserContext();
  const p = await context.newPage();
  p.on("pageerror", (e) => pageErrors.push(`${e.message} (welcome screen, during: ${currentTest})`));
  await p.setViewport(size);
  await p.evaluateOnNewDocument(
    (url, given) => {
      if (window.top !== window) return;
      const calls = (window.__calls = []);
      const turns = {};
      let opened = null;
      const ws = new WebSocket(url);
      const ready = new Promise((r) => ws.addEventListener("open", r));
      const waiting = new Map();
      let n = 0;
      ws.addEventListener("message", (m) => {
        const d = JSON.parse(m.data);
        waiting.get(d.id)?.(d);
      });
      const serve = async (method, params) => {
        await ready;
        const id = ++n;
        const d = await new Promise((r) => {
          waiting.set(id, r);
          ws.send(JSON.stringify({ id, method, params }));
        });
        if (d.error) throw d.error;
        return d.result;
      };
      window.__TAURI_INTERNALS__ = {
        transformCallback: () => 0,
        invoke: async (cmd, a) => {
          if (cmd !== "rpc") return 0;
          const { method, params } = a;
          calls.push([method, params]);
          if (method === "app.status") return { platform: "android", mobile: true, vault: opened, remembered: null, start: "/storage/emulated/0", storage: true, error: null };
          if (method === "app.dirs") return { path: params.path, parent: "/storage", dirs: ["Documents", "Music"], vault_like: false };
          if (method === "app.open") return void (opened = params.path);
          if (method === "app.pending_capture") return { shared: [], open: false, review: false };
          if (method === "app.pending_cards") return { cards: false };
          if (method.startsWith("app.") || method === "config.set" || method === "workspace.save") return {};
          if (given[method]) {
            // One answer after another; the last one stays.
            const i = (turns[method] = (turns[method] ?? -1) + 1);
            const r = given[method][Math.min(i, given[method].length - 1)];
            if (r?.wait) await new Promise((done) => setTimeout(done, r.wait));
            if (r?.fail) throw r.fail;
            return r?.value ?? r;
          }
          const result = await serve(method, params);
          // Earlier checks switch the plugin on in the shared vault: here each check says.
          if (method === "vault.info") result.config.plugins.git = { ...result.config.plugins.git, enabled: !!window.__gitOn };
          return result;
        },
      };
    },
    `ws://127.0.0.1:${PORT}/ws?token=e2e`,
    answers,
  );
  await p.goto(`http://127.0.0.1:${PORT}/`);
  await p.waitForSelector(".vc-setup");
  const button = async (text) => {
    const h = await p.evaluateHandle((t) => [...document.querySelectorAll("button")].filter((b) => !b.disabled && b.textContent.includes(t)).pop(), text);
    assert(h.asElement(), `no button ${text}`);
    await h.asElement().evaluate((b) => b.scrollIntoView({ block: "center" }));
    await h.asElement().click();
  };
  const field = async (label, text) => {
    const h = await p.evaluateHandle((l) => [...document.querySelectorAll(".setup-field")].find((f) => f.querySelector(".setup-name")?.textContent === l)?.querySelector("input"), label);
    assert(h.asElement(), `no field ${label}`);
    if (text !== undefined) {
      await h.asElement().evaluate((i) => i.select());
      await h.asElement().type(text);
    }
    return h.asElement().evaluate((i) => i.value);
  };
  const calls = (m) => p.evaluate((x) => window.__calls.filter((c) => c[0] === x).map((c) => c[1]), m);
  const shot = async (name) => {
    if (process.env.OX_E2E_DEBUG) await p.screenshot({ path: join(process.env.OX_E2E_DEBUG, `${name}.png`) });
  };
  return { p, button, field, calls, shot, close: () => context.close() };
}

await check("the welcome screen clones over SSH: the key, the server accepted, progress, and the vault opens with the plugin on", async () => {
  const server = (state) => ({ server: "example.org", fingerprint: "SHA256:abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG", state });
  const w = await welcome({
    "setup.git": [{ program: false, library: true }],
    "setup.ssh_key": [{ public: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIexample Ox" }],
    "setup.ssh_server": [server("new"), server("known")],
    "setup.ssh_trust": [{}],
    "setup.clone_progress": [{ phase: "receive", done: 1, total: 4, bytes: 1500000 }],
    "setup.clone": [{ fail: { code: "auth", message: "example.org does not accept this key (git:ssh shows it)" } }, { wait: 1200, value: { path: "/storage/emulated/0/Documents/notes" } }],
  });
  try {
    await w.shot("welcome");
    await w.button("Clone with Git");
    await w.p.waitForSelector(".setup-dialog");
    await w.field("The repository's address", "git@example.org:me/notes.git");
    await w.p.waitForFunction(() => document.querySelector(".setup-key")?.value.startsWith("ssh-ed25519 "));
    assert((await w.field("The new folder's name")) === "notes", "named after the repository");
    assert((await w.field("Clone into")) === "/storage/emulated/0/Documents", "into Documents");
    assert(!(await w.p.evaluate(() => document.body.textContent.includes("Access token"))), "no token over SSH");
    await w.field("Your name", "Ann Lee");
    await w.button("Clone");
    await w.p.waitForSelector(".setup-server code");
    assert((await w.calls("setup.clone")).length === 0 && (await w.calls("setup.ssh_trust")).length === 0, "nothing before the server is accepted");
    await w.shot("welcome-ssh");
    await w.button("Accept and clone");
    // What went wrong is said, without pointing at a command that cannot be run here.
    await w.p.waitForFunction(() => document.querySelector(".setup-dialog .vc-error")?.textContent === "example.org does not accept this key");
    assert((await w.calls("setup.ssh_trust"))[0].fingerprint === server("new").fingerprint, "the fingerprint shown is the one accepted");
    await w.button("Clone");
    await w.p.waitForFunction(() => document.querySelector(".setup-progress")?.textContent.includes("Receiving: 25% (1.5 MB)"));
    await w.p.waitForSelector(".app", { timeout: 15000 });
    assert((await w.calls("app.open"))[0].path === "/storage/emulated/0/Documents/notes", "the clone is opened");
    const set = (await w.calls("config.set"))[0].values;
    assert(JSON.stringify(set) === JSON.stringify({ "plugins.git.enabled": true, "plugins.git.author_name": "Ann Lee" }), JSON.stringify(set));
  } finally {
    await w.close();
  }
});

await check("the welcome screen refuses a server whose key changed, asks for a token over https, and Back closes the dialog", async () => {
  const w = await welcome({
    "setup.git": [{ program: false, library: true }],
    "setup.ssh_key": [{ public: "ssh-ed25519 AAAA Ox" }],
    "setup.ssh_server": [{ server: "example.org", fingerprint: "SHA256:other", state: "changed" }],
    "setup.clone": [{ fail: { code: "network", message: "Could not reach the remote" } }],
  });
  try {
    await w.button("Clone with Git");
    await w.p.waitForSelector(".setup-dialog");
    await w.field("The repository's address", "git@example.org:me/notes.git");
    await w.button("Clone");
    await w.p.waitForSelector(".setup-server.changed");
    await w.shot("welcome-changed");
    assert(await w.p.$eval(".setup-dialog button[type=submit]", (b) => b.disabled), "it cannot go on");
    await w.field("The repository's address", "https://example.org/me/notes.git");
    await w.field("User name", "ann");
    await w.field("Access token", "t0ken");
    await w.button("Clone");
    await w.p.waitForSelector(".setup-dialog .vc-error");
    const c = (await w.calls("setup.clone"))[0];
    assert(c.token === "t0ken" && c.username === "ann" && c.url.startsWith("https:"), JSON.stringify(c));
    await w.p.evaluate(() => history.back());
    await w.p.waitForFunction(() => !document.querySelector(".setup-dialog"));
    assert(await w.p.$(".vault-chooser"), "the welcome screen is still there");
  } finally {
    await w.close();
  }
});

await check("the welcome screen finds the vault among Syncthing's folders", async () => {
  const folder = (id, more) => ({ id, label: id, path: `/storage/emulated/0/${id}`, paused: false, readable: true, vault_like: false, inside: [], ...more });
  const w = await welcome({
    "setup.syncthing": [
      { fail: { code: "unauthorized", message: "Syncthing refused the API key" } },
      { address: "https://127.0.0.1:8384", folders: [folder("Photos", { readable: false }), folder("Sync", { inside: ["/storage/emulated/0/Sync/notes"] })] },
    ],
  });
  try {
    await w.button("Set up Syncthing");
    await w.p.waitForSelector(".setup-dialog");
    await w.field("API key", "wrong");
    await w.button("Find the folders");
    await w.p.waitForSelector(".setup-dialog .vc-error");
    await w.field("API key", "k3y");
    await w.button("Find the folders");
    await w.p.waitForSelector(".setup-folder");
    await w.shot("welcome-syncthing");
    assert(await w.p.$eval(".setup-folder", (b) => b.disabled), "a folder that cannot be read cannot be chosen");
    await w.button("Sync / notes");
    await w.p.waitForSelector(".app", { timeout: 15000 });
    assert((await w.calls("app.open"))[0].path === "/storage/emulated/0/Sync/notes", "the vault inside the folder");
    const values = (await w.calls("config.set"))[0]?.values ?? {};
    assert(values["plugins.syncthing.api_key"] === "k3y" && values["plugins.syncthing.address"] === "https://127.0.0.1:8384", JSON.stringify(values));
  } finally {
    await w.close();
  }
});

await check("git:ssh shows the key and accepts the server of an open vault's remote", async () => {
  const server = (state) => ({ server: "example.org", fingerprint: "SHA256:abc", state });
  const w = await welcome(
    {
      "setup.ssh_key": [{ public: "ssh-ed25519 AAAA Ox" }],
      "setup.ssh_server": [server("new"), server("known")],
      "setup.ssh_trust": [{}],
      "git.status": [{ repos: [{ folder: "", name: "notes", listed: false, auto: { every: 0, on_start: false, when_hidden: false }, running: null, last: null, pending_push: false, problem: null, backend: "library", branch: "main", changes: [], conflicts: [], has_remote: true, ssh: "git@example.org:me/notes.git" }] }],
    },
    { width: 1400, height: 900 },
  );
  try {
    await w.p.evaluate(() => (window.__gitOn = true));
    await w.button("Open this folder");
    await w.p.waitForSelector(".app", { timeout: 15000 });
    await w.p.keyboard.down("Control");
    await w.p.keyboard.press("p");
    await w.p.keyboard.up("Control");
    await w.p.waitForSelector(".picker-input");
    await w.p.keyboard.type("this device's SSH key");
    await w.p.waitForFunction(() => document.querySelector(".picker")?.textContent.includes("SSH key and the server"));
    await w.p.keyboard.press("Enter");
    await w.p.waitForSelector(".setup-server code");
    await w.shot("git-ssh");
    await w.button("Accept this server");
    await w.p.waitForFunction(() => document.querySelector(".setup-server")?.textContent.includes("is accepted"));
    assert((await w.calls("setup.ssh_trust"))[0].url === "git@example.org:me/notes.git", "the remote's server");
    await w.p.keyboard.press("Escape");
    await w.p.waitForFunction(() => !document.querySelector(".setup-server"));
  } finally {
    await w.close();
  }
});

await check("no errors in the page", async () => {
  const errors = pageErrors.filter((e) => !e.includes("frame is sandboxed")); // the sandbox blocking scripts is expected
  assert(errors.length === 0, errors.join("\n"));
});

// ---------------------------------------------------------------------------------------------

if (process.env.OX_E2E_SCREENSHOT) await page.screenshot({ path: process.env.OX_E2E_SCREENSHOT });
await browser.close();
server.kill();
ollama.close();
tsa.close();
syncthing.close();
github.close();
icsServer.close();
rmSync(exportDir, { recursive: true, force: true });
rmSync(quartoDir, { recursive: true, force: true });
rmSync(xdgDir, { recursive: true, force: true });
rmSync(gitDir, { recursive: true, force: true });
rmSync(jupyterDir, { recursive: true, force: true });
if (!process.env.OX_E2E_KEEP) rmSync(vault, { recursive: true, force: true });
log(`\n${passes} passed, ${failures} failed`);
process.exit(failures ? 1 : 0);
