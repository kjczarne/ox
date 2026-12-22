// Writing task dependencies in the editor (P20): completion of the IDs a task waits for and of its
// own ID, the tasks behind an ID on hover, and commands that link the task at the cursor to
// another. A task picked that has no ID is given one: in the editor when it is in the same note
// (so the editor's Undo takes it back), or written to its own note with a notice and Undo.

import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { type EditorView, hoverTooltip } from "@codemirror/view";
import { currentPath, currentView, openViewWith } from "../../actions";
import { api } from "../../api";
import { Picker } from "../../components/modals";
import { rank } from "../../fuzzy";
import { host } from "../../render/host";
import { escapeHtml } from "../../render/inline";
import { closeModal, notify, openModal } from "../../state";
import { setTaskFields, shortDescription } from "../../taskedit";
import type { GraphNode, TaskOut } from "../../types";
import { labelText } from "./dates";
import { idAt, lineIds, newId, spotAt } from "./deps-model";

const TASK_LINE = /^\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+\[.\]/;

/** Open tasks in notes, read again after a few seconds. */
let cache: { at: number; tasks: Promise<TaskOut[]> } | null = null;
function openTasks(): Promise<TaskOut[]> {
  if (!cache || Date.now() - cache.at > 5000) {
    cache = {
      at: Date.now(),
      tasks: api
        .tasksQuery("not done", null)
        .then((r) => r.groups.flatMap((g) => g.tasks).filter((t) => !t.source))
        .catch(() => []),
    };
  }
  return cache.tasks;
}

const describe = (t: { description: string }) => labelText(t.description) || t.description;

/** Put `text` in place of a line that read `expect`, at `line` (zero-based) or near it. */
function replaceLine(view: EditorView, line: number, expect: string, text: string): boolean {
  const doc = view.state.doc;
  for (const d of [0, -1, 1, -2, 2, -3, 3]) {
    const n = line + 1 + d;
    if (n < 1 || n > doc.lines) continue;
    const l = doc.line(n);
    if (l.text !== expect) continue;
    view.dispatch({ changes: { from: l.from, to: l.to, insert: text } });
    return true;
  }
  notify("The line changed: try again", "warn");
  return false;
}

/** The task's ID, giving it one if it has none. */
async function ensureId(t: TaskOut, view: EditorView, path: string, taken: Set<string>): Promise<string | null> {
  if (t.id) return t.id;
  const id = newId((x) => taken.has(x));
  try {
    if (t.path === path) {
      const [line] = (await api.tasksPreviewFields(t.raw, { id })).lines;
      return replaceLine(view, t.line, t.raw, line) ? id : null;
    }
  } catch (e) {
    notify(`Task not changed: ${(e as Error).message}`, "error");
    return null;
  }
  return (await setTaskFields(t, { id }, `Gave it the ID ${id}`)) ? id : null;
}

// ---------------------------------------------------------------------------------------------
// Completion

/** After `⛔ `, `[dependsOn:: ` or a comma in them: open tasks, by ID or description. After `🆔 `
 * or `[id:: `: a new ID, and IDs tasks wait for that no task has. */
export async function depCompletions(ctx: CompletionContext): Promise<CompletionResult | null> {
  const line = ctx.state.doc.lineAt(ctx.pos);
  if (!TASK_LINE.test(line.text)) return null;
  const spot = spotAt(line.text, ctx.pos - line.from);
  if (!spot) return null;
  const view = ctx.view;
  const path = currentPath();
  if (!view || !path) return null;
  const tasks = await openTasks();
  if (ctx.aborted) return null;
  const here = line.number - 1;
  const own = lineIds(line.text);
  const taken = new Set(tasks.map((t) => t.id).filter((x): x is string => !!x));
  const from = line.from + spot.from;
  const to = line.from + spot.to;
  let options: Completion[];
  if (spot.kind === "dep") {
    options = tasks
      .filter((t) => !(t.path === path && t.line === here) && !(t.id && (spot.taken.includes(t.id) || t.id === own.id)))
      .map((t) => ({
        label: `${t.id ?? ""} ${describe(t)}`.trim(),
        displayLabel: describe(t),
        detail: t.id ?? "gets an ID",
        info: t.path.replace(/\.md$/, ""),
        type: "variable",
        boost: t.path === path ? 1 : 0,
        apply: t.id ?? ((v: EditorView, _c: Completion, f: number, e: number) => void giveAndInsert(v, t, f, e, path, taken)),
      }));
  } else {
    const fresh = newId((x) => taken.has(x));
    const waited = new Map<string, string>();
    for (const t of tasks) for (const d of t.depends_on ?? []) if (!taken.has(d) && !waited.has(d)) waited.set(d, describe(t));
    options = [
      { label: fresh, detail: "a new ID", type: "constant", boost: 2 },
      ...[...waited].map(([id, by]) => ({ label: id, detail: `waited for by ${shortDescription(by, 40)}`, type: "constant" })),
    ];
  }
  return options.length ? { from, to, options, validFor: /^[\w-]*$/ } : null;
}

/** A task with no ID picked: give it one, and write that here. */
async function giveAndInsert(view: EditorView, t: TaskOut, from: number, to: number, path: string, taken: Set<string>) {
  const id = newId((x) => taken.has(x));
  if (t.path === path) {
    // Both lines in one change, so one Undo in the editor takes both back.
    let line: string;
    try {
      [line] = (await api.tasksPreviewFields(t.raw, { id })).lines;
    } catch (e) {
      notify(`Task not changed: ${(e as Error).message}`, "error");
      return;
    }
    const doc = view.state.doc;
    const n = t.line + 1;
    if (n > doc.lines || doc.line(n).text !== t.raw || to > view.state.doc.length) {
      notify("The line changed: try again", "warn");
      return;
    }
    const l = doc.line(n);
    view.dispatch({ changes: [{ from, to, insert: id }, { from: l.from, to: l.to, insert: line }], selection: { anchor: from + id.length } });
    return;
  }
  view.dispatch({ changes: { from, to, insert: id }, selection: { anchor: from + id.length } });
  await setTaskFields(t, { id }, `Gave it the ID ${id}`);
}

// ---------------------------------------------------------------------------------------------
// Hover

/** Over an ID: the tasks that have it, or (over a task's own) the tasks waiting for it. */
export function depHover(path: string) {
  return hoverTooltip(
    async (view, pos) => {
      const line = view.state.doc.lineAt(pos);
      if (!TASK_LINE.test(line.text)) return null;
      const hit = idAt(line.text, pos - line.from);
      if (!hit) return null;
      const g = await api.tasksGraph({ key: `${path}:${line.number - 1}`, raw: line.text, before: 1, after: 1 }).catch(() => null);
      if (!g) return null;
      const by = new Map(g.nodes.map((n) => [n.key, n]));
      let head: string;
      let list: GraphNode[];
      if (hit.kind === "dep") {
        list = g.nodes.filter((n) => n.id === hit.id && n.key !== g.focus);
        head = list.length ? (list.length === 1 ? "Waits for" : `Waits for all ${list.length} with this ID`) : `No task has the ID "${hit.id}"`;
      } else {
        list = g.edges.filter((e) => e.from === g.focus && by.has(e.to)).map((e) => by.get(e.to)!);
        head = list.length ? `Waited for by ${list.length === 1 ? "1 task" : `${list.length} tasks`}` : `No task waits for "${hit.id}" yet`;
      }
      return {
        pos: line.from + hit.from,
        end: line.from + hit.to,
        above: true,
        create: () => {
          const dom = document.createElement("div");
          dom.className = "ox-dep-hover";
          dom.innerHTML = `<div class="ox-dep-head">${escapeHtml(head)}</div>${list
            .map((n) => {
              const done = n.status_type === "DONE" || n.status_type === "CANCELLED";
              const when = n.due ? ` · due ${n.due}` : "";
              return `<button type="button" class="ox-dep-task${done ? " done" : ""}" data-path="${escapeHtml(n.path)}" data-line="${n.line}">${done ? "✓ " : n.blocked ? "⛔ " : ""}${escapeHtml(describe(n))}<span>${escapeHtml(n.path.replace(/\.md$/, ""))}${escapeHtml(when)}</span></button>`;
            })
            .join("")}`;
          dom.addEventListener("click", (e) => {
            const b = (e.target as HTMLElement).closest<HTMLElement>(".ox-dep-task");
            if (b) host.open(b.dataset.path!, { line: Number(b.dataset.line), mode: e.ctrlKey || e.metaKey ? "tab" : "current" });
          });
          return { dom };
        },
      };
    },
    { hoverTime: 350 },
  );
}

// ---------------------------------------------------------------------------------------------
// Commands

interface Here {
  view: EditorView;
  path: string;
  /** Zero-based. */
  line: number;
  text: string;
}

function here(): Here | null {
  const view = currentView();
  const path = currentPath();
  if (!view || !path || !/\.md$/i.test(path)) return null;
  const l = view.state.doc.lineAt(view.state.selection.main.head);
  return TASK_LINE.test(l.text) ? { view, path, line: l.number - 1, text: l.text } : null;
}

function pickTask(title: string, tasks: TaskOut[]): Promise<TaskOut | null> {
  return new Promise((resolve) => {
    let done = false;
    const finish = (t: TaskOut | null) => {
      if (!done) resolve(t);
      done = true;
    };
    openModal(
      () => (
        <Picker<TaskOut>
          placeholder={title}
          source={(q) => (q.trim() ? rank(tasks, q, (t) => `${describe(t)} ${t.id ?? ""} ${t.path}`).map((x) => x.item) : tasks).slice(0, 60)}
          row={(t) => ({ label: describe(t), detail: [t.id, t.path.replace(/\.md$/, "")].filter(Boolean).join(" · "), hint: t.due ? `due ${t.due}` : undefined, icon: t.id ? "🆔" : "○" })}
          empty={() => "No open task matches"}
          onPick={(t) => {
            finish(t);
            closeModal();
          }}
        />
      ),
      () => finish(null),
    );
  });
}

/** `tasks:wait-for`: pick a task for the one at the cursor to wait for. */
export async function waitFor() {
  const h = here();
  if (!h) return notify("Put the cursor on a task (- [ ] …) first", "warn");
  const own = lineIds(h.text);
  const tasks = (await openTasks()).filter((t) => !(t.path === h.path && t.line === h.line) && !(t.id && (own.deps.includes(t.id) || t.id === own.id)));
  const t = await pickTask("Wait for which task?", tasks);
  h.view.focus();
  if (!t) return;
  const taken = new Set((await openTasks()).map((x) => x.id).filter((x): x is string => !!x));
  const id = await ensureId(t, h.view, h.path, taken);
  if (!id) return;
  const cur = h.view.state.doc.line(Math.min(h.line + 1, h.view.state.doc.lines)).text;
  try {
    const [line] = (await api.tasksPreviewFields(cur, { depends_on: [...lineIds(cur).deps, id] })).lines;
    if (replaceLine(h.view, h.line, cur, line)) notify(`Waits for ${shortDescription(t.description)}`);
  } catch (e) {
    notify(`Task not changed: ${(e as Error).message}`, "error");
  }
}

/** `tasks:block`: pick a task to wait for the one at the cursor. */
export async function block() {
  const h = here();
  if (!h) return notify("Put the cursor on a task (- [ ] …) first", "warn");
  const own = lineIds(h.text);
  const all = await openTasks();
  const t = await pickTask("Which task waits for this one?", all.filter((x) => !(x.path === h.path && x.line === h.line) && !(own.id && x.depends_on?.includes(own.id))));
  h.view.focus();
  if (!t) return;
  try {
    let id = own.id;
    if (!id) {
      const taken = new Set(all.map((x) => x.id).filter((x): x is string => !!x));
      id = newId((x) => taken.has(x));
      const [line] = (await api.tasksPreviewFields(h.text, { id })).lines;
      if (!replaceLine(h.view, h.line, h.text, line)) return;
    }
    const deps = [...(t.depends_on ?? []), id];
    if (t.path === h.path) {
      const [line] = (await api.tasksPreviewFields(t.raw, { depends_on: deps })).lines;
      if (replaceLine(h.view, t.line, t.raw, line)) notify(`${shortDescription(t.description)} waits for this task`);
    } else await setTaskFields(t, { depends_on: deps }, "Now waits for this task");
  } catch (e) {
    notify(`Task not changed: ${(e as Error).message}`, "error");
  }
}

/** `tasks:graph`: the Deadlines view's graph, around the task at the cursor. */
export function showGraph() {
  const h = here();
  openViewWith("timeline", { layout: "graph", focus: h ? `${h.path}:${h.line}` : null }, "tab");
}
