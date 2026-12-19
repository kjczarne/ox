// The GitHub plugin (proposal 14): GitHub Projects and issue searches as tasks beside the
// vault's own. The core pulls each project and search into this device's cache and the index
// (crates/ox-core/src/github/); queries see their items with `source is github…`, the timeline
// and the Team tab show them, and edits made in Ox wait in a queue and are pushed after a
// moment, each checked first against GitHub's value. This side keeps the timers (pulls every
// few minutes, a push two seconds after an edit), the status item, the commands, the project
// board and the strip in notes tied to an item (`gh_ticket`).

import { createSignal } from "solid-js";
import { api } from "../../api";
import { onSourcesEvent } from "../../bus";
import { currentPath, currentView, openViewWith } from "../../actions";
import { runCommand } from "../../commands";
import { confirmModal, pickFrom, Picker, promptModal } from "../../components/modals";
import { rank } from "../../fuzzy";
import type { PluginSpec } from "../../plugins";
import { host } from "../../render/host";
import { closeModal, notify, openModal } from "../../state";
import type { TaskOut } from "../../types";
import { mountBoard } from "./board";
import { editMapping, showPending } from "./dialogs";
import { describe, errorText, lineTicket, mentionedIssue, nextPullIn, ticketFor, ticketUrl, type GhStatus } from "./model";
import { stripExtension } from "./strip";

const [status, setStatus] = createSignal<GhStatus | null>(null);
const [failed, setFailed] = createSignal<string | null>(null);
let lastPull: number | null = null;

async function refresh(): Promise<GhStatus | null> {
  try {
    const s = await api.githubStatus();
    setStatus(s);
    setFailed(null);
    return s;
  } catch (e) {
    setFailed(errorText(e));
    return null;
  }
}

/** After a pull or push: the status, and a notice for new conflicts. */
function took(s: GhStatus) {
  const before = status()?.conflicts.length ?? 0;
  setStatus(s);
  setFailed(null);
  if (s.conflicts.length > before)
    notify(
      `GitHub: ${s.conflicts.length - before} edit${s.conflicts.length - before === 1 ? " was" : "s were"} not pushed: GitHub's value had changed meanwhile`,
      "warn",
      12000,
      { label: "Show", run: () => showPending(s, took) },
    );
}

/** Pull and push now (`force`: even within a minute of the last pull). */
async function sync(force: boolean, quiet = false) {
  try {
    const s = await api.githubSync(force);
    lastPull = Date.now();
    took(s);
    if (!quiet) notify(s.error ? `GitHub: ${s.error}` : `GitHub: pulled${s.pending.length ? `; ${s.pending.length} edit${s.pending.length === 1 ? "" : "s"} still waiting` : ""}`, s.error ? "warn" : "info");
  } catch (e) {
    lastPull = Date.now();
    await refresh();
    if (!quiet) notify(`GitHub: ${errorText(e)}`, "warn", 9000);
  }
}

async function push() {
  try {
    took(await api.githubPush());
  } catch {
    // Offline or refused: the status item says so, and the next pull tries again.
    await refresh();
  }
}

const projects = () => (status()?.sources ?? []).filter((s) => s.kind === "project");

/** Pick one of the projects (no question when there is one). */
async function pickProject(title: string): Promise<string | null> {
  const s = status() ?? (await refresh());
  const list = (s?.sources ?? []).filter((x) => x.kind === "project");
  if (!list.length) {
    notify("No GitHub project yet: add one with github:add-project", "warn");
    return null;
  }
  if (list.length === 1) return list[0].name;
  const label = (x: (typeof list)[number]) => `${x.title} (${x.name.replace(/^github:/, "")})`;
  const picked = await pickFrom(title, list.map(label));
  return list.find((x) => label(x) === picked)?.name ?? null;
}

/** Every item from GitHub, for pickers. */
async function allItems(): Promise<TaskOut[]> {
  const r = await api.tasksQuery("source includes github", null);
  return r.groups.flatMap((g) => g.tasks);
}

function pickItem(title: string): Promise<TaskOut | null> {
  return new Promise((resolve) => {
    void allItems().then((items) => {
      if (!items.length) {
        notify("No items from GitHub yet: add a project or a search, then github:sync", "warn");
        return resolve(null);
      }
      const text = (t: TaskOut) => `${t.description} ${t.item?.reference ?? ""}`;
      openModal(
        () => (
          <Picker<{ t: TaskOut; idx: number[] }>
            placeholder={title}
            source={(q) => rank(items, q, text).map((r) => ({ t: r.item, idx: r.indices }))}
            row={({ t, idx }) => ({ label: text(t), labelIdx: idx, detail: `${t.path} · ${t.status_name || t.status_type.toLowerCase()}`, icon: "◉" })}
            onPick={(it) => {
              closeModal(false);
              resolve(it?.t ?? null);
            }}
          />
        ),
        () => resolve(null),
      );
    });
  });
}

/** The ticket at the cursor: a `[gh_ticket:: …]` or an issue on the line, else the note's. */
function cursorTicket(): string | null {
  const view = currentView();
  if (view) {
    const line = view.state.doc.lineAt(view.state.selection.main.head).text;
    const t = lineTicket(line) ?? mentionedIssue(line);
    if (t) return t;
  }
  return null;
}

async function openItem(arg?: unknown) {
  const given = arg as Partial<TaskOut> | undefined;
  if (given?.item?.url) return void window.open(given.item.url, "_blank", "noopener");
  const ticket = cursorTicket();
  const path = currentPath();
  const r = await api.githubItem(ticket ? { ticket } : path ? { path } : {}).catch(() => null);
  const url = r?.item?.url ?? (r?.ticket ? ticketUrl(r.ticket) : null);
  if (url) return void window.open(url, "_blank", "noopener");
  const t = await pickItem("Open an item on GitHub");
  if (t?.item?.url) window.open(t.item.url, "_blank", "noopener");
}

async function addProject() {
  const owner = (await promptModal({ title: "GitHub: whose project? (a user or an organization)", value: "", placeholder: "an-org" }))?.trim();
  if (!owner) return;
  let list: { number: number; title: string; url: string }[];
  try {
    list = await api.githubProjects(owner);
  } catch (e) {
    return notify(`GitHub: ${errorText(e)}`, "warn", 9000);
  }
  if (!list.length) return notify(`${owner} has no open projects Ox can see`, "warn");
  const label = (p: (typeof list)[number]) => `${p.title} (#${p.number})`;
  const picked = list.length === 1 ? label(list[0]) : await pickFrom(`${owner}'s projects`, list.map(label));
  const project = list.find((p) => label(p) === picked);
  if (!project) return;
  let fields;
  try {
    fields = await api.githubFields(owner, project.number);
  } catch (e) {
    return notify(`GitHub: ${errorText(e)}`, "warn", 9000);
  }
  const mapping = await editMapping(fields.meta, fields.proposed);
  if (!mapping) return;
  try {
    await api.githubSetProject(owner, project.number, mapping);
    notify(`GitHub: ${project.title} added; pulling it`);
    await sync(true, true);
  } catch (e) {
    notify(`Not added: ${errorText(e)}`, "error", 9000);
  }
}

async function addSearch() {
  const query = (await promptModal({ title: "GitHub: an issue search (GitHub's search syntax)", value: "is:open assignee:@me", placeholder: "is:open is:pr review-requested:@me" }))?.trim();
  if (!query) return;
  const name = (await promptModal({ title: "Its name, for queries (source is github:search/<name>)", value: "", placeholder: "Reviews" }))?.trim();
  if (!name) return;
  try {
    await api.githubSetSearch(name, { name, query });
    notify(`GitHub: search ${name} added; pulling it`);
    await sync(true, true);
  } catch (e) {
    notify(`Not added: ${errorText(e)}`, "error", 9000);
  }
}

async function removeSource() {
  const s = status() ?? (await refresh());
  const list = s?.sources ?? [];
  if (!list.length) return notify("No GitHub projects or searches to take out", "warn");
  const label = (x: (typeof list)[number]) => `${x.kind === "project" ? "Project" : "Search"}: ${x.title} (${x.name.replace(/^github:/, "")})`;
  const picked = await pickFrom("Take out of Ox (nothing changes on GitHub)", list.map(label));
  const src = list.find((x) => label(x) === picked);
  if (!src || !(await confirmModal(`Take ${src.title} out of Ox? Its edits not pushed yet are dropped; nothing changes on GitHub.`, "Take out"))) return;
  try {
    if (src.kind === "project") {
      const m = /^github:(.+)\/(\d+)$/.exec(src.name)!;
      await api.githubSetProject(m[1], Number(m[2]), null);
    } else await api.githubSetSearch(src.name.replace(/^github:search\//, ""), null);
    await refresh();
    notify(`${src.title}: taken out of Ox`);
  } catch (e) {
    notify(`Not taken out: ${errorText(e)}`, "error");
  }
}

async function openBoard(arg?: unknown) {
  const source = typeof arg === "string" ? arg : await pickProject("Which project, as a board?");
  if (source) openViewWith("github-board", { source }, "tab");
}

/** The edit of a new item's task, once it is in the index. */
async function editNew(source: string, id: string) {
  const r = await api.tasksQuery(`source is ${source}`, null);
  const t = r.groups.flatMap((g) => g.tasks).find((x) => x.item?.id === id);
  if (t) host.editTask({ ...t, recurrence: null });
}

async function newItem() {
  const source = await pickProject("A new item in which project?");
  if (!source) return;
  const title = (await promptModal({ title: "The new item's title", value: "" }))?.trim();
  if (!title) return;
  try {
    const r = await api.githubNewDraft(source, title, {});
    await refresh();
    notify(`GitHub: made ${r.reference ?? "a draft"}: ${title}`, "info", 9000, [
      { label: "Fields…", run: () => void editNew(source, r.id) },
      ...(r.url ? [{ label: "Open", run: () => void window.open(r.url!, "_blank", "noopener") }] : []),
    ]);
    void editNew(source, r.id);
  } catch (e) {
    notify(`Not made: ${errorText(e)}`, "error", 9000);
  }
}

async function taskToItem() {
  const view = currentView();
  if (!view) return notify("Put the cursor on a task (- [ ] …) first", "warn");
  const at = view.state.doc.lineAt(view.state.selection.main.head);
  const raw = at.text;
  if (!/^\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+\[.\]/.test(raw)) return notify("Put the cursor on a task (- [ ] …) first", "warn");
  const tied = lineTicket(raw);
  if (tied) return notify(`This task is already tied to ${tied}`, "warn");
  const source = await pickProject("Which project gets the item?");
  if (!source) return;
  let r;
  try {
    r = await api.githubItemFromLine(source, raw);
  } catch (e) {
    return notify(`Not made: ${errorText(e)}`, "error", 9000);
  }
  const ticket = r.reference ?? r.id;
  // `[gh_ticket:: …]` onto the line, through the editor (its Undo takes it back).
  let lines: string[];
  try {
    lines = (await api.tasksPreviewFields(raw, { fields: { gh_ticket: ticket } })).lines;
  } catch (e) {
    return notify(`Made ${ticket}, but the line was not changed: ${errorText(e)}`, "warn", 9000);
  }
  const doc = view.state.doc;
  const now = at.number <= doc.lines ? doc.line(at.number) : null;
  if (now && now.text === raw) view.dispatch({ changes: { from: now.from, to: now.to, insert: lines.join("\n") } });
  else notify(`Made ${ticket}; the line changed meanwhile, so add [gh_ticket:: ${ticket}] yourself`, "warn", 12000);
  void refresh();
  const skipped = r.skipped.length ? `; the project has no field for ${r.skipped.join(", ")}` : "";
  notify(`GitHub: made ${ticket}${skipped}${r.error ? `; not set: ${r.error}` : ""}`, r.error ? "warn" : "info", 9000, r.url ? { label: "Open", run: () => void window.open(r.url!, "_blank", "noopener") } : undefined);
}

async function linkNote() {
  const path = currentPath();
  if (!path || !/\.md$/i.test(path)) return notify("Open a note first", "warn");
  const t = await pickItem(`Tie ${path.replace(/\.md$/i, "")} to an item`);
  const ticket = t && ticketFor(t);
  if (!ticket) return;
  try {
    await api.setProperty(path, "gh_ticket", ticket);
    notify(`${path.replace(/\.md$/i, "")}: tied to ${ticket}`);
  } catch (e) {
    notify(`Not tied: ${errorText(e)}`, "error");
  }
}

export const githubPlugin: PluginSpec = {
  id: "github",
  name: "GitHub",
  description:
    "GitHub Projects and issue searches as tasks beside your own: in queries (source is github…), on the timeline, in the Team tab and as a board. Edits are pushed to GitHub, each checked first against GitHub's value. Notes tie to items with gh_ticket.",
  defaultEnabled: false,
  settings: [
    {
      key: "interval",
      name: "Pull every",
      desc: "Minutes between pulls while Ox is open (never closer than a minute); 0: only on github:sync.",
      type: "number",
      default: 10,
      min: 0,
      max: 240,
      unit: "min",
    },
    {
      key: "token",
      name: "Token",
      desc: "A GitHub token, kept on this device only. A classic token needs the project scope (and repo to change issues); a fine-grained one needs the organization's Projects permission, and cannot reach a user's own projects. Empty: the gh program's, where it is signed in (gh auth login -s project).",
      type: "text",
      default: "",
      secret: true,
      device: true,
    },
    {
      key: "api",
      name: "API address",
      desc: "Empty: github.com. For GitHub Enterprise Server, https://<host>/api/v3. Kept on this device only.",
      type: "text",
      default: "",
      placeholder: "https://api.github.com",
      device: true,
    },
  ],
  views: [{ id: "github-board", title: "GitHub board" }],
  activate(ctx) {
    let timer: number | undefined;
    let pushTimer: number | undefined;
    let stopped = false;
    const schedule = () => {
      clearTimeout(timer);
      if (stopped || document.hidden) return;
      const wait = nextPullIn(lastPull, Number(ctx.settings().interval ?? 10));
      if (wait == null || !projects().length && !(status()?.sources.length ?? 0)) return;
      timer = window.setTimeout(async () => {
        await sync(false, true);
        schedule();
      }, Math.max(0, wait));
    };
    void refresh().then((s) => {
      if (s?.pending.length) void push();
      schedule();
    });
    const onVisible = () => !document.hidden && schedule();
    document.addEventListener("visibilitychange", onVisible);
    ctx.onSettingsChange(() => void refresh().then(schedule));
    ctx.onDisable(() => {
      stopped = true;
      clearTimeout(timer);
      clearTimeout(pushTimer);
      document.removeEventListener("visibilitychange", onVisible);
      setStatus(null);
      setFailed(null);
    });
    // Two seconds after the last edit, push.
    ctx.onDisable(
      onSourcesEvent((e) => {
        if (e.type !== "sources" || !e.source?.startsWith("github:")) return;
        if ((e.pending ?? 0) > 0) {
          clearTimeout(pushTimer);
          pushTimer = window.setTimeout(() => void push(), 2000);
        }
        void refresh();
      }),
    );
    ctx.registerView({ id: "github-board", title: "GitHub board", mount: mountBoard });
    ctx.registerEditorExtension(({ path }) => (/\.md$/i.test(path) ? stripExtension(path) : []));
    ctx.registerCommand(
      { id: "github:sync", title: "GitHub: pull and push now", run: () => sync(true) },
      { id: "github:add-project", title: "GitHub: add a project", run: () => addProject() },
      { id: "github:add-search", title: "GitHub: add an issue search", run: () => addSearch() },
      { id: "github:remove", title: "GitHub: take a project or search out of Ox", run: () => removeSource() },
      { id: "github:open-board", title: "GitHub: a project as a board", run: (arg?: unknown) => openBoard(arg) },
      { id: "github:open-item", title: "GitHub: open the item on GitHub", run: (arg?: unknown) => openItem(arg) },
      { id: "github:new-item", title: "GitHub: new item in a project", run: () => newItem() },
      { id: "github:task-to-item", title: "GitHub: turn the task at the cursor into an item", run: () => taskToItem() },
      { id: "github:link-note", title: "GitHub: tie this note to an item", run: () => linkNote() },
      {
        id: "github:pending",
        title: "GitHub: edits not pushed yet",
        run: async () => {
          const s = status() ?? (await refresh());
          if (s) showPending(s, took);
        },
      },
    );
    ctx.registerStatusItem({
      id: "github",
      render() {
        const s = status();
        if (!s?.sources.length && !failed()) return null;
        return describe(s, failed());
      },
      onClick() {
        const s = status();
        if (s && (s.pending.length || s.conflicts.length || s.offline || s.error)) showPending(s, took);
        else void runCommand("github:sync");
      },
    });
  },
};
