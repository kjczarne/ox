// Rendering task lists: `tasks` blocks, TASK queries and query views share these.

import { api, RpcError } from "../api";
import { onIndexChange } from "../bus";
import { urlHandlerFor } from "../editor/pluginext";
import type { ChildOut, TaskOut, TasksResult } from "../types";
import { colorOf, initials } from "../people";
import { config } from "../state";
import { withoutFields } from "../plugins/team/model";
import { host } from "./host";
import { parseDateInput, remindLabel } from "./dateinput";
import { escapeHtml, inlineHtml } from "./inline";
import { linkMenuItems, type MenuLink } from "./linkmenu";
import { popupMenu } from "./menu";

const PRIORITY_ICON: Record<string, string> = { highest: "🔺", high: "⏫", medium: "🔼", low: "🔽", lowest: "⏬" };
const DATE_FIELDS: [keyof TaskOut, string, string][] = [
  ["start", "🛫", "start date"],
  ["scheduled", "⏳", "scheduled date"],
  ["due", "📅", "due date"],
  ["created", "➕", "created date"],
  ["done", "✅", "done date"],
  ["cancelled", "❌", "cancelled date"],
];

/** Click handling for rendered links, tags and the like inside `root`, and the links' right-click
 * menu (`menu: false` where what holds the links has a menu of its own). */
export function wireLinks(root: HTMLElement, from: () => string, opts: { menu?: boolean } = {}) {
  // The middle button opens a new tab (and must not scroll or paste).
  root.addEventListener("mousedown", (e) => {
    if (e.button === 1 && (e.target as HTMLElement).closest("a.ox-link, [data-open-path]")) e.preventDefault();
  });
  root.addEventListener("auxclick", (e) => {
    if (e.button === 1) follow(e);
  });
  root.addEventListener("click", (e) => follow(e));
  if (opts.menu !== false)
    root.addEventListener("contextmenu", (e) => {
      const el = (e.target as HTMLElement).closest<HTMLElement>("a.ox-link");
      const link = el && menuLink(el);
      if (!link) return;
      e.preventDefault();
      e.stopPropagation();
      popupMenu(linkMenuItems(link), { x: e.clientX, y: e.clientY });
    });
  const menuLink = (el: HTMLElement): MenuLink | null => {
    const { openPath, line, link, mdLink } = el.dataset;
    const href = el.getAttribute("href");
    if (el.classList.contains("external")) {
      if (!href) return null;
      const handler = urlHandlerFor(href);
      return { kind: "url", copy: href, open: () => void (handler ? handler(href, from()) : window.open(href, "_blank", "noopener")) };
    }
    if (openPath) return { kind: "path", copy: openPath, open: (mode) => host.open(openPath, { line: line ? +line : undefined, mode }) };
    if (link) return { kind: "link", copy: `[[${link}]]`, open: (mode) => host.follow(link, from(), { mode }) };
    if (mdLink) return { kind: "link", copy: mdLink, open: (mode) => host.follow(mdLink, from(), { mode, markdown: true }) };
    return null;
  };
  const follow = (e: MouseEvent) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>("a.ox-link, a.ox-tag, [data-open-path]");
    if (!el) return;
    if (el.classList.contains("external")) {
      // A scheme a plugin opens (the Logbook's `sha256:`); others go to the browser.
      const href = el.getAttribute("href") ?? "";
      const handler = urlHandlerFor(href);
      if (handler && e.button === 0) {
        e.preventDefault();
        e.stopPropagation();
        void handler(href, from());
      }
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    const mode = e.button === 1 || e.ctrlKey || e.metaKey ? "tab" : e.altKey ? "split-right" : "current";
    if (el.dataset.openPath) host.open(el.dataset.openPath, { line: el.dataset.line ? +el.dataset.line : undefined, mode });
    else if (el.dataset.tag) host.search(`tag:#${el.dataset.tag}`);
    else if (el.dataset.link) host.follow(el.dataset.link, from(), { mode });
    else if (el.dataset.mdLink) host.follow(el.dataset.mdLink, from(), { mode, markdown: true });
  };
}

function reportError(e: unknown) {
  if (e instanceof RpcError && e.code === "conflict") host.notify("That task changed since the list was drawn; try again.", "warn");
  else host.notify(`Task not updated: ${(e as Error)?.message ?? e}`, "error");
}

async function postpone(t: TaskOut) {
  const field = t.due ? "due" : t.scheduled ? "scheduled" : "due";
  const current = (t as any)[field] as string | null;
  const v = await host.prompt(`Move the ${field} date (YYYY-MM-DD, tomorrow, +3d, +1w)`, current ? "+1d" : "tomorrow");
  if (v == null) return;
  const date = parseDateInput(v, current);
  if (!date) {
    host.notify(`Not a date: ${v}`, "warn");
    return;
  }
  if (t.source && t.item) await api.sourceSetFields(t.source, t.item.id, { [field]: date }).catch(reportError);
  else await api.tasksSetDate(t.path, t.line, t.raw, field, date).catch(reportError);
}

/** Complete or reopen a task: a line in a note, or an item in its source. */
export function toggleTask(t: { path: string; line: number; raw: string; source?: string; item?: { id: string } | null }) {
  const p = t.source && t.item ? api.sourceToggle(t.source, t.item.id) : api.tasksToggle(t.path, t.line, t.raw);
  return p.catch(reportError);
}

/** Chips for a task's assignees (initials in their colours), estimate and other fields. */
/** The ⏰ chip: when the reminder comes, with a rule (`due-2d`) in its title; the rule itself,
 * marked, when the task lacks the date it names. */
function remindChip(remind: string, at: string | null | undefined): string {
  const l = remindLabel(remind, at);
  return `<span class="ox-task-field ox-remind${l.missing ? " missing" : ""}" title="${escapeHtml(l.title)}">⏰ ${escapeHtml(l.text)}</span>`;
}

export function teamChips(t: { assignees?: string[]; estimate?: string | null; fields?: { key: string; value: string }[] }, hide: Set<string> = new Set()): string {
  let html = "";
  const people = config()?.people;
  if (!hide.has("assignee"))
    for (const a of t.assignees ?? [])
      html += ` <span class="ox-task-field ox-assignee" title="${escapeHtml(a)}" style="--person:${escapeHtml(colorOf(a, people))}">${escapeHtml(initials(a))}</span>`;
  if (t.estimate && !hide.has("estimate")) html += ` <span class="ox-task-field ox-estimate" title="estimate">⏱ ${escapeHtml(t.estimate)}</span>`;
  if (!hide.has("fields"))
    for (const f of t.fields ?? []) html += ` <span class="ox-task-field ox-field" title="${escapeHtml(f.key)}"><b>${escapeHtml(f.key)}</b> ${inlineHtml(f.value)}</span>`;
  return html;
}

function edit(t: TaskOut) {
  host.editTask({ ...t, recurrence: t.recurrence ?? null });
}

export function checkbox(status: string, statusType: string, onToggle: () => void): HTMLElement {
  const cb = document.createElement("span");
  cb.className = "ox-cb";
  cb.dataset.status = status;
  cb.dataset.type = statusType;
  cb.setAttribute("role", "checkbox");
  cb.setAttribute("aria-checked", String(statusType === "DONE"));
  cb.title = statusType === "DONE" ? "Done (click to reopen)" : "Click to complete";
  if (status !== " " && status !== "x" && status !== "X") cb.textContent = status;
  cb.addEventListener("mousedown", (e) => e.preventDefault());
  cb.addEventListener("click", (e) => {
    e.preventDefault();
    e.stopPropagation();
    onToggle();
  });
  return cb;
}

function childItem(c: ChildOut, path: string): HTMLLIElement {
  const li = document.createElement("li");
  li.className = "ox-task-child";
  if (c.status != null) {
    li.append(checkbox(c.status, c.status_type ?? "TODO", () => api.tasksToggle(path, c.line, c.raw).catch(reportError)));
  }
  const span = document.createElement("span");
  span.className = "ox-task-text";
  span.innerHTML = inlineHtml(c.status != null ? c.text.replace(/\s*[[(][\w-]+::[^\])]*[\])]/g, "") : c.text);
  li.append(span);
  if (c.children.length) {
    const ul = document.createElement("ul");
    for (const k of c.children) ul.append(childItem(k, path));
    li.append(ul);
  }
  return li;
}

/** One task as a list item, with its checkbox, fields, backlink and buttons. */
export function taskItem(t: TaskOut, hide: Set<string>, opts: { short?: boolean } = {}): HTMLLIElement {
  const li = document.createElement("li");
  li.className = `ox-task status-${t.status_type.toLowerCase()}`;
  if (t.source) li.classList.add("ox-task-external");
  li.append(checkbox(t.status, t.status_type, () => void toggleTask(t)));
  const body = document.createElement("span");
  body.className = "ox-task-text";
  let html = inlineHtml(hide.has("fields") ? t.description : withoutFields(t.description, t.fields));
  if (!hide.has("priority") && PRIORITY_ICON[t.priority]) html += ` <span class="ox-task-field" title="${t.priority} priority">${PRIORITY_ICON[t.priority]}</span>`;
  if (!hide.has("recurrence rule") && t.recurrence) html += ` <span class="ox-task-field">🔁 ${escapeHtml(t.recurrence)}</span>`;
  for (const [field, icon, name] of DATE_FIELDS) {
    const v = t[field] as string | null;
    const rule = field === "start" ? t.start_rule : field === "scheduled" ? t.scheduled_rule : null;
    if (rule && !hide.has(name)) {
      // Counted from another date: the day it comes to, or the rule, marked, without that date.
      const l = remindLabel(rule, v, name);
      html += ` <span class="ox-task-field ox-date-${String(field)}${l.missing ? " missing" : ""}" title="${escapeHtml(l.title)}">${icon} ${escapeHtml(l.text)}</span>`;
    } else if (v && !hide.has(name)) html += ` <span class="ox-task-field ox-date-${String(field)}" title="${name}">${icon} ${v}</span>`;
  }
  if (t.remind && !hide.has("reminder")) html += ` ${remindChip(t.remind, t.remind_at)}`;
  html += teamChips(t, hide);
  body.innerHTML = html;
  li.append(body);
  if (t.source && !hide.has("backlink") && !opts.short) {
    // A task from a source: where it is, linked to the item on the web.
    const back = document.createElement("a");
    back.className = "ox-task-backlink ox-task-source external";
    back.textContent = t.item?.reference ? `${t.path} · ${t.item.reference}` : t.path;
    if (t.item?.url) {
      back.href = t.item.url;
      back.target = "_blank";
      back.rel = "noopener";
    }
    li.append(" ", back);
  } else if (!hide.has("backlink") && !opts.short) {
    const name = t.path.replace(/^.*\//, "").replace(/\.md$/, "");
    const back = document.createElement("a");
    back.className = "ox-task-backlink";
    back.dataset.openPath = t.path;
    back.dataset.line = String(t.line);
    back.textContent = t.heading && t.heading !== name ? `${name} › ${t.heading}` : name;
    li.append(" ", back);
  }
  const tools = document.createElement("span");
  tools.className = "ox-task-tools";
  if (!hide.has("edit button")) {
    const b = document.createElement("button");
    b.className = "ox-icon-btn";
    b.title = "Edit task";
    b.textContent = "✎";
    b.onclick = (e) => {
      e.stopPropagation();
      void edit(t);
    };
    tools.append(b);
  }
  if (!hide.has("postpone button") && t.status_type !== "DONE" && t.status_type !== "CANCELLED") {
    const b = document.createElement("button");
    b.className = "ox-icon-btn";
    b.title = "Postpone";
    b.textContent = "⏩";
    b.onclick = (e) => {
      e.stopPropagation();
      void postpone(t);
    };
    tools.append(b);
  }
  li.append(tools);
  if (t.children.length) {
    const ul = document.createElement("ul");
    for (const c of t.children) ul.append(childItem(c, t.path));
    li.append(ul);
  }
  return li;
}

export function errorBox(errors: string[], title = "Query error"): HTMLElement {
  const box = document.createElement("div");
  box.className = "ox-query-error";
  box.innerHTML = `<strong>${escapeHtml(title)}</strong>` + errors.map((e) => `<div>${escapeHtml(e)}</div>`).join("");
  return box;
}

export function drawTasks(el: HTMLElement, r: TasksResult) {
  el.replaceChildren();
  if (r.errors.length) {
    el.append(errorBox(r.errors, "Tasks query error"));
    return;
  }
  const hide = new Set(r.hide);
  if (r.explain) {
    const pre = document.createElement("pre");
    pre.className = "ox-query-explain";
    pre.textContent = r.explain;
    el.append(pre);
  }
  for (const g of r.groups) {
    g.names.forEach((n, i) => {
      if (!n) return;
      const h = document.createElement(i === 0 ? "h4" : "h5");
      h.className = "ox-group";
      h.innerHTML = inlineHtml(n);
      el.append(h);
    });
    const ul = document.createElement("ul");
    ul.className = "ox-task-list";
    for (const t of g.tasks) ul.append(taskItem(t, hide, { short: r.short }));
    el.append(ul);
  }
  if (!hide.has("task count")) {
    const c = document.createElement("div");
    c.className = "ox-query-count";
    c.textContent = `${r.total} task${r.total === 1 ? "" : "s"}`;
    el.append(c);
  }
}

/** A live `tasks` block: re-runs when the index changes. Returns a disposer. */
export function renderTasksBlock(el: HTMLElement, source: string, path: string): () => void {
  el.classList.add("ox-tasks-block");
  let seq = 0;
  let disposed = false;
  wireLinks(el, () => path);
  const run = async () => {
    const my = ++seq;
    try {
      const r = await api.tasksQuery(source, path || null);
      if (!disposed && my === seq) drawTasks(el, r);
    } catch (e) {
      if (!disposed) el.replaceChildren(errorBox([(e as Error).message]));
    }
  };
  el.textContent = "Loading tasks…";
  void run();
  const off = onIndexChange(run);
  return () => {
    disposed = true;
    off();
  };
}
