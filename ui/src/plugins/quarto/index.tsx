// The Quarto plugin (proposal 13): renders the open note or its whole project with Quarto,
// through Send to's allow-list and this device's approvals (the core allows `quarto` while this
// plugin is on: crates/ox-core/src/sendto.rs); previews it in a terminal; draws the `var`
// shortcode from the project's `_variables.yml` and `panel-tabset` divs as tabs. Quarto's
// syntax itself is Ox's (editor/pandoc.ts), with or without this plugin.

import type { EditorView } from "@codemirror/view";
import { currentPath, openPath } from "../../actions";
import { api, RpcError } from "../../api";
import { onFileChange } from "../../bus";
import { flushAll } from "../../docs";
import { readingView } from "../../editor/livepreview";
import { projectRoot } from "../../editor/pandoc";
import { isMarkdownPath } from "../../notekind";
import { pluginEnabled, type PluginSpec } from "../../plugins";
import { config, dismissNotice, features, fileMap, notify, vault } from "../../state";
import { setSendHandler, showOutput } from "../sendto";
import { approveRun } from "../sendto/approve";
import { outcomeNotice, shortPath, type Outcome } from "../sendto/model";
import { queueLaunch } from "../terminal/terminal";
import { joinPath, outputCreated, previewLine, tabsOf, variableValue } from "./model";

const message = (e: unknown) => String((e as Error)?.message ?? e);
const folderOf = (p: string) => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");

function noteToRender(): string | null {
  const path = currentPath();
  if (path && isMarkdownPath(path)) return path;
  notify("Open a Markdown or Quarto note first", "warn");
  return null;
}

function report(o: Outcome, folder: string) {
  const root = (vault()?.root ?? "").replace(/[\\/]+$/, "");
  const out = outputCreated(`${o.stdout}\n${o.stderr}`);
  const file = out ? joinPath(folder ? `${root}/${folder}` : root, out) : null;
  const actions = [];
  if (o.ok && file) actions.push({ label: "Open", run: () => void api.exportOpen(file).catch((err) => notify(message(err), "error")) });
  if (o.stdout || o.stderr || !o.ok) actions.push({ label: "Output", run: () => showOutput(o) });
  const text = !o.ok ? outcomeNotice(o, root).text : file ? `Quarto wrote ${shortPath(file, root)}` : "Quarto finished";
  notify(text, o.ok ? "info" : "error", o.ok ? 9000 : 15000, actions);
}

/** `quarto render` on the note (the one shown, or `note`), or on its project. */
async function render(project: boolean, note?: string) {
  const path = note ?? noteToRender();
  if (!path) return;
  const files = fileMap();
  const root = projectRoot(path, (p) => files.has(p));
  if (project && root === null) return notify(`${path} is not in a Quarto project: there is no _quarto.yml in its folder or above`, "warn", 9000);
  // Quarto reads the files from disk: pending edits first (unless saving is yours to do).
  if ((config()?.editor.autosave_ms ?? 1000) > 0) await flushAll();
  const what = project ? `${root ? `${root}/` : "the vault"} (the project)` : path;
  let approve = false;
  for (;;) {
    const running = notify(`Rendering ${what} with Quarto…`, "info", 0);
    try {
      const o = await api.sendtoRun(path, "quarto", approve, project);
      dismissNotice(running);
      return report(o, project ? (root ?? "") : folderOf(path));
    } catch (err) {
      dismissNotice(running);
      if (err instanceof RpcError && err.code === "not_approved" && !approve) {
        const d = err.data ?? {};
        const shown = project ? `${root ? `${root}/` : ""}_quarto.yml` : path;
        if (!(await approveRun({ program: "quarto", path: shown, line: d.line ?? "", cwd: d.cwd ?? "" }))) return;
        approve = true;
        continue;
      }
      return notify(`Quarto: ${message(err)}`, "error", 12000);
    }
  }
}

/** `quarto preview` in a terminal beside the note; Quarto opens the browser and re-renders on
 * every save. */
async function preview(command: string) {
  const path = noteToRender();
  if (!path) return;
  if (!pluginEnabled("terminal")) return notify("Quarto's preview runs in a terminal: turn on the Terminal plugin (Settings → Plugins)", "warn", 9000);
  if ((config()?.editor.autosave_ms ?? 1000) > 0) await flushAll();
  queueLaunch({ run: previewLine(command, path), title: "Quarto preview" });
  await openPath("ox:terminal", { mode: "split-right" });
}

// `_variables.yml`, read once until it changes.
const variables = new Map<string, Promise<string | null>>();
function variablesText(path: string): Promise<string | null> {
  let p = variables.get(path);
  if (!p) {
    p = api
      .read(path)
      .then((r) => r.content)
      .catch(() => null);
    variables.set(path, p);
    const off = onFileChange(path, () => {
      variables.delete(path);
      off();
    });
  }
  return p;
}

export const quartoPlugin: PluginSpec = {
  id: "quarto",
  name: "Quarto",
  description:
    "Renders the open note, or its Quarto project, with Quarto (through Send to: a command line new to this device is shown first), and previews it in a terminal. Draws {{< var >}} from _variables.yml and panel-tabset divs as tabs.",
  defaultEnabled: true,
  settings: [
    {
      key: "command",
      type: "text",
      name: "Quarto command",
      desc: "The quarto program: a name on PATH or a full path. Empty: quarto.",
      default: "",
      placeholder: "quarto",
    },
    { key: "timeout", type: "number", name: "Time limit", desc: "How long a render may take.", default: 300, min: 10, max: 3600, unit: "s" },
  ],
  activate(ctx) {
    // Where programs can run (not on Android).
    if (features().send_to) {
      ctx.registerCommand(
        { id: "quarto:render", title: "Render the note with Quarto", run: () => render(false) },
        { id: "quarto:render-project", title: "Render the note's Quarto project", run: () => render(true) },
      );
      // Picked in Send to: rendered as by quarto:render, with its notice.
      setSendHandler("quarto", (path) => render(false, path));
      ctx.onDisable(() => setSendHandler("quarto", null));
    }
    if (features().terminal) {
      ctx.registerCommand({ id: "quarto:preview", title: "Preview the note with Quarto in a terminal", run: () => preview(ctx.settings().command) });
    }
    ctx.registerShortcode("var", (el, sc, rctx) => {
      const key = sc.args[0] ?? "";
      const files = fileMap();
      // The project's `_variables.yml`; a note outside a project uses its own folder's.
      const root = projectRoot(rctx.path, (p) => files.has(p)) ?? folderOf(rctx.path);
      const yml = root ? `${root}/_variables.yml` : "_variables.yml";
      el.classList.add("ox-var");
      el.textContent = `?var:${key}`;
      if (!files.has(yml)) {
        el.title = `No ${yml}`;
        return;
      }
      let live = true;
      void variablesText(yml).then((t) => {
        if (!live) return;
        const v = t === null ? null : variableValue(t, key);
        el.textContent = v ?? `?var:${key}`;
        el.title = v === null ? `${key} is not in ${yml}` : `${key}, from ${yml}`;
      });
      return () => {
        live = false;
      };
    });
    ctx.registerDivRenderer("panel-tabset", (el, source, rctx) => {
      const tabs = tabsOf(source);
      el.classList.add("ox-tabset");
      if (!tabs.length) {
        el.textContent = "A tabset needs a heading for each tab";
        return;
      }
      const bar = document.createElement("div");
      bar.className = "ox-tabset-tabs";
      bar.setAttribute("role", "tablist");
      const body = document.createElement("div");
      body.className = "ox-tabset-body";
      el.append(bar, body);
      let view: EditorView | null = null;
      const show = (i: number) => {
        view?.destroy();
        [...bar.children].forEach((b, k) => {
          b.classList.toggle("active", k === i);
          b.setAttribute("aria-selected", String(k === i));
        });
        view = readingView(tabs[i].body, rctx.path, 1);
        body.replaceChildren(view.dom);
      };
      tabs.forEach((t, i) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "ox-tabset-tab";
        b.setAttribute("role", "tab");
        b.textContent = t.title;
        b.addEventListener("click", () => show(i));
        bar.append(b);
      });
      show(0);
      return () => view?.destroy();
    });
  },
};
