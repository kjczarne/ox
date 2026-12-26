// Outside plugins (P22): folders in the vault's .ox/extensions/, as the plugin standard says
// (docs/src/plugin-standard.md). The core reads and checks them, and gives out the code of those
// the user has allowed on this device; here they become plugins like the built-in ones, with
// `ox` (extapi.ts) as what they may use.

import { createSignal } from "solid-js";
import { call } from "./api";
import { registeredSettings } from "./extmanifest";
import { notify } from "./state";
import { pluginsChanged, registerPlugin, removePlugin, syncPlugins, type PluginContext, type PluginSpec } from "./plugins";

export interface ExtensionProblem {
  file: string;
  line?: number;
  message: string;
  warning?: boolean;
}

export interface ExtensionManifest {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  license: string;
  homepage?: string;
  uses: string[];
  contributes: {
    renderers?: string[];
    divs?: string[];
    shortcodes?: string[];
    commands?: { id: string; title: string; help: string }[];
    views?: { id: string; title: string }[];
    panels?: { id: string; title: string; side?: "left" | "right" }[];
    fileViews?: { extensions: string[]; title: string }[];
    urlSchemes?: string[];
    settings?: unknown[];
  };
}

export interface Extension {
  id: string;
  manifest: ExtensionManifest | null;
  /** new: never allowed here. changed: allowed, but not as it is now. dev: `ox plugin dev`. */
  status: "new" | "changed" | "allowed" | "dev" | "broken";
  hash: string;
  problems: ExtensionProblem[];
  folder: string;
  size: number;
  readme: string | null;
}

export interface LoadedExtension {
  manifest: ExtensionManifest;
  code: string;
  styles: string | null;
  hash: string;
  data: Record<string, unknown>;
}

const [extensions, setExtensions] = createSignal<Extension[]>([]);
/** Why none run: `off` (`--no-extensions`), or `held` (the last start did not finish). */
const [stopped, setStopped] = createSignal<"off" | "held" | null>(null);
/** What went wrong starting a plugin, by its ID. */
const [failures, setFailures] = createSignal<Record<string, string>>({});
export { extensions, failures as extensionFailures, stopped as extensionsStopped };

/** The outside plugin a view (`ox:word-goal:board`) belongs to, whether or not it runs. */
export function extensionOf(path: string): Extension | undefined {
  const id = path.replace(/^ox:(panel:)?/, "").split(":")[0];
  return extensions().find((e) => e.id === id);
}

export function extensionFailed(id: string, e: unknown) {
  console.error(`plugin ${id}`, e);
  setFailures((f) => ({ ...f, [id]: String((e as Error)?.message ?? e) }));
}

/** The version of each plugin that is registered. */
const running = new Map<string, string>();

// A plugin can stop Ox's page before anyone can switch it off, above all on a phone, where there
// is no command line. A mark is left before they start and taken away once the page has been up
// for a while, or is left in the usual way; if it is still there at the next start, they wait.
const MARK = "ox-extensions-starting";

function mark() {
  try {
    localStorage.setItem(MARK, "1");
  } catch {
    return;
  }
  const clear = () => {
    try {
      localStorage.removeItem(MARK);
    } catch {}
  };
  setTimeout(clear, 5000);
  window.addEventListener("pagehide", clear, { once: true });
  document.addEventListener("visibilitychange", () => document.visibilityState === "hidden" && clear(), { once: true });
}

/** At the start: the plugins that may run. A failure here never stops Ox. */
export async function startExtensions() {
  let held = false;
  try {
    held = localStorage.getItem(MARK) != null;
  } catch {}
  await syncExtensions(held);
}

/** Start the plugins held back after a start that did not finish. */
export async function releaseExtensions() {
  setStopped(null);
  await syncExtensions();
}

/** Links Ox hands on to other programs, as the desktop app does (desktop/src/lib.rs). */
export const OUTSIDE = /^(https?|mailto|zotero):/i;

/** A plain link in what a plugin drew would take Ox's own page away: a web address opens outside,
 * and one with nowhere to go does nothing. What a plugin or Ox handles itself is left alone. */
let linksKept = false;
function keepLinks() {
  if (linksKept) return;
  linksKept = true;
  const onClick = (e: MouseEvent) => {
    if (e.defaultPrevented || e.button === 2) return;
    const a = (e.target as Element | null)?.closest?.("a[href]") as HTMLAnchorElement | null;
    const href = a?.getAttribute("href") ?? "";
    if (!a || a.target || a.hasAttribute("download") || href.startsWith("#")) return;
    e.preventDefault();
    if (OUTSIDE.test(href)) window.open(href, "_blank", "noopener");
  };
  window.addEventListener("click", onClick);
  window.addEventListener("auxclick", onClick);
}

let syncing: Promise<void> = Promise.resolve();

/** Match the outside plugins to what the core says of them now. One at a time. */
export function syncExtensions(hold = false): Promise<void> {
  syncing = syncing.then(() => sync(hold)).catch((e) => console.error("outside plugins", e));
  return syncing;
}

async function sync(hold: boolean) {
  const r = (await call("extensions.list")) as { off: boolean; items: Extension[] };
  setExtensions(r.items);
  const allowed = r.off ? [] : r.items.filter((e) => e.status === "allowed" || e.status === "dev");
  if (r.off) setStopped("off");
  else if (hold && allowed.length) {
    setStopped("held");
    notify("Ox did not finish starting last time, so the vault's own plugins are waiting. Start them in Settings → Plugins.", "warn", 0);
  }
  const start = stopped() ? [] : allowed;
  for (const [id, hash] of [...running]) {
    if (start.some((e) => e.id === id && e.hash === hash)) continue;
    running.delete(id);
    removePlugin(id);
  }
  setFailures((f) => Object.fromEntries(Object.entries(f).filter(([id]) => running.has(id))));
  const fresh = start.filter((e) => !running.has(e.id));
  if (fresh.length) {
    mark();
    keepLinks();
    for (const e of fresh) {
      running.set(e.id, e.hash);
      registerPlugin(spec(e));
    }
    syncPlugins();
    pluginsChanged();
  }
  if (!stopped()) announce(r.items);
}

/** Say once that a plugin waits for the user: a new one, or one that changed. */
function announce(items: Extension[]) {
  for (const e of items) {
    if (e.status !== "new" && e.status !== "changed") continue;
    const key = `ox-extension-seen:${e.id}`;
    try {
      if (localStorage.getItem(key) === e.hash) continue;
      localStorage.setItem(key, e.hash);
    } catch {}
    const name = e.manifest?.name ?? e.id;
    notify(
      e.status === "new"
        ? `The vault has a plugin that is not allowed on this device: ${name}. Settings → Plugins has more.`
        : `The plugin ${name} changed, and has stopped until you allow it again in Settings → Plugins.`,
      "warn",
      12000,
    );
  }
}

/** Allow a plugin on this device, as it was shown. */
export async function allowExtension(e: Extension) {
  await call("extensions.allow", { id: e.id, hash: e.hash });
  await syncExtensions();
}

export async function forgetExtension(id: string) {
  await call("extensions.forget", { id });
  await syncExtensions();
}

function spec(e: Extension): PluginSpec {
  const m = e.manifest!;
  return {
    id: e.id,
    name: m.name,
    description: m.description,
    defaultEnabled: true,
    settings: registeredSettings(m.contributes.settings),
    views: m.contributes.views,
    outside: true,
    activate: (ctx) => {
      let gone = false;
      ctx.onDisable(() => (gone = true));
      setFailures(({ [e.id]: _, ...rest }) => rest);
      void run(ctx, e, () => gone).catch((err) => {
        if (!gone) {
          extensionFailed(e.id, err);
          notify(`The plugin ${m.name} did not start: ${(err as Error)?.message ?? err}`, "error");
        }
      });
    },
  };
}

async function run(ctx: PluginContext, e: Extension, gone: () => boolean) {
  const [loaded, { makeOx }] = await Promise.all([call("extensions.load", { id: e.id }) as Promise<LoadedExtension>, import("./extapi")]);
  // It changed between the list and now: the event for that starts it again.
  if (gone() || loaded.hash !== e.hash) return;
  if (loaded.styles) {
    const style = document.createElement("style");
    style.dataset.extension = e.id;
    style.textContent = loaded.styles;
    document.head.append(style);
    ctx.onDisable(() => style.remove());
  }
  // `sourceURL` names the file in error messages and the browser's tools.
  const url = URL.createObjectURL(new Blob([loaded.code, `\n//# sourceURL=ox-extension/${e.id}/main.js\n`], { type: "text/javascript" }));
  let module: { default?: unknown };
  try {
    module = await import(/* @vite-ignore */ url);
  } finally {
    URL.revokeObjectURL(url);
  }
  if (gone()) return;
  if (typeof module.default !== "function") throw new Error("main.js does not export a function by default");
  await module.default(makeOx(ctx, loaded));
  if (!gone()) pluginsChanged();
}
