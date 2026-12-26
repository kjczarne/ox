// What an outside plugin can use: the `ox` object of the plugin standard, version 1
// (standard/plugin/ox-plugin.d.ts, which this module must match). Within version 1, things are
// only added. It is loaded when a vault has a plugin that may run.

import * as cmAutocomplete from "@codemirror/autocomplete";
import * as cmCommands from "@codemirror/commands";
import * as cmLanguage from "@codemirror/language";
import * as cmSearch from "@codemirror/search";
import * as cmState from "@codemirror/state";
import * as cmView from "@codemirror/view";
import { getCM, Vim } from "@replit/codemirror-vim";
import * as lezerHighlight from "@lezer/highlight";
import { createSignal, onCleanup } from "solid-js";
import type { Ox, Task } from "../../standard/plugin/ox-plugin";
import { basename, noteEditor, notePath, openPath, openView } from "./actions";
import { api, call, RpcError } from "./api";
import { onAnyFile } from "./bus";
import { confirmModal, pickFrom, promptModal } from "./components/modals";
import { getDoc, type Doc } from "./docs";
import { readingView } from "./editor/livepreview";
import { OUTSIDE, extensionFailed, type LoadedExtension } from "./extensions";
import { bodiless, escapeText, named, requireNamed } from "./extmanifest";
import { getCommand } from "./commands";
import type { PluginContext } from "./plugins";
import { config, docTick, files, notify, theme, vault } from "./state";

/** Everything a plugin's drawing code may return or throw, in one place: errors show where it
 * draws, and what it started is stopped. */
function draw(id: string, el: HTMLElement, f: () => unknown): () => void {
  let gone = false;
  let dispose: unknown;
  const stop = () => {
    const d = dispose;
    dispose = undefined;
    if (typeof d !== "function") return;
    try {
      d();
    } catch (e) {
      console.error(`plugin ${id}`, e);
    }
  };
  const failed = (e: unknown) => {
    console.error(`plugin ${id}`, e);
    if (gone) return;
    const box = document.createElement("div");
    box.className = "ox-query-error";
    const strong = document.createElement("strong");
    strong.textContent = `Error in the plugin ${id}`;
    const text = document.createElement("div");
    text.textContent = String((e as Error)?.message ?? e);
    box.append(strong, text);
    el.replaceChildren(box);
  };
  try {
    const r = f();
    if (r && typeof (r as Promise<unknown>).then === "function") {
      (r as Promise<unknown>).then((d) => {
        dispose = d;
        if (gone) stop();
      }, failed);
    } else dispose = r;
  } catch (e) {
    failed(e);
  }
  return () => {
    gone = true;
    stop();
  };
}

const changed = (path: string) => new RpcError("conflict", `${path} changed since it was read, or has a conflict to settle`);

/** Put text in an open note and save it. Its editors follow. */
async function putText(doc: Doc, text: string) {
  doc.setText(text);
  // False when the disk changed too and could not be merged: Ox then asks the user.
  if (!(await doc.save()) || doc.conflict()) throw changed(doc.path);
  return { path: doc.path, hash: doc.hash };
}

/** Vim's visual mode would outlive the selection that a plugin replaces. */
function leaveVisual(v: cmView.EditorView) {
  const cm = getCM(v);
  if (cm?.state.vim?.visualMode) Vim.exitVisualMode(cm as Parameters<typeof Vim.exitVisualMode>[0]);
}

/** The `ox` of one plugin. It stops working when the plugin does. */
export function makeOx(ctx: PluginContext, loaded: LoadedExtension): Ox {
  const id = ctx.id;
  const can = loaded.manifest.contributes;
  const data = { ...loaded.data };
  let on = true;
  ctx.onDisable(() => (on = false));
  /** Registering after the plugin was switched off would leave something behind. */
  const alive = () => {
    if (!on) throw new Error(`The plugin ${id} has been stopped`);
  };
  const guard = (f: () => unknown) => {
    try {
      const r = f();
      if (r && typeof (r as Promise<unknown>).catch === "function") (r as Promise<unknown>).catch((e) => extensionFailed(id, e));
    } catch (e) {
      extensionFailed(id, e);
    }
  };

  // Blocks on show, to draw again: the editor keeps a block it has drawn while its text stays.
  const drawn = new Set<() => void>();
  const block = (el: HTMLElement, f: (el: HTMLElement) => unknown) => {
    const classes = el.className;
    let stop = draw(id, el, () => f(el));
    const again = () => {
      stop();
      el.className = classes;
      el.replaceChildren();
      stop = draw(id, el, () => f(el));
    };
    drawn.add(again);
    return () => {
      drawn.delete(again);
      stop();
    };
  };
  // What a status item is asked again after, besides Ox's own changes.
  const [ticks, setTicks] = createSignal(0);
  const redraw = () => {
    setTicks((n) => n + 1);
    for (const f of [...drawn]) f();
  };
  ctx.onSettingsChange(redraw);

  const task = (t: Pick<Task, "path" | "line" | "raw">) => [t.path, t.line, t.raw] as const;

  return {
    standard: 1,
    version: vault()?.version ?? "",
    id,

    settings: ctx.settings,
    onSettingsChange: (fn) => ctx.onSettingsChange(() => guard(fn)),
    registerRenderer: (lang, f) => {
      alive();
      requireNamed("renderers", can.renderers, lang);
      ctx.registerRenderer(lang, (el, source, c) => block(el, (el) => f(el, source, { path: c.path })));
    },
    registerDiv: (cls, f) => {
      alive();
      requireNamed("divs", can.divs, cls);
      ctx.registerDivRenderer(cls, (el, source, c) => block(el, (el) => f(el, source, { path: c.path, attrs: named(c.attrs.kv) })));
    },
    registerShortcode: (name, f) => {
      alive();
      requireNamed("shortcodes", can.shortcodes, name);
      ctx.registerShortcode(name, (el, sc, c) => block(el, (el) => f(el, { args: [...sc.args], named: named(sc.kv) }, { path: c.path })));
    },
    registerCommand: (cid, run) => {
      alive();
      const c = can.commands?.find((c) => c.id === cid);
      requireNamed("commands", can.commands?.map((c) => c.id), cid);
      if (getCommand(cid)) throw new Error(`The command ${cid} is there already`);
      ctx.registerCommand({ id: cid, title: c!.title, help: c!.help, run: () => run() });
    },
    registerView: (vid, mount) => {
      alive();
      requireNamed("views", can.views?.map((v) => v.id), vid);
      ctx.registerView({ id: vid, title: can.views!.find((v) => v.id === vid)!.title, mount: (el, c) => draw(id, el, () => mount(el, c)) });
    },
    registerPanel: (pid, mount) => {
      alive();
      requireNamed("panels", can.panels?.map((p) => p.id), pid);
      const p = can.panels!.find((p) => p.id === pid)!;
      ctx.registerPanel({
        id: pid,
        title: p.title,
        home: { side: p.side ?? "right", section: "top" },
        render: () => {
          const el = document.createElement("div");
          el.className = "extension-panel";
          onCleanup(draw(id, el, () => mount(el)));
          return el;
        },
      });
    },
    registerFileView: (ext, mount) => {
      alive();
      requireNamed("fileViews", can.fileViews?.flatMap((v) => v.extensions), ext);
      ctx.registerFileView({
        hint: `.${ext}`,
        title: can.fileViews!.find((v) => v.extensions.includes(ext))!.title,
        mount: (el, c) => draw(id, el, () => mount(el, c)),
      });
    },
    registerStatusItem: (name, item) => {
      alive();
      ctx.registerStatusItem({
        id: `${id}:${name}`,
        render: () => {
          // What it is asked again after.
          ticks();
          docTick();
          files();
          config();
          try {
            return item.render();
          } catch (e) {
            console.error(`plugin ${id}`, e);
            return null;
          }
        },
        onClick: item.onClick && (() => guard(() => item.onClick!())),
      });
    },
    registerUrlHandler: (scheme, open) => {
      alive();
      requireNamed("urlSchemes", can.urlSchemes, scheme);
      ctx.registerUrlHandler(scheme, (href, from) => guard(() => open(href, from)));
    },
    registerCompletionSource: (source) => {
      alive();
      ctx.registerCompletionSource(source);
    },
    registerEditorExtension: (make) => {
      alive();
      ctx.registerEditorExtension(make);
    },
    onDisable: ctx.onDisable,
    redraw,

    notes: {
      list: () => files().map((f) => ({ path: f.path, kind: f.kind, title: f.title ?? null, size: f.size, mtime: f.mtime })),
      read: async (path) => {
        // What the user sees, and then its hash: edits are saved first.
        const doc = getDoc(path);
        if (doc?.dirty()) await doc.save();
        const r = await api.read(path);
        return { path: r.path, text: r.content, hash: r.hash };
      },
      write: async (path, text, hash) => {
        if (!hash) throw new Error("ox.notes.write needs the hash that ox.notes.read gave (or use ox.notes.create for a new file)");
        const doc = getDoc(path);
        if (doc) {
          // Through the open note, so that it never shows one text while the disk has another.
          if (doc.dirty()) await doc.save();
          if (doc.dirty() || doc.hash !== hash) throw changed(path);
          return putText(doc, text);
        }
        const r = await api.write(path, text, hash);
        return { path: r.path, hash: r.hash };
      },
      edit: async (path, change) => {
        const next = (text: string) => {
          const r: unknown = change(text);
          if (r === undefined || r === null || r === text) return null;
          if (typeof r !== "string") throw new Error("the function given to ox.notes.edit must return the new text itself, not a promise");
          return r;
        };
        for (let tries = 0; ; tries++) {
          const doc = getDoc(path);
          if (doc) {
            if (doc.conflict()) throw changed(path);
            // No waiting between reading the text and changing it, so no typing can come between.
            const text = next(doc.editorText());
            return text === null ? { path, hash: doc.hash } : putText(doc, text);
          }
          const r = await api.read(path);
          if (getDoc(path)) continue; // opened meanwhile
          const crlf = r.content.includes("\r\n");
          const text = next(r.content.replace(/\r\n/g, "\n"));
          if (text === null) return { path, hash: r.hash };
          try {
            const w = await api.write(path, crlf ? text.replace(/\r?\n/g, "\r\n") : text, r.hash);
            return { path: w.path, hash: w.hash };
          } catch (e) {
            if ((e as RpcError).code !== "conflict" || tries >= 9) throw e;
          }
        }
      },
      create: async (path, text) => {
        const r = await api.create(path, text);
        return { path: r.path, hash: r.hash };
      },
      blob: async (path) => {
        const r = await api.readBase64(path);
        return new Blob([fromBase64(r.data)], { type: r.mime });
      },
      onChange: (fn) => {
        alive();

        const off = onAnyFile((e) => {
          if (e.type === "renamed") for (const [from, path] of e.moves ?? []) guard(() => fn({ type: "renamed", path, from }));
          else if (e.path && e.change) guard(() => fn({ type: e.change!, path: e.path! }));
        });
        ctx.onDisable(off);
        return off;
      },
    },
    query: async (text, path) => {
      const r = await api.queryRun(text, path ?? null);
      return { kind: r.kind, columns: r.columns, groups: r.groups, errors: r.errors };
    },
    tasks: {
      query: async (text, path) => {
        const r = await api.tasksQuery(text, path ?? null);
        if (r.errors.length) throw new Error(r.errors.join("\n"));
        return r.groups.flatMap((g) => g.tasks);
      },
      toggle: async (t) => void (await api.tasksToggle(...task(t))),
      setDate: async (t, field, date) => void (await api.tasksSetDate(...task(t), field, date)),
    },
    editor: {
      path: () => notePath(),
      text: () => noteEditor()?.view.state.doc.toString() ?? null,
      selection: () => {
        const s = noteEditor()?.view.state;
        if (!s) return null;
        const { from, to } = s.selection.main;
        return { from, to, text: s.sliceDoc(from, to) };
      },
      insert: (text) => {
        const v = noteEditor()?.view;
        if (!v) return false;
        const { from, to } = v.state.selection.main;
        leaveVisual(v);
        v.dispatch({ changes: { from, to, insert: text }, selection: { anchor: from + text.length }, userEvent: "input", scrollIntoView: true });
        v.focus();
        return true;
      },
      replace: (from, to, text) => {
        const v = noteEditor()?.view;
        if (!v) return false;
        leaveVisual(v);
        v.dispatch({ changes: { from, to, insert: text }, userEvent: "input" });
        return true;
      },
    },
    ui: {
      notice: (text, kind = "info") => void notify(String(text), kind),
      pick: (title, items) => pickFrom(title, items),
      ask: (question, opts = {}) => promptModal({ title: question, value: opts.value ?? "", placeholder: opts.placeholder }),
      confirm: (question, yes) => confirmModal(question, yes),
      open: async (path, opts = {}) => {
        if (!files().some((f) => f.path === path)) throw new Error(`There is no ${basename(path)} at ${path}`);
        await openPath(path, {
          mode: opts.where === "split" ? "split-right" : (opts.where ?? "current"),
          target: opts.line == null ? undefined : { line: opts.line },
        });
      },
      openUrl: (url) => {
        if (!OUTSIDE.test(url)) throw new Error(`${url} is not a web, mail or Zotero address`);
        window.open(url, "_blank", "noopener");
      },
      openView: (vid) => {
        requireNamed("views", can.views?.map((v) => v.id), vid);
        return openView(vid);
      },
      theme: () => theme(),
    },
    storage: {
      get: (key) => structuredClone(data[key]),
      set: async (key, value) => {
        if (value === undefined || value === null) delete data[key];
        else data[key] = structuredClone(value);
        setTicks((n) => n + 1);
        await call("extensions.set_data", { id, key, value: value ?? null });
      },
    },
    fetch: async (url, init = {}) => {
      const body = init.body == null ? undefined : new Uint8Array(await new Response(init.body as BodyInit).arrayBuffer());
      const r = await call("extensions.fetch", { url: new URL(url).href, method: init.method, headers: init.headers ?? {}, body: body && toBase64(body) });
      const bytes = fromBase64(r.body);
      return new Response(bodiless(r.status) ? null : bytes, { status: r.status, headers: r.headers });
    },
    render: (el, text, path) => {
      const view = readingView(text, path, 1);
      el.replaceChildren(view.dom);
      return () => view.destroy();
    },
    markdown: async (text) => (await api.markdownHtml(text)).html,
    escape: escapeText,
    codemirror: { state: cmState, view: cmView, language: cmLanguage, commands: cmCommands, autocomplete: cmAutocomplete, search: cmSearch, lezerHighlight },
    rpc: (method, params) => call(method, params),
  };
}

const fromBase64 = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

function toBase64(b: Uint8Array): string {
  let s = "";
  for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode(...b.subarray(i, i + 0x8000));
  return btoa(s);
}
