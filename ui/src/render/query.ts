// Rendering `query` blocks: tables, lists, task lists, and VIEW scripts in a sandbox.

import { api, RpcError } from "../api";
import { onIndexChange } from "../bus";
import type { QueryResult } from "../types";
import { createFrame, hash, releaseFrame } from "./frames";
import { host } from "./host";
import { escapeHtml, inlineHtml } from "./inline";
import { errorBox, taskItem, wireLinks } from "./tasks";

function valueHtml(v: unknown): string {
  if (v == null) return "";
  if (typeof v === "boolean") return v ? "✓" : "✗";
  if (typeof v === "number") return String(v);
  if (typeof v === "string") return inlineHtml(v);
  if (Array.isArray(v)) return v.map(valueHtml).join(", ");
  const o = v as Record<string, unknown>;
  if ("$date" in o) return escapeHtml(String(o.$date));
  if ("$dur" in o) return escapeHtml(String(o.$dur));
  if ("$link" in o) return `<a class="ox-link" data-open-path="${escapeHtml(String(o.$link))}">${escapeHtml(String(o.display ?? o.$link))}</a>`;
  return `<code>${escapeHtml(JSON.stringify(o))}</code>`;
}

function keyText(v: unknown): string {
  const h = valueHtml(v);
  return h || "—";
}

function drawResult(el: HTMLElement, r: QueryResult) {
  el.replaceChildren();
  for (const g of r.groups) {
    if (g.key !== undefined && g.key !== null) {
      const h = document.createElement("h4");
      h.className = "ox-group";
      h.innerHTML = keyText(g.key);
      el.append(h);
    }
    if (r.kind === "task") {
      const ul = document.createElement("ul");
      ul.className = "ox-task-list";
      for (const row of g.rows) if (row.task) ul.append(taskItem(row.task, new Set()));
      el.append(ul);
    } else if (r.kind === "list") {
      const ul = document.createElement("ul");
      ul.className = "ox-query-list";
      for (const row of g.rows) {
        const li = document.createElement("li");
        li.innerHTML = row.cells.map(valueHtml).join(": ");
        ul.append(li);
      }
      el.append(ul);
    } else {
      const table = document.createElement("table");
      table.className = "ox-table";
      table.innerHTML =
        `<thead><tr>${r.columns.map((c) => `<th>${escapeHtml(c)}</th>`).join("")}</tr></thead>` +
        `<tbody>${g.rows.map((row) => `<tr>${row.cells.map((c) => `<td>${valueHtml(c)}</td>`).join("")}</tr>`).join("")}</tbody>`;
      el.append(table);
    }
  }
  const c = document.createElement("div");
  c.className = "ox-query-count";
  c.textContent = `${r.count} result${r.count === 1 ? "" : "s"}`;
  el.append(c);
}

const THEME_VARS = ["--bg", "--bg-alt", "--bg-elevated", "--bg-hover", "--border", "--text", "--muted", "--faint", "--accent", "--accent-soft", "--link", "--danger", "--warn", "--ok", "--font-ui", "--font-mono", "--code-bg", "--selection"];

/** Colours for frames made while exporting (the light theme's, whatever is on screen). */
let frameTheme: Record<string, string> | null = null;
export function setFrameTheme(vars: Record<string, string> | null) {
  frameTheme = vars;
}

/** CSS for view frames: Ox's colours, plus Obsidian's variable names so ported scripts work. */
function themeHead(): string {
  const cs = getComputedStyle(document.documentElement);
  const vars = THEME_VARS.map((v) => `${v}:${frameTheme?.[v] ?? cs.getPropertyValue(v)};`).join("");
  const scheme = frameTheme ? "light" : document.documentElement.dataset.theme === "dark" ? "dark" : "light";
  return `<meta charset="utf-8"><style>:root{${vars}color-scheme:${scheme};
--text-normal:var(--text);--text-muted:var(--muted);--text-faint:var(--faint);--text-accent:var(--accent);
--background-primary:var(--bg);--background-secondary:var(--bg-alt);--background-modifier-border:var(--border);
--interactive-accent:var(--accent);--color-red:#e5484d;--color-orange:#f76b15;--color-yellow:#e2a336;--color-green:#30a46c;--color-blue:#3e63dd;--color-purple:#8e4ec6;
--font-ui-smaller:12px;--font-ui-small:13px}
html,body{margin:0;background:transparent;color:var(--text);font:13px/1.45 var(--font-ui)}a{color:var(--link)}
.ox-error{color:var(--danger);white-space:pre-wrap;font:12px var(--font-mono)}</style>`;
}

/** Today in local time (toISOString would give the UTC date, a day off in the evening). */
function localToday(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

const json = (v: unknown) => JSON.stringify(v).replace(/</g, "\\u003c").replace(/\u2028/g, "\\u2028").replace(/\u2029/g, "\\u2029");

/** The `ox` object a VIEW script sees, then the script itself. */
function viewScript(frameId: string, r: QueryResult, code: string): string {
  const rows = r.groups.flatMap((g) => g.rows);
  const runtime = `
const __id = ${json(frameId)};
const __post = (m) => parent.postMessage(Object.assign({ oxFrame: __id }, m), "*");
const __day = (s) => { if (!s) return null; if (s instanceof Date) return s; if (typeof s === "object") s = s.$date; if (typeof s !== "string") return null; const [y, m, d] = s.slice(0, 10).split("-").map(Number); return new Date(y, m - 1, d); };
window.ox = {
  result: ${json(r)},
  rows: ${json(rows)},
  tasks: ${json(rows.filter((x) => x.task).map((x) => x.task))},
  this: ${json(r.this)},
  today: ${json(localToday())},
  root: document.getElementById("root"),
  open: (path, line) => __post({ action: "open", path, line }),
  toggle: (t) => __post({ action: "toggle", path: t.path, line: t.line, raw: t.raw }),
  edit: (t) => __post({ action: "edit", path: t.path, line: t.line, raw: t.raw }),
  search: (q) => __post({ action: "search", q }),
  date: __day,
  days: (a, b) => Math.round((__day(b) - __day(a)) / 86400000),
  addDays: (d, n) => { const x = new Date(__day(d)); x.setDate(x.getDate() + n); return x; },
  iso: (d) => { d = __day(d); return d ? d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0") : null; },
  css: (text) => { const s = document.createElement("style"); s.textContent = text; document.head.append(s); },
  el: (tag, attrs, ...kids) => { const e = document.createElement(tag); for (const [k, v] of Object.entries(attrs || {})) { if (k === "class") e.className = v; else if (k === "style" && typeof v === "object") Object.assign(e.style, v); else if (k.startsWith("on")) e.addEventListener(k.slice(2), v); else e.setAttribute(k, v); } for (const c of kids.flat()) if (c != null) e.append(c instanceof Node ? c : String(c)); return e; },
  clean: (s) => String(s || "").replace(/\\s\\^[\\w-]+\\s*$/, "").replace(/[📅⏳🛫➕✅❌]\\uFE0F?\\s*\\d{4}-\\d{2}-\\d{2}/gu, "").replace(/[⏳🛫]\\uFE0F?\\s*(?:due|scheduled|start)\\s*[+-]\\s*\\d{1,4}\\s*(?:days?|d|weeks?|w)\\b/giu, "").replace(/🔁[^📅⏳🛫➕✅❌🆔⛔🔺⏫🔼🔽⏬]*/gu, "").replace(/\\[\\[(?:[^\\]|]*\\|)?([^\\]]+)\\]\\]/g, "$1").replace(/\\[([^\\]]+)\\]\\([^)]*\\)/g, "$1").replace(/[\\[(][\\w\\s-]+::[^\\])]*[\\])]/g, "").replace(/\\s+/g, " ").trim(),
};
(async (ox) => { try { const __r = await (async function (ox) {\n${code.replace(/<\/script/gi, "<\\/script")}\n})(ox); if (typeof __r === "string") ox.root.innerHTML = __r; else if (__r instanceof Node) ox.root.append(__r); } catch (e) { const p = document.createElement("pre"); p.className = "ox-error"; p.textContent = "View script error: " + (e && e.stack || e); ox.root.append(p); } })(window.ox);
`;
  return `<script>${runtime}</script>`;
}

function viewFrame(el: HTMLElement, r: QueryResult, path: string): () => void {
  const prevHeight = el.getBoundingClientRect().height;
  const key = `view:${path}:${hash(r.view ?? "")}`;
  const f = createFrame(`<div id="root"></div>`, { scripts: true, autoHeight: true, head: themeHead(), tail: (id) => viewScript(id, r, r.view ?? ""), key });
  f.classList.add("ox-view-frame");
  if (prevHeight > 40) f.style.height = `${prevHeight}px`;
  f.addEventListener("ox-frame-action", (ev) => {
    const d = (ev as CustomEvent).detail;
    const fail = (e: unknown) => host.notify(e instanceof RpcError && e.code === "conflict" ? "That task changed; try again." : `Not updated: ${(e as Error).message}`, "warn");
    if (d.action === "open" && typeof d.path === "string") host.open(d.path, { line: typeof d.line === "number" ? d.line : undefined });
    if (d.action === "toggle") api.tasksToggle(d.path, d.line, d.raw).catch(fail);
    if (d.action === "search" && typeof d.q === "string") host.search(d.q);
    if (d.action === "edit") {
      const indent = /^[\s>]*/.exec(d.raw)![0];
      void host.prompt("Edit task", d.raw.slice(indent.length)).then((v) => {
        if (v != null && v !== d.raw.slice(indent.length)) api.tasksUpdate(d.path, d.line, d.raw, indent + v).catch(fail);
      });
    }
  });
  el.replaceChildren(f);
  return () => releaseFrame(f);
}

/** A live `query` block. Returns a disposer. */
export function renderQueryBlock(el: HTMLElement, source: string, path: string): () => void {
  el.classList.add("ox-query-block");
  wireLinks(el, () => path);
  let seq = 0;
  let disposed = false;
  let disposeView: (() => void) | null = null;
  let lastJson = "";
  const run = async () => {
    const my = ++seq;
    try {
      const r = await api.queryRun(source, path || null);
      if (disposed || my !== seq) return;
      const { ms: _ms, ...rest } = r;
      const j = JSON.stringify(rest);
      if (j === lastJson) return;
      lastJson = j;
      disposeView?.();
      disposeView = null;
      if (r.errors.length) el.replaceChildren(errorBox(r.errors));
      else if (r.view) disposeView = viewFrame(el, r, path);
      else drawResult(el, r);
    } catch (e) {
      if (!disposed) el.replaceChildren(errorBox([(e as Error).message]));
    }
  };
  el.textContent = "Running query…";
  void run();
  const off = onIndexChange(run);
  return () => {
    disposed = true;
    off();
    disposeView?.();
  };
}
